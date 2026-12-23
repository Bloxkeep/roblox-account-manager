// ───────────────────────── drawing ─────────────────────────
use super::*;
use super::form_boxes::fill;

/// A change to the form from a click; the open step's boxes follow what the step now is, and the game's dots too.
pub(super) fn edit(cx: &mut Context<Root>, f: impl Fn(&mut Form) + 'static) -> impl Fn(&ClickEvent, &mut Window, &mut App) + 'static {
    cx.listener(move |r, _, window, cx| {
        if let Some(form) = r.auto.macro_form.as_mut() {
            form.error = None;
            f(form);
            fill(form, window, cx);
        }
        push_game(r);
        cx.notify();
    })
}

/// A row of choices; one that can't be picked now is dimmed.
pub(super) fn pick(cx: &mut Context<Root>, key: &'static str, items: Vec<(String, String, bool)>, selected: &str, f: impl Fn(&mut Form, &str) + 'static) -> Div {
    let f = Rc::new(f);
    let mut row = div().relative().flex().flex_wrap().gap(px(6.)).child(flow_from(key));
    for (i, (value, label, live)) in items.into_iter().enumerate() {
        let on = value == selected;
        let f = f.clone();
        row = row.child(flow_pill((key, i), on, live).child(label).when(live, |d| d.on_click(edit(cx, move |form| f(form, &value)))));
    }
    row.child(flow_to())
}

/// A row of choices that change the step at `i`.
pub(super) fn step_pick(cx: &mut Context<Root>, key: &'static str, i: usize, items: Vec<(String, String)>, selected: &str, f: impl Fn(&mut StepDoc, &str) + 'static) -> Div {
    pick(cx, key, items.into_iter().map(|(v, l)| (v, l, true)).collect(), selected, move |form, v| {
        if let Some(st) = form.step_mut(i) {
            f(st, v);
        }
    })
}

pub(super) fn section(title: String, body: impl IntoElement) -> Div {
    div().flex().flex_col().gap(px(8.)).child(div().text_size(px(T_M)).font_weight(FontWeight::SEMIBOLD).text_color(c(TEXT_2)).child(title)).child(body)
}

pub(super) fn lab(label: String, body: impl IntoElement) -> Div {
    div().flex().flex_col().gap(px(6.)).child(div().text_size(px(T_S)).text_color(c(MUTED)).child(label)).child(body)
}

pub(super) fn bad_line(t: String, warn: bool) -> Div {
    let tone = if warn { c(WARN) } else { c(BAD) };
    div().flex().items_start().gap(px(7.)).text_size(px(T_S)).line_height(px(17.)).text_color(tone).child(icon("alert", 13., tone).mt(px(2.))).child(div().min_w_0().child(t))
}

/// A section of the editor: a calm panel on the page, a hairline round it (the preset editor's).
/// The page's sides (the Accounts page's).
pub(super) const SIDE: f32 = 24.;

pub(super) fn card() -> Div {
    block_of(R_L, crate::kit::block_ground()).p(px(20.)).flex().flex_col().gap(px(18.))
}

pub(super) fn swatch(hex: &str, size: f32) -> Div {
    div().size(px(size)).flex_none().rounded(px(R_XS)).bg(hex_c(hex)).border_1().border_color(ca(WHITE, 0.2))
}

/// The key a step presses: chosen from the list, or the next key pressed in the "Press a key" box.
pub(super) fn key_box(root: &Root, f: &Form, i: usize, path: &'static str, mouse: bool, cx: &mut Context<Root>) -> (Div, Option<Div>) {
    let t = |k: &str| root.tr(k);
    let cur = f.steps().get(i).and_then(|st| val(&f.m, st.val(path))).and_then(|v| v.text().map(str::to_string)).unwrap_or_default();
    let shown = if cur.is_empty() { "—".to_string() } else { key_name(root, &cur) };
    let list = hot("mf-key-btn")
        .h(px(H_M))
        .min_w(px(84.))
        .px(px(12.))
        .flex()
        .items_center()
        .gap(px(8.))
        .rounded(px(R_M))
        .border_1()
        .tones(c(RAISED), c(RAISED_2))
        .edge(ca(WHITE, if f.keys { 0.3 } else { 0.1 }), ca(WHITE, 0.3))
        .cursor_pointer()
        .text_size(px(T_M))
        .font_weight(FontWeight::SEMIBOLD)
        .child(div().flex_1().child(shown))
        .child(icon(if f.keys { "chevronUp" } else { "chevronDown" }, 14., c(MUTED)))
        .on_click(edit(cx, |form| {
            form.keys = !form.keys;
            form.capture = false;
        }));
    let listening = f.capture;
    let cap = div()
        .id("mf-key-cap")
        .track_focus(&f.key_focus)
        .h(px(H_M))
        .px(px(12.))
        .flex()
        .items_center()
        .gap(px(8.))
        .rounded(px(R_M))
        .border_1()
        .border_color(if listening { ca(FACE, 0.85) } else { ca(WHITE, 0.1) })
        .bg(if listening { ca(FACE, 0.1) } else { c(RAISED) })
        .cursor_pointer()
        .text_size(px(T_M))
        .font_weight(FontWeight::SEMIBOLD)
        .text_color(if listening { c(FACE) } else { c(TEXT_2) })
        .child(icon("keyboard", 15., if listening { c(FACE) } else { c(MUTED) }))
        .child(t(if listening { "macro.f.pressing" } else { "macro.f.press" }))
        .tooltip({
            let tip: SharedString = t("macro.f.pressTip").into();
            move |_, cx| cx.new(|_| Tip(tip.clone())).into()
        })
        .on_click(cx.listener(|r, _, window, cx| {
            if let Some(f) = r.auto.macro_form.as_mut() {
                f.capture = !f.capture;
                f.keys = false;
                if f.capture {
                    window.focus(&f.key_focus, cx);
                }
            }
            cx.notify();
        }))
        .on_key_down(cx.listener(move |r, e: &KeyDownEvent, window, cx| {
            if !r.auto.macro_form.as_ref().is_some_and(|f| f.capture) {
                return;
            }
            cx.stop_propagation();
            let bad = r.tr("macro.f.badKey");
            let Some(f) = r.auto.macro_form.as_mut() else { return };
            match key_from(&e.keystroke.key) {
                Some(k) => {
                    f.put_val(i, path, OptVal::One(Val::Text(k)));
                    f.capture = false;
                    f.error = None;
                    fill(f, window, cx);
                }
                None => f.error = Some(bad),
            }
            cx.notify();
        }));
    let row = div().flex().items_center().gap(px(8.)).child(list).child(cap);
    let under = f.keys.then(|| {
        let mut keys = all_keys();
        if mouse {
            keys.extend(MOUSE_KEYS.iter().map(|k| k.to_string()));
        }
        let mut grid = div().flex().flex_wrap().gap(px(4.));
        for (n, k) in keys.into_iter().enumerate() {
            let on = k == cur;
            let label = key_name(root, &k);
            grid = grid.child(
                hot(("mf-key", n))
                    .h(px(H_M))
                    .min_w(px(34.))
                    .px(px(8.))
                    .flex()
                    .items_center()
                    .justify_center()
                    .rounded(px(R_S))
                    .map(|d| if on { d.tones(c(FACE), c(FACE_HI)).text_color(crate::theme::on_text()) } else { d.tones(ca(WHITE, 0.05), ca(WHITE, 0.12)).text_color(c(TEXT_2)) })
                    .cursor_pointer()
                    .text_size(px(T_S))
                    .font_weight(FontWeight::SEMIBOLD)
                    .child(label)
                    .on_click(edit(cx, move |form| {
                        form.put_val(i, path, OptVal::One(Val::Text(k.clone())));
                        form.keys = false;
                    })),
            );
        }
        grid
    });
    (lab(t("macro.f.key"), row), under)
}

/// Where the step looks: anywhere (or at its point), in one of the areas, or in a new one.
pub(super) fn where_row(root: &Root, f: &Form, i: usize, st: &StepDoc, path: &'static str, with_point: bool, cx: &mut Context<Root>) -> Div {
    let n = (i + 1).to_string();
    let cur = match st.region_at(path) {
        Some(Region::Area(a)) if a.starts_with('@') => a.to_string(),
        _ => if with_point { "point" } else { "anywhere" }.to_string(),
    };
    let mut items = vec![if with_point { ("point".to_string(), root.i18n.tv("macro.s.atPoint", &[("n", &n)]), true) } else { ("anywhere".to_string(), root.tr("macro.s.anywhere"), true) }];
    for a in &f.m.areas {
        items.push((format!("@{}", a.name), root.i18n.tv("macro.s.inArea", &[("area", &a.label)]), true));
    }
    if cur.starts_with('@') && !items.iter().any(|(v, _, _)| *v == cur) {
        items.push((cur.clone(), root.i18n.tv("macro.s.inArea", &[("area", &root.tr("macro.s.gone"))]), true));
    }
    items.push(("new".into(), root.tr("macro.area.newIn"), f.m.areas.len() < MAX_AREAS));
    let full = root.i18n.tv("macro.area.full", &[("n", &MAX_AREAS.to_string())]);
    lab(root.tr("macro.e.whereL"), pick(cx, "mf-where", items, &cur, move |form, v| form.set_region(i, path, v, &full)))
}

/// Shows or goes away.
pub(super) fn shows_row(root: &Root, st: &StepDoc, i: usize, path: &'static str, cx: &mut Context<Root>) -> Div {
    let flag = |st: &StepDoc| match path.strip_prefix("test.") {
        Some(f) => st.test.as_ref().and_then(|t| t.flag(f)),
        None => st.flag(path),
    };
    let gone = flag(st) == Some(true);
    lab(
        root.tr("macro.e.showsL"),
        step_pick(cx, "mf-shows", i, vec![("shows".into(), root.tr("macro.e.shows")), ("gone".into(), root.tr("macro.e.gone"))], if gone { "gone" } else { "shows" }, move |st, v| match path.strip_prefix("test.") {
            Some(f) => st.test.get_or_insert_with(TestDoc::default).set_flag(f, Some(v == "gone")),
            None => st.set_flag(path, Some(v == "gone")),
        }),
    )
}

/// A text to look for, or any word the player ticks in a list setting (once the panel has one).
pub(super) fn words_row(root: &Root, f: &Form, st: &StepDoc, i: usize, path: &'static str, cx: &mut Context<Root>) -> Option<Div> {
    let words = words_ref(st.words_at(path)).to_string();
    let lists: Vec<&OptionDoc> = f.m.options.iter().filter(|o| o.kind == "list").collect();
    if lists.is_empty() && words.is_empty() {
        return None;
    }
    let mut items = vec![(String::new(), root.tr("macro.e.thisText"))];
    items.extend(lists.iter().map(|o| (format!("${}", o.name), root.i18n.tv("macro.e.oneOf", &[("name", &o.label)]))));
    Some(lab(
        root.tr("macro.e.readL"),
        step_pick(cx, "mf-words", i, items, &words, move |st, v| st.set_words(path, (!v.is_empty()).then(|| Words::Setting(v.to_string())))),
    ))
}

/// A picture step's picture: its thumbnail and the button that cuts it from the still.
pub(super) fn pic_row(root: &Root, f: &Form, i: usize, st: &StepDoc, path: &'static str, cx: &mut Context<Root>) -> Div {
    let b64 = txt(st, path);
    let image = thumb(f, &b64, cx);
    let cutting = f.cutting == Some(i);
    let label = if cutting {
        "macro.e.cutting"
    } else if b64.is_empty() {
        "macro.e.cut"
    } else {
        "macro.e.recut"
    };
    lab(
        root.tr("macro.e.thePic"),
        div()
            .flex()
            .items_center()
            .gap(px(10.))
            .child(
                div()
                    .w(px(96.))
                    .h(px(48.))
                    .flex_none()
                    .flex()
                    .items_center()
                    .justify_center()
                    .rounded(px(R_S))
                    .bg(c(INSET))
                    .border_1()
                    .border_color(c(LINE))
                    .overflow_hidden()
                    .map(|d| match image {
                        Some(p) => d.child(img(p).size_full().object_fit(ObjectFit::Contain)),
                        None => d.child(icon("image", 18., c(DIM))),
                    }),
            )
            .child(Button::new("mf-cut", root.tr(label)).icon("image").small().map(|b| if cutting { b.tint() } else { b }).on_click(cx.listener(move |r, _, window, cx| start_cut(r, i, window, cx)))),
    )
}

/// A counter by what the panel calls it (for an If, the panel's settings too), or New name…: its name and what the
/// panel calls it, typed under the row.
pub(super) fn counter_pick(root: &Root, f: &Form, i: usize, path: &'static str, with_settings: bool, cx: &mut Context<Root>) -> (Div, Option<Div>) {
    let t = |k: &str| root.tr(k);
    let m = &f.m;
    let cur = f.steps().get(i).map(|st| txt(st, path)).unwrap_or_default();
    let mut items: Vec<(String, String)> = f.counters().into_iter().map(|c| {
        let label = counter_name(m, &c).to_string();
        (c, label)
    }).collect();
    if with_settings {
        items.extend(m.options.iter().filter(|o| matches!(o.kind.as_str(), "check" | "choice" | "number")).map(|o| (o.name.clone(), o.label.clone())));
    }
    if !cur.is_empty() && !items.iter().any(|(k, _)| *k == cur) {
        items.insert(0, (cur.clone(), counter_name(m, &cur).to_string()));
    }
    let naming = f.naming == Some((i, path));
    // (A step has one such row, but its pills' ids are every step's: the row's key tells them apart.)
    let mut row = div().relative().flex().flex_wrap().gap(px(6.)).child(flow_from(SharedString::from(format!("mf-ctr-{i}-{path}"))));
    for (n, (name, label)) in items.into_iter().enumerate() {
        let on = !naming && name == cur;
        row = row.child(flow_pill(("mf-ctr", n), on, true).child(label).on_click(edit(cx, move |form| {
            form.naming = None;
            if let Some(st) = form.step_mut(i) {
                put(st, path, name.as_str());
            }
        })));
    }
    row = row.child(flow_pill("mf-ctr-new", naming, true).gap(px(6.)).child(icon("plus", 13., if naming { crate::theme::on_text() } else { c(TEXT_2) })).child(t("macro.counter.new")).on_click(cx.listener(
        move |r, _, window, cx| {
            if let Some(f) = r.auto.macro_form.as_mut() {
                f.naming = if f.naming == Some((i, path)) { None } else { Some((i, path)) };
                if f.naming.is_some() {
                    set_box(&f.counter_name, String::new(), window, cx);
                    set_box(&f.counter_label, String::new(), window, cx);
                    f.counter_name.update(cx, |b, cx| b.focus(window, cx));
                }
            }
            cx.notify();
        },
    ))).child(flow_to());
    let new_row = naming.then(|| {
        let typed = text(&f.counter_name, cx);
        let bad = !typed.is_empty() && !counter_ok(&typed);
        let dup = !typed.is_empty() && f.counters().iter().any(|c| *c == typed);
        div()
            .flex()
            .flex_wrap()
            .items_end()
            .gap_x(px(14.))
            .gap_y(px(8.))
            .p(px(12.))
            .rounded(px(R_M))
            .bg(ca(WHITE, 0.04))
            .child(lab(t("macro.e.counterL"), field(&f.counter_name, None).h(px(H_M)).w(px(150.))))
            .child(lab(t("macro.counter.label"), field(&f.counter_label, None).h(px(H_M)).w(px(180.))))
            // (The two buttons one group: Cancel alone went to a line of its own.)
            .child(div().flex().flex_none().items_center().gap(px(6.)).child(
                Button::new("mf-ctr-add", t("macro.opt.add"))
                    .primary()
                    .small()
                    .disabled(typed.is_empty() || bad || dup)
                    .on_click(cx.listener(move |r, _, window, cx| {
                        let Some(f) = r.auto.macro_form.as_mut() else { return };
                        let (name, label) = (text(&f.counter_name, cx).trim().to_string(), text(&f.counter_label, cx));
                        let res = f.new_counter(&name, &label);
                        let err = res.err().map(|k| r.tr(k));
                        if let Some(f) = r.auto.macro_form.as_mut() {
                            f.error = err;
                            fill(f, window, cx);
                        }
                        cx.notify();
                    })),
            )
            .child(Button::new("mf-ctr-x", t("common.cancel")).quiet().small().on_click(edit(cx, |form| form.naming = None))))
            .child(div().w_full().text_size(px(T_S)).text_color(if bad || dup { c(BAD) } else { c(MUTED) }).child(t(if dup { "macro.counter.taken" } else { "macro.counter.nameHint" })))
    });
    (lab(t("macro.e.counterL"), row), new_row)
}

/// What the open step can be set to: its choices, its boxes, its note, the values the player may change.
pub(super) fn step_body(root: &Root, f: &Form, i: usize, st: &StepDoc, others: &[(String, String)], win: bool, probs: &[&Prob], cx: &mut Context<Root>) -> Div {
    let kind = st.kind.clone();
    let m = &f.m;
    let t = |k: &str| root.tr(k);
    let pairs = |keys: &[&str], pre: &str| -> Vec<(String, String)> { keys.iter().map(|k| (k.to_string(), root.tr(&format!("{pre}{k}")))).collect() };
    let mut row = div().flex().flex_wrap().items_end().gap_x(px(18.)).gap_y(px(12.));
    let mut notes: Vec<String> = Vec::new();
    let mut under: Vec<AnyElement> = Vec::new();
    let test = st.test.clone().unwrap_or_default();
    match kind.as_str() {
        "key" | "down" | "up" => {
            let (k, grid) = key_box(root, f, i, "key", kind != "key", cx);
            row = row.child(k);
            under.extend(grid.map(IntoElement::into_any_element));
        }
        "move" => {
            let repeat = has(st, "repeatKeyMs");
            let mode = if repeat { "repeat" } else if has(st, "ms") { "smooth" } else { "instant" };
            row = row.child(lab(t("macro.glide.mode"), step_pick(cx, "mf-glide", i,
                pairs(&["instant", "smooth", "repeat"], "macro.glide."), mode, |st, mode| {
                    if mode == "instant" {
                        st.ms = None;
                    } else if st.ms.is_none() {
                        st.ms = Some(Val::Num(3000.));
                    }
                    if mode == "repeat" {
                        st.key.get_or_insert_with(|| "F".into());
                        st.repeat_key_ms.get_or_insert(Val::Num(100.));
                    } else {
                        st.key = None;
                        st.repeat_key_ms = None;
                    }
                })));
            if repeat {
                let (k, grid) = key_box(root, f, i, "key", false, cx);
                row = row.child(k);
                under.extend(grid.map(IntoElement::into_any_element));
            }
            if mode != "instant" { notes.push(t("macro.glide.note")); }
        }
        "type" => notes.push(t("macro.typeNote")),
        "click" => {
            let how = if has(st, "holdMs") {
                "hold"
            } else if st.double == Some(true) {
                "double"
            } else {
                "click"
            };
            row = row.child(lab(t("macro.e.howL"), step_pick(cx, "mf-how", i, pairs(&["click", "double", "hold"], "macro.e.how."), how, |st, v| {
                st.double = Some(v == "double");
                if v == "hold" {
                    st.hold_ms.get_or_insert(Val::Num(600.));
                } else {
                    st.hold_ms = None;
                }
            })));
            let b = match st.button.as_deref().unwrap_or_default() {
                "right" => "right",
                "middle" => "middle",
                _ => "left",
            };
            row = row.child(lab(t("macro.e.buttonL"), step_pick(cx, "mf-btn", i, pairs(&["left", "right", "middle"], "macro.s.b."), b, |st, v| st.button = Some(v.to_string()))));
        }
        "camera" => {
            let (dir, amount) = (cam_dir(st), cam_amount(st));
            row = row.child(lab(t("macro.e.dirL"), step_pick(cx, "mf-dir", i, pairs(&["left", "right", "up", "down"], "macro.e.dir."), dir, move |st, v| cam_turn(st, v, amount))));
            row = row.child(lab(t("macro.e.amountL"), step_pick(cx, "mf-amt", i, pairs(&["little", "some", "lot"], "macro.e.amount."), amount, move |st, v| cam_turn(st, dir, v))));
        }
        "scroll" => {
            let up = num(st, "notches") > 0.;
            row = row.child(lab(t("macro.e.dirL"), step_pick(cx, "mf-dir", i, pairs(&["up", "down"], "macro.e.dir."), if up { "up" } else { "down" }, |st, v| {
                let n = num(st, "notches").abs().round().max(1.);
                st.notches = Some(Val::Num(if v == "up" { n } else { -n }));
            })));
        }
        "waitText" => {
            row = row.children(words_row(root, f, st, i, "words", cx)).child(shows_row(root, st, i, "gone", cx)).child(where_row(root, f, i, st, "region", false, cx));
        }
        "waitStill" => row = row.child(where_row(root, f, i, st, "region", false, cx)),
        "clickImage" => {
            row = row.child(pic_row(root, f, i, st, "image", cx)).child(where_row(root, f, i, st, "region", false, cx));
            let b = if st.button.as_deref() == Some("right") { "right" } else { "left" };
            row = row.child(lab(t("macro.e.buttonL"), step_pick(cx, "mf-btn", i, pairs(&["left", "right"], "macro.s.b."), b, |st, v| st.button = Some(v.to_string()))));
        }
        "waitImage" => {
            row = row.child(pic_row(root, f, i, st, "image", cx)).child(shows_row(root, st, i, "gone", cx)).child(where_row(root, f, i, st, "region", false, cx));
        }
        "waitColour" => row = row.child(shows_row(root, st, i, "gone", cx)).child(where_row(root, f, i, st, "region", true, cx)),
        "clickColour" => {
            row = row.child(where_row(root, f, i, st, "region", false, cx));
            let how = if has(st, "eachAfterMs") {
                "each"
            } else if num(st, "repeatUntilGoneMs") > 0. {
                "again"
            } else {
                "once"
            };
            let items = vec![("once".into(), t("macro.e.clickOnce")), ("again".into(), t("macro.e.again")), ("each".into(), t("macro.e.clickEach"))];
            row = row.child(lab(t("macro.e.clickHowL"), step_pick(cx, "mf-each", i, items, how, |st, v| {
                let again = Some(Val::Num(st.repeat_until_gone_ms.as_ref().and_then(Val::num).filter(|x| *x > 0.).unwrap_or(1000.)));
                match v {
                    "each" => {
                        st.each_after_ms = Some(Val::Num(300.));
                        st.repeat_until_gone_ms = again;
                    }
                    "again" => {
                        st.each_after_ms = None;
                        st.repeat_until_gone_ms = again;
                    }
                    _ => {
                        st.each_after_ms = None;
                        st.repeat_until_gone_ms = None;
                    }
                }
            })));
        }
        "follow" => {
            row = row.child(where_row(root, f, i, st, "region", false, cx));
            let b = match st.button.as_deref().unwrap_or_default() {
                "right" => "right",
                "key" => "key",
                _ => "left",
            };
            let items = vec![("left".into(), t("macro.s.b.left")), ("right".into(), t("macro.s.b.right")), ("key".into(), t("macro.e.aKey"))];
            row = row.child(lab(t("macro.e.buttonL"), step_pick(cx, "mf-btn", i, items, b, |st, v| {
                st.button = Some(v.to_string());
                if v == "key" && st.key.as_deref().unwrap_or_default().is_empty() {
                    st.key = Some("Space".into());
                }
            })));
            if b == "key" {
                let (k, grid) = key_box(root, f, i, "key", false, cx);
                row = row.child(k);
                under.extend(grid.map(IntoElement::into_any_element));
            }
            let edges = matches!(st.marker, Some(Marker::Edges(_)));
            let items = vec![("one".into(), t("macro.e.markerOne")), ("edges".into(), t("macro.e.markerEdges"))];
            row = row.child(lab(t("macro.e.markerIsL"), step_pick(cx, "mf-mk", i, items, if edges { "edges" } else { "one" }, |st, v| {
                let edges = matches!(st.marker, Some(Marker::Edges(_)));
                let one = match st.marker.as_ref() {
                    Some(Marker::Edges(e)) => e.left.clone(),
                    Some(Marker::Colour(c)) => c.clone(),
                    _ => "#ffffff".into(),
                };
                if v == "edges" && !edges {
                    st.marker = Some(Marker::Edges(bk_base::macro_doc::Edges { left: one.clone(), right: one, ..Default::default() }));
                } else if v == "one" && edges {
                    st.marker = Some(Marker::Colour(one));
                }
            })));
            let mode = if st.mode.as_deref() == Some("smooth") { "smooth" } else { "onOff" };
            let items = vec![("onOff".into(), t("macro.e.modeOnOff")), ("smooth".into(), t("macro.e.modeSmooth"))];
            row = row.child(lab(t("macro.e.movesL"), step_pick(cx, "mf-mode", i, items, mode, |st, v| st.mode = Some(v.to_string()))));
            let on = st.predict == Some(true);
            under.push(
                Check::new("mf-predict", on)
                    .label(t("macro.e.predict"))
                    .on_toggle(cx.listener(move |r, on: &bool, _, cx| {
                        if let Some(st) = r.auto.macro_form.as_mut().and_then(|f| f.step_mut(i)) {
                            st.predict = Some(*on);
                        }
                        cx.notify();
                    }))
                    .into_any_element(),
            );
            notes.push(t("macro.followNote"));
        }
        "if" | "loopUntil" => {
            let tk = test.kind.clone();
            row = row.child(lab(t("macro.e.checkL"), step_pick(cx, "mf-check", i, pairs(&["image", "text", "colour", "var"], "macro.e.check."), &tk, |st, v| {
                if st.test.as_ref().map(|t| t.kind.as_str()) != Some(v) {
                    st.test = Some(new_test(v));
                }
            })));
            match tk.as_str() {
                "image" => {
                    row = row.child(pic_row(root, f, i, st, "test.image", cx)).child(shows_row(root, st, i, "test.not", cx)).child(where_row(root, f, i, st, "test.region", false, cx));
                }
                "text" => {
                    row = row.children(words_row(root, f, st, i, "test.words", cx)).child(shows_row(root, st, i, "test.not", cx)).child(where_row(root, f, i, st, "test.region", false, cx));
                }
                "colour" => row = row.child(shows_row(root, st, i, "test.not", cx)).child(where_row(root, f, i, st, "test.region", true, cx)),
                _ => {
                    let (pick_row, new_row) = counter_pick(root, f, i, "test.name", true, cx);
                    row = row.child(pick_row);
                    under.extend(new_row.map(IntoElement::into_any_element));
                    let o = m.option(test.name.as_deref().unwrap_or_default());
                    match o.map(|o| o.kind.as_str()) {
                        Some("check") => {
                            let on = test.value.as_ref().and_then(Val::num).is_some_and(|x| x != 0.);
                            let items = vec![("1".into(), t("macro.e.switchOn")), ("0".into(), t("macro.e.switchOff"))];
                            row = row.child(lab(t("macro.e.valueL"), step_pick(cx, "mf-sw", i, items, if on { "1" } else { "0" }, |st, v| {
                                let t = st.test.get_or_insert_with(TestDoc::default);
                                t.op = Some("=".into());
                                t.value = Some(Val::Num(if v == "1" { 1. } else { 0. }));
                            })));
                        }
                        Some("choice") => {
                            let items: Vec<(String, String)> = o.and_then(|o| o.choices.as_ref()).map(|l| l.iter().map(|c| (c.clone(), c.clone())).collect()).unwrap_or_default();
                            let cur = test.value.as_ref().and_then(Val::text).unwrap_or_default().to_string();
                            row = row.child(lab(t("macro.e.valueL"), step_pick(cx, "mf-choice", i, items, &cur, |st, v| {
                                let t = st.test.get_or_insert_with(TestDoc::default);
                                t.op = Some("=".into());
                                t.value = Some(Val::Text(v.to_string()));
                            })));
                        }
                        _ => {
                            let op = test.op.as_deref().filter(|o| !o.is_empty()).unwrap_or(">=").to_string();
                            row = row.child(lab(t("macro.e.opL"), step_pick(cx, "mf-op", i, pairs(&OPS, "macro.e.op."), &op, |st, v| {
                                let word = matches!(v, "has" | "!has");
                                let t = st.test.get_or_insert_with(TestDoc::default);
                                let was_word = matches!(t.value, Some(Val::Text(_))) && opt_ref(t.value.as_ref()).is_none();
                                t.op = Some(v.to_string());
                                if word != was_word {
                                    t.value = Some(if word { Val::Text(String::new()) } else { Val::Num(1.) });
                                }
                            })));
                        }
                    }
                }
            }
            if kind == "loopUntil" {
                let none = num(st, "max") <= 0.;
                under.push(
                    Check::new("mf-nolimit", none)
                        .label(t("macro.tune.noLimit"))
                        .on_toggle(cx.listener(move |r, on: &bool, window, cx| {
                            if let Some(f) = r.auto.macro_form.as_mut() {
                                if let Some(st) = f.step_mut(i) {
                                    st.max = Some(Val::Num(if *on { 0. } else { 10. }));
                                }
                                fill(f, window, cx);
                            }
                            cx.notify();
                        }))
                        .into_any_element(),
                );
            }
        }
        "loop" => {
            let count = times_set(st);
            row = row.child(lab(t("macro.e.loopL"), step_pick(cx, "mf-loop", i, vec![("forever".into(), t("macro.e.loopForever")), ("n".into(), t("macro.e.loopCount"))], if count { "n" } else { "forever" }, |st, v| {
                if v == "forever" {
                    st.times = Some(Val::Num(0.));
                } else if !times_set(st) {
                    st.times = Some(Val::Num(10.));
                }
            })));
        }
        "setVar" => {
            let (pick_row, new_row) = counter_pick(root, f, i, "name", false, cx);
            row = row.child(pick_row);
            under.extend(new_row.map(IntoElement::into_any_element));
            let is_text = st.text.is_some();
            row = row.child(lab(t("macro.e.asL"), step_pick(cx, "mf-as", i, pairs(&["num", "text"], "macro.e.as."), if is_text { "text" } else { "num" }, |st, v| {
                st.expr = None;
                if v == "text" {
                    st.value = None;
                    st.text.get_or_insert_with(String::new);
                } else {
                    st.text = None;
                    st.value.get_or_insert(Val::Num(0.));
                }
            })));
            notes.push(if is_text { root.i18n.tv("macro.varsNote", &[("x", "{coins}")]) } else { t("macro.formulaNote") });
        }
        "addVar" => {
            let (pick_row, new_row) = counter_pick(root, f, i, "name", false, cx);
            row = row.child(pick_row);
            under.extend(new_row.map(IntoElement::into_any_element));
            notes.push(t("macro.formulaNote"));
        }
        "read" => {
            let (pick_row, new_row) = counter_pick(root, f, i, "name", false, cx);
            row = row.child(pick_row);
            under.extend(new_row.map(IntoElement::into_any_element));
            let mode = if st.mode.as_deref() == Some("text") { "text" } else { "number" };
            row = row.child(lab(t("macro.e.readWhatL"), step_pick(cx, "mf-mode", i, pairs(&["number", "text"], "macro.e.read."), mode, |st, v| st.mode = Some(v.to_string()))));
            let from = st.from.as_deref().filter(|x| !x.is_empty()).unwrap_or("screen").to_string();
            row = row.child(lab(t("macro.e.placeL"), step_pick(cx, "mf-from", i, pairs(&["screen", "clipboard", "file", "web"], "macro.e.place."), &from, |st, v| place_set(st, "from", v))));
            if from == "screen" {
                row = row.child(where_row(root, f, i, st, "region", false, cx));
            }
            notes.push(t(match from.as_str() {
                "screen" if mode == "text" => "macro.readTextNote",
                "screen" => "macro.readNote",
                "file" => "macro.fileNote",
                "web" => "macro.webReadNote",
                _ => "macro.clipNote",
            }));
        }
        "write" => {
            let to = st.to.as_deref().filter(|x| !x.is_empty()).unwrap_or("file").to_string();
            row = row.child(lab(t("macro.e.placeL"), step_pick(cx, "mf-to", i, pairs(&["clipboard", "file", "web"], "macro.e.place."), &to, |st, v| place_set(st, "to", v))));
            notes.push(root.i18n.tv("macro.varsNote", &[("x", "{coins}")]));
            if to != "clipboard" {
                notes.push(t(if to == "file" { "macro.fileNote" } else { "macro.webNote" }));
            }
        }
        "call" => {
            let cur = st.macro_id.clone().unwrap_or_default();
            if others.is_empty() {
                notes.push(t("macro.emptyTitle"));
            } else {
                row = row.child(lab(t("macro.e.callL"), step_pick(cx, "mf-call", i, others.to_vec(), &cur, |st, v| st.macro_id = Some(v.to_string()))));
            }
            notes.push(t("macro.callNote"));
        }
        "alert" => {
            let on = st.picture == Some(true);
            under.push(
                Check::new("mf-alert-pic", on)
                    .label(t("macro.e.alertPic"))
                    .on_toggle(cx.listener(move |r, on: &bool, _, cx| {
                        if let Some(st) = r.auto.macro_form.as_mut().and_then(|f| f.step_mut(i)) {
                            st.picture = Some(*on);
                        }
                        cx.notify();
                    }))
                    .into_any_element(),
            );
            notes.push(t("macro.alertNote"));
        }
        _ => {}
    }
    // The boxes, each with its unit; a colour with its swatch and Pick on game; a point with Pick on game.
    let sp = specs(st, m);
    // A point's X waits for its Y: the two boxes and Pick on game stay one group, so a wrap never splits them.
    let mut point_x: Option<Div> = None;
    for (n, (path, label, bx)) in sp.iter().copied().enumerate() {
        let Some(b) = f.boxes.get(n) else { continue };
        let label = if label.starts_with("macro.") { t(label) } else { label.to_string() };
        let width = match (bx, path) {
            (Bx::Text, "fileName" | "name" | "test.name") => 180.,
            (Bx::Text, _) => 300.,
            (Bx::Colour, _) => 116.,
            _ => 84.,
        };
        let unit = match bx {
            Bx::Secs => Some(t("macro.every.s")),
            Bx::Pct if !matches!(path, "x" | "y" | "test.x" | "test.y") => Some("%".to_string()),
            Bx::Close => Some("%".to_string()),
            _ => None,
        };
        let shown_hex = if bx == Bx::Colour { val(m, st.val(path)).as_ref().and_then(Val::text).unwrap_or_default().to_string() } else { String::new() };
        let mut line = div().flex().items_center().gap(px(8.));
        if bx == Bx::Colour {
            line = line.child(swatch(&shown_hex, 26.));
        }
        line = line.child(field(b, None).h(px(H_M)).w(px(width))).when_some(unit, |d, u| d.child(div().text_size(px(T_S)).text_color(c(MUTED)).child(u)));
        if bx == Bx::Colour {
            line = line.child(
                Button::new(("mf-pick-c", n), t("macro.e.pick"))
                    .icon("mouse")
                    .small()
                    .tip(t(if win { "macro.e.pickTip" } else { "macro.need.game" }))
                    .disabled(!win || f.picking)
                    .on_click(cx.listener(move |r, _, window, cx| pick_on_game(r, i, Some(path), window, cx))),
            );
        }
        if matches!(path, "x" | "test.x") {
            point_x = Some(lab(label, line));
            continue;
        }
        if matches!(path, "y" | "test.y") {
            line = line.child(Button::new("mf-pick-p", t("macro.fix.pick")).icon("mouse").small().tip(t(if win { "macro.e.pickPoint" } else { "macro.need.game" })).disabled(!win || f.picking).on_click(cx.listener(move |r, _, window, cx| pick_on_game(r, i, None, window, cx))));
            row = row.child(div().flex().items_end().gap(px(12.)).children(point_x.take()).child(lab(label, line)));
            continue;
        }
        row = row.child(lab(label, line));
    }
    row = row.children(point_x);
    // To another list of steps (the main ones, a feature's), at its end: an If or a Repeat with its block.
    if !m.features.is_empty() && !matches!(kind.as_str(), "else" | "recover") {
        let mut lists: Vec<(Option<String>, String)> = vec![(None, t("macro.feat.main"))];
        lists.extend(feats_in_order(m).into_iter().map(|fe| (Some(fe.id.clone()), feat_label(root, m, fe))));
        let mut l = div().flex().flex_wrap().gap(px(6.));
        for (k, (key, label)) in lists.into_iter().filter(|(key, _)| *key != f.sec).enumerate() {
            let moved = root.i18n.tv("macro.feat.moved", &[("name", &label)]);
            l = l.child(pill(("mf-move-list", k), false, true).gap(px(6.)).child(icon("chevronRight", 13., c(TEXT_2))).child(label).on_click(cx.listener(move |r, _, window, cx| {
                if let Some(f) = r.auto.macro_form.as_mut() {
                    f.move_to_list(i, key.clone());
                    fill(f, window, cx);
                }
                r.toast = Some((moved.clone(), "info".into()));
                push_game(r);
                cx.notify();
            })));
        }
        under.push(lab(t("macro.feat.moveTo"), l).into_any_element());
    }
    // The values the player may change on the panel.
    let can = can_hand(st);
    let ticks = (!can.is_empty()).then(|| {
        let mut l = div().flex().flex_wrap().items_center().gap_x(px(18.)).gap_y(px(8.)).child(div().text_size(px(T_S)).text_color(c(MUTED)).child(t("macro.opt.can")));
        for (k, path) in can.into_iter().enumerate() {
            let raw = st.val(if path == "point" { "x" } else { path });
            let o = opt_at(m, raw.as_ref()).and_then(|oi| m.options.get(oi));
            let first = meta(&kind, path).map(|x| t(x.3)).unwrap_or_default();
            let label = o.map(|o| o.label.clone()).filter(|l| !l.is_empty()).unwrap_or_else(|| first.clone());
            let full = root.i18n.tv("macro.opt.full", &[("n", &MAX_OPTIONS.to_string())]);
            l = l.child(Check::new(("mf-tick", k), o.is_some()).label(label).on_toggle(cx.listener(move |r, on: &bool, window, cx| {
                if let Some(f) = r.auto.macro_form.as_mut() {
                    if let Err(e) = f.tick(i, path, *on, &first, full.clone()) {
                        f.error = Some(e);
                    }
                    fill(f, window, cx);
                }
                push_game(r);
                cx.notify();
            })));
        }
        l
    });
    let note_row = lab(t("macro.note.label"), field(&f.note, None).h(px(H_M)).w(px(300.)));
    // What is wrong with it, each with its fix when it has one (an area to choose: MacroEditor.tsx's fixOf "area").
    let wrong: Vec<Div> = probs
        .iter()
        .enumerate()
        .map(|(k, p)| {
            let line = div().flex().items_center().gap(px(10.)).child(div().flex_1().min_w_0().child(bad_line(p.bare.clone(), p.warn)));
            match p.fix {
                Some("area") if !p.warn => line.child(Button::new(("mf-fix-area", k), t("macro.fix.area")).small().on_click(cx.listener(move |r, _, window, cx| fix_area(r, i, window, cx)))),
                _ => line,
            }
        })
        .collect();
    div()
        .flex()
        .flex_col()
        .gap(px(12.))
        .children(wrong)
        .child(row)
        .children(under)
        .children(notes.into_iter().map(small_note))
        .children(ticks)
        .child(note_row)
}

/// Where a Read step reads, or a Write step writes; a file or a web address gets its first name.
pub(super) fn place_set(st: &mut StepDoc, field: &str, v: &str) {
    put(st, field, v);
    if v == "file" {
        if st.file_name.as_deref().unwrap_or_default().is_empty() {
            st.file_name = Some("Bloxkeep log".into());
        }
    } else {
        st.file_name = None;
    }
    if v == "web" {
        if st.url.as_deref().unwrap_or_default().is_empty() {
            st.url = Some("https://".into());
        }
    } else {
        st.url = None;
    }
    if field == "from" && v != "screen" {
        st.region = None;
    }
}

/// The still of the game with each step's dot and each area's box (MacroPicture's GameFrame).
pub(super) fn frame(root: &Root, f: &Form, w: f32, cx: &mut Context<Root>) -> AnyElement {
    let m = &f.m;
    let shown = f.seen.as_ref().map(|x| &x.pic).or(f.picture.as_ref());
    let recorded = m.recorded_size.map(|r| (r.w as f32, r.h as f32)).filter(|(a, b)| *a > 0. && *b > 0.);
    let aspect = shown.map(|p| p.w / p.h).or(recorded.map(|(a, b)| a / b)).filter(|a| a.is_finite() && *a > 0.2 && *a < 5.).unwrap_or(16. / 9.);
    let h = (w / aspect).round();
    let bounds = f.frame.clone();
    // No still yet: Take picture is in the box, with what it will show (the points and areas the steps use).
    let can_take = shown.is_none() && window_of(root, f).is_some() && !f.taking;
    let dots = f.steps().iter().filter(|st| point_of(st, m).is_some()).count();
    let areas = m.areas.len();
    let waits = (dots + areas > 0).then(|| root.i18n.tv("macro.pic.waits", &[("n", &dots.to_string()), ("a", &areas.to_string())]));
    let framed = |d: Stateful<Div>| {
        d.relative()
            .w(px(w))
            .flex_none()
            .rounded(px(R_M))
            .overflow_hidden()
            .bg(c(INSET))
            .border_1()
            .border_color(if f.cutting.is_some() { ca(FACE, 0.7) } else { c(LINE) })
            .child(canvas(move |b, _, _| bounds.set(Some(b)), |_, _, _, _| {}).absolute().inset_0())
    };
    // No still yet: the empty box alone, as tall as what it says. The dots and boxes are places on a picture; without
    // it they float on nothing (a lone "4" in the dark).
    let Some(still) = shown else {
        return framed(div().id("mf-pic"))
            .min_h(px(h.min(210.)))
            .py(px(20.))
            .flex()
            .flex_col()
            .items_center()
            .justify_center()
            .gap(px(8.))
            .child(crate::pages::release_notes::tile("image", TEXT_2, 44.))
            .child(div().mt(px(2.)).px(px(20.)).max_w(px(340.)).text_center().text_size(px(T_M)).font_weight(FontWeight::MEDIUM).text_color(c(TEXT)).child(root.tr("macro.pic.blank")))
            .child(div().px(px(20.)).max_w(px(340.)).text_center().text_size(px(T_S)).line_height(px(17.)).text_color(c(MUTED)).child(root.tr("macro.pic.why")))
            .children(waits.map(|w| div().px(px(20.)).text_center().text_size(px(T_S)).text_color(c(TEXT_2)).font_features(tnum()).child(w)))
            .child(
                div()
                    .mt(px(6.))
                    .px(px(12.))
                    .flex()
                    .flex_wrap()
                    .justify_center()
                    .gap(px(8.))
                    .child(Button::new("mf-take", root.tr("macro.pic.take")).icon("image").small().disabled(!can_take).on_click(cx.listener(|r, _, window, cx| take_picture(r, window, cx))))
                    // No window at all: the way to open one (MacroPicture.tsx's goAccounts).
                    .when(window_of(root, f).is_none(), |d| d.child(Button::new("mf-go-acc", root.tr("macro.goAccounts")).small().quiet().on_click(cx.listener(|r, _, window, cx| go_accounts(r, window, cx))))),
            )
            .into_any_element();
    };
    let mut d = framed(div().id("mf-pic")).h(px(h)).child(img(still.image.clone()).absolute().inset_0().size_full().object_fit(ObjectFit::Fill));
    let live = f.drag.as_ref().map(|x| (x.kind.clone(), moved(x)));
    let at = |r: [f32; 4]| (r[0] * w, r[1] * h, r[2] * w, r[3] * h);
    let open_area = f.open.and_then(|i| f.steps().get(i)).and_then(|st| region_path(st).and_then(|p| area_ref(st.region_at(p)))).map(str::to_string);
    for a in &m.areas {
        let name = a.name.as_str();
        let r = match &live {
            Some((DragKind::Move(n) | DragKind::Size(n), r)) if n == name => *r,
            _ => area_rect(a),
        };
        let (x, y, bw, bh) = at(r);
        let tone = hex_c(&a.colour);
        let mine = open_area.as_deref() == Some(name);
        d = d.child(
            div()
                .absolute()
                .left(px(x))
                .top(px(y))
                .w(px(bw))
                .h(px(bh))
                .border_2()
                .border_color(tone)
                .bg(if mine { tone.opacity(0.16) } else { tone.opacity(0.06) })
                .child(div().absolute().top(px(-1.)).left(px(-1.)).px(px(5.)).py(px(1.)).bg(tone).text_color(c(INK)).text_size(px(T_XS)).font_weight(FontWeight::SEMIBOLD).child(a.label.clone()))
                .child(div().absolute().right(px(-5.)).bottom(px(-5.)).size(px(10.)).rounded(px(2.)).bg(tone)),
        );
    }
    if let Some(seen) = f.seen.as_ref() {
        for b in &seen.boxes {
            let (x, y, bw, bh) = at(*b);
            d = d.child(div().absolute().left(px(x)).top(px(y)).w(px(bw)).h(px(bh)).border_2().border_color(c(OK)));
        }
    }
    for (i, st) in f.steps().iter().enumerate() {
        let Some((px_, py_)) = point_of(st, m) else { continue };
        let (x, y) = match &live {
            Some((DragKind::Dot(k), r)) if *k == i => (r[0], r[1]),
            _ => (px_, py_),
        };
        let open = f.open == Some(i);
        d = d.child(
            div()
                .absolute()
                .left(px(x * w - 11.))
                .top(px(y * h - 11.))
                .size(px(22.))
                .rounded_full()
                .flex()
                .items_center()
                .justify_center()
                .bg(c(FACE))
                .border_2()
                .border_color(if open { c(WHITE) } else { c(INK) })
                .text_color(c(INK))
                .text_size(px(T_XS))
                .font_weight(FontWeight::BOLD)
                .child((i + 1).to_string()),
        );
    }
    if let Some((DragKind::Cut | DragKind::Draw(_), r)) = &live {
        let (x, y, bw, bh) = at(*r);
        d = d.child(div().absolute().left(px(x)).top(px(y)).w(px(bw)).h(px(bh)).border_2().border_color(c(FACE)).bg(ca(FACE, 0.12)));
    }
    d.cursor_pointer()
        .on_mouse_down(MouseButton::Left, cx.listener(|r, e: &MouseDownEvent, _, cx| pic_down(r, e.position, cx)))
        .on_mouse_move(cx.listener(|r, e: &MouseMoveEvent, _, cx| pic_move(r, e.position, cx)))
        .on_mouse_up(MouseButton::Left, cx.listener(|r, e: &MouseUpEvent, window, cx| pic_up(r, e.position, window, cx)))
        .on_mouse_up_out(MouseButton::Left, cx.listener(|r, e: &MouseUpEvent, window, cx| pic_up(r, e.position, window, cx)))
        .into_any_element()
}

/// The game: whose window, the still with the dots and boxes, Edit on game, Try it's outcome, the areas.
pub(super) fn game_card(root: &Root, f: &Form, pic_w: f32, run: Option<&MacroRunDto>, cx: &mut Context<Root>) -> Div {
    let t = |k: &str| root.tr(k);
    let wins = windows(root);
    let win = window_of(root, f);
    let wname = win.as_ref().map(|w| w.1.clone()).unwrap_or_default();
    let head = section_head(t("macro.game.title"), None)
        .child(
            Button::new("mf-ongame", t(if f.on_game { "macro.game.done" } else { "macro.game.edit" }))
                .icon(if f.on_game { "check" } else { "screens" })
                .small()
                .disabled(win.is_none())
                .on_click(cx.listener(|r, _, _, cx| {
                    let on = match r.auto.macro_form.as_mut() {
                        Some(f) => {
                            f.on_game = !f.on_game;
                            f.on_game
                        }
                        None => return,
                    };
                    if on {
                        push_game(r);
                    } else {
                        r.send(Cmd::EditOnGame { account_id: None, id: None, draft: None });
                    }
                    cx.notify();
                })),
        );
    let mut body = card().gap(px(12.)).child(head);
    if wins.len() > 1 {
        let cur = win.as_ref().map(|w| w.0.clone()).unwrap_or_default();
        let items = wins.iter().map(|(id, l)| (id.clone(), l.clone(), true)).collect();
        body = body.child(lab(t("macro.pic.account"), pick(cx, "mf-win", items, &cur, |form, v| form.account = v.to_string())));
    }
    let say = if let Some(x) = f.say.clone() {
        x
    } else if f.cutting.is_some() {
        t(if f.picture.is_some() || f.seen.is_some() { "macro.pic.cutHow" } else { "macro.pic.cutNeedsPic" })
    } else if win.is_none() {
        t("macro.game.noWindow")
    } else if f.on_game {
        root.i18n.tv("macro.game.editing", &[("name", &wname)])
    } else {
        root.i18n.tv("macro.game.how", &[("name", &wname)])
    };
    body = body.child(small_note(say)).child(frame(root, f, pic_w, cx));
    let has_pic = f.picture.is_some();
    let size = f.picture.as_ref().map(|p| root.i18n.tv("macro.pic.size", &[("w", &trim(p.w as f64)), ("h", &trim(p.h as f64))])).unwrap_or_else(|| t("macro.pic.why"));
    body = body.when(has_pic || f.cutting.is_some() || f.seen.is_some(), |b| b.child(
        div()
            .flex()
            .items_center()
            .gap(px(10.))
            .when(has_pic || f.seen.is_some(), |d| d.child(Button::new("mf-take", t(if has_pic { "macro.pic.again" } else { "macro.pic.take" })).icon("image").small().disabled(win.is_none() || f.taking).on_click(cx.listener(|r, _, window, cx| take_picture(r, window, cx)))))
            .when(f.cutting.is_some(), |d| {
                d.child(Button::new("mf-cut-x", t("macro.pic.cancel")).quiet().small().on_click(edit(cx, |form| {
                    form.cutting = None;
                    form.say = None;
                })))
            })
            .child(div().flex_1().min_w_0().text_size(px(T_S)).text_color(c(MUTED)).child(size)),
    ));
    // A window of another shape than the one the macro was made on: its points land elsewhere.
    if let (Some(p), Some(r)) = (f.picture.as_ref(), f.m.recorded_size) {
        let (rw, rh) = (r.w as f32, r.h as f32);
        if rw > 0. && rh > 0. && ((p.w / p.h) / (rw / rh) - 1.).abs() > 0.05 {
            let a = format!("{} × {}", trim(p.w as f64), trim(p.h as f64));
            let b = format!("{} × {}", trim(rw as f64), trim(rh as f64));
            body = body.child(bad_line(root.i18n.tv("macro.pic.aspect", &[("a", &a), ("b", &b)]), true));
        }
    }
    // Try it: running, or how it ended.
    if let (Some(run), Some(_)) = (run, f.trial.as_ref()) {
        let (ok, words) = if live(run) {
            (true, root.i18n.tv("macro.try.running", &[("name", &wname)]))
        } else if run.status == "done" {
            (true, root.i18n.tv("macro.try.end.done", &[("name", &wname)]))
        } else {
            (false, root.i18n.tv("macro.try.end.stopped", &[("name", &wname)]))
        };
        let tone = if ok { c(OK) } else { c(BAD) };
        // A line a step (MacroPicture.tsx's TryLines: "Step 2 found it: …", "Step 3 didn't see it yet: …"), then
        // how the run is doing or ended.
        let said = |ok: bool, mark: &'static str, words: String| {
            let tone = if ok { c(OK) } else { c(BAD) };
            div().flex().items_start().gap(px(8.)).text_size(px(T_M)).line_height(px(19.)).text_color(c(TEXT_2)).child(icon(mark, 14., tone).mt(px(2.))).child(div().flex_1().min_w_0().child(words))
        };
        let mut list = div().flex().flex_col().gap(px(6.));
        for l in f.lines.borrow().iter() {
            list = list.child(said(l.ok, if l.ok { "check" } else { "alert" }, l.text.clone()));
        }
        list = list.child(
            div().flex().items_start().gap(px(8.)).text_size(px(T_M)).line_height(px(19.)).text_color(c(TEXT_2)).child(icon(if live(run) { "clock" } else if ok { "check" } else { "alert" }, 14., tone).mt(px(2.))).child(div().flex_1().min_w_0().child(words)),
        );
        body = body.child(section(t("macro.try.title"), list));
    }
    // The areas: each one's colour, its name (what the steps say: "in Fish area"), and taking it away.
    let areas = &f.m.areas;
    let mut list = div().flex().flex_col().gap(px(8.));
    if areas.is_empty() {
        list = list.child(small_note(t("macro.area.none")));
    }
    for (k, a) in areas.iter().enumerate() {
        let name = a.name.clone();
        let Some((_, b)) = f.area_boxes.iter().find(|(n, _)| *n == name) else { continue };
        list = list.child(
            div()
                .flex()
                .items_center()
                .gap(px(8.))
                .child(div().size(px(14.)).flex_none().rounded(px(R_XS)).border_2().border_color(hex_c(&a.colour)))
                .child(field(b, None).h(px(H_M)).flex_1().min_w_0())
                .child(IconButton::new(("mf-area-del", k), "trash").size(H_S).tip(t("macro.area.del")).on_click(cx.listener(move |r, _, window, cx| {
                    let res = r.auto.macro_form.as_mut().map(|f| f.del_area(&name));
                    let err = match res {
                        Some(Err(by)) => Some(used_text(&r.i18n, &by)),
                        _ => None,
                    };
                    if let Some(f) = r.auto.macro_form.as_mut() {
                        f.error = err;
                        fill(f, window, cx);
                    }
                    push_game(r);
                    cx.notify();
                }))),
        );
    }
    let full = root.i18n.tv("macro.area.full", &[("n", &MAX_AREAS.to_string())]);
    body.child(section(
        t("macro.area.title"),
        div().flex().flex_col().gap(px(10.)).child(list).child(div().flex().child(Button::new("mf-area-add", t("macro.area.new")).icon("plus").small().disabled(areas.len() >= MAX_AREAS).on_click(edit(cx, move |form| {
            if form.new_area([0.35, 0.35, 0.3, 0.3]).is_none() {
                form.error = Some(full.clone());
            }
        })))),
    ))
}

