// ───────────────────────── the form's boxes ─────────────────────────
use super::*;

pub(super) fn mk_box(hint: String, value: String, window: &mut Window, cx: &mut Context<Root>) -> Entity<InputState> {
    let e = cx.new(|cx| InputState::new(window, cx).placeholder(hint));
    if !value.is_empty() {
        e.update(cx, |st, cx| st.set_value(value, window, cx));
    }
    e
}

pub(super) fn set_box(e: &Entity<InputState>, v: String, window: &mut Window, cx: &mut Context<Root>) {
    if text(e, cx) != v {
        e.update(cx, |b, cx| b.set_value(v, window, cx));
    }
}

/// A box for an area's name, a setting's name or a choice's options: what is typed goes to the macro.
pub(super) fn list_box(kind: ListBox, key: String, value: String, window: &mut Window, cx: &mut Context<Root>) -> Entity<InputState> {
    let e = mk_box(String::new(), value, window, cx);
    cx.subscribe(&e, move |r: &mut Root, e, ev: &InputEvent, cx| {
        if matches!(ev, InputEvent::Change) {
            let t = e.read(cx).value().to_string();
            if let Some(f) = r.auto.macro_form.as_mut() {
                f.list_typed(kind, &key, &t);
            }
            cx.notify();
        }
    })
    .detach();
    e
}

/// The areas' and settings' boxes follow the macro's areas and settings (one made for each new one, gone with it).
pub(super) fn sync_lists(f: &mut Form, window: &mut Window, cx: &mut Context<Root>) {
    let areas: Vec<(String, String)> = f.m.areas.iter().map(|a| (a.name.clone(), a.label.clone())).collect();
    let opts: Vec<(String, String, String)> = f
        .m
        .options
        .iter()
        .map(|o| {
            let words = o.choices.as_deref().unwrap_or_default().join(", ");
            (o.name.clone(), o.label.clone(), if matches!(o.kind.as_str(), "choice" | "list") { words } else { String::new() })
        })
        .collect();
    let sync = |list: &mut Vec<(String, Entity<InputState>)>, want: Vec<(String, String)>, kind: ListBox, window: &mut Window, cx: &mut Context<Root>| {
        list.retain(|(k, _)| want.iter().any(|(n, _)| n == k));
        for (name, value) in want {
            match list.iter().find(|(k, _)| *k == name) {
                Some((_, e)) => {
                    // The words typed stay as typed (a choice's "a, b," reads as "a, b").
                    if !matches!(kind, ListBox::Choices) {
                        set_box(e, value, window, cx);
                    }
                }
                None => {
                    let e = list_box(kind, name.clone(), value, window, cx);
                    list.push((name, e));
                }
            }
        }
    };
    sync(&mut f.area_boxes, areas, ListBox::Area, window, cx);
    sync(&mut f.opt_boxes, opts.iter().map(|(n, l, _)| (n.clone(), l.clone())).collect(), ListBox::Label, window, cx);
    sync(&mut f.choice_boxes, opts.into_iter().filter(|(_, _, c)| !c.is_empty()).map(|(n, _, c)| (n, c)).collect(), ListBox::Choices, window, cx);
    let counters: Vec<(String, String)> = f
        .counters()
        .into_iter()
        .map(|c| {
            let label = counter_name(&f.m, &c).to_string();
            (c, label)
        })
        .collect();
    sync(&mut f.counter_boxes, counters, ListBox::Counter, window, cx);
}

/// The open step's boxes filled from the step, the lists' boxes from the macro.
pub(super) fn fill(f: &mut Form, window: &mut Window, cx: &mut Context<Root>) {
    if let Some(st) = f.open.and_then(|i| f.steps().get(i)) {
        let vals: Vec<String> = specs(st, &f.m).into_iter().map(|(path, _, bx)| shown_in(&f.m, st, path, bx)).collect();
        let note = st.note.clone().unwrap_or_default();
        for (n, v) in vals.into_iter().enumerate() {
            if let Some(b) = f.boxes.get(n) {
                set_box(b, v, window, cx);
            }
        }
        set_box(&f.note, note, window, cx);
    }
    sync_lists(f, window, cx);
    // The feature shown: its name (its switch's label) and how often it plays; the panel's tab shown: its name.
    if let Some(fe) = f.sec.as_deref().and_then(|id| feat_of(&f.m, id)) {
        let label = f.m.option(&fe.option).map(|o| o.label.clone()).unwrap_or_default();
        let every = fe.every_ms.map(|ms| trim(ms as f64 / if f.feat_every_min { 60000. } else { 1000. }));
        set_box(&f.feat_name, label, window, cx);
        if let Some(e) = every {
            set_box(&f.feat_every, e, window, cx);
        }
    }
    if let Some(tab) = f.cur_tab() {
        set_box(&f.tab_name, tab, window, cx);
    }
    // Add step's search starts empty each time it opens (the web editor's list was made anew).
    if !f.adding {
        set_box(&f.search, String::new(), window, cx);
    }
}

