// Quick search (Ctrl+K), the web page's ui/src/Palette.tsx and app.js's paletteEntries: one box over the app's actions,
// its places, the presets, the macros' panels, the pinned and recent games, the accounts and Settings' parts, ranked by
// a small fuzzy match and grouped by kind (the group with the best match first). ↑ ↓ (and Page Up/Down) move, Enter
// runs the highlighted entry, Esc closes; an account's other actions (Play or Close, Edit) are on Ctrl+Enter and
// Shift+Enter, and on its highlighted row. The entries are built as it opens, as the web page's were.
use bk_base::cmd::Cmd;
use std::rc::Rc;

use gpui_kit::component::WindowExt as _;
use gpui_kit::component::dialog::DialogEntrance;
use gpui_kit::component::input::{InputEvent, InputState};
use gpui_kit::{prelude::*, *};

use crate::{
    kit::*,
    pages::{self, Page, settings::Part},
    shell::Root,
    theme::*,
};

actions!(palette, [PalUp, PalDown, PalPageUp, PalPageDown, PalEnter, PalAltEnter, PalShiftEnter, PalTab]);

const CONTEXT: &str = "Palette";
/// Only the best ones are listed: the rest are counted, so a long list doesn't read as all there is.
const MAX: usize = 60;
/// How tall a row is, the list at its most, and how far past what is in sight its rows are made.
const ROW: f32 = 52.;
const LIST: f32 = 460.;
const PAST: f32 = 260.;
const ALT_KEYS: [&str; 2] = ["Ctrl+Enter", "Shift+Enter"];

/// The palette's keys, inside its box (the box's own Enter passes on; a one-line box takes no arrows).
pub fn bind(cx: &mut App) {
    cx.bind_keys([
        KeyBinding::new("up", PalUp, Some(CONTEXT)),
        KeyBinding::new("down", PalDown, Some(CONTEXT)),
        KeyBinding::new("pageup", PalPageUp, Some(CONTEXT)),
        KeyBinding::new("pagedown", PalPageDown, Some(CONTEXT)),
        KeyBinding::new("enter", PalEnter, Some(CONTEXT)),
        KeyBinding::new("ctrl-enter", PalAltEnter, Some(CONTEXT)),
        KeyBinding::new("shift-enter", PalShiftEnter, Some(CONTEXT)),
        // (The box keeps the keyboard: the arrows walk the list.)
        KeyBinding::new("tab", PalTab, Some(CONTEXT)),
        KeyBinding::new("shift-tab", PalTab, Some(CONTEXT)),
    ]);
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Kind {
    Action,
    Tab,
    Preset,
    Panel,
    Game,
    Account,
    Setting,
    /// People on Roblox found by name (its own people search), listed as they come.
    Person,
}

impl Kind {
    const ALL: [Kind; 8] = [Kind::Action, Kind::Tab, Kind::Preset, Kind::Panel, Kind::Game, Kind::Account, Kind::Setting, Kind::Person];
    fn heading(self) -> &'static str {
        match self {
            Kind::Action => "pal.cat.action",
            Kind::Tab => "pal.cat.tab",
            Kind::Preset => "pal.cat.preset",
            Kind::Panel => "pal.cat.panel",
            Kind::Game => "pal.cat.game",
            Kind::Account => "pal.cat.account",
            Kind::Setting => "pal.cat.setting",
            Kind::Person => "pal.cat.person",
        }
    }

    /// The small mark before a group's heading.
    fn icon(self) -> &'static str {
        match self {
            Kind::Action => "keyboard",
            Kind::Tab => "grid",
            Kind::Preset => "layers",
            Kind::Panel => "repeat",
            Kind::Game => "gamepad",
            Kind::Account => "users",
            Kind::Setting => "sliders",
            Kind::Person => "user",
        }
    }
}