/// "Used by steps 2 and 5".
pub(super) fn used_text(i18n: &I18n, by: &[String]) -> String {
    let list = by.join(", ");
    i18n.tn("macro.ref.used", by.len() as i64, &[("list", &list)])
}

/// What the player sees: the panel's status line with its counters, its tabs (the shown one named in place), the
/// settings on the tab shown (named here, moved within the tab or to another, taken off), switches, features, choices,
/// lists, headings and tabs added, what the counters are called, and whether the panel shows by itself in a game. A
/// feature's switch links to its steps; the switches' order is the order the features play in.
pub(super) fn player_card(root: &Root, f: &Form, cx: &mut Context<Root>) -> Div {
    let t = |k: &str| root.tr(k);
    let m = &f.m;
    let used = refs(m);
    let tabs = f.tabs();
    let cur = f.cur_tab();
    let tab_of = |o: &OptionDoc| -> Option<String> {
        let x = o.tab.as_deref().unwrap_or_default();
        if tabs.is_empty() {
            None
        } else if tabs.iter().any(|y| y == x) {
            Some(x.to_string())
        } else {
            tabs.first().cloned()
        }
    };
    let all: Vec<&OptionDoc> = m.options.iter().filter(|o| FREE.contains(&o.kind.as_str()) || used.contains(&o.name)).collect();
    let opts: Vec<&OptionDoc> = all.iter().copied().filter(|o| tabs.is_empty() || tab_of(o) == cur).collect();
    let feats = &m.features;

    // The status line as the panel shows it: Ready, then each counter by what the panel calls it.
    let counters = f.counters();
    let status = std::iter::once(t("macro.panel.idle")).chain(counters.iter().map(|n| format!("{}: 0", counter_name(m, n)))).collect::<Vec<_>>().join(", ");
    let status_line = div().text_size(px(T_S)).text_color(c(MUTED)).font_features(tnum()).child(status);

    // The tabs: the shown one's name typed in place and its ×, the others to pick, + for one more.
    let tab_row = (!tabs.is_empty()).then(|| {
        let mut row = div().flex().flex_wrap().items_center().gap(px(6.));
        for (k, x) in tabs.iter().enumerate() {
            if cur.as_ref() == Some(x) {
                let gone = x.clone();
                row = row.child(
                    div()
                        .flex()
                        .items_center()
                        .gap(px(2.))
                        .child(field(&f.tab_name, None).h(px(H_M)).w(px(130.)))
                        .child(IconButton::new(("mf-tab-x", k), "x").size(H_S).tip(t("macro.tab.remove")).on_click(edit(cx, move |form| form.remove_tab(&gone)))),
                );
            } else {
                let to = x.clone();
                row = row.child(pill(("mf-tab", k), false, true).child(x.clone()).on_click(edit(cx, move |form| {
                    form.tab_sel = Some(to.clone());
                    form.tab_menu = None;
                })));
            }
        }
        if tabs.len() < MAX_TABS {
            let (first, nth, full) = (t("macro.tab.first"), t("macro.tab.n"), root.i18n.tv("macro.tab.full", &[("n", &MAX_TABS.to_string())]));
            row = row.child(pill("mf-tab-add", false, true).child(icon("plus", 13., c(TEXT_2))).on_click(edit(cx, move |form| form.add_tab(&first, &nth, full.clone()))));
        }
        row
    });

    let mut list = div().flex().flex_col().gap(px(8.));
    if opts.is_empty() {
        list = list.child(small_note(t(if tabs.is_empty() { "macro.panel.none" } else { "macro.tab.empty" })));
    }
    let count = opts.len();
    for (k, o) in opts.iter().enumerate() {
        let name = o.name.clone();
        let Some((_, label)) = f.opt_boxes.iter().find(|(n, _)| *n == name) else { continue };
        let kind = o.kind.as_str();
        let v = o.value.as_ref();
        let text = v.and_then(OptVal::text).unwrap_or_default().to_string();
        let feat = feats.iter().find(|fe| fe.option == name);
        let value: AnyElement = match kind {
            "colour" => div().flex().items_center().gap(px(6.)).child(swatch(&text, 18.)).child(text.clone()).into_any_element(),
            "check" => {
                let on_off = t(if v.and_then(OptVal::num).is_some_and(|x| x != 0.) { "macro.feat.isOn" } else { "macro.feat.isOff" });
                match feat {
                    // A feature's switch: its steps, a click away.
                    Some(fe) => {
                        let id = fe.id.clone();
                        div()
                            .flex()
                            .items_center()
                            .gap(px(10.))
                            .child(
                                hot(("mf-opt-feat", k))
                                    .h(px(H_S))
                                    .px(px(10.))
                                    .rounded(px(R_S))
                                    .flex()
                                    .items_center()
                                    .gap(px(4.))
                                    .tones(ca(WHITE, 0.05), ca(WHITE, 0.1))
                                    .cursor_pointer()
                                    .text_color(c(TEXT))
                                    .child(root.i18n.tn("macro.feat.steps", fe.steps.len() as i64, &[]))
                                    .child(icon("chevronRight", 13., c(TEXT_2)))
                                    .tooltip({
                                        let tip: SharedString = root.tr("macro.feat.open").into();
                                        move |_, cx| cx.new(|_| Tip(tip.clone())).into()
                                    })
                                    .on_click(edit(cx, move |form| form.switch_to(Some(id.clone())))),
                            )
                            .child(on_off)
                            .into_any_element()
                    }
                    None => on_off.into_any_element(),
                }
            }
            "key" => key_name(root, &text).into_any_element(),
            "point" => {
                let p = match v {
                    Some(OptVal::Point(p)) => *p,
                    _ => XY::default(),
                };
                format!("{} %, {} %", trim(p.x * 100.), trim(p.y * 100.)).into_any_element()
            }
            "number" if matches!(o.unit.as_deref().unwrap_or_default(), "s" | "ms") => ms_text(root, m, opt_as_val(v, None)).into_any_element(),
            "number" => format!("{} {}", said(opt_as_val(v, None).as_ref()), o.unit.as_deref().unwrap_or_default()).trim().to_string().into_any_element(),
            "list" => {
                let n = match v {
                    Some(OptVal::List(l)) => l.len(),
                    _ => 0,
                };
                root.i18n.tv("macro.opt.ticked", &[("n", &n.to_string()), ("all", &o.choices.as_ref().map_or(0, Vec::len).to_string())]).into_any_element()
            }
            _ => div().into_any_element(),
        };
        let choices = f.choice_boxes.iter().find(|(n, _)| *n == name).map(|(_, b)| {
            let tip: SharedString = root.tr("macro.opt.choicesTip").into();
            div().id(SharedString::from(format!("mf-choices-{name}"))).child(field(b, None).h(px(H_M)).w(px(200.))).tooltip(move |_, cx| cx.new(|_| Tip(tip.clone())).into())
        });
        let (n_up, n_down, n_del, n_tab) = (name.clone(), name.clone(), name.clone(), name.clone());
        let menu_open = f.tab_menu.as_deref() == Some(name.as_str());
        list = list.child(
            div()
                .flex()
                .items_center()
                .gap(px(10.))
                .child(field(label, None).h(px(H_M)).w(px(190.)).when(kind == "heading", |d| d.font_weight(FontWeight::SEMIBOLD)))
                .child(div().flex_1().min_w_0().text_size(px(T_M)).text_color(c(TEXT_2)).child(value))
                .children(choices)
                .when(!tabs.is_empty(), |d| {
                    d.child(IconButton::new(("mf-opt-tab", k), if menu_open { "chevronDown" } else { "chevronRight" }).size(H_S).tip(t("macro.tab.moveTo")).on_click(edit(cx, move |form| {
                        form.tab_menu = if form.tab_menu.as_deref() == Some(n_tab.as_str()) { None } else { Some(n_tab.clone()) };
                    })))
                })
                .child(if k == 0 {
                    div().w(px(H_S)).flex_none().into_any_element()
                } else {
                    IconButton::new(("mf-opt-up", k), "chevronUp").size(H_S).tip(t("lo.up")).on_click(edit(cx, move |form| form.move_opt(&n_up, -1))).into_any_element()
                })
                .child(if k + 1 >= count {
                    div().w(px(H_S)).flex_none().into_any_element()
                } else {
                    IconButton::new(("mf-opt-down", k), "chevronDown").size(H_S).tip(t("lo.down")).on_click(edit(cx, move |form| form.move_opt(&n_down, 1))).into_any_element()
                })
                .child(IconButton::new(("mf-opt-x", k), "x").size(H_S).tip(t("macro.panel.remove")).on_click(cx.listener(move |r, _, window, cx| remove_row(r, &n_del, window, cx)))),
        );
        // Move to tab: the other tabs, in a row under it.
        if menu_open {
            let mine = tab_of(o);
            let mut row = div().ml(px(200.)).flex().flex_wrap().items_center().gap(px(6.)).child(div().text_size(px(T_S)).text_color(c(MUTED)).child(t("macro.tab.moveTo")));
            for (j, x) in tabs.iter().enumerate().filter(|(_, x)| mine.as_ref() != Some(*x)) {
                let (n, to) = (name.clone(), x.clone());
                row = row.child(pill(("mf-opt-tab-to", k * 8 + j), false, true).gap(px(6.)).child(icon("chevronRight", 12., c(TEXT_2))).child(x.clone()).on_click(edit(cx, move |form| form.move_to_tab(&n, &to))));
            }
            list = list.child(row);
        }
    }

    // Add to panel: one button, its kinds in a menu under it (a switch, a feature with steps of its own, a choice, a
    // list, a heading; a tab while there are none).
    let room = all.len() < MAX_OPTIONS;
    let add_open = f.add_menu;
    let add_button = Button::new("mf-opt-add", t("au.addPanel")).icon("plus").icon_end(if add_open { "chevronUp" } else { "chevronDown" }).small().disabled(!room && !tabs.is_empty()).on_click(cx.listener(|r, _, _, cx| {
        if let Some(f) = r.auto.macro_form.as_mut() {
            let just = f.add_closed.is_some_and(|at| at.elapsed().as_millis() < 300);
            f.add_closed = None;
            f.add_menu = !just && !f.add_menu;
        }
        cx.notify();
    }));
    let mut add_wrap = div().relative().flex_none().child(add_button);
    if add_open {
        let mut menu = div()
            .id("mf-opt-add-menu")
            .occlude()
            .min_w(px(240.))
            .p(px(4.))
            .rounded(px(R_L))
            .border_1()
            .border_color(ca(WHITE, 0.))
            .flex()
            .flex_col()
            .on_mouse_down_out(cx.listener(|r, _, _, cx| {
                if let Some(f) = r.auto.macro_form.as_mut().filter(|f| f.add_menu) {
                    f.add_menu = false;
                    f.add_closed = Some(std::time::Instant::now());
                    cx.notify();
                }
            }));
        let full = root.i18n.tv("macro.opt.full", &[("n", &MAX_OPTIONS.to_string())]);
        for (k, kind) in ["check", "feature", "choice", "list", "heading"].into_iter().enumerate() {
            let row = menu_row(("mf-opt-add", k))
                .when(!room, |d| d.tones(ca(WHITE, 0.), ca(WHITE, 0.)).text_color(c(DIM)).cursor_default().hover(|d| d.text_color(c(DIM))))
                .child(icon(match kind {
                    "feature" => "layers",
                    "check" => "power",
                    "choice" => "sliders",
                    "heading" => "tag",
                    _ => "rows",
                }, 15., if room { c(TEXT_2) } else { c(DIM) }))
                .child(div().flex_1().min_w_0().whitespace_nowrap().child(t(&format!("macro.opt.add.{kind}"))));
            let full = full.clone();
            menu = menu.child(if !room {
                row.into_any_element()
            } else if kind == "feature" {
                let (name, full_feats) = (t("macro.feat.n"), root.i18n.tv("macro.feat.full", &[("n", &MAX_FEATURES.to_string())]));
                row.on_click(edit(cx, move |form| {
                    form.add_menu = false;
                    form.add_feature(&name, full_feats.clone(), full.clone());
                }))
                .into_any_element()
            } else {
                let label = t(&format!("macro.opt.new.{kind}"));
                let words = [root.i18n.tv("macro.opt.choiceN", &[("n", "1")]), root.i18n.tv("macro.opt.choiceN", &[("n", "2")])];
                row.on_click(edit(cx, move |form| {
                    form.add_menu = false;
                    if !form.add_free(kind, &label, words.clone()) {
                        form.error = Some(full.clone());
                    }
                }))
                .into_any_element()
            });
        }
        if tabs.is_empty() {
            let (first, nth, full) = (t("macro.tab.first"), t("macro.tab.n"), root.i18n.tv("macro.tab.full", &[("n", &MAX_TABS.to_string())]));
            menu = menu.child(div().my(px(4.)).mx(px(6.)).h(px(1.)).bg(c(LINE))).child(
                menu_row("mf-opt-add-tab")
                    .child(icon("plus", 15., c(TEXT_2)))
                    .child(div().flex_1().min_w_0().whitespace_nowrap().child(t("macro.tab.add")))
                    .on_click(edit(cx, move |form| {
                        form.add_menu = false;
                        form.add_tab(&first, &nth, full.clone());
                    })),
            );
        }
        add_wrap = add_wrap.child(popup(PopAt::BelowRight(H_M + 4.), "mf-opt-add-pop", true, menu));
    }

    // What the panel calls each counter (the steps' Set, Add and Read names); empty: the name itself.
    let names = (!f.counter_boxes.is_empty()).then(|| {
        let mut rows = div().flex().flex_col().gap(px(6.));
        for (n, b) in &f.counter_boxes {
            rows = rows.child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(10.))
                    .child(div().w(px(130.)).flex_none().truncate().text_size(px(T_M)).text_color(c(TEXT_2)).child(n.clone()))
                    .child(field(b, None).h(px(H_M)).w(px(190.))),
            );
        }
        section(t("macro.counter.label"), rows)
    });

    let auto = m.panel.auto_show;
    let auto_row = div()
        .flex()
        .items_start()
        .gap(px(12.))
        .child(Switch::new("mf-panel-auto", auto).on_toggle(cx.listener(|r, on: &bool, _, cx| {
            if let Some(f) = r.auto.macro_form.as_mut() {
                f.m.panel.auto_show = *on;
            }
            cx.notify();
        })))
        .child(div().flex().flex_col().gap(px(2.)).child(div().text_size(px(T_M)).font_weight(FontWeight::MEDIUM).child(t("macro.panel.auto"))).child(small_note(t("macro.panel.autoDesc"))));

    // The panel as the player sees it: a small window of its own, its status line on top, its tabs, then its rows.
    let preview = div()
        .rounded(px(R_M))
        .bg(c(INSET))
        .border_1()
        .border_color(c(LINE))
        .overflow_hidden()
        .flex()
        .flex_col()
        .child(
            div()
                .h(px(36.))
                .px(px(14.))
                .flex()
                .items_center()
                .gap(px(8.))
                .border_b_1()
                .border_color(c(LINE))
                .bg(ca(WHITE, 0.025))
                .child(div().size(px(7.)).flex_none().rounded_full().bg(c(OK)))
                .child(div().flex_1().min_w_0().truncate().child(status_line)),
        )
        .children(tab_row.map(|row| div().px(px(12.)).pt(px(12.)).child(row)))
        .child(div().p(px(12.)).child(list));
    card()
        .gap(px(16.))
        .child(div().flex().flex_col().gap(px(2.)).child(section_head(t("macro.panel.title"), Some(all.len())).child(add_wrap)).child(small_note(t("macro.panel.sub"))))
        .child(preview)
        .children(names)
        .child(div().pt(px(14.)).border_t_1().border_color(ca(WHITE, 0.05)).flex().flex_col().gap(px(10.)).child(auto_row).when(auto, |d| d.child(field(&f.place, Some("link")))))
}

