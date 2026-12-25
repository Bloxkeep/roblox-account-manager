// Settings: its parts listed on the left, the one picked on the right (the old Settings tab, ui/src/settings/*.tsx).
// Built so far: Launching (Multi-Roblox, windows, how they open and are laid out, what opens Roblox, the wait), Staying in
// game (auto-rejoin for every account, Anti-AFK, leaving crowded servers, the daily sign-in check, RAM and cores),
// Notifications (Windows', each kind, the phone, questions answered "Don't ask again"), Appearance (the web page's themes,
// language, hidden names: appearance.rs), Security (locking by itself, the vault picker), Backup &
// data, and Bloxkeep (updates, the app, help, privacy); Roblox (its version, updating it, the Multi-Roblox check, and
// the settings Bloxkeep gives it, in Staying in game) and Discord are in roblox.rs and discord.rs. Lists of choices are
// chips, never a select; a question the old page asked in a box (Multi-Roblox's risk, Restore) is asked in
// place under its row. Every value is the app's: a change is sent (setSettings and the others) and shows once the app's
// next state comes.
use bk_base::cmd::{Cmd, SettingsPatch};
use std::collections::HashSet;

use gpui_kit::component::WindowExt as _;
use gpui_kit::{prelude::*, *};
use serde_json::json;

use crate::{kit::*, shell::Root, theme::*};

pub mod appearance;
mod discord;
mod roblox;
pub(crate) use roblox::{level_now, level_settings, move_old_afk_farming};
pub(crate) use roblox::FPS_MAX;
/// A custom theme's code, for the checks.
#[cfg(feature = "core")]
pub(crate) mod theme_code {
    pub(crate) use super::appearance::{code_of, look_of};
}

/// Settings › Discord's text boxes, made the first time it is shown (shots open it straight away).
pub fn ensure_discord(r: &mut Root, window: &mut Window, cx: &mut Context<Root>) {
    if r.settings.dc.is_none() {
        discord::opened(r, window, cx);
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Default, Debug)]
pub enum Part {
    #[default]
    Launch,
    Perf,
    Roblox,
    Notify,
    Discord,
    Appearance,
    /// Security and the backups (the vault, its password, locking, copies of it, its files).
    Security,
    Updates,
}

impl Part {
    pub const ALL: [Part; 8] = [Part::Launch, Part::Perf, Part::Roblox, Part::Notify, Part::Discord, Part::Appearance, Part::Security, Part::Updates];
    pub fn key(self) -> &'static str {
        match self {
            Part::Launch => "launch",
            Part::Roblox => "roblox",
            Part::Perf => "perf",
            Part::Notify => "notify",
            Part::Discord => "discord",
            Part::Appearance => "appearance",
            Part::Security => "security",
            Part::Updates => "updates",
        }
    }
    pub fn icon(self) -> &'static str {
        match self {
            Part::Launch => "play",
            Part::Roblox => "gamepad",
            Part::Perf => "gauge",
            Part::Notify => "bell",
            Part::Discord => "discord",
            Part::Appearance => "palette",
            Part::Security => "lock",
            Part::Updates => "download",
        }
    }
    pub fn title(self) -> &'static str {
        match self {
            Part::Launch => "set.launch",
            Part::Roblox => "set.p.roblox",
            Part::Perf => "set.perf",
            Part::Notify => "set.notifications",
            // A name, the same in every language (no words for it).
            Part::Discord => "Discord",
            Part::Appearance => "set.appearance",
            Part::Security => "set.p.security",
            Part::Updates => "set.p.updates",
        }
    }
    /// A part by its key (a shot opens Settings on it: BLOXKEEP_SHOT_SET).
    #[cfg(feature = "shot")]
    pub fn from_key(k: &str) -> Option<Part> {
        Part::ALL.into_iter().find(|p| p.key() == k)
    }
    /// The one line under a part's name: what it controls.
    fn about(self) -> String {
        format!("set.about.{}", self.key())
    }
    /// The nav's groups: playing (Roblox and how it runs), what Bloxkeep tells you, and Bloxkeep itself; each group
    /// starts at its first part.
    fn group_key(self) -> Option<&'static str> {
        match self {
            Part::Launch => Some("set.nav.play"),
            Part::Notify => Some("set.nav.alerts"),
            Part::Appearance => Some("set.nav.app"),
            _ => None,
        }
    }
}

