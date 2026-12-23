// ───────────────────────── the account's pictures ─────────────────────────
use super::*;

/// The account's two pictures as Roblox draws them for everyone (its profile, friends lists, games): the headshot and
/// the full body, each posed in an emote it owns and seen through its own camera (field of view, turn, and the
/// headshot's distance), as the Roblox app's avatar editor lets. Roblox's picture shows big beside the settings; a
/// change is saved to Roblox at once (a slider when let go), and Roblox's new picture is asked for until it comes.
pub struct PicView {
    /// 1 the headshot, 2 the full body.
    pub(super) kind: u8,
    /// How Roblox draws each now (None while asked; index kind - 1), and as set here.
    pub(super) looks: Option<Result<[roblox::PictureLook; 2], String>>,
    pub(super) set: [roblox::PictureLook; 2],
    /// Roblox's picture of each as last drawn, and whether a new one is awaited.
    pub(super) pics: [String; 2],
    pub(super) redrawing: [bool; 2],
    /// The emotes the account owns (None while asked), and all of them shown (else the first few).
    pub(super) emotes: Option<Result<Vec<Owned>, String>>,
    pub(super) all_emotes: bool,
    /// A slider held; a save on its way, and another wanted after it.
    pub(super) held: bool,
    pub(super) saving: bool,
    pub(super) again: bool,
    /// When Roblox last took a save (said for a moment).
    pub(super) saved_at: Option<std::time::Instant>,
}

pub(super) const PIC_PLAIN: [roblox::PictureLook; 2] = [
    roblox::PictureLook { kind: 1, emote: 0, fov: 30., turn: 0., distance: -1. },
    roblox::PictureLook { kind: 2, emote: 0, fov: 30., turn: 0., distance: -1. },
];

/// Emotes shown before "Show all".
pub(super) const PIC_EMOTES_FIRST: usize = 12;

pub(super) fn open_pic(r: &mut Root, cx: &mut Context<Root>) {
    let Some((_, user, cookie)) = friends::signed(r).filter(|(_, u, c)| !c.is_empty() && *u == r.avatar.of) else { return };
    r.avatar.pic = Some(PicView {
        kind: 1,
        looks: None,
        set: PIC_PLAIN,
        pics: [String::new(), String::new()],
        redrawing: [false; 2],
        emotes: None,
        all_emotes: false,
        held: false,
        saving: false,
        again: false,
        saved_at: None,
    });
    let looks = {
        let cookie = cookie.clone();
        crate::requests::picture_looks(cookie)
    };
    reply(looks, cx, move |r, got, cx| {
        if r.avatar.of != user {
            return;
        }
        let Some(p) = r.avatar.pic.as_mut() else { return };
        let got = got.map(|list| {
            let mut both = PIC_PLAIN;
            for l in list {
                both[usize::from(l.kind - 1)] = l;
            }
            both
        });
        if let Ok(both) = &got {
            p.set = *both;
        }
        p.looks = Some(got);
        cx.notify();
    });
    let emotes = {
        let cookie = cookie.clone();
        crate::requests::owned_emotes(cookie, user)
    };
    reply(emotes, cx, move |r, got, cx| {
        if r.avatar.of != user {
            return;
        }
        if let Some(p) = r.avatar.pic.as_mut() {
            p.emotes = Some(got);
        }
        cx.notify();
    });
    for kind in [1u8, 2] {
        let rx = roblox::run(move || -> Result<String, String> { Ok(roblox::picture_now(user, kind)) });
        reply(rx, cx, move |r, got, cx| {
            if r.avatar.of != user {
                return;
            }
            if let (Some(p), Ok(url)) = (r.avatar.pic.as_mut(), got) {
                p.pics[usize::from(kind - 1)] = url;
            }
            cx.notify();
        });
    }
    cx.notify();
}

/// Back to the page. A slider moved and not yet saved is saved first.
pub(super) fn close_pic(r: &mut Root, cx: &mut Context<Root>) {
    save_pic(r, cx);
    r.avatar.pic = None;
    cx.notify();
}

