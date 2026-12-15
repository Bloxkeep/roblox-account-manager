// ───────────────────────── words ─────────────────────────
use super::*;

pub(crate) fn key_cap(k: &str) -> String {
    match k {
        "Minus" => "-".into(),
        "Equals" => "=".into(),
        "LeftBracket" => "[".into(),
        "RightBracket" => "]".into(),
        "Semicolon" => ";".into(),
        "Quote" => "'".into(),
        "Comma" => ",".into(),
        "Period" => ".".into(),
        "Slash" => "/".into(),
        "Backslash" => "\\".into(),
        "Backquote" => "`".into(),
        "Up" => "↑".into(),
        "Down" => "↓".into(),
        "Left" => "←".into(),
        "Right" => "→".into(),
        "PageUp" => "Page Up".into(),
        "PageDown" => "Page Down".into(),
        k if k.starts_with("Numpad") => format!("Num {}", k.trim_start_matches("Numpad")),
        k => k.to_string(),
    }
}

pub(crate) fn key_name(root: &Root, k: &str) -> String {
    if MOUSE_KEYS.contains(&k) { root.tr(&format!("macro.mk.{k}")) } else { key_cap(k) }
}

/// The keys a step may press (macros.ts's KEYS).
pub(crate) fn all_keys() -> Vec<String> {
    let mut v: Vec<String> = ('A'..='Z').map(|ch| ch.to_string()).collect();
    v.extend((0..=9).map(|n| n.to_string()));
    v.extend((1..=12).map(|n| format!("F{n}")));
    v.extend(
        [
            "Space", "Enter", "Tab", "Backspace", "Escape", "Shift", "Ctrl", "Alt", "Up", "Down", "Left", "Right", "Insert", "Delete", "Home", "End", "PageUp", "PageDown", "Minus", "Equals", "LeftBracket",
            "RightBracket", "Semicolon", "Quote", "Comma", "Period", "Slash", "Backslash", "Backquote",
        ]
        .iter()
        .map(|k| k.to_string()),
    );
    v.extend((0..=9).map(|n| format!("Numpad{n}")));
    v
}

/// A key pressed in the "Press a key" box, as one of the keys' names (macros.ts's keyFromEvent); None for one a macro
/// can't press.
pub(crate) fn key_from(k: &str) -> Option<String> {
    let k = k.to_lowercase();
    let mut ch = k.chars();
    if let (Some(c), None) = (ch.next(), ch.next()) {
        if c.is_ascii_alphabetic() {
            return Some(c.to_ascii_uppercase().to_string());
        }
        if c.is_ascii_digit() {
            return Some(c.to_string());
        }
    }
    if let Some(n) = k.strip_prefix('f').and_then(|n| n.parse::<u32>().ok()).filter(|n| (1..=12).contains(n)) {
        return Some(format!("F{n}"));
    }
    Some(
        match k.as_str() {
            "space" => "Space",
            "enter" => "Enter",
            "tab" => "Tab",
            "backspace" => "Backspace",
            "escape" => "Escape",
            "shift" => "Shift",
            "control" | "ctrl" => "Ctrl",
            "alt" => "Alt",
            "up" => "Up",
            "down" => "Down",
            "left" => "Left",
            "right" => "Right",
            "insert" => "Insert",
            "delete" => "Delete",
            "home" => "Home",
            "end" => "End",
            "pageup" => "PageUp",
            "pagedown" => "PageDown",
            "-" => "Minus",
            "=" => "Equals",
            "[" => "LeftBracket",
            "]" => "RightBracket",
            ";" => "Semicolon",
            "'" => "Quote",
            "," => "Comma",
            "." => "Period",
            "/" => "Slash",
            "\\" => "Backslash",
            "`" => "Backquote",
            _ => return None,
        }
        .to_string(),
    )
}

