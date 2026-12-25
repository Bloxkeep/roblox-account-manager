// ───────────────────────── the corner ─────────────────────────
use super::*;

/// What Roblox's own top bar has, for the account looked as: its Robux, a bell with its unread notifications and
/// messages, and whether Roblox holds it (banned, warned), read once a minute at most while Roblox is shown.
#[derive(Default)]
pub struct Corner {
    pub(super) of: i64,
    pub(crate) robux: Option<i64>,
    pub(crate) unread: (i64, i64),
    /// How many of the messages Roblox counts unread the inbox found nowhere (past what it reads, or not shown by
    /// Roblox in any of its tabs): left out of the count, as the inbox's messages were read last.
    pub(super) unfound: i64,
    /// The inbox's unread messages, read before Roblox's count came: the count's first answer sets `unfound` by them.
    pub(super) found: Option<i64>,
    pub(super) held: Option<roblox::Held>,
    pub(super) asked: Option<std::time::Instant>,
    pub(super) busy: bool,
    /// "I agree" on its way, and why Roblox turned the last one down.
    pub(super) waking: bool,
    pub(super) refused: Option<String>,
    /// What else Roblox's own pages would stop the account with (notice_bars): agreements waiting for its "I Agree",
    /// a reminder of the rules, an age check Roblox wants by a day. Read every ten minutes at most.
    pub(super) deals: Vec<roblox::Agreement>,
    pub(super) remind: Option<roblox::Reminder>,
    pub(super) age: Option<roblox::Age>,
    pub(super) noticed: Option<std::time::Instant>,
    pub(super) agreeing: bool,
}

/// Reminders read with "I understand" (Roblox asks nothing more: its page only counts the click), not shown again.
pub(super) static REMINDED: std::sync::Mutex<Vec<String>> = std::sync::Mutex::new(Vec::new());

pub fn want_corner(r: &mut Root, cx: &mut Context<Root>) {
    let Some((_, user, cookie)) = crate::pages::friends::signed(r) else { return };
    let k = &mut r.games.corner;
    if k.of != user {
        *k = Corner { of: user, ..Default::default() };
    }
    // Roblox's notices, every ten minutes (they change seldom; the corner's figures every minute).
    if !k.noticed.is_some_and(|t| t.elapsed().as_secs() < 600) {
        k.noticed = Some(std::time::Instant::now());
        let c2 = cookie.clone();
        let rx = roblox::run(move || (roblox::agreements(&c2), roblox::reminder(&c2), roblox::age(&c2)));
        cx.spawn(async move |this, cx| {
            let Ok((deals, remind, age)) = rx.await else { return };
            let _ = this.update(cx, |r, cx| {
                let k = &mut r.games.corner;
                if k.of != user {
                    return;
                }
                // (A read that failed keeps what was known. The agreements only with the age read: Roblox answers a
                // sign-in it doesn't take as nobody's, with every agreement there is, which would ask for an
                // "I Agree" that isn't owed; the age needs the sign-in.)
                if let (Ok(d), true) = (deals, age.is_ok()) {
                    k.deals = d;
                }
                if let Ok(m) = remind {
                    k.remind = m;
                }
                if let Ok(a) = age {
                    k.age = Some(a);
                }
                cx.notify();
            });
        })
        .detach();
    }
    if k.busy || k.asked.is_some_and(|t| t.elapsed().as_secs() < 60) {
        return;
    }
    k.asked = Some(std::time::Instant::now());
    // BLOXKEEP_SHOT_CORNER="robux notes messages [held]": a hidden shot's numbers (held: a 3-day ban).
    #[cfg(feature = "shot")]
    if let Ok(v) = std::env::var("BLOXKEEP_SHOT_CORNER") {
        let w: Vec<&str> = v.split_whitespace().collect();
        let n = |i: usize| w.get(i).and_then(|x| x.parse().ok());
        k.robux = n(0);
        k.unread = (n(1).unwrap_or(0), n(2).unwrap_or(0));
        let now = crate::time::now_secs();
        k.held = w.get(3).map(|_| roblox::Held { kind: "Ban 3 Days".into(), ends: Some(now + 3 * 86400 - 3600), note: "Bullying or harassment".into(), back: false });
        return;
    }
    k.busy = true;
    let rx = roblox::run(move || (roblox::robux(&cookie, user), roblox::unread(&cookie), roblox::held(&cookie)));
    cx.spawn(async move |this, cx| {
        let Ok((robux, unread, held)) = rx.await else { return };
        let _ = this.update(cx, |r, cx| {
            let k = &mut r.games.corner;
            if k.of != user {
                return;
            }
            k.busy = false;
            // (Only against a count known before: the first one read is not news.)
            let was = k.robux.is_some().then_some(k.unread);
            k.robux = robux.or(k.robux);
            if let Some(n) = k.found.take() {
                k.unfound = (unread.1 - n).max(0);
            }
            k.unread = (unread.0, (unread.1 - k.unfound).max(0));
            if was.is_some_and(|w| k.unread.0 > w.0) {
                crate::icon_play::start("roblox-bell");
            }
            if was.is_some_and(|w| k.unread.0 > w.0 || k.unread.1 > w.1) {
                crate::icon_play::start("nav-games");
            }
            // (A read that failed keeps what was known.)
            if let Ok(h) = held {
                k.held = h;
            }
            cx.notify();
        });
    })
    .detach();
}