/// The settings' boxes from the macro (a template taken).
pub(super) fn load_top(f: &mut Form, window: &mut Window, cx: &mut Context<Root>) {
    let secs = f.m.trigger.every_seconds.unwrap_or(300) as f64;
    f.every_min = secs >= 60. && secs % 60. == 0.;
    let every = trim(if f.every_min { secs / 60. } else { secs });
    let t = &f.m.trigger;
    let vals = [
        (f.name.clone(), f.m.name.clone()),
        (f.every.clone(), every),
        (f.max.clone(), trim(f.m.max_minutes as f64)),
        (f.jit_ms.clone(), trim(f.m.jitter_ms as f64 / 1000.)),
        (f.jit_px.clone(), trim(f.m.jitter_px as f64)),
        (f.wait.clone(), t.wait_seconds.map(|n| trim(n as f64)).unwrap_or_default()),
        (f.wait_up.clone(), t.wait_up_to.map(|n| trim(n as f64)).unwrap_or_default()),
    ];
    for (e, v) in vals {
        set_box(&e, v, window, cx);
    }
}

/// A new macro (None), or one of the saved ones to change.
pub fn open(r: &mut Root, m: Option<MacroDoc>, window: &mut Window, cx: &mut Context<Root>) {
    // (One with no id yet is new too: a macro read from a file, saved as a new one.)
    let is_new = m.as_ref().is_none_or(|m| m.id.is_empty());
    let mut m = match m {
        // What it has over the blank's defaults (MacrosView.tsx's importFile: { ...blankMacro(), ...m, id: '' }).
        Some(mut given) if is_new => {
            given.id = String::new();
            given.stuck_minutes = given.stuck_minutes.or(Some(5));
            given
        }
        Some(m) => m,
        None => MacroDoc { enabled: true, stuck_minutes: Some(5), ..Default::default() },
    };
    mark_todos(&mut m);
    let watch =|e: &Entity<InputState>, cx: &mut Context<Root>| {
        cx.subscribe(e, |_, _, ev: &InputEvent, cx| {
            if matches!(ev, InputEvent::Change) {
                cx.notify();
            }
        })
        .detach();
    };
    let name = mk_box(r.tr("macro.namePh"), String::new(), window, cx);
    let every = mk_box("5".into(), String::new(), window, cx);
    let max = mk_box("10".into(), String::new(), window, cx);
    let jit_ms = mk_box("0.04".into(), String::new(), window, cx);
    let jit_px = mk_box("3".into(), String::new(), window, cx);
    let wait = mk_box("30".into(), String::new(), window, cx);
    let wait_up = mk_box("60".into(), String::new(), window, cx);
    for e in [&name, &every, &max, &jit_ms, &jit_px, &wait, &wait_up] {
        watch(e, cx);
    }
    let boxes = (0..BOXES)
        .map(|n| {
            let e = cx.new(|cx| InputState::new(window, cx));
            cx.subscribe(&e, move |r: &mut Root, e, ev: &InputEvent, cx| {
                if matches!(ev, InputEvent::Change) {
                    let t = e.read(cx).value().to_string();
                    if let Some(f) = r.auto.macro_form.as_mut() {
                        f.box_typed(n, &t);
                    }
                    push_game(r);
                    cx.notify();
                }
            })
            .detach();
            e
        })
        .collect();
    let note = mk_box(r.tr("macro.note.ph"), String::new(), window, cx);
    cx.subscribe(&note, |r: &mut Root, e, ev: &InputEvent, cx| {
        if matches!(ev, InputEvent::Change) {
            let t = e.read(cx).value().to_string();
            if let Some(f) = r.auto.macro_form.as_mut() {
                f.note_typed(&t);
            }
            cx.notify();
        }
    })
    .detach();
    let place_now = m.panel.place_id.map(|p| format!("https://www.roblox.com/games/{p}")).unwrap_or_default();
    // A feature's name (its switch's label: the Player sees row follows) and how often it plays; the shown tab's name;
    // New name…'s two boxes.
    let feat_name = mk_box(String::new(), String::new(), window, cx);
    cx.subscribe_in(&feat_name, window, |r: &mut Root, e, ev: &InputEvent, window, cx| {
        if matches!(ev, InputEvent::Change) {
            let t: String = e.read(cx).value().chars().take(30).collect();
            if let Some(f) = r.auto.macro_form.as_mut() {
                let opt = f.sec.as_deref().and_then(|id| feat_of(&f.m, id)).map(|fe| fe.option.clone());
                if let Some(o) = opt.and_then(|n| f.m.options.iter_mut().find(|o| o.name == n)) {
                    o.label = t;
                }
                sync_lists(f, window, cx);
            }
            cx.notify();
        }
    })
    .detach();
    let feat_every = mk_box("5".into(), String::new(), window, cx);
    cx.subscribe(&feat_every, |r: &mut Root, e, ev: &InputEvent, cx| {
        if matches!(ev, InputEvent::Change) {
            let t = e.read(cx).value().to_string();
            if let Some(f) = r.auto.macro_form.as_mut() {
                let unit = if f.feat_every_min { 60000. } else { 1000. };
                // (A number that doesn't read is kept as 0: the check says what's wrong.)
                let ms = parse(&t).map_or(0, |n| (n * unit).round() as i64);
                if let Some(fe) = f.sec.clone().and_then(|id| f.feat_mut(&id)) {
                    fe.every_ms = Some(ms);
                }
            }
            cx.notify();
        }
    })
    .detach();
    let tab_name = mk_box(String::new(), String::new(), window, cx);
    cx.subscribe(&tab_name, |r: &mut Root, e, ev: &InputEvent, cx| {
        if matches!(ev, InputEvent::Change) {
            let t = e.read(cx).value().to_string();
            if let Some(f) = r.auto.macro_form.as_mut() {
                f.rename_tab(&t);
            }
            cx.notify();
        }
    })
    .detach();
    let counter_name = mk_box("coins".into(), String::new(), window, cx);
    let counter_label = mk_box(String::new(), String::new(), window, cx);
    for e in [&counter_name, &counter_label] {
        watch(e, cx);
    }
    let place = mk_box("https://www.roblox.com/games/…".into(), place_now, window, cx);
    cx.subscribe(&place, |r: &mut Root, e, ev: &InputEvent, cx| {
        if matches!(ev, InputEvent::Change) {
            let t = e.read(cx).value().to_string();
            let t = t.trim();
            let digits = t.split("games/").nth(1).unwrap_or(t);
            let id: String = digits.chars().take_while(char::is_ascii_digit).collect();
            if let Some(f) = r.auto.macro_form.as_mut() {
                f.m.panel.place_id = if id.len() >= 3 { id.parse::<i64>().ok() } else { None };
            }
            cx.notify();
        }
    })
    .detach();
    // Add step's search: Enter adds the first kind it finds (MacroEditor.tsx's AddList).
    let search = mk_box(r.tr("macro.search"), String::new(), window, cx);
    cx.subscribe_in(&search, window, |r: &mut Root, e, ev: &InputEvent, window, cx| {
        match ev {
            InputEvent::Change => cx.notify(),
            InputEvent::PressEnter { .. } => {
                let q = e.read(cx).value().to_string();
                let too_many = r.i18n.tv("macro.err.tooMany", &[("max", &MAX_STEPS.to_string())]);
                let root: &Root = r;
                let first = root.auto.macro_form.as_ref().and_then(|f| step_matches(root, &q, &kinds_fit(f.steps(), f.add_at(), f.sec.is_some())).first().copied());
                if let (Some(kind), Some(f)) = (first, r.auto.macro_form.as_mut()) {
                    f.error = None;
                    f.add(kind, too_many);
                    let added = f.error.is_none();
                    fill(f, window, cx);
                    if added {
                        remember(r, kind);
                    }
                    push_game(r);
                }
                cx.notify();
            }
            _ => {}
        }
    })
    .detach();
    let wins = windows(r);
    let account = wins.iter().find(|(id, _)| m.account_ids.contains(id)).or(wins.first()).map(|(id, _)| id.clone()).unwrap_or_default();
    let adding = m.steps.is_empty();
    let mut f = Form {
        m,
        is_new,
        start: None,
        history: RefCell::new(History::default()),
        recovery: None,
        simple: is_new,
        debug: false,
        breakpoints: HashSet::new(),
        name,
        every,
        every_min: false,
        max,
        jit_ms,
        jit_px,
        wait,
        wait_up,
        open: None,
        boxes,
        note,
        adding,
        keys: false,
        capture: false,
        key_focus: cx.focus_handle(),
        error: None,
        tried: false,
        saving: false,
        scroll: ScrollHandle::new(),
        account,
        picture: None,
        seen: None,
        taking: false,
        cutting: None,
        drag: None,
        frame: Rc::new(Cell::new(None)),
        picking: false,
        pick_at: None,
        on_game: false,
        say: None,
        area_boxes: Vec::new(),
        opt_boxes: Vec::new(),
        choice_boxes: Vec::new(),
        place,
        area_n: r.i18n.marked("macro.area.n", &[]),
        templates: None,
        trial: None,
        recording: false,
        pending: None,
        thumbs: RefCell::new(Vec::new()),
        sec: None,
        feat_name,
        feat_every,
        feat_every_min: false,
        tab_sel: None,
        tab_name,
        tab_menu: None,
        add_menu: false,
        add_closed: None,
        naming: None,
        counter_name,
        counter_label,
        counter_boxes: Vec::new(),
        step_drag: None,
        run_open: false,
        step_menu: None,
        step_menu_shut: None,
        search,
        add_here: None,
        lines: RefCell::new(Vec::new()),
        near_at: Rc::new(Cell::new((0., 0.))),
        near_tall: Rc::new(RefCell::new(std::collections::HashMap::new())),
        last_step: Cell::new(None),
        trial_over: Cell::new(false),
        id: FORMS.fetch_add(1, std::sync::atomic::Ordering::Relaxed),
        probs: RefCell::new(None),
    };
    load_top(&mut f, window, cx);
    fill(&mut f, window, cx);
    f.start = Some(snapshot(&f, cx));
    f.history.borrow_mut().current = f.start.clone();
    let form_id=f.id;
    let key=f.m.id.clone();
    r.auto.macro_form = Some(f);
    if let Some(link) = r.link.clone() {
        let rx=link.call(Cmd::MacroRecovery {id:key.clone(), write:false, data:serde_json::Value::Null});
        answer(rx,cx,move |r,result,cx| {
            if let Some(f)=form_of(r,form_id) && let Ok(Ok(data))=result
                && let Ok(snap)=serde_json::from_value::<Snap>(data)
                && snap.m.id==f.m.id && f.start.as_ref()!=Some(&snap) {
                f.recovery=Some(snap);
                cx.notify();
            }
        });
        cx.spawn(async move |this,cx| {
            loop {
                cx.background_executor().timer(std::time::Duration::from_secs(3)).await;
                let keep=this.update(cx,|r,_| {
                    let Some(f)=form_of(r,form_id) else { return false; };
                    if f.saving || f.recovery.is_some() {return true;}
                    let mut h=f.history.borrow_mut();
                    if h.dirty {
                        let data=if h.current==f.start {serde_json::Value::Null} else {
                            let Ok(data)=serde_json::to_value(&h.current) else {return true};
                            data
                        };
                        link.send(Cmd::MacroRecovery {id:key.clone(), write:true, data});
                        h.dirty=false;
                    }
                    true
                }).unwrap_or(false);
                if !keep {break;}
            }
        }).detach();
    }
    if is_new {
        want_templates(r, cx);
    }
    cx.notify();
}