/// The picture shown's settings changed here (`f` on the one shown); saved at once unless a slider is held.
pub(super) fn set_pic(r: &mut Root, cx: &mut Context<Root>, f: impl FnOnce(&mut roblox::PictureLook)) {
    let Some(p) = r.avatar.pic.as_mut() else { return };
    let k = usize::from(p.kind - 1);
    f(&mut p.set[k]);
    let held = p.held;
    if !held {
        save_pic(r, cx);
    }
    cx.notify();
}

/// What was set here and Roblox doesn't have yet, sent (one picture at a time); then Roblox's new picture of it is
/// asked for every two seconds until it is another than the one shown (twenty seconds at most).
pub(super) fn save_pic(r: &mut Root, cx: &mut Context<Root>) {
    let Some((_, user, cookie)) = friends::signed(r).filter(|(_, u, c)| !c.is_empty() && *u == r.avatar.of) else { return };
    let Some(p) = r.avatar.pic.as_mut() else { return };
    let Some(Ok(had)) = &p.looks else { return };
    let Some(look) = (0..2).map(|k| p.set[k]).find(|l| *l != had[usize::from(l.kind - 1)]) else { return };
    if p.saving {
        p.again = true;
        return;
    }
    p.saving = true;
    p.again = false;
    r.avatar.refused = None;
    let old_pic = p.pics[usize::from(look.kind - 1)].clone();
    cx.notify();
    let rx = crate::requests::set_picture_look(cookie, look);
    reply(rx, cx, move |r, done, cx| {
        if r.avatar.of != user {
            return;
        }
        let Some(p) = r.avatar.pic.as_mut() else { return };
        p.saving = false;
        let k = usize::from(look.kind - 1);
        match done {
            Ok(()) => {
                if let Some(Ok(had)) = p.looks.as_mut() {
                    had[k] = look;
                }
                p.saved_at = Some(std::time::Instant::now());
                p.redrawing[k] = true;
                face_changed(r, user);
                let rx = roblox::run(move || -> Result<String, String> {
                    let mut now = String::new();
                    for _ in 0..10 {
                        std::thread::sleep(std::time::Duration::from_secs(2));
                        now = roblox::picture_now(user, look.kind);
                        if !now.is_empty() && now != old_pic {
                            break;
                        }
                    }
                    Ok(now)
                });
                reply(rx, cx, move |r, got, cx| {
                    if r.avatar.of != user {
                        return;
                    }
                    if let Some(p) = r.avatar.pic.as_mut() {
                        p.redrawing[k] = false;
                        if let Ok(url) = got {
                            if !url.is_empty() {
                                p.pics[k] = url;
                            }
                        }
                    }
                    // (Roblox has drawn the new one now: anything that read the old one meanwhile asks again.)
                    face_changed(r, user);
                    cx.notify();
                });
                // ("Saved" goes after a moment.)
                cx.spawn(async move |this, cx| {
                    cx.background_executor().timer(std::time::Duration::from_millis(2600)).await;
                    let _ = this.update(cx, |_, cx| cx.notify());
                })
                .detach();
            }
            Err(why) => {
                // (What Roblox refused goes back to what it has.)
                if let Some(Ok(had)) = &p.looks {
                    p.set[k] = had[k];
                }
                r.avatar.refused = Some(if why.is_empty() { "Roblox".into() } else { why });
            }
        }
        let again = r.avatar.pic.as_mut().is_some_and(|p| std::mem::take(&mut p.again));
        if again {
            save_pic(r, cx);
        }
        cx.notify();
    });
}