/// A row's × on the panel: a feature's switch takes its feature with it (asked first when it has steps); a setting a
/// step reads stays, and says which steps.
pub(super) fn remove_row(r: &mut Root, name: &str, window: &mut Window, cx: &mut Context<Root>) {
    let Some(f) = r.auto.macro_form.as_ref() else { return };
    let feat = f.m.features.iter().find(|fe| fe.option == name).map(|fe| (fe.id.clone(), fe.steps.len(), feat_label(r, &f.m, fe)));
    if let Some((id, n, label)) = feat {
        let gone = move |r: &mut Root, cx: &mut Context<Root>| {
            if let Some(f) = r.auto.macro_form.as_mut() {
                f.error = None;
                f.drop_feature(&id);
            }
            push_game(r);
            cx.notify();
        };
        if n == 0 {
            return gone(r, cx);
        }
        let (title, text) = (r.tr("macro.feat.del"), r.i18n.tn("macro.feat.delAsk", n as i64, &[("name", &label)]));
        return r.confirm(title.clone(), text, title, true, None, window, cx, gone);
    }
    let res = r.auto.macro_form.as_mut().map(|f| f.remove_opt(name));
    let err = match res {
        Some(Err(by)) => Some(used_text(&r.i18n, &by)),
        _ => None,
    };
    if let Some(f) = r.auto.macro_form.as_mut() {
        f.error = err;
        fill(f, window, cx);
    }
    push_game(r);
    cx.notify();
}