/// The bell's notifications seen at Roblox (the inbox's Notifications shown) for `user`: counted no more.
pub fn notes_seen(r: &mut Root, user: i64) {
    if r.games.corner.of == user {
        r.games.corner.unread.0 = 0;
    }
}

/// A message read in the inbox: one fewer on the bell at once.
pub fn letter_read(r: &mut Root) {
    let k = &mut r.games.corner;
    k.unread.1 = (k.unread.1 - 1).max(0);
}

/// The inbox's messages read for `user`, `n` of them unread: what the Inbox button counts from now on.
pub fn letters_unread(r: &mut Root, user: i64, n: i64) {
    let k = &mut r.games.corner;
    if k.of == user && (k.busy || k.asked.is_none()) {
        // (Roblox's count not in yet: it is weighed by these when it comes.)
        k.found = Some(n);
        k.unread.1 = n;
    } else if k.of == user {
        let counted = k.unread.1 + k.unfound;
        k.unfound = (counted - n).max(0);
        k.unread.1 = n;
    }
}

/// Read the corner again at the next frame (after a buy, or the inbox read).
pub fn stale_corner(r: &mut Root) {
    r.games.corner.asked = None;
}

pub(super) fn to_inbox(r: &mut Root, tab: usize) {
    r.games.open = None;
    r.games.view = View::Inbox;
    r.inbox.tab = tab;
    r.friends.menu = false;
}

/// The Robux and the bell, at the right of the account tabs.
pub(super) fn corner(root: &Root, cx: &mut Context<Root>) -> Option<impl IntoElement> {
    crate::pages::friends::signed(root)?;
    let k = &root.games.corner;
    let robux = hot("rbx-robux")
        .h(px(H_M))
        .px(px(11.))
        .flex()
        .items_center()
        .gap(px(7.))
        .rounded(px(R_M))
        .tones(ca(WHITE, 0.), ca(WHITE, 0.06))
        .cursor_pointer()
        .child(icon("robux", 16., c(TEXT)))
        .child(div().text_size(px(T_M)).font_weight(FontWeight::SEMIBOLD).font_features(tnum()).child(k.robux.map(|n| thousands(n)).unwrap_or_else(|| "–".into())))
        .on_click(cx.listener(|r, _, _, cx| {
            to_inbox(r, 3);
            cx.notify();
        }));
    // The bell counts the notifications only, as Roblox's own does: the messages have their count on the inbox.
    let n = k.unread.0;
    let bell = div()
        .relative()
        .flex_none()
        .child(IconButton::new("rbx-bell", "bell").plays("roblox-bell", crate::icon_play::Move::Bell).size(H_M).tip(root.tr("rb.bellTip")).on_click(cx.listener(move |r, _, _, cx| {
            to_inbox(r, 2);
            cx.notify();
        })))
        .when(n > 0, |d| {
            d.child(
                div()
                    .absolute()
                    .top(px(1.))
                    .right(px(0.))
                    .min_w(px(16.))
                    .h(px(16.))
                    .px(px(4.))
                    .rounded_full()
                    .bg(c(FACE))
                    .flex()
                    .items_center()
                    .justify_center()
                    .text_size(px(T_XS))
                    .font_weight(FontWeight::BOLD)
                    .text_color(c(INK))
                    .child(if n > 99 { "99+".to_string() } else { n.to_string() }),
            )
        });
    // (The Robux only once Roblox has said them: a "–" read as a broken number.)
    Some(div().flex_none().flex().items_center().gap(px(4.)).when(k.robux.is_some(), |d| d.child(robux)).child(bell))
}