/// Roblox's picture of the kind shown, big: the headshot in a circle as Roblox shows it, the full body whole; a word
/// over it while Roblox draws a new one.
pub(super) fn pic_stage(root: &Root, side: f32, cx: &mut Context<Root>) -> Div {
    let Some(p) = &root.avatar.pic else { return div() };
    let k = usize::from(p.kind - 1);
    let url = &p.pics[k];
    let shown = (!url.is_empty()).then(|| images::pic_pair(url, side, side, cx)).flatten();
    let head = p.kind == 1;
    let inner = if head { (side * 0.78).floor() } else { side };
    let pic = div()
        .size(px(inner))
        .flex_none()
        .when(head, |d| d.rounded_full().overflow_hidden().bg(c(RAISED_2)))
        .flex()
        .items_center()
        .justify_center()
        .map(|d| match shown {
            Some((src, key)) => d.child(fade_in(img(src).size(px(inner)).object_fit(ObjectFit::Contain), &key)),
            None => d.child(spinner(18., c(MUTED))),
        });
    div()
        .relative()
        .flex_none()
        .w(px(side))
        .h(px(side))
        .rounded(px(R_M))
        .overflow_hidden()
        .bg(c(INSET))
        .flex()
        .items_center()
        .justify_center()
        .child(pic)
        .when(p.redrawing[k], |d| d.child(stage_note(root.tr("av.pic.redrawing"), true)))
}

/// A camera setting's value in words: the field of view and turn in degrees, the distance in per cent.
pub(super) fn pic_words(part: usize, v: f64) -> String {
    match part {
        0 => format!("{v:.0}°"),
        1 if v.abs() < 0.5 => "0°".into(),
        1 => format!("{v:+.0}°"),
        _ => format!("{:.0}%", v * 100.),
    }
}

