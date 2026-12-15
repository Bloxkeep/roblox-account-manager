// ───────────────────────── what stops a save ─────────────────────────
use super::*;

pub(super) struct Prob {
    pub(super) step: Option<usize>,
    pub(super) text: String,
    /// The words without "Step n:", said on the step's own row.
    pub(super) bare: String,
    pub(super) warn: bool,
    /// The feature whose steps it is about (None: the main steps, or the macro itself).
    pub(super) sec: Option<String>,
    /// The fix its row offers (macros.ts's Problem.fix): "area" (a new area, or the step opened at its areas),
    /// "name" (the name box), "areaName" (an area's name box).
    pub(super) fix: Option<&'static str>,
}

/// The problem just said offers a fix.
pub(super) fn fix_last(o: &mut [Prob], fix: &'static str) {
    if let Some(p) = o.last_mut() {
        p.fix = Some(fix);
    }
}

pub(super) fn say(out: &mut Vec<Prob>, i18n: &I18n, step: Option<usize>, key: &str, vars: &[(&str, &str)], warn: bool) {
    let n = step.map(|x| (x + 1).to_string()).unwrap_or_default();
    let mut all: Vec<(&str, &str)> = vec![("n", n.as_str())];
    all.extend_from_slice(vars);
    let text = i18n.tv(key, &all);
    let lead = format!("{}:", i18n.tv("macro.stepN", &[("n", &n)]));
    let bare = match text.strip_prefix(&lead) {
        Some(rest) if step.is_some() => {
            let rest = rest.trim();
            let mut ch = rest.chars();
            ch.next().map(|c| c.to_uppercase().chain(ch).collect()).unwrap_or_default()
        }
        _ => text.clone(),
    };
    out.push(Prob { step, text, bare, warn, sec: None, fix: None });
}

pub(super) fn ok_num(v: Option<&Val>, min: f64, max: f64) -> bool {
    opt_ref(v).is_some() || v.and_then(Val::num).is_some_and(|n| n >= min && n <= max)
}

pub(super) fn ok_num_or(v: Option<&Val>, d: f64, min: f64, max: f64) -> bool {
    match v {
        None => d >= min && d <= max,
        v => ok_num(v, min, max),
    }
}

pub(super) fn ok_colour(v: Option<&Val>) -> bool {
    opt_ref(v).is_some() || v.and_then(Val::text).is_some_and(|t| t.starts_with('#') && hexv(t).is_some())
}

/// What stops the macro from saving (and a warning or two that don't), each tied to its step (macros.ts's problems):
/// the app checks the same.
/// `name` is the name as typed (the box, not yet in the macro).
pub(super) fn problems(i18n: &I18n, m: &MacroDoc, name: &str, saved: &[MacroDoc]) -> Vec<Prob> {
    let mut out: Vec<Prob> = Vec::new();
    let o = &mut out;
    let name = name.trim();
    if name.is_empty() {
        say(o, i18n, None, "macro.err.name", &[], false);
        fix_last(o, "name");
    } else if saved.iter().any(|x| x.id != m.id && x.name.trim().to_lowercase() == name.to_lowercase()) {
        say(o, i18n, None, "macro.err.sameName", &[], true);
        fix_last(o, "name");
    }
    if m.targets == "accounts" && m.account_ids.is_empty() {
        say(o, i18n, None, "macro.err.noAccounts", &[], false);
    }
    let steps = &m.steps;
    if steps.is_empty() {
        say(o, i18n, None, "macro.err.noSteps", &[], false);
    }
    if steps.len() > MAX_STEPS {
        say(o, i18n, None, "macro.err.tooMany", &[("max", &MAX_STEPS.to_string())], false);
    }
    step_problems(i18n, m, steps, saved, false, o);
    if m.options.iter().any(|x| x.label.trim().is_empty()) {
        say(o, i18n, None, "macro.err.optLabel", &[], false);
    }
    if m.areas.iter().any(|x| x.label.trim().is_empty()) {
        say(o, i18n, None, "macro.err.areaName", &[], false);
        fix_last(o, "areaName");
    }
    // Each feature's steps, checked as the main ones are (macros.ts's featureProblems); no If stuck in them; how
    // often it plays; on the main steps, a key held where the features would come in.
    let feats = &m.features;
    for fe in feats {
        let id = fe.id.clone();
        let lead = m.option(&fe.option).map(|x| x.label.as_str()).filter(|l| !l.trim().is_empty()).unwrap_or("…");
        let fsteps = &fe.steps;
        let mut mine: Vec<Prob> = Vec::new();
        step_problems(i18n, m, fsteps, saved, true, &mut mine);
        for (i, st) in fsteps.iter().enumerate() {
            if st.kind == "recover" {
                say(&mut mine, i18n, Some(i), "macro.feat.errRecover", &[], false);
            }
        }
        if fsteps.is_empty() {
            say(&mut mine, i18n, None, "macro.feat.warnEmpty", &[("name", lead)], true);
        }
        if fe.every_ms.is_some_and(|x| !(1000..=86_400_000).contains(&x)) {
            say(&mut mine, i18n, None, "macro.feat.errEvery", &[("name", lead)], false);
        }
        for mut p in mine {
            if p.step.is_some() {
                p.text = format!("{lead}: {}", p.text);
            }
            p.sec = Some(id.clone());
            o.push(p);
        }
    }
    if !feats.is_empty() {
        let ends = safe_ends(steps);
        let mut held: Vec<String> = Vec::new();
        for (i, st) in steps.iter().enumerate() {
            let key = st.key.clone().unwrap_or_default();
            match st.kind.as_str() {
                "down" => held.push(key),
                "up" => held.retain(|k| *k != key),
                _ => {}
            }
            if let Some(k) = held.first().filter(|_| ends.contains(&i)) {
                say(o, i18n, Some(i), "macro.feat.warnHeld", &[("k", &key_cap(k))], true);
            }
        }
    }
    out
}

