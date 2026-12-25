// ───────────────────────── one more thing worn, by its name or number ─────────────────────────
use super::*;

/// The box under Wearing, made the first time the Avatar view shows. Typing asks once for what the account owns (to
/// find a thing by its name); Enter puts on the number typed, or the first thing found by the name.
pub fn settle(r: &mut Root, window: &mut Window, cx: &mut Context<Root>) {
    if r.avatar.add_box.is_some() || r.page != crate::pages::Page::Games || r.games.view != crate::pages::games::View::Avatar {
        return;
    }
    let e = cx.new(|cx| InputState::new(window, cx).placeholder(r.tr("av.add.hint")));
    cx.subscribe_in(&e, window, |r: &mut Root, e, ev: &InputEvent, window, cx| match ev {
        InputEvent::PressEnter { .. } => {
            let words = e.read(cx).value().trim().to_string();
            let id = match words.parse::<i64>() {
                Ok(id) if id > 0 => Some(id),
                _ => add_matches(r, &words).first().map(|o| o.id),
            };
            if let Some(id) = id {
                r.avatar.add_said = None;
                change(r, Change::Add(id), cx);
                e.update(cx, |st, cx| st.set_value("", window, cx));
            }
            cx.notify();
        }
        InputEvent::Change => {
            r.avatar.add_said = None;
            want_owned(r, cx);
            cx.notify();
        }
        _ => {}
    })
    .detach();
    r.avatar.add_box = Some(e);
}

/// What the account owns that can be worn, asked once (a name typed in the box); again at the next key after a failure.
pub(super) fn want_owned(r: &mut Root, cx: &mut Context<Root>) {
    if matches!(r.avatar.add_owned, Some(Ok(_))) || r.avatar.add_loading {
        return;
    }
    let Some((_, user, cookie)) = friends::signed(r).filter(|(_, u, c)| !c.is_empty() && *u == r.avatar.of) else { return };
    let words = r.avatar.add_box.as_ref().map(|e| input_text(e, cx)).unwrap_or_default();
    if words.trim().is_empty() || words.trim().parse::<i64>().is_ok() {
        return;
    }
    r.avatar.add_loading = true;
    let rx = crate::requests::owned_wearables(cookie, user);
    reply(rx, cx, move |r, got, cx| {
        if r.avatar.of != user {
            return;
        }
        r.avatar.add_loading = false;
        r.avatar.add_owned = Some(got);
        cx.notify();
    });
}

/// The things owned whose name holds the words, not worn already (eight at most).
pub(super) fn add_matches<'a>(r: &'a Root, words: &str) -> Vec<&'a Owned> {
    let words = words.trim().to_lowercase();
    let (Some(Ok(owned)), false) = (&r.avatar.add_owned, words.is_empty()) else { return Vec::new() };
    let worn: Vec<i64> = match &r.avatar.got {
        Some(Ok(a)) => a.items.iter().map(|i| i.id).collect(),
        _ => Vec::new(),
    };
    owned.iter().filter(|o| !worn.contains(&o.id) && o.name.to_lowercase().contains(&words)).take(8).collect()
}

/// The box, the counts beside it, and under it: what was found by the name typed (a click puts it on), the number to
/// press Enter on, or why Roblox didn't put the last one on.
pub(super) fn add_box(root: &Root, _a: &Avatar, w: f32, counts: Div, cx: &mut Context<Root>) -> Div {
    let av = &root.avatar;
    let Some(e) = &av.add_box else { return div().child(counts) };
    let words = input_text(e, cx).trim().to_string();
    let id = words.parse::<i64>().ok().filter(|n| *n > 0);
    let busy = av.busy.is_some();
    let below: Option<AnyElement> = if let Some(why) = &av.add_said {
        Some(div().text_size(px(T_S)).text_color(c(WARN)).child(root.tr(&format!("av.add.err.{why}"))).into_any_element())
    } else if words.is_empty() {
        None
    } else if let Some(id) = id {
        Some(div().text_size(px(T_S)).text_color(c(MUTED)).child(root.i18n.tv("av.add.byId", &[("id", &id.to_string())])).into_any_element())
    } else if av.add_loading || av.add_owned.is_none() {
        Some(div().flex().items_center().gap(px(8.)).text_size(px(T_S)).text_color(c(MUTED)).child(spinner(12., c(MUTED))).child(root.tr("av.loading")).into_any_element())
    } else if let Some(Err(why)) = &av.add_owned {
        Some(div().text_size(px(T_S)).text_color(c(MUTED)).child(root.i18n.tv("av.failed", &[("why", crate::net::why_words(&root.i18n, why).as_str())])).into_any_element())
    } else {
        let found = add_matches(root, &words);
        if found.is_empty() {
            Some(div().text_size(px(T_S)).text_color(c(MUTED)).child(root.tr("av.add.none")).into_any_element())
        } else {
            let rows = found.into_iter().map(|o| {
                let id = o.id;
                let pic = (!o.pic.is_empty()).then(|| images::pic_sq(&o.pic, 32., cx)).flatten();
                hot(("av-add-row", (id as u64 % 1_000_000_007) as usize))
                    .h(px(44.))
                    .px(px(8.))
                    .flex()
                    .items_center()
                    .gap(px(10.))
                    .rounded(px(R_S))
                    .when(busy, |d| d.opacity(0.5))
                    .child(div().size(px(32.)).flex_none().rounded(px(R_S)).overflow_hidden().bg(c(RAISED_2)).when_some(pic, |d, p| d.child(img(p).size_full().object_fit(ObjectFit::Contain))))
                    .child(div().flex_1().min_w_0().text_size(px(T_M)).truncate().child(o.name.clone()))
                    .child(icon("plus", 14., c(MUTED)))
                    .when(!busy, |d| {
                        d.on_click(cx.listener(move |r, _, window, cx| {
                            r.avatar.add_said = None;
                            change(r, Change::Add(id), cx);
                            if let Some(b) = r.avatar.add_box.clone() {
                                b.update(cx, |st, cx| st.set_value("", window, cx));
                            }
                        }))
                    })
                    .into_any_element()
            });
            Some(div().p(px(4.)).rounded(px(R_L)).border_1().border_color(c(LINE)).bg(c(RAISED)).flex().flex_col().children(rows).into_any_element())
        }
    };
    div()
        .flex()
        .flex_col()
        .gap(px(8.))
        .child(div().flex().flex_wrap().items_center().gap(px(12.)).child(div().w(px(w)).child(field(e, Some("plus")))).child(counts))
        .when_some(below, |d, b| d.child(div().w(px(w)).child(b)))
}
