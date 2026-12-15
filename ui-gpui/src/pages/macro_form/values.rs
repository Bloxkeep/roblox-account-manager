// ───────────────────────── values ─────────────────────────
use super::*;

/// A step's field as a number (0 when it isn't one).
pub(super) fn num(st: &StepDoc, path: &str) -> f64 {
    st.val(path).and_then(|v| v.num()).unwrap_or(0.)
}

pub(super) fn text(e: &Entity<InputState>, cx: &App) -> String {
    e.read(cx).value().to_string()
}

/// A step's text field ("" when it has none or it is a number).
pub(super) fn txt(st: &StepDoc, path: &str) -> String {
    match st.val(path) {
        Some(Val::Text(t)) => t,
        _ => String::new(),
    }
}

pub(super) fn put(st: &mut StepDoc, path: &str, v: impl Into<Val>) {
    st.set_val(path, Some(v.into()));
}

pub(super) fn has(st: &StepDoc, path: &str) -> bool {
    st.has(path)
}

/// "1.5", "2", "0.06": a number without the zeros nobody typed.
pub(super) fn trim(f: f64) -> String {
    let t = format!("{f:.2}");
    t.trim_end_matches('0').trim_end_matches('.').to_string()
}

pub(super) fn parse(t: &str) -> Option<f64> {
    t.trim().replace(',', ".").parse::<f64>().ok().filter(|n| n.is_finite())
}

/// Between lo and hi, and never a panic when the data says hi < lo.
pub(super) fn cl(v: f32, lo: f32, hi: f32) -> f32 {
    v.max(lo).min(hi)
}

pub(super) fn round4(v: f32) -> f64 {
    (v as f64 * 10000.).round() / 10000.
}

pub(super) fn rect4(r: [f32; 4]) -> Rect {
    Rect { x: round4(r[0]), y: round4(r[1]), w: round4(r[2]), h: round4(r[3]) }
}

pub(super) fn ident(t: &str) -> bool {
    let mut ch = t.chars();
    ch.next().is_some_and(|c| c.is_ascii_alphabetic() || c == '_') && t.len() <= 24 && ch.all(|c| c.is_ascii_alphanumeric() || c == '_')
}

/// A setting a step's value stands for ("$o1"): its name.
pub(super) fn opt_ref(v: Option<&Val>) -> Option<&str> {
    v.and_then(Val::text).and_then(|x| x.strip_prefix('$')).filter(|x| ident(x))
}

/// An area a step looks in ("@a1"): its name.
pub(super) fn area_ref(r: Option<&Region>) -> Option<&str> {
    r.and_then(Region::area).filter(|x| ident(x))
}

/// The list setting a step reads its words from ("$o1"; "" for none).
pub(super) fn words_ref(w: Option<&Words>) -> &str {
    match w {
        Some(Words::Setting(t)) => t,
        _ => "",
    }
}

pub(super) fn opt_at(m: &MacroDoc, v: Option<&Val>) -> Option<usize> {
    let name = opt_ref(v)?;
    m.options.iter().position(|o| o.name == name)
}

/// A setting's value as a step's field holds it: a point's x or y (`part`), a check as 1 or 0, a list's words.
pub(super) fn opt_as_val(v: Option<&OptVal>, part: Option<&str>) -> Option<Val> {
    match (v?, part) {
        (OptVal::Point(p), Some("y")) => Some(Val::Num(p.y)),
        (OptVal::Point(p), _) => Some(Val::Num(p.x)),
        (OptVal::One(v), _) => Some(v.clone()),
        (OptVal::Check(b), _) => Some(Val::Num(if *b { 1. } else { 0. })),
        (OptVal::List(_) | OptVal::Other(_), _) => None,
    }
}

pub(super) fn hexv(t: &str) -> Option<u32> {
    let h = t.trim().trim_start_matches('#');
    (h.len() == 6 && h.chars().all(|c| c.is_ascii_hexdigit())).then(|| u32::from_str_radix(h, 16).ok()).flatten()
}

pub(super) fn hex_c(t: &str) -> Hsla {
    hexv(t).map(c).unwrap_or(c(WHITE))
}

pub(super) fn free_name(prefix: &str, taken: &[&str]) -> String {
    (1..).map(|n| format!("{prefix}{n}")).find(|x| !taken.contains(&x.as_str())).unwrap_or_default()
}

pub(super) fn opener(kind: &str) -> bool {
    matches!(kind, "if" | "loop" | "loopUntil")
}

pub(super) fn ender(kind: &str) -> bool {
    matches!(kind, "endIf" | "endLoop")
}

pub(super) fn is_test(kind: &str) -> bool {
    matches!(kind, "if" | "loopUntil")
}