#[derive(Default)]
pub struct Data {
    pub part: Part,
    /// The master password's form: what it says under the boxes (a problem in red, or the new one's strength), and
    /// whether the app is being asked.
    pub pw_msg: Option<(String, bool)>,
    pub pw_busy: bool,
    /// A question asked in place: "multi" (Multi-Roblox's risk), "restore" (put a backup back), "rbx-update" and
    /// "rbx-reopen" (Roblox windows are open), "dc-remove" (the Discord link).
    pub asking: Option<&'static str>,
    /// Multi-Roblox's question: don't ask again.
    pub no_ask: bool,
    pub scroll: ScrollHandle,
    /// Roblox settings: Custom shown though the settings match a mode; the accounts ticked while choosing them.
    pub rc_custom: bool,
    pub rc_pick: Option<HashSet<String>>,
    /// The main accounts ticked while choosing them (Staying in game's Main account).
    pub main_pick: Option<HashSet<String>>,
    /// Discord: its text boxes; the link shown (with the masked hint it was shown for, so a new link hides it); the
    /// paste box open (true: sending turns on once saved) and what it said was wrong; the summary's parts or accounts
    /// being ticked; a ping waiting for its ID (kind, user|role); the parts under More open; the preview's message
    /// (the status board, else an alert); every alert kind being turned on or off.
    pub dc: Option<discord::Boxes>,
    pub dc_shown: Option<(String, String)>,
    pub dc_link: Option<bool>,
    pub dc_link_err: Option<String>,
    pub dc_pick: Option<(&'static str, HashSet<String>)>,
    pub dc_ping: Option<(String, String)>,
    /// The last ID said to be wrong.
    pub dc_bad_id: String,
    /// Discord: the buttons whose command is on its way (Send test, Send summary, Show, New code, Save): pressed again
    /// they do nothing until it answers. Which Show the link is shown for: the half-minute of an earlier Show mustn't
    /// hide a later one early. The remote code's minutes are being counted down (the page drawn again every 15 s).
    pub dc_busy: HashSet<&'static str>,
    pub dc_shown_for: u64,
    pub dc_ticking: std::cell::Cell<bool>,
    /// Anti-AFK's key list open under its row (Other key).
    pub afk_keys: bool,
    /// The rows that hold others (`fold`) opened.
    pub open: HashSet<&'static str>,
    pub dc_alerts_want: Option<bool>,
    /// Discord's tab: "summary", "alerts", "messages", "control".
    pub dc_tab: &'static str,
    /// The menu open (its key), and the one a click outside just closed (its own button mustn't open it again).
    pub menu: Option<&'static str>,
    /// The choice whose menu was open last: still built, so it can close as it opened (kit::pop).
    pub menu_was: Option<&'static str>,
    menu_above: Option<&'static str>,
    pub menu_closed: Option<(&'static str, std::time::Instant)>,
    /// Appearance: the theme groups, Custom's colours and boxes (appearance.rs).
    pub look: appearance::Look,
    /// Settings was the page shown when Root's data last changed (`settle` notices it being left).
    pub here: bool,
    /// A row to bring into view and light up once (a What's new button's place, "settings:appearance:language"): its
    /// name, when it was asked, and whether the page has been scrolled to it yet.
    pub spot: Option<(String, std::time::Instant, std::rc::Rc<std::cell::Cell<bool>>)>,
}

/// `el`, the row named `key`: when it is the row asked for (`Data::spot`), the page is scrolled to put it a little
/// under the view's top on the first frame it is laid out, and it lights up in the accent colour, fading over 1.6 s.
pub(crate) fn spotted(root: &Root, key: &str, el: AnyElement) -> AnyElement {
    match root.settings.spot.clone().filter(|s| s.0 == key && s.1.elapsed().as_secs_f32() < 3.) {
        Some((_, at, done)) => spot_light(key, at, done, root.settings.scroll.clone(), el),
        None => el,
    }
}

type Spot = (String, std::time::Instant, std::rc::Rc<std::cell::Cell<bool>>, ScrollHandle);

fn spot_light(key: &str, at: std::time::Instant, done: std::rc::Rc<std::cell::Cell<bool>>, scroll: ScrollHandle, el: AnyElement) -> AnyElement {
    let place = canvas(
        move |bounds, window, _| {
            if done.get() {
                return;
            }
            let view = scroll.bounds();
            // (The page not laid out yet: the next frame.)
            if view.size.height <= px(1.) {
                window.refresh();
                return;
            }
            let off = scroll.offset();
            let y = (off.y - (bounds.origin.y - view.origin.y - px(24.))).min(px(0.)).max(-scroll.max_offset().y);
            scroll.set_offset(point(off.x, y));
            done.set(true);
            window.refresh();
        },
        |_, _, _, _| {},
    )
    .absolute()
    .inset_0();
    let light = div().absolute().inset_0().bg(c(FACE)).with_animation(
        SharedString::from(format!("spot-{key}-{at:?}")),
        Animation::new(std::time::Duration::from_millis(1600)).with_easing(ease_out_quint()),
        |d, t| d.opacity(0.16 * (1. - t)),
    );
    div().relative().child(el).child(place).child(light).into_any_element()
}

fn st(root: &Root) -> &bk_base::state::SettingsDto {
    root.state.set()
}

/// Root's data changed (shell.rs `settle`): Settings being left, to another page or to the lock screen, is noticed
/// here.
pub fn settle(r: &mut Root, window: &mut Window, cx: &mut Context<Root>) {
    let here = r.page == crate::pages::Page::Settings && !r.locked();
    if r.settings.here && !here {
        on_leave(r, window, cx);
    }
    r.settings.here = here;
}

/// Settings left (app.js's setView): the master password's boxes and what was said under them are emptied
/// (SecurityPage's clearPassword), and a Discord link shown is masked again (hideDiscordLink).
pub fn on_leave(r: &mut Root, window: &mut Window, cx: &mut Context<Root>) {
    for e in [r.pw_cur.clone(), r.pw_new.clone(), r.pw_new2.clone()] {
        if !e.read(cx).value().is_empty() {
            e.update(cx, |s, cx| s.set_value("", window, cx));
        }
    }
    r.settings.pw_msg = None;
    r.settings.dc_shown = None;
}

/// A setting sent as it is (setSettings), the app's next state shows it.
fn set(r: &mut Root, v: SettingsPatch, cx: &mut Context<Root>) {
    r.ask_typed::<()>(Cmd::SetSettings(v), cx, |_, _| {});
}

// ───────────────────────── parts of a page ─────────────────────────

/// Rows in one card, under their section's head (kit::section_head) when it has one; a hairline between rows.
fn group(title: Option<String>, rows: Vec<AnyElement>) -> Div {
    settings_card(None, title, None, rows)
}

fn section(mark: &'static str, title: String, rows: Vec<AnyElement>) -> Div {
    settings_card(Some(mark), Some(title), None, rows)
}

/// The same with a quiet word at the head's right: what is chosen now.
fn section_now(mark: &'static str, title: String, now: String, rows: Vec<AnyElement>) -> Div {
    settings_card(Some(mark), Some(title), Some(now), rows)
}

/// The colour a subject's tile is drawn in, by its icon: one per kind of thing, never the accent (that is for what is
/// chosen and the page's main button). Where the theme's accent is of the same colour (green in Light), violet.
fn tone_of(mark: &str) -> u32 {
    let tone = match mark {
        "play" | "logIn" | "activity" | "shieldCheck" | "lock" | "key" | "download" => OK,
        "gauge" | "chip" | "bell" | "folder" => WARN,
        "sliders" | "code" | "search" => return TEXT_2,
        _ => ONLINE,
    };
    if !alike(c(tone), c(FACE)) {
        tone
    } else if light() {
        0x7446c4
    } else {
        0xb388ff
    }
}

/// Two colours a glance takes for the same: both orange, both green, both blue.
fn alike(a: Hsla, b: Hsla) -> bool {
    let family = |h: f32| match h {
        h if h < 0.03 => 0,
        h if h < 0.11 => 1,
        h if h < 0.2 => 2,
        h if h < 0.48 => 3,
        h if h < 0.7 => 4,
        h if h < 0.93 => 5,
        _ => 0,
    };
    b.s > 0.15 && (family(a.h) == family(b.h) || (a.h - b.h).abs() < 0.02)
}

/// What a folded row holds now, in quiet words at its right edge, so it needn't be opened to be read.
fn now_text(text: String) -> AnyElement {
    div().max_w(px(260.)).truncate().text_size(px(T_M)).text_color(c(MUTED)).font_features(tnum()).child(text).into_any_element()
}

fn settings_card(mark: Option<&'static str>, title: Option<String>, now: Option<String>, rows: Vec<AnyElement>) -> Div {
    // (While searched: its name is noted, for the search to find a part by the name of one of its groups.)
    if let Some(t) = &title {
        WORDS.with(|w| {
            if let Some(w) = w.borrow_mut().as_mut() {
                w.push((String::new(), with_en(t.clone(), &[t])));
            }
        });
        TITLES.with(|l| {
            if let Some(l) = l.borrow_mut().as_mut() {
                l.push(t.clone());
            }
        });
    }
    let mut rows = rows;
    if let Some(t) = title {
        let head = div().px(px(ROW_X)).py(px(12.)).min_h(px(54.)).flex().items_center().gap(px(12.))
            .when_some(mark, |d, name| d.child(crate::pages::release_notes::tile(name, tone_of(name), 30.)))
            .child(div().flex_1().min_w_0().text_size(px(T_SEC)).line_height(px(22.)).font_weight(FontWeight::SEMIBOLD).child(t))
            .children(now.map(now_text));
        rows.insert(0, head.into_any_element());
    }
    rows_card(rows)
}

/// A surface per settings group, with thin separators between its rows.
fn rows_card(rows: Vec<AnyElement>) -> Div {
    // (Glass with glass on the blocks only: its faint tint alone left the sharp picture under every row.)
    let mut card = crate::kit::block_of(R_L, crate::kit::block_ground()).w_full().flex_none().flex().flex_col();
    for (index, r) in rows.into_iter().enumerate() {
        card = card.child(div().when(index > 0, |d| d.border_t_1().border_color(c(LINE))).child(r));
    }
    card
}

thread_local! {
    /// While Settings is searched: the words (folded), whether the part being built matched by its name, and the rows
    /// that match, kept as they are (their switches still work) to be shown by part.
    static FIND: std::cell::RefCell<Option<(Vec<String>, bool, Vec<AnyElement>)>> = const { std::cell::RefCell::new(None) };
    /// While searched: the other words each text is found by (its English, `ALSO`), so "proxy" or "nền tối" finds its row.
    static EN: std::cell::RefCell<Option<std::rc::Rc<std::collections::HashMap<String, String>>>> = const { std::cell::RefCell::new(None) };
    /// That map, made once (the words don't change while the app runs): the search used to make it again every frame.
    static EN_MADE: std::cell::RefCell<Option<(&'static str, std::rc::Rc<std::collections::HashMap<String, String>>)>> = const { std::cell::RefCell::new(None) };
    /// While searched: the names of the groups the part being built has.
    static TITLES: std::cell::RefCell<Option<Vec<String>>> = const { std::cell::RefCell::new(None) };
    /// While the palette reads the parts: every row's name and words, and the groups' (without a name), of the part being
    /// built.
    static WORDS: std::cell::RefCell<Option<Vec<(String, String)>>> = const { std::cell::RefCell::new(None) };
    /// While a part is built with a row to bring into view: that row (`Data::spot`).
    static SPOT: std::cell::RefCell<Option<Spot>> = const { std::cell::RefCell::new(None) };
}

/// What people call a setting besides its name, in Vietnamese and English (the languages the other words are in too).
const ALSO: [(&str, &str); 50] = [
    ("set.language", "tiếng việt, tiếng anh, english, vietnamese, translate, dịch"),
    ("set.theme", "nền tối, nền sáng, giao diện tối, giao diện sáng, dark mode, light mode, màu, hình nền, wallpaper, skin"),
    ("th.sysDark", "nền tối, dark mode, giao diện tối"),
    ("th.sysLight", "nền sáng, light mode, giao diện sáng"),
    ("set.logPath", "file lỗi, file log, error.log, console, báo lỗi, bug"),
    ("fb.title", "báo lỗi, bug, report, liên hệ, contact, support"),
    ("rc.fps", "khung hình, unlock fps, mở khóa fps, giật, lag, frame rate"),
    ("rc.graphics", "chất lượng hình, độ nét, lag, quality"),
    ("rc.volume", "âm thanh, tiếng, loa, sound, mute"),
    ("rc.noEffects", "giảm lag, bóng, shadow, particles"),
    ("rcfg.title", "fps, đồ họa, giảm lag, fflag, fast flags, graphics"),
    ("set.mute", "âm thanh, tiếng, sound, volume, loa"),
    ("set.ramLimit", "giảm ram, nhẹ máy, lag, memory"),
    ("set.trim", "giảm ram, nhẹ máy, dọn ram, memory"),
    ("ram.clean", "giảm ram, giải phóng, memory, free"),
    ("set.g.memory", "giảm ram, nhẹ máy, lag, memory, hiệu năng"),
    ("set.cpuLimit", "giảm lag, nhẹ máy, nóng máy"),
    ("set.cpuTotal", "giảm lag, nhẹ máy, nóng máy"),
    ("set.cores", "giảm lag, nhẹ máy, priority"),
    ("set.antiAfk", "treo máy, 20 phút, idle, kick, afk"),
    ("set.antiAfkEvery", "anti afk, treo máy"),
    ("set.antiAfkKey", "anti afk, treo máy"),
    ("set.rejoin", "bị văng, bị kick, mất kết nối, disconnect, reconnect, auto rejoin, crash"),
    ("set.rejoinWait", "auto rejoin, vào lại"),
    ("set.rejoinSame", "auto rejoin, vào lại"),
    ("set.autoSolveCaptcha", "xác minh, người thật, bot check, verify"),
    ("set.notify", "thông báo, tiếng báo, alert, notification"),
    ("set.phoneOn", "ntfy, điện thoại, phone, thông báo"),
    ("set.boot", "khởi động cùng windows, startup, autostart, chạy lúc mở máy"),
    ("set.tray", "đóng xuống khay, minimize, chạy ngầm, thoát hẳn, tắt hẳn, quit"),
    ("set.multi", "nhiều cửa sổ, nhiều tài khoản, multi instance, mở nhiều roblox, song song"),
    ("set.winLayout", "sắp xếp cửa sổ, chia màn hình, lưới, tile, grid, arrange"),
    ("set.openAs", "sắp xếp cửa sổ, thu nhỏ, ẩn cửa sổ, minimize"),
    ("set.rename", "tên cửa sổ, tiêu đề, title"),
    ("set.client", "bloxstrap, fishstrap, voidstrap, trình mở, launcher"),
    ("set.delay", "thời gian chờ, giãn cách, delay, từng tài khoản"),
    ("rbx.hold", "phiên bản roblox, hạ bản, downgrade, chặn cập nhật, version"),
    ("exe.title", "wave, xeno, solara, hack, script, exploit"),
    ("set.master", "mật khẩu, password, khóa app, pin"),
    ("set.autoLock", "mật khẩu, khóa app, lock"),
    ("set.hideNames", "che tên, quay video, stream, ẩn tài khoản"),
    ("bk.title", "sao lưu, khôi phục, chuyển máy, restore, import, export"),
    ("iv.setRow", "chuyển máy, khôi phục, restore, nhập file"),
    ("upd.auto", "cập nhật, phiên bản mới, update"),
    ("set.effects", "hiệu ứng, chuyển động, animation, motion"),
    ("read.size", "chữ to, chữ nhỏ, font size, phóng to, zoom"),
    ("read.font", "kiểu chữ, phông chữ, typeface"),
    ("set.hotkeys", "bàn phím, tổ hợp phím, shortcut, keyboard"),
    ("set.pet", "mèo, chó, thú nuôi, cat, dog"),
    ("dc.on", "webhook, bot, discord, thông báo"),
];

/// The row that opens to show the row named by a key: a search's way to one of them opens it first.
const IN_FOLD: [(&str, &[&str]); 8] = [
    ("on-window", &["set.rename", "set.pictures", "set.taskbar"]),
    ("launch-more", &["set.ownLinks", "set.closeAfterLeave"]),
    ("anti-afk", &["set.antiAfkEvery", "set.antiAfkKey"]),
    ("rejoin", &["set.rejoinWait", "set.rejoinSame", "set.hop", "set.hopInterval"]),
    ("notify", &["set.notify.drop", "set.notify.schedule", "set.notify.signin", "set.notify.ram", "set.notify.launch"]),
    ("phone", &["set.phoneTopic"]),
    ("auto-update", &["upd.beta"]),
    ("effects", &["set.glassBlocks", "set.popupMotion", "set.motionFps", "set.stillBehind"]),
];
/// The same for Readability (its key, and what stands in it).
const IN_READING: [&str; 7] = ["read.focus", "read.size", "read.bold", "read.panel", "read.cards", "read.rail", "read.gif"];
/// The rows of Roblox's own set of settings, shown once it is the mode chosen.
const IN_OWN: [&str; 12] = [
    "rc.fps", "rc.graphics", "rc.volume", "rc.noEffects", "rc.mode", "set.ramLimit", "set.ramLimitOpen", "set.trim", "set.mute", "set.cores", "set.cpuLimit", "set.cpuTotal",
];

/// To a setting by its name (the quick search): its part, what it is folded in opened, the row brought into view and lit
/// up once.
pub fn show_row(r: &mut Root, part: Part, title: &str, window: &mut Window, cx: &mut Context<Root>) {
    open_part(r, part, window, cx);
    let is = |r: &Root, key: &str| r.tr(key) == title;
    for (fold, keys) in IN_FOLD {
        if keys.iter().any(|k| is(r, k)) {
            r.settings.open.insert(fold);
        }
    }
    if IN_READING.iter().any(|k| is(r, k)) {
        r.settings.open.insert("readability");
    }
    if IN_OWN.iter().any(|k| is(r, k)) {
        r.settings.rc_custom = true;
    }
    r.settings.scroll.set_offset(point(px(0.), px(0.)));
    r.settings.spot = Some((title.to_string(), std::time::Instant::now(), Default::default()));
    r.go(crate::pages::Page::Settings);
}

/// Each part's rows (their names, and the words they are found by) and its groups (without a name), for the palette to
/// find each setting. Built as the search builds them; nothing is shown.
pub fn part_words(root: &Root, cx: &mut Context<Root>) -> Vec<(Part, Vec<(String, String)>)> {
    EN.with(|m| *m.borrow_mut() = en_of(root));
    let out = Part::ALL
        .into_iter()
        .map(|p| {
            // (A query no row has: every row is read, none is kept.)
            FIND.with(|f| *f.borrow_mut() = Some((vec!["\u{1}".into()], false, Vec::new())));
            WORDS.with(|w| *w.borrow_mut() = Some(Vec::new()));
            let _ = build_part(root, p, false, 900., cx);
            FIND.with(|f| f.borrow_mut().take());
            (p, WORDS.with(|w| w.borrow_mut().take()).unwrap_or_default())
        })
        .collect();
    EN.with(|m| m.borrow_mut().take());
    out
}

/// `room`: how wide the part's cards stand, side by side when `wide`.
fn build_part(root: &Root, p: Part, wide: bool, room: f32, cx: &mut Context<Root>) -> Vec<Div> {
    match p {
        Part::Launch => launch(root, wide, cx),
        Part::Roblox => roblox::roblox(root, wide, cx),
        Part::Perf => perf(root, wide, cx),
        Part::Notify => notify(root, wide, cx),
        Part::Discord => discord::discord(root, wide, cx),
        Part::Appearance => appearance::appearance(root, wide, room, cx),
        Part::Security => security(root, wide, cx),
        Part::Updates => updates(root, wide, cx),
    }
}

/// Whether the parts are being built for the search box (every row read, not shown as built).
pub(super) fn finding() -> bool {
    FIND.with(|f| f.borrow().is_some())
}

const SETTINGS_GAP: f32 = 16.;

/// Stack naturally on narrow windows. Each desktop column sizes to its own contents.
fn columns(wide: bool, mut left: Vec<Div>, right: Vec<Div>) -> Vec<Div> {
    if !wide || left.is_empty() || right.is_empty() {
        left.extend(right);
        return left;
    }
    let col = |cards: Vec<Div>| div().flex_1().min_w_0().flex().flex_col().gap(px(SETTINGS_GAP)).children(cards);
    vec![div().w_full().flex_none().flex().items_start().gap(px(SETTINGS_GAP)).child(col(left)).child(col(right))]
}

/// Short hints work on hover. A click also opens the full text for keyboard and touch users.
fn explanation(root: &Root, id: &'static str, title: String, text: String) -> IconButton {
    let close = root.tr("common.close");
    IconButton::new(id, "info").size(24.).round().tip(text.clone()).on_click(move |_, window, cx| {
        let (title, text, close) = (title.clone(), text.clone(), close.clone());
        window.open_dialog(cx, move |dialog, _, _| {
            framed(dialog, title.clone(), close.clone(), |_, w, cx| w.close_dialog(cx))
                .w(px(430.)).centered()
                .child(dialog_body(div().w_full().text_size(px(T_L)).line_height(px(22.)).text_color(c(TEXT_2)).child(text.clone())))
        });
    })
}

/// Only static explanations are moved here. Status, warnings and confirmations stay inline.
/// Search continues to index both languages and reveals the matching description.
fn setting(root: &Root, key: &'static str, help: &'static str, ctl: impl IntoElement) -> AnyElement {
    let title = root.tr(key);
    let desc = root.tr(help);
    if finding() {
        return row(title, Some(desc), ctl);
    }
    let label = div().flex().items_center().gap(px(4.))
        .child(div().min_w_0().child(title.clone()))
        .child(explanation(root, help, title.clone(), desc));
    row_el(title, label, None, ctl)
}

/// A setting: its name and what it does on the left, its control on the right.
fn row(title: impl Into<SharedString>, desc: Option<String>, ctl: impl IntoElement) -> AnyElement {
    let title: SharedString = title.into();
    row_el(title.to_string(), title, desc, ctl)
}

/// A row whose name is more than words (a badge beside it, a path under it): `words` is what the search reads.
fn row_el(words: String, title: impl IntoElement, desc: Option<String>, ctl: impl IntoElement) -> AnyElement {
    let name = words.clone();
    let words = with_en(format!("{words} {}", desc.as_deref().unwrap_or_default()), &[&words, desc.as_deref().unwrap_or_default()]);
    let el = div()
        .px(px(ROW_X))
        .py(px(10.))
        .min_h(px(56.))
        .flex()
        // (A control too wide to leave the words 160 px on a narrow window, at 200 % say, goes under them: the words
        // were cut to a letter or two a line, "Taskb / ar".)
        .flex_wrap()
        .items_center()
        .gap_x(px(16.))
        .gap_y(px(8.))
        .child(row_words(title, desc).min_w(px(160.)))
        .child(div().flex_none().flex().items_center().justify_end().gap(px(8.)).child(ctl))
        .into_any_element();
    found_as(&name, &words, el)
}

const ROW_X: f32 = 18.;

/// A row's name (14 px, medium) and what it does under it in muted.
fn row_words(title: impl IntoElement, desc: Option<String>) -> Div {
    div()
        .flex_1()
        .min_w_0()
        .flex()
        .flex_col()
        .gap(px(3.))
        .child(div().text_size(px(T_L)).line_height(px(20.)).font_weight(FontWeight::SEMIBOLD).text_color(c(TEXT)).child(title))
        .when_some(desc, |d, t| d.child(div().text_size(px(T_M)).line_height(px(19.)).text_color(c(TEXT_2)).child(t)))
}

/// A setting whose control is too wide to sit beside its name (the layouts as pictures): the control under the words,
/// from the same left edge.
fn row_wide(title: impl Into<SharedString>, desc: Option<String>, ctl: impl IntoElement) -> AnyElement {
    let title: SharedString = title.into();
    let words = with_en(format!("{title} {}", desc.as_deref().unwrap_or_default()), &[&title, desc.as_deref().unwrap_or_default()]);
    let el = div().px(px(ROW_X)).pt(px(14.)).pb(px(18.)).flex().flex_col().gap(px(14.)).child(row_words(title.clone(), desc)).child(ctl).into_any_element();
    found_as(&title, &words, el)
}

/// The other words each text is found by: its English (I18n::en_by_own) while the page is in another language, and what
/// people call it (`ALSO`). Made the first time it is asked (and again for another language).
fn en_of(root: &Root) -> Option<std::rc::Rc<std::collections::HashMap<String, String>>> {
    let lang = root.i18n.lang;
    Some(EN_MADE.with(|m| {
        let mut m = m.borrow_mut();
        if m.as_ref().is_none_or(|(l, _)| *l != lang) {
            let mut words = if lang == "en" { Default::default() } else { root.i18n.en_by_own() };
            for (key, also) in ALSO {
                let w: &mut String = words.entry(root.tr(key)).or_default();
                w.push(' ');
                w.push_str(also);
            }
            *m = Some((lang, std::rc::Rc::new(words)));
        }
        m.as_ref().map(|(_, words)| words.clone()).unwrap_or_default()
    }))
}

/// A row's words, and while searched the others its name and description are found by.
fn with_en(words: String, parts: &[&str]) -> String {
    EN.with(|m| match m.borrow().as_ref() {
        Some(m) => {
            let en: Vec<&str> = parts.iter().filter_map(|p| m.get(*p)).map(String::as_str).collect();
            if en.is_empty() { words } else { format!("{words} {}", en.join(" ")) }
        }
        None => words,
    })
}

/// A built row as the search sees it: shown as is with no search; with one, kept for the results when its words (or
/// its part's name) match, and an empty spot in the part's own card either way.
pub(super) fn found(words: &str, el: AnyElement) -> AnyElement {
    found_as("", words, el)
}

/// The same for a row with a name of its own: the quick search lists it by that name, and can bring it into view.
pub(super) fn found_as(name: &str, words: &str, el: AnyElement) -> AnyElement {
    WORDS.with(|w| {
        if let Some(w) = w.borrow_mut().as_mut() {
            w.push((name.to_string(), words.to_string()));
        }
    });
    let hit = FIND.with(|f| f.borrow().as_ref().map(|(q, all, _)| *all || has_words(q, &plain(words))));
    match hit {
        None => match SPOT.with(|s| s.borrow().clone()).filter(|s| !name.is_empty() && s.0 == name) {
            Some((_, at, done, scroll)) => spot_light(name, at, done, scroll, el),
            None => el,
        },
        Some(true) => {
            FIND.with(|f| {
                if let Some((_, _, found)) = f.borrow_mut().as_mut() {
                    found.push(el);
                }
            });
            div().into_any_element()
        }
        Some(false) => div().into_any_element(),
    }
}

/// A row that holds others (Windows Settings' and PowerToys' expanders): its name and what it does, its own control
/// if it has one, and a chevron; its rows show under it once opened, a step in. The name or the chevron opens it, so
/// its switch still only switches. While searched its rows are read too, so the search finds them.
fn fold(root: &Root, cx: &mut Context<Root>, key: &'static str, title: String, desc: Option<String>, ctl: Option<AnyElement>, kids: Vec<AnyElement>) -> AnyElement {
    let row_name = title.clone();
    let open = root.settings.open.contains(key);
    let words = with_en(format!("{title} {}", desc.as_deref().unwrap_or_default()), &[&title, desc.as_deref().unwrap_or_default()]);
    let flip = move |r: &mut Root, cx: &mut Context<Root>| {
        if !r.settings.open.remove(key) {
            r.settings.open.insert(key);
        }
        cx.notify();
    };
    // The chevron sits after the name, not at the card's edge: there it pushed the fold's control 38 px in from every
    // other control on the page (rows in other cards end at the edge), and the rows beside the folds kept an empty
    // chevron's room to line up with them.
    let name = div()
        .flex()
        .items_center()
        .gap(px(6.))
        .child(div().text_size(px(T_L)).line_height(px(20.)).font_weight(FontWeight::SEMIBOLD).text_color(c(TEXT)).child(title))
        .child(div().flex_none().child(icon(if open { "chevronUp" } else { "chevronDown" }, 16., c(MUTED))));
    let desc = desc.filter(|_| open || finding());
    let head = div()
        .px(px(ROW_X))
        .py(px(10.))
        .min_h(px(56.))
        .flex()
        .flex_wrap()
        .items_center()
        .gap_x(px(16.))
        .gap_y(px(8.))
        .child(
            // (The words alone fold it: not the empty room between them and the controls.)
            div().flex_1().min_w(px(160.)).flex().child(div()
                .id(SharedString::from(format!("fold-{key}")))
                .min_w_0()
                .cursor_pointer()
                .flex()
                .flex_col()
                .gap(px(3.))
                .child(name)
                .when_some(desc, |d, t| d.child(div().text_size(px(T_M)).line_height(px(19.)).text_color(c(TEXT_2)).child(t)))
                .on_click(cx.listener(move |r, _, _, cx| flip(r, cx)))),
        )
        .child(div().flex_none().flex().items_center().justify_end().gap(px(8.)).children(ctl))
        .into_any_element();
    let head = found_as(&row_name, &words, head);
    if !open && !finding() {
        return head;
    }
    let mut inner = div().flex().flex_col().bg(ca(GROUND, 0.16)).border_t_1().border_color(c(LINE));
    for (i, k) in kids.into_iter().enumerate() {
        inner = inner.child(div().pl(px(28.)).when(i > 0, |d| d.border_t_1().border_color(c(LINE))).child(k));
    }
    div().flex().flex_col().child(head).child(inner).into_any_element()
}

/// A setting whose choice is a menu or a short switch of words: since the menus are compact, the same as a row.
fn row_below(title: impl Into<SharedString>, desc: Option<String>, ctl: impl IntoElement) -> AnyElement {
    row(title, desc, ctl)
}

/// A plain row in a card with folds: the same as any row now that a fold's chevron sits after its name.
fn row_by_folds(title: impl Into<SharedString>, desc: Option<String>, ctl: impl IntoElement) -> AnyElement {
    row(title, desc, ctl)
}

/// A line of its own in a card: a note, a path, a question.
fn note(icon_name: &'static str, text: String, tone: u32) -> AnyElement {
    div()
        .px(px(ROW_X))
        .py(px(12.))
        .flex()
        .items_start()
        .gap(px(10.))
        .text_size(px(T_S))
        .text_color(c(TEXT_2))
        .child(div().pt(px(1.)).child(icon(icon_name, 14., c(tone))))
        .child(div().flex_1().min_w_0().child(text))
        .into_any_element()
}

fn switch(id: &'static str, on: bool, cx: &mut Context<Root>, f: impl Fn(&mut Root, bool, &mut Context<Root>) + 'static) -> Switch {
    let this = cx.entity().downgrade();
    let f = std::rc::Rc::new(f);
    Switch::new(id, on).on_toggle(move |v, _, cx| {
        let v = *v;
        let f = f.clone();
        let _ = this.update(cx, |r, cx| f(r, v, cx));
    })
}

/// A choice: up to three short words side by side (one chosen), more as a menu under a compact button. `off` ones are
/// dimmed and can't be picked.
pub(crate) fn chips<T: Clone + PartialEq + 'static>(
    root: &Root,
    cx: &mut Context<Root>,
    key: &'static str,
    items: Vec<(T, String, bool)>,
    current: &T,
    f: impl Fn(&mut Root, T, &mut Context<Root>) + 'static,
) -> Div {
    chips_with(root, cx, key, items, current, move |r, v, _, cx| f(r, v, cx))
}

/// The same, for a choice that needs the window (to fill or focus a box).
fn chips_with<T: Clone + PartialEq + 'static>(
    root: &Root,
    cx: &mut Context<Root>,
    key: &'static str,
    items: Vec<(T, String, bool)>,
    current: &T,
    f: impl Fn(&mut Root, T, &mut Window, &mut Context<Root>) + 'static,
) -> Div {
    chips_marked(root, cx, key, items, Vec::new(), current, f)
}

/// What stands before a choice in a menu (and on its button when chosen): one of the app's icons, or a letter for a
/// named program that has no icon of its own here (Bloxstrap's B).
#[derive(Clone)]
enum Mark {
    Icon(&'static str),
    Letter(char),
    /// A program's own icon (launcher_icons.rs), dimmed with its row when it isn't installed.
    Pic(std::sync::Arc<RenderImage>),
    /// Bloxkeep's own mark.
    Logo,
    /// A picture from an address (an executor's logo), once it has loaded.
    Src(ImageSource),
}

fn mark(m: Mark, on: bool) -> Div {
    let tone = if on { c(TEXT) } else { c(MUTED) };
    // The mark alone, no box round it: a box on every choice read as a row of stickers.
    let tile = div().min_w(px(14.)).flex_none().flex().items_center().justify_center();
    match m {
        Mark::Icon(name) => tile.child(icon(name, 14., tone)),
        Mark::Letter(l) => tile.text_size(px(T_XS)).font_weight(FontWeight::SEMIBOLD).text_color(if on { tone } else { glass_quiet() }).child(l.to_string()),
        Mark::Pic(p) => tile.child(img(p).size(px(16.)).flex_none()),
        Mark::Logo => tile.child(crate::crisp::mark(16.)),
        Mark::Src(p) => tile.child(img(p).size(px(16.)).flex_none().rounded(px(R_XS))),
    }
}

/// The same, with a mark before each choice (`marks` in the same order; empty for none).
fn chips_marked<T: Clone + PartialEq + 'static>(
    root: &Root,
    cx: &mut Context<Root>,
    key: &'static str,
    items: Vec<(T, String, bool)>,
    marks: Vec<Mark>,
    current: &T,
    f: impl Fn(&mut Root, T, &mut Window, &mut Context<Root>) + 'static,
) -> Div {
    let f = std::rc::Rc::new(f);
    if items.len() <= 3 && marks.is_empty() && items.iter().map(|(_, l, _)| l.chars().count()).sum::<usize>() <= 26 {
        let mut track = div().relative().flex().flex_none().gap(px(2.)).p(px(2.)).rounded(px(R_S + 1.)).bg(c(INSET)).border_1().border_color(c(LINE)).child(flow_from(key));
        for (i, (value, label, off)) in items.into_iter().enumerate() {
            let on = value == *current;
            let f = f.clone();
            track = track.child(
                segment((key, i), on)
                    .h(px(H_M - 6.))
                    .px(px(12.))
                    .text_size(px(T_M))
                    .whitespace_nowrap()
                    .when(off, |d| d.opacity(0.4))
                    .child(label)
                    .when(!off && !on, |d| d.on_click(cx.listener(move |r, _, w, cx| f(r, value.clone(), w, cx)))),
            );
        }
        return track.child(flow_to());
    }
    let open = root.settings.menu == Some(key);
    let menu_height = (items.len() as f32 * 32. + 10.).min(320.);
    let label = items.iter().find(|(v, _, _)| v == current).map(|(_, l, _)| l.clone()).unwrap_or_else(|| "—".into());
    let chosen_mark = items.iter().position(|(v, _, _)| v == current).and_then(|i| marks.get(i).cloned());
    let mut wrap = div().relative().flex_none().child(
        hot(key)
            .h(px(H_M))
            .min_w(px(132.))
            .max_w(px(260.))
            .pl(px(12.))
            .pr(px(8.))
            .flex()
            .items_center()
            .gap(px(10.))
            .rounded(px(R_S))
            .border_1()
            .map(|d| if open { d.tones(c(RAISED_2), c(RAISED_2)).edge(ca(WHITE, 0.22), ca(WHITE, 0.22)) } else { d.tones(c(RAISED), c(RAISED_2)).edge(ca(WHITE, 0.08), ca(WHITE, 0.17)) })
            .cursor_pointer()
            .text_size(px(T_M))
            .text_color(c(TEXT))
            .when_some(chosen_mark, |d, m| d.pl(px(8.)).child(mark(m, true)))
            .child(div().flex_1().min_w_0().truncate().child(label))
            .child(icon(if open { "chevronUp" } else { "chevronDown" }, 14., c(MUTED)))
            .on_click(cx.listener(move |r, event: &ClickEvent, window, cx| {
                // A menu near the bottom needs to clear the status bar too. Keep the
                // direction stable until it closes, even when the pointer moves.
                let y = f32::from(event.position().y);
                let below = f32::from(window.viewport_size().height) - y - 54.;
                r.settings.menu_above = (below < menu_height + H_M + 4. && y - 48. > below).then_some(key);
                toggle_menu(r, key);
                cx.notify();
            })),
    );
    let f: std::rc::Rc<dyn Fn(&mut Root, T, &mut Window, &mut Context<Root>)> = f;
    if let Some(menu) = menu_pop(root, cx, key, items, marks, current, f) {
        wrap = wrap.child(menu);
    }
    wrap
}

/// The choices of a list, under what opened it (settings.menu == key): one row each, the chosen one ticked. None
/// while it is shut and has finished closing. A list's own button shows it, and a box with a chevron of its own.
fn menu_pop<T: Clone + PartialEq + 'static>(
    root: &Root,
    cx: &mut Context<Root>,
    key: &'static str,
    items: Vec<(T, String, bool)>,
    marks: Vec<Mark>,
    current: &T,
    f: std::rc::Rc<dyn Fn(&mut Root, T, &mut Window, &mut Context<Root>)>,
) -> Option<Div> {
    let open = root.settings.menu == Some(key);
    if !(open || root.settings.menu_was == Some(key)) {
        return None;
    }
        let mut menu = div()
            .id(SharedString::from(format!("{key}-menu")))
            .occlude()
            .min_w(px(200.))
            .max_h(px(320.))
            .overflow_y_scroll()
            .p(px(4.))
            .rounded(px(R_L))
            .border_1()
            .border_color(ca(WHITE, 0.))
            .flex()
            .flex_col()
            .on_mouse_down_out(cx.listener(move |r, _, _, cx| {
                if r.settings.menu == Some(key) {
                    r.settings.menu = None;
                    r.settings.menu_closed = Some((key, std::time::Instant::now()));
                    cx.notify();
                }
            }));
        for (i, (value, label, off)) in items.into_iter().enumerate() {
            let on = value == *current;
            let f = f.clone();
            let m = marks.get(i).cloned();
            menu = menu.child(
                menu_row((key, 1000 + i))
                    .text_color(if on { c(TEXT) } else { c(TEXT_2) })
                    .when(off, |d| d.opacity(0.4))
                    .when_some(m, |d, m| d.gap(px(10.)).child(mark(m, on)))
                    .child(div().min_w_0().flex_1().whitespace_nowrap().child(label))
                    .child(div().w(px(14.)).flex_none().when(on, |d| d.child(icon("check", 14., c(TEXT)))))
                    .when(!off, |d| {
                        d.on_click(cx.listener(move |r, _, w, cx| {
                            r.settings.menu = None;
                            if !on {
                                f(r, value.clone(), w, cx);
                            }
                            cx.notify();
                        }))
                    }),
            );
        }
        let at = if root.settings.menu_above == Some(key) { PopAt::AboveRight(H_M + 4.) } else { PopAt::BelowRight(H_M + 4.) };
        return Some(popup(at, SharedString::from(format!("{key}-pop")), open, menu));
}