/// A saved macro opened at a step (the list's Fix on a run that stopped, MacrosView.tsx's editAt): that step's list
/// shown (the main steps, or a feature's), the step open.
pub fn open_at(r: &mut Root, m: MacroDoc, step: Option<usize>, sec: Option<String>, window: &mut Window, cx: &mut Context<Root>) {
    open(r, Some(m), window, cx);
    if let Some(f) = r.auto.macro_form.as_mut() {
        let sec = sec.filter(|id| feat_of(&f.m, id).is_some());
        f.switch_to(sec);
        let step = step.filter(|i| *i < f.steps().len());
        show_at(f, (step, f.sec.clone()), window, cx);
    }
    cx.notify();
}

/// Record from the list (MacrosView.tsx's record): with no Roblox window open it says so; else a new macro's form
/// opens and records on the window it uses.
pub fn record_new(r: &mut Root, window: &mut Window, cx: &mut Context<Root>) {
    if windows(r).is_empty() {
        r.toast = Some((r.tr("macro.need.record"), "info".into()));
        return cx.notify();
    }
    open(r, None, window, cx);
    record(r, cx);
}

/// The accounts with a Roblox window open: the list's Record asks which one when there are several (MacrosView.tsx).
pub fn record_windows(root: &Root) -> Vec<(String, String)> {
    windows(root)
}