/// How far in each step sits: inside an If or a Repeat, one step in.
pub(super) fn depths(steps: &[StepDoc]) -> Vec<usize> {
    let mut d = 0usize;
    steps
        .iter()
        .map(|st| match st.kind.as_str() {
            k if ender(k) => {
                d = d.saturating_sub(1);
                d
            }
            "else" => d.saturating_sub(1),
            k if opener(k) => {
                d += 1;
                d - 1
            }
            _ => d,
        })
        .collect()
}

/// The end of the block the step at `i` opens.
pub(super) fn block_end(steps: &[StepDoc], i: usize) -> Option<usize> {
    if !opener(&steps.get(i)?.kind) {
        return None;
    }
    let mut d = 0;
    for (j, st) in steps.iter().enumerate().skip(i + 1) {
        match st.kind.as_str() {
            k if opener(k) => d += 1,
            k if ender(k) => {
                if d == 0 {
                    // Closed by the other kind (an If by End repeat: only in a broken macro, an import say): no block,
                    // as macros.ts's blockEnd, so deleting the opener doesn't take everything up to that wrong end.
                    let want = if steps[i].kind == "if" { "endIf" } else { "endLoop" };
                    return (k == want).then_some(j);
                }
                d -= 1;
            }
            _ => {}
        }
    }
    None
}

/// The rows a step takes when moved: an If or a Repeat with its whole block, else itself.
pub(super) fn span(steps: &[StepDoc], i: usize) -> (usize, usize) {
    (i, block_end(steps, i).unwrap_or(i))
}

/// The main steps' safe points (where the features switched on play): each "End repeat" of a repeat inside no other
/// block, before If stuck.
pub(super) fn safe_ends(steps: &[StepDoc]) -> Vec<usize> {
    let mut out = Vec::new();
    let mut depth = 0i32;
    for (i, st) in steps.iter().enumerate() {
        match st.kind.as_str() {
            "recover" => break,
            k if opener(k) => depth += 1,
            "endIf" => depth -= 1,
            "endLoop" => {
                if depth == 1 {
                    out.push(i);
                }
                depth -= 1;
            }
            _ => {}
        }
    }
    out
}

/// A feature by its id.
pub(super) fn feat_of<'a>(m: &'a MacroDoc, id: &str) -> Option<&'a FeatureDoc> {
    m.feature(id)
}

/// The features in their switches' order on the panel: the order they play in.
pub(super) fn feats_in_order(m: &MacroDoc) -> Vec<&FeatureDoc> {
    let at = |fe: &FeatureDoc| m.options.iter().position(|o| o.name == fe.option).unwrap_or(usize::MAX);
    let mut l: Vec<&FeatureDoc> = m.features.iter().collect();
    l.sort_by_key(|fe| at(fe));
    l
}

/// A feature's name: its switch's label on the panel.
pub(super) fn feat_label(root: &Root, m: &MacroDoc, fe: &FeatureDoc) -> String {
    m.option(&fe.option).map(|o| o.label.trim()).filter(|l| !l.is_empty()).map(str::to_string).unwrap_or_else(|| root.tr("macro.feat.unnamed"))
}

/// A feature's switch is on.
pub(super) fn feat_on(m: &MacroDoc, fe: &FeatureDoc) -> bool {
    m.option(&fe.option).and_then(|o| o.value.as_ref()).is_some_and(|v| matches!(v, OptVal::Check(true)) || v.num().is_some_and(|x| x != 0.))
}

/// A counter's name: a letter or _, then letters, digits or _, 32 at most.
pub(super) fn counter_ok(t: &str) -> bool {
    let mut ch = t.chars();
    ch.next().is_some_and(|c| c.is_ascii_alphabetic() || c == '_') && t.len() <= 32 && ch.all(|c| c.is_ascii_alphanumeric() || c == '_')
}

/// What the panel calls a counter.
pub(super) fn counter_name<'a>(m: &'a MacroDoc, name: &'a str) -> &'a str {
    m.panel.counter_labels.as_ref().and_then(|l| l.get(name)).map(String::as_str).filter(|x| !x.trim().is_empty()).unwrap_or(name)
}