/// A click on what opens a list: it opens, or shuts (a click outside the open one shut it just now: this click on
/// its own button only shuts it).
fn toggle_menu(r: &mut Root, key: &'static str) {
    let just = r.settings.menu_closed.is_some_and(|(k, at)| k == key && at.elapsed().as_millis() < 300);
    r.settings.menu_closed = None;
    r.settings.menu = if just || r.settings.menu == Some(key) { None } else { Some(key) };
    r.settings.menu_was = Some(key);
}

/// "9/11" in Vietnamese, "11/9" in English.
fn civil_dm(days: i64) -> String {
    let (_, m, d) = crate::time::civil(days);
    crate::time::dm(d, m)
}

/// Words under the mouse, when there are any.
fn tip(d: Stateful<Div>, t: Option<String>) -> Stateful<Div> {
    match t {
        Some(t) => {
            let t = SharedString::from(t);
            d.tooltip(move |_, cx| cx.new(|_| Tip(t.clone())).into())
        }
        None => d,
    }
}

/// A question asked in place under its row: what it does, Cancel, and the answer that goes ahead.
#[allow(clippy::too_many_arguments)]
fn question(
    root: &Root,
    key: &'static str,
    title: String,
    text: String,
    ok_label: String,
    danger: bool,
    cx: &mut Context<Root>,
    f: impl Fn(&mut Root, &mut Context<Root>) + 'static,
) -> AnyElement {
    let go = Button::new((key, 1usize), ok_label).small();
    let go = if danger { go.danger() } else { go.primary() };
    div()
        .px(px(ROW_X))
        .py(px(12.))
        .flex()
        .flex_col()
        .gap(px(10.))
        .bg(ca(WARN, 0.06))
        .child(div().text_size(px(T_M)).font_weight(FontWeight::SEMIBOLD).child(title))
        .child(div().text_size(px(T_S)).text_color(c(TEXT_2)).child(crate::i18n::plain(&text)))
        .child(
            div()
                .flex()
                .items_center()
                .gap(px(8.))
                .child(div().flex_1())
                .child(Button::new((key, 0usize), root.tr("common.cancel")).small().on_click(cx.listener(|r, _, _, cx| {
                    r.settings.asking = None;
                    cx.notify();
                })))
                .child(go.on_click(cx.listener(move |r, _, _, cx| {
                    r.settings.asking = None;
                    f(r, cx);
                    cx.notify();
                }))),
        )
        .into_any_element()
}

