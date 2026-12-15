// ───────────────────────── the open step's boxes ─────────────────────────
use super::*;

/// How one of the open step's boxes reads what is typed.
#[derive(Clone, Copy, PartialEq)]
pub(super) enum Bx {
    Text,
    /// Kept in milliseconds, typed in seconds.
    Secs,
    Int,
    /// Kept 0–1, typed 0–100.
    Pct,
    /// A number, or (a value's) a formula, or (a test's) a word.
    Num,
    /// "#rrggbb".
    Colour,
    /// How close a colour must be: kept 0–255, typed 0–100 %.
    Close,
}

/// The open step's boxes: where each writes, what it is called, how it reads.
pub(super) fn specs(st: &StepDoc, m: &MacroDoc) -> Vec<Spec> {
    use Bx::*;
    let kind = st.kind.as_str();
    let point: [Spec; 2] = [("x", "X %", Pct), ("y", "Y %", Pct)];
    let timeout: Spec = ("timeoutMs", "macro.e.giveUpL", Secs);
    let close: Spec = ("tolerance", "macro.tune.close", Close);
    let place = |v: &mut Vec<Spec>, how: &str| match how {
        "file" => v.push(("fileName", "macro.e.fileL", Text)),
        "web" => v.push(("url", "macro.e.urlL", Text)),
        _ => {}
    };
    let mut v: Vec<Spec> = Vec::new();
    match kind {
        "key" => v.push(("ms", "macro.e.keyHoldL", Secs)),
        "type" => v.push(("text", "macro.e.typeL", Text)),
        "click" => {
            v.extend(point);
            if has(st, "holdMs") {
                v.push(("holdMs", "macro.e.holdL", Secs));
            }
        }
        "move" => {
            v.extend(point);
            if has(st, "ms") { v.push(("ms", "macro.glide.duration", Secs)); }
            if has(st, "repeatKeyMs") { v.push(("repeatKeyMs", "macro.glide.period", Int)); }
        }
        "scroll" => v.push(("notches", "macro.e.timesL", Int)),
        "wait" => v.push(("ms", "macro.e.waitL", Secs)),
        "waitStill" => v.extend([("ms", "macro.e.waitL", Secs), timeout]),
        "waitText" => {
            if words_ref(st.words.as_ref()).is_empty() {
                v.push(("text", "macro.e.textL", Text));
            }
            v.push(timeout);
        }
        "clickImage" | "waitImage" => v.extend([timeout, ("threshold", "macro.e.matchL", Pct)]),
        "waitColour" => {
            v.push(("colour", "macro.e.colourL", Colour));
            if st.region.is_none() {
                v.extend(point);
            }
            v.extend([timeout, close]);
        }
        "clickColour" => {
            v.push(("colour", "macro.e.colourL", Colour));
            if has(st, "eachAfterMs") {
                v.push(("eachAfterMs", "macro.e.eachAfterL", Secs));
            }
            v.extend([timeout, close, ("minSize", "macro.e.minSizeL", Int)]);
        }
        "follow" => {
            v.push(("target", "macro.e.targetL", Colour));
            if matches!(st.marker, Some(Marker::Edges(_))) {
                v.extend([("marker.left", "macro.e.leftL", Colour), ("marker.right", "macro.e.rightL", Colour)]);
            } else {
                v.push(("marker", "macro.e.markerL", Colour));
            }
            v.extend([("untilGoneMs", "macro.e.goneL", Secs), close, ("fps", "macro.e.fpsL", Int), timeout]);
        }
        "if" | "loopUntil" => {
            if let Some(t) = st.test.as_ref() {
                match t.kind.as_str() {
                    "text" if words_ref(t.words.as_ref()).is_empty() => v.push(("test.text", "macro.e.textL", Text)),
                    "var" => {
                        let o = m.option(t.name.as_deref().unwrap_or_default());
                        if !o.is_some_and(|o| matches!(o.kind.as_str(), "check" | "choice")) {
                            let word = matches!(t.op.as_deref().unwrap_or_default(), "has" | "!has");
                            v.push(("test.value", if word { "macro.e.wordL" } else { "macro.e.valueL" }, if word { Text } else { Num }));
                        }
                    }
                    "colour" => {
                        v.push(("test.colour", "macro.e.colourL", Colour));
                        if t.region.is_none() {
                            v.extend([("test.x", "X %", Pct), ("test.y", "Y %", Pct)]);
                        }
                    }
                    "image" => v.push(("test.threshold", "macro.e.matchL", Pct)),
                    _ => {}
                }
            }
            if kind == "loopUntil" && num(st, "max") > 0. {
                v.push(("max", "macro.e.atMostL", Int));
            }
        }
        "loop" if times_set(st) => v.push(("times", "macro.e.timesL", Int)),
        "setVar" | "addVar" => {
            v.push(if st.text.is_some() { ("text", "macro.e.textL", Text) } else { ("value", "macro.e.valueL", Num) });
        }
        "read" => {
            place(&mut v, st.from.as_deref().unwrap_or_default());
            v.push(timeout);
        }
        "write" => {
            v.push(("text", "macro.e.textL", Text));
            place(&mut v, st.to.as_deref().filter(|x| !x.is_empty()).unwrap_or("file"));
        }
        "alert" => v.push(("text", "macro.e.alertL", Text)),
        _ => {}
    }
    v.truncate(BOXES);
    v
}