/// What a new step of a kind starts as (macros.ts's newStep), a block with its end (stepsToAdd).
pub(super) fn new_steps(kind: &str) -> Vec<StepDoc> {
    let n = |x: f64| Some(Val::Num(x));
    let t = |x: &str| Some(x.to_string());
    let st = StepDoc::new(kind);
    let one = match kind {
        "key" => StepDoc { key: t("Space"), ms: n(60.), ..st },
        "down" | "up" => StepDoc { key: t("W"), ..st },
        "click" => StepDoc { x: n(0.5), y: n(0.5), button: t("left"), double: Some(false), ..st },
        "clickImage" => StepDoc { image: t(""), button: t("left"), threshold: n(0.9), timeout_ms: n(5000.), ..st },
        "camera" => StepDoc { dx: n(200.), dy: n(0.), ms: n(300.), button: t("right"), ..st },
        "scroll" => StepDoc { notches: n(-3.), ..st },
        "move" => StepDoc { x: n(0.5), y: n(0.5), ..st },
        "wait" => StepDoc { ms: n(1000.), ..st },
        "waitImage" => StepDoc { image: t(""), threshold: n(0.9), timeout_ms: n(30000.), gone: Some(false), ..st },
        "waitText" => StepDoc { text: t(""), timeout_ms: n(30000.), gone: Some(false), ..st },
        "waitColour" => StepDoc { x: n(0.5), y: n(0.5), colour: t("#ffffff"), tolerance: n(24.), timeout_ms: n(30000.), gone: Some(false), ..st },
        "waitStill" => StepDoc { ms: n(2000.), timeout_ms: n(30000.), ..st },
        "if" => StepDoc { test: Some(new_test("text")), ..st },
        "loop" => StepDoc { times: n(0.), ..st },
        "loopUntil" => StepDoc { test: Some(new_test("text")), max: n(0.), ..st },
        "type" => StepDoc { text: t(""), ..st },
        "setVar" => StepDoc { name: t("count"), value: n(0.), ..st },
        "addVar" => StepDoc { name: t("count"), value: n(1.), ..st },
        "read" => StepDoc { name: t("coins"), mode: t("number"), from: t("screen"), timeout_ms: n(10000.), ..st },
        "write" => StepDoc { to: t("file"), file_name: t("Bloxkeep log"), text: t(""), ..st },
        "alert" => StepDoc { text: t(""), picture: Some(false), ..st },
        "follow" => StepDoc {
            target: t("#22c55e"),
            marker: Some(Marker::Colour("#ffffff".into())),
            tolerance: n(24.),
            button: t("left"),
            mode: t("onOff"),
            predict: Some(false),
            kp: n(1.),
            kd: n(0.4),
            fps: n(60.),
            until_gone_ms: n(1000.),
            timeout_ms: n(30000.),
            ..st
        },
        "clickColour" => StepDoc { colour: t("#ffffff"), tolerance: n(24.), min_size: n(4.), button: t("left"), timeout_ms: n(30000.), ..st },
        _ => st,
    };
    match kind {
        "if" => vec![one, StepDoc::new("endIf")],
        "loop" | "loopUntil" => vec![one, StepDoc::new("endLoop")],
        _ => vec![one],
    }
}

pub(super) fn new_test(kind: &str) -> TestDoc {
    let n = |x: f64| Some(Val::Num(x));
    let t = |x: &str| Some(x.to_string());
    match kind {
        "image" => TestDoc { image: t(""), threshold: n(0.9), ..TestDoc::new("image") },
        "colour" => TestDoc { x: n(0.5), y: n(0.5), colour: t("#ffffff"), tolerance: n(24.), ..TestDoc::new("colour") },
        "var" => TestDoc { name: t("count"), op: t(">="), value: n(1.), ..TestDoc::new("var") },
        _ => TestDoc { text: t(""), ..TestDoc::new("text") },
    }
}

/// The values a step may hand to the player (MacroEditor's META): the setting's kind, range, unit and first label.
pub(super) fn meta(kind: &str, path: &str) -> Option<(&'static str, Option<(i64, i64)>, Option<&'static str>, &'static str)> {
    Some(match (kind, path) {
        ("key", "key") => ("key", None, None, "macro.opt.key"),
        ("click" | "move", "point") => ("point", None, None, "macro.opt.point"),
        ("click", "holdMs") => ("number", Some((30, 10000)), Some("s"), "macro.opt.hold"),
        ("clickColour", "eachAfterMs") => ("number", Some((0, 10000)), Some("s"), "macro.opt.after"),
        ("wait", "ms") => ("number", Some((0, 3_600_000)), Some("s"), "macro.opt.wait"),
        ("waitColour" | "clickColour", "colour") => ("colour", None, None, "macro.opt.colour"),
        ("follow", "target") => ("colour", None, None, "macro.opt.target"),
        ("follow", "marker") => ("colour", None, None, "macro.opt.marker"),
        ("loop", "times") => ("number", Some((1, 100000)), Some(""), "macro.opt.times"),
        ("if" | "loopUntil", "test.value") => ("number", Some((0, 100000)), Some(""), "macro.opt.count"),
        _ => return None,
    })
}

/// A Repeat's times: a setting's name, or a number over 0 (none: for ever).
pub(super) fn times_set(st: &StepDoc) -> bool {
    st.times.as_ref().is_some_and(|t| matches!(t, Val::Text(_)) || t.num().is_some_and(|x| x > 0.))
}