/// Anti-AFK's key: F15 (the default), Space to jump, or any other from the macro keys' list, opened under it.
fn afk_key(root: &Root, st: &bk_base::state::SettingsDto, cx: &mut Context<Root>) -> AnyElement {
    let now = Some(st.anti_afk_key.as_str()).filter(|k| !k.is_empty()).unwrap_or("F15").to_string();
    let other = now != "F15" && now != "Space";
    let mut items: Vec<(String, String, bool)> = vec![("F15".into(), "F15".into(), false), ("Space".into(), root.tr("set.antiAfkJump"), false)];
    if other {
        items.push((now.clone(), crate::pages::macro_form::key_name(root, &now), false));
    }
    let open = root.settings.afk_keys;
    let row = div()
        .flex()
        .flex_wrap()
        .items_center()
        .gap(px(8.))
        .child(chips(root, cx, "s-afk-key", items, &now, |r, v: String, cx| {
            r.settings.afk_keys = false;
            set(r, SettingsPatch { anti_afk_key: Some(v.to_string()), ..Default::default() }, cx)
        }))
        .child(Button::new("s-afk-key-other", root.tr("set.antiAfkKeyOther")).small().quiet().icon(if open { "chevronUp" } else { "chevronDown" }).on_click(cx.listener(|r, _, _, cx| {
            r.settings.afk_keys = !r.settings.afk_keys;
            cx.notify();
        })));
    let grid = open.then(|| {
        let mut grid = div().flex().flex_wrap().gap(px(4.));
        for (n, k) in crate::pages::macro_form::all_keys().into_iter().enumerate() {
            let on = k == now;
            let label = crate::pages::macro_form::key_name(root, &k);
            grid = grid.child(
                hot(("s-afk-k", n))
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
                    .on_click(cx.listener(move |r, _, _, cx| {
                        r.settings.afk_keys = false;
                        set(r, SettingsPatch { anti_afk_key: Some(k.clone().to_string()), ..Default::default() }, cx);
                    })),
            );
        }
        grid
    });
    div().w_full().flex().flex_col().gap(px(10.)).child(row).children(grid.map(|g| g.w_full())).into_any_element()
}

/// A list to tick in place under its row (accounts, parts of a message): Done saves it, Cancel leaves it.
#[allow(clippy::too_many_arguments)]
fn picker(
    root: &Root,
    key: &'static str,
    text: String,
    items: Vec<(String, String, String)>,
    ticked: &HashSet<String>,
    cx: &mut Context<Root>,
    toggle: impl Fn(&mut Root, String, bool) + 'static,
    extra: Vec<AnyElement>,
    done: impl Fn(&mut Root, &mut Context<Root>) + 'static,
    cancel: impl Fn(&mut Root) + 'static,
) -> AnyElement {
    let toggle = std::rc::Rc::new(toggle);
    let many = items.len() > 18;
    let mut list = div().flex().flex_wrap().gap_y(px(8.));
    for (i, (id, label, sub)) in items.into_iter().enumerate() {
        let toggle = toggle.clone();
        let this = cx.entity().downgrade();
        list = list.child(
            // (Each in a cell of its own width, its name and @name on a line each, cut with … when long: side by side
            // in 220 dots a long name was squeezed to a letter a line, a shot.)
            div().w(px(220.)).flex_none().flex().flex_col().pr(px(12.)).child({
                let check = Check::new((key, i), ticked.contains(&id)).label(label).on_toggle(move |v, _, cx| {
                    let v = *v;
                    let id = id.clone();
                    let toggle = toggle.clone();
                    let _ = this.update(cx, |r, cx| {
                        toggle(r, id, v);
                        cx.notify();
                    });
                });
                if sub.is_empty() { check } else { check.sub(sub) }
            }),
        );
    }
    div()
        .px(px(ROW_X))
        .py(px(12.))
        .flex()
        .flex_col()
        .gap(px(10.))
        .bg(ca(WHITE, 0.02))
        .child(div().text_size(px(T_S)).text_color(c(TEXT_2)).child(text))
        // (A long list scrolls in its own room, so Done and Cancel stay in sight under it.)
        .child(div().id(SharedString::from(format!("{key}-list"))).when(many, |d| d.max_h(px(300.)).overflow_y_scroll()).child(list))
        .child(
            div()
                .flex()
                .items_center()
                .gap(px(8.))
                .children(extra)
                .child(div().flex_1())
                .child(Button::new((key, 10_000usize), root.tr("common.cancel")).small().on_click(cx.listener(move |r, _, _, cx| {
                    cancel(r);
                    cx.notify();
                })))
                .child(Button::new((key, 10_001usize), root.tr("common.done")).small().primary().on_click(cx.listener(move |r, _, _, cx| done(r, cx)))),
        )
        .into_any_element()
}

fn path_text(p: &str) -> Div {
    div().text_size(px(T_S)).text_color(c(TEXT_2)).child(p.to_string())
}

// ───────────────────────── the page ─────────────────────────

/// A part picked in the nav (or by its name over search results): the search is emptied, what was half done in the
/// part being left is dropped, and the page goes back to its top.
fn open_part(r: &mut Root, p: Part, window: &mut Window, cx: &mut Context<Root>) {
    let searched = !r.set_q.read(cx).value().is_empty();
    if searched {
        r.set_q.update(cx, |s, cx| s.set_value("", window, cx));
    }
    if searched || r.settings.part != p {
        r.settings.part = p;
        r.settings.asking = None;
        r.settings.rc_pick = None;
        r.settings.main_pick = None;
        // Leaving Discord masks its link again and drops what was half done there.
        r.settings.dc_shown = None;
        r.settings.dc_link = None;
        r.settings.dc_pick = None;
        r.settings.dc_ping = None;
        r.settings.menu = None;
        if p == Part::Discord {
            discord::opened(r, window, cx);
        }
        // Appearance's Popular comes from the community's sums: with the online count off the app doesn't hear them
        // by itself, so they are asked for (the app asks Roblox's bot at most once a minute, and not with the count on).
        if p == Part::Appearance {
            r.send(Cmd::CommunityNow);
        }
        r.settings.scroll.set_offset(point(px(0.), px(0.)));
        cx.notify();
    }
}

/// The quiet line under the page's title: Multi-Roblox, Discord and the last backup at a glance; what needs a look in
/// its warning colour.
fn summary(root: &Root) -> Vec<(String, Option<Hsla>)> {
    let mut out = Vec::new();
    let multi = Some(root.state.multi.enabled).unwrap_or(false);
    let armed = Some(root.state.multi.armed).unwrap_or(false);
    out.push(match (multi, armed) {
        (false, _) => (root.tr("set.sum.multiOff"), None),
        (true, true) => (root.tr("set.sum.multiOn"), None),
        (true, false) => (root.tr("set.sum.multiBlocked"), Some(c(WARN))),
    });
    let d = root.state.dc();
    let stopped = !d.stopped.as_deref().unwrap_or_default().is_empty() || !d.error.as_deref().unwrap_or_default().is_empty();
    let state = if !d.has_webhook {
        "set.dc.state.none"
    } else if d.enabled && d.stopped.as_deref().unwrap_or_default().is_empty() {
        "set.dc.state.on"
    } else {
        "set.dc.state.off"
    };
    out.push((format!("Discord: {}", root.tr(state)), stopped.then(|| c(WARN))));
    let bk = &root.state.backup;
    if !bk.folder.as_deref().unwrap_or_default().is_empty() {
        let last = bk.last_backup.map(|at| at.unix_secs());
        let text = match last {
            Some(at) => root.i18n.tv("bk.last", &[("t", &crate::time::ago(crate::time::now_secs() - at, &root.i18n))]),
            None => root.tr("bk.never"),
        };
        out.push((text, (!bk.error.as_deref().unwrap_or_default().is_empty()).then(|| c(WARN))));
    }
    out
}

