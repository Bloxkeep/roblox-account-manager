// What the bot says, in English and Vietnamese, in Bloxkeep's Discord style (docs/discord-style.md): one embed, the news in
// the title, the colour for how it went, short fields three to a row, Discord timestamps, the watch's own words. A Roblox
// update is a card instead (Discord's newer layout): a heading, a picture for what it means, and what changed in it.
use crate::js::{self, obj};
use crate::sources::{release, REPO};
use regex::Regex;
use serde_json::Value;
use std::sync::OnceLock;

pub const LOGO: &str = "https://raw.githubusercontent.com/Bloxkeep/roblox-account-manager/main/docs/brand/bloxkeep.png";
pub const SITE: &str = "https://bloxkeep.github.io/roblox-account-manager/";
const WATCH_DOCS: &str = "https://github.com/Bloxkeep/roblox-account-manager/blob/main/docs/roblox-watch.md";
const STATUS_PAGE: &str = "https://status.roblox.com";
// The pictures beside a Roblox update, one per verdict (docs/brand/bot/make-icons.py draws them).
const ICONS: &str = "https://raw.githubusercontent.com/Bloxkeep/roblox-account-manager/main/docs/brand/bot";
/** ICON[verdict] ?? 'checking' */
fn icon(verdict: &Value) -> &'static str {
    match verdict.as_str() {
        Some("same") => "same",
        Some("changed") | Some("renamed") => "changed",
        Some("gone") => "gone",
        Some("first") => "first",
        _ => "checking",
    }
}
/** The flag that makes a message one of Discord's newer layouts (components only: no content, no embeds). */
pub const CARD: i64 = 1 << 15;
fn setup_url() -> String {
    format!("{REPO}/releases/latest/download/Bloxkeep-Setup.exe")
}
fn offline_url() -> String {
    format!("{REPO}/releases/latest/download/Bloxkeep-Setup-Offline.exe")
}
fn portable_url() -> String {
    format!("{REPO}/releases/latest/download/Bloxkeep-Portable.zip")
}
pub const COLOR_GREEN: i64 = 0x57F287;
pub const COLOR_YELLOW: i64 = 0xFEE75C;
pub const COLOR_RED: i64 = 0xED4245;
pub const COLOR_BLURPLE: i64 = 0x5865F2;
pub const COLOR_GREY: i64 = 0x4E5058;
/** The community server's voice channel whose name says how many have Bloxkeep open now (setup.rs makes it, worker.rs renames it). */
pub fn count_channel_name(n: &str) -> String {
    format!("🟢 Using Bloxkeep: {n}")
}
/** COUNT_CHANNEL.test(name): /^🟢 Using Bloxkeep: /u */
pub fn is_count_channel(name: &str) -> bool {
    name.starts_with("🟢 Using Bloxkeep: ")
}

// English by default (Bloxkeep's convention). The Vietnamese strings are kept for a later per-server language option:
// return 'vi' from the server's locale here to turn it on.
pub fn lang(_locale: Option<&str>) -> &'static str {
    "en"
}

/** VERDICT[l][v] ?? VERDICT[l].null: the word, the colour, the sentence. */
fn verdict(l: &str, v: &Value) -> (&'static str, i64, &'static str) {
    let key = match v {
        Value::String(s) => s.as_str(),
        Value::Null => "null",
        _ => "?",
    };
    match (key, l == "vi") {
        ("first", false) => ("Watching", COLOR_BLURPLE, "This is the first build the watch has seen, so there is nothing to compare it with yet."),
        ("same", false) => ("No change", COLOR_GREEN, "Nothing changed in the lock Multi-Roblox uses, so it should keep working."),
        ("changed", false) => ("May be blocked", COLOR_YELLOW, "Roblox changed the code that keeps it to one window. Try two windows before counting on Multi-Roblox."),
        ("renamed", false) => ("Lock renamed", COLOR_YELLOW, "Roblox renamed the lock Multi-Roblox uses. Bloxkeep holds the new name by itself; try two windows to be sure."),
        ("gone", false) => ("Likely blocked", COLOR_RED, "The lock Multi-Roblox uses is gone from this build, so Roblox will probably close each window when the next one opens."),
        (_, false) => ("Checking", COLOR_GREY, "The Roblox watch hasn't checked this build yet."),
        ("first", true) => ("Đang theo dõi", COLOR_BLURPLE, "Đây là bản đầu tiên Roblox watch thấy, nên chưa có gì để so."),
        ("same", true) => ("Không đổi", COLOR_GREEN, "Phần khoá Multi-Roblox dựa vào không đổi, nên vẫn mở được nhiều cửa sổ."),
        ("changed", true) => ("Có thể bị chặn", COLOR_YELLOW, "Roblox đã sửa phần giữ một cửa sổ. Thử mở hai cửa sổ trước khi dùng Multi-Roblox."),
        ("renamed", true) => ("Khoá đổi tên", COLOR_YELLOW, "Roblox đổi tên khoá Multi-Roblox dùng. Bloxkeep đã tự giữ cả tên mới; thử mở hai cửa sổ cho chắc."),
        ("gone", true) => ("Gần như bị chặn", COLOR_RED, "Bản này không còn khoá Multi-Roblox dùng, nên Roblox nhiều khả năng sẽ đóng cửa sổ cũ mỗi khi mở cửa sổ mới."),
        (_, true) => ("Đang kiểm tra", COLOR_GREY, "Roblox watch chưa kiểm tra xong bản này."),
    }
}

fn state_word(l: &str, code: f64) -> Option<&'static str> {
    if code.fract() != 0.0 {
        return None;
    }
    Some(match (code as i64, l == "vi") {
        (100, false) => "Working",
        (200, false) => "Maintenance",
        (300, false) => "Slow",
        (400, false) => "Partly down",
        (500, false) => "Down",
        (600, false) => "Security issue",
        (100, true) => "Bình thường",
        (200, true) => "Đang bảo trì",
        (300, true) => "Chậm",
        (400, true) => "Lỗi một phần",
        (500, true) => "Đang sập",
        (600, true) => "Sự cố bảo mật",
        _ => return None,
    })
}
/** STATE[l][code] ?? STATE[l][Math.floor(code / 100) * 100] ?? String(code) */
fn state(l: &str, code: f64) -> String {
    state_word(l, code).or_else(|| state_word(l, (code / 100.0).floor() * 100.0)).map(String::from).unwrap_or_else(|| js::num_str(code))
}
/** PART[l][name] */
fn part(l: &str, name: &str) -> Option<&'static str> {
    Some(match (name, l == "vi") {
        ("User", false) => "Website & app",
        ("Player", false) => "Playing",
        ("Creator", false) => "Creators",
        ("User", true) => "Website và app",
        ("Player", true) => "Vào game",
        ("Creator", true) => "Nhà sáng tạo",
        _ => return None,
    })
}
fn state_color(code: f64) -> i64 {
    if code <= 100.0 {
        COLOR_GREEN
    } else if code < 400.0 {
        COLOR_YELLOW
    } else {
        COLOR_RED
    }
}