/// Record from the list on the window picked.
pub fn record_on(r: &mut Root, acc: String, window: &mut Window, cx: &mut Context<Root>) {
    open(r, None, window, cx);
    if let Some(f) = r.auto.macro_form.as_mut() {
        f.account = acc;
    }
    record(r, cx);
}

/// No Roblox window to picture: off to Accounts to open one (app.js's goAccounts), asking first when Save would keep
/// something now.
pub(super) fn go_accounts(r: &mut Root, window: &mut Window, cx: &mut Context<Root>) {
    let changed = changed(r, cx);
    let go = |r: &mut Root, cx: &mut Context<Root>| {
        close(r, cx);
        r.go(crate::pages::Page::Accounts);
        cx.notify();
    };
    if changed {
        // Only if the form is still the one asked about: closed meanwhile (a save's answer), nobody wanted Accounts.
        r.ask_discard(window, cx, move |r, _, cx| {
            if r.auto.macro_form.is_some() {
                go(r, cx);
            }
        });
    } else {
        go(r, cx);
    }
}

/// The form closed: Edit on game ends, and the pictures it held go from GPUI's cache.
/// Back or Cancel: the form goes, asking first when Save would keep something now (a step, a name, a setting).
pub fn leave(r: &mut Root, window: &mut Window, cx: &mut Context<Root>) {
    if changed(r, cx) {
        r.ask_discard(window, cx, |r, _, cx| close(r, cx));
    } else {
        close(r, cx);
    }
}