pub fn settings(root: &Root, width: f32, cx: &mut Context<Root>) -> AnyElement {
    let part = root.settings.part;
    // A dot on a part when something there needs a look (app.js's syncSettingsNav): Roblox closed windows to update,
    // or its new build may have broken Multi-Roblox; Discord stopped sending.
    let watch_warns = {
        let check = root.state.roblox_updates.watch.check.as_deref().unwrap_or_default();
        ["changed", "renamed", "gone"].contains(&check) && !root.state.roblox_updates.watch.worked
    };
    let needs_look = |p: Part| match p {
        Part::Roblox => root.state.roblox_updates.closed.is_some() || (root.state.multi.enabled && watch_warns),
        Part::Discord => root.state.dc().stopped.as_deref().is_some_and(|s| !s.is_empty()),
        _ => false,
    };
    let narrow = width < 1100.;
    let compact = width < 760.;
    let nav_w = if compact { 64. } else if narrow { 190. } else { 216. };
    let mut nav = div().w(px(nav_w)).flex_none().flex().flex_col().gap(px(4.)).px(px(10.)).pt(px(16.)).pb(px(20.));
    for (i, p) in Part::ALL.into_iter().enumerate() {
        let on = p == part && root.set_q.read(cx).value().trim().is_empty();
        if let Some(g) = p.group_key().filter(|_| !compact) {
            nav = nav.child(
                div()
                    .when(i > 0, |d| d.mt(px(18.)))
                    .mb(px(4.))
                    .px(px(12.))
                    .text_size(px(T_S))
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_color(c(MUTED))
                    .child(root.tr(g)),
            );
        }
        let look = needs_look(p);
        let tip: SharedString = root.tr(p.title()).into();
        nav = nav.child(
            menu_row(("set-nav", i)).relative()
                .h_auto().min_h(px(H_L)).py(px(6.))
                .w_full()
                .px(px(if compact { 0. } else { 12. }))
                .when(compact, |d| d.justify_center().tooltip(move |_, cx| cx.new(|_| Tip(tip.clone())).into()))
                .border_1()
                .edge(if on { ca(FACE, 0.25) } else { ca(WHITE, 0.) }, if on { ca(FACE, 0.40) } else { ca(WHITE, 0.10) })
                .tones(if on { ca(FACE, 0.11) } else { ca(WHITE, 0.) }, if on { ca(FACE, 0.17) } else { ca(WHITE, 0.05) })
                .text_color(c(if on { TEXT } else { TEXT_2 }))
                .text_size(px(T_L))
                .font_weight(if on { FontWeight::SEMIBOLD } else { FontWeight::MEDIUM })
                .child(icon(p.icon(), 17., if on { c(FACE) } else { c(MUTED) }))
                .when(!compact, |d| d.child(div().flex_1().min_w_0().whitespace_normal().line_height(px(18.)).child(root.tr(p.title()))))
                .when(look, |d| {
                    // (Shell.tsx's dot says what it is under the mouse.)
                    let tip: SharedString = root.tr("set.needsLook").into();
                    d.child(div().id(("set-look", i)).size(px(7.)).flex_none().rounded_full().bg(c(WARN))
                        .when(compact, |d| d.absolute().top(px(4.)).right(px(4.)))
                        .tooltip(move |_, cx| cx.new(|_| Tip(tip.clone())).into()))
                })
                .map(|d| if on { d.cursor_default() } else { d.on_click(cx.listener(move |r, _, window, cx| open_part(r, p, window, cx))) }),
        );
    }
    let wide = width - nav_w - 3. * PAGE_X >= 900.;
    let build = |p: Part, cx: &mut Context<Root>| build_part(root, p, wide && !finding(), width - nav_w - 3. * PAGE_X, cx);
    // Words in the search box: every part is built, and only its rows that match are shown, under the part's name (a
    // part whose name matches shows all its rows); Open goes to that part.
    let q = search_words(&root.set_q.read(cx).value());
    let searching = !q.is_empty();
    // The English words a search set up go once it is cleared: left, every later frame looked each row up in them.
    if !searching {
        EN.with(|m| m.borrow_mut().take());
    }
    let mut hits = 0usize;
    let body: Vec<Div> = if searching {
        let mut out = Vec::new();
        let mut strict = 0usize;
        EN.with(|m| *m.borrow_mut() = en_of(root));
        // (Nothing has every word: once more without the ones said around it, "đổi" in "đổi ngôn ngữ".)
        for (q, p) in [Some(q.clone()), looser(&q)].into_iter().flatten().enumerate().flat_map(|(n, q)| Part::ALL.map(|p| ((n, q.clone()), p))) {
            let (again, q) = q;
            if again == 0 {
                strict = hits;
            } else if strict > 0 {
                break;
            }
            let all = has_words(&q, &plain(&format!("{} {}", root.tr(p.title()), root.i18n.en(p.title()))));
            FIND.with(|f| *f.borrow_mut() = Some((q.clone(), all, Vec::new())));
            TITLES.with(|l| *l.borrow_mut() = Some(Vec::new()));
            let _ = build(p, cx);
            let mut found = FIND.with(|f| f.borrow_mut().take()).map(|(_, _, v)| v).unwrap_or_default();
            // A group's name that matches (app.js's set-grp-title, in either language) shows its rows: the part is
            // built again with all its rows.
            let titles = TITLES.with(|l| l.borrow_mut().take()).unwrap_or_default();
            if !all && titles.iter().any(|t| has_words(&q, &plain(&with_en(t.clone(), &[t])))) {
                FIND.with(|f| *f.borrow_mut() = Some((q.clone(), true, Vec::new())));
                let _ = build(p, cx);
                found = FIND.with(|f| f.borrow_mut().take()).map(|(_, _, v)| v).unwrap_or_default();
            }
            if found.is_empty() {
                continue;
            }
            hits += found.len();
            let head = section_head(root.tr(p.title()), Some(found.len())).child(
                Button::new(SharedString::from(format!("set-found-{}", p.key())), root.tr("set.openPart"))
                    .icon_end("chevronRight")
                    .small()
                    .quiet()
                    .on_click(cx.listener(move |r, _, window, cx| open_part(r, p, window, cx))),
            );
            out.push(div().flex().flex_col().gap(px(8.)).child(head).child(rows_card(found)));
        }
        if out.is_empty() {
            out.push(
                surface()
                    .py(px(40.))
                    .flex()
                    .flex_col()
                    .items_center()
                    .gap(px(12.))
                    .child(div().size(px(40.)).rounded(px(R_M)).bg(c(RAISED_2)).flex().items_center().justify_center().child(icon("search", 18., c(MUTED))))
                    .child(div().text_size(px(T_L)).text_color(c(TEXT_2)).child(root.tr("set.noMatch"))),
            );
        }
        out
    } else {
        SPOT.with(|s| *s.borrow_mut() = root.settings.spot.clone().filter(|s| s.1.elapsed().as_secs_f32() < 3.).map(|(name, at, done)| (name, at, done, root.settings.scroll.clone())));
        let body = build(part, cx);
        SPOT.with(|s| s.borrow_mut().take());
        body
    };
    // BLOXKEEP_SHOT_SCROLL=<px>: a shot of the page further down, once its content has been laid out.
    #[cfg(feature = "shot")]
    {
        use std::sync::atomic::{AtomicBool, Ordering};
        static DONE: AtomicBool = AtomicBool::new(false);
        if let Some(y) = std::env::var("BLOXKEEP_SHOT_SCROLL").ok().and_then(|v| v.parse::<f32>().ok()) {
            let h = &root.settings.scroll;
            if !DONE.load(Ordering::Relaxed) && h.max_offset().y > px(0.) {
                DONE.store(true, Ordering::Relaxed);
                h.set_offset(point(px(0.), -px(y).min(h.max_offset().y)));
                cx.notify();
            }
        }
    }
    // Keep the section description available from its info button. Search shows the match count.
    let (part_title, part_about) = if searching {
        (root.tr("set.search"), (hits > 0).then(|| root.i18n.tn("set.found", hits as i64, &[])))
    } else {
        (root.tr(part.title()), None)
    };
    let part_head = div().flex().items_center().gap(px(14.)).pt(px(4.)).pb(px(6.))
        .child(if part == Part::Updates && !searching {
            // (Bloxkeep's own part is under its own mark.)
            div().size(px(46.)).flex_none().child(crate::crisp::mark(46.))
        } else {
            let mark = if searching { "search" } else { part.icon() };
            crate::pages::release_notes::tile(mark, tone_of(mark), 46.)
        })
        .child(div().min_w_0().flex().flex_col().gap(px(3.))
            .child(div().flex().items_center().gap(px(6.))
                .child(div().text_size(px(T_FIG)).line_height(px(28.)).font_weight(FontWeight::BOLD).child(part_title.clone()))
                .when(!searching, |d| d.child(explanation(root, "set-part-about", part_title, root.tr(&part.about())))))
            .when_some(part_about, |d, t| d.child(div().text_size(px(T_M)).line_height(px(19.)).text_color(c(TEXT_2)).child(t))));
    let header = div()
        .flex_none()
        .px(px(PAGE_X))
        .pt(px(22.))
        .pb(px(14.))
        // (With glass on the blocks only the head stands on the picture itself: no line across it there.)
        .when(!crate::theme::glass_blocks(), |d| d.border_b_1().border_color(c(LINE)))
        .flex()
        .items_center()
        .gap(px(16.))
        .child(
            div()
                .flex_1()
                .min_w_0()
                .flex()
                .flex_col()
                .gap(px(2.))
                .child(div().text_size(px(T_TITLE)).line_height(px(38.)).font_weight(FontWeight::BOLD).child(root.tr("set.title")))
                .child(facts(summary(root))),
        )
        .child(div().w(px(if narrow { 240. } else { 300. })).min_w(px(if compact { 120. } else { 160. })).flex_shrink(1.).child(field(&root.set_q, Some("search"))));
    // The list of parts: the panel's left column, its own ground to the panel's foot. With glass on the blocks only it
    // is a block of its own, as tall as its list and no more, a gap round it: the whole column as one pane of glass
    // ran on empty to the panel's foot.
    let foot = crate::scrolled::foot();
    let nav_col = if crate::theme::glass_blocks() {
        div()
            .h_full()
            .flex_none()
            .flex()
            .flex_col()
            // (Its block's edge on the page's margin, under the title, as every page's blocks are.)
            .pl(px(PAGE_X))
            .pt(px(12.))
            .pb(px(16. + foot))
            .child(crate::kit::block_of(R_L, ca(GROUND, 0.34)).min_h_0().flex().flex_col().overflow_hidden().child(div().id("set-nav").min_h_0().overflow_y_scroll().child(nav)))
            .into_any_element()
    } else {
        // (Its rows' grounds start on the page's margin, under the title: the list keeps 10 of its own.)
        div().id("set-nav").h_full().flex_none().overflow_y_scroll().border_r_1().border_color(c(LINE)).bg(ca(GROUND, 0.34)).pl(px(PAGE_X - 10.)).child(nav).into_any_element()
    };
    div()
        .id("settings")
        .size_full()
        .rounded(px(R_PANEL))
        .bg(c(PANEL))
        .overflow_hidden()
        .relative()
        .flex()
        .flex_col()
        .child(header)
        .child(
            div().flex_1().min_h_0().flex().child(nav_col).child(
                // (The list stops a little above the panel's foot, so a row cut there reads as going on under the
                // edge, not as touching the status bar: the shots had "Wait between accounts" cut flush at the foot.
                // With no panel it goes on under the bar's pills.)
                div()
                    .flex_1()
                    .min_w_0()
                    .relative()
                    .flex()
                    .flex_col()
                    .pb(px(if foot > 0. { 0. } else { 16. }))
                    .child(
                        div().id("set-body").flex_1().min_h_0().w_full().pb(px(foot)).overflow_y_scroll().track_scroll(&root.settings.scroll).child(
                            div()
                                // (The page's margin on both sides, as every page has: capped at 1180 and centred, its
                                // right edge sat 75 px in from the search box over it.)
                                .w_full()
                                .px(px(PAGE_X))
                                .pt(px(14.))
                                .pb(px(32.))
                                .flex()
                                .flex_col()
                                .gap(px(SETTINGS_GAP))
                                .child(part_head)
                                .children(body),
                        ),
                    )
                    // A scroll bar while the page is longer than the window, so a row cut at the foot reads as "more below".
                    .child(crate::pages::auto::scroll_bar("set-bar", &root.settings.scroll).bottom(px(foot.max(16.)))),
            ),
        )
        .into_any_element()
}

// ───────────────────────── Launching ─────────────────────────

const SIZES: [(i64, i64); 15] = [
    (1920, 1080),
    (1600, 900),
    (1280, 720),
    (1024, 576),
    (960, 540),
    (854, 480),
    (640, 360),
    (480, 270),
    (320, 180),
    (1024, 768),
    (800, 600),
    (640, 480),
    (480, 360),
    (400, 300),
    (320, 240),
];
const DELAYS: [i64; 12] = [0, 3, 5, 8, 10, 15, 20, 30, 45, 60, 90, 120];