/** W[l]: the bot's words in a language. */
pub struct Words {
    pub multi: &'static str,
    pub version: &'static str,
    pub released: &'static str,
    pub not_yet: &'static str,
    pub coming: fn(&str) -> String,
    pub live: fn(&str) -> String,
    pub fix: fn(&str) -> String,
    pub test_channel: &'static str,
    pub notes: &'static str,
    pub how: &'static str,
    pub on_test: &'static str,
    pub went_live: &'static str,
    pub whats_new: &'static str,
    pub better: &'static str,
    pub fixes: &'static str,
    pub fix_notes: &'static str,
    pub notes_later: fn(&str) -> String,
    pub of_all: fn(usize, usize) -> String,
    pub roblox_notes: &'static str,
    pub down: &'static str,
    pub down_said: &'static str,
    pub up: &'static str,
    pub up_said: &'static str,
    pub down_for: &'static str,
    pub status: &'static str,
    pub all_good: &'static str,
    pub incident: &'static str,
    pub bloxkeep_out: fn(&str) -> String,
    pub download: &'static str,
    pub site: &'static str,
    pub full_notes: &'static str,
    pub bloxkeep_is: fn(&str) -> String,
    pub bloxkeep_about: &'static str,
    pub next: &'static str,
    pub nothing: &'static str,
    pub roblox_now: &'static str,
    pub changed_at: &'static str,
    pub bloxkeep: &'static str,
    pub board: &'static str,
    pub get_bloxkeep: &'static str,
    pub installer: &'static str,
    pub offline: &'static str,
    pub portable: &'static str,
    pub official: fn(&str) -> String,
    pub needs: &'static str,
    pub out: &'static str,
    pub downloads_n: fn(&str) -> String,
    pub by_bot: &'static str,
    pub help: &'static str,
    pub add_bot: &'static str,
    pub cmds: [(&'static str, &'static str); 9],
    pub verify_title: &'static str,
    pub verify_about: &'static str,
    pub verify: &'static str,
    pub code_title: &'static str,
    pub code_about: &'static str,
    pub enter_code: &'static str,
    pub code_label: &'static str,
}

static EN: Words = Words {
    multi: "Multi-Roblox",
    version: "Version",
    released: "Released",
    not_yet: "Not yet",
    coming: |v| format!("Roblox {v} is coming"),
    live: |v| format!("Roblox {v} is live"),
    fix: |v| format!("Roblox {v} was updated"),
    test_channel: "Checked on Roblox's test channel",
    notes: "Release notes",
    how: "How the check works",
    on_test: "on Roblox's test channel",
    went_live: "live",
    whats_new: "What's new",
    better: "Improvements",
    fixes: "Fixes",
    fix_notes: "A small update within the same release.",
    notes_later: |v| format!("Roblox hasn't posted its notes for {v} yet. They'll show up here once it does."),
    of_all: |shown, all| format!("{shown} of {all} changes"),
    roblox_notes: "Roblox's notes",
    down: "Roblox is having problems",
    down_said: "Roblox says some of its services are not working right now.",
    up: "Roblox is working again",
    up_said: "All of Roblox is working again.",
    down_for: "Down for",
    status: "Roblox status",
    all_good: "All of Roblox is working.",
    incident: "Incident",
    bloxkeep_out: |v| format!("Bloxkeep {v} is out"),
    download: "Download",
    site: "Website",
    full_notes: "All the notes",
    bloxkeep_is: |v| format!("Bloxkeep {v}"),
    bloxkeep_about: "A free Windows app for your Roblox accounts: sign in once, open several Roblox windows at once, presets, auto-rejoin and play-time statistics. Everything stays on your PC.",
    next: "Coming",
    nothing: "Nothing yet",
    roblox_now: "Roblox now",
    changed_at: "Last change",
    bloxkeep: "Bloxkeep",
    board: "Roblox and Bloxkeep now",
    get_bloxkeep: "Get Bloxkeep",
    installer: "Installer",
    offline: "Offline installer",
    portable: "Portable ZIP",
    official: |site| format!("Official links are only here and on [the website]({site}). Bloxkeep is never sent in DMs or under YouTube videos."),
    needs: "Windows 10 or 11, 64-bit. Updates itself.",
    out: "Out",
    downloads_n: |n| format!("{n} downloads"),
    by_bot: "kept up to date by the bot",
    help: "What Bloxkeep's bot can do",
    add_bot: "Add to your server",
    cmds: [
        ("/multi", "Does Multi-Roblox work on the current Roblox, and on the one coming next"),
        ("/robloxstatus", "Is Roblox down right now"),
        ("/error", "What a Roblox error code means, what Bloxkeep does about it, and what you can do"),
        ("/download", "Get Bloxkeep"),
        ("/online", "How many people are using Bloxkeep right now"),
        ("/pc", "Bloxkeep on your own PC, from anywhere: which accounts are in a game, run a preset, close windows, see them (Settings › Discord › Control from Discord)"),
        ("/notify set", "Post Roblox updates (also before release), outages and new Bloxkeep versions in a channel, pinging a role if you like"),
        ("/board set", "A message in a channel that keeps itself up to date: Roblox, Multi-Roblox, outages, Bloxkeep; or, with kind Downloads, how to get Bloxkeep"),
        ("/verify set", "A captcha newcomers solve right in Discord to get a role"),
    ],
    verify_title: "Verify to join",
    verify_about: "Press **Verify**, then type the code from the picture. It takes a few seconds and keeps bots out.",
    verify: "Verify",
    code_title: "Type this code",
    code_about: "Press **Enter the code** and type the 5 letters and numbers in the picture (capitals or not).",
    enter_code: "Enter the code",
    code_label: "The code in the picture",
};