/// What stops one list of steps (the main ones, or a feature's: `feature`) from saving.
pub(super) fn step_problems(i18n: &I18n, m: &MacroDoc, steps: &[StepDoc], saved: &[MacroDoc], feature: bool, o: &mut Vec<Prob>) {
    let keys = all_keys();
    let opt_names: HashSet<&str> = m.options.iter().map(|x| x.name.as_str()).collect();
    let area_names: HashSet<&str> = m.areas.iter().map(|x| x.name.as_str()).collect();
    let mut open: Vec<(bool, usize, bool)> = Vec::new();
    let mut held: Vec<(String, usize)> = Vec::new();
    let first_recover = steps.iter().position(|x| x.kind == "recover");
    for (i, st) in steps.iter().enumerate() {
        let k = st.kind.as_str();
        let p = Some(i);
        let key = st.key.as_deref().unwrap_or_default();
        let text = st.text.as_deref().unwrap_or_default();
        let v = |path: &str| st.val(path);
        match k {
            "if" => open.push((true, i, false)),
            "loop" | "loopUntil" => open.push((false, i, false)),
            "else" => match open.last_mut() {
                Some(top) if top.0 => {
                    if top.2 {
                        say(o, i18n, p, "macro.err.elseTwice", &[], false);
                    } else {
                        top.2 = true;
                    }
                }
                _ => say(o, i18n, p, "macro.err.elseAlone", &[], false),
            },
            "endIf" => {
                if open.last().is_some_and(|t| t.0) {
                    open.pop();
                } else {
                    say(o, i18n, p, "macro.err.endIfAlone", &[], false);
                }
            }
            "endLoop" => {
                if open.last().is_some_and(|t| !t.0) {
                    open.pop();
                } else {
                    say(o, i18n, p, "macro.err.endLoopAlone", &[], false);
                }
            }
            "break" => {
                if !open.iter().any(|t| !t.0) {
                    say(o, i18n, p, "macro.err.breakAlone", &[], false);
                }
            }
            "recover" => {
                if !open.is_empty() {
                    say(o, i18n, p, "macro.err.recoverInside", &[], false);
                } else if first_recover != Some(i) {
                    say(o, i18n, p, "macro.err.recoverTwice", &[], false);
                } else if let Some((h, _)) = held.first() {
                    say(o, i18n, p, "macro.err.heldAtRecover", &[("k", &key_cap(h))], false);
                } else if !feature && !matches!(m.on_fail.as_str(), "restart" | "skip") && m.stuck_minutes.unwrap_or(0) <= 0 {
                    say(o, i18n, p, "macro.warn.recoverOff", &[], true);
                }
            }
            "down" => {
                if held.iter().any(|(h, _)| h == key) {
                    say(o, i18n, p, "macro.err.downTwice", &[("k", &key_cap(key))], false);
                } else {
                    held.push((key.to_string(), i));
                }
            }
            "up" => match held.iter().position(|(h, _)| h == key) {
                Some(at) => {
                    held.remove(at);
                }
                None => say(o, i18n, p, "macro.err.upAlone", &[("k", &key_cap(key))], false),
            },
            _ => {}
        }
        if k == "move" && has(st, "ms") && (!ok_num(v("ms").as_ref(), 60., 60000.)
            || has(st, "repeatKeyMs") && (!ok_num(v("repeatKeyMs").as_ref(), 60., 60000.) || !keys.iter().any(|x| x == key))) {
            say(o, i18n, p, "macro.glide.error", &[], false);
        }
        if matches!(k, "key" | "down" | "up") && !(k == "key" && opt_ref(v("key").as_ref()).is_some()) && !keys.iter().any(|x| x == key) && !(k != "key" && MOUSE_KEYS.contains(&key)) {
            say(o, i18n, p, "macro.err.key", &[], false);
        }
        if k == "key" && key == "Alt" {
            say(o, i18n, p, "macro.err.altTap", &[], false);
        }
        if k == "key" && !ok_num(v("ms").as_ref(), 30., 10000.) {
            say(o, i18n, p, "macro.err.hold", &[], false);
        }
        if matches!(k, "key" | "down") && key == "Escape" {
            say(o, i18n, p, "macro.warn.escape", &[], true);
        }
        if matches!(k, "click" | "move" | "waitColour") && !(k == "waitColour" && st.region.is_some()) && !(ok_num(v("x").as_ref(), 0., 1.) && ok_num(v("y").as_ref(), 0., 1.)) {
            say(o, i18n, p, "macro.err.point", &[], false);
        }
        if matches!(k, "clickImage" | "waitImage") && st.image.as_deref().unwrap_or_default().is_empty() {
            say(o, i18n, p, "macro.err.image", &[], false);
        }
        if k == "waitText" && words_ref(st.words.as_ref()).is_empty() && text.trim().is_empty() {
            say(o, i18n, p, "macro.err.text", &[], false);
        }
        if k == "wait" && !ok_num(v("ms").as_ref(), 0., 3_600_000.) {
            say(o, i18n, p, "macro.err.wait", &[], false);
        }
        if matches!(k, "clickImage" | "waitImage" | "waitText" | "waitColour" | "waitStill" | "read") && !ok_num(v("timeoutMs").as_ref(), 100., 3_600_000.) {
            say(o, i18n, p, "macro.err.timeout", &[], false);
        }
        if k == "type" && text.trim().is_empty() {
            say(o, i18n, p, "macro.err.typeEmpty", &[], false);
        }
        if k == "type" && text.chars().count() > 200 {
            say(o, i18n, p, "macro.err.typeLong", &[], false);
        }
        if matches!(k, "setVar" | "addVar" | "read") && st.name.as_deref().unwrap_or_default().trim().is_empty() {
            say(o, i18n, p, "macro.err.varName", &[], false);
        }
        if matches!(k, "setVar" | "addVar") && st.text.is_none() {
            let bad = match st.expr.as_deref() {
                Some(e) => e.trim().is_empty(),
                None => !ok_num(v("value").as_ref(), -1e12, 1e12),
            };
            if bad {
                say(o, i18n, p, "macro.err.formula", &[], false);
            }
        }
        let from = st.from.as_deref().unwrap_or_default();
        if k == "read" && matches!(from, "" | "screen") && st.region.is_none() {
            say(o, i18n, p, "macro.err.readArea", &[], false);
            fix_last(o, "area");
        }
        let place = match k {
            "read" => from,
            "write" => st.to.as_deref().filter(|x| !x.is_empty()).unwrap_or("file"),
            _ => "",
        };
        if place == "file" {
            let n = st.file_name.as_deref().unwrap_or_default().trim();
            if n.is_empty() || n.chars().count() > 40 || !n.chars().all(|c| c.is_alphanumeric() || matches!(c, ' ' | '_' | '-')) {
                say(o, i18n, p, "macro.err.fileName", &[], false);
            }
        }
        if place == "web" {
            let u = st.url.as_deref().unwrap_or_default().trim();
            if !(u.starts_with("https://") && u.len() > 8 && !u.contains(char::is_whitespace)) {
                say(o, i18n, p, "macro.err.url", &[], false);
            }
        }
        if k == "write" && text.trim().is_empty() {
            say(o, i18n, p, "macro.err.writeEmpty", &[], false);
        }
        if k == "call" {
            let id = st.macro_id.as_deref().unwrap_or_default();
            if id.is_empty() {
                say(o, i18n, p, "macro.err.callPick", &[], false);
            } else if !saved.iter().any(|x| x.id == id) {
                say(o, i18n, p, "macro.err.callGone", &[], false);
            }
        }
        if k == "alert" && text.trim().is_empty() {
            say(o, i18n, p, "macro.err.alertEmpty", &[], false);
        }
        if k == "follow" {
            if st.region.is_none() {
                say(o, i18n, p, "macro.err.followArea", &[], false);
                fix_last(o, "area");
            }
            let marker_ok = match st.marker.as_ref() {
                Some(Marker::Edges(_)) => ok_colour(v("marker.left").as_ref()) && ok_colour(v("marker.right").as_ref()),
                _ => ok_colour(v("marker").as_ref()),
            };
            if !ok_colour(v("target").as_ref()) || !marker_ok {
                say(o, i18n, p, "macro.err.colour", &[], false);
            }
            if st.mode.as_deref() == Some("smooth") && !(ok_num_or(v("kp").as_ref(), 1., 0., 10.) && ok_num_or(v("kd").as_ref(), 0.4, 0., 10.)) {
                say(o, i18n, p, "macro.err.gains", &[], false);
            }
            if !ok_num(v("tolerance").as_ref(), 0., 255.) {
                say(o, i18n, p, "macro.err.tolerance", &[], false);
            }
            if st.button.as_deref() == Some("key") && !keys.iter().any(|x| x == key) {
                say(o, i18n, p, "macro.err.key", &[], false);
            }
            if !ok_num(v("untilGoneMs").as_ref(), 100., 60000.) {
                say(o, i18n, p, "macro.err.untilGone", &[], false);
            }
            if !ok_num_or(v("fps").as_ref(), 60., 15., 240.) {
                say(o, i18n, p, "macro.err.fps", &[], false);
            }
            if !ok_num(v("timeoutMs").as_ref(), 100., 3_600_000.) {
                say(o, i18n, p, "macro.err.timeout", &[], false);
            }
        }
        if k == "waitColour" && !ok_colour(v("colour").as_ref()) {
            say(o, i18n, p, "macro.err.colour", &[], false);
        }
        if k == "click" && st.hold_ms.as_ref().is_some_and(|h| h.num() != Some(0.)) && !ok_num(v("holdMs").as_ref(), 30., 10000.) {
            say(o, i18n, p, "macro.err.holdMs", &[], false);
        }
        if k == "clickColour" {
            if !ok_colour(v("colour").as_ref()) {
                say(o, i18n, p, "macro.err.colour", &[], false);
            }
            if !ok_num(v("tolerance").as_ref(), 0., 255.) {
                say(o, i18n, p, "macro.err.tolerance", &[], false);
            }
            if has(st, "minSize") && !ok_num(v("minSize").as_ref(), 0., 10000.) {
                say(o, i18n, p, "macro.err.minSize", &[], false);
            }
            if !ok_num(v("timeoutMs").as_ref(), 100., 3_600_000.) {
                say(o, i18n, p, "macro.err.timeout", &[], false);
            }
            if has(st, "repeatUntilGoneMs") && !ok_num(v("repeatUntilGoneMs").as_ref(), 0., 600000.) {
                say(o, i18n, p, "macro.err.untilGone", &[], false);
            }
        }
        // A setting or area the macro no longer has: the run would stop there.
        let mut used = HashSet::new();
        step_refs(st, &mut used);
        let no_opt = used.iter().any(|n| !opt_names.contains(n.as_str()));
        let mut areas: Vec<&str> = [st.region.as_ref(), st.test.as_ref().and_then(|t| t.region.as_ref())].into_iter().filter_map(area_ref).collect();
        areas.extend(st.extra.values().filter_map(|x| x.as_str()?.strip_prefix('@')).filter(|x| ident(x)));
        let no_area = areas.iter().any(|n| !area_names.contains(n));
        if no_opt {
            say(o, i18n, p, "macro.err.noOption", &[], false);
        }
        if no_area {
            say(o, i18n, p, "macro.err.noArea", &[], false);
            fix_last(o, "area");
        }
        if is_test(k) {
            let t = st.test.clone().unwrap_or_default();
            match t.kind.as_str() {
                "image" if t.image.as_deref().unwrap_or_default().is_empty() => say(o, i18n, p, "macro.err.image", &[], false),
                "text" if words_ref(t.words.as_ref()).is_empty() && t.text.as_deref().unwrap_or_default().trim().is_empty() => say(o, i18n, p, "macro.err.text", &[], false),
                "var" if t.name.as_deref().unwrap_or_default().trim().is_empty() => say(o, i18n, p, "macro.err.varName", &[], false),
                _ => {}
            }
        }
    }
    for (is_if, at, _) in open {
        say(o, i18n, Some(at), if is_if { "macro.err.ifOpen" } else { "macro.err.loopOpen" }, &[], false);
    }
    for (k, i) in held {
        say(o, i18n, Some(i), "macro.err.neverUp", &[("k", &key_cap(&k))], false);
    }
}