pub fn close(r: &mut Root, cx: &mut Context<Root>) {
    if let Some(f) = r.auto.macro_form.take() {
        if f.recovery.is_none() {
            r.send(Cmd::MacroRecovery {id:f.m.id.clone(),write:true,data:serde_json::Value::Null});
        }
        if f.on_game {
            r.send(Cmd::EditOnGame { account_id: None, id: None, draft: None });
        }
        for p in [f.picture, f.seen.map(|x| x.pic)].into_iter().flatten() {
            p.image.remove_asset(cx);
        }
        for (_, t) in f.thumbs.into_inner() {
            t.remove_asset(cx);
        }
    }
    cx.notify();
}

/// A step of the form opened (a shot's way in).
#[cfg(feature = "shot")]
pub fn shot_step(r: &mut Root, i: usize, window: &mut Window, cx: &mut Context<Root>) {
    open_step(r, Some(i), window, cx);
}

/// A shot's further ways in: BLOXKEEP_SHOT_PIC=1 takes a still of the window (=cut: then the open step's picture is
/// being cut, and BLOXKEEP_SHOT_DRAG="x,y,x2,y2" drags on the still once it has come: a cut, a dot, an area);
/// BLOXKEEP_SHOT_ADDING=1 shows Add step's kinds; BLOXKEEP_SHOT_TRY=1 tries it; BLOXKEEP_SHOT_REC=1 records;
/// BLOXKEEP_SHOT_KEYCAP=1 listens for a key.
#[cfg(feature = "shot")]
pub fn shot_more(r: &mut Root, window: &mut Window, cx: &mut Context<Root>) {
    if let Ok(v) = std::env::var("BLOXKEEP_SHOT_PIC") {
        if let Some(f) = r.auto.macro_form.as_mut() {
            if v == "cut" {
                f.cutting = f.open;
            }
        }
        take_picture(r, window, cx);
    }
    if let Some(f) = r.auto.macro_form.as_mut() {
        if std::env::var("BLOXKEEP_SHOT_ADDING").is_ok() {
            f.adding = true;
        }
        if std::env::var("BLOXKEEP_SHOT_KEYCAP").is_ok() {
            f.capture = true;
        }
        // BLOXKEEP_SHOT_STEPMENU=n (counted from 1) opens that step's ⋮ menu; BLOXKEEP_SHOT_RUN=1 opens How it runs.
        if let Some(n) = std::env::var("BLOXKEEP_SHOT_STEPMENU").ok().and_then(|v| v.parse::<usize>().ok()).filter(|n| *n > 0) {
            f.step_menu = Some(n - 1);
        }
        if std::env::var("BLOXKEEP_SHOT_RUN").is_ok() {
            f.run_open = true;
        }
    }
    // BLOXKEEP_SHOT_FEATURE=1 adds a feature with two steps and shows it (=main: then the main steps again);
    // BLOXKEEP_SHOT_TABS=1 adds a panel tab, moves the first setting to it and opens another's Move to tab;
    // BLOXKEEP_SHOT_COUNTER=1 opens New name… on the open step; BLOXKEEP_SHOT_DRAGSTEP="from,over" (counted from 1)
    // drags a step's grip over another row and holds it there; BLOXKEEP_SHOT_DRAFT=1 finds an unsaved draft.
    let (feat_n, feat_full, opt_full, tab_first, tab_n, tab_full) = (
        r.tr("macro.feat.n"),
        r.i18n.tv("macro.feat.full", &[("n", &MAX_FEATURES.to_string())]),
        r.i18n.tv("macro.opt.full", &[("n", &MAX_OPTIONS.to_string())]),
        r.tr("macro.tab.first"),
        r.tr("macro.tab.n"),
        r.i18n.tv("macro.tab.full", &[("n", &MAX_TABS.to_string())]),
    );
    if let Some(f) = r.auto.macro_form.as_mut() {
        if let Ok(v) = std::env::var("BLOXKEEP_SHOT_FEATURE") {
            f.add_feature(&feat_n, feat_full, opt_full);
            if let Some(l) = f.steps_mut() {
                l.extend(new_steps("key"));
                l.extend(new_steps("wait"));
            }
            if v == "main" {
                f.switch_to(None);
            }
        }
        if std::env::var("BLOXKEEP_SHOT_TABS").is_ok() {
            let names: Vec<String> = f.m.options.iter().map(|o| o.name.clone()).collect();
            f.add_tab(&tab_first, &tab_n, tab_full);
            if let (Some(first), Some(tab)) = (names.first(), f.cur_tab()) {
                f.move_to_tab(first, &tab);
            }
            f.tab_menu = names.get(1).cloned().or_else(|| names.first().cloned());
        }
        if std::env::var("BLOXKEEP_SHOT_DRAFT").is_ok() {
            f.recovery = f.start.clone();
        }
        if std::env::var("BLOXKEEP_SHOT_COUNTER").is_ok() {
            f.naming = f.open.map(|i| (i, "name"));
        }
        if let Ok(v) = std::env::var("BLOXKEEP_SHOT_DRAGSTEP") {
            let n: Vec<usize> = v.split(',').filter_map(|x| x.trim().parse().ok()).collect();
            if let [a, b] = n.as_slice() {
                if *a > 0 && *b > 0 {
                    let (from, end) = span(f.steps(), a - 1);
                    f.step_drag = Some((from, end - from + 1));
                    f.drag_over(b - 1);
                }
            }
        }
        fill(f, window, cx);
    }
    if std::env::var("BLOXKEEP_SHOT_TRY").is_ok() {
        try_it(r, window, cx);
    }
    if std::env::var("BLOXKEEP_SHOT_REC").is_ok() {
        record(r, cx);
    }
}