/// Roblox holds the account: what and until when, the moderator's note, and what can be done from here: "I agree"
/// when Roblox lets it back (a warning, a ban run out), else its appeal page or Roblox's own page, signed in as it.
pub(super) fn held_bar(root: &Root, cx: &mut Context<Root>) -> Option<impl IntoElement> {
    crate::pages::friends::signed(root)?;
    let k = &root.games.corner;
    let h = k.held.as_ref()?;
    let (_, viewer) = crate::pages::friends::looking_ref(root);
    let id = viewer.map(|a| a.id.clone()).unwrap_or_default();
    let forever = h.ends.is_none() && !h.back;
    let head = if h.back {
        root.tr("rb.heldBack")
    } else if forever {
        root.tr("rb.heldForever")
    } else {
        root.i18n.tv("rb.heldUntil", &[("t", &crate::time::day_time(h.ends.unwrap_or_default()))])
    };
    let sub = [Some(h.kind.clone()), (!h.note.is_empty()).then(|| h.note.clone()), k.refused.clone()].into_iter().flatten().collect::<Vec<_>>().join(", ");
    let (id2, busy) = (id.clone(), k.waking);
    Some(
        div()
            .flex_none()
            .px(px(16.))
            .py(px(12.))
            .rounded(px(R_PANEL))
            .bg(c(PANEL))
            .border_1()
            .border_color(ca(if h.back { WARN } else { BAD }, 0.55))
            .flex()
            .items_center()
            .gap(px(14.))
            .child(icon("shield", 20., c(if h.back { WARN } else { BAD })).flex_none())
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .flex()
                    .flex_col()
                    .gap(px(2.))
                    .child(div().text_size(px(T_L)).font_weight(FontWeight::SEMIBOLD).child(head))
                    .child(div().text_size(px(T_M)).line_height(px(18.)).text_color(c(MUTED)).line_clamp(4).child(sub)),
            )
            .when(h.back, |d| {
                d.child(Button::new("rb-agree", root.tr("rb.agree")).icon("check").primary().small().disabled(busy).on_click(cx.listener(|r, _, _, cx| agree(r, cx))))
            })
            .when(!h.back, |d| d.child(Button::new("rb-appeal", root.tr("card.appeal")).icon("external").small().on_click(cx.listener(move |r, _, _, cx| r.ask_typed::<()>(Cmd::OpenAppeal { id: id.to_string() }, cx, |_, _| {})))))
            .child(Button::new("rb-site", root.tr("rb.onRoblox")).icon("globe").small().on_click(cx.listener(move |r, _, _, _| r.send(Cmd::OpenWebsite { page: String::new(), place_id: 0, id: id2.to_string() })))),
    )
}