/// What a box shows for a value.
pub(super) fn shown_v(v: Option<&Val>, bx: Bx) -> String {
    match v {
        Some(Val::Text(t)) => t.clone(),
        Some(Val::Num(n)) => match bx {
            Bx::Secs => trim(n / 1000.),
            Bx::Pct => trim(n * 100.),
            Bx::Int => trim(n.abs()),
            Bx::Close => trim((n / 2.55).round()),
            _ => trim(*n),
        },
        None => String::new(),
    }
}

/// What a box shows for a step's value (a value that is one of the macro's settings shows the setting's).
pub(super) fn shown(st: &StepDoc, path: &str, bx: Bx) -> String {
    if path == "value" {
        if let Some(e) = st.expr.as_ref() {
            return e.clone();
        }
    }
    shown_v(st.val(path).as_ref(), bx)
}

/// The same through a setting: what the box shows when the step's value is "$o1".
pub(super) fn shown_in(m: &MacroDoc, st: &StepDoc, path: &str, bx: Bx) -> String {
    let v = st.val(path);
    let Some(o) = opt_at(m, v.as_ref()).and_then(|i| m.options.get(i)) else { return shown(st, path, bx) };
    let part = (o.kind == "point").then(|| path.rsplit('.').next().unwrap_or(path));
    shown_v(opt_as_val(o.value.as_ref(), part).as_ref(), bx)
}

/// What is typed in a box, read: a value to keep, a formula (a value's: "coins * 2"), or nothing yet.
pub(super) enum Typed {
    Set(Val),
    Formula(String),
    Keep,
}

/// What is typed in a box, read as the box reads it; `down` keeps a scroll's way (down is below zero).
pub(super) fn read_box(path: &str, bx: Bx, t: &str, down: bool) -> Typed {
    if bx == Bx::Text {
        return Typed::Set(Val::Text(t.to_string()));
    }
    let t = t.trim();
    if t.starts_with('$') {
        return Typed::Set(Val::Text(t.to_string()));
    }
    if bx == Bx::Colour {
        return match hexv(t) {
            Some(h) => Typed::Set(Val::Text(format!("#{h:06x}"))),
            None => Typed::Keep,
        };
    }
    match (bx, parse(t)) {
        (Bx::Secs, Some(n)) => Typed::Set(Val::Num((n.max(0.) * 1000.).round())),
        (Bx::Pct, Some(n)) => Typed::Set(Val::Num((n / 100.).clamp(0., 1.))),
        (Bx::Close, Some(n)) => Typed::Set(Val::Num((n.clamp(0., 100.) * 2.55).round())),
        (Bx::Int, Some(n)) => {
            let n = n.abs().round();
            Typed::Set(Val::Num(if path == "notches" { n.max(1.) * if down { -1. } else { 1. } } else { n }))
        }
        (Bx::Num, Some(n)) => Typed::Set(Val::Num(n)),
        // Not a number: a value's formula ("coins * 2"), a test's word ("has").
        (Bx::Num, None) if !t.is_empty() => Typed::Formula(t.to_string()),
        _ => Typed::Keep,
    }
}

/// What is typed in a box, written to the step; a number that doesn't read yet leaves the step as it was.
pub(super) fn typed(st: &mut StepDoc, path: &str, bx: Bx, t: &str) {
    match read_box(path, bx, t, num(st, "notches") <= 0.) {
        Typed::Set(v) => {
            if path == "value" && matches!(v, Val::Num(_)) {
                st.expr = None;
            }
            put(st, path, v);
        }
        Typed::Formula(f) if path == "value" => st.expr = Some(f),
        Typed::Formula(f) => put(st, path, Val::Text(f)),
        Typed::Keep => {}
    }
}

impl Form {
    /// The steps shown: a feature's, or the main ones.
    pub(super) fn steps(&self) -> &[StepDoc] {
        match self.sec.as_deref().and_then(|id| feat_of(&self.m, id)) {
            Some(f) => &f.steps,
            None => &self.m.steps,
        }
    }

    pub(super) fn steps_mut(&mut self) -> Option<&mut Vec<StepDoc>> {
        match self.sec.clone() {
            Some(id) if feat_of(&self.m, &id).is_some() => self.feat_mut(&id).map(|f| &mut f.steps),
            _ => Some(&mut self.m.steps),
        }
    }