/// A row's picture: an icon, a game's icon (the gamepad while it doesn't load), or an account's face.
#[derive(Clone)]
enum Lead {
    Icon(&'static str),
    Pic(String),
    Face(crate::shell::AccountDto),
}

/// What an entry does.
#[derive(Clone)]
enum Run {
    Join,
    Add,
    CheckAll,
    Refresh,
    Arrange,
    CloseAll,
    Send(Cmd),
    SelectAll,
    Order,
    SavePreset,
    NewMacro,
    StopMacros,
    Backup(bool),
    Updates,
    Feedback,
    Export,
    Lang(&'static str),
    Lock,
    Go(Page),
    Auto(pages::auto::Tab),
    Stats(pages::stats::Tab),
    Panel(String, bool),
    Preset(String),
    Game(i64),
    Reveal(String),
    ShowWindow(String),
    Close(String),
    Play(String),
    Edit(String),
    Settings(Part),
    /// One setting, by its name in that part.
    Setting(Part, String),
    Person(i64),
}

#[derive(Clone)]
struct Entry {
    kind: Kind,
    text: String,
    hint: String,
    lead: Lead,
    run: Run,
    alts: Vec<(String, Run)>,
    /// The text, the hint and the other words it is found by, as a search compares them (kit::folded).
    text_f: String,
    hint_f: String,
    keys_f: Vec<String>,
    /// All of them together, their marks spaces: a search of several words may have each in another.
    all_p: String,
}

fn entry(kind: Kind, lead: Lead, text: String, hint: String, keys: &[&str], run: Run) -> Entry {
    let all_p = plain(&format!("{text} {hint} {}", keys.join(" ")));
    Entry { kind, all_p, text_f: folded(&text), hint_f: folded(&hint), keys_f: keys.iter().filter(|k| !k.is_empty()).map(|k| folded(k)).collect(), text, hint, lead, run, alts: Vec::new() }
}

#[derive(Default)]
pub struct Data {
    /// The settings themselves are listed too (`read_settings`).
    set_read: bool,
    pub open: bool,
    seq: u32,
    _input: Option<Entity<InputState>>,
    _typed: Option<Subscription>,
    entries: Rc<Vec<Entry>>,
    /// The entries the app has of itself (people found on Roblox are added after them), and the words people were last
    /// asked for.
    base: Rc<Vec<Entry>>,
    people_for: String,
    /// The entries listed now (best first, by kind when several kinds match), how many more matched, whether several
    /// kinds are listed (each under its heading), the highlighted row, and where the mouse was last.
    rows: Rc<Vec<usize>>,
    more: usize,
    mixed: bool,
    index: usize,
    pointer: Option<Point<Pixels>>,
    scroll: ScrollHandle,
}

// ───────────────────────── matching ─────────────────────────

const WORD: [char; 11] = [' ', '@', '_', '-', '.', '·', '(', '/', ':', '[', ']'];

fn word_start(s: &[char], j: usize) -> bool {
    j == 0 || WORD.contains(&s[j - 1]) || s[j - 1].is_whitespace()
}

fn find(s: &[char], q: &[char]) -> Option<usize> {
    if q.is_empty() || q.len() > s.len() {
        return None;
    }
    (0..=s.len() - q.len()).find(|&i| s[i..i + q.len()] == *q)
}

/// Match quality, both folded: the text's start beats a word's start, then a word's middle, then every word somewhere,
/// then the letters in order (fewer gaps first). -1 for no match.
fn score(q: &str, qc: &[char], s: &str) -> i32 {
    if s.is_empty() {
        return -1;
    }
    let sc: Vec<char> = s.chars().collect();
    if let Some(at) = find(&sc, qc) {
        if at == 0 {
            return 1000 - sc.len().min(200) as i32;
        }
        return if word_start(&sc, at) { 800 } else { 600 } - at.min(100) as i32;
    }
    let words: Vec<&str> = q.split_whitespace().collect();
    if words.len() > 1 && words.iter().all(|w| s.contains(w)) {
        return 500;
    }
    // Letters in order, the first one starting a word: "clall" finds "Close all", "anti" doesn't find "sang tieng".
    let letters: Vec<char> = qc.iter().copied().filter(|c| !c.is_whitespace()).collect();
    let Some(&l0) = letters.first() else { return -1 };
    let next = |from: usize, ch: char| sc.get(from..).and_then(|rest| rest.iter().position(|&c| c == ch)).map(|p| p + from);
    let mut first = next(0, l0);
    while let Some(f) = first {
        if word_start(&sc, f) {
            break;
        }
        first = next(f + 1, l0);
    }
    let Some(first) = first else { return -1 };
    let (mut score, mut from, mut last) = (306i32, first + 1, first);
    for &ch in &letters[1..] {
        let Some(j) = next(from, ch) else { return -1 };
        if j != last + 1 {
            score -= 5 + (j - from).min(15) as i32;
        }
        if word_start(&sc, j) {
            score += 6;
        }
        last = j;
        from = j + 1;
    }
    score.max(1)
}

/// The entries for a query, best first (ties keep the registry's order); the text counts most, the other words only
/// when they match well. With several kinds, grouped (the group with the best match first, the best first within each).
fn requery(p: &mut Data, query: &str) {
    let q = folded(query.trim());
    let (ranked, more): (Vec<usize>, usize) = if q.is_empty() {
        ((0..p.entries.len().min(MAX)).collect(), p.entries.len().saturating_sub(MAX))
    } else {
        let qc: Vec<char> = q.chars().collect();
        // Word by word, wherever each stands ("anti afk", "tắt tiếng"); after the closer matches, and last without the
        // words said around it ("đổi ngôn ngữ").
        let words = search_words(&q);
        let loose = looser(&words);
        let by_words = |e: &Entry| {
            if words.len() > 1 && has_words(&words, &e.all_p) {
                return if has_words(&words, &plain(&e.text)) { 500 } else { 340 };
            }
            match &loose {
                Some(w) if has_words(w, &e.all_p) => if has_words(w, &plain(&e.text)) { 330 } else { 60 },
                _ => -1,
            }
        };
        let mut hits: Vec<(i32, usize)> = p
            .entries
            .iter()
            .enumerate()
            .map(|(i, e)| {
                let by_text = score(&q, &qc, &e.text_f);
                let by_other = std::iter::once(&e.hint_f)
                    .chain(e.keys_f.iter())
                    .map(|k| {
                        let s = score(&q, &qc, k);
                        if s >= 500 { s - 300 } else { -1 }
                    })
                    .max()
                    .unwrap_or(-1);
                (by_text.max(by_other).max(by_words(e)), i)
            })
            .filter(|(s, _)| *s > 0)
            .collect();
        // (People on Roblox after everything of the app's own, however well their names match: anyone can be called "afk".)
        let person = |i: usize| p.entries[i].kind == Kind::Person;
        hits.sort_by(|a, b| person(a.1).cmp(&person(b.1)).then(b.0.cmp(&a.0)).then(a.1.cmp(&b.1)));
        let more = hits.len().saturating_sub(MAX);
        (hits.into_iter().take(MAX).map(|(_, i)| i).collect(), more)
    };
    let mut kinds: Vec<Kind> = Vec::new();
    for &i in &ranked {
        if !kinds.contains(&p.entries[i].kind) {
            kinds.push(p.entries[i].kind);
        }
    }
    p.mixed = kinds.len() > 1;
    let rows: Vec<usize> = if p.mixed { kinds.iter().flat_map(|k| ranked.iter().copied().filter(|&i| p.entries[i].kind == *k)).collect() } else { ranked };
    p.rows = Rc::new(rows);
    p.more = more;
    p.index = 0;
    p.scroll.set_offset(point(px(0.), px(0.)));
}

/// The list's child that holds a row (the headings are children too).
fn child_of(p: &Data, index: usize) -> usize {
    if !p.mixed {
        return index;
    }
    let mut heads = 0;
    let mut was = None;
    for &i in p.rows.iter().take(index + 1) {
        let k = p.entries[i].kind;
        if was != Some(k) {
            heads += 1;
            was = Some(k);
        }
    }
    index + heads
}

// ───────────────────────── the entries ─────────────────────────

fn build(r: &Root, cx: &App) -> Vec<Entry> {
    use crate::pages::accounts::{is_local, label};
    let accounts = r.accounts();
    let st = r.state.set();
    let robloxes = r.metrics(cx).roblox_count as i64;
    let live_macros = r.state.macro_runs.iter().any(|m| m.live()) || r.state.macro_recording.is_some();
    let a = |icon: &'static str, key: &str, keys: &[&str], run: Run| entry(Kind::Action, Lead::Icon(icon), r.tr(key), String::new(), keys, run);
    // The app's own actions, as its menus and buttons have them; "off" ones (nothing to act on) aren't offered.
    let mut out = vec![a("userGo", "jp.button", &["follow", "player", "username", "server"], Run::Join), a("userPlus", "acc.add", &["sign in", "login", "cookie"], Run::Add)];
    if accounts.is_empty() {
        out.swap(0, 1);
    }
    if !accounts.is_empty() && !r.state.checking {
        out.push(a("shieldCheck", "m.checkAll", &[], Run::CheckAll));
    }
    out.push(a("refresh", "acc.refreshTip", &["presence", "status"], Run::Refresh));
    out.push(a("screens", "m.arrange", &["tile", "windows"], Run::Arrange));
    if accounts.iter().any(is_local) || robloxes > 0 {
        out.push(a("power", "m.closeAll", &["quit", "exit"], Run::CloseAll));
    }
    out.push(a("monitor", if r.state.mini_open { "sys.miniHide" } else { "sys.mini" }, &[], Run::Send(Cmd::ToggleMini)));
    if !accounts.is_empty() {
        out.push(a("check", "m.selectAll", &[], Run::SelectAll));
    }
    if accounts.len() >= 2 {
        out.push(a("sort", "m.launchOrder", &[], Run::Order));
    }
    out.push(a("layers", "ps.save", &[], Run::SavePreset));
    out.push(a("keyboard", "macro.newPal", &["macro", "record", "auto", "click", "ghi"], Run::NewMacro));
    if live_macros {
        out.push(a("stop", "macro.stopAllPal", &["macro", "Ctrl+Alt+0"], Run::StopMacros));
    }
    let has_folder = !r.state.backup.folder.as_deref().unwrap_or_default().is_empty();
    out.push(a("cloud", "bk.now", &["backup"], Run::Backup(has_folder)));
    out.push(a("download", "pal.checkUpdates", &[], Run::Updates));
    out.push(a("message", "fb.title", &["bug", "report", "idea", "feedback", "góp ý", "báo lỗi"], Run::Feedback));
    out.push(a("book", "help.title", &["help", "guide", "manual", "how", "hướng dẫn", "trợ giúp"], Run::Send(Cmd::OpenGuide)));
    out.push(a("star", "star.title", &["github", "star", "sao", "open source", "mã nguồn"], Run::Send(Cmd::OpenGitHub)));
    out.push(a("discord", "dc.title", &["discord", "community", "server", "chat", "cộng đồng", "hỏi đáp"], Run::Send(Cmd::OpenDiscord)));
    out.push(a("history", "pal.exportActivity", &["csv", "log"], Run::Export));
    // Each other language by its own name ("Español"), found by the word "language" in English and its own.
    for l in crate::lang::ALL.iter().filter(|l| l.code != r.i18n.lang) {
        out.push(entry(Kind::Action, Lead::Icon("languages"), l.name.to_string(), r.tr("set.language"), &["language", "ngôn ngữ", l.code, l.word], Run::Lang(l.code)));
    }
    out.push(a("lock", "side.lock", &["password"], Run::Lock));

    // The places, as the rail has them (Automation's two parts each its own), and Statistics' Activity.
    let t = |icon: &'static str, key: &str, keys: &[&str], run: Run| entry(Kind::Tab, Lead::Icon(icon), r.tr(key), String::new(), keys, run);
    let games_word = r.tr("nav.news");
    out.extend([
        t("home", "nav.home", &[], Run::Go(Page::Home)),
        t("users", "nav.accounts", &[], Run::Go(Page::Accounts)),
        t("layers", "nav.presets", &[], Run::Auto(pages::auto::Tab::Presets)),
        t("roblox", Page::Games.label_key(), &[games_word.as_str()], Run::Go(Page::Games)),
        t("keyboard", "nav.macros", &[], Run::Auto(pages::auto::Tab::Macros)),
        t("clock", "nav.stats", &[], Run::Go(Page::Stats)),
        t("trendUp", "nav.farm", &["gems", "farm", "stats"], Run::Go(Page::Farm)),
        t("search", "nav.find", &["items", "find", "bag", "inventory", "pets"], Run::Go(Page::Find)),
        t("sliders", "nav.settings", &[], Run::Go(Page::Settings)),
        t("history", "alog.title", &["log, history, events, nhật ký, lịch sử, vì sao văng, bị kick, bị đóng, why closed, kicked, disconnect"], Run::Stats(pages::stats::Tab::Activity)),
        t("code", "con.title", &["console, log, error.log, lỗi, file lỗi, nhật ký, văng, kick, crash, error, bug"], Run::Stats(pages::stats::Tab::Console)),
        t("globe", "nw.tab", &["network, mạng, ping, lag, wifi, internet, speed, tốc độ mạng"], Run::Stats(pages::stats::Tab::Network)),
    ]);

    // The presets that have accounts to open.
    for p in &st.presets {
        let n = pages::preset_menu::accounts_of(r, p);
        if n == 0 {
            continue;
        }
        let server = p.server.as_str();
        let place = p.place_input.as_str();
        let what = if server == "follow" {
            r.i18n.tv("ps.following", &[("name", &p.follow_player)])
        } else {
            Some(p.game_name.as_str()).filter(|g| !g.is_empty()).or(Some(place).filter(|g| !g.is_empty())).map_or_else(|| r.tr("ps.noGame"), str::to_string)
        };
        let mut hint = vec![what, pages::preset_menu::acc_count(r, n)];
        if !matches!(server, "any" | "follow" | "") && !place.is_empty() {
            hint.push(r.tr(&format!("ps.srv.{server}")));
        }
        if let Some(t) = pages::auto::scheduled(p).then(|| pages::auto::next_text(r, p)).flatten() {
            hint.push(t);
        }
        out.push(entry(Kind::Preset, Lead::Icon("layers"), p.name.clone(), hint.join(", "), &[&p.game_name], Run::Preset(p.id.clone())));
    }

    // Each macro's panel: Show it (or Hide it, when it is up).
    let shown: Vec<&str> = r.state.panels_shown.iter().map(String::as_str).collect();
    for m in &st.macros {
        let (id, name) = (m.id.as_str(), m.name.as_str());
        let up = shown.contains(&id);
        let text = r.i18n.tv(if up { "macro.panelHidePal" } else { "macro.panelShowPal" }, &[("name", name)]);
        out.push(entry(Kind::Panel, Lead::Icon("screens"), text, String::new(), &[name, "macro", "panel", "bảng"], Run::Panel(id.to_string(), up)));
    }

    // The pinned games, then the recent ones (each once).
    let mut seen = std::collections::HashSet::new();
    for (list, hint) in [(&st.pinned_games, "pal.pinned"), (&st.recent_games, "pal.recent")] {
        for g in list {
            let place = g.place_id;
            if place <= 0 || !seen.insert(place) {
                continue;
            }
            let pic = g.icon_url.clone().unwrap_or_default();
            let lead = if pic.is_empty() { Lead::Icon("gamepad") } else { Lead::Pic(pic) };
            out.push(entry(Kind::Game, lead, crate::pages::home::clean(&g.name), r.tr(hint), &[&place.to_string()], Run::Game(place)));
        }
    }

    // The accounts: found by their real names too while names are hidden, as the search box does. Play for one not
    // open here; one open here is closed, or its hidden window shown.
    for acc in accounts {
        let id = acc.id.as_str().to_string();
        let name = label(acc);
        let user = acc.username.as_str();
        let hint: Vec<String> = [if !user.is_empty() && user != name { format!("@{user}") } else { String::new() }, acc.group.as_str().to_string()].into_iter().filter(|x| !x.is_empty()).collect();
        let real = acc.real.as_deref();
        let uid = Some(acc.user_id as i64).filter(|u| *u > 0).map(|u| u.to_string()).unwrap_or_default();
        let keys = [real.map_or("", |n| n.label.as_str()), real.map_or("", |n| n.username.as_str()), real.map_or("", |n| n.display_name.as_str()), user, acc.display_name.as_str(), acc.group.as_str(), uid.as_str()];
        let mut e = entry(Kind::Account, Lead::Face(acc.clone()), name, hint.join(", "), &keys, Run::Reveal(id.clone()));
        let first = if acc.session.as_ref().map(|x| &x.hidden).copied() == Some(true) {
            (r.tr("m.showWindow"), Run::ShowWindow(id.clone()))
        } else if is_local(acc) || acc.state.as_str() == "launching" {
            (r.tr("m.close"), Run::Close(id.clone()))
        } else {
            (r.tr("m.play"), Run::Play(id.clone()))
        };
        e.alts = vec![first, (r.tr("pal.edit"), Run::Edit(id))];
        out.push(e);
    }

    // Settings' parts.
    for part in Part::ALL {
        out.push(entry(Kind::Setting, Lead::Icon(part.icon()), r.tr(part.title()), String::new(), &[], Run::Settings(part)));
    }
    out
}

// ───────────────────────── running ─────────────────────────

/// An account brought into view on Accounts: a filter, a group or a search that hides it is put aside, and the search
/// then names it (the cards don't scroll to one by themselves here).
fn reveal(r: &mut Root, id: &str, window: &mut Window, cx: &mut Context<Root>) {
    crate::pages::accounts::reveal(r, id, window, cx);
}

fn perform(r: &mut Root, run: Run, window: &mut Window, cx: &mut Context<Root>) {
    match run {
        Run::Join => {
            let ids: Vec<String> = r.accounts().iter().map(|a| a.id.as_str().to_string()).filter(|id| r.selected.contains(id)).collect();
            if ids.is_empty() {
                r.toast = Some((r.tr("t.selectFirst"), "warn".into()));
                r.go(Page::Accounts);
                cx.notify();
                return;
            }
            pages::join::open(r, ids, window, cx);
        }
        Run::Add => r.add_account(cx),
        // How many are signed in, how many need signing in again, how many couldn't be asked (app.js's checkAccounts).
        Run::CheckAll => r.ask_typed::<bk_base::reply::AccountsChecked>(Cmd::CheckAccounts { ids: vec![] }, cx, |r, v| {
            let (ok, bad, failed, refused) = (v.ok, v.bad, v.failed, v.refused);
            let mut text = r.i18n.tn(if failed > 0 { "t.checkedFail" } else { "t.checked" }, bad, &[("ok", &ok.to_string()), ("bad", &bad.to_string()), ("f", &failed.to_string())]);
            if refused > 0 {
                let key = if v.moderated == refused { "t.checkedModerated" } else { "t.checkedRefused" };
                text = format!("{text} {}", r.i18n.tn(key, refused, &[("n", &refused.to_string())]));
            }
            r.toast = Some((text, if bad > 0 || refused > 0 { "warn" } else { "ok" }.into()));
        }),
        // Done shows on the cards themselves; only a click that did nothing is said.
        Run::Refresh => r.ask_typed::<Option<bk_base::reply::PresenceSkipped>>(Cmd::RefreshPresence, cx, |r, v| {
            if v.is_some_and(|x| x.skipped) {
                r.toast = Some((r.tr("t.refreshBusy"), "info".into()));
            }
        }),
        Run::Arrange => pages::snap::arrange_main(r, cx),
        Run::CloseAll => r.close_all(false, window, cx),
        Run::Send(cmd) => r.send(cmd),
        Run::SelectAll => {
            r.go(Page::Accounts);
            pages::accounts::key(r, pages::accounts::Key::All, window, cx);
        }
        Run::Order => pages::accounts::open_order(r, window, cx),
        Run::SavePreset => pages::preset_menu::save_as(r, window, cx),
        Run::NewMacro => {
            r.auto.tab = pages::auto::Tab::Macros;
            r.auto.confirm = None;
            r.go(Page::Auto);
            pages::macro_form::open(r, None, window, cx);
        }
        Run::StopMacros => r.ask_typed::<()>(Cmd::StopMacros { account_id: String::new(), trial: false, id: String::new() }, cx, |r, _| r.toast = Some((r.tr("macro.stoppedAll"), "ok".into()))),
        Run::Backup(true) => r.ask_typed::<()>(Cmd::BackupNow, cx, |r, _| r.toast = Some((r.tr("bk.done"), "ok".into()))),
        Run::Backup(false) => perform(r, Run::Settings(Part::Security), window, cx),
        Run::Updates => {
            perform(r, Run::Settings(Part::Updates), window, cx);
            r.ask_typed::<()>(Cmd::CheckUpdates, cx, |_, _| {});
        }
        Run::Feedback => pages::extras::open_feedback(r, window, cx),
        // (The list may not be loaded yet: the app knows the events.)
        Run::Export => {
            r.stats.tab = pages::stats::Tab::Activity;
            r.go(Page::Stats);
            pages::stats::export(r, cx);
        }
        Run::Lang(l) => r.send(Cmd::SetLanguage { language: l.to_string() }),
        Run::Lock => r.lock_app(window, cx),
        Run::Go(p) => r.go(p),
        Run::Auto(tab) => {
            r.auto.tab = tab;
            r.go(Page::Auto);
        }
        Run::Stats(tab) => {
            r.stats.tab = tab;
            r.go(Page::Stats);
        }
        Run::Panel(id, up) => r.send(if up { Cmd::HidePanel { id } } else { Cmd::ShowPanel { id } }),
        Run::Preset(id) => r.launch(Cmd::RunPreset { force: false, id: id.to_string(), ids: Vec::new() }, false, cx),
        // A game put in the bar's game box (no server), as the recent games do.
        Run::Person(user) => crate::pages::profile::open_person(r, user, cx),
        Run::Game(place) => {
            r.go(Page::Accounts);
            pages::accounts::clear_job(window, cx);
            r.place.update(cx, |st, cx| st.set_value(format!("https://www.roblox.com/games/{place}"), window, cx));
            r.resolve_place(cx);
        }
        Run::Reveal(id) => reveal(r, &id, window, cx),
        Run::ShowWindow(id) => r.send(Cmd::ShowWindows { ids: vec![id.to_string()] }),
        Run::Close(id) => r.ask_typed::<i64>(Cmd::CloseAccounts { force: false, ids: vec![id.to_string()] }, cx, |r, n| {
            r.toast = Some(if n > 0 { (r.i18n.tn("t.closing", n, &[("n", &n.to_string())]), "ok".into()) } else { (r.tr("t.noneRunning"), "info".into()) });
        }),
        Run::Play(id) => {
            reveal(r, &id, window, cx);
            r.play(&[id], cx);
        }
        Run::Edit(id) => pages::account_form::open(r, Some(id), window, cx),
        Run::Settings(part) => {
            r.settings.part = part;
            r.set_q.update(cx, |st, cx| st.set_value("", window, cx));
            r.go(Page::Settings);
        }
        Run::Setting(part, name) => pages::settings::show_row(r, part, &name, window, cx),
    }
    cx.notify();
}

/// The highlighted entry (or its other action `alt`) run: first the palette closes, then the entry may open a dialog of
/// its own.
fn run_at(this: &WeakEntity<Root>, row: Option<usize>, alt: Option<usize>, window: &mut Window, cx: &mut App) {
    let Some(root) = this.upgrade() else { return };
    let p = &root.read(cx).palette;
    let Some(&i) = p.rows.get(row.unwrap_or(p.index)) else { return };
    let e = &p.entries[i];
    let run = match alt {
        Some(k) => match e.alts.get(k) {
            Some((_, run)) => run.clone(),
            None => return,
        },
        None => e.run.clone(),
    };
    window.close_dialog(cx);
    let _ = this.update(cx, |r, cx| {
        r.palette.open = false;
        perform(r, run, window, cx);
    });
}

fn step(r: &mut Root, by: i32, page: bool) {
    let p = &mut r.palette;
    let n = p.rows.len() as i32;
    if n == 0 {
        return;
    }
    let at = p.index as i32 + by;
    p.index = if page { at.clamp(0, n - 1) } else { at.rem_euclid(n) } as usize;
    let child = child_of(p, p.index);
    p.scroll.scroll_to_item(child);
}

// ───────────────────────── the box ─────────────────────────

/// Opens it (Ctrl+K). Not over another dialog, and not while locked.
/// People on Roblox by the words typed (three letters or more), asked once the typing rests (0.4 s): listed under the
/// app's own entries, each opening its profile. Words typed since have the say.
fn ask_people(r: &mut Root, q: String, cx: &mut Context<Root>) {
    if q.chars().count() < 3 || q == r.palette.people_for {
        if q.chars().count() < 3 && r.palette.entries.len() != r.palette.base.len() {
            r.palette.entries = r.palette.base.clone();
            r.palette.people_for.clear();
            requery(&mut r.palette, &q);
        }
        return;
    }
    let seq = r.palette.seq;
    cx.spawn(async move |this, cx| {
        cx.background_executor().timer(std::time::Duration::from_millis(400)).await;
        let still = |r: &Root, cx: &App| r.palette.open && r.palette.seq == seq && r.palette._input.as_ref().is_some_and(|i| i.read(cx).value().trim() == q);
        if !this.update(cx, |r, cx| still(r, cx)).unwrap_or(false) {
            return;
        }
        let words = q.clone();
        let Ok(Ok(found)) = bk_base::roblox::run(move || bk_base::roblox::search_people(&words)).await else { return };
        let _ = this.update(cx, |r, cx| {
            if !still(r, cx) {
                return;
            }
            let hint_of = |p: &bk_base::roblox::Person| format!("@{}", p.name);
            let mut all: Vec<Entry> = Vec::new();
            let base = r.palette.base.clone();
            for e in base.iter() {
                all.push(e.clone());
            }
            for p in &found {
                let lead = if p.face.is_empty() { Lead::Icon("user") } else { Lead::Pic(p.face.clone()) };
                let text = if p.display.is_empty() { p.name.clone() } else { p.display.clone() };
                all.push(entry(Kind::Person, lead, text, hint_of(p), &[&p.name, &q], Run::Person(p.id)));
            }
            r.palette.entries = Rc::new(all);
            r.palette.people_for = q.clone();
            let keep = r.palette.index;
            requery(&mut r.palette, &q);
            r.palette.index = keep.min(r.palette.rows.len().saturating_sub(1));
            cx.notify();
        });
    })
    .detach();
}

pub fn open(r: &mut Root, window: &mut Window, cx: &mut Context<Root>) {
    // Ctrl+K again closes it (app.js).
    if r.palette.open {
        window.close_dialog(cx);
        r.palette.open = false;
        cx.notify();
        return;
    }
    if r.locked() || super::first::up(r) || !r.has_state() || window.has_active_dialog(cx) {
        return;
    }
    let hint = r.tr("pal.placeholder");
    let input = cx.new(|cx| InputState::new(window, cx).placeholder(hint));
    let typed = cx.subscribe(&input, |r: &mut Root, e, ev: &InputEvent, cx| {
        if matches!(ev, InputEvent::Change) {
            let q = e.read(cx).value().to_string();
            read_settings(r, cx);
            requery(&mut r.palette, &q);
            ask_people(r, q.trim().to_string(), cx);
            cx.notify();
        }
    });
    let seq = r.palette.seq.wrapping_add(1);
    let entries = Rc::new(build(r, cx));
    r.palette = Data { open: true, seq, _input: Some(input.clone()), _typed: Some(typed), base: entries.clone(), entries, ..Default::default() };
    requery(&mut r.palette, "");
    // BLOXKEEP_SHOT_PAL="farm": a shot's palette with those words typed.
    #[cfg(feature = "shot")]
    if let Ok(q) = std::env::var("BLOXKEEP_SHOT_PAL") {
        // (set_value sends no Change, so the list is asked again here.)
        read_settings(r, cx);
        requery(&mut r.palette, &q);
        input.update(cx, |st, cx| st.set_value(q, window, cx));
    }
    let this = cx.weak_entity();
    // The box has the keyboard as the palette opens (given here, once; the box's draws leave it where it is).
    let keys = input.read(cx).focus_handle(cx);
    window.open_dialog(cx, move |dialog, window, cx| {
        let Some(root) = this.upgrade() else { return dialog };
        let top = window.viewport_size().height * 0.12;
        let r = root.read(cx);
        let p = &r.palette;
        let (entries, rows, mixed, more, index) = (p.entries.clone(), p.rows.clone(), p.mixed, p.more, p.index);
        let scroll = p.scroll.clone();
        let heads: Vec<String> = Kind::ALL.iter().map(|k| r.tr(k.heading())).collect();
        let query = input.read(cx).value().trim().to_string();
        let none = r.i18n.tv("pal.none", &[("q", &query)]);
        let more_text = r.i18n.tv("pal.more", &[("n", &more.to_string())]);
        let foot_words = [r.tr("pal.move"), r.tr("pal.open"), r.tr("pal.close")];

        let mut list: Vec<AnyElement> = Vec::new();
        let mut was: Option<Kind> = None;
        // Only the rows in sight, and some way past them, are made: the others keep their place. (Laying out the words
        // of all of them held the window as the box opened: every language's own name is in the list, each in its script.)
        let (seen_from, mut y) = (-f32::from(scroll.offset().y), 0.);
        for (at, &i) in rows.iter().enumerate() {
            let e = &entries[i];
            if mixed && was != Some(e.kind) {
                let k = Kind::ALL.iter().position(|k| *k == e.kind).unwrap_or(0);
                list.push(
                    div()
                        .px(px(12.))
                        .pt(px(if at == 0 { 6. } else { 16. }))
                        .pb(px(6.))
                        .flex()
                        .items_center()
                        .gap(px(8.))
                        .text_size(px(T_S))
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(glass_quiet())
                        .child(icon(e.kind.icon(), 13., glass_quiet()))
                        .child(heads[k].clone())
                        .into_any_element(),
                );
                y += 44.;
            }
            was = Some(e.kind);
            let (top, foot) = (y, y + ROW);
            y = foot + 2.;
            if (foot < seen_from - PAST || top > seen_from + LIST + PAST) && at.abs_diff(index) > 10 {
                list.push(div().flex_none().h(px(ROW)).into_any_element());
                continue;
            }
            // The highlighted row is the one solid yellow block in the list (1.1's "chosen" look).
            let on = at == index;
            let (ink, soft) = if on { (c(INK), ca(INK, 0.66)) } else { (c(TEXT), glass_quiet()) };
            let lead = match &e.lead {
                Lead::Face(a) => crate::pages::accounts::avatar(a, 36., RAISED, cx),
                Lead::Pic(url) => {
                    let pic = crate::images::pic_sq(url, 36., cx);
                    lead_box(on).map(|d| match pic {
                        Some(p) => d.child(img(p).size_full().object_fit(ObjectFit::Cover)),
                        None => d.child(icon("gamepad", 17., if on { c(INK) } else { c(DIM) })),
                    })
                }
                Lead::Icon(name) => lead_box(on).child(icon(name, 17., if on { c(INK) } else { c(TEXT_2) })),
            };
            let mut row = div()
                .id(("pal-row", at))
                .flex_none()
                .h(px(ROW))
                .px(px(10.))
                .py(px(8.))
                .flex()
                .items_center()
                .gap(px(14.))
                .rounded(px(R_M))
                .cursor_pointer()
                .when(on, |d| d.bg(c(FACE)))
                .child(lead)
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .flex()
                        .flex_col()
                        .gap(px(1.))
                        .child(div().truncate().text_size(px(T_L)).font_weight(FontWeight::SEMIBOLD).text_color(ink).child(e.text.clone()))
                        .when(!e.hint.is_empty(), |d| d.child(div().truncate().text_size(px(T_S)).text_color(soft).child(e.hint.clone()))),
                );
            // The highlighted account's other actions, with their keys; a plain row shows the Enter key.
            if on {
                for (k, (text, _)) in e.alts.iter().enumerate() {
                    let this = this.clone();
                    row = row.child(
                        div()
                            .id(("pal-alt", k))
                            .flex_none()
                            .h(px(H_M))
                            .px(px(10.))
                            .flex()
                            .items_center()
                            .gap(px(6.))
                            .rounded(px(R_S))
                            .bg(ca(INK, 0.1))
                            .hover(|d| d.bg(ca(INK, 0.18)))
                            .text_size(px(T_S))
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(c(INK))
                            .child(text.clone())
                            .child(div().text_size(px(T_XS)).font_weight(FontWeight::NORMAL).text_color(ca(INK, 0.6)).child(ALT_KEYS[k.min(1)]))
                            .on_click(move |_, w, cx| {
                                cx.stop_propagation();
                                run_at(&this, Some(at), Some(k), w, cx);
                            }),
                    );
                }
                if e.alts.is_empty() {
                    row = row.child(div().flex_none().pr(px(6.)).text_size(px(T_S)).font_weight(FontWeight::SEMIBOLD).text_color(ca(INK, 0.6)).child("Enter ↵"));
                }
            }
            let (moved, clicked) = (this.clone(), this.clone());
            row = row
                // Only a real move takes the highlight: rows scrolled under a resting pointer (the arrow keys) don't.
                .on_mouse_move(move |ev, _, cx| {
                    let _ = moved.update(cx, |r, cx| {
                        let p = &mut r.palette;
                        if p.pointer == Some(ev.position) {
                            return;
                        }
                        p.pointer = Some(ev.position);
                        if p.index != at {
                            p.index = at;
                            cx.notify();
                        }
                    });
                })
                .on_click(move |_, w, cx| run_at(&clicked, Some(at), None, w, cx));
            list.push(row.into_any_element());
        }
        if more > 0 {
            list.push(div().px(px(12.)).pt(px(10.)).pb(px(6.)).text_center().text_size(px(T_M)).text_color(glass_quiet()).child(more_text).into_any_element());
        }
        let body = if rows.is_empty() {
            div()
                .py(px(36.))
                .px(px(24.))
                .flex()
                .flex_col()
                .items_center()
                .gap(px(12.))
                .child(super::release_notes::tile("search", MUTED, 40.))
                .child(div().max_w_full().text_center().text_size(px(T_M)).line_height(px(20.)).text_color(glass_quiet()).child(none))
                .into_any_element()
        } else {
            div().id("pal-list").max_h(px(LIST)).overflow_y_scroll().track_scroll(&scroll).px(px(10.)).pb(px(8.)).flex().flex_col().gap(px(2.)).children(list).into_any_element()
        };
        // A key: a small flat block.
        let kbd = |t: &str| {
            div()
                .min_w(px(24.))
                .h(px(22.))
                .px(px(6.))
                .flex()
                .items_center()
                .justify_center()
                .rounded(px(R_XS))
                .bg(c(RAISED_2))
                .text_size(px(T_XS))
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(glass_quiet())
                .child(t.to_string())
        };
        let [w_move, w_open, w_close] = foot_words;
        let foot = div()
            .flex()
            .flex_wrap()
            .gap(px(20.))
            .px(px(18.))
            .pt(px(12.))
            .pb(px(14.))
            .border_t_1()
            .border_color(c(LINE))
            .text_size(px(T_S))
            .text_color(glass_quiet())
            .child(div().flex().items_center().gap(px(6.)).child(kbd("↑")).child(kbd("↓")).child(div().pl(px(2.)).child(w_move)))
            .child(div().flex().items_center().gap(px(6.)).child(kbd("Enter")).child(div().pl(px(2.)).child(w_open)))
            .child(div().flex().items_center().gap(px(6.)).child(kbd("Esc")).child(div().pl(px(2.)).child(w_close)));

        let moves = |by: i32, page: bool| {
            let this = this.clone();
            move |cx: &mut App| {
                let _ = this.update(cx, |r, cx| {
                    step(r, by, page);
                    cx.notify();
                });
            }
        };
        let (up, down, pgup, pgdn) = (moves(-1, false), moves(1, false), moves(-8, true), moves(8, true));
        let (enter, alt0, alt1) = (this.clone(), this.clone(), this.clone());
        let content = div()
            .key_context(CONTEXT)
            .on_action(move |_: &PalUp, _, cx| up(cx))
            .on_action(move |_: &PalDown, _, cx| down(cx))
            .on_action(move |_: &PalPageUp, _, cx| pgup(cx))
            .on_action(move |_: &PalPageDown, _, cx| pgdn(cx))
            .on_action(move |_: &PalEnter, w, cx| run_at(&enter, None, None, w, cx))
            .on_action(move |_: &PalAltEnter, w, cx| run_at(&alt0, None, Some(0), w, cx))
            .on_action(move |_: &PalShiftEnter, w, cx| run_at(&alt1, None, Some(1), w, cx))
            .on_action(|_: &PalTab, _, _| {})
            .relative()
            .w_full()
            .flex()
            .flex_col()
            .child(Glassy { over: true, ..Glassy::panel(R_HERO) }.ground())
            .child(div().p(px(14.)).border_b_1().border_color(c(LINE)).child(field(&input, Some("search")).h(px(H_XL)).px(px(16.)).text_size(px(T_SEC)).rounded(px(R_M))))
            .child(div().pt(px(6.)).child(body))
            .child(foot);
        let closed = this.clone();
        dialog
            .close_button(false)
            .p_0()
            .gap_0()
            .w(px(680.))
            .bg(ca(WHITE, 0.))
            .border_color(ca(WHITE, 0.))
            .shadow_none()
            .margin_top(top)
            .entrance(DialogEntrance::FadeSlide)
            // (Esc, or a click beside it.)
            .on_close(move |_, _, cx| {
                let _ = closed.update(cx, |r, cx| {
                    if r.palette.seq == seq {
                        r.palette.open = false;
                    }
                    // (Drawn again at once: the windows' pictures come back as soon as it is gone.)
                    cx.notify();
                });
            })
            .child(content)
    });
    window.focus(&keys, cx);
    cx.notify();
    // What Settings' parts are found by is read once the box stands, so that it opens at once (or with the first letter
    // typed, if that comes sooner).
    cx.spawn(async move |this, cx| {
        cx.background_executor().timer(std::time::Duration::from_millis(500)).await;
        let _ = this.update(cx, |r, cx| {
            // (Nothing is typed yet, or they would have been read: the list goes on where it is.)
            if r.palette.open && r.palette.seq == seq && read_settings(r, cx) {
                let p = &mut r.palette;
                let (index, at) = (p.index, p.scroll.offset());
                requery(p, "");
                p.index = index;
                p.scroll.set_offset(at);
                cx.notify();
            }
        });
    })
    .detach();
}

/// Settings' parts found by their groups' words, and each setting in them listed, which it goes to: read once for each
/// opening. The entries there already keep their places. False: they were read before.
fn read_settings(r: &mut Root, cx: &mut Context<Root>) -> bool {
    if std::mem::replace(&mut r.palette.set_read, true) {
        return false;
    }
    let all = crate::pages::settings::part_words(r, cx);
    let mut out: Vec<Entry> = r.palette.base.iter().cloned().collect();
    for (part, words) in &all {
        // (What has a name is listed by itself below: here only the groups'.)
        let keys: Vec<&str> = words.iter().filter(|(name, _)| name.is_empty()).map(|(_, w)| w.as_str()).collect();
        if let Some(e) = out.iter_mut().find(|e| matches!(e.run, Run::Settings(p) if p == *part)) {
            *e = entry(Kind::Setting, e.lead.clone(), e.text.clone(), String::new(), &keys, Run::Settings(*part));
        }
        let mut seen = std::collections::HashSet::new();
        for (name, also) in words.iter().filter(|(name, _)| !name.is_empty() && seen.insert(name.as_str())) {
            out.push(entry(Kind::Setting, Lead::Icon(part.icon()), name.clone(), r.tr(part.title()), &[also], Run::Setting(*part, name.clone())));
        }
    }
    r.palette.base = Rc::new(out);
    r.palette.entries = r.palette.base.clone();
    true
}

/// The square an icon or a game's picture sits in.
fn lead_box(on: bool) -> Div {
    div().size(px(36.)).flex_none().flex().items_center().justify_center().rounded(px(R_S)).overflow_hidden().bg(if on { ca(INK, 0.12) } else { c(RAISED_2) })
}