static VI: Words = Words {
    multi: "Multi-Roblox",
    version: "Phiên bản",
    released: "Phát hành",
    not_yet: "Chưa",
    coming: |v| format!("Roblox {v} sắp ra"),
    live: |v| format!("Roblox {v} đã ra"),
    fix: |v| format!("Roblox {v} có bản cập nhật nhỏ"),
    test_channel: "Kiểm tra trên kênh thử nghiệm của Roblox",
    notes: "Ghi chú phát hành",
    how: "Cách kiểm tra",
    on_test: "trên kênh thử nghiệm của Roblox",
    went_live: "ra",
    whats_new: "Có gì mới",
    better: "Cải tiến",
    fixes: "Sửa lỗi",
    fix_notes: "Bản cập nhật nhỏ trong cùng phiên bản.",
    notes_later: |v| format!("Roblox chưa đăng ghi chú cho bản {v}. Khi có, tin này sẽ tự cập nhật."),
    of_all: |shown, all| format!("{shown} trong {all} thay đổi"),
    roblox_notes: "Ghi chú của Roblox",
    down: "Roblox đang gặp sự cố",
    down_said: "Roblox báo một số dịch vụ của họ đang không chạy bình thường.",
    up: "Roblox đã hoạt động lại",
    up_said: "Mọi dịch vụ của Roblox đã chạy bình thường trở lại.",
    down_for: "Lỗi trong",
    status: "Trạng thái Roblox",
    all_good: "Mọi dịch vụ của Roblox đều đang chạy bình thường.",
    incident: "Sự cố",
    bloxkeep_out: |v| format!("Bloxkeep {v} đã ra"),
    download: "Tải về",
    site: "Trang web",
    full_notes: "Xem đầy đủ",
    bloxkeep_is: |v| format!("Bloxkeep {v}"),
    bloxkeep_about: "App miễn phí trên Windows để quản lý tài khoản Roblox: đăng nhập một lần, mở nhiều cửa sổ Roblox cùng lúc, Preset, tự vào lại game và thống kê thời gian chơi. Mọi thứ nằm trên máy bạn.",
    next: "Sắp ra",
    nothing: "Chưa có",
    roblox_now: "Roblox hiện tại",
    changed_at: "Thay đổi lần cuối",
    bloxkeep: "Bloxkeep",
    board: "Roblox và Bloxkeep lúc này",
    get_bloxkeep: "Tải Bloxkeep",
    installer: "Bộ cài",
    offline: "Bộ cài offline",
    portable: "Bản ZIP",
    official: |site| format!("Link chính thức chỉ có ở đây và trên [trang web]({site}). Bloxkeep không bao giờ được gửi qua tin nhắn hay dưới video YouTube."),
    needs: "Windows 10 hoặc 11, 64-bit. Tự cập nhật.",
    out: "Ra",
    downloads_n: |n| format!("{n} lượt tải"),
    by_bot: "bot tự cập nhật tin này",
    help: "Bot Bloxkeep làm được gì",
    add_bot: "Thêm vào server của bạn",
    cmds: [
        ("/multi", "Multi-Roblox có chạy trên bản Roblox hiện tại và bản sắp ra không"),
        ("/robloxstatus", "Roblox có đang lỗi không"),
        ("/error", "Mã lỗi Roblox nghĩa là gì, Bloxkeep xử lý ra sao, và bạn làm được gì"),
        ("/download", "Tải Bloxkeep"),
        ("/online", "Bao nhiêu người đang dùng Bloxkeep lúc này"),
        ("/pc", "Bloxkeep trên máy của bạn, ở đâu cũng dùng được: tài khoản nào đang trong game, chạy preset, đóng cửa sổ, chụp màn hình (Cài đặt › Discord › Điều khiển từ Discord)"),
        ("/notify set", "Đăng tin Roblox cập nhật (báo cả trước khi ra), Roblox lỗi và Bloxkeep ra bản mới vào một kênh, ping một role nếu muốn"),
        ("/board set", "Một tin nhắn trong kênh tự cập nhật: Roblox, Multi-Roblox, sự cố, Bloxkeep; hoặc, chọn loại Downloads, cách tải Bloxkeep"),
        ("/verify set", "Captcha người mới giải ngay trong Discord để nhận một vai trò"),
    ],
    verify_title: "Xác minh để vào server",
    verify_about: "Bấm **Xác minh**, rồi gõ mã trong ảnh. Chỉ mất vài giây, và giúp chặn bot.",
    verify: "Xác minh",
    code_title: "Gõ mã này",
    code_about: "Bấm **Nhập mã** rồi gõ 5 chữ và số trong ảnh (viết hoa hay thường đều được).",
    enter_code: "Nhập mã",
    code_label: "Mã trong ảnh",
};

/** words(l) */
pub fn words(l: &str) -> &'static Words {
    if l == "vi" {
        &VI
    } else {
        &EN
    }
}

/** Discord's timestamp, which each reader sees in their own time zone and language. */
pub fn stamp(ms: f64, style: &str) -> String {
    format!("<t:{}:{style}>", js::num_str((ms / 1000.0).floor()))
}
fn code(v: &Value) -> String {
    format!("`{}`", js::string(v))
}