    /// Another list of steps shown (None: the main ones); what was open on the last one closes.
    pub(super) fn switch_to(&mut self, to: Option<String>) {
        if self.sec == to {
            return;
        }
        self.sec = to.filter(|id| feat_of(&self.m, id).is_some());
        let every = self.sec.as_deref().and_then(|id| feat_of(&self.m, id)).and_then(|fe| fe.every_ms);
        self.feat_every_min = every.is_some_and(|ms| ms >= 60000 && ms % 60000 == 0);
        self.open = None;
        self.adding = false;
        self.keys = false;
        self.capture = false;
        self.cutting = None;
        self.naming = None;
        self.pick_at = None;
        self.step_drag = None;
        self.pending = None;
        self.add_here = None;
    }

    /// The steps moved: what points at a step by its place (the picture being cut, New name…'s step, a pick on the game
    /// on its way, the open ⋮ menu) follows it; one whose step went is dropped.
    pub(super) fn remap(&mut self, map: impl Fn(usize) -> Option<usize>) {
        self.cutting = self.cutting.and_then(&map);
        self.naming = self.naming.and_then(|(i, p)| map(i).map(|i| (i, p)));
        self.pick_at = self.pick_at.and_then(&map);
        self.step_menu = self.step_menu.and_then(&map);
        // A row's "+" too: the next step added still goes beside that row, wherever it went.
        self.add_here = self.add_here.and_then(&map);
    }

    /// Steps a..=b gone from the list: those after them move up, those in it are dropped.
    pub(super) fn remap_gone(&mut self, a: usize, b: usize) {
        self.remap(|o| if o < a { Some(o) } else if o > b { Some(o - (b - a + 1)) } else { None });
    }

    /// The panel's tabs (fewer than two: none) and the one shown.
    pub(super) fn tabs(&self) -> Vec<String> {
        let t = &self.m.panel.tabs;
        if t.len() >= 2 { t.clone() } else { Vec::new() }
    }

    pub(super) fn cur_tab(&self) -> Option<String> {
        let tabs = self.tabs();
        self.tab_sel.clone().filter(|x| tabs.contains(x)).or_else(|| tabs.first().cloned())
    }

    /// A new setting goes on the tab shown ("tab", unless that is the first).
    pub(super) fn on_tab(&self, o: &mut OptionDoc) {
        let tabs = self.tabs();
        if let Some(t) = self.cur_tab().filter(|t| tabs.first() != Some(t)) {
            o.tab = Some(t);
        }
    }

    pub(super) fn add_tab(&mut self, first: &str, nth: &str, full: String) {
        let mut next = self.tabs();
        if next.len() >= MAX_TABS {
            self.error = Some(full);
            return;
        }
        if next.is_empty() {
            next.push(first.to_string());
        }
        let name = (next.len() + 1..).map(|n| nth.replace("{n}", &n.to_string())).find(|x| !next.iter().any(|y| y.to_lowercase() == x.to_lowercase())).unwrap_or_default();
        next.push(name.clone());
        self.m.panel.tabs = next;
        self.tab_sel = Some(name);
    }

    /// The shown tab renamed as typed: an empty name or another tab's is not taken (the old one stays).
    pub(super) fn rename_tab(&mut self, nu: &str) {
        let nu: String = nu.trim().chars().take(20).collect();
        let tabs = self.tabs();
        let Some(old) = self.cur_tab() else { return };
        if nu.is_empty() || nu == old || tabs.iter().any(|x| *x != old && x.to_lowercase() == nu.to_lowercase()) {
            return;
        }
        self.m.panel.tabs = tabs.iter().map(|x| if *x == old { nu.clone() } else { x.clone() }).collect();
        for o in self.m.options.iter_mut().filter(|o| o.tab.as_deref() == Some(old.as_str())) {
            o.tab = Some(nu.clone());
        }
        self.tab_sel = Some(nu);
    }

    /// A tab taken away: its settings go to the first; one tab left is no tabs.
    pub(super) fn remove_tab(&mut self, name: &str) {
        let next: Vec<String> = self.tabs().into_iter().filter(|x| x != name).collect();
        let keep = next.len() >= 2;
        let first = next.first().cloned().unwrap_or_default();
        for o in self.m.options.iter_mut() {
            let t = o.tab.as_deref().unwrap_or_default();
            if !(keep && !t.is_empty() && t != name && t != first) {
                o.tab = None;
            }
        }
        self.m.panel.tabs = if keep { next } else { Vec::new() };
        if self.tab_sel.as_deref() == Some(name) {
            self.tab_sel = None;
        }
    }

    pub(super) fn move_to_tab(&mut self, name: &str, tab: &str) {
        let first = self.tabs().first().cloned().unwrap_or_default();
        if let Some(o) = self.m.options.iter_mut().find(|o| o.name == name) {
            o.tab = (tab != first).then(|| tab.to_string());
        }
        self.tab_menu = None;
    }