/// What Roblox's own pages would stop the account with, as bars over the page in held_bar's look, each with what
/// Roblox's own window offers: its updated agreements and "I Agree" (site-status' UserAgreementsChecker), its reminder
/// of the rules and "I understand" (reminderOfNorms), the age check it wants by a day (account info's AgeGroup).
pub(super) fn notice_bars(root: &Root, cx: &mut Context<Root>) -> Vec<AnyElement> {
    let mut bars = Vec::new();
    if crate::pages::friends::signed(root).is_none() {
        return bars;
    }
    let k = &root.games.corner;
    let (_, viewer) = crate::pages::friends::looking_ref(root);
    let id = viewer.map(|a| a.id.clone()).unwrap_or_default();
    let bar = |key: &'static str, mark: &'static str, tone: u32, head: String, sub: AnyElement| {
        div()
            .id(key)
            .flex_none()
            .px(px(16.))
            .py(px(12.))
            .rounded(px(R_PANEL))
            .bg(c(PANEL))
            .border_1()
            .border_color(ca(tone, 0.55))
            .flex()
            .items_center()
            .gap(px(14.))
            .child(icon(mark, 20., c(tone)).flex_none())
            .child(div().flex_1().min_w_0().flex().flex_col().gap(px(2.)).child(div().text_size(px(T_L)).font_weight(FontWeight::SEMIBOLD).child(head)).child(sub))
    };
    let muted = |t: String| div().text_size(px(T_M)).line_height(px(18.)).text_color(c(MUTED)).child(t).into_any_element();
    if !k.deals.is_empty() {
        // Roblox's words over the list when it sends them (English only: in another language, ours), then each
        // agreement to read, opened in the browser as Roblox's links open.
        let said = k.deals.iter().find_map(|d| d.text.clone()).filter(|_| root.i18n.lang == "en").unwrap_or_else(|| root.tr("rn.agreeBody"));
        let mut links = div().flex().flex_wrap().gap_x(px(14.)).gap_y(px(2.)).text_size(px(T_M));
        for (i, d) in k.deals.iter().enumerate() {
            let key = format!("rn.doc.{}", d.kind);
            let name = if root.i18n.has(&key) { root.tr(&key) } else { d.kind.clone() };
            let url = d.url.clone();
            links = links.child(
                div()
                    .id(("rn-doc", i))
                    .cursor_pointer()
                    .text_color(c(FACE))
                    .hover(|d| d.underline())
                    .child(name)
                    .when(url.starts_with("https://"), |d| d.on_click(move |_, _, cx| cx.open_url(&url))),
            );
        }
        let sub = div().flex().flex_col().gap(px(4.)).child(muted(said)).child(links).into_any_element();
        bars.push(
            bar("rn-agree-bar", "book", WARN, root.tr("rn.agreeTitle"), sub)
                .child(Button::new("rn-agree", root.tr("rn.agreeBtn")).icon("check").primary().small().disabled(k.agreeing).on_click(cx.listener(|r, _, _, cx| accept_deals(r, cx))))
                .into_any_element(),
        );
    }
    if let Some(m) = k.remind.as_ref().filter(|m| !REMINDED.lock().unwrap_or_else(|e| e.into_inner()).contains(&m.id)) {
        // The reminder of the rules, or the chat-filter lesson (Roblox's title and words for its kind, its OK).
        let (mark, head, sub, ok) = match &m.lesson {
            Some(l) => {
                let tip = root.tr(&format!("rn.tip.{}", l.tip));
                let (title, body) = if l.changed { ("rn.lessonChanged", "rn.lessonBodyChanged") } else { ("rn.lessonClose", "rn.lessonBodyClose") };
                ("message", root.tr(title), root.i18n.tv(body, &[("tip", &tip)]), root.tr("rn.ok"))
            }
            None => {
                let rule = root.tr(&format!("rn.rule.{}", rule_of(&m.rule)));
                ("shield", root.tr("rn.remindTitle"), root.i18n.tv("rn.remindBody", &[("rule", &rule)]), root.tr("rn.remindOk"))
            }
        };
        let seen = m.id.clone();
        bars.push(
            bar("rn-remind-bar", mark, WARN, head, muted(sub))
                .child(Button::new("rn-remind-ok", ok).small().on_click(cx.listener(move |_, _, _, cx| {
                    REMINDED.lock().unwrap_or_else(|e| e.into_inner()).push(seen.clone());
                    cx.notify();
                })))
                .into_any_element(),
        );
    }
    if let Some(a) = k.age.as_ref().filter(|a| a.deadline.is_some() || a.soon) {
        let head = match a.deadline {
            Some(t) => root.i18n.tv("rn.ageBy", &[("t", &crate::time::day_time(t))]),
            None => root.tr("rn.ageSoon"),
        };
        bars.push(
            bar("rn-age-bar", "user", WARN, head, muted(root.tr("rn.ageBody")))
                .child(Button::new("rn-age-open", root.tr("rs.verify")).icon("external").small().on_click(cx.listener(move |r, _, _, _| r.send(Cmd::OpenWebsite { page: "settings".into(), place_id: 0, id: id.to_string() }))))
                .into_any_element(),
        );
    }
    bars
}