fn launch(root: &Root, wide: bool, cx: &mut Context<Root>) -> Vec<Div> {
    let st = st(root);
    let m = &root.state.multi;
    let ins = &root.state.installs;
    let multi_on = m.enabled;
    let (pill, tone) = if !multi_on {
        ("pill.off", Tone::Muted)
    } else if m.armed {
        ("pill.ready", Tone::Ok)
    } else {
        ("pill.notReady", Tone::Warn)
    };
    let asking = root.settings.asking == Some("multi");
    let skip = root.state.skip_confirm.iter().any(|k| k == "multi");
    let multi = switch("s-multi", multi_on || asking, cx, move |r, on, cx| {
        if on && !skip {
            r.settings.asking = Some("multi");
            r.settings.no_ask = false;
            cx.notify();
            return;
        }
        r.settings.asking = None;
        set(r, SettingsPatch { multi_instance: Some(on), ..Default::default() }, cx);
    });
    let mut windows = vec![row_el(
        root.tr("set.multi"),
        div().flex().items_center().gap(px(8.)).child(root.tr("set.multi")).child(badge(root.tr(pill), tone)),
        Some(root.tr("set.multiDesc")),
        div()
            .flex()
            .items_center()
            .gap(px(8.))
            .child(Button::new("s-multi-help", root.tr("set.details")).small().quiet().on_click(cx.listener(|r, _, window, cx| r.multi_help(window, cx))))
            .child(multi),
    )];
    // On, but Roblox was open first: said here at once, with the button, not only behind Details.
    if multi_on && !m.armed && !asking {
        windows.push(root.multi_blocked_note(cx).px(px(ROW_X)).py(px(12.)).bg(ca(WARN, 0.06)).into_any_element());
    }
    if asking {
        let no_ask = root.settings.no_ask;
        windows.push(
            div()
                .px(px(ROW_X))
                .py(px(12.))
                .flex()
                .flex_col()
                .gap(px(10.))
                .bg(ca(WARN, 0.06))
                .child(div().text_size(px(T_M)).font_weight(FontWeight::SEMIBOLD).child(root.tr("set.multiConfirmTitle")))
                .child(div().text_size(px(T_S)).text_color(c(TEXT_2)).child(crate::i18n::plain(&root.tr("set.multiConfirm"))))
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap(px(8.))
                        .child(Check::new("s-multi-skip", no_ask).label(root.tr("common.dontAsk")).on_toggle({
                            let this = cx.entity().downgrade();
                            move |v, _, cx| {
                                let v = *v;
                                let _ = this.update(cx, |r, cx| {
                                    r.settings.no_ask = v;
                                    cx.notify();
                                });
                            }
                        }))
                        .child(div().flex_1())
                        .child(Button::new("s-multi-no", root.tr("common.cancel")).small().on_click(cx.listener(|r, _, _, cx| {
                            r.settings.asking = None;
                            cx.notify();
                        })))
                        .child(Button::new("s-multi-ok", root.tr("set.multiOk")).small().primary().on_click(cx.listener(|r, _, _, cx| {
                            r.settings.asking = None;
                            if r.settings.no_ask {
                                r.send(Cmd::SkipConfirm { key: "multi".into() });
                            }
                            set(r, SettingsPatch { multi_instance: Some(true), ..Default::default() }, cx);
                        }))),
                )
                .into_any_element(),
        );
    }
    let rename = st.rename_windows;
    let mut shown_on = vec![setting(root, "set.rename", "set.renameDesc", switch("s-rename", rename, cx, |r, on, cx| set(r, SettingsPatch { rename_windows: Some(on), ..Default::default() }, cx)))];
    let pictures = Some(st.window_pictures).unwrap_or(rename);
    shown_on.push(setting(root, "set.pictures", "set.picturesDesc", switch("s-pictures", pictures, cx, |r, on, cx| set(r, SettingsPatch { window_pictures: Some(on), ..Default::default() }, cx))));
    let taskbar = Some(st.taskbar_groups.as_str()).filter(|x| !x.is_empty()).unwrap_or("roblox").to_string();
    shown_on.push(setting(root, "set.taskbar", "set.taskbarDesc", chips(
            root,
            cx,
            "s-taskbar",
            ["roblox", "account", "preset"].iter().map(|k| (k.to_string(), root.tr(&format!("set.taskbar.{k}")), false)).collect(),
            &taskbar,
            |r, v, cx| set(r, SettingsPatch { taskbar_groups: Some(v.to_string()), ..Default::default() }, cx),
        ),
    ));
    let mut win = Vec::new();
    let open_as = if m.tile { "tile" } else if st.maximize_on_open { "maximize" } else { "roblox" }.to_string();
    win.push(setting(root, "set.openAs", "set.openAsDesc", chips(
            root,
            cx,
            "s-openas",
            ["roblox", "maximize", "tile"].iter().map(|k| (k.to_string(), root.tr(&format!("set.openAs.{k}")), false)).collect(),
            &open_as,
            |r, v, cx| {
                let args = match v.as_str() {
                    "tile" => SettingsPatch { multi_tile: Some(true), ..Default::default() },
                    "maximize" => SettingsPatch { maximize_on_open: Some(true), ..Default::default() },
                    _ => SettingsPatch { multi_tile: Some(false), maximize_on_open: Some(false), ..Default::default() },
                };
                set(r, args, cx)
            },
        ),
    ));
    // Whether a window stays open once in its game, a join or a rejoin (minimised, Roblox draws less). The row
    // above says where it stands; the two hold together, a minimised window opening into its tile or maximised. (A
    // "show" kept from when this row had that choice is left open, as it meant.)
    let on_join = if st.on_join.as_str() == "minimise" { "minimise" } else { "keep" }.to_string();
    win.push(setting(root, "set.onJoin", "set.onJoinDesc", chips(
            root,
            cx,
            "s-onjoin",
            ["keep", "minimise"].iter().map(|k| (k.to_string(), root.tr(&format!("set.onJoin.{k}")), false)).collect(),
            &on_join,
            |r, v, cx| set(r, SettingsPatch { on_join: Some(if v == "keep" { "" } else { v.as_str() }.to_string()), ..Default::default() }, cx),
        ),
    ));
    let layout = Some(st.window_layout.as_str()).filter(|x| !x.is_empty()).unwrap_or("fill").to_string();
    let (w, h) = (st.window_width as i64, st.window_height as i64);
    let layout_now = if layout == "custom" { format!("{w} × {h}") } else { crate::pages::snap::name_of(root, &layout) };
    // The layouts as small screen pictures (pages/snap.rs), as the web page's Settings had them.
    let pick: crate::pages::snap::Pick = std::rc::Rc::new(|r: &mut Root, v: &'static str, _: &mut Window, cx: &mut Context<Root>| set(r, SettingsPatch { window_layout: Some(v.to_string()), ..Default::default() }, cx));
    let mut layout_ctl = div().flex().flex_col().items_start().gap(px(12.)).child(crate::pages::snap::picker(root, "s-layout", &layout, w, h, 12, 74., pick, cx));
    if layout == "custom" {
        let mut sizes: Vec<(i64, i64)> = SIZES.to_vec();
        if !sizes.contains(&(w, h)) {
            sizes.insert(0, (w, h));
        }
        layout_ctl = layout_ctl.child(chips(
            root,
            cx,
            "s-size",
            sizes.into_iter().map(|(sw, sh)| ((sw, sh), format!("{sw} × {sh}"), false)).collect(),
            &(w, h),
            |r, (sw, sh), cx| set(r, SettingsPatch { window_width: Some((sw) as i32), window_height: Some((sh) as i32), ..Default::default() }, cx),
        ));
        // A size of one's own, typed; and every Roblox window laid out now.
        layout_ctl = layout_ctl.child(
            div()
                .flex()
                .flex_wrap()
                .items_center()
                .gap(px(8.))
                .text_size(px(T_M))
                .text_color(c(TEXT_2))
                .child(root.tr("snap.width"))
                .child(field(&root.win_w, None).w(px(84.)).h(px(H_M)))
                .child(div().text_color(c(MUTED)).child("×"))
                .child(root.tr("snap.height"))
                .child(field(&root.win_h, None).w(px(84.)).h(px(H_M)))
                .child(div().text_color(c(MUTED)).child("px"))
                .child(div().w(px(6.)))
                .child(Button::new("s-arrange", root.tr("m.arrange")).icon("screens").small().on_click(cx.listener(|r, _, _, cx| crate::pages::accounts::arrange(r, cx)))),
        );
    }
    win.push(fold(root, cx, "layout", root.tr("set.winLayout"), Some(root.tr("set.winLayoutDesc")), Some(now_text(layout_now)), vec![div().px(px(ROW_X)).py(px(14.)).child(layout_ctl).into_any_element()]));
    win.push(fold(root, cx, "on-window", root.tr("set.onWindow"), Some(root.tr("set.onWindowDesc")), None, shown_on));

    // What opens Roblox: other Bloxstrap-style launchers only when found here (or still the one chosen); VNG always last.
    let has = |k: &str| match k {
        "direct" => ins.direct,
        "bloxstrap" => ins.bloxstrap,
        "corestrap" => ins.corestrap,
        "fishstrap" => ins.fishstrap,
        "voidstrap" => ins.voidstrap,
        "vng" => ins.vng,
        "store" => ins.store,
        "roblox" => ins.roblox,
        _ => false,
    };
    let mut options: Vec<(String, String, bool)> = vec![(
        "auto".into(),
        if ins.handler.as_deref().unwrap_or_default().is_empty() { root.tr("launch.autoNone") } else { root.i18n.tv("launch.auto", &[("name", ins.handler.as_deref().unwrap_or_default())]) },
        true,
    )];
    // Bloxkeep itself, by name and first among the launchers: it starts Roblox's client with no other program between
    // (the same choice that read "Roblox directly (no launcher)").
    options.push(("direct".into(), root.tr("launch.direct"), has("direct")));
    for (k, n) in [("bloxstrap", "Bloxstrap"), ("corestrap", "Corestrap"), ("fishstrap", "Fishstrap"), ("voidstrap", "Voidstrap")] {
        options.push((k.into(), n.into(), has(k)));
    }
    let via_saved = Some(st.launch_via.as_str()).filter(|x| !x.is_empty()).unwrap_or("auto").to_string();
    let others: Vec<String> = ins.others.clone();
    let mut other_names = others.clone();
    if let Some(n) = via_saved.strip_prefix("other:") {
        if !other_names.iter().any(|x| x == n) {
            other_names.push(n.to_string());
        }
    }
    for n in other_names {
        let ok = others.contains(&n);
        options.push((format!("other:{n}"), n, ok));
    }
    options.push(("roblox".into(), root.tr("launch.roblox"), has("roblox")));
    if has("store") || via_saved == "store" {
        options.push(("store".into(), root.tr("launch.storeName"), has("store")));
    }
    let custom = st.custom_launcher.as_deref().unwrap_or_default();
    if !custom.is_empty() {
        options.push(("custom".into(), root.i18n.tv("launch.custom", &[("name", custom)]), true));
    }
    options.push(("vng".into(), "Roblox VNG".into(), has("vng")));
    let handler_name = ins.handler.as_deref().unwrap_or_default().to_string();
    let marks: Vec<Mark> = options
        .iter()
        // (Read for its words only, by the search: no picture is made.)
        .map(|(v, words, _)| match if finding() { None } else { crate::launcher_icons::of(v, &handler_name, custom) } {
            _ if v == "direct" => Mark::Logo,
            Some(p) => Mark::Pic(p),
            None => match v.as_str() {
            "auto" => Mark::Icon("link"),
            "roblox" => Mark::Icon("roblox"),
            "store" => Mark::Icon("download"),
            "custom" => Mark::Icon("folder"),
            "vng" => Mark::Icon("globe"),
            _ => Mark::Letter(words.chars().find(|ch| ch.is_alphanumeric()).unwrap_or('?').to_ascii_uppercase()),
            },
        })
        .collect();
    let options: Vec<(String, String, bool)> =
        options.into_iter().map(|(v, words, ok)| if ok { (v, words, false) } else { (v, root.i18n.tv("launch.missing", &[("name", &words)]), true) }).collect();
    let via = if options.iter().any(|o| o.0 == via_saved) { via_saved.clone() } else { "auto".into() };
    let store_note = if !has("store") {
        None
    } else if via_saved == "store" {
        Some(root.tr("launch.storeTest"))
    } else if !has("direct") {
        Some(root.tr("launch.storeOnly"))
    } else {
        None
    };
    let mut launcher = Vec::new();
    launcher.push(setting(root, "set.client", "set.clientDesc", div()
            .flex().flex_wrap()
            .items_center()
            .gap(px(8.))
            .child(chips_marked(root, cx, "s-launch", options, marks, &via, |r, v, _, cx| set(r, SettingsPatch { launch_via: Some(v.to_string()), ..Default::default() }, cx)))
            // After the choices and in words ("Other launcher…"): a bare folder before them said nothing (review 7.3).
            .child(Button::new("s-pick-launcher", root.tr("launch.pickBtn")).icon("folder").small().quiet().on_click(cx.listener(|r, _, _, cx| {
                r.ask_typed::<()>(Cmd::PickLauncher, cx, |_, _| {})
            }))),
    ));
    if let Some(n) = store_note {
        launcher.push(note("info", n, TEXT_2));
    }
    let close = st.close_after_leave;
    let own = st.own_roblox_links;
    let rare = vec![
        setting(root, "set.ownLinks", "set.ownLinksDesc", switch("s-own-links", own, cx, |r, on, cx| set(r, SettingsPatch { own_roblox_links: Some(on), ..Default::default() }, cx))),
        setting(root, "set.closeAfterLeave", "set.closeAfterLeaveDesc", switch("s-close-leave", close, cx, |r, on, cx| set(r, SettingsPatch { close_after_leave: Some(on), ..Default::default() }, cx))),
    ];
    let delay = st.launch_delay_seconds as i64;
    let mut delays: Vec<i64> = DELAYS.to_vec();
    if !delays.contains(&delay) {
        delays.push(delay);
        delays.sort_unstable();
    }
    windows.push(setting(root, "set.delay", "set.delayDesc", chips(
            root,
            cx,
            "s-delay",
            delays.into_iter().map(|n| (n, root.i18n.tv("set.seconds", &[("n", &n.to_string())]), false)).collect(),
            &delay,
            |r, v, cx| set(r, SettingsPatch { launch_delay_seconds: Some((v) as i64), ..Default::default() }, cx),
        ),
    ));
    launcher.push(fold(root, cx, "launch-more", root.tr("set.g.rare"), None, None, rare));
    columns(wide, vec![group(None, windows), section("logIn", root.tr("set.g.client"), launcher)],
        vec![section("monitor", root.tr("set.g.win"), win)])
}

// ───────────────────────── Staying in game ─────────────────────────

fn perf(root: &Root, wide: bool, cx: &mut Context<Root>) -> Vec<Div> {
    let st = st(root);
    let accounts = root.accounts();
    let total = accounts.len();
    let on_n = accounts.iter().filter(|a| a.auto_rejoin).count();
    let all_on = total > 0 && on_n == total;
    let ids: Vec<String> = accounts.iter().map(|a| a.id.as_str().to_string()).collect();
    let set_rejoin = move |r: &mut Root, on: bool, ids: &[String], cx: &mut Context<Root>| {
        r.ask_typed::<i64>(Cmd::SetAutoRejoin { enabled: on, ids: ids.to_vec() }, cx, move |r, n| {
            let text = r.i18n.tn(if on { "t.rejoinOn" } else { "t.rejoinOff" }, n, &[]);
            r.ok(text);
        })
    };
    let rejoin = {
        let this = cx.entity().downgrade();
        Switch::new("s-rejoin", all_on).on_toggle(move |on, window, cx| {
            let (on, ids) = (*on, ids.clone());
            let _ = this.update(cx, |r, cx| {
                // On for some only: each was chosen, and one press would write over them all.
                if on_n > 0 && !all_on {
                    let count = [("n", on_n.to_string()), ("total", total.to_string())];
                    let words: Vec<(&str, &str)> = count.iter().map(|(k, v)| (*k, v.as_str())).collect();
                    let (title, text, ok) = (r.tr("set.rejoin"), r.i18n.tv("set.rejoinAsk", &words), r.i18n.tv("set.rejoinAll", &words));
                    r.confirm(title, text, ok, false, None, window, cx, move |r, cx| set_rejoin(r, true, &ids, cx));
                } else {
                    set_rejoin(r, on, &ids, cx);
                }
            });
        })
    }
    .disabled(total == 0);
    let rejoin_ctl = div()
        .flex()
        .items_center()
        .gap(px(10.))
        .when(on_n > 0 && !all_on, |d| {
            d.child(div().text_size(px(T_S)).text_color(c(MUTED)).child(root.i18n.tv("set.rejoinCount", &[("n", &on_n.to_string()), ("total", &total.to_string())])))
        })
        .child(rejoin);
    let hop = st.hop_above_players as i64;
    let mut hops: Vec<(i64, String, bool)> = vec![(0, root.tr("set.hopOff"), false)];
    for n in [1, 2, 3, 5, 8, 10, 15, 20] {
        hops.push((n, if n == 1 { root.tr("set.hopN1") } else { root.i18n.tv("set.hopN", &[("n", &n.to_string())]) }, false));
    }
    let wait_ctl = {
        let now = st.rejoin_wait_seconds as i64;
        let mut waits: Vec<i64> = vec![0, 10, 30, 60, 120];
        if !waits.contains(&now) {
            waits.push(now);
            waits.sort_unstable();
        }
        let items = waits.into_iter().map(|n| (n, if n == 0 { root.tr("set.rejoinWait0") } else if n % 60 == 0 { root.i18n.tv("set.minutesN", &[("n", &(n / 60).to_string())]) } else { root.i18n.tv("set.seconds", &[("n", &n.to_string())]) }, false)).collect();
        chips(root, cx, "s-rejoin-wait", items, &now, |r, v, cx| set(r, SettingsPatch { rejoin_wait_seconds: Some((v) as i64), ..Default::default() }, cx))
    };
    let every_ctl = {
        let now = st.anti_afk_minutes as i64;
        let mut every: Vec<i64> = vec![5, 8, 10, 12, 15, 18];
        if !every.contains(&now) {
            every.push(now);
            every.sort_unstable();
        }
        let items = every.into_iter().map(|n| (n, root.i18n.tv("set.minutesN", &[("n", &n.to_string())]), false)).collect();
        chips(root, cx, "s-afk-every", items, &now, |r, v, cx| set(r, SettingsPatch { anti_afk_minutes: Some((v) as i64), ..Default::default() }, cx))
    };
    let afk_sw = switch("s-antiafk", st.anti_afk, cx, |r, on, cx| set(r, SettingsPatch { anti_afk: Some(on), ..Default::default() }, cx)).into_any_element();
    let afk_kids = vec![
        setting(root, "set.antiAfkEvery", "set.antiAfkEveryDesc", every_ctl),
        row_wide(root.tr("set.antiAfkKey"), Some(root.tr("set.antiAfkKeyDesc")), afk_key(root, st, cx)),
    ];
    let hop_ctl = chips(root, cx, "s-hop", hops, &hop, |r, v, cx| set(r, SettingsPatch { hop_above_players: Some((v) as i64), ..Default::default() }, cx));
    let mut rejoin_kids = vec![
        setting(root, "set.rejoinWait", "set.rejoinWaitDesc", wait_ctl),
        setting(root, "set.rejoinSame", "set.rejoinSameDesc", switch("s-rejoin-same", st.rejoin_same_server, cx, |r, on, cx| set(r, SettingsPatch { rejoin_same_server: Some(on), ..Default::default() }, cx))),
        setting(root, "set.hop", "set.hopDesc", hop_ctl),
    ];
    if hop > 0 || finding() {
        let interval = i64::from(st.hop_interval_minutes);
        let options = bk_base::cmd::HOP_INTERVAL_MINUTES.into_iter().map(|n| {
            let label = if n == 0 { root.tr("set.hopOff") } else { root.i18n.tv("set.minutesN", &[("n", &n.to_string())]) };
            (i64::from(n), label, false)
        }).collect();
        let ctl = chips(root, cx, "s-hop-interval", options, &interval, |r, v, cx| {
            set(r, SettingsPatch { hop_interval_minutes: Some(v), ..Default::default() }, cx)
        });
        rejoin_kids.push(setting(root, "set.hopInterval", "set.hopIntervalDesc", ctl));
    }
    let keep = vec![
        fold(root, cx, "anti-afk", root.tr("set.antiAfk"), Some(root.tr("set.antiAfkDesc")), Some(afk_sw), afk_kids),
        fold(root, cx, "rejoin", root.tr("set.rejoin"), Some(root.tr("set.rejoinDesc")), Some(rejoin_ctl.into_any_element()), rejoin_kids),
        row_by_folds(
            root.tr("set.autoSolveCaptcha"),
            Some(root.tr("set.autoSolveCaptchaDesc")),
            switch("s-auto-solve-captcha", st.auto_solve_captcha, cx, |r, on, cx| set(r, SettingsPatch { auto_solve_captcha: Some(on), ..Default::default() }, cx)),
        ),
    ];
    let heavy = st.restart_above_mb as i64;
    let mut heavies: Vec<(i64, String, bool)> = vec![(0, root.tr("set.heavyOff"), false)];
    for g in [3, 4, 6, 8] {
        heavies.push((g * 1024, root.i18n.tv("set.heavyAbove", &[("n", &g.to_string())]), false));
    }
    // (The RAM and CPU limits, Save RAM and the played window first are in Roblox settings' Custom, with the rest a
    // mode sets.)
    let memory = vec![
        setting(root, "set.memWarn", "set.memWarnDesc", switch("s-memwarn", st.memory_warnings, cx, |r, on, cx| set(r, SettingsPatch { memory_warnings: Some(on), ..Default::default() }, cx))),
        setting(root, "set.heavy", "set.heavyDesc", chips(root, cx, "s-heavy", heavies, &heavy, |r, v, cx| set(r, SettingsPatch { restart_above_mb: Some((v) as i64), ..Default::default() }, cx))),
        setting(root, "ram.clean", "ram.cleanDesc", Button::new("s-clean-ram", root.tr("ram.open")).icon("shield").small().on_click(cx.listener(|r, _, w, cx| crate::clean_ram::open(r, w, cx)))),
    ];
    // Long custom profiles have a column of their own.
    let custom = root.settings.rc_custom || roblox::level_now(st).is_none();
    let profile = roblox::config(root, cx);
    let memory = section("chip", "RAM".into(), memory);
    let keep = section("activity", root.tr("set.g.keep"), keep);
    if custom || !wide {
        columns(wide, vec![profile], vec![memory, keep])
    } else {
        columns(true, vec![profile, keep], vec![memory])
    }
}