    /// A feature: a switch on the panel (on, so Try plays it at once) with a list of steps of its own, shown next.
    pub(super) fn add_feature(&mut self, label: &str, full_feats: String, full_opts: String) {
        let feats = &self.m.features;
        if feats.len() >= MAX_FEATURES {
            self.error = Some(full_feats);
            return;
        }
        let opts = &self.m.options;
        if opts.len() >= MAX_OPTIONS {
            self.error = Some(full_opts);
            return;
        }
        let taken: Vec<&str> = opts.iter().map(|o| o.name.as_str()).collect();
        let name = free_name("o", &taken);
        let labels: Vec<&str> = opts.iter().map(|o| o.label.as_str()).collect();
        let label = (feats.len() + 1..).map(|n| label.replace("{n}", &n.to_string())).find(|l| !labels.contains(&l.as_str())).unwrap_or_default();
        let ids: Vec<&str> = feats.iter().map(|f| f.id.as_str()).collect();
        let id = free_name("f", &ids);
        let on = Some(OptVal::One(Val::Num(1.)));
        let mut o = OptionDoc { name: name.clone(), label, kind: "check".into(), value: on.clone(), default: on, ..Default::default() };
        self.on_tab(&mut o);
        self.m.options.push(o);
        self.m.features.push(FeatureDoc { id: id.clone(), option: name, every_ms: None, on_fail: "skip".into(), ..Default::default() });
        self.switch_to(Some(id));
    }

    /// A feature gone, its steps with it; its switch too, unless a step still reads it (then it stays a plain switch).
    pub(super) fn drop_feature(&mut self, id: &str) {
        let Some(option) = feat_of(&self.m, id).map(|f| f.option.clone()) else { return };
        if self.sec.as_deref() == Some(id) {
            self.switch_to(None);
        }
        self.m.features.retain(|f| f.id != id);
        if self.readers_all(&option).is_empty() {
            self.m.options.retain(|o| o.name != option);
        }
    }

    pub(super) fn feat_mut(&mut self, id: &str) -> Option<&mut FeatureDoc> {
        self.m.features.iter_mut().find(|f| f.id == id)
    }

    /// A step (an If or a Repeat with its whole block) taken to the end of another list.
    pub(super) fn move_to_list(&mut self, i: usize, to: Option<String>) {
        let (a, b) = span(self.steps(), i);
        let Some(moved) = self.steps().get(a..=b).map(<[StepDoc]>::to_vec) else { return };
        if let Some(l) = self.steps_mut() {
            if b < l.len() {
                l.drain(a..=b);
            }
        }
        let target = match to.as_deref() {
            Some(id) => self.feat_mut(id).map(|f| &mut f.steps),
            None => Some(&mut self.m.steps),
        };
        if let Some(l) = target {
            l.extend(moved);
        }
        self.open = None;
        self.remap_gone(a, b);
    }

    /// Dragged over row j: the dragged rows move there at once (as the web editor did), and the open step goes with them.
    pub(super) fn drag_over(&mut self, j: usize) {
        let Some((from, len)) = self.step_drag else { return };
        if j >= from && j < from + len {
            return;
        }
        let total = self.steps().len();
        if from + len > total || j >= total {
            return;
        }
        let to = if j < from { j } else { j + 1 - len };
        let Some(l) = self.steps_mut() else { return };
        let moved: Vec<StepDoc> = l.drain(from..from + len).collect();
        for (k, st) in moved.into_iter().enumerate() {
            l.insert(to + k, st);
        }
        // The open step (and the rest pointing at a step) follows: inside the block, by its place in it; else as the
        // rest shifted round it.
        let follow = move |o: usize| {
            if o >= from && o < from + len {
                return Some(to + o - from);
            }
            let without = if o >= from + len { o - len } else { o };
            Some(if without >= to { without + len } else { without })
        };
        self.open = self.open.and_then(follow);
        self.remap(follow);
        self.step_drag = Some((to, len));
    }

    /// The counters the steps keep (Set, Add and Read steps' names), in every list.
    pub(super) fn counters(&self) -> Vec<String> {
        let mut out: Vec<String> = Vec::new();
        for st in self.m.steps.iter().chain(self.m.features.iter().flat_map(|f| f.steps.iter())) {
            if matches!(st.kind.as_str(), "setVar" | "addVar" | "read") {
                let n = st.name.as_deref().unwrap_or_default().trim();
                if !n.is_empty() && !out.iter().any(|x| x == n) {
                    out.push(n.to_string());
                }
            }
        }
        out
    }