pub(super) fn dur(root: &Root, secs: i64) -> String {
    let t = |key: &str, n: i64| root.i18n.tv(key, &[("n", &n.to_string())]);
    if secs < 60 {
        return t("macro.dur.s", secs);
    }
    let (h, m, r) = (secs / 3600, secs % 3600 / 60, secs % 60);
    let mut v = Vec::new();
    if h > 0 {
        v.push(t("macro.dur.h", h));
    }
    if m > 0 {
        v.push(t("macro.dur.min", m));
    }
    if r > 0 {
        v.push(t("macro.dur.s", r));
    }
    v.join(" ")
}

/// A value, or the setting of the macro's it stands for ("$o1").
pub(super) fn val(m: &MacroDoc, v: Option<Val>) -> Option<Val> {
    match opt_at(m, v.as_ref()) {
        Some(i) => opt_as_val(m.options.get(i)?.value.as_ref(), None),
        None => v,
    }
}

pub(super) fn said(v: Option<&Val>) -> String {
    match v {
        Some(Val::Text(t)) => t.clone(),
        Some(Val::Num(n)) => trim(*n),
        None => String::new(),
    }
}

pub(super) fn ms_text(root: &Root, m: &MacroDoc, v: Option<Val>) -> String {
    match val(m, v).as_ref().and_then(Val::num) {
        Some(ms) if ms < 60000. && ms % 1000. != 0. => root.i18n.tv("macro.dur.s", &[("n", &trim(ms / 1000.))]),
        Some(ms) => dur(root, (ms / 1000.).round() as i64),
        None => "…".into(),
    }
}

pub(super) fn or_dots(t: &str) -> String {
    if t.is_empty() { "…".into() } else { t.to_string() }
}