// ───────────────────────── Notifications ─────────────────────────

const NOTIFY_KINDS: [&str; 5] = ["drop", "schedule", "signin", "ram", "launch"];

fn notify(root: &Root, wide: bool, cx: &mut Context<Root>) -> Vec<Div> {
    let on = root.state.notifications;
    let off: Vec<String> = root.state.notify_off.clone();
    let kinds: Vec<AnyElement> = NOTIFY_KINDS
        .iter()
        .enumerate()
        .map(|(i, k)| {
            let kind = k.to_string();
            let sw = Switch::new(("s-notify-k", i), !off.contains(&kind)).disabled(!on).on_toggle({
                let this = cx.entity().downgrade();
                move |v, _, cx| {
                    let (v, kind) = (*v, kind.clone());
                    let _ = this.update(cx, |r, cx| r.ask_typed::<()>(Cmd::SetNotifications { enabled: v, kind: Some(kind.to_string()) }, cx, |_, _| {}));
                }
            });
            div().when(!on, |d| d.opacity(0.5)).child(row(root.tr(&format!("set.notify.{k}")), None, sw)).into_any_element()
        })
        .collect();
    let phone = &root.state.phone;
    let phone_on = phone.enabled;
    let mut phone_rows = Vec::new();
    let topic = phone.topic.as_str().to_string();
    if phone_on && !topic.is_empty() {
        let mut desc = root.tr("set.phoneTopicDesc");
        if !phone.error.as_deref().unwrap_or_default().is_empty() {
            desc = format!("{desc} {}", phone.error.as_deref().unwrap_or_default());
        }
        let copy = topic.clone();
        phone_rows.push(row_el(
            root.tr("set.phoneTopic"),
            root.tr("set.phoneTopic"),
            Some(desc),
            div()
                .flex()
                .items_center()
                .gap(px(8.))
                .child(div().w(px(240.)).child(crate::kit::field(&root.phone_topic, None).h(px(H_M))))
                .child(Button::new("s-phone-copy", root.tr("set.phoneCopy")).icon("copy").small().quiet().on_click(cx.listener(move |r, _, _, cx| {
                    cx.write_to_clipboard(ClipboardItem::new_string(copy.clone()));
                    r.ok(r.tr("set.phoneCopied"));
                    cx.notify();
                })))
                .child(Button::new("s-phone-test", root.tr("set.phoneTest")).small().on_click(cx.listener(|r, _, _, cx| {
                    r.ask_typed::<()>(Cmd::PhoneTest, cx, |r, _| r.ok(r.tr("set.phoneSent")))
                }))),
        ));
    }
    let skipped = Some(&root.state.skip_confirm).map(Vec::len).unwrap_or(0) as i64;
    let asks = vec![row(
        root.tr("set.asks"),
        Some(if skipped > 0 { root.i18n.tn("set.asksN", skipped, &[]) } else { root.tr("set.asksNone") }),
        Button::new("s-asks", root.tr("set.asksBtn")).small().disabled(skipped == 0).on_click(cx.listener(|r, _, _, cx| {
            r.ask_typed::<()>(Cmd::ResetSkipConfirm, cx, |r, _| r.ok(r.tr("set.asksDone")))
        })),
    )];
    let daily = root.state.daily_sign_in_check;
    let mut daily_desc = root.tr("set.dailyDesc");
    if let Some(at) = root.state.last_sign_in_check.map(|t| t.unix_secs()) {
        let local = at + crate::time::utc_offset_secs();
        let today = (crate::time::now_secs() + crate::time::utc_offset_secs()).div_euclid(86400);
        let hm = format!("{:02}:{:02}", local.rem_euclid(86400) / 3600, local.rem_euclid(3600) / 60);
        let when = if local.div_euclid(86400) == today {
            hm
        } else {
            let t = local.div_euclid(86400) * 86400;
            let date = civil_dm(t / 86400);
            format!("{date} {hm}")
        };
        daily_desc = format!("{daily_desc} {}", root.i18n.tv("set.dailyLast", &[("t", &when)]));
    }
    let notify_sw = switch("s-notify", on, cx, |r, on, cx| r.ask_typed::<()>(Cmd::SetNotifications { enabled: on, kind: None }, cx, |_, _| {}));
    // How many of the kinds are on, before the switch that turns them all on or off.
    let kinds_on = NOTIFY_KINDS.iter().filter(|k| !off.iter().any(|o| o == *k)).count();
    let notify_sw = div().flex().items_center().gap(px(10.))
        .when(on && kinds_on < NOTIFY_KINDS.len(), |d| d.child(now_text(format!("{kinds_on}/{}", NOTIFY_KINDS.len()))))
        .child(notify_sw).into_any_element();
    let mut main = vec![fold(root, cx, "notify", root.tr("set.notify"), Some(root.tr("set.notifyDesc")), Some(notify_sw), kinds)];
    let phone_sw = switch("s-phone", phone_on, cx, |r, on, cx| r.ask_typed::<()>(Cmd::SetPhone { topic: None, enabled: Some(on) }, cx, |_, _| {})).into_any_element();
    if phone_rows.is_empty() {
        main.push(setting(root, "set.phoneOn", "set.phoneDesc", phone_sw));
    } else {
        main.push(fold(root, cx, "phone", root.tr("set.phoneOn"), Some(root.tr("set.phoneDesc")), Some(phone_sw), phone_rows));
    }
    main.push(row_by_folds(
        root.tr("set.daily"),
        Some(daily_desc),
        switch("s-daily", daily, cx, |r, on, cx| r.ask_typed::<()>(Cmd::SetDailySignInCheck { enabled: on }, cx, |_, _| {})),
    ));
    columns(wide, vec![group(None, main)], vec![section("message", root.tr("set.g.asks"), asks)])
}

// ───────────────────────── Security ─────────────────────────

/// Something was typed in the master password's boxes: an old problem goes, and the new one's strength shows.
pub fn password_typed(r: &mut Root, cx: &mut Context<Root>) {
    let new = r.pw_new.read(cx).value().to_string();
    r.settings.pw_msg = (!new.is_empty()).then(|| {
        let word = r.tr(&format!("lock.strength.{}", crate::pages::lock::strength(&new).1));
        (r.i18n.tv("set.pwStrength", &[("s", &word)]), false)
    });
}

/// Change password: checked in the order the boxes are filled, then the app is asked ("changePassword").
pub fn change_password(r: &mut Root, window: &mut Window, cx: &mut Context<Root>) {
    if r.settings.pw_busy {
        return;
    }
    let (cur, new, new2) = (r.pw_cur.read(cx).value().to_string(), r.pw_new.read(cx).value().to_string(), r.pw_new2.read(cx).value().to_string());
    let fail = |r: &mut Root, key: &str, cx: &mut Context<Root>| {
        r.settings.pw_msg = Some((r.tr(key), true));
        cx.notify();
    };
    if cur.is_empty() {
        return fail(r, "set.pwNeedCur", cx);
    }
    if new.chars().count() < 6 {
        return fail(r, "set.pwShort", cx);
    }
    if new.trim().is_empty() {
        return fail(r, "lock.blank", cx);
    }
    if new == cur {
        return fail(r, "set.pwSame", cx);
    }
    if new != new2 {
        return fail(r, "set.pwMismatch", cx);
    }
    let Some(link) = r.link.clone() else { return };
    r.settings.pw_busy = true;
    r.settings.pw_msg = None;
    cx.notify();
    let rx = link.typed::<()>(Cmd::ChangePassword { current: cur.to_string(), next: new.to_string() });
    cx.spawn_in(window, async move |this, cx| {
        let answer = rx.await;
        let _ = this.update_in(cx, |r, window, cx| {
            r.settings.pw_busy = false;
            match answer {
                Ok(Ok(_)) => {
                    for e in [r.pw_cur.clone(), r.pw_new.clone(), r.pw_new2.clone()] {
                        e.update(cx, |s, cx| s.set_value("", window, cx));
                    }
                    r.settings.pw_msg = None;
                    r.toast = Some((r.tr("set.pwDone"), "ok".into()));
                }
                Ok(Err(e)) => r.settings.pw_msg = Some((e.to_string(), true)),
                Err(_) => {}
            }
            cx.notify();
        });
    })
    .detach();
}

const AUTO_LOCK: [i64; 7] = [0, 5, 10, 15, 30, 60, 120];

fn security(root: &Root, wide: bool, cx: &mut Context<Root>) -> Vec<Div> {
    let mut out = Vec::new();
    let mut vault_group = None;
    let vaults = &root.state.vaults;
    let open = vaults.open.as_deref().unwrap_or_default();
    if Some(&vaults.list).is_some_and(|l| l.iter().any(|v| v.id.as_str() == open && !open.is_empty())) {
        let name = Some(&vaults.list).and_then(|l| l.iter().find(|v| v.id.as_str() == open)).map(|v| v.name.as_str().to_string()).unwrap_or_default();
        vault_group = Some(section("key", root.tr("vault.group"),
            vec![
                setting(root, "vault.name", "vault.nameDesc", field(&root.s_vault_name, None).w(px(220.))),
                // Its picture on the lock screen, instead of the first letter of its name.
                setting(root, "vault.picture", "vault.pictureDesc", {
                    let picture = vaults.picture.as_deref();
                    let (id, id2) = (open.to_string(), open.to_string());
                    div()
                        .flex()
                        .items_center()
                        .gap(px(8.))
                        .child(crate::pages::lock::face(open, &name, picture, 32., R_S, 14., cx))
                        .when(picture.is_some(), |d| {
                            d.child(Button::new("s-vault-pic-x", root.tr("vault.pictureRemove")).small().on_click(cx.listener(move |r, _, _, cx| r.ask_typed::<()>(Cmd::ClearVaultPicture { id: id.to_string() }, cx, |_, _| {}))))
                        })
                        .child(Button::new("s-vault-pic", root.tr("vault.pick")).icon("image").small().on_click(cx.listener(move |r, _, _, cx| r.ask_typed::<()>(Cmd::PickVaultPicture { id: id2.to_string() }, cx, |_, _| {}))))
                }),
                row(root.tr("vault.ask"), None, switch("s-vault-ask", vaults.ask, cx, |r, on, cx| r.ask_typed::<()>(Cmd::SetAskVault { enabled: on }, cx, |_, _| {}))),
                row(
                    root.tr("vault.switch"),
                    Some(root.tr("vault.switchDesc")),
                    Button::new("s-vault-pick", root.tr("vault.switch")).icon("repeat").small().on_click(cx.listener(|r, _, _, cx| r.ask_typed::<()>(Cmd::PickVault, cx, |_, _| {}))),
                ),
            ],
        ));
    }
    // The master password: the current one, the new one twice (SecurityPage.tsx's pw-form).
    let boxed = |label: &str, e: &Entity<gpui_kit::component::input::InputState>| {
        div()
            .flex()
            .flex_col()
            .gap(px(6.))
            .child(div().text_size(px(T_S)).font_weight(FontWeight::MEDIUM).text_color(c(TEXT_2)).child(root.tr(label)))
            .child(field(e, None).w(px(340.)))
    };
    let pw_form = vec![
            div()
                .px(px(ROW_X))
                .py(px(16.))
                .flex()
                .flex_col()
                .gap(px(12.))
                .child(boxed("set.pwLabelCur", &root.pw_cur))
                .child(boxed("set.pwLabelNew", &root.pw_new))
                .child(boxed("set.pwLabelNew2", &root.pw_new2))
                .child(
                    div()
                        .pt(px(2.))
                        .flex()
                        .items_center()
                        .gap(px(12.))
                        .child(Button::new("pw-btn", root.tr("set.pwBtn")).primary().on_click(cx.listener(|r, _, window, cx| change_password(r, window, cx))))
                        .when_some(root.settings.pw_msg.clone(), |d, (text, bad)| d.child(div().min_w_0().text_size(px(T_S)).text_color(c(if bad { BAD } else { MUTED })).child(text))),
                )
                .into_any_element(),
        ];
    let lock = st(root).auto_lock_minutes as i64;
    let words = |n: i64| {
        if n == 0 {
            root.tr("set.autoLock.never")
        } else if n < 60 {
            root.i18n.tv("set.autoLock.min", &[("n", &n.to_string())])
        } else if n == 60 {
            root.tr("set.autoLock.hour1")
        } else {
            root.i18n.tv("set.autoLock.hours", &[("n", &(n / 60).to_string())])
        }
    };
    out.push(section("shieldCheck", root.tr("set.g.security"),
        vec![
            fold(root, cx, "password", root.tr("set.master"), None, None, pw_form),
            setting(root, "set.autoLock", "set.autoLockDesc", chips(root, cx, "s-autolock", AUTO_LOCK.iter().map(|n| (*n, words(*n), false)).collect(), &lock, |r, v, cx| set(r, SettingsPatch { auto_lock_minutes: Some((v) as i64), ..Default::default() }, cx)),
            ),
        ],
    ));
    let (copies, files) = backup(root, cx);
    let mut left = Vec::new();
    left.extend(vault_group);
    left.extend(out);
    columns(wide, left, vec![copies, files])
}

// ───────────────────────── Backup & data ─────────────────────────