/// Roblox's key for a broken rule ("Experiment.Reminders.ViolationScams") as the name of ours (rn.rule.*): Roblox
/// names several the same, and one it may add later is "other". A violation's own key ("VIOLATION_TYPE_SCAMS", the
/// older "ABUSE_TYPE_…") names them the same way, in capitals.
pub(crate) fn rule_of(key: &str) -> &'static str {
    let v = key.trim_end_matches(".V2").rsplit('.').next().unwrap_or_default();
    let v = v.strip_prefix("Violation").unwrap_or(v);
    let v = v.trim_start_matches("VIOLATION_TYPE_").trim_start_matches("ABUSE_TYPE_");
    let v: String = v.chars().filter(|c| *c != '_').collect::<String>().to_ascii_lowercase();
    match v.as_str() {
        "sexualcontent" => "sexual",
        "irldangerousactivities" | "encouragingdangerousbehavior" => "harm",
        "askingforpii" | "sharingyourownpii" => "pii",
        "bullyingandharassment" | "misleadingimpersonationmisrepresentation" | "extortionandblackmail" | "threatsorabuseofrobloxemployeesoraffiliates" => "bullying",
        "discriminationandhate" => "hate",
        "violentcontentandgore" => "violence",
        "illegalandregulatedgoodsandactivities" | "contestsandsweepstakes" => "illegal",
        "romanticcontent" => "romance",
        "profanity" => "profanity",
        "politicalcontent" => "politics",
        "scams" => "scams",
        "spam" => "spam",
        "directingusersoffplatform" => "offPlatform",
        "disruptiveaudio" | "misusingrobloxsystems" => "misuse",
        "cheatingandexploiting" => "cheating",
        "dmca" | "ipviolation" | "trademark" => "ip",
        "robloxeconomy" => "economy",
        "advertising" => "ads",
        "realworldtragedy" => "tragedy",
        "offplatformspeechandbehavior" => "offPlatformSpeech",
        "terrorismextremism" => "extremism",
        "virtualcasino" => "casino",
        _ => "other",
    }
}

/// "I Agree" to every agreement waiting, as Roblox's window sends it; read again after.
pub(super) fn accept_deals(r: &mut Root, cx: &mut Context<Root>) {
    let Some((_, user, cookie)) = crate::pages::friends::signed(r) else { return };
    let k = &mut r.games.corner;
    if k.agreeing || k.deals.is_empty() {
        return;
    }
    k.agreeing = true;
    let ids: Vec<String> = k.deals.iter().map(|d| d.id.clone()).collect();
    let rx = crate::requests::accept_agreements(cookie, ids);
    reply(rx, cx, move |r, done, cx| {
        if r.games.corner.of != user {
            return;
        }
        r.games.corner.agreeing = false;
        match done {
            Ok(()) => {
                r.games.corner.deals.clear();
                r.games.corner.noticed = None;
                r.toast = Some((r.tr("rn.agreed"), "ok".into()));
            }
            Err(why) => r.toast = Some((r.i18n.tv("rs.failed", &[("why", if why.is_empty() { "Roblox" } else { &why })]), "bad".into())),
        }
        cx.notify();
    });
}

/// Accounts whose "Updated Agreements" window was shown in this run: once each (closed with ×, the bar over the
/// page keeps the agreements and their "I Agree").
pub(super) static AGREE_SHOWN: std::sync::Mutex<Vec<i64>> = std::sync::Mutex::new(Vec::new());

/// Roblox's "Updated Agreements" window is owed now, as Roblox shows it when the account is used: on the Roblox tab,
/// its account has agreements waiting and has not had the window in this run. Counted as shown once this says so.
pub fn take_agreements_due(r: &Root) -> bool {
    let k = &r.games.corner;
    if r.page != Page::Games || k.deals.is_empty() || k.agreeing || !crate::pages::friends::signed(r).is_some_and(|(_, user, _)| user == k.of) {
        return false;
    }
    let mut shown = AGREE_SHOWN.lock().unwrap_or_else(|e| e.into_inner());
    if shown.contains(&k.of) {
        return false;
    }
    shown.push(k.of);
    true
}