#[cfg(feature = "shot")]
pub(super) fn shot_drag(r: &mut Root, window: &mut Window, cx: &mut Context<Root>) {
    let Ok(v) = std::env::var("BLOXKEEP_SHOT_DRAG") else { return };
    let n: Vec<f32> = v.split(',').filter_map(|x| x.trim().parse().ok()).collect();
    let [x1, y1, x2, y2] = n.as_slice() else { return };
    let Some(f) = r.auto.macro_form.as_mut() else { return };
    // As a press there would: the frame's bounds aren't needed, the shares are given.
    let kind = match (f.cutting, f.open) {
        (Some(_), _) => DragKind::Cut,
        (None, Some(i)) if f.steps().get(i).is_some_and(|st| point_of(st, &f.m).is_some()) => DragKind::Dot(i),
        (None, i) => DragKind::Draw(i),
    };
    let d = Drag { kind, from: (*x1, *y1), to: (*x2, *y2), orig: [*x1, *y1, 0., 0.] };
    finish_drag(r, d, window, cx);
}

pub(super) fn open_step(r: &mut Root, i: Option<usize>, window: &mut Window, cx: &mut Context<Root>) {
    if let Some(f) = r.auto.macro_form.as_mut() {
        f.open = i;
        f.adding = false;
        f.keys = false;
        f.capture = false;
        if f.cutting.is_some() && f.cutting != i {
            f.cutting = None;
        }
        fill(f, window, cx);
    }
    cx.notify();
}