/// Beside the picture: Back and the title, what saving is doing; which picture; its own camera on or Roblox's; the
/// emote it is posed in (or the emotes owned to pick one); the camera's sliders; Reset.
pub(super) fn pic_panel(root: &Root, w: f32, cx: &mut Context<Root>) -> Div {
    let av = &root.avatar;
    let Some(p) = &av.pic else { return div() };
    let k = usize::from(p.kind - 1);
    let look = p.set[k];
    let ready = matches!(p.looks, Some(Ok(_)));
    let status: Option<Div> = if p.saving {
        Some(div().flex().items_center().gap(px(6.)).text_size(px(T_S)).text_color(c(TEXT_2)).child(spinner(12., c(TEXT_2))).child(root.tr("av.fit.saving")))
    } else if p.saved_at.is_some_and(|t| t.elapsed().as_secs_f32() < 2.5) {
        Some(div().flex().items_center().gap(px(6.)).text_size(px(T_S)).text_color(c(OK)).child(icon("check", 13., c(OK))).child(root.tr("av.fit.saved")))
    } else {
        None
    };
    let head = div()
        .flex()
        .items_center()
        .gap(px(10.))
        .child(Button::new("pic-back", root.tr("av.back")).icon("chevronLeft").small().quiet().on_click(cx.listener(|r, _, _, cx| close_pic(r, cx))))
        .child(div().flex_1().min_w_0().truncate().text_size(px(T_GROUP)).font_weight(FontWeight::SEMIBOLD).child(root.tr("av.pic.open")))
        .children(status);
    let this = cx.entity().downgrade();
    let kinds = Segmented::new("pic-kind", p.kind.to_string()).item("1", root.tr("av.pic.headshot")).item("2", root.tr("av.pic.body")).on_select(move |v, _, cx| {
        let kind: u8 = if v.parse::<u8>().unwrap_or(1) == 2 { 2 } else { 1 };
        let _ = this.update(cx, |r, cx| {
            save_pic(r, cx);
            if let Some(p) = r.avatar.pic.as_mut() {
                p.kind = kind;
            }
            cx.notify();
        });
    });
    let mut panel = surface()
        .w(px(w))
        .flex_none()
        .p(px(18.))
        .flex()
        .flex_col()
        .gap(px(16.))
        .child(head)
        .when_some(av.refused.clone(), |d, why| d.child(div().text_size(px(T_S)).text_color(c(WARN)).child(root.i18n.tv("av.refused", &[("why", &why)]))))
        .child(div().flex().child(kinds));
    match &p.looks {
        None => return panel.child(div().flex().items_center().gap(px(8.)).text_size(px(T_M)).text_color(c(MUTED)).child(spinner(14., c(MUTED))).child(root.tr("av.loading"))),
        Some(Err(why)) => {
            return panel.child(div().text_size(px(T_M)).text_color(c(MUTED)).child(root.i18n.tv("av.failed", &[("why", crate::net::why_words(&root.i18n, why).as_str())])));
        }
        Some(Ok(_)) => {}
    }

    // Its own camera, or Roblox's.
    panel = panel.child(
        div()
            .flex()
            .items_center()
            .gap(px(10.))
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .flex()
                    .flex_col()
                    .gap(px(2.))
                    .child(div().text_size(px(T_M)).font_weight(FontWeight::SEMIBOLD).child(root.tr("av.pic.own")))
                    .child(div().text_size(px(T_S)).text_color(c(MUTED)).child(root.tr(if look.custom() { "av.pic.ownOn" } else { "av.pic.ownOff" }))),
            )
            .child(Switch::new("pic-own", look.custom()).disabled(!ready || p.saving).on_toggle(cx.listener(|r, on: &bool, _, cx| {
                let on = *on;
                set_pic(r, cx, |l| l.distance = if on { 1. } else { -1. });
            }))),
    );

    // The emote it stands in: the one set, or those owned to pick from. (Roblox poses the headshot only with its own
    // camera on; the full body either way.)
    let posable = look.kind == 2 || look.custom();
    let emote_head = div().flex().items_baseline().gap(px(8.)).child(div().text_size(px(T_M)).font_weight(FontWeight::SEMIBOLD).child(root.tr("av.pic.emote"))).child(div().text_size(px(T_S)).text_color(c(MUTED)).child(root.tr("av.pic.emoteHow")));
    let owned: &[Owned] = match &p.emotes {
        Some(Ok(list)) => list,
        _ => &[],
    };
    let emote_body: AnyElement = if look.emote != 0 {
        let it = owned.iter().find(|o| o.id == look.emote);
        let wheel = match &av.got {
            Some(Ok(a)) => a.emotes.iter().find(|e| e.id == look.emote).map(|e| (e.name.clone(), e.pic.clone())),
            _ => None,
        };
        let (name, url) = it.map(|o| (o.name.clone(), o.pic.clone())).or(wheel).unwrap_or_else(|| (format!("#{}", look.emote), String::new()));
        div()
            .p(px(10.))
            .rounded(px(R_M))
            .border_1()
            .border_color(c(LINE))
            .bg(ca(WHITE, 0.025))
            .flex()
            .items_center()
            .gap(px(10.))
            .child(div().size(px(44.)).flex_none().rounded(px(R_M)).overflow_hidden().bg(c(RAISED_2)).flex().items_center().justify_center().when_some(picture(&url, cx), |d, pic| d.child(img(pic).size_full().object_fit(ObjectFit::Contain))))
            .child(div().flex_1().min_w_0().text_size(px(T_M)).font_weight(FontWeight::SEMIBOLD).truncate().child(name))
            .child(IconButton::new("pic-emote-off", "x").size(H_S).disabled(p.saving).tip(root.tr("av.pic.emoteOff")).on_click(cx.listener(|r, _, _, cx| set_pic(r, cx, |l| l.emote = 0))))
            .into_any_element()
    } else {
        match &p.emotes {
            None => div().flex().items_center().gap(px(8.)).text_size(px(T_S)).text_color(c(MUTED)).child(spinner(12., c(MUTED))).child(root.tr("av.loading")).into_any_element(),
            Some(Err(why)) => div().text_size(px(T_S)).text_color(c(MUTED)).child(root.i18n.tv("av.failed", &[("why", crate::net::why_words(&root.i18n, why).as_str())])).into_any_element(),
            Some(Ok(list)) if list.is_empty() => div().text_size(px(T_S)).text_color(c(MUTED)).child(root.tr("av.pic.noEmotes")).into_any_element(),
            Some(Ok(list)) => {
                // (Three or four to a row, as the panel is wide.)
                let gap = 8.;
                let cols = ((w - 36. + gap) / (84. + gap)).floor().max(3.);
                let tile = ((w - 36. - gap * (cols - 1.)) / cols).floor();
                let shown = if p.all_emotes { list.len() } else { list.len().min(PIC_EMOTES_FIRST) };
                let tiles = list[..shown].iter().map(|o| {
                    let id = o.id;
                    pick_tile(("pic-emote", (id as u64 % 1_000_000_007) as usize), tile, &o.pic, None, o.name.clone(), None, false, cx)
                        .when(!p.saving, |d| d.on_click(cx.listener(move |r, _, _, cx| set_pic(r, cx, |l| l.emote = id))))
                        .into_any_element()
                });
                div()
                    .flex()
                    .flex_col()
                    .gap(px(10.))
                    .child(div().flex().flex_wrap().gap(px(gap)).children(tiles))
                    .when(list.len() > PIC_EMOTES_FIRST && !p.all_emotes, |d| {
                        d.child(div().flex().child(Button::new("pic-emotes-all", root.i18n.tv("av.pic.allEmotes", &[("n", &list.len().to_string())])).small().quiet().on_click(cx.listener(|r, _, _, cx| {
                            if let Some(p) = r.avatar.pic.as_mut() {
                                p.all_emotes = true;
                            }
                            cx.notify();
                        }))))
                    })
                    .into_any_element()
            }
        }
    };
    // (An R6 body has no joints to pose: Roblox draws it standing whatever emote is set, so that is said.)
    let r6 = matches!(&av.got, Some(Ok(a)) if a.rig != "R15");
    panel = panel.child(div().flex().flex_col().gap(px(10.)).when(!posable, |d| d.opacity(0.45)).child(emote_head).when(r6 && posable, |d| d.child(div().text_size(px(T_S)).text_color(c(WARN)).child(root.tr("av.pic.r6")))).child(if posable { emote_body } else { div().text_size(px(T_S)).text_color(c(MUTED)).child(root.tr("av.pic.emoteNeedsOwn")).into_any_element() }));

    // The camera: field of view, turn, and (the headshot's) distance; each slider's middle Roblox's own setting.
    let bounds = roblox::picture_bounds(look.kind);
    let parts: Vec<usize> = if look.kind == 1 { vec![0, 1, 2] } else { vec![0, 1] };
    let mut camera = div().flex().flex_col().gap(px(12.)).child(div().text_size(px(T_M)).font_weight(FontWeight::SEMIBOLD).child(root.tr("av.pic.camera")));
    for part in parts {
        let (lo, hi) = bounds[part];
        let mid = [30., 0., 1.][part];
        let v = [look.fov, look.turn, if look.custom() { look.distance } else { 1. }][part];
        let label = root.tr(["av.pic.fov", "av.pic.turn", "av.pic.distance"][part]);
        let slider = fit_slider(part, true, None, slider_at(v, lo, mid, hi, false), pic_words(part, v), !look.custom() || p.saving, cx, move |r, s, cx| {
            let v = slider_value(s, lo, mid, hi, false);
            set_pic(r, cx, |l| match part {
                0 => l.fov = v,
                1 => l.turn = v,
                _ => l.distance = v,
            });
        });
        camera = camera.child(div().flex().flex_col().gap(px(4.)).child(div().text_size(px(T_S)).text_color(c(TEXT_2)).child(label)).child(slider));
    }
    if !look.custom() {
        camera = camera.child(div().text_size(px(T_S)).text_color(c(MUTED)).child(root.tr("av.pic.cameraNeedsOwn")));
    }
    let changed = look != PIC_PLAIN[k];
    panel
        .child(camera)
        .child(
            div()
                .flex()
                .items_center()
                .justify_between()
                .gap(px(10.))
                .child(div().flex_1().min_w_0().text_size(px(T_S)).line_height(px(18.)).text_color(c(MUTED)).child(root.tr("av.pic.how")))
                .child(Button::new("pic-reset", root.tr("av.fit.resetOne")).icon("refresh").small().disabled(!changed || p.saving).on_click(cx.listener(move |r, _, _, cx| {
                    let plain = PIC_PLAIN[k];
                    set_pic(r, cx, |l| *l = plain);
                }))),
        )
}