/// The backups (their folder, the last one, putting one back, accounts from another file), and where Bloxkeep keeps
/// its files: Security & data's second and last groups.
fn backup(root: &Root, cx: &mut Context<Root>) -> (Div, Div) {
    let bk = &root.state.backup;
    let folder = bk.folder.as_deref().unwrap_or_default().to_string();
    let has_folder = !folder.is_empty();
    let on = bk.enabled && has_folder;
    let mut rows = vec![setting(root, "bk.on", "bk.onDesc", switch("s-bk-on", on, cx, move |r, v, cx| {
            if v && !has_folder {
                r.ask_typed::<()>(Cmd::PickBackupFolder, cx, |_, _| {});
            } else {
                r.ask_typed::<()>(Cmd::SetBackup { enabled: Some(v), folder: None }, cx, |_, _| {});
            }
        }),
    )];
    // The folder: where it is (or that there is none), with Drive / OneDrive offered beside "Choose…" when found.
    let no_folder = root.tr("bk.noFolder");
    let suggested: Vec<(String, String)> =
        Some(&bk.suggested).map(|l| l.iter().map(|x| (x.path.as_str().to_string(), x.name.as_str().to_string())).collect()).unwrap_or_default();
    let mut ctl = div().flex().items_center().gap(px(8.));
    for (i, (p, n)) in suggested.into_iter().enumerate() {
        ctl = ctl.child(Button::new(("s-bk-use", i), root.i18n.tv("bk.use", &[("name", &n)])).small().quiet().icon("cloud").on_click(cx.listener(move |r, _, _, cx| {
            r.ask_typed::<()>(Cmd::SetBackup { enabled: None, folder: Some(p.clone().to_string()) }, cx, |_, _| {})
        })));
    }
    ctl = ctl
        .when(has_folder, |d| {
            d.child(IconButton::new("s-bk-open", "folder").tip(root.tr("set.openFolder")).on_click(cx.listener(|r, _, _, _| r.send(Cmd::OpenBackupFolder))))
        })
        .child(Button::new("s-bk-pick", root.tr("bk.choose")).small().on_click(cx.listener(|r, _, _, cx| r.ask_typed::<()>(Cmd::PickBackupFolder, cx, |_, _| {}))));
    rows.push(row_el(
        root.tr("bk.folder"),
        div()
            .flex()
            .flex_col()
            .gap(px(4.))
            .child(root.tr("bk.folder"))
            .child(path_text(if has_folder { &folder } else { &no_folder }))
            // None yet: nothing is backed up until one is chosen (BackupPage.tsx).
            .when(!has_folder, |d| d.child(div().text_size(px(T_S)).text_color(c(WARN)).child(root.tr("bk.needFolderDesc")))),
        None,
        ctl,
    ));
    if bk.cloud && bk.weak_password {
        rows.push(note("alert", root.tr("bk.weak"), WARN));
    }
    let last = bk.last_backup.map(|at| at.unix_secs());
    let status = match last {
        Some(at) => root.i18n.tv("bk.last", &[("t", &crate::time::ago(crate::time::now_secs() - at, &root.i18n))]),
        None => root.tr("bk.never"),
    };
    rows.push(row(
        status,
        Some(bk.error.as_deref().unwrap_or_default().to_string()).filter(|e| !e.is_empty()),
        Button::new("s-bk-now", root.tr("bk.now")).small().disabled(!has_folder).tip(if has_folder { String::new() } else { root.tr("bk.needFolder") }).on_click(cx.listener(|r, _, _, cx| {
            r.ask_typed::<()>(Cmd::BackupNow, cx, |r, _| r.ok(r.tr("bk.done")))
        })),
    ));

    let asking = root.settings.asking == Some("restore");
    rows.push(row(
        root.tr("bk.restore"),
        Some(root.tr("bk.restoreDesc")),
        Button::new("s-bk-restore", root.tr("bk.restoreBtn")).small().disabled(asking).on_click(cx.listener(|r, _, _, cx| {
            r.settings.asking = Some("restore");
            cx.notify();
        })),
    ));
    if asking {
        rows.push(
            div()
                .px(px(ROW_X))
                .py(px(12.))
                .flex()
                .flex_col()
                .gap(px(10.))
                .bg(ca(BAD, 0.06))
                .child(div().text_size(px(T_M)).font_weight(FontWeight::SEMIBOLD).child(root.tr("bk.restoreConfirmTitle")))
                .child(div().text_size(px(T_S)).text_color(c(TEXT_2)).child(crate::i18n::plain(&root.tr("bk.restoreConfirm"))))
                .child(
                    div()
                        .flex()
                        .justify_end()
                        .gap(px(8.))
                        .child(Button::new("s-bk-no", root.tr("common.cancel")).small().on_click(cx.listener(|r, _, _, cx| {
                            r.settings.asking = None;
                            cx.notify();
                        })))
                        .child(Button::new("s-bk-yes", root.tr("bk.restoreBtn")).small().danger().on_click(cx.listener(|r, _, _, cx| {
                            r.settings.asking = None;
                            r.ask_typed::<()>(Cmd::RestoreBackup, cx, |_, _| {});
                        }))),
                )
                .into_any_element(),
        );
    }

    let paths = &root.state.paths;
    let mut data = vec![row_el(
        root.tr("set.dataPath"),
        div().flex().flex_col().gap(px(4.)).child(root.tr("set.dataPath")).child(path_text(root.state.data_path.as_str())),
        None,
        Button::new("s-open-data", root.tr("set.openFolder")).icon("folder").small().on_click(cx.listener(|r, _, _, _| r.send(Cmd::OpenDataFolder))),
    )];
    for (k, p, title, btn) in [("vault", paths.vault.as_deref().unwrap_or_default(), "set.vaultPath", "set.showFile"), ("log", paths.log.as_str(), "set.logPath", "set.showFile"), ("app", paths.app.as_str(), "set.appPath", "set.openFolder")] {
        if p.is_empty() {
            continue;
        }
        data.push(row_el(
            root.tr(title),
            div().flex().flex_col().gap(px(4.)).child(root.tr(title)).child(path_text(p)),
            None,
            Button::new(SharedString::from(format!("s-show-{k}")), root.tr(btn)).icon("folder").small().on_click(cx.listener(move |r, _, _, _| {
                r.send(Cmd::ShowPath { which: k.to_string() })
            })),
        ));
    }
    // Accounts from another Bloxkeep file (a backup, or another PC's vault): the ones here stay as they are.
    rows.push(setting(root, "iv.setRow", "iv.setRowDesc", Button::new("s-import", root.tr("iv.setBtn")).icon("download").small().on_click(cx.listener(|r, _, window, cx| crate::pages::import_vault::open(r, window, cx))),
    ));
    (section("cloud", root.tr("bk.title"), rows), section("folder", root.tr("set.data"), data))
}

// ───────────────────────── Bloxkeep ─────────────────────────

const HOTKEYS: [(&str, &str); 5] = [("H", "set.hk.hide"), ("M", "set.hk.min"), ("N", "set.hk.next"), ("A", "set.hk.arrange"), ("B", "set.hk.open")];

fn updates(root: &Root, wide: bool, cx: &mut Context<Root>) -> Vec<Div> {
    let u = &root.state.update;
    let supported = u.supported;
    let status = u.status.as_str();
    let v = u.version.as_deref().unwrap_or_default();
    // The time; on another day than today, the date too (UpdatesPage.tsx).
    let when = u.checked_at.as_deref().and_then(crate::time::iso_secs).map(|at| {
        let l = at + crate::time::utc_offset_secs();
        let hm = format!("{:02}:{:02}", l.rem_euclid(86400) / 3600, l.rem_euclid(3600) / 60);
        let today = (crate::time::now_secs() + crate::time::utc_offset_secs()).div_euclid(86400);
        if l.div_euclid(86400) == today { hm } else { format!("{} {hm}", civil_dm(l.div_euclid(86400))) }
    });
    let text = if !supported {
        root.tr("upd.unsupported")
    } else {
        match status {
            "checking" => root.tr("upd.checking"),
            "downloading" => root.i18n.tv("upd.downloading", &[("v", v), ("p", &u.progress.to_string())]),
            "ready" if u.quiet => root.tr("upd.readyQuiet"),
            "ready" => root.i18n.tv(if u.auto { "upd.readyAuto" } else { "upd.ready" }, &[("v", v)]),
            "upToDate" => root.tr("upd.latest") + &when.map(|w| format!(", {}", root.i18n.tv("upd.checkedAt", &[("t", &w)]))).unwrap_or_default(),
            "error" if !u.error.as_deref().unwrap_or_default().is_empty() => format!("{}: {}", root.tr("upd.error"), u.error.as_deref().unwrap_or_default()),
            "error" => root.tr("upd.error"),
            _ if u.auto => root.tr("upd.idle"),
            _ => root.tr("upd.off"),
        }
    };
    let ready = status == "ready" && !u.quiet;
    let ctl: AnyElement = if !supported {
        div().into_any_element()
    } else if ready {
        Button::new("s-upd-apply", root.tr("upd.restart")).icon("refresh").small().primary().on_click(cx.listener(|r, _, _, cx| r.ask_typed::<()>(Cmd::ApplyUpdate, cx, |_, _| {}))).into_any_element()
    } else {
        Button::new("s-upd-check", root.tr("upd.check"))
            .icon("refresh")
            .small()
            .disabled(matches!(status, "checking" | "downloading" | "ready"))
            .on_click(cx.listener(|r, _, _, cx| r.ask_typed::<()>(Cmd::CheckUpdates, cx, |_, _| {})))
            .into_any_element()
    };
    // The update box again, for one it offers (downloading or downloaded, not a quiet fix): closed with Later or Skip
    // this version, it shows only here.
    let offered = supported && matches!(status, "ready" | "downloading") && (!u.quiet || u.staged) && !v.is_empty();
    let ctl: AnyElement = if offered {
        let see = Button::new("s-upd-open", root.tr("upd.open")).small().on_click(cx.listener(|r, _, _, cx| r.reopen_update(cx)));
        div().flex().items_center().gap(px(8.)).child(see).child(ctl).into_any_element()
    } else {
        ctl
    };
    let auto_sw = switch("s-autoupd", u.auto, cx, |r, on, cx| r.ask_typed::<()>(Cmd::SetAutoUpdate { enabled: on }, cx, |_, _| {})).disabled(!supported).into_any_element();
    let beta = vec![setting(root, "upd.beta", "upd.betaDesc", switch("s-betaupd", u.beta, cx, |r, on, cx| r.ask_typed::<()>(Cmd::SetBetaUpdates { enabled: on }, cx, |_, _| {})).disabled(!supported),
    )];
    let auto_row = fold(root, cx, "auto-update", root.tr("upd.auto"), None, Some(auto_sw), beta);
    let upd = vec![row_by_folds(format!("Bloxkeep {}", u.current.as_str()), Some(text), ctl), auto_row];

    let keys = &root.state.hotkeys;
    let keys_on = keys.on;
    // A single column inside the fold leaves room for translated action names.
    let mut chips_line = div().flex().flex_col().gap(px(8.)).py(px(12.)).pr(px(ROW_X)).text_size(px(T_S)).text_color(c(TEXT_2));
    let kbd = |k: &str| div().px(px(6.)).py(px(1.)).rounded(px(R_XS)).bg(ca(WHITE, 0.08)).text_color(c(TEXT_2)).child(k.to_string());
    for (k, key) in HOTKEYS.iter() {
        let combo = div().w(px(112.)).flex_none().flex().items_center().gap(px(3.)).text_color(c(MUTED)).child(kbd("Ctrl")).child("+").child(kbd("Alt")).child("+").child(kbd(k));
        chips_line = chips_line.child(div().flex().items_center().gap(px(8.)).min_w_0().child(combo).child(div().flex_1().min_w_0().child(root.tr(key))));
    }
    let taken: Vec<String> = keys.taken.clone();
    // One the keyboard types a character with (AltGr is Ctrl+Alt) is said too, when its hook was refused.
    let typing: Vec<String> = keys.typing.clone();
    let keys_toggle = switch("s-hotkeys", keys_on, cx, |r, on, cx| r.ask_typed::<()>(Cmd::SetHotkeys { enabled: on }, cx, |_, _| {}));
    let mut app = vec![
        setting(root, "set.boot", "set.bootDesc", switch("s-boot", root.state.start_with_windows, cx, |r, on, cx| {
            r.ask_typed::<()>(Cmd::SetStartWithWindows { enabled: on }, cx, |_, _| {})
        })),
        setting(root, "set.tray", "set.trayDesc", switch("s-tray", root.state.close_to_tray, cx, |r, on, cx| {
            r.ask_typed::<()>(Cmd::SetCloseToTray { enabled: on }, cx, |_, _| {})
        })),
        fold(root, cx, "hotkeys", root.tr("set.hotkeys"), None, Some(keys_toggle.into_any_element()), vec![chips_line.into_any_element()]),
    ];
    for (which, keys) in [("set.hotkeysTaken", taken), ("set.hotkeysTyping", typing)] {
        if keys_on && !keys.is_empty() {
            app.push(note("alert", root.i18n.tv(which, &[("keys", &keys.join(", "))]), WARN));
        }
    }
    let link = |id: &'static str, icon_name: &'static str, label: String, cmd: Cmd| {
        Button::new(id, label).icon(icon_name).small().on_click(cx.listener(move |r, _, _, _| r.send(cmd.clone())))
    };
    let help = vec![
        // Straight to the person who makes Bloxkeep: something that doesn't work, or an idea.
        setting(root, "fb.title", "fb.rowDesc", Button::new("s-feedback", root.tr("fb.open")).icon("message").small().on_click(cx.listener(|r, _, window, cx| crate::pages::extras::open_feedback(r, window, cx))),
        ),
        row(
            root.tr("wn.heading"),
            None,
            Button::new("s-whatsnew", root.tr("common.show")).icon("news").small().on_click(cx.listener(|r, _, _, cx| crate::pages::extras::ask_whats_new(r, cx))),
        ),
        setting(root, "help.title", "help.desc", link("s-guide", "book", root.tr("help.open"), Cmd::OpenGuide)),
        setting(root, "dc.title", "dc.desc", link("s-discord", "discord", root.tr("dc.open"), Cmd::OpenDiscord)),
        setting(root, "star.title", "star.desc", link("s-github", "star", root.tr("star.open"), Cmd::OpenGitHub)),
    ];
    let counted = root.state.count_online;
    let rare = vec![
        // Hardware acceleration of the windows still drawn as web pages (mini window, macro panel, sign-in browser):
        // off is the safe rendering WebView2 starts with (UpdatesPage.tsx's s-gpu).
        setting(root, "set.gpu", "set.gpuDesc", switch("s-gpu", !root.state.safe_rendering, cx, |r, on, cx| r.ask_typed::<()>(Cmd::SetRendering { gpu: on }, cx, |_, _| {})),
        ),
        row(
            root.tr("onl.title"),
            Some(root.tr("onl.desc")),
            switch("s-online", counted, cx, |r, on, cx| r.ask_typed::<()>(Cmd::SetCountOnline { enabled: on }, cx, |_, _| {})),
        ),
    ];
    columns(wide,
        vec![section("download", root.tr("upd.title"), upd), section("monitor", root.tr("set.g.app"), app)],
        vec![section("book", root.tr("fb.group"), help), section("sliders", root.tr("set.g.rare"), rare)])
}