/// A drag of a step's grip let go.
pub(super) fn end_step_drag(r: &mut Root, cx: &mut Context<Root>) {
    if let Some(f) = r.auto.macro_form.as_mut() {
        if f.step_drag.take().is_some() {
            cx.notify();
        }
    }
}

/// + Feature: a switch on the panel with steps of its own, shown next. Under the mouse it says so (a stack icon and
/// "Feature" alone gave no hint what it adds, review 5.3).
pub(super) fn feat_add(root: &Root, id: &'static str, cx: &mut Context<Root>) -> Stateful<Div> {
    let (name, full_feats, full_opts) = (root.tr("macro.feat.n"), root.i18n.tv("macro.feat.full", &[("n", &MAX_FEATURES.to_string())]), root.i18n.tv("macro.opt.full", &[("n", &MAX_OPTIONS.to_string())]));
    let tip: SharedString = root.tr("macro.feat.addTip").into();
    div()
        .id(SharedString::from(format!("{id}-tip")))
        .flex_none()
        .tooltip(move |_, cx| cx.new(|_| Tip(tip.clone())).into())
        .child(Button::new(id, root.tr("macro.feat.add")).icon("layers").small().quiet().on_click(edit(cx, move |form| form.add_feature(&name, full_feats.clone(), full_opts.clone()))))
}