/** What an embed's `extra` changes: a key set, or taken away (JavaScript's undefined, which JSON leaves out). */
pub enum Extra {
    Set(&'static str, Value),
    Unset(&'static str),
}

fn embed(title: &str, color: i64, description: Option<&str>, fields: Vec<Value>, footer: &str, extra: Vec<Extra>) -> Value {
    let mut e = obj(vec![("title", Value::String(title.into())), ("color", Value::from(color))]);
    if let Some(d) = description.filter(|d| !d.is_empty()) {
        e["description"] = Value::String(d.into());
    }
    e["fields"] = Value::Array(fields);
    e["thumbnail"] = obj(vec![("url", Value::String(LOGO.into()))]);
    e["footer"] = obj(vec![("text", Value::String(format!("Bloxkeep · {footer}"))), ("icon_url", Value::String(LOGO.into()))]);
    e["timestamp"] = Value::String(String::from(js_sys::Date::new_0().to_iso_string()));
    for x in extra {
        match x {
            Extra::Set(k, v) => e[k] = v,
            Extra::Unset(k) => {
                e.as_object_mut().unwrap().shift_remove(k);
            }
        }
    }
    e
}

fn re(cell: &'static OnceLock<Regex>, pattern: &str) -> &'static Regex {
    cell.get_or_init(|| Regex::new(pattern).unwrap())
}

/** One of Roblox's changes, short: its links and API paths as plain words, cut at a word near `max` characters. */
pub fn change(text: &str, max: usize) -> String {
    static LINK: OnceLock<Regex> = OnceLock::new();
    static CODE: OnceLock<Regex> = OnceLock::new();
    static PREFIX: OnceLock<Regex> = OnceLock::new();
    static SPACES: OnceLock<Regex> = OnceLock::new();
    static LAST_WORD: OnceLock<Regex> = OnceLock::new();
    static TAIL: OnceLock<Regex> = OnceLock::new();
    let s = re(&LINK, r"\[([^\]]+)\]\([^)]*\)").replace_all(text, "$1");
    // `Class.Workspace.GlobalWind|GlobalWind` → `GlobalWind`, `Class.TeleportService:ReserveServer()` → `TeleportService:ReserveServer()`
    let s = re(&CODE, r"`([^`]*)`").replace_all(&s, |c: &regex::Captures| {
        let c = &c[1];
        let inner = if c.contains('|') {
            c.split('|').last().unwrap_or("").to_string()
        } else {
            re(&PREFIX, r"(?i-u)^(Class|Enum|Datatype|Library|Global)\.").replace(c, "").into_owned()
        };
        format!("`{inner}`")
    });
    let s = re(&SPACES, &format!("[{}]+", js::S)).replace_all(&s, " ");
    let mut s = js::trim(&s).to_string();
    if js::len16(&s) <= max {
        return s;
    }
    s = re(&LAST_WORD, &format!("[{0}]+[^{0}]*$", js::S)).replace(&js::cut(&s, max), "").into_owned();
    if s.matches('`').count() % 2 == 1 {
        // cut inside code: closed again
        s = if s.ends_with('`') { js::slice(&s, 0, Some(-1)) } else { format!("{s}`") };
    }
    format!("{}…", re(&TAIL, &format!("[{},.;:(]+$", js::S)).replace(&s, ""))
}

// Changes for creators rather than players: Studio and its windows, Luau and its type checks, the API.
fn for_creators(text: &str) -> bool {
    static R: OnceLock<Regex> = OnceLock::new();
    re(&R, r"(?i-u)\b(Studio|Luau|Type Solver|type checking|plugins?|Assistant|API|Properties window|Explorer|Input Action|StyleEditor|Avatar Settings)\b").is_match(text)
}

/** The few changes shown of each kind: those a player notices first (not for creators, no API names, already on). */
fn pick(changes: &[Value], kind: &str, n: usize) -> Vec<Value> {
    let for_players = |c: &Value| -> i32 {
        let t = js::string(js::get(c, "text"));
        (if for_creators(&t) { 0 } else { 4 }) + (if t.contains('`') { 0 } else { 2 }) + (if js::truthy(js::get(c, "live")) { 1 } else { 0 })
    };
    let mut list: Vec<(usize, &Value)> = changes.iter().enumerate().filter(|(_, c)| js::get(c, "kind").as_str() == Some(kind)).collect();
    list.sort_by(|a, b| (for_players(b.1) - for_players(a.1)).cmp(&0).then(a.0.cmp(&b.0)));
    let mut shown: Vec<(usize, &Value)> = list.into_iter().take(n).collect();
    shown.sort_by_key(|(i, _)| *i);
    shown.into_iter().map(|(_, c)| c.clone()).collect()
}

fn text(content: String) -> Value {
    obj(vec![("type", Value::from(10)), ("content", Value::String(content))])
}
fn link(label: &str, url: &str) -> Value {
    obj(vec![("type", Value::from(2)), ("style", Value::from(5)), ("label", Value::String(label.into())), ("url", Value::String(url.into()))])
}

// A build before release ("coming") or as it went live ("live"), as a card: what it means for Multi-Roblox, the build,
// then Roblox's notes (`notes`, from read_notes) or a line saying they'll come (edited in once Roblox posts them).
pub fn build_message(l: &str, kind: &str, build: &Value, notes: &Value, live_at: f64) -> Value {
    let w = words(l);
    let (word, color, sentence) = verdict(l, js::get(build, "verdict"));
    let v = format!("0.{}", js::num_str(release(js::get(build, "version"))));
    let mut facts = vec![code(js::get(build, "version"))];
    if js::truthy(js::get(build, "hash")) {
        facts.push(code(js::get(build, "hash")));
    }
    facts.push(if kind == "coming" { w.on_test.to_string() } else { format!("{} {}", w.went_live, stamp(live_at, "R")) });
    let mut changes = format!("-# {}", (w.notes_later)(&v));
    if kind == "fix" {
        changes = format!("-# {}", w.fix_notes);
    } else if js::truthy(notes) {
        let all: Vec<Value> = js::get(notes, "changes").as_array().cloned().unwrap_or_default();
        let list: Vec<(&str, Vec<Value>)> =
            [("better", w.better), ("fix", w.fixes)].iter().map(|(k, name)| (*name, pick(&all, k, 3))).filter(|(_, cs)| !cs.is_empty()).collect();
        let shown: usize = list.iter().map(|(_, cs)| cs.len()).sum();
        let mut parts: Vec<String> = list
            .iter()
            .map(|(name, cs)| format!("**{name}**\n{}", cs.iter().map(|c| format!("- {}", change(&js::string(js::get(c, "text")), 110))).collect::<Vec<_>>().join("\n")))
            .collect();
        parts.push(format!("-# {}", (w.of_all)(shown, all.len())));
        changes = parts.join("\n");
    }
    let mut buttons_row = Vec::new();
    if js::truthy(notes) {
        buttons_row.push(link(w.roblox_notes, &js::string(js::get(notes, "url"))));
    }
    buttons_row.push(link(w.how, WATCH_DOCS));
    obj(vec![
        ("flags", Value::from(CARD)),
        (
            "components",
            Value::Array(vec![obj(vec![
                ("type", Value::from(17)),
                ("accent_color", Value::from(color)),
                (
                    "components",
                    Value::Array(vec![
                        obj(vec![
                            ("type", Value::from(9)),
                            (
                                "components",
                                Value::Array(vec![
                                    text(format!("## {}", match kind {
                                        "coming" => (w.coming)(&v),
                                        "fix" => (w.fix)(&v),
                                        _ => (w.live)(&v),
                                    })),
                                    text(format!("{} · **{word}**\n{sentence}", w.multi)),
                                    text(format!("-# {}", facts.join(" · "))),
                                ]),
                            ),
                            (
                                "accessory",
                                obj(vec![
                                    ("type", Value::from(11)),
                                    ("media", obj(vec![("url", Value::String(format!("{ICONS}/update-{}.png", icon(js::get(build, "verdict")))))])),
                                    ("description", Value::String(format!("{}: {word}", w.multi))),
                                ]),
                            ),
                        ]),
                        obj(vec![("type", Value::from(14)), ("divider", Value::Bool(true)), ("spacing", Value::from(1))]),
                        text(format!("### {}\n{changes}", w.whats_new)),
                        obj(vec![("type", Value::from(1)), ("components", Value::Array(buttons_row))]),
                    ]),
                ),
            ])]),
        ),
    ])
}

/** A post with the server's role named on top (pinged), or nobody pinged: in the content, or above a card. */
pub fn addressed(body: &Value, role: Option<&str>) -> Value {
    let role = role.filter(|r| !r.is_empty());
    let allowed_mentions = match role {
        Some(r) => obj(vec![("roles", Value::Array(vec![Value::String(r.into())]))]),
        None => obj(vec![("parse", Value::Array(vec![]))]),
    };
    let mut out = body.clone();
    let flags = js::number(js::get(body, "flags"));
    if !flags.is_nan() && (flags as i64) & CARD != 0 {
        let mut components = Vec::new();
        if let Some(r) = role {
            components.push(text(format!("<@&{r}>")));
        }
        components.extend(js::get(body, "components").as_array().cloned().unwrap_or_default());
        out["components"] = Value::Array(components);
        out["allowed_mentions"] = allowed_mentions;
        return out;
    }
    if let Some(r) = role {
        out["content"] = Value::String(format!("<@&{r}>"));
    }
    out["allowed_mentions"] = allowed_mentions;
    out
}

fn part_fields(l: &str, status: &Value) -> Vec<Value> {
    js::get(status, "parts")
        .as_array()
        .map(|p| {
            p.iter()
                .take(6)
                .map(|p| {
                    let name = js::string(js::get(p, "name"));
                    obj(vec![
                        ("name", Value::String(part(l, &name).map(String::from).unwrap_or(name))),
                        ("value", Value::String(format!("**{}**", state(l, js::number(js::get(p, "code")))))),
                        ("inline", Value::Bool(true)),
                    ])
                })
                .collect()
        })
        .unwrap_or_default()
}

fn status_thumbnail(code: f64) -> Value {
    let icon = if code <= 100.0 {
        "same"
    } else if code < 400.0 {
        "changed"
    } else {
        "gone"
    };
    obj(vec![("url", Value::String(format!("{ICONS}/update-{icon}.png")))])
}

pub fn status_embed(l: &str, status: &Value) -> Value {
    let w = words(l);
    let code = js::number(js::get(status, "code"));
    let ok = code <= 100.0;
    let description = if ok {
        w.all_good.to_string()
    } else {
        let mut lines = vec![w.down_said.to_string()];
        if js::truthy(js::get(status, "incident")) {
            lines.push(format!("**{}:** {}", w.incident, js::string(js::get(status, "incident"))));
        }
        lines.join("\n")
    };
    embed(
        if ok { w.status } else { w.down },
        state_color(code),
        Some(&description),
        part_fields(l, status),
        "Roblox status",
        vec![Extra::Set("url", Value::String(STATUS_PAGE.into())), Extra::Set("thumbnail", status_thumbnail(code))],
    )
}

/** An outage starting ("down") or over ("up", with how long it lasted). */
pub fn outage_message(l: &str, kind: &str, status: &Value, down_since: Option<f64>) -> Value {
    let w = words(l);
    let mut fields = part_fields(l, status);
    if let Some(since) = down_since.filter(|s| *s != 0.0 && !s.is_nan()) {
        fields.push(obj(vec![
            ("name", Value::String(w.down_for.into())),
            ("value", Value::String(format!("**{}**", duration(l, js::now() - since)))),
            ("inline", Value::Bool(true)),
        ]));
    }
    let card = if kind == "down" {
        status_embed(l, status)
    } else {
        embed(w.up, COLOR_GREEN, Some(w.up_said), fields, "Roblox status", vec![Extra::Set("url", Value::String(STATUS_PAGE.into())), Extra::Set("thumbnail", status_thumbnail(100.0))])
    };
    obj(vec![("embeds", Value::Array(vec![card])), ("components", Value::Array(vec![buttons(&[(w.status.to_string(), STATUS_PAGE.to_string())])]))])
}

fn duration(l: &str, ms: f64) -> String {
    let min = f64::max(1.0, (ms / 60_000.0 + 0.5).floor());
    let (h, m) = ((min / 60.0).floor(), min % 60.0);
    let (hs, ms_) = (js::num_str(h), js::num_str(m));
    if l == "vi" {
        if h != 0.0 {
            format!("{hs} giờ {ms_} phút")
        } else {
            format!("{ms_} phút")
        }
    } else if h != 0.0 {
        format!("{hs} h {ms_} min")
    } else {
        format!("{ms_} min")
    }
}

pub fn release_message(l: &str, rel: &Value) -> Value {
    let w = words(l);
    let t = js::get(rel, if l == "vi" { "vi" } else { "en" });
    let t = if js::truthy(t) { js::string(t) } else { String::new() };
    let url = js::string(js::get(rel, "url"));
    obj(vec![
        (
            "embeds",
            Value::Array(vec![embed(
                &(w.bloxkeep_out)(&js::string(js::get(rel, "version"))),
                COLOR_BLURPLE,
                if t.is_empty() { None } else { Some(&t) },
                vec![],
                "Releases",
                vec![Extra::Set("url", Value::String(url.clone()))],
            )]),
        ),
        ("components", Value::Array(vec![buttons(&[(w.download.into(), setup_url()), (w.full_notes.into(), url)])])),
    ])
}

/** /download: what Bloxkeep is, its newest version, and the buttons to get it. */
pub fn download_message(l: &str, version: &Value, invite_url: Option<&str>) -> Value {
    let w = words(l);
    let title = if js::truthy(version) { (w.bloxkeep_is)(&js::string(version)) } else { "Bloxkeep".into() };
    let mut list = vec![(w.download.to_string(), setup_url()), (w.site.to_string(), SITE.to_string()), ("GitHub".to_string(), REPO.to_string())];
    if let Some(i) = invite_url.filter(|i| !i.is_empty()) {
        list.push((w.add_bot.into(), i.into()));
    }
    obj(vec![
        ("embeds", Value::Array(vec![embed(&title, COLOR_BLURPLE, Some(w.bloxkeep_about), vec![], "Download", vec![Extra::Set("url", Value::String(SITE.into()))])])),
        ("components", Value::Array(vec![buttons(&list)])),
    ])
}

fn field(name: &str, value: String) -> Value {
    obj(vec![("name", Value::String(name.into())), ("value", Value::String(value)), ("inline", Value::Bool(true))])
}

/** /multi: the live build and the one coming, if any, with what each means for Multi-Roblox. */
pub fn multi_embed(l: &str, watch: &Value) -> Value {
    let w = words(l);
    let live = js::get(watch, "live");
    if !js::truthy(live) {
        return embed(w.multi, COLOR_GREY, Some(verdict(l, &Value::Null).2), vec![], "Roblox watch", vec![]);
    }
    let (word, color, sentence) = verdict(l, js::get(live, "verdict"));
    let next = js::get(watch, "next");
    let fields = vec![
        field(w.roblox_now, code(js::get(live, "version"))),
        field(w.multi, format!("**{word}**")),
        field(w.next, if js::truthy(next) { format!("{} · **{}**", code(js::get(next, "version")), verdict(l, js::get(next, "verdict")).0) } else { w.nothing.into() }),
    ];
    embed(w.multi, color, Some(&format!("{sentence}\n-# [{}]({WATCH_DOCS})", w.how)), fields, "Roblox watch", vec![])
}

/** The board: everything at a glance, edited in place when something changes. */
pub fn board_embed(l: &str, snap: &Value) -> Value {
    let w = words(l);
    let watch = js::get(snap, "watch");
    let (live, next, status) = (js::get(watch, "live"), js::get(watch, "next"), js::get(snap, "status"));
    let (word, v_color, _) = verdict(l, if js::truthy(live) { js::get(live, "verdict") } else { &Value::Null });
    let has_status = js::truthy(status);
    let sc = js::number(js::get(status, "code"));
    let color = if has_status && sc >= 400.0 {
        COLOR_RED
    } else if has_status && sc > 100.0 {
        COLOR_YELLOW
    } else if v_color == COLOR_GREY {
        COLOR_GREEN
    } else {
        v_color
    };
    let bk = js::get(snap, "bloxkeep");
    let fields = vec![
        field(w.roblox_now, if js::truthy(live) { code(js::get(live, "version")) } else { "?".into() }),
        field(w.multi, format!("**{word}**")),
        field(w.next, if js::truthy(next) { format!("{} · **{}**", code(js::get(next, "version")), verdict(l, js::get(next, "verdict")).0) } else { w.nothing.into() }),
        field(w.status, if has_status { format!("**{}**", state(l, sc)) } else { "?".into() }),
        field(w.bloxkeep, if js::truthy(bk) { format!("[{}]({})", code(js::get(bk, "version")), js::string(js::get(bk, "url"))) } else { "?".into() }),
        field(w.changed_at, if js::truthy(js::get(snap, "changedAt")) { stamp(js::number(js::get(snap, "changedAt")), "R") } else { "?".into() }),
    ];
    let extra = if has_status { vec![Extra::Set("thumbnail", status_thumbnail(sc)), Extra::Set("url", Value::String(STATUS_PAGE.into()))] } else { vec![] };
    embed(w.board, color, None, fields, "Status board", extra)
}

/**
 * The downloads board (/board set kind:downloads): where to get Bloxkeep and nowhere else, the newest version and its three
 * files, in a few short lines; edited in place with each new version. downloads: the install files' downloads (None until read).
 */
pub fn downloads_message(l: &str, snap: &Value, downloads: &Value) -> Value {
    let w = words(l);
    let b = js::get(snap, "bloxkeep");
    let mut facts: Vec<String> = Vec::new();
    if js::truthy(b) && js::truthy(js::get(b, "at")) {
        facts.push(format!("{} {}", w.out, stamp(js::number(js::get(b, "at")), "R")));
    }
    if js::truthy(b) {
        facts.push(format!("[{}]({})", w.whats_new, js::string(js::get(b, "url"))));
    }
    if let Some(d) = downloads.as_f64().filter(|d| d.fract() == 0.0 && d.is_finite()) {
        facts.push((w.downloads_n)(&at_least(d)));
    }
    let mut lines = vec![
        (w.official)(SITE),
        String::new(),
        format!("**Bloxkeep{}**", if js::truthy(b) { format!(" · {}", js::string(js::get(b, "version"))) } else { String::new() }),
        format!("**Windows** → [{}]({}) · [{}]({}) · [{}]({})", w.installer, setup_url(), w.offline, offline_url(), w.portable, portable_url()),
        w.needs.to_string(),
    ];
    if !facts.is_empty() {
        lines.push(format!("-# {}", facts.join(" · ")));
    }
    // No time on it and no buttons: the links are in the lines (components [] also clears an older board's buttons).
    obj(vec![
        (
            "embeds",
            Value::Array(vec![embed(
                w.get_bloxkeep,
                COLOR_YELLOW,
                Some(&lines.join("\n")),
                vec![],
                w.by_bot,
                vec![Extra::Set("url", Value::String(SITE.into())), Extra::Unset("timestamp")],
            )]),
        ),
        ("components", Value::Array(vec![])),
        ("allowed_mentions", obj(vec![("parse", Value::Array(vec![]))])),
    ])
}

/** n.toLocaleString('en-US') for a whole number: 1,834. */
pub fn thousands(n: f64) -> String {
    let s = js::num_str(n.abs());
    let mut out = String::new();
    for (i, c) in s.chars().enumerate() {
        if i > 0 && (s.len() - i) % 3 == 0 {
            out.push(',');
        }
        out.push(c);
    }
    if n < 0.0 {
        format!("-{out}")
    } else {
        out
    }
}

/** A count as the website shows it: rounded down, with a plus (1,834 → "1,800+"), so the board isn't edited for each one. */
fn at_least(n: f64) -> String {
    let step = if n >= 1000.0 {
        100.0
    } else if n >= 100.0 {
        10.0
    } else {
        1.0
    };
    let shown = (n / step).floor() * step;
    format!("{}{}", thousands(shown), if shown < n { "+" } else { "" })
}

// The lines the bot's custom status moves through: Roblox and Multi-Roblox now, the build coming, Roblox's status, the
// newest Bloxkeep, the commands. Only what is known; at least the commands.
pub fn presence_lines(snap: &Value, online: f64) -> Vec<String> {
    let watch = js::get(snap, "watch");
    let (live, next, status) = (js::get(watch, "live"), js::get(watch, "next"), js::get(snap, "status"));
    let short = |v: &Value| format!("0.{}", js::num_str(release(v)));
    let mut lines = Vec::new();
    if online > 0.0 {
        lines.push(if online == 1.0 { "1 person using Bloxkeep now".to_string() } else { format!("{} people using Bloxkeep now", js::num_str(online)) });
    }
    if js::truthy(live) {
        lines.push(format!("Roblox {} · Multi-Roblox: {}", short(js::get(live, "version")), verdict("en", js::get(live, "verdict")).0));
    }
    if js::truthy(next) {
        lines.push(format!("Coming: Roblox {} · {}", short(js::get(next, "version")), verdict("en", js::get(next, "verdict")).0));
    }
    if js::truthy(status) {
        lines.push(format!("Roblox status: {}", state("en", js::number(js::get(status, "code")))));
    }
    let bk = js::get(snap, "bloxkeep");
    if js::truthy(bk) {
        lines.push(format!("Bloxkeep {} · /download", js::string(js::get(bk, "version"))));
    }
    lines.push("/help · /notify · /board".into());
    lines.into_iter().map(|l| js::cut(&l, 128)).collect()
}

/** /help: the commands, and a button to add the bot elsewhere. */
pub fn help_message(l: &str, invite_url: Option<&str>) -> Value {
    let w = words(l);
    let mut list = vec![(w.download.to_string(), setup_url()), ("GitHub".to_string(), REPO.to_string())];
    if let Some(i) = invite_url.filter(|i| !i.is_empty()) {
        list.push((w.add_bot.into(), i.into()));
    }
    let about = w.cmds.iter().map(|(c, d)| format!("**{c}**: {d}")).collect::<Vec<_>>().join("\n");
    obj(vec![
        ("embeds", Value::Array(vec![embed(w.help, COLOR_BLURPLE, Some(&about), vec![], "Bot", vec![])])),
        ("components", Value::Array(vec![buttons(&list)])),
    ])
}

fn buttons(list: &[(String, String)]) -> Value {
    obj(vec![("type", Value::from(1)), ("components", Value::Array(list.iter().map(|(label, url)| link(label, url)).collect()))])
}

/** /verify set: the message with the Verify button, posted in the channel newcomers see. */
pub fn verify_panel(l: &str) -> Value {
    let w = words(l);
    obj(vec![
        ("embeds", Value::Array(vec![embed(w.verify_title, COLOR_GREEN, Some(w.verify_about), vec![], "Verification", vec![Extra::Unset("timestamp")])])),
        (
            "components",
            Value::Array(vec![obj(vec![
                ("type", Value::from(1)),
                (
                    "components",
                    Value::Array(vec![obj(vec![
                        ("type", Value::from(2)),
                        ("style", Value::from(3)),
                        ("label", Value::String(w.verify.into())),
                        ("custom_id", Value::String("verify".into())),
                    ])]),
                ),
            ])]),
        ),
        ("allowed_mentions", obj(vec![("parse", Value::Array(vec![]))])),
    ])
}

/** The captcha, seen only by who pressed Verify: its picture (attached as captcha.png) and the button to type the code. */
pub fn captcha_message(l: &str) -> Value {
    let w = words(l);
    obj(vec![
        (
            "embeds",
            Value::Array(vec![obj(vec![
                ("title", Value::String(w.code_title.into())),
                ("description", Value::String(w.code_about.into())),
                ("color", Value::from(COLOR_BLURPLE)),
                ("image", obj(vec![("url", Value::String("attachment://captcha.png".into()))])),
            ])]),
        ),
        (
            "components",
            Value::Array(vec![obj(vec![
                ("type", Value::from(1)),
                (
                    "components",
                    Value::Array(vec![obj(vec![
                        ("type", Value::from(2)),
                        ("style", Value::from(1)),
                        ("label", Value::String(w.enter_code.into())),
                        ("custom_id", Value::String("verify-code".into())),
                    ])]),
                ),
            ])]),
        ),
        ("attachments", Value::Array(vec![obj(vec![("id", Value::from(0)), ("filename", Value::String("captcha.png".into()))])])),
    ])
}

pub fn code_form(l: &str, length: usize) -> Value {
    let w = words(l);
    obj(vec![
        ("custom_id", Value::String("verify-form".into())),
        ("title", Value::String(w.verify.into())),
        (
            "components",
            Value::Array(vec![obj(vec![
                ("type", Value::from(1)),
                (
                    "components",
                    Value::Array(vec![obj(vec![
                        ("type", Value::from(4)),
                        ("custom_id", Value::String("code".into())),
                        ("label", Value::String(w.code_label.into())),
                        ("style", Value::from(1)),
                        ("min_length", Value::from(length)),
                        ("max_length", Value::from(length)),
                        ("required", Value::Bool(true)),
                    ])]),
                ),
            ])]),
        ),
    ])
}

/** Short replies only the person who used the command sees: R[l]. */
pub struct Replies {
    pub guild_only: &'static str,
    pub no_right: &'static str,
    pub cant_post: fn(&str) -> String,
    pub notify_on: fn(&str, Option<&str>, &str) -> String,
    pub role_muted: fn(&str) -> String,
    pub notify_off: &'static str,
    pub notify_none: &'static str,
    pub kinds: [(&'static str, &'static str); 3],
    pub hello: fn(&str) -> String,
    pub board_on: fn(&str) -> String,
    pub board_off: &'static str,
    pub no_kinds: &'static str,
    pub verify_on: fn(&str, &str) -> String,
    pub verify_no_right: fn(&str) -> String,
    pub verify_off: &'static str,
    pub verify_not_set: &'static str,
    pub verify_already: &'static str,
    pub verify_slow: &'static str,
    pub verify_expired: &'static str,
    pub verify_wrong: &'static str,
    pub verify_done: &'static str,
    pub verify_cant: fn(&str) -> String,
}

impl Replies {
    /** r.kinds[k] */
    pub fn kind(&self, k: &str) -> Option<&'static str> {
        self.kinds.iter().find(|(key, _)| *key == k).map(|(_, v)| *v)
    }
}

static R_EN: Replies = Replies {
    guild_only: "This works in a server only.",
    no_right: "Only people who can manage the server can do this.",
    cant_post: |c| format!("I can't post in <#{c}>. Give me **View Channel**, **Send Messages** and **Embed Links** there, then try again."),
    notify_on: |c, role, kinds| {
        format!(
            "Done: news goes to <#{c}>{} ({kinds}).",
            match role {
                Some(r) if !r.is_empty() => format!(", pinging <@&{r}>"),
                _ => String::new(),
            }
        )
    },
    role_muted: |r| format!("\n-# <@&{r}> doesn't allow everyone to mention it, so I can't ping it. Turn on \"Allow anyone to @mention this role\" in its settings."),
    notify_off: "Done: I no longer post news here.",
    notify_none: "Nothing is set. Use **/notify set** to choose a channel.",
    kinds: [("roblox", "Roblox updates"), ("outages", "Roblox outages"), ("bloxkeep", "new Bloxkeep versions")],
    hello: |kinds| format!("Bloxkeep will post {kinds} here."),
    board_on: |c| format!("Done: the board is in <#{c}>, and keeps itself up to date."),
    board_off: "Done: the board is no longer updated (you can delete its message).",
    no_kinds: "Choose at least one kind of news.",
    verify_on: |c, role| format!("Done: the Verify button is in <#{c}>; whoever passes gets <@&{role}>.\n-# I need **Manage Roles**, and my role above <@&{role}> in the role list."),
    verify_no_right: |role| format!("Only someone who could give <@&{role}> by hand can choose it: you need **Manage Roles**, and the role must be below your highest role."),
    verify_off: "Done: no more verification here (you can delete the button's message).",
    verify_not_set: "Verification is off in this server.",
    verify_already: "You're already verified.",
    verify_slow: "Too many tries. Wait a few minutes, then press **Verify** again.",
    verify_expired: "That code has expired. Press **Verify** again for a new one.",
    verify_wrong: "Wrong code. Press **Verify** again for a new one.",
    verify_done: "You're in, welcome! The server's channels are open to you now.",
    verify_cant: |role| format!("You passed, but I couldn't give you <@&{role}>. Please tell a moderator."),
};

static R_VI: Replies = Replies {
    guild_only: "Lệnh này chỉ dùng trong server.",
    no_right: "Chỉ người có quyền quản lý server mới làm được việc này.",
    cant_post: |c| format!("Bot không đăng được vào <#{c}>. Hãy cho bot quyền **Xem kênh**, **Gửi tin nhắn** và **Nhúng liên kết** ở kênh đó rồi thử lại."),
    notify_on: |c, role, kinds| {
        format!(
            "Xong: tin sẽ đăng vào <#{c}>{} ({kinds}).",
            match role {
                Some(r) if !r.is_empty() => format!(", ping <@&{r}>"),
                _ => String::new(),
            }
        )
    },
    role_muted: |r| format!("\n-# <@&{r}> chưa cho mọi người nhắc tên nên bot không ping được. Bật \"Cho phép mọi người @đề cập vai trò này\" trong cài đặt của role."),
    notify_off: "Xong: bot không đăng tin ở đây nữa.",
    notify_none: "Chưa chọn kênh nào. Dùng **/notify set** để chọn.",
    kinds: [("roblox", "Roblox cập nhật"), ("outages", "Roblox lỗi"), ("bloxkeep", "Bloxkeep ra bản mới")],
    hello: |kinds| format!("Bloxkeep sẽ đăng tin {kinds} ở đây."),
    board_on: |c| format!("Xong: bảng đã nằm ở <#{c}> và sẽ tự cập nhật."),
    board_off: "Xong: bảng không còn được cập nhật (bạn có thể xoá tin nhắn đó).",
    no_kinds: "Hãy chọn ít nhất một loại tin.",
    verify_on: |c, role| {
        format!("Xong: nút Xác minh đã ở <#{c}>, ai giải đúng sẽ nhận <@&{role}>.\n-# Bot cần quyền **Quản lý vai trò**, và vai trò của bot phải nằm trên <@&{role}> trong danh sách vai trò.")
    },
    verify_no_right: |role| format!("Chỉ người tự cấp được <@&{role}> mới chọn được vai trò này: bạn cần quyền **Quản lý vai trò**, và vai trò đó phải nằm dưới vai trò cao nhất của bạn."),
    verify_off: "Xong: server này không xác minh nữa (bạn có thể xoá tin nhắn có nút).",
    verify_not_set: "Server này đang tắt xác minh.",
    verify_already: "Bạn đã xác minh rồi.",
    verify_slow: "Bạn thử nhiều quá. Đợi vài phút rồi bấm **Xác minh** lại.",
    verify_expired: "Mã này đã hết hạn. Bấm **Xác minh** lại để lấy mã mới.",
    verify_wrong: "Sai mã. Bấm **Xác minh** lại để lấy mã mới.",
    verify_done: "Xong, chào mừng bạn! Giờ bạn đã xem được các kênh của server.",
    verify_cant: |role| format!("Bạn đã giải đúng, nhưng bot không cấp được <@&{role}>. Hãy báo cho moderator."),
};

/** replies(l) */
pub fn replies(l: &str) -> &'static Replies {
    if l == "vi" {
        &R_VI
    } else {
        &R_EN
    }
}