/// A step that needs an area (MacroEditor.tsx's fixOf "area"): with none yet, a new one is made and the step looks in
/// it; else the step opens where its area is chosen.
pub(super) fn fix_area(r: &mut Root, i: usize, window: &mut Window, cx: &mut Context<Root>) {
    let full = r.i18n.tv("macro.area.full", &[("n", &MAX_AREAS.to_string())]);
    if let Some(f) = r.auto.macro_form.as_mut() {
        if f.m.areas.is_empty() {
            let path = f.steps().get(i).and_then(region_path).unwrap_or("region");
            f.set_region(i, path, "new", &full);
        }
        f.unfold_to(i);
    }
    open_step(r, Some(i), window, cx);
    push_game(r);
}

/// "Name it" (MacroEditor.tsx's fixOf "name"): the macro's name box, or the first area with no name, takes the typing.
pub(super) fn fix_name(r: &mut Root, area: bool, window: &mut Window, cx: &mut Context<Root>) {
    let Some(f) = r.auto.macro_form.as_ref() else { return };
    let target = if area {
        let empty = f.m.areas.iter().find(|a| a.label.trim().is_empty()).map(|a| a.name.clone());
        empty.and_then(|n| f.area_boxes.iter().find(|(k, _)| *k == n).map(|(_, e)| e.clone()))
    } else {
        Some(f.name.clone())
    };
    if let Some(e) = target {
        e.update(cx, |b, cx| b.focus(window, cx));
    }
    cx.notify();
}

/// Where a problem is: its step, in the main steps or a feature's.
pub(super) type At = (Option<usize>, Option<String>);

/// What Save sends, or what stops it (and the step it is on).
pub(super) fn collect(root: &Root, f: &Form, cx: &App) -> Result<MacroDoc, (String, At)> {
    let mut m = f.m.clone();
    finish_marks(&mut m);
    let name = text(&f.name, cx).trim().to_string();
    m.name = name.clone();
    let kind = Some(m.trigger.kind.clone()).filter(|k| !k.is_empty()).unwrap_or_else(|| "manual".into());
    if kind == "interval" {
        let secs = parse(&text(&f.every, cx)).map(|n| (n * if f.every_min { 60. } else { 1. }).round() as i64).unwrap_or(0);
        if !(10..=86400).contains(&secs) {
            return Err((root.tr("macro.err.every"), (None, None)));
        }
        m.trigger = bk_base::macro_doc::TriggerDoc { kind, every_seconds: Some(secs), ..Default::default() };
    } else {
        // A join's wait (empty: the usual 30 s), and the most of a random one (empty: always the same). Kept with any
        // kind: a Preset may run this macro on a join.
        let wait = parse(&text(&f.wait, cx));
        let up = parse(&text(&f.wait_up, cx));
        let least = wait.unwrap_or(30.);
        if wait.is_some_and(|w| !(5. ..=3600.).contains(&w)) || up.is_some_and(|u| u < least || u > 3600.) {
            return Err((root.tr("macro.err.joinWait"), (None, None)));
        }
        m.trigger = bk_base::macro_doc::TriggerDoc {
            kind,
            wait_seconds: wait.map(|w| w.round() as i64),
            wait_up_to: up.filter(|u| *u > least).map(|u| u.round() as i64),
            ..Default::default()
        };
    }
    if let Some(n) = parse(&text(&f.max, cx)) {
        m.max_minutes = n.round().clamp(1., 240.) as i64;
    }
    // (The box shows seconds with 2 decimals: left as shown, the exact ms the macro has stay, 45 not 50.)
    let jit = text(&f.jit_ms, cx);
    let shown = trim(f.m.jitter_ms as f64 / 1000.);
    if let Some(n) = parse(&jit).filter(|_| shown != jit) {
        m.jitter_ms = (n.clamp(0., 0.5) * 1000.).round() as i64;
    }
    if let Some(n) = parse(&text(&f.jit_px, cx)) {
        m.jitter_px = n.clamp(0., 20.).round() as i64;
    }
    // The settings no step names any more go, but those made on the panel.
    let used = refs(&m);
    m.options.retain(|o| FREE.contains(&o.kind.as_str()) || used.contains(&o.name));
    // The features in their switches' order (the order they play in); counters' labels no step keeps go.
    let order: Vec<String> = feats_in_order(&m).into_iter().map(|fe| fe.id.clone()).collect();
    m.features.sort_by_key(|fe| order.iter().position(|id| *id == fe.id).unwrap_or(usize::MAX));
    let names = f.counters();
    if let Some(l) = m.panel.counter_labels.as_mut() {
        l.retain(|k, v| names.contains(k) && !v.trim().is_empty());
    }
    if m.panel.counter_labels.as_ref().is_some_and(|l| l.is_empty()) {
        m.panel.counter_labels = None;
    }
    let saved = saved_macros(root);
    if let Some(p) = problems(&root.i18n, &m, &name, saved).into_iter().find(|p| !p.warn) {
        return Err((p.text, (p.step, p.sec)));
    }
    Ok(m)
}