/// The main steps and each feature's, as tabs over the list: a feature's switch on or off, how many steps, a dot where
/// something stops a save. They play left to right (their switches' order on the panel).
pub(super) fn feat_tabs(root: &Root, f: &Form, probs: &[Prob], cx: &mut Context<Root>) -> Option<Div> {
    let m = &f.m;
    let feats = feats_in_order(m);
    if feats.is_empty() {
        return None;
    }
    let mut row = div().relative().flex().flex_wrap().items_center().gap(px(6.)).child(flow_from("mf-ftabs"));
    let lists = std::iter::once((None, root.tr("macro.feat.main"), None, m.steps.len())).chain(feats.iter().map(|fe| (Some(fe.id.clone()), feat_label(root, m, fe), Some(feat_on(m, fe)), fe.steps.len())));
    for (k, (key, name, lit, n)) in lists.enumerate() {
        let on = f.sec == key;
        let bad = probs.iter().any(|p| !p.warn && p.sec == key);
        row = row.child(
            flow_pill(("mf-ftab", k), on, true)
                .gap(px(6.))
                .when_some(lit, |d, lit| d.child(div().size(px(7.)).flex_none().rounded_full().bg(if lit { c(OK) } else if on { ca(INK, 0.3) } else { ca(WHITE, 0.3) })))
                .child(name)
                .child(div().text_size(px(T_XS)).font_features(tnum()).text_color(if on { ca(INK, 0.65) } else { c(MUTED) }).child(n.to_string()))
                .when(bad, |d| d.child(icon("alert", 13., if on { crate::theme::on_text() } else { c(BAD) })))
                .when(!on, |d| d.on_click(edit(cx, move |form| form.switch_to(key.clone())))),
        );
    }
    row = row.child(flow_to());
    if feats.len() < MAX_FEATURES {
        let (name, full_feats, full_opts) = (root.tr("macro.feat.n"), root.i18n.tv("macro.feat.full", &[("n", &MAX_FEATURES.to_string())]), root.i18n.tv("macro.opt.full", &[("n", &MAX_OPTIONS.to_string())]));
        row = row.child(
            pill("mf-ftab-add", false, true)
                .gap(px(6.))
                .child(icon("plus", 13., c(TEXT_2)))
                .child(root.tr("macro.feat.add"))
                .on_click(edit(cx, move |form| form.add_feature(&name, full_feats.clone(), full_opts.clone()))),
        );
    }
    let mut out = div().flex().flex_col().gap(px(6.)).child(row);
    if feats.len() > 1 {
        out = out.child(small_note(root.tr("macro.feat.order")));
    }
    Some(out)
}

/// The feature shown: its name (its switch's label on the panel), on or off, when it plays, what a failure does in it.
pub(super) fn feat_head(root: &Root, f: &Form, probs: &[Prob], cx: &mut Context<Root>) -> Option<Div> {
    let t = |k: &str| root.tr(k);
    let id = f.sec.clone()?;
    let fe = feat_of(&f.m, &id)?;
    let option = fe.option.clone();
    let on = feat_on(&f.m, fe);
    let every = fe.every_ms.is_some();
    let fail = if fe.on_fail == "macro" { "macro" } else { "skip" };
    let opt = option.clone();
    let name_row = div()
        .flex()
        .items_end()
        .gap(px(14.))
        .child(lab(t("macro.feat.name"), field(&f.feat_name, None).w(px(240.))))
        .child(
            div()
                .h(px(H_L))
                .flex()
                .items_center()
                .gap(px(10.))
                .child(Switch::new("mf-feat-on", on).on_toggle(cx.listener(move |r, on: &bool, _, cx| {
                    if let Some(o) = r.auto.macro_form.as_mut().and_then(|f| f.m.options.iter_mut().find(|o| o.name == opt)) {
                        let v = Some(OptVal::One(Val::Num(if *on { 1. } else { 0. })));
                        o.value = v.clone();
                        o.default = v;
                    }
                    push_game(r);
                    cx.notify();
                })))
                .child(div().text_size(px(T_M)).text_color(c(TEXT_2)).child(t(if on { "macro.feat.isOn" } else { "macro.feat.isOff" }))),
        )
        .child(div().flex_1())
        .child(IconButton::new("mf-feat-del", "trash").size(H_L).tip(t("macro.feat.del")).on_click(cx.listener(move |r, _, window, cx| remove_row(r, &option, window, cx))));
    let when_items = vec![("round".to_string(), t("macro.feat.eachRound"), true), ("every".to_string(), t("macro.feat.everyOpt"), true)];
    let mut when = div().flex().flex_wrap().items_center().gap(px(10.)).child(pick(cx, "mf-feat-when", when_items, if every { "every" } else { "round" }, |form, v| {
        let every = v == "every";
        if let Some(fe) = form.sec.clone().and_then(|id| form.feat_mut(&id)) {
            fe.every_ms = every.then_some(300_000);
        }
        form.feat_every_min = every;
    }));
    if every {
        when = when
            .child(div().text_size(px(T_M)).text_color(c(TEXT_2)).child(t("macro.feat.everyL")))
            .child(field(&f.feat_every, None).h(px(H_M)).w(px(84.)))
            .child(pick(cx, "mf-feat-unit", vec![("s".into(), t("macro.every.s"), true), ("min".into(), t("macro.every.min"), true)], if f.feat_every_min { "min" } else { "s" }, |form, v| {
                let min = v == "min";
                if form.feat_every_min == min {
                    return;
                }
                let (old, new) = if min { (1000., 60000.) } else { (60000., 1000.) };
                if let Some(fe) = form.sec.clone().and_then(|id| form.feat_mut(&id)) {
                    if let Some(ms) = fe.every_ms {
                        fe.every_ms = Some((ms as f64 / old * new).round() as i64);
                    }
                }
                form.feat_every_min = min;
            }));
    }
    let fail_items = vec![("skip".to_string(), t("macro.feat.fail.skip"), true), ("macro".to_string(), t("macro.feat.fail.macro"), true)];
    let on_fail = pick(cx, "mf-feat-fail", fail_items, fail, |form, v| {
        if let Some(fe) = form.sec.clone().and_then(|id| form.feat_mut(&id)) {
            fe.on_fail = v.to_string();
        }
    });
    let errs: Vec<&Prob> = probs.iter().filter(|p| p.step.is_none() && p.sec.as_deref() == Some(id.as_str())).collect();
    Some(
        div()
            .p(px(14.))
            .rounded(px(R_M))
            .bg(ca(WHITE, 0.04))
            .flex()
            .flex_col()
            .gap(px(14.))
            .child(name_row)
            .child(section(t("macro.feat.when"), when))
            .child(section(t("macro.feat.onFail"), on_fail))
            .child(small_note(t(if every { "macro.feat.sayEvery" } else { "macro.feat.sayRound" })))
            .children(errs.into_iter().map(|p| bad_line(p.text.clone(), p.warn))),
    )
}

/// A step's ⋮: Duplicate and Delete in a small menu under it (the web editor's row menu).
pub(super) fn step_more(root: &Root, f: &Form, i: usize, kind: &str, too_many: String, cx: &mut Context<Root>) -> Div {
    let t = |k: &str| root.tr(k);
    let open = f.step_menu == Some(i);
    let no_dup = kind == "else" || kind == "recover";
    let button = IconButton::new(("mf-more", i), "more").size(H_S).selected(open).tip(t("card.moreTip")).on_click(cx.listener(move |r, _, _, cx| {
        if let Some(f) = r.auto.macro_form.as_mut() {
            let just = f.step_menu_shut.take().is_some_and(|(k, at)| k == i && at.elapsed().as_millis() < 300);
            f.step_menu = if just || f.step_menu == Some(i) { None } else { Some(i) };
        }
        cx.notify();
    }));
    let mut wrap = div().relative().flex_none().child(button);
    if open {
        let dup = menu_row(("mf-dup", i)).child(icon("copy", 15., c(TEXT_2))).child(div().flex_1().child(t("macro.dupStep")));
        let dup = if no_dup {
            dup.opacity(0.38).cursor_default()
        } else {
            dup.on_click(edit(cx, move |form| {
                form.step_menu = None;
                form.dup_step(i, too_many.clone());
            }))
        };
        // An If or a Repeat with steps in it asks first: they go with it.
        let inner = f.inner_steps(i);
        let what = t(if kind == "if" { "macro.block.if" } else { "macro.block.loop" });
        let ask = (inner > 0).then(|| root.i18n.tn("macro.block.deleteAsk", inner as i64, &[("what", &what)]));
        let del = menu_row(("mf-del", i)).text_color(c(BAD)).hover(|d| d.text_color(c(BAD))).child(icon("trash", 15., c(BAD))).child(div().flex_1().child(t("macro.delStep"))).on_click(cx.listener(move |r, _, window, cx| {
            if let Some(form) = r.auto.macro_form.as_mut() {
                form.step_menu = None;
            }
            // (No step is open after it, so only the lists' boxes would need filling, and deleting steps leaves them.)
            let gone = move |r: &mut Root, cx: &mut Context<Root>| {
                if let Some(form) = r.auto.macro_form.as_mut() {
                    form.error = None;
                    form.del_step(i);
                }
                push_game(r);
                cx.notify();
            };
            match ask.clone() {
                None => gone(r, cx),
                Some(text) => {
                    let (title, ok) = (r.tr("macro.delStep"), r.tr("macro.delete"));
                    r.confirm(title, text, ok, true, None, window, cx, gone);
                }
            }
            cx.notify();
        }));
        let menu = div()
            .id(("mf-step-menu", i))
            .occlude()
            .w(px(200.))
            .p(px(6.))
            .rounded(px(R_L))
            .border_1()
            .border_color(ca(WHITE, 0.))
            .flex()
            .flex_col()
            .on_mouse_down_out(cx.listener(move |r, _, _, cx| {
                if let Some(f) = r.auto.macro_form.as_mut().filter(|f| f.step_menu == Some(i)) {
                    f.step_menu = None;
                    f.step_menu_shut = Some((i, std::time::Instant::now()));
                    cx.notify();
                }
            }))
            .child(dup)
            .child(del);
        wrap = wrap.child(popup(PopAt::BelowRight(H_S + 4.), format!("mf-step-pop-{i}"), true, menu));
    }
    wrap
}