/// What a step does, as a sentence (macros.ts's stepText): its row's words. `n` is its number, a point's name.
pub(super) fn step_text(root: &Root, m: &MacroDoc, names: &[(String, String)], st: &StepDoc, n: usize) -> String {
    let i = &root.i18n;
    let n = n.to_string();
    let kind = st.kind.as_str();
    let area = |r: Option<&Region>| match area_ref(r) {
        Some(a) => {
            let label = m.area(a).map(|x| x.label.clone()).unwrap_or_else(|| root.tr("macro.s.gone"));
            i.tv("macro.s.inArea", &[("area", &label)])
        }
        None => root.tr("macro.s.anywhere"),
    };
    let wher = area(st.region.as_ref());
    let shows = if st.gone == Some(true) { "gone" } else { "shows" };
    let counter = |name: &str| if name.is_empty() { "…".to_string() } else { counter_name(m, name).to_string() };
    let list = |words: &str| m.option(words.trim_start_matches('$')).map(|o| o.label.clone()).unwrap_or_else(|| root.tr("macro.s.gone"));
    let button = root.tr(&format!("macro.s.b.{}", match st.button.as_deref().unwrap_or_default() {
        "right" => "right",
        "middle" => "middle",
        _ => "left",
    }));
    let key = |k: Option<Val>| key_name(root, k.as_ref().and_then(Val::text).unwrap_or_default());
    let formula = || st.expr.clone().unwrap_or_else(|| said(val(m, st.value.clone()).as_ref()));
    let t = |x: &Option<String>| x.clone().unwrap_or_default();
    let name = t(&st.name);
    let host = || or_dots(t(&st.url).trim_start_matches("https://").split('/').next().unwrap_or_default());
    match kind {
        "key" => i.tv("macro.s.key", &[("k", &key(val(m, st.val("key"))))]),
        "down" => i.tv("macro.s.down", &[("k", &key_name(root, &t(&st.key)))]),
        "up" => i.tv("macro.s.up", &[("k", &key_name(root, &t(&st.key)))]),
        "type" => i.tv("macro.s.type", &[("text", &or_dots(&t(&st.text)))]),
        "click" => {
            if st.hold_ms.as_ref().is_some_and(|h| matches!(h, Val::Text(_)) || h.num().is_some_and(|x| x > 0.)) {
                i.tv("macro.s.clickHold", &[("b", &button), ("d", &ms_text(root, m, st.hold_ms.clone())), ("n", &n)])
            } else {
                i.tv(if st.double == Some(true) { "macro.s.dblClick" } else { "macro.s.click" }, &[("b", &button), ("n", &n)])
            }
        }
        "clickImage" => i.tv("macro.s.clickImage", &[("where", &wher)]),
        "clickColour" => i.tv(if has(st, "eachAfterMs") { "macro.s.clickEach" } else { "macro.s.clickColour" }, &[("where", &wher)]),
        "move" => i.tv("macro.s.move", &[("n", &n)]),
        "camera" => i.tv("macro.s.camera", &[("dir", &root.tr(&format!("macro.e.dir.{}", cam_dir(st))))]),
        "scroll" => i.tv(if num(st, "notches") > 0. { "macro.s.scrollUp" } else { "macro.s.scrollDown" }, &[("n", &trim(num(st, "notches").abs()))]),
        "wait" => i.tv("macro.s.wait", &[("d", &ms_text(root, m, st.ms.clone()))]),
        "waitImage" => i.tv(&format!("macro.s.waitImage.{shows}"), &[("where", &wher)]),
        "waitText" => {
            let words = words_ref(st.words.as_ref());
            if words.is_empty() {
                i.tv(&format!("macro.s.waitText.{shows}"), &[("text", &or_dots(&t(&st.text))), ("where", &wher)])
            } else {
                i.tv(&format!("macro.s.waitWords.{shows}"), &[("name", &list(words)), ("where", &wher)])
            }
        }
        "waitColour" => {
            let at = if st.region.is_some() { wher.clone() } else { i.tv("macro.s.atPoint", &[("n", &n)]) };
            i.tv(&format!("macro.s.waitColour.{shows}"), &[("where", &at)])
        }
        "waitStill" => i.tv("macro.s.waitStill", &[("d", &ms_text(root, m, st.ms.clone()))]),
        "if" | "loopUntil" => {
            let lead = root.tr(if kind == "if" { "macro.s.if" } else { "macro.s.until" });
            let Some(test) = st.test.as_ref() else { return lead };
            let tk = test.kind.as_str();
            if tk == "var" {
                let name = t(&test.name);
                let opt = m.option(&name);
                if let Some(o) = opt.filter(|o| o.kind == "check") {
                    let on = test.value.as_ref().and_then(Val::num).is_some_and(|x| x != 0.);
                    return format!("{lead} {}", i.tv(if on { "macro.s.switchOn" } else { "macro.s.switchOff" }, &[("name", &o.label)]));
                }
                let shown = opt.map(|o| o.label.clone()).unwrap_or_else(|| counter(&name));
                let op = root.tr(&format!("macro.e.op.{}", test.op.as_deref().filter(|o| !o.is_empty()).unwrap_or(">=")));
                return format!("{lead} {}", i.tv(if opt.is_some() { "macro.s.settingIs" } else { "macro.s.counterIs" }, &[("name", &shown), ("op", &op), ("v", &said(val(m, test.value.clone()).as_ref()))]));
            }
            let at = if test.region.is_some() {
                area(test.region.as_ref())
            } else if tk == "colour" {
                i.tv("macro.s.atPoint", &[("n", &n)])
            } else {
                root.tr("macro.s.anywhere")
            };
            let what = if tk == "text" {
                let words = words_ref(test.words.as_ref());
                if words.is_empty() { i.tv("macro.s.theText", &[("text", &or_dots(&t(&test.text)))]) } else { i.tv("macro.s.theWords", &[("name", &list(words))]) }
            } else {
                root.tr(&format!("macro.s.the.{tk}"))
            };
            let not = test.not == Some(true);
            format!("{lead} {}", i.tv(if not { "macro.s.isGone" } else { "macro.s.shows" }, &[("what", &what), ("where", &at)]))
        }
        "loop" => {
            let times = val(m, st.times.clone());
            if times.as_ref().and_then(Val::num).is_some_and(|t| t > 0.) { i.tv("macro.s.loopN", &[("n", &said(times.as_ref()))]) } else { root.tr("macro.s.loop") }
        }
        "setVar" => match st.text.as_deref() {
            Some(text) => i.tv("macro.s.setText", &[("name", &counter(&name)), ("text", text)]),
            None => i.tv("macro.s.setVar", &[("name", &counter(&name)), ("v", &formula())]),
        },
        "addVar" => i.tv("macro.s.addVar", &[("name", &counter(&name)), ("v", &formula())]),
        "read" => {
            let from = match st.from.as_deref().unwrap_or_default() {
                "clipboard" => root.tr("macro.s.fromClip"),
                "file" => i.tv("macro.s.fromFile", &[("name", &or_dots(&t(&st.file_name)))]),
                "web" => i.tv("macro.s.fromWeb", &[("host", &host())]),
                _ => wher.clone(),
            };
            i.tv(&format!("macro.s.read.{}", if st.mode.as_deref() == Some("text") { "text" } else { "number" }), &[("name", &counter(&name)), ("where", &from)])
        }
        "write" => {
            let to = match st.to.as_deref().unwrap_or_default() {
                "clipboard" => root.tr("macro.s.toClip"),
                "web" => i.tv("macro.s.toWeb", &[("host", &host())]),
                _ => i.tv("macro.s.toFile", &[("name", &or_dots(&t(&st.file_name)))]),
            };
            i.tv("macro.s.write", &[("text", &or_dots(&t(&st.text))), ("to", &to)])
        }
        "call" => {
            let id = t(&st.macro_id);
            let name = names.iter().find(|(i, _)| *i == id).map(|(_, n)| n.clone()).unwrap_or_else(|| "…".into());
            i.tv("macro.s.call", &[("name", &name)])
        }
        "alert" => root.tr(if st.picture == Some(true) { "macro.s.alertPic" } else { "macro.s.alert" }),
        "follow" => i.tv("macro.s.follow", &[("where", &wher)]),
        "recover" => root.tr("macro.s.recover"),
        k => root.tr(&format!("macro.kind.{k}")),
    }
}