    /// New name…'s Add: the counter goes on the step, and what the panel calls it when that was typed.
    pub(super) fn new_counter(&mut self, name: &str, label: &str) -> Result<(), &'static str> {
        let Some((i, path)) = self.naming else { return Ok(()) };
        if !counter_ok(name) {
            return Err("macro.counter.nameHint");
        }
        if self.counters().iter().any(|c| c == name) {
            return Err("macro.counter.taken");
        }
        if let Some(st) = self.step_mut(i) {
            put(st, path, name);
        }
        let label: String = label.trim().chars().take(30).collect();
        if !label.is_empty() && label != name {
            self.m.panel.counter_labels.get_or_insert_default().insert(name.to_string(), label);
        }
        self.naming = None;
        Ok(())
    }

    pub(super) fn step_mut(&mut self, i: usize) -> Option<&mut StepDoc> {
        self.steps_mut()?.get_mut(i)
    }

    /// A step's value set, or the setting's when the value is one of the macro's settings ("$o1").
    pub(super) fn put_val(&mut self, i: usize, path: &str, v: OptVal) {
        let at = self.steps().get(i).and_then(|st| opt_at(&self.m, st.val(path).as_ref()));
        match at.and_then(|oi| self.m.options.get_mut(oi)) {
            Some(o) => {
                o.value = Some(v.clone());
                o.default = Some(v);
            }
            None => {
                if let (Some(st), Some(v)) = (self.step_mut(i), opt_as_val(Some(&v), None)) {
                    put(st, path, v);
                }
            }
        }
    }

    /// What was typed in the open step's nth box.
    pub(super) fn box_typed(&mut self, n: usize, t: &str) {
        let Some(i) = self.open else { return };
        let Some(st) = self.steps().get(i) else { return };
        let Some(&(path, _, bx)) = specs(st, &self.m).get(n) else { return };
        let down = num(st, "notches") <= 0.;
        let at = opt_at(&self.m, st.val(path).as_ref());
        match at.and_then(|oi| self.m.options.get_mut(oi)) {
            Some(o) => {
                // The setting's value changes (a point's x or y; the rest whole).
                if t.trim().starts_with('$') {
                    return;
                }
                let v = match read_box(if o.kind == "point" { "" } else { path }, bx, t, down) {
                    Typed::Set(v) => v,
                    Typed::Formula(f) => Val::Text(f),
                    Typed::Keep => return,
                };
                let v = if o.kind == "point" {
                    let mut p = match o.value.as_ref() {
                        Some(OptVal::Point(p)) => *p,
                        _ => XY { x: 0.5, y: 0.5 },
                    };
                    let n = v.num().unwrap_or(0.5);
                    if path.ends_with('y') { p.y = n } else { p.x = n }
                    OptVal::Point(p)
                } else {
                    OptVal::One(v)
                };
                o.value = Some(v.clone());
                o.default = Some(v);
            }
            None => {
                if let Some(st) = self.step_mut(i) {
                    typed(st, path, bx, t);
                }
            }
        }
        self.error = None;
    }

    pub(super) fn note_typed(&mut self, t: &str) {
        let Some(st) = self.open.and_then(|i| self.step_mut(i)) else { return };
        let t: String = t.chars().take(MAX_NOTE).collect();
        st.note = (!t.trim().is_empty()).then_some(t);
    }

    /// Where Add step puts a step: where a row's "+" said, else after the open one, else at the end.
    pub(super) fn add_at(&self) -> usize {
        let len = self.steps().len();
        match (self.add_here, self.open) {
            (Some(k), _) => k.min(len),
            (None, Some(i)) if i < len => i + 1,
            _ => len,
        }
    }

    /// An If or a Repeat folded to its one row, or opened again (MacroEditor.tsx's toggleFold).
    pub(super) fn toggle_fold(&mut self, i: usize) {
        if let Some(st) = self.step_mut(i) {
            st.fold = !st.fold;
        }
    }

    /// Every block around step i unfolded, so its row is drawn (MacroEditor.tsx's unfoldTo).
    pub(super) fn unfold_to(&mut self, i: usize) {
        let around: Vec<usize> = (0..i.min(self.steps().len())).filter(|&j| is_folded(&self.steps()[j]) && block_end(self.steps(), j).is_some_and(|e| e >= i)).collect();
        for j in around {
            if let Some(st) = self.step_mut(j) {
                st.fold = false;
            }
        }
    }

    pub(super) fn add(&mut self, kind: &'static str, too_many: String) {
        let new = new_steps(kind);
        if self.steps().len() + new.len() > MAX_STEPS {
            self.error = Some(too_many);
            return;
        }
        // (If stuck's steps are the macro's last; it turns on starting again and the stuck watch.)
        let at = if kind == "recover" { self.steps().len() } else { self.add_at() };
        if kind == "recover" {
            self.m.on_fail = "restart".into();
            if self.m.stuck_minutes.unwrap_or(0) <= 0 {
                self.m.stuck_minutes = Some(5);
            }
        }
        let Some(steps) = self.steps_mut() else { return };
        let at = at.min(steps.len());
        let n = new.len();
        for (k, st) in new.into_iter().enumerate() {
            steps.insert(at + k, st);
        }
        self.remap(|o| Some(if o >= at { o + n } else { o }));
        self.unfold_to(at);
        self.open = (!matches!(kind, "else" | "break" | "stop" | "rejoin" | "recover")).then_some(at);
        self.adding = false;
        self.add_here = None;
        self.keys = false;
    }

    /// One place up or down; an If or a Repeat goes with its whole block.
    pub(super) fn move_step(&mut self, i: usize, dir: i32) {
        let len = self.steps().len();
        if i >= len {
            return;
        }
        let b = block_end(self.steps(), i).unwrap_or(i);
        let Some(steps) = self.steps_mut() else { return };
        if dir < 0 {
            if i == 0 {
                return;
            }
            let x = steps.remove(i - 1);
            steps.insert(b, x);
            // The block went up one; the step over it is now under it.
            self.remap(|o| Some(if (i..=b).contains(&o) { o - 1 } else if o == i - 1 { b } else { o }));
        } else {
            if b + 1 >= len {
                return;
            }
            let x = steps.remove(b + 1);
            steps.insert(i, x);
            self.remap(|o| Some(if (i..=b).contains(&o) { o + 1 } else if o == b + 1 { i } else { o }));
        }
        let to = if dir < 0 { i - 1 } else { i + 1 };
        self.open = match self.open {
            Some(o) if o == i => Some(to),
            _ => None,
        };
    }

    /// A copy right after it; a block is copied whole, to its end.
    pub(super) fn dup_step(&mut self, i: usize, too_many: String) {
        let end = block_end(self.steps(), i).unwrap_or(i);
        let Some(copy) = self.steps().get(i..=end).map(<[StepDoc]>::to_vec) else { return };
        if self.steps().len() + copy.len() > MAX_STEPS {
            self.error = Some(too_many);
            return;
        }
        let Some(steps) = self.steps_mut() else { return };
        let n = copy.len();
        for (k, st) in copy.into_iter().enumerate() {
            steps.insert(end + 1 + k, st);
        }
        self.remap(|o| Some(if o > end { o + n } else { o }));
        self.open = None;
    }

    /// The steps inside an If or a Repeat (its Otherwise and the ends not counted), as MacroEditor.tsx's fold shape.
    pub(super) fn inner_steps(&self, i: usize) -> usize {
        let Some(end) = block_end(self.steps(), i) else { return 0 };
        self.steps()[i + 1..end].iter().filter(|x| !matches!(x.kind.as_str(), "else" | "endIf" | "endLoop")).count()
    }

    /// The step goes; an If or a Repeat goes whole, the steps inside it too (MacroEditor.tsx's delStep, after it asked).
    pub(super) fn del_step(&mut self, i: usize) {
        let end = block_end(self.steps(), i).unwrap_or(i);
        let mut gone = None;
        if let Some(steps) = self.steps_mut() {
            let end = end.min(steps.len().saturating_sub(1));
            if i <= end && i < steps.len() {
                steps.drain(i..=end);
                gone = Some(end);
            }
        }
        self.open = None;
        self.keys = false;
        self.cutting = None;
        if let Some(end) = gone {
            self.remap_gone(i, end);
        }
    }

    /// The step's point; one the player sets (a point setting) moves the setting's value.
    pub(super) fn set_xy(&mut self, i: usize, x: f32, y: f32) {
        let (x, y) = (round4(cl(x, 0., 1.)), round4(cl(y, 0., 1.)));
        let Some(st) = self.steps().get(i) else { return };
        if is_test(&st.kind) {
            if let Some(st) = self.step_mut(i) {
                let t = st.test.get_or_insert_with(TestDoc::default);
                t.x = Some(Val::Num(x));
                t.y = Some(Val::Num(y));
            }
            return;
        }
        if opt_at(&self.m, st.x.as_ref()).is_some() {
            return self.put_val(i, "x", OptVal::Point(XY { x, y }));
        }
        if let Some(st) = self.step_mut(i) {
            st.x = Some(Val::Num(x));
            st.y = Some(Val::Num(y));
        }
    }

    /// A new area ("Area 3"), its name as a step names it ("@a3"); None when the macro has as many as it may.
    pub(super) fn new_area(&mut self, rect: [f32; 4]) -> Option<String> {
        let areas = &self.m.areas;
        if areas.len() >= MAX_AREAS {
            return None;
        }
        let taken: Vec<&str> = areas.iter().map(|a| a.name.as_str()).collect();
        let name = free_name("a", &taken);
        let labels: Vec<&str> = areas.iter().map(|a| a.label.as_str()).collect();
        let label = (areas.len() + 1..).map(|n| self.area_n.replace("{n}", &n.to_string())).find(|l| !labels.contains(&l.as_str())).unwrap_or_default();
        let colour = AREA_COLOURS.get(areas.len() % AREA_COLOURS.len()).copied().unwrap_or("#22c55e").to_string();
        self.m.areas.push(AreaDoc { name: name.clone(), label, colour, rect: rect4(rect), ..Default::default() });
        Some(format!("@{name}"))
    }

    pub(super) fn set_area_rect(&mut self, name: &str, r: [f32; 4]) {
        if let Some(a) = self.m.areas.iter_mut().find(|a| a.name == name) {
            a.rect = rect4(r);
        }
    }

    /// Where the step looks: anywhere (or its point), an area, or a new area.
    pub(super) fn set_region(&mut self, i: usize, path: &str, v: &str, full: &str) {
        let r = match v {
            "new" => match self.new_area([0.35, 0.35, 0.3, 0.3]) {
                Some(r) => Some(r),
                None => {
                    self.error = Some(full.to_string());
                    return;
                }
            },
            "point" | "anywhere" => None,
            x => Some(x.to_string()),
        };
        if let Some(st) = self.step_mut(i) {
            st.set_region(path, r.map(Region::Area));
        }
    }

    /// Each step, in the main steps and every feature's, that `yes` picks: as "3", or "Feature 1 · 3".
    pub(super) fn find_all(&self, yes: impl Fn(&StepDoc) -> bool) -> Vec<String> {
        let mut out: Vec<String> = self.m.steps.iter().enumerate().filter(|(_, st)| yes(st)).map(|(i, _)| (i + 1).to_string()).collect();
        for f in &self.m.features {
            let label = self.m.option(&f.option).map(|o| o.label.as_str()).unwrap_or("…");
            out.extend(f.steps.iter().enumerate().filter(|(_, st)| yes(st)).map(|(i, _)| format!("{label} {}", i + 1)));
        }
        out
    }

    /// The steps that look in an area.
    pub(super) fn area_users(&self, name: &str) -> Vec<String> {
        self.find_all(|st| area_ref(st.region.as_ref()) == Some(name) || st.test.as_ref().is_some_and(|t| area_ref(t.region.as_ref()) == Some(name)))
    }

    pub(super) fn del_area(&mut self, name: &str) -> Result<(), Vec<String>> {
        let by = self.area_users(name);
        if !by.is_empty() {
            return Err(by);
        }
        self.m.areas.retain(|a| a.name != name);
        Ok(())
    }

    /// A value handed to the player (a setting made for it), or taken back.
    pub(super) fn tick(&mut self, i: usize, path: &str, want: bool, label: &str, full: String) -> Result<(), String> {
        let Some(st) = self.steps().get(i) else { return Ok(()) };
        let kind = st.kind.clone();
        let raw_path = if path == "point" { "x" } else { path };
        let cur = st.val(raw_path);
        if want {
            if opt_ref(cur.as_ref()).is_some() {
                return Ok(());
            }
            let Some((okind, range, unit, _)) = meta(&kind, path) else { return Ok(()) };
            let opts = &self.m.options;
            if opts.len() >= MAX_OPTIONS {
                return Err(full);
            }
            let value = if path == "point" {
                let g = |v: &Option<Val>| v.as_ref().and_then(Val::num).unwrap_or(0.5);
                Some(OptVal::Point(XY { x: g(&st.x), y: g(&st.y) }))
            } else {
                cur.map(OptVal::One)
            };
            let taken: Vec<&str> = opts.iter().map(|o| o.name.as_str()).collect();
            let name = free_name("o", &taken);
            let labels: Vec<&str> = opts.iter().map(|o| o.label.as_str()).collect();
            let label = std::iter::once(label.to_string()).chain((2..).map(|n| format!("{label} {n}"))).find(|l| !labels.contains(&l.as_str())).unwrap_or_default();
            let mut o = OptionDoc {
                name: name.clone(),
                label,
                kind: okind.to_string(),
                value: value.clone(),
                default: value,
                min: range.map(|r| r.0 as f64),
                max: range.map(|r| r.1 as f64),
                unit: unit.map(str::to_string),
                ..Default::default()
            };
            self.on_tab(&mut o);
            self.m.options.push(o);
            let r = Val::Text(format!("${name}"));
            if let Some(st) = self.step_mut(i) {
                if path == "point" {
                    st.x = Some(r.clone());
                    st.y = Some(r);
                } else {
                    put(st, path, r);
                }
            }
        } else {
            let Some(o) = opt_at(&self.m, cur.as_ref()).and_then(|oi| self.m.options.get(oi)) else { return Ok(()) };
            let v = o.value.clone();
            if let Some(st) = self.step_mut(i) {
                if path == "point" {
                    st.x = Some(opt_as_val(v.as_ref(), Some("x")).unwrap_or(Val::Num(0.5)));
                    st.y = Some(opt_as_val(v.as_ref(), Some("y")).unwrap_or(Val::Num(0.5)));
                } else {
                    st.set_val(path, opt_as_val(v.as_ref(), None));
                }
            }
            self.prune_opts();
        }
        Ok(())
    }

    /// The settings no step names go, but those made on the panel (a switch, a choice, a list, a heading).
    pub(super) fn prune_opts(&mut self) {
        let used = refs(&self.m);
        self.m.options.retain(|o| FREE.contains(&o.kind.as_str()) || used.contains(&o.name));
    }

    /// A switch, a choice, a list or a heading added on the panel.
    pub(super) fn add_free(&mut self, kind: &str, label: &str, choices: [String; 2]) -> bool {
        let opts = &self.m.options;
        if opts.len() >= MAX_OPTIONS {
            return false;
        }
        let taken: Vec<&str> = opts.iter().map(|o| o.name.as_str()).collect();
        let name = free_name("o", &taken);
        let labels: Vec<&str> = opts.iter().map(|o| o.label.as_str()).collect();
        let label = std::iter::once(label.to_string()).chain((2..).map(|n| format!("{label} {n}"))).find(|l| !labels.contains(&l.as_str())).unwrap_or_default();
        let value = match kind {
            "check" => Some(OptVal::One(Val::Num(0.))),
            "choice" => Some(OptVal::One(Val::Text(choices.first().cloned().unwrap_or_default()))),
            "list" => Some(OptVal::List(Vec::new())),
            _ => None,
        };
        let mut o = OptionDoc { name, label, kind: kind.to_string(), value: value.clone(), default: value, ..Default::default() };
        if matches!(kind, "choice" | "list") {
            o.choices = Some(choices.to_vec());
        }
        self.on_tab(&mut o);
        self.m.options.push(o);
        true
    }

    /// The steps, in every list, that read a setting made on the panel.
    pub(super) fn readers_all(&self, name: &str) -> Vec<String> {
        let at = format!("${name}");
        self.find_all(|st| {
            let t = st.test.as_ref();
            t.is_some_and(|t| t.kind == "var" && t.name.as_deref() == Some(name)) || words_ref(st.words.as_ref()) == at || t.is_some_and(|t| words_ref(t.words.as_ref()) == at)
        })
    }

    /// A setting taken off the panel: one a step reads stays; a value handed over goes back to its steps (in every list).
    pub(super) fn remove_opt(&mut self, name: &str) -> Result<(), Vec<String>> {
        let Some(o) = self.m.option(name) else { return Ok(()) };
        if FREE.contains(&o.kind.as_str()) {
            let by = self.readers_all(name);
            if !by.is_empty() {
                return Err(by);
            }
        } else {
            let (value, point) = (o.value.clone(), o.kind == "point");
            for st in self.m.steps.iter_mut().chain(self.m.features.iter_mut().flat_map(|f| f.steps.iter_mut())) {
                restore(st, name, value.as_ref(), point);
            }
        }
        self.m.options.retain(|o| o.name != name);
        Ok(())
    }

    /// Up or down among the rows of its tab.
    pub(super) fn move_opt(&mut self, name: &str, dir: i32) {
        let tabs = self.tabs();
        let tab_of = |o: &OptionDoc| -> String {
            let t = o.tab.as_deref().unwrap_or_default();
            if !tabs.is_empty() && tabs.iter().any(|x| x == t) { t.to_string() } else { tabs.first().cloned().unwrap_or_default() }
        };
        let used = refs(&self.m);
        let l = &mut self.m.options;
        let Some(i) = l.iter().position(|o| o.name == name) else { return };
        let Some(mine) = l.get(i).map(&tab_of) else { return };
        let shown = |o: &OptionDoc| FREE.contains(&o.kind.as_str()) || used.contains(&o.name);
        let mut j = i as i64 + dir as i64;
        while j >= 0 && (j as usize) < l.len() && l.get(j as usize).is_some_and(|o| !shown(o) || tab_of(o) != mine) {
            j += dir as i64;
        }
        if j >= 0 && (j as usize) < l.len() {
            l.swap(i, j as usize);
        }
    }

    /// An area's, a setting's name or a choice's options typed in their boxes.
    pub(super) fn list_typed(&mut self, kind: ListBox, key: &str, t: &str) {
        match kind {
            ListBox::Counter => {
                let label: String = t.trim().chars().take(30).collect();
                let l = self.m.panel.counter_labels.get_or_insert_default();
                if label.is_empty() || label == key {
                    l.remove(key);
                } else {
                    l.insert(key.to_string(), label);
                }
                return;
            }
            ListBox::Area => {
                if let Some(a) = self.m.areas.iter_mut().find(|a| a.name == key) {
                    a.label = t.chars().take(30).collect();
                }
            }
            ListBox::Label => {
                if let Some(o) = self.m.options.iter_mut().find(|o| o.name == key) {
                    o.label = t.chars().take(30).collect();
                }
            }
            ListBox::Choices => {
                let Some(x) = self.m.options.iter_mut().find(|o| o.name == key) else { return };
                let mut words: Vec<String> = Vec::new();
                for w in t.split(',').map(|w| w.trim().chars().take(30).collect::<String>()).filter(|w| !w.is_empty()) {
                    if !words.iter().any(|x| x.to_lowercase() == w.to_lowercase()) && words.len() < 20 {
                        words.push(w);
                    }
                }
                if words.is_empty() {
                    return;
                }
                let list = x.kind == "list";
                let keep = |v: Option<&OptVal>| -> OptVal {
                    if list {
                        OptVal::List(match v {
                            Some(OptVal::List(l)) => l.iter().filter(|w| words.contains(w)).cloned().collect(),
                            _ => Vec::new(),
                        })
                    } else {
                        match v.and_then(OptVal::text) {
                            Some(w) if words.iter().any(|x| x == w) => OptVal::One(Val::Text(w.to_string())),
                            _ => OptVal::One(Val::Text(words.first().cloned().unwrap_or_default())),
                        }
                    }
                };
                let (value, default) = (keep(x.value.as_ref()), keep(x.default.as_ref()));
                x.value = Some(value);
                x.default = Some(default);
                x.choices = Some(words);
            }
        }
        self.error = None;
    }
}