/// Add step's kinds (MacroEditor.tsx's AddList): a search box, the kinds used lately, then every kind in its group;
/// only those that fit where it goes. Words typed show the kinds they find (Enter adds the first), or that none is
/// called so.
pub(super) fn add_list(root: &Root, f: &Form, fit: &[&'static str], cx: &mut Context<Root>) -> Div {
    let t = |k: &str| root.tr(k);
    let too_many = root.i18n.tv("macro.err.tooMany", &[("max", &MAX_STEPS.to_string())]);
    let mut n = 0usize;
    let mut kinds = |list: &[&'static str], cx: &mut Context<Root>| {
        let mut line = div().flex().flex_wrap().gap(px(6.));
        for &kind in list {
            n += 1;
            let too_many = too_many.clone();
            line = line.child(
                pill(("mf-kind", n), false, true)
                    .gap(px(6.))
                    .child(icon(step_icon(kind), 14., c(TEXT_2)))
                    .child(t(&format!("macro.kind.{kind}")))
                    .on_click(cx.listener(move |r, _, window, cx| {
                        if let Some(form) = r.auto.macro_form.as_mut() {
                            form.error = None;
                            form.add(kind, too_many.clone());
                            let added = form.error.is_none();
                            fill(form, window, cx);
                            if added {
                                remember(r, kind);
                            }
                        }
                        push_game(r);
                        cx.notify();
                    })),
            );
        }
        line
    };
    let row = |label: String, line: Div| div().flex().items_start().gap(px(12.)).child(div().w(px(110.)).flex_none().pt(px(7.)).text_size(px(T_S)).text_color(c(MUTED)).child(label)).child(line.flex_1().min_w_0());
    let mut panel = div().p(px(14.)).rounded(px(R_M)).bg(ca(WHITE, 0.04)).flex().flex_col().gap(px(12.)).child(field(&f.search, Some("search")).max_w(px(320.)));
    let q = text(&f.search, cx);
    if !q.trim().is_empty() {
        let found = step_matches(root, &q, fit);
        return if found.is_empty() { panel.child(small_note(t("macro.search.none"))) } else { panel.child(kinds(&found, cx)) };
    }
    let recent: Vec<&'static str> = root.auto.recent_kinds.iter().copied().filter(|k| fit.contains(k)).collect();
    if !recent.is_empty() {
        let line = kinds(&recent, cx);
        panel = panel.child(row(t("macro.recent"), line));
    }
    for (group, list) in GROUPS {
        let here: Vec<&'static str> = list.iter().copied().filter(|k| fit.contains(k)).collect();
        if here.is_empty() {
            continue;
        }
        let line = kinds(&here, cx);
        panel = panel.child(row(t(&format!("macro.grp.{group}")), line));
    }
    panel
}

/// The form's problems, worked out again only when the macro, its name, the saved ones or the language changed.
pub(super) fn form_problems(root: &Root, f: &Form, saved: &[MacroDoc], cx: &App) -> Rc<Vec<Prob>> {
    use std::hash::{Hash, Hasher};
    /// The macros written straight into the hash (nothing kept): the same macros, the same hash.
    struct Feed<'a>(&'a mut std::collections::hash_map::DefaultHasher);
    impl std::io::Write for Feed<'_> {
        fn write(&mut self, b: &[u8]) -> std::io::Result<usize> {
            self.0.write(b);
            Ok(b.len())
        }
        fn flush(&mut self) -> std::io::Result<()> {
            Ok(())
        }
    }
    let name = text(&f.name, cx);
    let mut h = std::collections::hash_map::DefaultHasher::new();
    let _ = serde_json::to_writer(Feed(&mut h), &f.m);
    for input in [&f.name,&f.every,&f.max,&f.jit_ms,&f.jit_px,&f.wait,&f.wait_up] {
        text(input,cx).hash(&mut h);
    }
    f.every_min.hash(&mut h);
    history_update(f,h.finish(),cx);
    let _ = serde_json::to_writer(Feed(&mut h), saved);
    (&name, root.i18n.lang).hash(&mut h);
    let key = h.finish();
    if let Some((k, p)) = f.probs.borrow().as_ref()
        && *k == key
    {
        return p.clone();
    }
    let p = Rc::new(problems(&root.i18n, &f.m, &name, saved));
    *f.probs.borrow_mut() = Some((key, p.clone()));
    p
}