/// A camera turn's way, from its drag.
pub(super) fn cam_dir(st: &StepDoc) -> &'static str {
    let (dx, dy) = (num(st, "dx"), num(st, "dy"));
    if dx.abs() >= dy.abs() {
        if dx < 0. { "left" } else { "right" }
    } else if dy < 0. {
        "up"
    } else {
        "down"
    }
}

pub(super) fn cam_amount(st: &StepDoc) -> &'static str {
    let size = num(st, "dx").abs().max(num(st, "dy").abs());
    if size <= 150. {
        "little"
    } else if size <= 350. {
        "some"
    } else {
        "lot"
    }
}

pub(super) fn cam_turn(st: &mut StepDoc, dir: &str, amount: &str) {
    let by = match amount {
        "little" => 100.,
        "lot" => 500.,
        _ => 250.,
    };
    st.dx = Some(Val::Num(match dir {
        "left" => -by,
        "right" => by,
        _ => 0.,
    }));
    st.dy = Some(Val::Num(match dir {
        "up" => -by,
        "down" => by,
        _ => 0.,
    }));
    st.button = Some("right".into());
    if !matches!(st.ms, Some(Val::Num(_))) {
        st.ms = Some(Val::Num(300.));
    }
}

/// The steps' icons (macros.ts's STEP_ICON), the ones this page has.
pub(crate) fn step_icon(kind: &str) -> &'static str {
    match kind {
        "key" | "down" | "up" => "keyboard",
        "click" | "move" => "mouse",
        "clickImage" | "waitImage" => "image",
        "wait" | "waitStill" => "clock",
        "waitText" => "search",
        "if" | "else" | "endIf" => "branch",
        "loop" | "loopUntil" | "endLoop" => "repeat",
        "stop" | "break" => "stop",
        "rejoin" => "refresh",
        "type" => "message",
        "follow" => "gauge",
        "call" => "play",
        "alert" => "bell",
        "setVar" | "addVar" => "tag",
        "waitColour" | "clickColour" => "palette",
        "scroll" => "sort",
        "camera" | "read" => "eye",
        "write" => "edit",
        "recover" => "wrench",
        _ => "info",
    }
}