/// Roblox's "Updated Agreements" window for the Roblox tab's account, laid out as Roblox's: the title over a
/// hairline, Roblox's words, each agreement to read on a line of its own, "I Agree" in the middle under them; over
/// it all, which of the accounts it is for.
pub fn open_agreements(r: &mut Root, window: &mut Window, cx: &mut Context<Root>) {
    use gpui_kit::component::WindowExt as _;
    use gpui_kit::component::dialog::DialogEntrance;
    let k = &r.games.corner;
    if k.deals.is_empty() || window.has_active_dialog(cx) {
        return;
    }
    let user = k.of;
    let said = k.deals.iter().find_map(|d| d.text.clone()).filter(|_| r.i18n.lang == "en").unwrap_or_else(|| r.tr("rn.agreeBody"));
    let docs: Vec<(String, String)> = k
        .deals
        .iter()
        .map(|d| {
            let key = format!("rn.doc.{}", d.kind);
            (if r.i18n.has(&key) { r.tr(&key) } else { d.kind.clone() }, d.url.clone())
        })
        .collect();
    let who = crate::pages::friends::looking_ref(r).1.map(|a| (crate::pages::accounts::label(a), a.avatar_url.as_deref().unwrap_or_default().to_string()));
    let words: [SharedString; 3] = [r.tr("rn.agreeTitle").into(), r.tr("rn.agreeBtn").into(), r.tr("common.close").into()];
    let this = cx.weak_entity();
    window.open_dialog(cx, move |dialog, _, cx| {
        let account = who.as_ref().map(|(name, url)| {
            let face = match images::pic_sq(url, 24., cx) {
                Some(src) => div().size(px(24.)).flex_none().rounded(px(R_S)).overflow_hidden().bg(c(RAISED_2)).child(img(src).size_full()),
                None => face(name, None, 24.),
            };
            div().flex().items_center().gap(px(8.)).child(face).child(div().min_w_0().truncate().text_size(px(T_M)).font_weight(FontWeight::MEDIUM).text_color(c(TEXT_2)).child(name.clone()))
        });
        let links = div().flex().flex_col().items_start().gap(px(10.)).children(docs.iter().enumerate().map(|(i, (name, url))| {
            let url = url.clone();
            div()
                .id(("rn-doc-pop", i))
                .text_size(px(T_L))
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(c(TEXT))
                .when(url.starts_with("https://"), |d| d.cursor_pointer().hover(|d| d.underline()).on_click(move |_, _, cx| cx.open_url(&url)))
                .child(name.clone())
        }));
        let agree = this.clone();
        let button = Button::new("rn-agree-pop", words[1].clone()).on_click(move |_, w, cx| {
            w.close_dialog(cx);
            let _ = agree.update(cx, |r, cx| {
                if r.games.corner.of == user {
                    accept_deals(r, cx);
                }
            });
        });
        let body = div()
            .flex()
            .flex_col()
            .gap(px(16.))
            .children(account)
            .child(div().text_size(px(T_L)).line_height(px(22.)).text_color(c(TEXT)).child(said.clone()))
            .child(links)
            .child(div().pt(px(4.)).flex().justify_center().child(button));
        framed(dialog, words[0].clone(), words[2].clone(), |_, w, cx| w.close_dialog(cx))
            .w(px(DIALOG_AUTH_W))
            .centered()
            .overlay_closable(false)
            .entrance(DialogEntrance::FadeSlide)
            .child(dialog_body(body))
    });
}

/// "I agree": Roblox lets the account back; read again after.
pub(super) fn agree(r: &mut Root, cx: &mut Context<Root>) {
    let Some((_, user, cookie)) = crate::pages::friends::signed(r) else { return };
    if r.games.corner.waking {
        return;
    }
    r.games.corner.waking = true;
    r.games.corner.refused = None;
    let rx = crate::requests::reactivate(cookie);
    reply(rx, cx, move |r, done, cx| {
        let k = &mut r.games.corner;
        if k.of != user {
            return;
        }
        k.waking = false;
        match done {
            Ok(()) => {
                k.held = None;
                k.asked = None;
                r.toast = Some((r.tr("rb.agreed"), "ok".into()));
            }
            Err(why) => k.refused = Some(r.i18n.tv("rs.failed", &[("why", if why.is_empty() { "Roblox" } else { &why })])),
        }
        cx.notify();
    });
}