pub fn form(root: &Root, width: f32, cx: &mut Context<Root>) -> AnyElement {
    let Some(f) = root.auto.macro_form.as_ref() else { return div().into_any_element() };
    let m = &f.m;
    let t = |k: &str| root.tr(k);
    let saved = saved_macros(root);
    // The other macros: a Run step's choices, and the hotkeys taken.
    let others: Vec<(String, String)> = saved.iter().filter(|o| o.id != m.id).map(|o| (o.id.clone(), o.name.clone())).collect();
    let taken: std::collections::HashMap<i64, String> = saved.iter().filter(|o| o.id != m.id).filter_map(|o| Some((o.hotkey?, o.name.clone()))).collect();
    let win = window_of(root, f);
    let wide = width >= 1100.;
    // The game and the settings in a column at the right, wider as the window is; its picture fills it.
    let side_w = ((width - 2. * SIDE) * 0.32).clamp(380., 500.);
    let pic_w = if wide { side_w - 42. } else { (width - 2. * SIDE - 42.).clamp(240., 640.) };

    // What stops a save: on its step, and (once Save or Try was pressed) at the foot.
    let probs = form_problems(root, f, saved, cx);
    let run = trial_run(root, f);
    let running_at = run.filter(|x| x.live()).and_then(|x| x.step).and_then(|x| usize::try_from(x).ok());
    let stopped = run.filter(|x| !x.live() && x.status == "failed").and_then(|x| Some((usize::try_from(x.last_step?).ok()?, x.reason.clone().unwrap_or_default())));
    let trying = run.is_some_and(live);
    track_trial(root, f, run, &others);

    // Name and Try it.
    let try_tip = match win.as_ref() {
        Some((_, name)) => root.i18n.tv("macro.tryItTip", &[("name", name)]),
        None => t("macro.need.try"),
    };
    let head_row = div()
        .flex()
        .items_end()
        .gap(px(10.))
        .child(lab(t("macro.name"), field(&f.name, None)).flex_1().min_w_0())
        .child(
            Button::new("mf-try", t(if trying { "macro.tryStop" } else if f.sec.is_some() { "macro.feat.try" } else { "macro.tryIt" }))
                .icon(if trying { "stop" } else { "play" })
                .tip(try_tip)
                .disabled(win.is_none())
                .on_click(cx.listener(|r, _, window, cx| try_it(r, window, cx))),
        );

    // A template to start from (a new macro with no steps yet): what each does and what it needs from the game
    // (MacrosView.tsx's template cards), or that there are none.
    let templates = (f.is_new && f.steps().is_empty()).then(|| f.templates.as_ref()).flatten().map(|list| {
        // (Two or three abreast across the whole card, each as tall as its row's tallest.)
        let room = width - 2. * SIDE - 42. - if wide { side_w + GRID_GAP } else { 0. };
        let (cols, tile_w) = grid_fit(room, 250., 10.);
        let tile_w = if cols > 3 { ((room - 20.) / 3.).floor() } else { tile_w };
        let mut tiles = grid(10.).items_stretch();
        if list.is_empty() {
            tiles = tiles.child(small_note(t("macro.noTemplates")));
        }
        for (k, tp) in list.iter().enumerate() {
            let ic = Some(tp.icon.as_str()).filter(|x| ICONS.contains(x)).unwrap_or("play");
            let tp_about = tp.about.clone();
            let tp = &tp.r#macro;
            tiles = tiles.child(
                crate::kit::card(("mf-tpl", k))
                    .w(px(tile_w))
                    // (On the form's own block a card's ground is the block's: these stand a step over it.)
                    .tones(ca(TEXT, 0.05), ca(TEXT, 0.09))
                    .p(px(14.))
                    .flex()
                    .items_start()
                    .gap(px(12.))
                    .cursor_pointer()
                    .child(crate::pages::release_notes::tile(ic, ONLINE, 36.))
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .flex()
                            .flex_col()
                            .gap(px(4.))
                            .child(div().text_size(px(T_L)).font_weight(FontWeight::SEMIBOLD).child(tp.name.clone()))
                            .child(div().text_size(px(T_S)).line_height(px(17.)).text_color(c(MUTED)).child(tp_about))
                            .when(!tp.steps.is_empty(), |d| d.child(div().pt(px(2.)).text_size(px(T_S)).line_height(px(17.)).text_color(c(TEXT_2)).child(needs_text(root, tp)))),
                    )
                    .on_click(cx.listener(move |r, _, window, cx| use_template(r, k, window, cx))),
            );
        }
        card().gap(px(12.)).child(div().flex().flex_col().gap(px(3.)).child(div().text_size(px(T_H)).font_weight(FontWeight::SEMIBOLD).child(t("macro.fromTemplate"))).child(small_note(t("macro.tile.template")))).child(tiles)
    });

    // A template's to-dos over the form (MacroEditor.tsx's mc-todo): what it still needs set, each ticked once done,
    // with the way to it (an area: Edit on game; the rest: its step).
    let todos = todo_items(m);
    let todo_box = (!todos.is_empty()).then(|| {
        let all_done = todos.iter().all(|(_, _, d)| *d);
        let mut list = div().flex().flex_col().gap(px(8.));
        for (k, (i, fld, done)) in todos.iter().enumerate() {
            let (i, done) = (*i, *done);
            let area = if fld == "region" {
                m.steps.get(i).and_then(|st| area_ref(st.region.as_ref())).and_then(|n| m.area(n)).map(|a| a.label.clone()).filter(|l| !l.is_empty())
            } else {
                None
            };
            let words = match area {
                Some(a) => root.i18n.tv("macro.todo.area", &[("area", &a)]),
                None => t(&format!("macro.todo.{fld}")),
            };
            let step_n = root.i18n.tv("macro.stepN", &[("n", &(i + 1).to_string())]);
            let mut row = div()
                .min_h(px(H_M))
                .flex()
                .items_center()
                .gap(px(10.))
                .child(icon(if done { "check" } else { "record" }, 14., if done { c(OK) } else { c(MUTED) }))
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .flex()
                        .items_baseline()
                        .gap(px(6.))
                        .text_size(px(T_M))
                        .text_color(if done { c(MUTED) } else { c(TEXT) })
                        .child(words)
                        .child(div().flex_none().text_size(px(T_S)).text_color(c(MUTED)).child(format!(", {step_n}"))),
                );
            if !done {
                row = row.child(if fld == "region" {
                    Button::new(("mf-todo", k), t("macro.game.edit")).icon("screens").small().disabled(f.on_game).on_click(cx.listener(|r, _, _, cx| edit_on_game(r, cx)))
                } else {
                    Button::new(("mf-todo", k), t("macro.todo.go")).small().on_click(cx.listener(move |r, _, window, cx| {
                        if let Some(f) = r.auto.macro_form.as_mut() {
                            show_at(f, (Some(i), None), window, cx);
                        }
                        cx.notify();
                    }))
                });
            }
            list = list.child(row);
        }
        card().gap(px(10.)).child(div().text_size(px(T_H)).font_weight(FontWeight::SEMIBOLD).child(t(if all_done { "macro.todo.allDone" } else { "macro.todo.title" }))).child(list)
    });

    // When it runs.
    let trig = Some(m.trigger.kind.as_str()).filter(|k| !k.is_empty()).unwrap_or("manual").to_string();
    let trig_items = ["manual", "interval", "join", "rejoin"].iter().map(|k| (k.to_string(), t(&format!("macro.trigOpt.{k}")), true)).collect();
    let mut when = div().flex().flex_col().gap(px(10.)).child(pick(cx, "mf-trig", trig_items, &trig, |form, v| form.m.trigger.kind = v.to_string()));
    if trig == "interval" {
        when = when.child(
            div()
                .flex()
                .items_center()
                .gap(px(10.))
                .child(div().text_size(px(T_M)).text_color(c(TEXT_2)).child(t("macro.everyMin")))
                .child(field(&f.every, None).h(px(H_M)).w(px(84.)))
                .child(pick(cx, "mf-unit", vec![("s".into(), t("macro.every.s"), true), ("min".into(), t("macro.every.min"), true)], if f.every_min { "min" } else { "s" }, |form, v| form.every_min = v == "min")),
        );
    }
    if trig == "join" || trig == "rejoin" {
        let unit = |u: String| div().text_size(px(T_M)).text_color(c(TEXT_2)).child(u);
        when = when.child(
            div()
                .flex()
                .flex_col()
                .gap(px(6.))
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap(px(10.))
                        .child(unit(t("macro.waitL")))
                        .child(field(&f.wait, None).w(px(72.)))
                        .child(unit(t("macro.waitTo")))
                        .child(field(&f.wait_up, None).w(px(72.)))
                        .child(unit(t("macro.unit.s"))),
                )
                .child(small_note(t("macro.waitDesc"))),
        );
    }
    if trig != "manual" {
        let on = m.enabled;
        when = when.child(
            div()
                .flex()
                .items_start()
                .gap(px(12.))
                .child(Switch::new("mf-enabled", on).on_toggle(cx.listener(|r, on: &bool, _, cx| {
                    if let Some(f) = r.auto.macro_form.as_mut() {
                        f.m.enabled = *on;
                    }
                    cx.notify();
                })))
                .child(div().flex().flex_col().gap(px(2.)).child(div().text_size(px(T_M)).font_weight(FontWeight::MEDIUM).child(t("macro.auto"))).child(small_note(t("macro.autoDesc")))),
        );
    }

    // Which accounts.
    let targets = Some(m.targets.as_str()).filter(|k| !k.is_empty()).unwrap_or("selected").to_string();
    let tg_items = ["selected", "all", "accounts"].iter().map(|k| (k.to_string(), t(&format!("macro.tg.{k}")), true)).collect();
    let mut who = div().flex().flex_col().gap(px(10.)).child(pick(cx, "mf-tg", tg_items, &targets, |form, v| form.m.targets = v.to_string()));
    if targets == "accounts" {
        let ticked: Vec<&str> = m.account_ids.iter().map(String::as_str).collect();
        let mut list = div().flex().flex_wrap().gap_x(px(22.)).gap_y(px(10.));
        for (n, a) in root.accounts().iter().enumerate() {
            let id = a.id.as_str().to_string();
            let on = ticked.contains(&id.as_str());
            list = list.child(Check::new(("mf-acc", n), on).label(crate::pages::accounts::label(a)).on_toggle(cx.listener(move |r, on: &bool, _, cx| {
                if let Some(form) = r.auto.macro_form.as_mut() {
                    let ids = &mut form.m.account_ids;
                    ids.retain(|x| x != &id);
                    if *on {
                        ids.push(id.clone());
                    }
                    form.error = None;
                }
                cx.notify();
            })));
        }
        who = who.child(list);
    }
    if targets == "all" && trig != "manual" {
        who = who.child(small_note(t("macro.tg.allOwn")));
    }

    // Hotkey: Ctrl+Alt and a digit; one another macro has can't be picked.
    let hot_now = m.hotkey.map(|n| n.to_string()).unwrap_or_default();
    let mut hk_items = vec![(String::new(), t("macro.hk.none"), true)];
    // One another macro has says whose it is ("3 (Farm)").
    hk_items.extend((1..=9i64).map(|n| match taken.get(&n) {
        Some(owner) => (n.to_string(), format!("{n} ({owner})"), false),
        None => (n.to_string(), n.to_string(), true),
    }));
    let hk_title = if hot_now.is_empty() { t("macro.hotkey") } else { format!("{}: Ctrl+Alt+{hot_now}", t("macro.hotkey")) };
    let hotkey = pick(cx, "mf-hk", hk_items, &hot_now, |form, v| form.m.hotkey = v.parse::<i64>().ok());
    // A hotkey while the app's hotkeys are off (Settings): it won't work until they are on (MacroEditor.tsx).
    let hk_off = !hot_now.is_empty() && Some(root.state.hotkeys.on) == Some(false);
    let hotkey = div().flex().flex_col().gap(px(8.)).child(hotkey).when(hk_off, |d| d.child(small_note(t("macro.hk.off"))));

    // What a wait that runs out does, when a run counts as stuck, how long it may run, its random extras.
    let fail = Some(m.on_fail.as_str()).filter(|k| !k.is_empty()).unwrap_or("stop").to_string();
    let recover = f.steps().iter().any(|x| x.kind == "recover");
    let fail_items = ["stop", "skip", "restart", "rejoin", "alert"].iter().map(|k| (k.to_string(), if *k == "restart" && recover { t("macro.fail.recover") } else { t(&format!("macro.fail.{k}")) }, true)).collect();
    let on_fail = pick(cx, "mf-fail", fail_items, &fail, |form, v| form.m.on_fail = v.to_string());
    let stuck_now = m.stuck_minutes.filter(|n| *n > 0);
    let mut mins = vec![2i64, 5, 10, 30];
    if let Some(n) = stuck_now.filter(|n| !mins.contains(n)) {
        mins.push(n);
        mins.sort_unstable();
    }
    let mut stuck_items = vec![("0".to_string(), t("macro.stuck.off"), true)];
    stuck_items.extend(mins.into_iter().map(|n| (n.to_string(), root.i18n.tv("macro.stuck.after", &[("n", &n.to_string())]), true)));
    // Only a step that looks for something can find nothing (MacroEditor.tsx's LOOK_STEPS, main steps and features).
    const LOOK: [&str; 7] = ["waitImage", "waitText", "waitColour", "waitStill", "clickImage", "clickColour", "follow"];
    let looks = m.steps.iter().chain(m.features.iter().flat_map(|fe| fe.steps.iter())).any(|x| LOOK.contains(&x.kind.as_str()));
    let stuck = pick(cx, "mf-stuck", stuck_items, &stuck_now.unwrap_or(0).to_string(), |form, v| form.m.stuck_minutes = v.parse::<i64>().ok().filter(|n| *n > 0));
    let unit = |u: String| div().text_size(px(T_S)).text_color(c(MUTED)).child(u);
    let limits = div()
        .flex()
        .flex_wrap()
        .gap_x(px(18.))
        .gap_y(px(12.))
        .child(lab(t("macro.e.stopAfterL"), field(&f.max, None).w(px(84.))))
        .child(lab(t("macro.e.randomMs"), div().flex().items_center().gap(px(8.)).child(field(&f.jit_ms, None).w(px(84.))).child(unit(t("macro.unit.s")))))
        .child(lab(t("macro.e.randomPx"), div().flex().items_center().gap(px(8.)).child(field(&f.jit_px, None).w(px(84.))).child(unit("px".into()))));

    // When it runs, on whom, its hotkey: one line under the name (the web editor's), that opens to all of it.
    let mut run_words = crate::pages::auto::when_text(root, m);
    if m.hotkey.is_none() {
        run_words = format!("{run_words}, {}", t("macro.hk.noneLine"));
    }
    let run_open = f.run_open;
    let run_line = hot("mf-run-line")
        .w_full()
        .h(px(H_L))
        .px(px(14.))
        .rounded(px(R_M))
        .border_1()
        .tones(ca(WHITE, 0.03), ca(WHITE, 0.06))
        .edge(c(LINE), ca(WHITE, 0.17))
        .flex()
        .items_center()
        .gap(px(10.))
        .cursor_pointer()
        .child(icon("clock", 15., c(TEXT_2)))
        .child(div().flex_1().min_w_0().truncate().text_size(px(T_M)).text_color(c(TEXT)).child(run_words))
        .child(div().flex_none().text_size(px(T_S)).text_color(c(MUTED)).child(t(if run_open { "common.close" } else { "macro.runChange" })))
        .child(icon(if run_open { "chevronUp" } else { "chevronDown" }, 15., c(MUTED)))
        .on_click(cx.listener(|r, _, _, cx| {
            if let Some(f) = r.auto.macro_form.as_mut() {
                f.run_open = !f.run_open;
            }
            cx.notify();
        }));
    let top = card()
        .child(section(t("macro.trigger"), when))
        .child(section(t("macro.targets"), who))
        .child(section(hk_title, hotkey))
        .child(section(t("macro.onFail"), on_fail))
        .when(looks, |d| d.child(section(t("macro.stuckL"), stuck)))
        .child(limits);

    // The steps.
    let steps = f.steps();
    let deep = depths(steps);
    let count = steps.len();
    let feats = &m.features;
    // Where the features switched on come in (the main steps' safe points), when there are features.
    let safe = if f.sec.is_none() && !feats.is_empty() { safe_ends(steps) } else { Vec::new() };
    let dragged = f.step_drag.map(|(from, len)| from..from + len);
    // A row dragged by its grip: the rows move as it passes over others (as the web editor's did); let go anywhere ends it.
    let mut rows = div()
        .id("mf-rows")
        .flex()
        .flex_col()
        .when(dragged.is_some(), |d| d.cursor_grabbing())
        .on_mouse_up(MouseButton::Left, cx.listener(|r, _, _, cx| end_step_drag(r, cx)))
        .on_mouse_up_out(MouseButton::Left, cx.listener(|r, _, _, cx| end_step_drag(r, cx)));
    // Add step's kinds: under a row's "+" when one was pressed, else under the Add step button.
    let mut fit = kinds_fit(steps, f.add_at(), f.sec.is_some());
    if f.simple {
        fit.retain(|k| matches!(*k,"click"|"move"|"key"|"wait"|"waitColour"|"waitImage"|"loop"|"stop"|"type"|"scroll"));
    }
    let mut add_kinds = f.adding.then(|| add_list(root, f, &fit, cx));
    // A long list: only the rows near the view are drawn, the others are space of their height (measured once drawn,
    // else the average of those measured). Where the list stands comes from the frame before: one scroll step late,
    // which NEAR_PX covers; a jump further asks for another frame at once.
    let draw_near = count >= DRAW_NEAR_FROM;
    let mut near_y = 0f32;
    let mut near_gap = 0f32;
    let (near_top, near_view) = f.near_at.get();
    let near_view = if near_view > 0. { near_view } else { 1200. };
    let (near_from, near_to) = (-near_top - NEAR_PX, -near_top + near_view + NEAR_PX);
    let near_guess = {
        let tall = f.near_tall.borrow();
        if tall.is_empty() { 52. } else { tall.values().sum::<f32>() / tall.len() as f32 }
    };
    if draw_near {
        let at = f.near_at.clone();
        rows = rows.child(
            canvas(
                move |b, window, _| {
                    let (old_top, old_view) = at.get();
                    let now = (f32::from(b.origin.y), f32::from(window.viewport_size().height));
                    at.set(now);
                    if (now.0 - old_top).abs() > NEAR_PX / 3. || now.1 != old_view {
                        window.request_animation_frame();
                    }
                },
                |_, _, _, _| {},
            )
            .h(px(0.)),
        );
    }
    // A folded block's rows after its opener are not drawn (MacroEditor.tsx's shapes: hidden).
    let mut hide_to: Option<usize> = None;
    for (i, st) in steps.iter().enumerate() {
        if hide_to.is_some_and(|e| i <= e) {
            continue;
        }
        let kind = st.kind.as_str();
        let open = f.open == Some(i);
        if draw_near {
            // A folded block's opener hides its rows here as well, drawn or not.
            if opener(kind) && is_folded(st) {
                hide_to = block_end(steps, i);
            }
            let h = f.near_tall.borrow().get(&i).copied().unwrap_or(near_guess);
            let keep = open || f.add_here == Some(i) || f.step_drag.is_some_and(|(from, _)| from == i) || running_at == Some(i);
            let far = near_y + h < near_from || near_y > near_to;
            near_y += h;
            if far && !keep {
                near_gap += h;
                continue;
            }
            if near_gap > 0. {
                rows = rows.child(div().h(px(near_gap)).flex_none());
                near_gap = 0.;
            }
        }
        // This step's rows, measured as drawn (a long list).
        let outer = std::mem::replace(&mut rows, div().id(("mf-steprows", i)).flex().flex_col());
        let indent = deep.get(i).copied().unwrap_or(0) as f32 * 20.;
        let quiet = ender(kind) || kind == "else";
        let has_body = !ender(kind) && !matches!(kind, "else" | "break" | "stop" | "recover" | "rejoin");
        let mine: Vec<&Prob> = probs.iter().filter(|p| p.step == Some(i) && p.sec == f.sec).collect();
        let bad = mine.iter().any(|p| !p.warn);
        let warn = !bad && !mine.is_empty();
        // An If or a Repeat with its end folds to its one row: "· 4 steps", and how many problems are hidden in it.
        let end = if opener(kind) { block_end(steps, i) } else { None };
        let fold = end.is_some() && is_folded(st);
        if fold {
            hide_to = end;
        }
        let hidden_bad = if fold { probs.iter().filter(|p| !p.warn && p.sec == f.sec && p.step.is_some_and(|k| k > i && end.is_some_and(|e| k <= e))).count() } else { 0 };
        // Between the rows: a "+" under the mouse puts a step at that place (MacroEditor.tsx's mc-ins).
        rows = rows.child(if dragged.is_some() {
            div().h(px(8.)).into_any_element()
        } else {
            let g = SharedString::from(format!("mf-ins-{i}"));
            let tip: SharedString = t("macro.insHere").into();
            div()
                .id(("mf-ins", i))
                .group(g.clone())
                .ml(px(indent + 24.))
                .h(px(8.))
                .flex()
                .items_center()
                .gap(px(4.))
                .cursor_pointer()
                .child(div().flex_none().size(px(16.)).rounded_full().bg(c(PANEL)).border_1().border_color(ca(FACE, 0.6)).flex().items_center().justify_center().opacity(0.).group_hover(g.clone(), |s| s.opacity(1.)).child(icon("plus", 10., c(FACE))))
                .child(div().flex_1().h(px(1.)).bg(ca(FACE, 0.)).group_hover(g, |s| s.bg(ca(FACE, 0.45))))
                .tooltip(move |_, cx| cx.new(|_| Tip(tip.clone())).into())
                .on_click(edit(cx, move |form| {
                    if form.adding && form.add_here == Some(i) {
                        form.adding = false;
                        form.add_here = None;
                    } else {
                        form.adding = true;
                        form.add_here = Some(i);
                        form.keys = false;
                    }
                }))
                .into_any_element()
        });
        if f.add_here == Some(i) {
            if let Some(p) = add_kinds.take() {
                rows = rows.child(div().ml(px(indent + 24.)).mr(px(4. * H_S + 6.)).mb(px(6.)).child(p));
            }
        }
        let fold_button = end.map(|_| {
            IconButton::new(("mf-fold", i), if fold { "chevronRight" } else { "chevronDown" })
                .size(H_S)
                .tip(t(if fold { "macro.block.unfold" } else { "macro.block.fold" }))
                .on_click(edit(cx, move |form| form.toggle_fold(i)))
        });
        let folded_words = fold.then(|| root.i18n.tn("macro.block.steps", f.inner_steps(i) as i64, &[]));
        let hidden_mark = (hidden_bad > 0).then(|| {
            let tip: SharedString = root.i18n.tn("macro.block.probs", hidden_bad as i64, &[]).into();
            div()
                .id(("mf-hidden-bad", i))
                .flex_none()
                .min_w(px(20.))
                .h(px(20.))
                .px(px(6.))
                .rounded_full()
                .border_1()
                .border_color(c(BAD))
                .flex()
                .items_center()
                .justify_center()
                .text_size(px(T_XS))
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(c(BAD))
                .child(hidden_bad.to_string())
                .tooltip(move |_, cx| cx.new(|_| Tip(tip.clone())).into())
        });
        let main = hot(("mf-step", i))
            .flex_1()
            .min_w_0()
            .h(px(H_L))
            .px(px(10.))
            .flex()
            .items_center()
            .gap(px(10.))
            .rounded(px(R_M))
            .map(|d| if open { d.tones(ca(WHITE, 0.09), ca(WHITE, 0.09)) } else { d })
            .cursor_pointer()
            .child(div().w(px(24.)).flex_none().text_size(px(T_S)).text_color(c(MUTED)).font_features(tnum()).child((i + 1).to_string()))
            // (What is wrong with it is said under it; its icon takes that colour.)
            .child(icon(step_icon(kind), 15., if bad { c(BAD) } else if warn { c(WARN) } else if opener(kind) { c(ONLINE) } else { c(TEXT_2) }))
            .child(
                div()
                    .map(|d| if fold { d.flex_shrink(1.) } else { d.flex_1() })
                    .min_w_0()
                    .truncate()
                    .text_size(px(T_M))
                    .font_weight(FontWeight::MEDIUM)
                    .text_color(if quiet { c(MUTED) } else { c(TEXT) })
                    .child(step_text(root, m, &others, st, i + 1)),
            )
            .when_some(folded_words, |d, w| d.child(div().flex_none().text_size(px(T_S)).text_color(c(MUTED)).child(w)).child(div().flex_1()))
            .children(hidden_mark)
            .when(running_at == Some(i), |d| d.child(div().flex_none().text_size(px(T_S)).font_weight(FontWeight::SEMIBOLD).text_color(c(OK)).child(t("macro.run.here"))))
            .on_click(cx.listener(move |r, _, window, cx| open_step(r, if open { None } else { Some(i) }, window, cx)));
        let too_many = root.i18n.tv("macro.err.tooMany", &[("max", &MAX_STEPS.to_string())]);
        // The grip: an If or a Repeat takes its whole block with it; an End moves with its block only.
        let grip = if ender(kind) {
            div().w(px(20.)).flex_none().into_any_element()
        } else {
            div()
                .id(("mf-grip", i))
                .w(px(20.))
                .h(px(H_L))
                .flex_none()
                .flex()
                .items_center()
                .justify_center()
                .cursor_grab()
                .child(icon("grip", 14., if dragged.as_ref().is_some_and(|d| d.contains(&i)) { c(TEXT) } else { c(DIM) }))
                .on_mouse_down(
                    MouseButton::Left,
                    cx.listener(move |r, _, _, cx| {
                        if let Some(f) = r.auto.macro_form.as_mut() {
                            let (a, b) = span(f.steps(), i);
                            f.step_drag = Some((a, b - a + 1));
                        }
                        cx.stop_propagation();
                        cx.notify();
                    }),
                )
                .into_any_element()
        };
        // The arrows that move it show while the mouse is on its row: beside the one that opens it, every row had two
        // of the same mark.
        let arrows = |up: AnyElement, down: AnyElement| div().ml(px(8.)).flex().flex_none().gap(px(2.)).opacity(0.).group_hover("mf-line", |d| d.opacity(1.)).child(up).child(down);
        let mut line = div()
            .group("mf-line")
            .ml(px(indent))
            .flex()
            .items_center()
            .gap(px(2.))
            .when(dragged.as_ref().is_some_and(|d| d.contains(&i)), |d| d.opacity(0.55))
            .when(dragged.is_some(), |d| {
                d.on_mouse_move(cx.listener(move |r, ev: &MouseMoveEvent, _, cx| {
                    let Some(f) = r.auto.macro_form.as_mut() else { return };
                    if ev.pressed_button != Some(MouseButton::Left) {
                        f.step_drag = None;
                        return cx.notify();
                    }
                    let was = f.step_drag;
                    f.drag_over(i);
                    if f.step_drag != was {
                        push_game(r);
                        cx.notify();
                    }
                }))
            })
            .when(f.debug, |d| d.child(IconButton::new(("mf-break",i),"flag").size(H_S)
                .selected(f.breakpoints.contains(&(f.sec.clone(),i))).tip(t("macro.break")).disabled(trying)
                .on_click(edit(cx,move |f| {
                    let at=(f.sec.clone(),i);
                    if !f.breakpoints.remove(&at) {f.breakpoints.insert(at);}
                }))))
            .child(grip)
            .children(fold_button)
            .child(main)
            .child(if has_body {
                IconButton::new(("mf-open", i), if open { "chevronUp" } else { "chevronDown" })
                    .size(H_S)
                    .tip(t(if open { "macro.stepClose" } else { "macro.stepOpen" }))
                    .on_click(cx.listener(move |r, _, window, cx| open_step(r, if open { None } else { Some(i) }, window, cx)))
                    .into_any_element()
            } else {
                div().w(px(H_S)).flex_none().into_any_element()
            })
            // An arrow that can't move the step (the first one's up, the last one's down, a block's end) leaves its
            // place empty, as the preset editor does: a greyed one read as another icon weight (review 5.3).
            .child(arrows(if i == 0 || ender(kind) {
                div().w(px(H_S)).flex_none().into_any_element()
            } else {
                IconButton::new(("mf-up", i), "chevronUp").size(H_S).tip(t("lo.up")).on_click(edit(cx, move |form| form.move_step(i, -1))).into_any_element()
            }, if block_end(steps, i).unwrap_or(i) + 1 >= count || ender(kind) {
                div().w(px(H_S)).flex_none().into_any_element()
            } else {
                IconButton::new(("mf-down", i), "chevronDown").size(H_S).tip(t("lo.down")).on_click(edit(cx, move |form| form.move_step(i, 1))).into_any_element()
            }));
        if !ender(kind) {
            line = line.child(step_more(root, f, i, kind, too_many, cx));
        } else {
            line = line.child(div().w(px(H_S)).flex_none());
        }
        rows = rows.child(line);
        // Under a closed row: its note, and where Try it stopped.
        let under_ml = indent + 66.;
        if let Some(note) = st.note.as_ref().filter(|n| !open && !n.is_empty()) {
            rows = rows.child(div().ml(px(under_ml)).mb(px(4.)).text_size(px(T_S)).text_color(c(MUTED)).child(note.clone()));
        }
        if let Some((_, why)) = stopped.as_ref().filter(|(k, _)| *k == i) {
            let words = if why.is_empty() || why == "notFound" || why == "timeout" { t("macro.stop.here") } else { root.i18n.tv("macro.stop.hereWhy", &[("why", &crate::pages::auto::why_text(root, why))]) };
            rows = rows.child(div().ml(px(under_ml)).mb(px(4.)).child(bad_line(words, false)));
        }
        if open && has_body {
            rows = rows.child(div().ml(px(indent + 56.)).mr(px(4. * H_S + 6.)).mt(px(2.)).mb(px(8.)).pl(px(16.)).py(px(4.)).border_l_2().border_color(ca(WHITE, 0.1)).child(step_body(root, f, i, st, &others, win.is_some(), &mine, cx)));
        } else if !mine.is_empty() {
            // What is wrong, under its row (not only a dot), and a closed row's Fix that opens it.
            // A step with no area to look in: its own fix (MacroEditor.tsx's fixOf "area"); else Fix opens it.
            let area_fix = mine.iter().find(|p| !p.warn).is_some_and(|p| p.fix == Some("area"));
            let fix = (!open && bad).then(|| {
                if area_fix {
                    Button::new(("mf-fix", i), t("macro.fix.area")).small().on_click(cx.listener(move |r, _, window, cx| fix_area(r, i, window, cx)))
                } else {
                    Button::new(("mf-fix", i), t("macro.fix")).small().on_click(cx.listener(move |r, _, window, cx| open_step(r, Some(i), window, cx)))
                }
            });
            rows = rows.child(
                div()
                    .ml(px(indent + 66.))
                    .mr(px(4. * H_S + 6.))
                    .mb(px(6.))
                    .flex()
                    .items_center()
                    .gap(px(10.))
                    .child(div().flex_1().min_w_0().flex().flex_col().gap(px(4.)).children(mine.iter().map(|p| bad_line(p.bare.clone(), p.warn))))
                    .children(fix),
            );
        }
        if safe.contains(&i) || (fold && end.is_some_and(|e| safe.contains(&e))) {
            rows = rows.child(
                div()
                    .ml(px(22.))
                    .my(px(4.))
                    .h(px(28.))
                    .px(px(10.))
                    .rounded(px(R_S))
                    .border_1()
                    .border_dashed()
                    .border_color(ca(FACE, 0.45))
                    .flex()
                    .items_center()
                    .gap(px(8.))
                    .text_size(px(T_S))
                    .text_color(c(TEXT_2))
                    .child(icon("layers", 13., c(FACE)))
                    .child(t("macro.feat.here")),
            );
        }
        let mine_rows = std::mem::replace(&mut rows, outer);
        rows = if draw_near {
            let tall = f.near_tall.clone();
            rows.child(mine_rows.relative().child(canvas(move |b, _, _| {
                tall.borrow_mut().insert(i, f32::from(b.size.height));
            }, |_, _, _, _| {}).absolute().inset_0()))
        } else {
            rows.child(mine_rows)
        };
    }
    if near_gap > 0. {
        rows = rows.child(div().h(px(near_gap)).flex_none());
    }

    // Add step (its kinds: add_list), and Record.
    let rec = root.state.macro_recording.as_ref();
    let open_here = f.adding && f.add_here.is_none();
    let mut add = div().flex().flex_col().gap(px(12.)).child(
        div()
            .flex()
            .items_center()
            .gap(px(8.))
            .child(
                Button::new("mf-add", t("macro.addStep")).icon("plus").icon_end(if open_here { "chevronUp" } else { "chevronDown" }).on_click(edit(cx, |form| {
                    // (Open under a row's "+": it comes here instead.)
                    if form.add_here.take().is_some() {
                        form.adding = true;
                    } else {
                        form.adding = !form.adding;
                    }
                    form.keys = false;
                })),
            )
            .child(
                Button::new("mf-rec", t("macro.recordBtn"))
                    .icon("record")
                    .tip(t(if win.is_some() { "macro.rec.tip" } else { "macro.need.record" }))
                    .disabled(win.is_none() || rec.is_some())
                    .on_click(cx.listener(|r, _, _, cx| record(r, cx))),
            ),
    );
    // (Not placed under a row, as its "+" is gone with the rows: here.)
    if let Some(p) = add_kinds.take() {
        add = add.child(p);
    }

    // A recording under way (its countdown, then its steps so far), or its steps waiting to be added.
    let recording = rec.filter(|_| f.recording).map(|rec| {
        let left = rec.starts_at.map_or(0, |at| at.unix_secs() - crate::time::now_secs());
        let words = if left > 0 { root.i18n.tv("macro.rec.startIn", &[("n", &left.to_string())]) } else { root.i18n.tv(if count > 0 { "macro.rec.new" } else { "macro.rec.count" }, &[("n", &rec.steps.to_string())]) };
        div()
            .px(px(14.))
            .py(px(10.))
            .rounded(px(R_M))
            .bg(ca(BAD, 0.1))
            .flex()
            .items_center()
            .gap(px(10.))
            .child(div().size(px(9.)).flex_none().rounded_full().bg(c(BAD)))
            .child(div().text_size(px(T_M)).font_weight(FontWeight::SEMIBOLD).child(words))
            .child(div().flex_1().text_size(px(T_S)).text_color(c(MUTED)).child(t("macro.rec.hint")))
            .child(Button::new("mf-rec-stop", t("macro.rec.stop")).icon("stop").small().on_click(cx.listener(|r, _, _, cx| {
                r.send(Cmd::StopRecording);
                cx.notify();
            })))
    });
    let pending = f.pending.as_ref().map(|p| {
        let n = p.0.len() as i64;
        div()
            .px(px(14.))
            .py(px(10.))
            .rounded(px(R_M))
            .bg(ca(WHITE, 0.05))
            .flex()
            .flex_wrap()
            .items_center()
            .gap(px(8.))
            .child(div().flex_1().text_size(px(T_M)).font_weight(FontWeight::SEMIBOLD).child(root.i18n.tn("macro.rec.done", n, &[])))
            .child(Button::new("mf-rec-add", t("macro.rec.append")).primary().small().on_click(edit(cx, |form| {
                if let Some((more, _)) = form.pending.take() {
                    if let Some(l) = form.steps_mut() {
                        l.extend(more);
                    }
                }
            })))
            .child(Button::new("mf-rec-swap", t("macro.rec.replace")).small().on_click(edit(cx, |form| {
                if let Some((steps, size)) = form.pending.take() {
                    if let Some(l) = form.steps_mut() {
                        *l = steps;
                    }
                    form.m.recorded_size = Some(size);
                    form.open = None;
                    form.remap(|_| None);
                }
            })))
            .child(Button::new("mf-rec-drop", t("macro.rec.discard")).quiet().small().on_click(edit(cx, |form| form.pending = None)))
    });

    let paused = run.is_some_and(|v| v.live() && v.reason.as_deref()==Some("manual"));
    let controls=div().flex().flex_wrap().items_center().gap(px(6.))
        .child(Segmented::new("mf-simple", if f.simple { "basic" } else { "full" }).item("basic", t("macro.basic")).item("full", t("macro.advanced")).on_select({
            let this = cx.weak_entity();
            move |key, window, cx| {
                let simple = key.as_ref() == "basic";
                let _ = this.update(cx, |r, cx| {
                    if let Some(f) = r.auto.macro_form.as_mut() {
                        f.error = None;
                        f.simple = simple;
                        if simple {
                            f.run_open = false;
                        }
                        fill(f, window, cx);
                    }
                    cx.notify();
                });
            }
        }))
        .child(div().flex_1())
        .child(Button::new("mf-undo",t("macro.undoEdit")).small().quiet().icon("chevronLeft").disabled(trying||f.history.borrow().past.is_empty())
            .on_click(cx.listener(|r,_,w,cx| restore_snap(r,-1,w,cx))))
        .child(Button::new("mf-redo",t("macro.redoEdit")).small().quiet().icon("chevronRight").disabled(trying||f.history.borrow().next.is_empty())
            .on_click(cx.listener(|r,_,w,cx| restore_snap(r,1,w,cx))))
        .child(tool("mf-debug",Some("flag"),f.debug).child(t("macro.debug")).on_click(edit(cx,|f|f.debug= !f.debug)));
    let debug=(f.debug || paused).then(|| {
        let msg=if paused {format!("{} {}",t("macro.atStep"),running_at.unwrap_or(0)+1)} else {t("macro.debugHelp")};
        div().flex().flex_wrap().items_center().gap(px(6.)).p(px(8.)).bg(c(INSET)).rounded(px(R_M))
            .child(div().flex_1().min_w(px(120.)).text_size(px(T_S)).text_color(if paused {c(WARN)} else {c(TEXT_2)}).child(msg))
            .child(Button::new("mf-next",t("macro.stepOnce")).icon("skipNext").small().disabled(win.is_none() || (trying && !paused))
                .on_click(cx.listener(move |r,_,w,cx|{
                    if paused {continue_trial(r,true)} else {start_trial(r,w,cx,true)}
                })))
            .when(paused,|d|d.child(Button::new("mf-go",t("macro.resumeHud")).icon("play").small().primary()
                .on_click(cx.listener(|r,_,_,_|continue_trial(r,false)))))
    });
    let recover=f.recovery.as_ref().map(|snap|div().flex().items_center().gap(px(8.)).p(px(10.)).rounded(px(R_M)).bg(ca(WARN,0.12))
        .child(icon("history",16.,c(WARN)))
        .child(div().min_w_0().flex_1().truncate().child(format!("{}: {}",t("macro.draftFound"),snap.boxes[0])))
        .child(Button::new("mf-recover",t("macro.restoreDraft")).small().disabled(trying)
            .on_click(cx.listener(|r,_,w,cx| restore_snap(r,0,w,cx))))
        .child(IconButton::new("mf-drop","x").size(H_M).tip(t("macro.dropDraft")).on_click(cx.listener(|r,_,_,cx|{
            if let Some(f)=r.auto.macro_form.as_mut() {
                f.recovery=None;
                f.history.borrow_mut().dirty=true;
                let id=f.m.id.clone();
                r.send(Cmd::MacroRecovery{id,write:true,data:serde_json::Value::Null});
                cx.notify();
            }
        }))));
    let steps_card = card()
        .gap(px(14.))
        .child(
            section_head(t("macro.steps"), Some(count))
                .when(!f.simple && feats.is_empty(), |d| d.child(feat_add(root, "mf-feat-add-head", cx))),
        )
        .children(feat_tabs(root, f, &probs[..], cx))
        .children(feat_head(root, f, &probs[..], cx))
        .children(recording)
        .children(pending)
        .when(count == 0, |d| d.child(small_note(t(if f.sec.is_some() { "macro.feat.noSteps" } else { "macro.noSteps" }))))
        .when(count > 0, |d| d.child(rows))
        .child(add);

    let game = game_card(root, f, pic_w, run, cx);
    let player = (!f.simple).then(|| player_card(root, f, cx));

    // The steps are the form's main thing: they lead, with the game and the settings in a column beside them when
    // there is room.
    let body = if wide {
        div()
            .px(px(SIDE))
            .pt(px(4.))
            .pb(px(32.))
            .flex()
            .items_start()
            .gap(px(GRID_GAP))
            .child(div().flex_1().min_w_0().flex().flex_col().gap(px(GRID_GAP)).children(todo_box).child(div().flex().flex_col().gap(px(10.)).children(recover).child(head_row).child(controls).children(debug).when(!f.simple, |d| d.child(run_line).when(run_open, |d| d.child(top)))).children(templates).child(steps_card).children(player))
            .child(div().w(px(side_w)).flex_none().flex().flex_col().gap(px(GRID_GAP)).child(game))
    } else {
        div().px(px(SIDE)).pt(px(4.)).pb(px(32.)).flex().flex_col().gap(px(GRID_GAP)).children(todo_box).child(div().flex().flex_col().gap(px(10.)).children(recover).child(head_row).child(controls).children(debug).when(!f.simple, |d| d.child(run_line).when(run_open, |d| d.child(top)))).children(templates).child(steps_card).child(game).children(player)
    };

    // When it runs, on whom, its hotkey, how many steps: the web editor's summary line, said at once under its name.
    let mut summary: Vec<(String, Option<Hsla>)> = Vec::new();
    summary.push((root.i18n.tn("au.stepsN", m.steps.len() as i64, &[]), Some(c(TEXT_2))));
    // (The full editor says it on the line under the name, which opens.)
    if f.simple {
        summary.push((crate::pages::auto::when_text(root, m), None));
    }
    if trying {
        summary.push((t("macro.run.here"), Some(c(OK))));
    }
    let typed = text(&f.name, cx);
    let kind_title = t(if f.is_new { "macro.newTitle" } else { "macro.editTitle" });
    let header = div()
        .flex_none()
        .px(px(SIDE))
        .pt(px(14.))
        .pb(px(18.))
        .flex()
        .flex_col()
        .gap(px(8.))
        .child(
            div()
                .flex()
                .items_center()
                .gap(px(4.))
                .child(tool("mf-back", Some("chevronLeft"), false).ml(px(-10.)).child(t("nav.auto")).on_click(cx.listener(|r, _, window, cx| leave(r, window, cx))))
                .child(div().text_size(px(T_M)).text_color(c(DIM)).child("/"))
                .child(div().px(px(6.)).text_size(px(T_M)).text_color(c(MUTED)).child(kind_title.clone())),
        )
        .child(div().text_size(px(T_TITLE)).line_height(px(38.)).font_weight(FontWeight::BOLD).truncate().child(if typed.trim().is_empty() { kind_title } else { typed }))
        .child(facts(summary));

    let del = (!f.is_new).then(|| {
        let id = m.id.clone();
        Button::new("mf-del-macro", t("macro.delete")).icon("trash").danger().on_click(cx.listener(move |r, _, window, cx| {
            let name = r.auto.macro_form.as_ref().map(|f| f.name.read(cx).value().trim().to_string()).unwrap_or_default();
            let id = id.clone();
            r.confirm(r.tr("macro.deleteTitle"), r.i18n.tv("macro.deleteQ", &[("name", &name)]), r.tr("macro.delete"), true, None, window, cx, move |r, cx| {
                let Some(link) = r.link.clone() else { return };
                let rx = link.typed::<()>(Cmd::DeleteMacro { id: id.to_string() });
                answer(rx, cx, move |r, answer, cx| {
                    match answer {
                        Ok(Ok(_)) => {
                            close(r, cx);
                            r.toast = Some((r.tr("macro.deleted"), "ok".into()));
                        }
                        Ok(Err(e)) => r.toast = Some((e, "bad".into())),
                        Err(_) => {}
                    }
                    cx.notify();
                });
            });
        }))
    });
    // The foot: the error, or (once Save or Try was pressed) how many problems stop it; a click opens the first.
    let errors: Vec<&Prob> = probs.iter().filter(|p| !p.warn).collect();
    let first_step = errors.iter().find(|p| p.step.is_some() || p.sec.is_some()).map(|p| (p.step, p.sec.clone()));
    let say = f.error.clone().or_else(|| (f.tried && !errors.is_empty()).then(|| root.i18n.tn("macro.problemsN", errors.len() as i64, &[])));
    // The first problem a name would fix (the macro's, or an area's): "Name it" takes you to the box
    // (MacroEditor.tsx's fixOf "name").
    let name_fix = errors.first().and_then(|p| p.fix).filter(|x| matches!(*x, "name" | "areaName")).filter(|_| say.is_some()).map(|x| {
        let area = x == "areaName";
        Button::new("mf-fix-name", t("macro.fix.name")).small().on_click(cx.listener(move |r, _, window, cx| fix_name(r, area, window, cx)))
    });
    let foot = div()
        .flex_none()
        .px(px(SIDE))
        .py(px(14.))
        .border_t_1()
        .border_color(c(LINE))
        .bg(ca(TEXT, 0.035))
        .flex()
        .items_center()
        .gap(px(10.))
        .children(del)
        .child(
            // (As wide as its words: the empty rest of the foot leads nowhere.)
            div().flex_1().min_w_0().flex().child(div().id("mf-foot-say").min_w_0().when_some(say, |d, e| {
                d.flex()
                    .items_center()
                    .gap(px(8.))
                    .text_size(px(T_M))
                    .text_color(c(BAD))
                    .child(icon("alert", 15., c(BAD)))
                    .child(div().min_w_0().child(e))
                    .when_some(first_step, |d, at| {
                        d.cursor_pointer().on_click(cx.listener(move |r, _, window, cx| {
                            if let Some(f) = r.auto.macro_form.as_mut() {
                                show_at(f, at.clone(), window, cx);
                            }
                            cx.notify();
                        }))
                    })
            })),
        )
        .children(name_fix)
        .child(Button::new("mf-cancel", t("common.cancel")).quiet().on_click(cx.listener(|r, _, window, cx| leave(r, window, cx))))
        .child(Button::new("mf-save", t("macro.save")).icon("check").primary().disabled(f.saving).on_click(cx.listener(|r, _, window, cx| save(r, window, cx))));

    div()
        .id("mf-form")
        .size_full()
        .rounded(px(R_PANEL))
        .bg(c(PANEL))
        .overflow_hidden()
        .flex()
        .flex_col()
        .child(header)
        // (The bar at its right edge, always there, says more is below: no fade.)
        .child(
            div()
                .relative()
                .flex_1()
                .min_h_0()
                .child(div().id("mf-form-body").size_full().overflow_y_scroll().track_scroll(&f.scroll).child(body))
                .child(crate::pages::auto::scroll_bar("mf-form-bar", &f.scroll)),
        )
        .child(foot)
        .into_any_element()
}

fn continue_trial(r:&Root,step:bool) {
    if let Some(trial)=r.auto.macro_form.as_ref().and_then(|f|f.trial.as_ref()) {
        r.send(Cmd::MacroContinue{id:trial.id.clone(),step});
    }
}