/// The open step's values the player may be handed.
pub(super) fn can_hand(st: &StepDoc) -> Vec<&'static str> {
    let mut v: Vec<&'static str> = Vec::new();
    match st.kind.as_str() {
        "key" => v.push("key"),
        "click" => {
            v.push("point");
            if has(st, "holdMs") {
                v.push("holdMs");
            }
        }
        "move" => v.push("point"),
        "clickColour" => {
            v.push("colour");
            if has(st, "eachAfterMs") {
                v.push("eachAfterMs");
            }
        }
        "wait" => v.push("ms"),
        "waitColour" => v.push("colour"),
        "follow" => {
            v.push("target");
            if !matches!(st.marker, Some(Marker::Edges(_))) {
                v.push("marker");
            }
        }
        "loop" if times_set(st) => v.push("times"),
        "if" | "loopUntil" if st.test.as_ref().is_some_and(|t| t.kind == "var") => v.push("test.value"),
        _ => {}
    }
    v
}

/// The step's own point (a numbered dot), when it has one: a click, a move, a colour waited for at a point.
pub(super) fn point_of(st: &StepDoc, m: &MacroDoc) -> Option<(f32, f32)> {
    let kind = st.kind.as_str();
    let xy = |x: &Option<Val>, y: &Option<Val>| Some((x.as_ref()?.num()? as f32, y.as_ref()?.num()? as f32));
    if matches!(kind, "click" | "move") || (kind == "waitColour" && st.region.is_none()) {
        if let Some(i) = opt_at(m, st.x.as_ref()) {
            return match m.options.get(i)?.value.as_ref()? {
                OptVal::Point(p) => Some((p.x as f32, p.y as f32)),
                _ => None,
            };
        }
        return xy(&st.x, &st.y);
    }
    let t = st.test.as_ref()?;
    (is_test(kind) && t.kind == "colour" && t.region.is_none()).then(|| xy(&t.x, &t.y)).flatten()
}

/// Where the step names its area ("region", or its test's), when it looks somewhere.
pub(super) fn region_path(st: &StepDoc) -> Option<&'static str> {
    match st.kind.as_str() {
        "waitStill" | "clickImage" | "waitImage" | "waitText" | "waitColour" | "clickColour" | "follow" => Some("region"),
        "read" if matches!(st.from.as_deref().unwrap_or_default(), "" | "screen") => Some("region"),
        k if is_test(k) && st.test.as_ref().is_some_and(|t| t.kind != "var") => Some("test.region"),
        _ => None,
    }
}

/// Where a picture step keeps its picture.
pub(super) fn image_path(st: &StepDoc) -> Option<&'static str> {
    match st.kind.as_str() {
        "clickImage" | "waitImage" => Some("image"),
        k if is_test(k) && st.test.as_ref().is_some_and(|t| t.kind == "image") => Some("test.image"),
        _ => None,
    }
}

pub(super) fn area_rect(a: &AreaDoc) -> [f32; 4] {
    a.rect.as_array()
}

/// The "$name"s a step uses.
pub(super) fn step_refs(st: &StepDoc, out: &mut HashSet<String>) {
    for p in st.paths() {
        if let Some(n) = opt_ref(st.val(&p).as_ref()) {
            out.insert(n.to_string());
        }
    }
    for w in [st.words.as_ref(), st.test.as_ref().and_then(|t| t.words.as_ref())] {
        if let Some(n) = words_ref(w).strip_prefix('$') {
            out.insert(n.to_string());
        }
    }
    for v in st.extra.values().chain(st.test.iter().flat_map(|t| t.extra.values())) {
        if let Some(n) = v.as_str().and_then(|x| x.strip_prefix('$')).filter(|x| ident(x)) {
            out.insert(n.to_string());
        }
    }
}

/// The "$name"s the steps use.
pub(super) fn refs(m: &MacroDoc) -> HashSet<String> {
    let mut out = HashSet::new();
    for st in m.steps.iter().chain(m.features.iter().flat_map(|f| f.steps.iter())) {
        step_refs(st, &mut out);
    }
    out
}

/// Every "$name" in a step (its test's, its marker's) given back as the setting's value.
pub(super) fn restore(st: &mut StepDoc, name: &str, value: Option<&OptVal>, point: bool) {
    for p in st.paths() {
        if opt_ref(st.val(&p).as_ref()) == Some(name) {
            let part = p.rsplit('.').next().unwrap_or(&p);
            let v = if point { Some(opt_as_val(value, Some(part)).unwrap_or(Val::Num(0.5))) } else { opt_as_val(value, None) };
            st.set_val(&p, v);
        }
    }
    let at = format!("${name}");
    let list = match value {
        Some(OptVal::List(l)) => Some(Words::List(l.clone())),
        _ => None,
    };
    for path in ["words", "test.words"] {
        if words_ref(st.words_at(path)) == at {
            st.set_words(path, list.clone());
        }
    }
}