/// The saved macros (the app's list).
pub(super) fn saved_macros(root: &Root) -> &[MacroDoc] {
    root.state.settings.as_ref().map(|x| x.macros.as_slice()).unwrap_or(&[])
}

/// A problem's step brought up: its list shown, the step open.
pub(super) fn show_at(f: &mut Form, at: At, window: &mut Window, cx: &mut Context<Root>) {
    let (step, sec) = at;
    if step.is_some() || sec.is_some() {
        f.switch_to(sec);
    }
    if let Some(i) = step {
        f.unfold_to(i);
        f.open = step;
    }
    fill(f, window, cx);
}

pub(super) fn save(r: &mut Root, window: &mut Window, cx: &mut Context<Root>) {
    let Some(f) = r.auto.macro_form.as_ref() else { return };
    if f.saving {
        return;
    }
    let draft = match collect(r, f, cx) {
        Ok(a) => a,
        Err((e, at)) => {
            if let Some(f) = r.auto.macro_form.as_mut() {
                f.error = Some(e);
                f.tried = true;
                show_at(f, at, window, cx);
            }
            cx.notify();
            return;
        }
    };
    let Some(link) = r.link.clone() else { return };
    let mut id = 0;
    if let Some(f) = r.auto.macro_form.as_mut() {
        f.saving = true;
        f.error = None;
        id = f.id;
    }
    let rx = link.typed::<()>(Cmd::SaveMacro { draft: draft.into() });
    cx.notify();
    answer(rx, cx, move |r, answer, cx| {
        // (Left while saving and another form opened: that one stays as it is.)
        if form_of(r, id).is_none() {
            return;
        }
        match answer {
            Ok(Ok(_)) => close(r, cx),
            Ok(Err(e)) => {
                if let Some(f) = form_of(r, id) {
                    f.saving = false;
                    f.error = Some(e);
                }
            }
            Err(_) => {
                if let Some(f) = form_of(r, id) {
                    f.saving = false;
                }
            }
        }
        cx.notify();
    });
}



pub(super) fn history_update(f:&Form, key:u64, cx:&App) {
    let mut h=f.history.borrow_mut();
    if h.hash.replace(key)==Some(key) {return;}
    let snap=snapshot(f,cx);
    if h.current.as_ref()==Some(&snap) {return;}
    let last=h.current.replace(snap);
    if let Some(last)=last {
        let typing=h.changed_at.is_some_and(|t|t.elapsed().as_millis()<450)
            && last.m==f.m;
        if !typing {
            h.past.push(last);
            if h.past.len()>32 {h.past.remove(0);}
        }
    }
    h.changed_at=Some(std::time::Instant::now());
    h.next.clear();
    h.dirty=true;
}

pub(super) fn restore_snap(r:&mut Root, action:i32, window:&mut Window,cx:&mut Context<Root>) {
    let Some(f)=r.auto.macro_form.as_mut() else {return};
    let snap={
        let mut h=f.history.borrow_mut();
        let entry=match action { -1=>h.past.pop(),1=>h.next.pop(),_=>f.recovery.take() };
        let Some(entry)=entry else {return;};
        if let Some(old)=h.current.replace(entry.clone()) {
            if action==1 {h.past.push(old)} else if action== -1 {h.next.push(old)}
            else {h.past.push(old);h.next.clear();}
        }
        h.hash=None;
        h.dirty=true;
        h.changed_at=None;
        entry
    };
    f.m=snap.m;
    f.every_min=snap.every_min;
    f.open=None;
    f.sec=None;
    f.tab_sel=None;
    f.adding=false;
    f.step_menu=None;
    f.choice_boxes.clear();
    f.breakpoints.clear();
    f.error=None;
    f.keys=false;
    f.capture=false;
    f.step_drag=None;
    f.probs.replace(None);
    for (input,value) in [&f.name,&f.every,&f.max,&f.jit_ms,&f.jit_px,&f.wait,&f.wait_up].into_iter().zip(snap.boxes) {
        set_box(input,value,window,cx);
    }
    fill(f,window,cx);
    push_game(r);
    cx.notify();
}
