//! L.cs: the app's own messages (the page has its own strings). English doubles as the lookup key, so untranslated
//! text stays English.
use std::cell::RefCell;
use std::collections::HashMap;
use std::fmt::Display;
use std::sync::LazyLock;

use crate::lang::Plural;

pub fn language() -> String {
    crate::core::prefs::language()
}

pub fn set(language: &str) {
    crate::core::prefs::set_language(crate::lang::known(language));
    crate::core::prefs::mark_language_chosen();
    crate::core::prefs::save();
}

/// The first open's language step, as a row is clicked: the language shown now, saved, but not yet picked (its
/// Continue picks it, with `set`).
pub fn try_language(language: &str) {
    crate::core::prefs::set_language(crate::lang::known(language));
    crate::core::prefs::save();
}

/// A sentence in a language added after Vietnamese: one text, or one per form of a count when it carries one (lang.rs's
/// Plural names: "{0} accounts" → {"one": "{0} аккаунт", "few": "{0} аккаунта", "many": "{0} аккаунтов"}).
#[derive(serde::Deserialize, Clone)]
#[serde(untagged)]
enum Said {
    Text(String),
    Forms(HashMap<String, String>),
}

impl Said {
    /// The words for a count's form (the one text for a sentence without forms; the language's widest form when it
    /// lacks that one).
    fn by(&self, form: Plural) -> &str {
        match self {
            Said::Text(t) => t,
            Said::Forms(f) => f.get(form.name()).or_else(|| f.get("other")).or_else(|| f.get("many")).or_else(|| f.values().next()).map_or("", String::as_str),
        }
    }

    fn says(&self, text: &str) -> bool {
        match self {
            Said::Text(t) => t == text,
            Said::Forms(f) => f.values().any(|v| v == text),
        }
    }
}

/// The languages added after Vietnamese (lang.rs): English sentence -> theirs, from assets/lang/<code>.json's "core";
/// a language is read the first time a sentence is asked in it (the app's, Discord's), not all fourteen at the start.
static MORE: LazyLock<std::sync::RwLock<HashMap<&'static str, HashMap<String, Said>>>> = LazyLock::new(Default::default);
static MORE_DIR: std::sync::OnceLock<std::path::PathBuf> = std::sync::OnceLock::new();

#[derive(serde::Deserialize)]
struct MoreFile {
    #[serde(default)]
    core: HashMap<String, Said>,
}

/// Where the added languages' sentences are read from (the app's assets folder), at the start.
pub fn load_more(assets: &std::path::Path) {
    let _ = MORE_DIR.set(assets.to_path_buf());
}

/// A language's sentences read in, if they aren't yet (an empty set when it has no file, so it is read once).
fn read_more(code: &'static str) {
    if MORE.read().unwrap_or_else(|e| e.into_inner()).contains_key(code) {
        return;
    }
    let Some(dir) = MORE_DIR.get() else { return };
    let core = std::fs::read_to_string(dir.join(format!("lang/{code}.json")))
        .ok()
        .and_then(|text| serde_json::from_str::<MoreFile>(&text).ok())
        .map(|f| f.core)
        .unwrap_or_default();
    MORE.write().unwrap_or_else(|e| e.into_inner()).entry(code).or_insert(core);
}

/// `L.T(english)`: in the app's language.
pub fn t(english: &str) -> String {
    t_in(english, &language())
}

/// In a given language rather than the app's (Discord messages can have their own).
pub fn t_in(english: &str, language: &str) -> String {
    said_in(english, language, Plural::Other)
}

/// A sentence in a language, in a count's form when it keeps forms.
fn said_in(english: &str, language: &str, form: Plural) -> String {
    if language == "vi" {
        if let Some(vi) = VI.get(english) {
            return (*vi).to_string();
        }
    } else if language != "en" {
        let code = crate::lang::known(language);
        read_more(code);
        if let Some(own) = MORE.read().unwrap_or_else(|e| e.into_inner()).get(code).and_then(|m| m.get(english)) {
            return own.by(form).to_string();
        }
    }
    english.to_string()
}

/// A sentence about a count of `n` in a language (lang.rs): the English one sentence's words for exactly one, else the
/// form the count takes there of the English plural's (Russian 21 "one", 3 "few", 5 "many"; French 0 "one"). A
/// sentence English has only a plural for gives it as both: exactly one then takes the plural's "one" form.
pub fn counted_in(one: &str, many: &str, n: i64, language: &str) -> String {
    if n == 1 {
        return said_in(one, language, Plural::One);
    }
    let form = crate::lang::by_code(language).map_or(Plural::Other, |l| l.form(n));
    said_in(many, language, form)
}

pub fn f(english: &str, args: &[&dyn Display]) -> String {
    let args: Vec<String> = args.iter().map(|a| a.to_string()).collect();
    remember(Made { english: english.to_string(), count: None, args })
}

/// `f` about a count: the English singular or plural, and in another language the form the count takes there
/// (`counted_in`). Every sentence with a count goes through here, so the activity log and Discord say it again in
/// another language in the right form.
pub fn p(count: i64, one: &str, many: &str, args: &[&dyn Display]) -> String {
    let args: Vec<String> = args.iter().map(|a| a.to_string()).collect();
    remember(Made { english: (if count == 1 { one } else { many }).to_string(), count: Some((one.to_string(), many.to_string(), count)), args })
}

/// Writes a sentence in the app's language and keeps what it was made from (`made`).
fn remember(made: Made) -> String {
    let text = made.in_language(&language());
    LAST_FORMAT.with(|last| *last.borrow_mut() = Some(made));
    text
}

/// What `f` or `p` made a text from: the English sentence and the values as they were written, and for `p` both
/// English sentences and the count.
#[derive(Clone, Debug, PartialEq)]
pub struct Made {
    /// The English sentence as said (the count's English form).
    pub english: String,
    /// `p`'s one and many sentences and its count.
    pub count: Option<(String, String, i64)>,
    pub args: Vec<String>,
}

impl Made {
    /// The sentence, values not in yet, in a language (the count's form there).
    pub fn pattern_in(&self, language: &str) -> String {
        match &self.count {
            Some((one, many, n)) if language != "en" => counted_in(one, many, *n, language),
            _ => t_in(&self.english, language),
        }
    }

    pub fn in_language(&self, language: &str) -> String {
        format(&self.pattern_in(language), &self.args)
    }

    /// A sentence made by `f` (no count).
    pub fn new(english: &str, args: Vec<String>) -> Made {
        Made { english: english.to_string(), count: None, args }
    }
}

thread_local! {
    /// The last `f` or `p` on this thread, so `made` can say the same another way (the values as they were written).
    static LAST_FORMAT: RefCell<Option<Made>> = const { RefCell::new(None) };
}

/// What the last `f` or `p` on this thread made `text` from, to remake it another way (a Discord message's language
/// and name hiding); None for any other text.
pub fn made(text: &str) -> Option<Made> {
    LAST_FORMAT.with(|last| last.borrow().as_ref().filter(|m| m.in_language(&language()) == text).cloned())
}

/// `text` in English and in every other language (lang.rs's order) when the last `f` made it or it is a sentence
/// here; otherwise as it is in each. The activity log keeps notifications this way.
pub fn each(text: &str) -> (String, Vec<(&'static str, String)>) {
    let others = || crate::lang::ALL.iter().map(|l| l.code).filter(|c| *c != "en");
    if let Some(made) = made(text) {
        let all = others().map(|c| (c, made.in_language(c))).collect();
        return (made.in_language("en"), all);
    }
    let english = match language().as_str() {
        "en" => text.to_string(),
        "vi" => PAIRS.iter().find(|p| p.1 == text).map(|p| p.0.to_string()).unwrap_or_else(|| text.to_string()),
        own => {
            read_more(crate::lang::known(own));
            MORE.read()
            .unwrap_or_else(|e| e.into_inner())
            .get(crate::lang::known(own))
            .and_then(|m| m.iter().find(|(_, v)| v.says(text)).map(|(k, _)| k.clone()))
            .unwrap_or_else(|| text.to_string())
        }
    };
    let all = others().map(|c| (c, t_in(&english, c))).collect();
    (english, all)
}

/// .NET's string.Format over values already written as text: "{0}", "{1,5}" (right-aligned in 5), "{1,-5}" (left), "{{"
/// and "}}" for braces. A format after ':' ("{0:N0}") can't be applied to text and is left out.
// PORT: string.Format applies "{n:fmt}" through the value's IFormattable; the values come here as text (Display), so the
// format part is ignored. No sentence in the table uses one.
pub fn format(pattern: &str, args: &[String]) -> String {
    let mut out = String::with_capacity(pattern.len() + 16);
    let mut chars = pattern.chars().peekable();
    while let Some(c) = chars.next() {
        match c {
            '{' if chars.peek() == Some(&'{') => {
                chars.next();
                out.push('{');
            }
            '}' if chars.peek() == Some(&'}') => {
                chars.next();
                out.push('}');
            }
            '{' => {
                let mut spec = String::new();
                let mut closed = false;
                for d in chars.by_ref() {
                    if d == '}' {
                        closed = true;
                        break;
                    }
                    spec.push(d);
                }
                // A broken pattern: .NET throws a FormatException; written as it is here.
                if !closed {
                    out.push('{');
                    out.push_str(&spec);
                    continue;
                }
                let head = spec.split(':').next().unwrap_or("");
                let (index, align) = match head.split_once(',') {
                    Some((i, a)) => (i.trim(), a.trim().parse::<i64>().ok()),
                    None => (head.trim(), None),
                };
                let value = index.parse::<usize>().ok().and_then(|i| args.get(i)).cloned().unwrap_or_default();
                let width = value.encode_utf16().count() as i64;
                match align {
                    Some(a) if a > width => {
                        out.push_str(&" ".repeat((a - width) as usize));
                        out.push_str(&value);
                    }
                    Some(a) if -a > width => {
                        out.push_str(&value);
                        out.push_str(&" ".repeat((-a - width) as usize));
                    }
                    _ => out.push_str(&value),
                }
            }
            _ => out.push(c),
        }
    }
    out
}

static VI: LazyLock<HashMap<&'static str, &'static str>> = LazyLock::new(|| PAIRS.iter().copied().collect());

/// English → Vietnamese, in the C# table's order (`both` looks a Vietnamese sentence up by the first pair that has it).
#[rustfmt::skip]
static PAIRS: &[(&str, &str)] = &[
    ("RAM was at {0}%. Bloxkeep cleaned it and freed {1}.", "RAM đã lên {0}%. Bloxkeep đã dọn và lấy lại được {1}."),
    ("Auto clean RAM is off: its task in Task Scheduler is gone. Turn it on again in Settings › RAM & CPU.", "Đã tắt tự dọn RAM vì tác vụ của nó trong Task Scheduler không còn. Bật lại ở Cài đặt › RAM & CPU."),
    ("Wrong master password.", "Sai mật khẩu chủ."),
    ("The launcher you picked is gone. Choose it again under Settings › Launching › Open Roblox with.", "Không tìm thấy launcher đã chọn. Chọn lại ở Cài đặt › Khởi chạy › Mở Roblox bằng."),
    ("Choose the program that opens Roblox", "Chọn launcher để mở Roblox"),
    ("Programs", "Chương trình"),
    ("Choose a background picture or video", "Chọn ảnh hoặc video nền"),
    ("Pictures", "Ảnh"),
    ("Something went wrong on this PC. Try again.", "Máy này gặp lỗi, hãy thử lại."),
    ("Pictures and videos", "Ảnh và video"),
    ("Pick a picture (PNG, JPG, WebP, GIF, BMP) or a video (MP4, WebM).", "Chọn ảnh (PNG, JPG, WebP, GIF, BMP) hoặc video (MP4, WebM)."),
    ("That video is over 50 MB. Pick a smaller one.", "Video này nặng hơn 50 MB, hãy chọn video nhỏ hơn."),
    ("Give the theme a name.", "Đặt tên cho chủ đề."),
    ("You can keep up to {0} themes. Delete one first.", "Chỉ lưu được tối đa {0} chủ đề. Xóa bớt một chủ đề."),
    ("That theme isn't there any more.", "Chủ đề này không còn nữa."),
    ("Save the theme as a file", "Lưu chủ đề thành file"),
    ("Bloxkeep theme", "Chủ đề Bloxkeep"),
    ("Add a theme from a file", "Thêm chủ đề từ file"),
    ("That file isn't a Bloxkeep theme.", "File này không phải chủ đề Bloxkeep."),
    ("Theme", "Chủ đề"),
    ("Pick a picture: a PNG, JPG, WebP, GIF or BMP file.", "Chọn file ảnh PNG, JPG, WebP, GIF hoặc BMP."),
    ("That picture is over 20 MB. Pick a smaller one.", "Ảnh này nặng hơn 20 MB, hãy chọn ảnh nhỏ hơn."),
    ("Pick the program that opens Roblox, not Bloxkeep itself.", "Chọn launcher mở Roblox, đừng chọn chính Bloxkeep."),
    ("Pick a launcher on this PC: Bloxkeep doesn't open programs from a network folder.", "Chọn launcher trên máy này. Bloxkeep không mở chương trình trong thư mục mạng."),
    ("This backup was made on another PC: the program it opened Roblox with and its Discord links were removed. Set them again in Settings if they're yours.", "Bản sao lưu này từ máy khác nên đã gỡ launcher và link Discord. Nếu là của bạn, đặt lại trong Cài đặt."),
    ("Open Bloxkeep", "Mở Bloxkeep"),
    ("Quit Bloxkeep", "Thoát Bloxkeep"),
    ("Show", "Hiện"),
    ("Close", "Đóng"),
    ("Close all", "Đóng tất cả"),
    ("Place {0}", "Place ID {0}"),
    ("No game", "Chưa vào game"),
    ("Disconnected", "Bị văng"),
    ("No Roblox window is open.", "Không có cửa sổ Roblox nào đang mở."),
    ("{0} account needs signing in again: {1}", "{0} tài khoản cần đăng nhập lại: {1}"),
    ("{0} accounts need signing in again: {1}", "{0} tài khoản cần đăng nhập lại: {1}"),
    (" and {0} more", " và {0} tài khoản nữa"),
    ("Bloxkeep is still running. Right-click this icon to quit.", "Bloxkeep vẫn đang chạy. Bấm chuột phải vào biểu tượng này để thoát hẳn."),
    ("The data file is not in the right format or is damaged.", "File dữ liệu sai định dạng hoặc đã hỏng."),
    ("Roblox refused the request (HTTP {0}). Try again in a moment.", "Roblox từ chối yêu cầu (HTTP {0}). Thử lại sau giây lát."),
    ("Roblox isn't working properly right now (HTTP {0}). Try again in a moment.", "Roblox đang trục trặc (HTTP {0}). Thử lại sau giây lát."),
    ("This account was signed out — sign in to it again.", "Tài khoản này đã bị đăng xuất. Đăng nhập lại."),
    ("Couldn't get a sign-in ticket (HTTP {0}). Try again in a moment.", "Không lấy được vé đăng nhập từ Roblox (HTTP {0}). Thử lại sau giây lát."),
    ("{0} wants to control this PC from Discord. Allow it in Bloxkeep only if that's you.", "{0} muốn điều khiển máy này từ Discord. Chỉ cho phép trong Bloxkeep nếu đó là bạn."),
    ("Bloxkeep is locked on this PC. Unlock it there first.", "Bloxkeep đang khóa trên máy này. Mở khóa trên máy trước đã."),
    ("No preset is called {0}.", "Không có Preset nào tên {0}."),
    ("Opening {0}…", "Đang mở {0}…"),
    ("Nothing was opened: answer this in Bloxkeep on the PC.", "Chưa mở gì: trả lời câu hỏi này trong Bloxkeep trên máy."),
    ("{0}: stopped after {1} of {2} accounts.", "{0}: đã dừng sau {1}/{2} tài khoản."),
    ("{0}: opened {1} of {2} accounts.", "{0}: đã mở {1}/{2} tài khoản."),
    ("No account is called {0}.", "Không có tài khoản nào tên {0}."),
    ("All accounts", "Tất cả tài khoản"),
    ("No Roblox window is open on this PC.", "Máy này không có cửa sổ Roblox nào đang mở."),
    ("Watch remotely stopped: its link no longer works.", "Đã tắt Xem từ xa: link không còn dùng được."),
    ("Watch remotely isn't on.", "Xem từ xa đang không bật."),
    ("Watch remotely isn't in this copy of Bloxkeep.", "Bản Bloxkeep này không có Xem từ xa."),
    ("{0} started Watch remotely on this PC from Discord.", "{0} đã bật Xem từ xa trên máy này từ Discord."),
    ("Starting Watch remotely on this PC. The link shows here in about a minute.", "Đang bật Xem từ xa trên máy này. Khoảng một phút nữa link sẽ hiện ở đây."),
    ("Watch remotely couldn't start on this PC. Try again in a moment.", "Không bật được Xem từ xa trên máy này. Thử lại sau ít phút."),
    ("Watch remotely is on. This link shows this PC's Roblox windows, to whoever has it: keep it to yourself. It works for 2 hours, or until `/pc watch action:Stop`.\n{0}", "Xem từ xa đã bật. Ai có link này đều xem được các cửa sổ Roblox trên máy này: đừng chia sẻ. Link dùng được 2 giờ, hoặc đến khi bạn gõ `/pc watch action:Stop`.\n{0}"),
    ("Closing {0} Roblox window(s)…", "Đang đóng {0} cửa sổ Roblox…"),
    ("{0} has no Roblox window open.", "{0} không có cửa sổ Roblox nào đang mở."),
    ("Closing {0}…", "Đang đóng {0}…"),
    ("Didn't switch: no other server of that game has room right now.", "Chưa chuyển: game đó không còn server nào khác có chỗ."),
    ("Roblox has no game with this Place ID.", "Roblox không có game nào với Place ID này."),
    ("Moving {0} account(s) to another server…", "Đang chuyển {0} tài khoản sang server khác…"),
    ("{0}: no picture (its window isn't answering, or Roblox is still opening).", "{0}: không chụp được (cửa sổ không phản hồi, hoặc Roblox còn đang mở)."),
    ("{0}: no picture (Roblox drew nothing in its window; try again in a moment).", "{0}: không chụp được (Roblox chưa vẽ gì trong cửa sổ; thử lại sau giây lát)."),
    ("{0}: the picture came out black (Windows may be locked, or the game isn't drawing).", "{0}: ảnh bị đen (có thể Windows đang khóa, hoặc game không vẽ hình)."),
    ("{0} more not pictured: Discord shows 10 at most.", "Còn {0} tài khoản chưa chụp: Discord chỉ hiện tối đa 10 ảnh."),
    ("Couldn't send the picture to Discord. Try again in a moment.", "Không gửi được ảnh lên Discord. Thử lại sau giây lát."),
    ("Already taking a screenshot. Try again in a moment.", "Đang chụp màn hình rồi. Thử lại sau giây lát."),
    ("Wait {0} s, then try again.", "Chờ {0} giây rồi thử lại."),
    ("{0} took a screenshot of this PC's Roblox windows from Discord.", "{0} vừa chụp màn hình các cửa sổ Roblox trên máy này từ Discord."),
    ("Accounts are still moving to another server. Try again once they're in.", "Tài khoản đang chuyển server. Vào xong rồi hãy thử lại."),
    ("Roblox has a notice on this account to accept first. Open its roblox.com and accept it.", "Roblox có thông báo cho tài khoản này cần xác nhận trước. Mở roblox.com của tài khoản và bấm đồng ý."),
    ("Roblox refused to sign this account in (HTTP {0}). Open its roblox.com to see why.", "Roblox không cho tài khoản này đăng nhập (HTTP {0}). Mở roblox.com của nó để xem lý do."),
    ("Couldn't open the share link (HTTP {0}). Check the link, or try again in a moment.", "Không mở được link chia sẻ (HTTP {0}). Kiểm tra lại link hoặc thử lại sau giây lát."),
    ("The share link is invalid or has expired.", "Link chia sẻ không hợp lệ hoặc đã hết hạn."),
    ("Roblox is rate-limiting requests; try again shortly.", "Roblox đang tạm chặn vì có quá nhiều yêu cầu. Chờ chút rồi thử lại."),
    ("Roblox is missing a file (RobloxPlayerBeta.dll). Install Roblox again from roblox.com/download.", "Roblox thiếu file RobloxPlayerBeta.dll. Cài lại Roblox từ roblox.com/download."),
    ("RobloxPlayerBeta.exe was not found. Pick another option under Settings › Launching › Open Roblox with, or reinstall Roblox.", "Không tìm thấy RobloxPlayerBeta.exe. Chọn cách mở khác ở Cài đặt › Khởi chạy › Mở Roblox bằng, hoặc cài lại Roblox."),
    ("{0} is not installed.", "Máy chưa cài {0}."),
    ("The official Roblox client is not installed.", "Máy chưa cài Roblox bản chính thức."),
    ("Roblox isn't installed. Install it from roblox.com/download, then try again.", "Máy chưa cài Roblox. Cài từ roblox.com/download rồi thử lại."),
    ("Roblox isn't on this PC yet: installing it…", "Máy chưa có Roblox: đang cài…"),
    ("Roblox isn't installed, and Bloxkeep couldn't download its installer. Install it from roblox.com/download, then try again.", "Máy chưa cài Roblox và Bloxkeep không tải được bộ cài. Cài từ roblox.com/download rồi thử lại."),
    ("Roblox's installer ended, but Roblox still isn't found. Install it from roblox.com/download, then try again.", "Bộ cài Roblox đã chạy xong nhưng vẫn không thấy Roblox. Cài từ roblox.com/download rồi thử lại."),
    ("Only Roblox from the Microsoft Store is installed. Choose it under Settings › Launching › Open Roblox with, or install Roblox from roblox.com/download.", "Máy chỉ có Roblox bản Microsoft Store. Chọn bản này ở Cài đặt › Khởi chạy › Mở Roblox bằng, hoặc cài Roblox từ roblox.com/download."),
    ("Only Roblox VNG is installed. Choose Roblox VNG under Settings › Launching › Open Roblox with, or install Roblox from roblox.com/download.", "Máy này chỉ có Roblox VNG. Chọn Roblox VNG ở Cài đặt › Khởi chạy › Mở Roblox bằng, hoặc cài Roblox từ roblox.com/download."),
    ("Roblox VNG isn't installed. Pick another option under Settings › Launching › Open Roblox with.", "Máy chưa cài Roblox VNG. Chọn cách khác ở Cài đặt › Khởi chạy › Mở Roblox bằng."),
    ("Roblox from the Microsoft Store isn't installed. Pick another option under Settings › Launching › Open Roblox with.", "Máy chưa cài Roblox bản Microsoft Store. Chọn cách mở khác ở Cài đặt › Khởi chạy › Mở Roblox bằng."),
    ("Couldn't start Roblox from the Microsoft Store.", "Không mở được Roblox bản Microsoft Store."),
    ("Windows couldn't start Roblox (error {0}).", "Windows không mở được Roblox (lỗi {0})."),
    ("Enter a Place ID or paste a Roblox game link.", "Nhập Place ID hoặc dán link game Roblox."),
    ("This share link doesn't lead to a game. Paste a game link, a private server link or an invite.", "Link chia sẻ này không dẫn vào game. Dán link game, link server riêng hoặc link mời."),
    ("Pick the game from the search list, or paste a game link or Place ID.", "Chọn game trong kết quả tìm kiếm, hoặc dán link game hay Place ID."),
    ("Invalid Place ID.", "Place ID không hợp lệ."),
    ("Invalid Roblox community.", "Cộng đồng Roblox không hợp lệ."),
    ("Select a signed-in Roblox Global account.", "Chọn một tài khoản Roblox Global đã đăng nhập."),
    ("Roblox did not return community membership.", "Roblox không trả về trạng thái thành viên."),
    ("Transfer community ownership before leaving.", "Chuyển quyền sở hữu cộng đồng trước khi rời."),
    ("Roblox requires verification to change this membership.", "Roblox yêu cầu xác minh để thay đổi trạng thái thành viên."),
    ("Invalid Job ID (expected xxxxxxxx-xxxx-xxxx-xxxx-xxxxxxxxxxxx).", "Job ID không hợp lệ (phải có dạng xxxxxxxx-xxxx-xxxx-xxxx-xxxxxxxxxxxx)."),
    ("Invalid private server access code.", "Mã vào server riêng không hợp lệ."),
    ("Roblox didn't answer (HTTP {0}).", "Roblox không phản hồi (HTTP {0})."),
    ("Bloxkeep is locked.", "Bloxkeep đang khóa."),
    ("Use 2 to 20 letters or digits (spaces, dots, dashes and underscores too).", "Dùng 2 đến 20 chữ hoặc số (được có dấu cách, dấu chấm, gạch ngang, gạch dưới)."),
    ("Account not found.", "Không tìm thấy tài khoản."),
    ("Couldn't save data: {0}", "Không lưu được dữ liệu: {0}"),
    ("Couldn't save your settings. Does another program hold Bloxkeep's data folder?", "Không lưu được cài đặt. Có chương trình khác đang giữ thư mục dữ liệu của Bloxkeep không?"),
    ("Bloxkeep is already running as administrator. Close it, then start Bloxkeep again.", "Bloxkeep đang chạy bằng quyền quản trị. Đóng nó rồi mở lại Bloxkeep."),
    ("Unknown command: {0}", "Lệnh không hợp lệ: {0}"),
    ("Bloxkeep couldn't read this Roblox link. Press Play again on the website.", "Bloxkeep không đọc được link Roblox này. Bấm Chơi lại trên trang web."),
    ("Unknown notification kind.", "Loại thông báo không hợp lệ."),
    ("Couldn't reach Roblox. Check your internet connection and try again.", "Không kết nối được Roblox. Kiểm tra mạng rồi thử lại."),
    ("Windows denied access to the file.", "Windows không cho truy cập file này."),
    ("Windows couldn't read or write the file (another program may be using it).", "Windows không đọc hay ghi được file (có thể chương trình khác đang dùng)."),
    ("Roblox sent an answer Bloxkeep didn't expect. Try again in a moment.", "Roblox trả về kết quả Bloxkeep không đọc được. Thử lại sau giây lát."),
    ("Something went wrong. Try again in a moment.", "Có lỗi xảy ra. Thử lại sau giây lát."),
    ("Couldn't open the data file: {0}", "Không mở được file dữ liệu: {0}"),
    ("Windows couldn't open File Explorer.", "Windows không mở được File Explorer."),
    ("Bloxkeep is already set up.", "Bloxkeep đã thiết lập rồi."),
    ("The master password needs at least 6 characters.", "Mật khẩu chủ cần ít nhất 6 ký tự."),
    ("The master password can't be only spaces.", "Mật khẩu chủ không được chỉ có dấu cách."),
    ("The new password is the same as the current one.", "Mật khẩu mới trùng với mật khẩu hiện tại."),
    ("Enter your master password.", "Chưa nhập mật khẩu chủ."),
    ("The new password needs at least 6 characters.", "Mật khẩu mới cần ít nhất 6 ký tự."),
    ("The current master password is incorrect.", "Mật khẩu chủ hiện tại không đúng."),
    ("Roblox didn't accept that sign-in. Please try again.", "Roblox không chấp nhận lần đăng nhập này. Thử lại nhé."),
    ("Roblox didn't return a sign-in code.", "Roblox không trả về mã đăng nhập."),
    ("Enter the username and password.", "Nhập đủ tên đăng nhập và mật khẩu."),
    ("Incorrect username or password.", "Sai tên đăng nhập hoặc mật khẩu."),
    ("Roblox has locked this account to protect it. Reset its password on roblox.com (Forgot password) and sign in again, or sign in with your phone.", "Roblox đã khóa tài khoản này để bảo vệ. Đặt lại mật khẩu trên roblox.com (Quên mật khẩu) rồi đăng nhập lại, hoặc đăng nhập bằng điện thoại."),
    ("Roblox reports a problem with this account (it may be restricted or banned). Check it on roblox.com.", "Roblox báo tài khoản này có vấn đề (có thể bị hạn chế hoặc bị ban). Kiểm tra trên roblox.com."),
    ("Roblox doesn't allow a password sign-in for this account here. Sign in with your phone or the browser instead.", "Roblox không cho tài khoản này đăng nhập bằng mật khẩu ở đây. Đăng nhập bằng điện thoại hoặc trình duyệt."),
    ("Roblox wants a captcha Bloxkeep didn't get. Try again, or sign in with your phone or the browser.", "Roblox yêu cầu captcha nhưng Bloxkeep không nhận được. Thử lại, hoặc đăng nhập bằng điện thoại hay trình duyệt."),
    ("Roblox didn't accept the sign-in (HTTP {0}). Try again, or sign in with your phone or the browser.", "Roblox không chấp nhận đăng nhập (HTTP {0}). Thử lại, hoặc đăng nhập bằng điện thoại hay trình duyệt."),
    ("Too many sign-in attempts. Wait a few minutes and try again.", "Thử đăng nhập quá nhiều lần. Chờ vài phút rồi thử lại."),
    ("Enter the verification code.", "Chưa nhập mã xác minh."),
    ("That verification code is wrong or expired.", "Mã xác minh sai hoặc đã hết hạn."),
    ("Start the sign-in again.", "Đăng nhập lại từ đầu."),
    ("Roblox didn't say which captcha to show.", "Roblox không cho biết cần hiện captcha nào."),
    ("Roblox didn't accept the sign-in check. Please try again.", "Roblox không chấp nhận bước xác minh. Thử lại nhé."),
    ("Solve the puzzle", "Giải câu đố"),
    ("Loading the puzzle…", "Đang tải câu đố…"),
    ("Show the puzzle again", "Hiện lại câu đố"),
    ("Try again", "Thử lại"),
    ("Press and hold", "Nhấn giữ"),
    ("Press and hold the button until it fills up.", "Nhấn giữ nút đến khi nút đầy."),
    ("Checking…", "Đang kiểm tra…"),
    ("That didn't work. Try again.", "Chưa được. Thử lại nhé."),
    ("The puzzle was closed.", "Đã đóng câu đố."),
    ("Couldn't load the puzzle. Check your internet connection and try again.", "Không tải được câu đố. Kiểm tra mạng rồi thử lại."),
    ("The puzzle couldn't load. Close this window and sign in again.", "Không tải được câu đố. Đóng cửa sổ này rồi đăng nhập lại."),
    ("Couldn't open the captcha: {0}", "Không mở được captcha: {0}"),
    ("Roblox asked for a check Bloxkeep can't show yet ({0}). Try again later, or sign in with your phone.", "Roblox yêu cầu bước xác minh Bloxkeep chưa hiện được ({0}). Thử lại sau, hoặc đăng nhập bằng điện thoại."),
    ("Roblox asked for a sign-in check Bloxkeep doesn't support yet. Sign in with your phone or the browser instead. The details were saved in error.log (Settings › Backup & data › Open folder).", "Roblox yêu cầu bước xác minh Bloxkeep chưa hỗ trợ. Đăng nhập bằng điện thoại hoặc trình duyệt. Chi tiết đã lưu vào error.log (mở thư mục ở Cài đặt › Sao lưu & dữ liệu)."),
    ("Roblox wants this account to turn on 2-step verification before it signs in. Sign in on roblox.com or in the Roblox app, turn it on there, then try again, or sign in with your phone.", "Roblox yêu cầu tài khoản này bật xác minh 2 bước mới cho đăng nhập. Đăng nhập trên roblox.com hoặc app Roblox, bật xác minh 2 bước rồi thử lại, hoặc đăng nhập bằng điện thoại."),
    ("Roblox blocked this sign-in. Sign in with your phone or the browser instead.", "Roblox đã chặn lần đăng nhập này. Đăng nhập bằng điện thoại hoặc trình duyệt."),
    ("This account confirms sign-ins with a security key, a passkey or another device, which Bloxkeep can't do. Sign in with your phone or the browser instead.", "Tài khoản này xác nhận đăng nhập bằng khóa bảo mật, passkey hoặc thiết bị khác, Bloxkeep không hỗ trợ cách này. Đăng nhập bằng điện thoại hoặc trình duyệt."),
    ("That code was used already. Wait for the next one in the authenticator app.", "Mã này đã dùng rồi. Chờ mã mới trong app xác thực."),
    ("This sign-in has expired. Sign in again.", "Phiên đăng nhập đã hết hạn. Đăng nhập lại."),
    ("Enter the code from the authenticator app.", "Nhập mã từ app xác thực."),
    ("Roblox wants an extra check for this sign-in. Use Sign in with browser instead.", "Roblox cần xác minh thêm cho lần đăng nhập này. Chọn Đăng nhập bằng trình duyệt."),
    ("Roblox wants an extra check for this sign-in. Sign in with the username and password instead.", "Roblox cần xác minh thêm cho lần đăng nhập này. Đăng nhập bằng tên đăng nhập và mật khẩu."),
    ("Roblox keeps asking for a new puzzle. Sign in with your phone instead, or try again later.", "Roblox cứ đòi giải câu đố mới. Đăng nhập bằng điện thoại, hoặc thử lại sau."),
    ("Too many tries. Try again in {0} seconds.", "Nhập sai nhiều lần. Thử lại sau {0} giây."),
    ("Paste the .ROBLOSECURITY cookie.", "Chưa dán cookie .ROBLOSECURITY."),
    ("The cookie is invalid or has expired.", "Cookie không hợp lệ hoặc đã hết hạn."),
    ("The new cookie is invalid or has expired.", "Cookie mới không hợp lệ hoặc đã hết hạn."),
    ("This cookie signs in another account. Add it as a new account instead.", "Cookie này là của tài khoản khác. Thêm nó thành tài khoản mới."),
    ("Bloxkeep was locked.", "Bloxkeep vừa bị khóa."),
    ("Invalid field.", "Mục không hợp lệ."),
    ("Already checking — please wait.", "Đang kiểm tra rồi, chờ một chút."),
    ("Checking sign-ins… {0}/{1}", "Đang kiểm tra đăng nhập… {0}/{1}"),
    ("Create a Roblox account", "Tạo tài khoản Roblox"),
    ("Fill in Roblox's sign-up form. Each account you make is saved to Bloxkeep. Press Done when finished.", "Điền form đăng ký của Roblox. Mỗi tài khoản tạo xong được lưu vào Bloxkeep. Xong thì bấm Xong."),
    ("Opening Roblox's sign-up page…", "Đang mở trang đăng ký Roblox…"),
    ("Make the next account, or press Done.", "Tạo tài khoản tiếp, hoặc bấm Xong."),
    ("Pick at least two signed-in roblox.com accounts to friend each other.", "Chọn ít nhất 2 tài khoản roblox.com đang đăng nhập để kết bạn với nhau."),
    ("Already friending accounts. Wait for it to finish.", "Đang kết bạn rồi, chờ xong đã."),
    ("Friending accounts… {0}/{1}", "Đang kết bạn… {0}/{1}"),
    ("Stopped: the check was closed. {0} new friends so far.", "Đã dừng vì ô kiểm tra bị đóng. Đã kết bạn {0} cặp."),
    ("Roblox is rate-limiting requests; try again shortly. {0} new friends so far.", "Roblox đang tạm chặn vì quá nhiều yêu cầu, chờ chút rồi thử lại. Đã kết bạn {0} cặp."),
    ("Friend each other: {0} new, {1} already friends, {2} failed.", "Kết bạn: {0} cặp mới, {1} cặp đã là bạn, {2} cặp lỗi."),
    ("This account has no saved username.", "Tài khoản này chưa lưu tên đăng nhập."),
    ("This account has no saved password.", "Tài khoản này chưa lưu mật khẩu."),
    ("Couldn't access the clipboard; try again.", "Không dùng được clipboard. Thử lại."),
    ("That link isn't a private server's. Paste the private server's link, or enter the code the game asks for.", "Đây không phải link server riêng. Dán link server riêng, hoặc nhập code game yêu cầu."),
    ("Enter the code the game asks for, or put a private server's link in the game box first.", "Nhập code game yêu cầu, hoặc dán link server riêng vào ô game trước."),
    ("That code is too long.", "Code này dài quá."),
    ("Put the game in the game box first, then save its code.", "Nhập game vào ô game trước rồi mới lưu code."),
    ("Private server", "Server riêng"),
    ("Managing Roblox accounts", "Đang quản lý tài khoản Roblox"),
    ("{0} games", "{0} game"),
    ("Get Bloxkeep", "Tải Bloxkeep"),
    ("View game", "Xem game"),
    (
        "That isn't a whole Roblox cookie: it has characters a cookie never has (\"…\", curly quotes or accents). Copy it again, all of it.",
        "Đây không phải cookie Roblox đầy đủ: có ký tự mà cookie không bao giờ có (\"…\", ngoặc cong hoặc chữ có dấu). Copy lại toàn bộ.",
    ),
    ("This account's saved sign-in is damaged — sign in to it again.", "Đăng nhập đã lưu của tài khoản này bị hỏng — hãy đăng nhập lại."),
    (
        "{0} would update Roblox as this window opens, and that closes every Roblox window open. Close the other Roblox windows first, or use Close, update, reopen under Settings › Roblox version.",
        "Mở cửa sổ này thì {0} sẽ cập nhật Roblox và tắt hết các cửa sổ Roblox đang mở. Đóng các cửa sổ kia trước, hoặc dùng Đóng, cập nhật, mở lại ở Cài đặt › Phiên bản Roblox.",
    ),
    (
        "Roblox would install an update as this window opens, and that closes every Roblox window open. Close the other Roblox windows first, or use Close, update, reopen under Settings › Roblox version.",
        "Mở cửa sổ này thì Roblox sẽ tự cập nhật và tắt hết các cửa sổ Roblox đang mở. Đóng các cửa sổ kia trước, hoặc dùng Đóng, cập nhật, mở lại ở Cài đặt › Phiên bản Roblox.",
    ),
    (
        "{0} waits to rejoin: opening it now would make Roblox update and close every Roblox window open. It rejoins once the other windows are closed or Roblox is updated.",
        "{0} chờ vào lại: mở bây giờ thì Roblox sẽ tự cập nhật và tắt hết các cửa sổ đang mở. Sẽ vào lại khi các cửa sổ kia đóng hoặc Roblox cập nhật xong.",
    ),
    ("Restarting {0}'s Roblox: its window stopped responding…", "Đang mở lại Roblox của {0}: cửa sổ bị treo…"),
    ("{0}'s Roblox window stopped responding.", "Cửa sổ Roblox của {0} bị treo."),
    ("{0} stays where it is: {1}", "{0} vẫn ở chỗ cũ: {1}"),
    ("Recording stopped: a macro holds up to {0} steps.", "Đã dừng ghi: mỗi macro tối đa {0} bước."),
    (
        "The recording was longer than a macro holds ({0} steps): its last {1} steps were left out.",
        "Bản ghi dài hơn mức tối đa của macro ({0} bước): {1} bước cuối đã bị bỏ.",
    ),
    ("{0} · {1} games", "{0} · {1} game"),
    ("You can save up to {0} servers. Delete one first.", "Chỉ lưu được tối đa {0} server. Xóa bớt một cái trước."),
    ("That saved server isn't there any more.", "Server đã lưu này không còn nữa."),
    ("This saved server has no code.", "Server này không có code."),
    ("Multi-Roblox isn't working yet: Roblox was already open before it was turned on.", "Multi-Roblox chưa hoạt động vì Roblox đã mở trước khi bật."),
    ("Roblox also starts by itself in the background when Windows starts.", "Roblox cũng tự chạy ngầm mỗi khi Windows khởi động."),
    ("A new Roblox window may close the old one.", "Cửa sổ Roblox mới có thể đóng cửa sổ cũ."),
    ("Multi-Roblox is off, so each new Roblox window closes the previous one.", "Multi-Roblox đang tắt nên mỗi cửa sổ Roblox mới sẽ đóng cửa sổ trước."),
    ("Bloxkeep's Roblox watch found that Roblox {0} changed its single-window code, so Multi-Roblox may not work. If Roblox closes a window when the next one opens, Bloxkeep will say so.", "Bloxkeep thấy Roblox {0} đã đổi mã chặn mở nhiều cửa sổ nên Multi-Roblox có thể không chạy. Nếu Roblox đóng cửa sổ cũ khi mở cửa sổ mới, Bloxkeep sẽ báo."),
    ("Roblox {0} renamed its single-window lock. Bloxkeep holds the new name as well, but that isn't proven yet. If Roblox closes a window when the next one opens, Bloxkeep will say so.", "Roblox {0} đã đổi tên khóa chặn mở nhiều cửa sổ. Bloxkeep đã giữ cả tên mới, nhưng chưa chắc đã đủ. Nếu Roblox đóng cửa sổ cũ khi mở cửa sổ mới, Bloxkeep sẽ báo."),
    ("Unlock Bloxkeep to add the error log: account names are taken out of it first.", "Mở khóa Bloxkeep để gửi kèm nhật ký lỗi (đã lọc bỏ tên tài khoản)."),
    ("Bug report", "Báo lỗi"),
    ("Idea", "Góp ý"),
    ("Contact: {0}", "Liên hệ: {0}"),
    ("(no error log)", "(không kèm nhật ký lỗi)"),
    ("All of it is sent ({0} KB); its last lines:", "Gửi toàn bộ ({0} KB), đây là các dòng cuối:"),
    ("Write a few words first.", "Viết vài chữ trước đã."),
    ("Feedback was just sent. Wait a minute before sending more.", "Bạn vừa gửi góp ý. Chờ một phút rồi gửi tiếp."),
    ("Couldn't reach the feedback service. Check the internet connection and try again.", "Không kết nối được máy chủ góp ý. Kiểm tra mạng rồi thử lại."),
    ("A lot of feedback is arriving right now. Try again in a minute.", "Đang có nhiều góp ý gửi tới. Thử lại sau một phút."),
    ("Couldn't send it: the feedback service answered {0}. Try again later.", "Chưa gửi được: máy chủ góp ý trả về mã {0}. Thử lại sau."),
    ("Roblox {0} no longer has the single-window lock Multi-Roblox holds, so Roblox will probably close each window when the next one opens.", "Roblox {0} đã bỏ khóa chặn mở nhiều cửa sổ mà Multi-Roblox đang giữ, nên nhiều khả năng mỗi lần mở cửa sổ mới, Roblox sẽ đóng cửa sổ cũ."),
    ("Only {0} of RAM is free, and {1} more Roblox window needs about {2}. The PC may slow down or Roblox may crash.", "Chỉ còn trống {0} RAM, mà mở thêm {1} cửa sổ Roblox cần khoảng {2}. Máy có thể chậm hoặc Roblox bị văng."),
    ("Only {0} of RAM is free, and {1} more Roblox windows need about {2}. The PC may slow down or Roblox may crash.", "Chỉ còn trống {0} RAM, mà mở thêm {1} cửa sổ Roblox cần khoảng {2}. Máy có thể chậm hoặc Roblox bị văng."),
    ("RAM is free, but Windows' virtual memory is almost full, so {0} more Roblox window may crash as it opens. Close other apps or increase virtual memory.", "RAM còn trống nhưng bộ nhớ ảo của Windows sắp đầy, mở thêm {0} cửa sổ Roblox có thể bị văng. Tắt bớt ứng dụng khác hoặc tăng bộ nhớ ảo."),
    ("RAM is free, but Windows' virtual memory is almost full, so {0} more Roblox windows may crash as they open. Close other apps or increase virtual memory.", "RAM còn trống nhưng bộ nhớ ảo của Windows sắp đầy, mở thêm {0} cửa sổ Roblox có thể bị văng. Tắt bớt ứng dụng khác hoặc tăng bộ nhớ ảo."),
    ("RAM is free, but Windows' virtual memory is almost full, so a Roblox window may crash. Close other apps or increase virtual memory.", "RAM còn trống nhưng bộ nhớ ảo của Windows sắp đầy nên Roblox có thể bị văng. Tắt bớt ứng dụng khác hoặc tăng bộ nhớ ảo."),
    ("Imported accounts checked: {0} valid, {1} expired.", "Đã kiểm tra tài khoản vừa nhập: {0} còn dùng được, {1} cần đăng nhập lại."),
    ("Choose another Bloxkeep data file", "Chọn file dữ liệu Bloxkeep khác"),
    ("Bloxkeep data files", "File dữ liệu Bloxkeep"),
    ("This file is too large to be a Bloxkeep data file.", "File này quá lớn, không thể là file dữ liệu Bloxkeep."),
    ("This is the vault you're using.", "Đây là file dữ liệu bạn đang dùng."),
    ("This file is not a Bloxkeep data file (.rmv).", "File này không phải file dữ liệu Bloxkeep (.rmv)."),
    ("Choose the file first.", "Chọn file trước."),
    ("Enter the master password of that file.", "Nhập mật khẩu chủ của file đó."),
    ("Still opening the file — please wait.", "Đang mở file, chờ một chút."),
    ("Too many wrong tries. Try again in {0} seconds.", "Nhập sai nhiều lần. Thử lại sau {0} giây."),
    ("Wrong master password for this file.", "Sai mật khẩu chủ của file này."),
    ("Choose Roblox Account Manager's AccountData.json", "Chọn file AccountData.json của Roblox Account Manager"),
    ("This isn't Roblox Account Manager's AccountData.json.", "Đây không phải file AccountData.json của Roblox Account Manager."),
    ("Enter Roblox Account Manager's password.", "Chưa nhập mật khẩu của Roblox Account Manager."),
    ("Wrong password for this file.", "Sai mật khẩu của file này."),
    ("This file was saved without a password on another PC; only that PC can open it. Set a password in Roblox Account Manager there, then import the file again.", "File này được lưu không có mật khẩu trên máy khác nên chỉ máy đó mở được. Đặt mật khẩu trong Roblox Account Manager ở máy đó rồi nhập lại file."),
    ("There are no accounts in this file.", "File này không có tài khoản nào."),
    ("Paste one cookie a line.", "Dán mỗi dòng một cookie."),
    ("At most {0} lines at a time.", "Mỗi lần tối đa {0} dòng."),
    ("Couldn't reach Roblox to check the cookies. Check your connection and try again.", "Không kết nối được Roblox để kiểm tra cookie. Kiểm tra mạng rồi thử lại."),
    ("Roblox didn't accept any of these cookies.", "Roblox không nhận cookie nào trong danh sách."),
    ("Pasted list", "Danh sách đã dán"),
    ("The file was closed because it was open too long. Open it again.", "File đã tự đóng vì mở quá lâu. Mở lại."),
    ("Imported preset", "Preset đã nhập"),
    (" (imported)", " (đã nhập)"),
    (" (imported {0})", " (đã nhập {0})"),
    ("{0} left the game — rejoining in {1}s…", "{0} đã thoát game, tự vào lại sau {1} giây…"),
    ("{0} ran out of memory and Roblox crashed — rejoining in {1}s…", "{0} hết bộ nhớ, Roblox bị văng. Tự vào lại sau {1} giây…"),
    ("{0} waits to rejoin: Windows' virtual memory is almost full, so a new Roblox window would crash as it opens. It rejoins once there's room.", "{0} đang chờ vào lại: bộ nhớ ảo của Windows sắp đầy, mở Roblox lúc này sẽ bị văng. Đủ chỗ sẽ tự vào lại."),
    ("{0} lost connection — restarting Roblox…", "{0} rớt mạng, đang mở lại Roblox…"),
    ("{0} was disconnected ({1}) — restarting Roblox…", "{0} bị văng ({1}), đang mở lại Roblox…"),
    ("{0} dropped out of the game, reason unknown — restarting Roblox…", "{0} bị văng khỏi game không rõ lý do, đang mở lại Roblox…"),
    ("{0} was closed to rejoin: Roblox said it was out of a game twice, and its log said nothing", "Bloxkeep đóng {0} để vào lại: Roblox báo tài khoản không ở trong game 2 lần liền, log của Roblox không ghi gì"),
    ("{0} was closed to rejoin: its log said in a game, but Roblox said it was out of one {1} times", "Bloxkeep đóng {0} để vào lại: log ghi đang trong game, nhưng Roblox báo không ở trong game {1} lần liền"),
    ("{0} was closed to rejoin: a teleport ran over {1} s while Roblox said it was out of a game", "Bloxkeep đóng {0} để vào lại: dịch chuyển kéo dài quá {1} giây trong khi Roblox báo không ở trong game"),
    ("{0} was kicked by the game, rejoining: {1}", "{0} bị game kick, đang vào lại: {1}"),
    ("{0} was kicked by the game — rejoining…", "{0} bị game kick, đang vào lại…"),
    ("{0}'s server shut down — joining another one…", "Server của {0} đã tắt, đang vào server khác…"),
    ("{0} couldn't get into that server (full or closed) — joining another one…", "{0} không vào được server đó (đã đầy hoặc đã đóng), đang vào server khác…"),
    ("{0} couldn't get into the game — trying again…", "{0} không vào được game, đang thử lại…"),
    ("{0} couldn't get into the game, trying again: {1}", "{0} không vào được game, đang thử lại: {1}"),
    ("{0} can't get into the game, so Bloxkeep doesn't try again: {1}", "{0} không vào được game nên Bloxkeep không thử lại: {1}"),
    ("{0} can't get into the game: Roblox wants a check that it isn't a bot first, so Bloxkeep leaves the window open and doesn't try again.", "{0} không vào được game: Roblox đòi xác minh tài khoản không phải bot trước, nên Bloxkeep để nguyên cửa sổ và không thử lại."),
    ("Roblox answered status {0}", "Roblox trả về mã {0}"),
    ("{0} was banned from {1} by the game: {2}", "{0} bị game {1} ban: {2}"),
    ("{0} was banned from {1} by the game until {2}.", "{0} bị game {1} ban đến {2}."),
    ("{0} was banned from {1} by the game until {2}: {3}", "{0} bị game {1} ban đến {2}: {3}"),
    ("{0} was banned from {1} by the game.", "{0} bị game {1} ban."),
    ("{0} was banned from this game, so Roblox will most likely not let them in (Join Error 600).", "{0} đã bị game này ban, nên nhiều khả năng Roblox sẽ không cho vào (lỗi 600)."),
    ("{0} were banned from this game, so Roblox will most likely not let them in (Join Error 600).", "{0} đã bị game này ban, nên nhiều khả năng Roblox sẽ không cho vào (lỗi 600)."),
    ("Asking Roblox whether the game's ban still stands…", "Đang hỏi Roblox xem game còn ban không…"),
    ("{0} was banned from this game, so the preset didn't open it. Play it on its own to try anyway.", "{0} đã bị game này ban nên Preset bỏ qua tài khoản này. Muốn thử thì bấm Chơi trên tài khoản đó."),
    ("{0} keeps getting disconnected — Bloxkeep keeps rejoining every {1}s.", "{0} cứ bị văng khỏi game. Bloxkeep vẫn tự vào lại mỗi {1} giây."),
    ("Restarting {0}'s Roblox (its preset restarts it every {1} h)…", "Đang mở lại Roblox của {0} (Preset hẹn mở lại mỗi {1} giờ)…"),
    ("Couldn't rejoin {0}: {1}", "{0} không vào lại được: {1}"),
    ("Didn't rejoin {0}: Multi-Roblox isn't ready, so a new Roblox window would close the one that's open.", "Chưa cho {0} vào lại: Multi-Roblox chưa sẵn sàng, mở Roblox mới sẽ đóng mất cửa sổ đang mở."),
    ("Waiting for the previous Roblox window to open…", "Đang chờ cửa sổ Roblox trước mở xong…"),
    ("Waiting for the previous account to join its game…", "Đang chờ tài khoản trước vào game…"),
    ("Waiting for the windows still loading to free RAM before the next account…", "Đang chờ các cửa sổ đang tải nhả bớt RAM rồi mới mở tài khoản tiếp…"),
    ("Couldn't restart to update. It installs by itself when you quit Bloxkeep.", "Chưa khởi động lại được để cập nhật. Bản cập nhật sẽ tự cài khi bạn thoát Bloxkeep."),
    ("Bloxkeep couldn't update to {0}: a program it opened earlier (Bloxstrap, or a Roblox window) was still using its folder. Close those, then click Restart to update again.", "Chưa cập nhật lên {0} được vì một chương trình Bloxkeep mở trước đó (Bloxstrap hoặc cửa sổ Roblox) vẫn đang dùng thư mục của Bloxkeep. Đóng chúng rồi bấm Khởi động lại để cập nhật lần nữa."),
    ("Bloxkeep couldn't update to {0}. Click Restart to update to try again.", "Bloxkeep chưa cập nhật lên {0} được. Muốn thử lại, hãy bấm Khởi động lại để cập nhật."),
    ("Bloxkeep was updated to {0}. Unlock it to carry on.", "Bloxkeep đã cập nhật lên {0}. Mở khóa để dùng tiếp."),
    ("Bloxkeep installed a small fix. Unlock it to carry on.", "Bloxkeep vừa cài một bản vá nhỏ. Mở khóa để dùng tiếp."),
    ("Bloxkeep restarted. Unlock it to carry on.", "Bloxkeep vừa khởi động lại. Mở khóa để dùng tiếp."),
    ("The update to {0} didn't install, so Bloxkeep started again as it was. Unlock it to carry on.", "Không cài được bản {0} nên Bloxkeep mở lại bản cũ. Mở khóa để dùng tiếp."),
    ("The update is still downloading. Try again in a moment.", "Bản cập nhật vẫn đang tải. Thử lại sau giây lát."),
    ("No update is ready to install. Check for updates again.", "Chưa có bản cập nhật để cài. Kiểm tra cập nhật lại."),
    ("Couldn't reach the update server. Check your internet connection.", "Không kết nối được máy chủ cập nhật. Kiểm tra mạng."),
    ("The update couldn't be checked or downloaded. Bloxkeep tries again later.", "Không kiểm tra hay tải được bản cập nhật. Bloxkeep sẽ thử lại sau."),
    ("Your PC is using {0}% of its RAM. Close some Roblox windows if things get slow.", "Máy đang dùng {0}% RAM. Đóng bớt cửa sổ Roblox nếu thấy lag."),
    ("Your PC is using {0}% of its RAM with one Roblox window. Close other apps if Roblox gets slow.", "Máy đang dùng {0}% RAM dù chỉ mở một cửa sổ Roblox. Đóng bớt ứng dụng khác nếu Roblox lag."),
    ("The network changed while Roblox was opening. Keep your VPN or network stable and try again. Your saved sign-in was left unchanged.", "Mạng đã đổi khi mở Roblox. Hãy giữ kết nối mạng hoặc VPN ổn định rồi thử lại. Bloxkeep vẫn giữ trạng thái đăng nhập đã lưu."),
    ("Roblox refused {0}'s sign-in (error {1}). Trying once more with a new one…", "Roblox từ chối đăng nhập của {0} (lỗi {1}). Đang thử lại một lần với vé mới…"),
    ("{0}'s window came up signed in as {1}. Bloxkeep closes it and opens {0} again.", "Cửa sổ của {0} lại đăng nhập bằng {1}. Bloxkeep đóng nó và mở lại {0}."),
    ("{0}'s window came up signed in as another Roblox account. Bloxkeep closes it and opens {0} again.", "Cửa sổ của {0} lại đăng nhập bằng một tài khoản Roblox khác. Bloxkeep đóng nó và mở lại {0}."),
    ("{0}'s window came up signed in as another Roblox account again, so Bloxkeep closed it. Open {0} again in a few minutes.", "Cửa sổ của {0} lại đăng nhập nhầm tài khoản Roblox khác lần nữa nên Bloxkeep đã đóng nó. Vài phút nữa hãy mở lại {0}."),
    ("Roblox refused {0}'s sign-in in its window (error {1}). Try again in a few minutes; a VPN or proxy that changes your address can cause this.", "Roblox từ chối đăng nhập của {0} trong cửa sổ Roblox (lỗi {1}). Thử lại sau vài phút; VPN hoặc proxy làm đổi địa chỉ mạng có thể gây ra lỗi này."),
    ("Already launching — wait a moment or press Stop.", "Đang mở Roblox rồi, chờ chút hoặc bấm Dừng."),
    ("Select at least one account.", "Chọn ít nhất một tài khoản."),
    ("Reading the share link…", "Đang đọc link chia sẻ…"),
    ("{0}: already running — skipped.", "Bỏ qua {0}: đang chạy rồi."),
    ("{0}: already in this game — skipped.", "Bỏ qua {0}: đang ở game này rồi."),
    ("{0}: already on the home screen — skipped.", "Bỏ qua {0}: đang ở màn hình chính rồi."),
    ("{0} will leave the game and go to the Roblox home screen.", "{0} sẽ thoát game và về màn hình chính Roblox."),
    ("{0} will leave what they're playing now and open this game instead.", "{0} sẽ thoát game đang chơi để vào game này."),
    ("Closing {0}'s Roblox to switch games…", "Đang đóng Roblox của {0} để chuyển game…"),
    ("Launching {0} ({1}/{2})…", "Đang mở {0} ({1}/{2})…"),
    ("Give the preset a name.", "Đặt tên cho Preset."),
    ("Enter the server's Job ID.", "Nhập Job ID của server."),
    ("You can save up to {0} presets.", "Chỉ lưu được tối đa {0} Preset."),
    ("Preset not found.", "Không tìm thấy Preset."),
    ("This preset has no accounts left.", "Preset này không còn tài khoản nào."),
    (" (copy)", " (bản sao)"),
    (" (copy {0})", " (bản sao {0})"),
    ("This preset has no schedule. Edit it to add one.", "Preset này chưa hẹn giờ. Bấm Sửa để thêm."),
    ("Finding a server…", "Đang tìm server…"),
    ("Locked", "Đang khóa"),
    ("On", "Bật"),
    ("Off", "Tắt"),
    ("1 Roblox window open", "Đang mở 1 cửa sổ Roblox"),
    ("{0} Roblox windows open", "Đang mở {0} cửa sổ Roblox"),
    ("Presets", "Preset"),
    ("Turn on Multi-Roblox", "Bật Multi-Roblox"),
    ("Roblox isn't installed on this PC.", "Máy này chưa cài Roblox."),
    ("Turn on Multi-Roblox before opening a separate Roblox sign-in window.", "Bật Multi-Roblox trước khi mở cửa sổ Roblox đăng nhập riêng."),
    ("Separate sign-in windows currently need Roblox from roblox.com, rather than the Microsoft Store edition.", "Cửa sổ đăng nhập riêng chỉ dùng được với Roblox tải từ roblox.com, chưa hỗ trợ bản Microsoft Store."),
    ("A separate Roblox sign-in window is opening. Keep Bloxkeep running; these windows don't save their sign-ins when closed.", "Đang mở cửa sổ Roblox đăng nhập riêng. Đừng tắt Bloxkeep. Các cửa sổ này không lưu đăng nhập khi đóng."),
    ("Couldn't open a separate Roblox sign-in window. Try again, or close Roblox and retry.", "Chưa mở được cửa sổ Roblox đăng nhập riêng. Thử lại, hoặc đóng Roblox rồi thử lại."),
    ("Close the separate Roblox sign-in windows before updating Bloxkeep.", "Đóng các cửa sổ Roblox đăng nhập riêng trước khi cập nhật Bloxkeep."),
    ("Open separate window", "Mở cửa sổ riêng"),
    ("Separate sign-in windows are experimental. All Roblox windows temporarily stop saving sign-ins and some settings. Your usual saved sign-in may expire. If Bloxkeep quits or crashes while a separate window stays open, that window may replace the saved sign-in. Close separate windows before quitting Bloxkeep. Long sessions have not been verified.", "Cửa sổ đăng nhập riêng đang thử nghiệm. Mọi cửa sổ Roblox tạm không lưu đăng nhập và một số cài đặt. Phiên đăng nhập thường dùng có thể hết hạn. Nếu Bloxkeep thoát hoặc bị lỗi khi cửa sổ riêng còn mở, cửa sổ đó có thể ghi đè đăng nhập đã lưu. Đóng cửa sổ riêng trước khi thoát Bloxkeep. Chưa kiểm tra khi chạy lâu."),
    ("Opening this account asks something first. Open it from Bloxkeep.", "Tài khoản này cần trả lời một câu hỏi trước khi mở. Mở trong Bloxkeep."),
    ("Roblox is open, so Multi-Roblox can't start yet. Close every Roblox window (and Roblox in the tray): it turns on by itself.", "Roblox đang mở nên Multi-Roblox chưa chạy được. Đóng hết cửa sổ Roblox (cả Roblox dưới khay), Multi-Roblox sẽ tự bật."),
    ("Bloxkeep has a vault on this PC: Multi-Roblox is turned on or off inside it.", "Máy này đã có dữ liệu Bloxkeep. Bật hoặc tắt Multi-Roblox trong Bloxkeep."),
    ("This preset asks something before it opens. Run it from Bloxkeep's Presets tab.", "Preset này cần trả lời một câu hỏi trước khi chạy. Chạy từ tab Preset trong Bloxkeep."),
    ("No launcher here can update Roblox by itself. Roblox updates the next time it opens.", "Máy này không có launcher nào tự cập nhật Roblox được. Roblox sẽ tự cập nhật ở lần mở tới."),
    ("{0} found no newer Roblox to install.", "{0} không thấy bản Roblox mới hơn để cài."),
    ("Some Roblox windows didn't close, so Roblox wasn't updated.", "Có cửa sổ Roblox chưa đóng nên chưa cập nhật được."),
    ("Roblox is updating. Try again in a moment.", "Roblox đang cập nhật. Thử lại sau giây lát."),
    ("Waiting for Roblox to finish updating…", "Đang chờ Roblox cập nhật xong…"),
    ("Roblox wants a bot check first…", "Roblox đòi xác minh bot trước…"),
    ("Solve {0}'s check in its Roblox window: Roblox shows it there, and the window goes on once it's solved.", "Hãy giải xác minh của {0} ngay trong cửa sổ Roblox: Roblox hiện nó ở đó, giải xong cửa sổ tự đi tiếp."),
    ("{0}: the bot check was closed unsolved, so Roblox wasn't opened.", "{0}: xác minh bot bị đóng khi chưa giải, nên Roblox chưa được mở."),
    ("Downloading Roblox {0}… {1}%", "Đang tải Roblox {0}… {1}%"),
    ("Roblox {0} couldn't be downloaded; windows open on the build Bloxkeep already has. It's tried again in 10 minutes.", "Không tải được Roblox {0}; cửa sổ sẽ mở bằng bản Bloxkeep đang có. Bloxkeep thử tải lại sau 10 phút."),
    ("Checking that the server lets {0} in…", "Đang xem server có cho {0} vào không…"),
    ("That server is full or has closed, so the accounts go to another one with room for them all.", "Server đó đã đầy hoặc đã đóng, các tài khoản sẽ vào server khác đủ chỗ cho tất cả."),
    ("That server is full or has closed, and no other server was found with room for all the accounts: Roblox picks one for each.", "Server đó đã đầy hoặc đã đóng, và không có server nào đủ chỗ cho tất cả tài khoản: Roblox sẽ tự chọn server cho từng tài khoản."),
    ("No server has room for {0} accounts right now, so Roblox picks one.", "Hiện không có server nào đủ chỗ cho {0} tài khoản, Roblox sẽ tự chọn server."),
    ("Couldn't load the server list, so Roblox picks a server.", "Không tải được danh sách server, Roblox sẽ tự chọn server."),
    ("Couldn't load the server list. Try again in a moment.", "Không tải được danh sách server. Thử lại sau."),
    ("Roblox refused to open the game for this account. Try again in a moment.", "Roblox không cho tài khoản này vào game. Thử lại sau giây lát."),
    ("Waiting {0}s before the next account…", "Chờ {0} giây rồi mở tài khoản tiếp theo…"),
    ("Waiting for Roblox to open {0}… (Roblox is updating to {1})", "Đang chờ Roblox mở {0}… (Roblox đang cập nhật lên {1})"),
    ("Waiting for Roblox to open {0}… (Roblox may be updating)", "Đang chờ Roblox mở {0}… (có thể Roblox đang cập nhật)"),
    ("Waiting for Roblox to open {0}… (Bloxkeep is downloading Roblox {1}, {2}%)", "Đang chờ Roblox mở {0}… (Bloxkeep đang tải Roblox {1}, {2}%)"),
    ("Waiting for Roblox to open {0}…", "Đang chờ Roblox mở {0}…"),
    ("{0} was kicked for being AFK: the PC was in use without a pause of two seconds, so anti-AFK couldn't step in.", "{0} bị kick vì AFK: bạn dùng máy liên tục, không nghỉ tay đủ 2 giây nên chống AFK không chen vào được."),
    ("{0} was kicked for being AFK: a full-screen app was in front, and anti-AFK doesn't interrupt one.", "{0} bị kick vì AFK: đang có ứng dụng toàn màn hình ở phía trước, chống AFK không chen ngang ứng dụng đó."),
    ("{0} was kicked for being AFK: the PC was locked, and anti-AFK can't reach Roblox then.", "{0} bị kick vì AFK: máy đang khóa nên chống AFK không điều khiển được Roblox."),
    ("{0} was kicked for being AFK: Windows didn't let Bloxkeep bring its window to the front.", "{0} bị kick vì AFK: Windows không cho Bloxkeep đưa cửa sổ Roblox lên trước."),
    ("{0} was kicked for being AFK: a macro kept the PC, so anti-AFK had to wait.", "{0} bị kick vì AFK: macro đang giữ máy nên chống AFK phải chờ."),
    ("{0} was kicked for being AFK.", "{0} bị kick vì AFK."),
    ("Wait until Bloxkeep finishes opening Roblox.", "Chờ Bloxkeep mở Roblox xong đã."),
    ("The old Roblox build can't be picked any more: two days went by.", "Hết 2 ngày rồi, không quay lại bản cũ được nữa."),
    ("Couldn't turn it off: {0}", "Không tắt được: {0}"),
    ("Couldn't turn it on: {0}", "Không bật được: {0}"),
    ("Sign in to Roblox", "Đăng nhập Roblox"),
    ("Sign in to each account in turn. Press Done when finished.", "Đăng nhập lần lượt từng tài khoản. Xong hết thì bấm Xong."),
    ("Sign in to the next account, or press Done.", "Đăng nhập tài khoản tiếp theo, hoặc bấm Xong."),
    ("{0} saved.", "Đã lưu {0}."),
    ("{0} was already here — its sign-in was updated.", "{0} đã có sẵn, chỉ cập nhật lại đăng nhập."),
    ("Waiting for Roblox to finish closing…", "Đang chờ Roblox đóng hẳn…"),
    ("Microsoft Edge WebView2 isn't installed. Install it, or add the account with a cookie.", "Máy chưa có Microsoft Edge WebView2. Cài WebView2, hoặc thêm tài khoản bằng cookie."),
    ("Couldn't open the sign-in browser: {0}", "Không mở được trình duyệt đăng nhập: {0}"),
    ("Opening the Roblox sign-in page…", "Đang mở trang đăng nhập Roblox…"),
    ("Opening roblox.com…", "Đang mở roblox.com…"),
    ("Couldn't open the Roblox website: {0}", "Không mở được trang Roblox: {0}"),
    ("Sign-out stopped", "Đã chặn đăng xuất"),
    ("Signing out here would also sign this account out of Bloxkeep, and you'd have to add it again. When you're done, just close this tab.", "Đăng xuất ở đây cũng sẽ đăng xuất tài khoản khỏi Bloxkeep và bạn phải thêm lại. Xem xong chỉ cần đóng tab này."),
    ("Close tab", "Đóng tab"),
    ("Keep browsing", "Xem tiếp"),
    ("The website can't be opened for Roblox VNG accounts yet.", "Chưa mở được trang web cho tài khoản Roblox VNG."),
    ("Share links are read with a Roblox account. Select one that isn't Roblox VNG.", "Link chia sẻ cần một tài khoản Roblox để đọc. Chọn một tài khoản không phải Roblox VNG."),
    ("Signed in.", "Đã đăng nhập."),
    ("Signed in as {0}.", "Đã đăng nhập: {0}."),
    ("Can't reach roblox.com. Check your internet connection, then press Retry.", "Không kết nối được roblox.com. Kiểm tra mạng rồi bấm Thử lại."),
    ("Microsoft Edge WebView2 isn't installed. Install it from Microsoft's website, then reopen Bloxkeep.", "Máy chưa có Microsoft Edge WebView2. Cài từ trang web của Microsoft rồi mở lại Bloxkeep."),
    ("Unexpected error: {0}", "Lỗi không xác định: {0}"),
    ("Couldn't restart the interface: {0}", "Không khởi động lại được giao diện: {0}"),
    ("Couldn't open the interface: {0}", "Không mở được giao diện: {0}"),
    ("Couldn't save your changes. Quit anyway and lose them?", "Không lưu được thay đổi. Vẫn thoát và bỏ thay đổi?"),
    ("Couldn't save your changes, so Bloxkeep stays unlocked. Try again in a moment.", "Không lưu được thay đổi nên Bloxkeep chưa khóa. Thử lại sau giây lát."),
    ("Couldn't save your changes, so the update waits. Try again in a moment.", "Không lưu được thay đổi nên chưa cập nhật được. Thử lại sau giây lát."),
    ("This data file was made by a newer Bloxkeep. Update Bloxkeep to open it.", "File dữ liệu này từ bản Bloxkeep mới hơn. Cập nhật Bloxkeep để mở."),
    ("{0} didn't rejoin: no Roblox window appeared.", "{0} chưa vào lại được: không thấy cửa sổ Roblox nào hiện lên."),
    ("{0} hasn't reopened yet: Roblox keeps closing as it starts. Bloxkeep keeps trying.", "{0} chưa mở lại được: Roblox cứ tự tắt khi khởi động. Bloxkeep vẫn tiếp tục thử."),
    ("{0}: Roblox closed before its window opened. Try again.", "{0}: Roblox tắt trước khi hiện cửa sổ. Thử lại."),
    ("{0}: Roblox closed again before its window opened. If it keeps happening, close all Roblox windows, then open them again.", "{0}: Roblox lại tắt trước khi hiện cửa sổ. Nếu cứ bị vậy, hãy đóng hết cửa sổ Roblox rồi mở lại."),
    ("Bloxkeep needs Microsoft Edge WebView2, which isn't installed. Install it now? (about 2 MB)", "Bloxkeep cần Microsoft Edge WebView2 nhưng máy chưa có. Cài ngay? (khoảng 2 MB)"),
    ("The downloaded WebView2 installer is not signed by Microsoft, so it was not run.", "Bộ cài WebView2 vừa tải không có chữ ký của Microsoft nên Bloxkeep không chạy."),
    ("Couldn't install WebView2: {0}", "Không cài được WebView2: {0}"),
    ("{0} account didn't open.", "{0} tài khoản không mở được."),
    ("{0} accounts didn't open.", "{0} tài khoản không mở được."),
    ("{0} account didn't open. {1}", "{0} tài khoản không mở được. {1}"),
    ("{0} accounts didn't open. {1}", "{0} tài khoản không mở được. {1}"),
    ("Couldn't open the backup folder: {0}", "Không mở được thư mục sao lưu: {0}"),
    ("Roblox updated to {0}.", "Roblox đã cập nhật lên {0}."),
    ("Roblox {0} is out and {1} isn't updated for it yet: new windows stay on {2}.", "Roblox {0} đã ra, {1} chưa cập nhật: cửa sổ mới vẫn mở bằng {2}."),
    ("Roblox {0} is out and {1} isn't updated for it yet.", "Roblox {0} đã ra, {1} chưa cập nhật."),
    ("{0} is updated for Roblox {1}: new windows move to the new build.", "{0} đã cập nhật cho Roblox {1}: cửa sổ mới chuyển sang bản mới."),
    ("{0} is updated for Roblox {1}.", "{0} đã cập nhật cho Roblox {1}."),
    ("The hold ended and {0} still isn't updated for Roblox {1}: new windows open on it anyway.", "Hết thời gian giữ, {0} vẫn chưa cập nhật cho Roblox {1}: cửa sổ mới vẫn mở bằng bản mới."),
    ("Roblox closed {0} window(s) when another one opened — Roblox may have blocked running several windows. Multi-Roblox may need an update.", "Roblox tự đóng {0} cửa sổ khi có cửa sổ khác mở. Có thể Roblox đã chặn mở nhiều cửa sổ, cần cập nhật Multi-Roblox."),
    ("This file is not a Bloxkeep backup.", "File này không phải bản sao lưu của Bloxkeep."),
    ("If this backup won't open, the vault it replaced is kept as {0}: restore that file to get it back.", "Nếu bản sao lưu này không mở được, vault cũ vẫn được giữ ở {0}: khôi phục file đó để lấy lại."),
    ("Choose a backup folder first.", "Chọn thư mục sao lưu trước."),
    ("Couldn't back up: {0}", "Không sao lưu được: {0}"),
    ("Choose a folder on this PC or a synced drive.", "Chọn thư mục trên máy này hoặc trên ổ đồng bộ."),
    ("Pick a folder outside Bloxkeep's own data folder.", "Chọn thư mục nằm ngoài thư mục dữ liệu của Bloxkeep."),
    ("Choose a folder for backups", "Chọn thư mục sao lưu"),
    ("Choose a Bloxkeep backup", "Chọn bản sao lưu Bloxkeep"),
    ("Bloxkeep backups", "Bản sao lưu Bloxkeep"),
    ("Couldn't restore: {0}", "Không khôi phục được: {0}"),
    ("That vault is no longer on this PC.", "Vault này không còn trên máy."),
    ("Give the vault a name.", "Đặt tên cho vault."),
    ("Choose a picture for this vault", "Chọn ảnh cho vault này"),
    ("Switch to another vault first.", "Chuyển sang vault khác trước."),
    ("Couldn't remove the vault: {0}", "Không gỡ được vault: {0}"),
    ("Backup restored. Unlock it with the master password it was saved with.", "Đã khôi phục bản sao lưu. Mở khóa bằng mật khẩu chủ đã dùng khi sao lưu."),
    ("This account has no Roblox window open.", "Tài khoản này chưa mở cửa sổ Roblox nào."),
    ("Enter the start time as HH:mm.", "Nhập giờ bắt đầu dạng HH:mm."),
    ("Pick the date to run on.", "Chọn ngày chạy."),
    ("That date and time have already passed.", "Ngày giờ đó đã qua rồi."),
    ("Pick at least one weekday, or a date.", "Chọn ít nhất một ngày trong tuần, hoặc một ngày cụ thể."),
    ("Enter how many hours to play (up to {0}).", "Nhập số giờ chơi (tối đa {0})."),
    ("Enter the stop time as HH:mm.", "Nhập giờ dừng dạng HH:mm."),
    ("{0} didn't run at {1}: Bloxkeep was locked.", "{0} không chạy lúc {1}: Bloxkeep đang khóa."),
    ("{0} didn't run at {1}: the PC was asleep or busy.", "{0} không chạy lúc {1}: máy đang ngủ hoặc bận."),
    ("(deleted)", "(đã xóa)"),
    ("Scheduled preset {0} didn't run: {1}", "Preset hẹn giờ {0} không chạy: {1}"),
    ("Scheduled preset {0} started: {1} account opened.", "Preset hẹn giờ {0} đã chạy, mở {1} tài khoản."),
    ("Scheduled preset {0} started: {1} accounts opened.", "Preset hẹn giờ {0} đã chạy, mở {1} tài khoản."),
    ("Scheduled preset {0}: its accounts were already open.", "Preset hẹn giờ {0}: các tài khoản đã mở sẵn."),
    ("Scheduled preset {0}: {1} account didn't open. {2}", "Preset hẹn giờ {0}: {1} tài khoản không mở được. {2}"),
    ("Scheduled preset {0}: {1} accounts didn't open. {2}", "Preset hẹn giờ {0}: {1} tài khoản không mở được. {2}"),
    ("Scheduled preset {0} finished: closing {1} account.", "Preset hẹn giờ {0} đã hết giờ, đang đóng {1} tài khoản."),
    ("Scheduled preset {0} finished: closing {1} accounts.", "Preset hẹn giờ {0} đã hết giờ, đang đóng {1} tài khoản."),
    // Discord (AppController.Discord.cs)
    ("Enter the time as HH:mm.", "Nhập giờ dạng HH:mm."),
    ("Discord doesn't allow that name (up to 80 characters, without \"discord\" or \"clyde\").", "Discord không cho đặt tên này (tối đa 80 ký tự, không chứa \"discord\" hay \"clyde\")."),
    ("The picture link must start with https://.", "Link ảnh phải bắt đầu bằng https://."),
    ("Unknown language.", "Ngôn ngữ không hợp lệ."),
    ("Unknown message style.", "Kiểu tin nhắn không hợp lệ."),
    ("Pick at least one thing for the summary.", "Chọn ít nhất một mục để tổng kết."),
    ("Unknown period.", "Khoảng thời gian không hợp lệ."),
    ("Unknown weekday.", "Ngày trong tuần không hợp lệ."),
    ("Update the status message every 2 to 60 minutes.", "Tin trạng thái chỉ cập nhật được mỗi 2 đến 60 phút."),
    ("A role ID is 17 to 20 digits. Copy it with Developer Mode on: right-click the role › Copy Role ID.", "ID vai trò gồm 17 đến 20 chữ số. Bật Chế độ nhà phát triển rồi bấm chuột phải vào vai trò › Sao chép ID vai trò."),
    ("A user ID is 17 to 20 digits. Copy it with Developer Mode on: right-click the person › Copy User ID.", "ID người dùng gồm 17 đến 20 chữ số. Bật Chế độ nhà phát triển rồi bấm chuột phải vào người đó › Sao chép ID người dùng."),
    ("Paste a webhook link first.", "Dán link webhook trước."),
    ("That isn't a Discord webhook link. It looks like https://discord.com/api/webhooks/… (Channel settings › Integrations › Webhooks › Copy Webhook URL).", "Đây không phải link webhook Discord. Link đúng có dạng https://discord.com/api/webhooks/… (Cài đặt kênh › Tích hợp › Webhook › Sao chép URL webhook)."),
    ("Discord says the webhook no longer exists, so Bloxkeep stopped sending to it. Paste a new link in Settings › Discord.", "Discord báo webhook không còn nữa nên Bloxkeep đã ngừng gửi. Dán link mới ở Cài đặt › Discord."),
    ("Discord says this webhook doesn't exist: it was deleted, or the link is wrong. Paste a new link.", "Discord không tìm thấy webhook này (đã bị xóa hoặc sai link). Dán link mới."),
    ("Discord asks to wait {0} s before the next message.", "Discord yêu cầu chờ {0} giây trước khi gửi tin tiếp."),
    ("Couldn't reach Discord: {0}", "Không kết nối được với Discord: {0}"),
    ("Couldn't reach Discord. Check your internet connection.", "Không kết nối được với Discord. Kiểm tra lại mạng."),
    ("Discord refused the message: {0}", "Discord từ chối tin nhắn: {0}"),
    ("Discord refused a message: {0}", "Discord từ chối một tin nhắn: {0}"),
    ("Account dropped", "Tài khoản bị văng"),
    ("Scheduled preset", "Preset hẹn giờ"),
    ("Sign-in needs renewing", "Cần đăng nhập lại"),
    ("Low RAM", "Sắp hết RAM"),
    ("Launch problem", "Lỗi mở game"),
    ("{0} min", "{0} phút"),
    ("{0} h {1} min", "{0} giờ {1} phút"),
    ("Don't ask again", "Không hỏi lại"),
    ("Unknown question.", "Câu hỏi không hợp lệ."),
    ("Unknown window action.", "Thao tác cửa sổ không hợp lệ."),
    ("account played", "tài khoản đã chơi"),
    ("accounts played", "tài khoản đã chơi"),
    ("preset", "Preset"),
    ("presets", "Preset"),
    ("about {0} each", "khoảng {0} mỗi lượt"),
    ("Roblox codes", "Mã lỗi Roblox"),
    ("Longest stay", "Lượt chơi lâu nhất"),
    ("Most at once", "Nhiều nhất cùng lúc"),
    ("window", "cửa sổ"),
    ("windows", "cửa sổ"),
    ("Accounts", "Tài khoản"),
    ("No game stats yet: turn on Track this game in Bloxkeep's Game stats first.", "Chưa có chỉ số game: bật Theo dõi game này trong Chỉ số game của Bloxkeep trước."),
    ("No game in Game stats is called {0}.", "Không có game nào tên {0} trong Chỉ số game."),
    ("Playing now: **{0}** of {1} accounts", "Đang chơi: **{0}** trên {1} tài khoản"),
    ("Game stats from **{0}**, updated {1}", "Chỉ số game từ **{0}**, cập nhật {1}"),
    ("Playing now", "Đang chơi"),
    ("Last numbers {0}", "Số liệu cuối {0}"),
    ("Also tracked: {0}", "Cũng đang theo dõi: {0}"),
    ("No account is playing now. Last numbers {0}.", "Không tài khoản nào đang chơi. Số liệu cuối {0}."),
    ("{0} this session", "{0} trong lượt này"),
    ("Other account", "Tài khoản khác"),
    ("played", "đã chơi"),
    ("{0} account", "{0} tài khoản"),
    ("{0} accounts", "{0} tài khoản"),
    ("Activity by hour", "Hoạt động theo giờ"),
    ("Activity by day", "Hoạt động theo ngày"),
    ("By account", "Theo tài khoản"),
    ("{0} stay", "{0} lượt"),
    ("{0} stays", "{0} lượt"),
    ("{0} drop", "văng {0} lần"),
    ("{0} drops", "văng {0} lần"),
    ("+{0} more accounts", "+{0} tài khoản khác"),
    ("Other games", "Game khác"),
    ("Roblox home", "Màn hình chính Roblox"),
    ("Scheduled at {0}", "Hẹn giờ lúc {0}"),
    ("Run by hand", "Chạy bằng tay"),
    ("Not from a preset", "Không qua Preset"),
    ("Opened by hand, or before Bloxkeep 1.0.5 noted presets.", "Mở bằng tay, hoặc từ trước khi Bloxkeep 1.0.5 ghi lại Preset."),
    ("Nothing the period before", "Kỳ trước không chơi"),
    ("Same as before", "Bằng kỳ trước"),
    ("{0} more than before", "nhiều hơn kỳ trước {0}"),
    ("{0} less than before", "ít hơn kỳ trước {0}"),
    ("Roblox went back to version {0}.", "Roblox đã quay về bản {0}."),
    ("Bloxkeep can post to this channel. This preset's messages will come here.", "Bloxkeep gửi được tin vào kênh này. Tin của Preset này sẽ gửi về đây."),
    ("Discord says the webhook of preset {0} no longer exists, so it was removed. Its messages go to the channel in Settings again.", "Discord báo webhook của Preset {0} không còn nữa nên Bloxkeep đã gỡ. Tin của Preset này sẽ về lại kênh trong Cài đặt."),
    ("Play time", "Thời gian chơi"),
    ("Sessions", "Số lượt chơi"),
    ("Disconnects", "Lần văng"),
    ("Deleted account", "Tài khoản đã xóa"),
    // Hide account names, bans, authenticator keys
    ("Account {0}", "Tài khoản {0}"),
    ("{0} is banned on Roblox.", "{0} đã bị Roblox ban."),
    ("{0} account is banned on Roblox: {1}", "{0} tài khoản đã bị Roblox ban: {1}"),
    ("{0} accounts are banned on Roblox: {1}", "{0} tài khoản đã bị Roblox ban: {1}"),
    ("{0} is banned on Roblox, so it wasn't opened. If the ban is over, Check sign-in clears this.", "{0} đã bị Roblox ban nên Bloxkeep không mở. Khi hết ban, bấm Kiểm tra đăng nhập để bỏ đánh dấu."),
    ("Account banned", "Tài khoản bị ban"),
    ("This account has no authenticator key.", "Tài khoản này chưa lưu khóa xác thực."),
    ("The key can't contain \"{0}\": it only has the letters A–Z and the digits 2–7. Check it for a typo.", "Khóa không thể có ký tự \"{0}\", chỉ gồm chữ A–Z và số 2–7. Xem lại có gõ nhầm không."),
    ("The key is too short. Check that you copied all of it.", "Khóa quá ngắn. Kiểm tra xem đã chép đủ chưa."),
    ("The key looks cut off or has an extra character. Check that you copied all of it.", "Khóa có vẻ thiếu hoặc thừa một ký tự. Kiểm tra xem đã chép đủ chưa."),
    ("This link makes counter-based codes. Bloxkeep only makes time-based codes, the kind Roblox uses.", "Link này dùng mã theo bộ đếm. Bloxkeep chỉ tạo mã theo thời gian, loại mà Roblox dùng."),
    ("The link has no key in it.", "Link này không có khóa."),
    ("Bloxkeep can't make codes with this setting from the link: {0}.", "Bloxkeep không hỗ trợ thiết lập này trong link: {0}."),
    ("That isn't an authenticator key. Paste the key (letters A–Z and digits 2–7) or the otpauth:// link.", "Đây không phải khóa xác thực. Dán khóa (chữ A–Z và số 2–7) hoặc link otpauth://."),
    ("Top games", "Game chơi nhiều nhất"),
    ("Nothing played in this period.", "Chưa chơi gì trong khoảng thời gian này."),
    // Statistics › Activity (AppController.Activity.cs)
    ("Opened Roblox to play {0}.", "Đã mở Roblox để chơi {0}."),
    ("Opened Roblox on its home screen.", "Đã mở Roblox ở màn hình chính."),
    ("Auto-rejoin opened Roblox again to play {0}.", "Tự vào lại: đã mở lại Roblox để chơi {0}."),
    ("Auto-rejoin opened Roblox again.", "Tự vào lại: đã mở lại Roblox."),
    ("Closed for its preset's planned restart.", "Đã đóng để mở lại theo lịch của Preset."),
    ("Opened again, to play {0}.", "Đã mở lại để chơi {0}."),
    ("Opened again.", "Đã mở lại."),
    ("Joined {0}.", "Đã vào {0}."),
    ("Left {0}.", "Đã rời {0}."),
    ("Disconnected from {0}: {1}.", "Bị văng khỏi {0}: {1}."),
    ("Disconnected from {0}.", "Bị văng khỏi {0}."),
    ("Signed out in the Roblox window.", "Đã đăng xuất trong cửa sổ Roblox."),
    ("Roblox window closed.", "Đã đóng cửa sổ Roblox."),
    ("Roblox ran out of memory and crashed.", "Roblox hết bộ nhớ và bị crash."),
    ("The Roblox window closed; Bloxkeep didn't close it.", "Cửa sổ Roblox đã đóng, không phải do Bloxkeep đóng."),
    ("Closed from Bloxkeep.", "Đã đóng từ Bloxkeep."),
    ("Closed by its schedule.", "Đã đóng theo hẹn giờ."),
    ("Closed to open the game or server you picked.", "Đã đóng để mở game hoặc server bạn chọn."),
    ("Closed to update Roblox.", "Đã đóng để cập nhật Roblox."),
    ("Closed to free the RAM it held, then opened again.", "Đã đóng để lấy lại RAM, rồi mở lại."),
    ("Roblox had stopped responding, so Bloxkeep restarts it.", "Roblox bị treo nên Bloxkeep khởi động lại."),
    ("Closed to switch server.", "Đã đóng để đổi server."),
    ("Closed to rejoin the game.", "Đã đóng để vào lại game."),
    ("Closed to go back in after Roblox's human check.", "Đã đóng để vào lại sau khi qua bước xác minh của Roblox."),
    ("Closed by a macro, to rejoin.", "Macro đã đóng để vào lại game."),
    ("Closed after the account left its game.", "Đã đóng sau khi tài khoản rời game."),
    ("Closed: Roblox had signed it in as another account.", "Đã đóng vì Roblox đăng nhập nhầm tài khoản khác."),
    ("Roblox closed this window when another one opened.", "Roblox tự đóng cửa sổ này khi có cửa sổ khác mở."),
    ("kicked for being idle", "bị kick vì AFK"),
    ("kicked by the game", "bị game kick"),
    ("signed in on another device", "đăng nhập ở thiết bị khác"),
    ("no access to the private server any more", "không còn quyền vào server riêng"),
    ("Roblox needs an update", "Roblox cần cập nhật"),
    ("already in another game", "đang ở trong game khác"),
    ("{0} isn't rejoined ({1}): Roblox doesn't allow reconnecting after this.", "{0} sẽ không vào lại ({1}): Roblox không cho kết nối lại sau lỗi này."),
    ("{0} isn't rejoined: it was disconnected, and Auto-rejoin is off.", "{0} không vào lại game: bị văng mạng, mà Tự vào lại đang tắt."),
    ("{0} account was disconnected and isn't rejoined, as Auto-rejoin is off: {1}", "{0} tài khoản bị văng và không vào lại vì Tự vào lại đang tắt: {1}"),
    ("{0} accounts were disconnected and aren't rejoined, as Auto-rejoin is off: {1}", "{0} tài khoản bị văng và không vào lại vì Tự vào lại đang tắt: {1}"),
    ("{0}'s Roblox window is now signed in as {1}.", "Cửa sổ Roblox của {0} giờ đang đăng nhập {1}."),
    ("{0}'s Roblox window is now signed in as an account that isn't in Bloxkeep.", "Cửa sổ Roblox của {0} giờ đang đăng nhập một tài khoản chưa có trong Bloxkeep."),
    ("Disconnected, not rejoining", "Bị văng, không vào lại"),
    ("Asking Roblox whether the accounts can play this game…", "Đang hỏi Roblox xem tài khoản có vào được game này không…"),
    ("{0} can't play this game: {1}.", "{0} không vào được game này: {1}."),
    ("Roblox doesn't take this account's sign-in", "Roblox không nhận đăng nhập của tài khoản này"),
    ("the game is under review by Roblox", "game đang chờ Roblox duyệt"),
    ("the game isn't set up to be played", "game chưa sẵn sàng để chơi"),
    ("the game is private", "game đang ở chế độ riêng tư"),
    ("only the creator's friends can play it", "chỉ bạn bè của người tạo game mới chơi được"),
    ("only the group's members can play it", "chỉ thành viên nhóm mới chơi được"),
    ("it can't be played on this device", "không chơi được trên thiết bị này"),
    ("the game has to be bought first", "phải mua game trước"),
    ("This game isn't for sale now.", "Game này hiện không bán."),
    ("The game's price has changed. Look at it again before buying.", "Giá game đã đổi. Xem lại giá trước khi mua."),
    ("Not enough Robux.", "Không đủ Robux."),
    ("This account owns the game already.", "Tài khoản này đã có game rồi."),
    ("Roblox asks for a check before this purchase. Buy it on the game's roblox.com page.", "Roblox muốn xác minh trước khi mua. Hãy mua trên trang game ở roblox.com."),
    ("Roblox didn't sell it (HTTP {0}).", "Roblox không bán (HTTP {0})."),
    ("Roblox has restricted this account", "tài khoản đang bị Roblox hạn chế"),
    ("the game is temporarily unavailable", "game tạm thời không chơi được"),
    ("it isn't available in this region", "game không có ở khu vực này"),
    ("parental controls block it", "bị chế độ phụ huynh chặn"),
    ("it needs an age check", "cần xác minh tuổi"),
    ("the game has no age rating yet", "game chưa có xếp hạng độ tuổi"),
    ("it needs a trusted friend", "cần có bạn bè tin cậy"),
    ("it needs Roblox Plus", "cần gói Roblox Plus"),
    ("only the game's editors or testers can play it", "chỉ người chỉnh sửa hoặc thử nghiệm game mới chơi được"),
    ("Roblox says no (status {0})", "Roblox từ chối (trạng thái {0})"),
    ("connection lost", "rớt mạng"),
    ("couldn't join the server", "không vào được server"),
    ("server shut down", "server đã tắt"),
    ("Roblox code {0}", "mã lỗi Roblox {0}"),
    ("connection error", "lỗi kết nối"),
    ("connection blocked by Roblox", "bị Roblox chặn kết nối"),
    ("invalid teleport", "dịch chuyển không hợp lệ"),
    ("kicked for unexpected client behaviour", "bị kick vì client bất thường"),
    ("Roblox client failure", "client Roblox gặp lỗi"),
    ("Team Create access lost", "mất quyền Team Create"),
    ("server was shutting down", "server đang tắt"),
    ("server shut down by the developer", "nhà phát triển tắt server"),
    ("server shut down by Roblox for maintenance", "Roblox tắt server để bảo trì"),
    ("left the game", "tự rời game"),
    ("server closed by Roblox moderation", "Roblox đóng server vì vi phạm"),
    ("removed from the game", "bị gỡ khỏi game"),
    ("device memory is low", "máy sắp hết bộ nhớ"),
    ("security check failed", "lỗi kiểm tra bảo mật"),
    ("server replaced by a new one", "server được thay bằng server mới"),
    ("server was empty", "server trống"),
    ("connection frozen", "kết nối bị treo"),
    ("this device isn't allowed", "thiết bị không được phép"),
    ("device check timed out", "kiểm tra thiết bị quá giờ"),
    ("screen time limit reached", "hết giờ dùng máy"),
    ("disconnected by the server", "server ngắt kết nối"),
    ("couldn't join the game", "không vào được game"),
    ("the place is restricted", "địa điểm bị hạn chế"),
    ("server not found", "không tìm thấy server"),
    ("server closed", "server đã đóng"),
    ("game is full", "game đã đầy"),
    ("the player you joined has left", "người bạn theo đã rời game"),
    ("no access to the game any more", "không còn quyền vào game"),
    ("no permission to join", "không có quyền vào game"),
    ("server busy", "server đang bận"),
    ("game unavailable right now", "game tạm không vào được"),
    ("party too large", "tổ đội quá đông"),
    ("HTTP error from Roblox", "lỗi HTTP từ Roblox"),
    ("privacy settings block this server", "cài đặt riêng tư chặn server này"),
    ("the private server's owner isn't in it", "chủ server riêng không có mặt"),
    ("age check required", "cần xác minh tuổi"),
    ("a parent's approval is required", "cần phụ huynh cho phép"),
    ("locked by age", "bị khóa theo độ tuổi"),
    ("banned by the game", "bị game ban"),
    ("join refused by the game", "game từ chối cho vào"),
    ("Roblox is having technical trouble", "Roblox đang gặp sự cố"),
    ("teleport failed", "dịch chuyển thất bại"),
    ("teleport failed: place not found", "dịch chuyển thất bại: không tìm thấy địa điểm"),
    ("teleport failed: server no longer available", "dịch chuyển thất bại: server không còn"),
    ("teleport failed: server full", "dịch chuyển thất bại: server đầy"),
    ("teleport failed: place is restricted", "dịch chuyển thất bại: địa điểm bị hạn chế"),
    ("teleport failed: too many requests", "dịch chuyển thất bại: quá nhiều yêu cầu"),
    ("teleport failed: already teleporting", "dịch chuyển thất bại: đang dịch chuyển"),
    ("connection error, Roblox code {0}", "lỗi kết nối, mã Roblox {0}"),
    ("Bloxkeep {0} is ready to install: it installs when Bloxkeep restarts.", "Bloxkeep {0} đã tải xong, sẽ cài khi khởi động lại Bloxkeep."),
    ("There is nothing to export.", "Không có gì để xuất."),
    ("Export the activity log", "Xuất nhật ký hoạt động"),
    ("CSV file", "File CSV"),
    ("Couldn't save the file: {0}", "Không lưu được file: {0}"),
    ("Time", "Thời gian"),
    ("Account", "Tài khoản"),
    ("Kind", "Loại"),
    ("Event", "Sự kiện"),
    ("Game", "Game"),
    ("Games", "Vào/ra game"),
    ("Schedules", "Hẹn giờ"),
    ("Sign-in", "Đăng nhập"),
    ("Updates", "Cập nhật"),
    ("Disconnects and problems", "Văng và lỗi"),
    // Join a player (AppController.JoinPlayer.cs)
    ("Type the player's Roblox username or user ID.", "Nhập tên đăng nhập hoặc ID Roblox của người chơi."),
    ("A Roblox username is 3 to 20 letters, digits or _ (the username, not the display name). A user ID or a profile link works too.", "Tên đăng nhập Roblox gồm 3 đến 20 chữ cái, chữ số hoặc dấu _ (không phải tên hiển thị). Cũng dùng được ID người dùng hoặc link trang cá nhân."),
    ("None of the selected accounts is signed in, so Bloxkeep can't ask Roblox where this player is. Sign them in again first.", "Không tài khoản nào đã chọn còn đăng nhập nên Bloxkeep không hỏi được Roblox người chơi này đang ở đâu. Đăng nhập lại các tài khoản đó trước."),
    ("Roblox didn't accept the selected accounts' sign-in. Check their sign-in, then try again.", "Roblox không nhận đăng nhập của các tài khoản đã chọn. Kiểm tra đăng nhập rồi thử lại."),
    ("Roblox didn't say where this player is. Try again in a moment.", "Roblox không cho biết người chơi này đang ở đâu. Thử lại sau ít phút."),
    ("That server can't be joined. Look the player up again.", "Không vào được server đó. Tìm lại người chơi rồi thử lại."),
    // Following a player on rejoin (AppController.JoinPlayer.cs, Presets)
    ("{0} waits to join {1}: none of your accounts is signed in, so Bloxkeep can't ask Roblox where {1} is. Bloxkeep looks again every minute.", "{0} đang chờ vào cùng {1}: không tài khoản nào còn đăng nhập nên Bloxkeep không hỏi được Roblox {1} đang ở đâu. Bloxkeep sẽ tìm lại mỗi phút."),
    ("{0} waits to join {1}: {1} is in a game, but Roblox doesn't show which server to your accounts (their privacy settings). Bloxkeep looks again every minute.", "{0} đang chờ vào cùng {1}: {1} đang chơi nhưng Roblox không cho tài khoản của bạn biết server nào (do cài đặt riêng tư của họ). Bloxkeep sẽ tìm lại mỗi phút."),
    ("{0} waits to join {1}: {1} is in Roblox Studio, not in a game. Bloxkeep looks again every minute.", "{0} đang chờ vào cùng {1}: {1} đang ở Roblox Studio, chưa vào game. Bloxkeep sẽ tìm lại mỗi phút."),
    ("{0} waits to join {1}: {1} is in a game, but Roblox doesn't show which server to your accounts (their privacy settings). Bloxkeep looks again as soon as Roblox says {1} moved.", "{0} đang chờ vào cùng {1}: {1} đang chơi nhưng Roblox không cho tài khoản của bạn biết server nào (do cài đặt riêng tư của họ). Bloxkeep sẽ tìm lại ngay khi Roblox báo {1} đổi chỗ."),
    ("{0} waits to join {1}: {1} is in Roblox Studio, not in a game. Bloxkeep looks again as soon as Roblox says {1} moved.", "{0} đang chờ vào cùng {1}: {1} đang ở Roblox Studio, chưa vào game. Bloxkeep sẽ tìm lại ngay khi Roblox báo {1} đổi chỗ."),
    ("{0} waits to join {1}: {1} is on the Roblox website, not in a game. Bloxkeep looks again as soon as Roblox says {1} moved.", "{0} đang chờ vào cùng {1}: {1} đang ở trang web Roblox, chưa vào game. Bloxkeep sẽ tìm lại ngay khi Roblox báo {1} đổi chỗ."),
    ("{0} waits to join {1}: {1} is offline, or hides being online. Bloxkeep looks again as soon as Roblox says {1} moved.", "{0} đang chờ vào cùng {1}: {1} đang offline hoặc ẩn trạng thái online. Bloxkeep sẽ tìm lại ngay khi Roblox báo {1} đổi chỗ."),
    ("{0} waits to join {1}: {1} is on the Roblox website, not in a game. Bloxkeep looks again every minute.", "{0} đang chờ vào cùng {1}: {1} đang ở trang web Roblox, chưa vào game. Bloxkeep sẽ tìm lại mỗi phút."),
    ("{0} waits to join {1}: {1} is offline, or hides being online. Bloxkeep looks again every minute.", "{0} đang chờ vào cùng {1}: {1} đang offline hoặc ẩn trạng thái online. Bloxkeep sẽ tìm lại mỗi phút."),
    ("{0} waits to join {1}: the game {1} is in has banned this account. Bloxkeep looks again every minute.", "{0} đang chờ vào cùng {1}: game mà {1} đang chơi đã cấm tài khoản này. Bloxkeep sẽ tìm lại mỗi phút."),
    ("{0} waits to join {1}: {1}'s server is full. Bloxkeep looks again every minute.", "{0} đang chờ vào cùng {1}: server của {1} đã đầy. Bloxkeep sẽ tìm lại mỗi phút."),
    ("{0} waits to join {1}: {1}'s server has just ended. Bloxkeep looks again every minute.", "{0} đang chờ vào cùng {1}: server của {1} vừa tắt. Bloxkeep sẽ tìm lại mỗi phút."),
    ("{0} waits to join {1}: Roblox won't let this account into the game {1} is in. Bloxkeep looks again every minute.", "{0} đang chờ vào cùng {1}: Roblox không cho tài khoản này vào game mà {1} đang chơi. Bloxkeep sẽ tìm lại mỗi phút."),
    ("{0} found {1} again — rejoining their server…", "{0} đã thấy lại {1}, đang vào lại server của họ…"),
    ("Waiting to join a player", "Đang chờ vào cùng người chơi"),
    ("Roblox has no player called {0}.", "Roblox không có người chơi nào tên {0}."),
    ("This preset joins a player who isn't saved with it. Edit the preset and type the player's name again.", "Preset này vào cùng người chơi nhưng chưa lưu tên người đó. Sửa Preset và nhập lại tên người chơi."),
    ("Looking for {0}…", "Đang tìm {0}…"),
    ("{0} is in a game, but Roblox doesn't show which server to your accounts (their privacy settings), so this preset can't join them.", "{0} đang chơi nhưng Roblox không cho tài khoản của bạn biết server nào (do cài đặt riêng tư của họ) nên Preset này không vào cùng được."),
    ("{0} is in Roblox Studio, not in a game, so this preset can't join them yet.", "{0} đang ở Roblox Studio, chưa vào game nên Preset này chưa vào cùng được."),
    ("{0} is on the Roblox website, not in a game, so this preset can't join them yet.", "{0} đang ở trang web Roblox, chưa vào game nên Preset này chưa vào cùng được."),
    ("{0} is offline, or hides being online, so this preset can't join them yet.", "{0} đang offline hoặc ẩn trạng thái online nên Preset này chưa vào cùng được."),
    ("In game", "Đang chơi"),
    ("Joining", "Đang vào game"),
    ("In the menu", "Ở màn hình chính"),
    ("and {0} more", "và {0} tài khoản nữa"),
    // Discord's alerts, status board, summary and test message (AppController.Discord*.cs, docs/discord-style.md)
    ("Bloxkeep · Alerts", "Bloxkeep · Thông báo"),
    ("{0} alerts", "{0} thông báo"),
    ("Disconnected, rejoining", "Bị văng, đang vào lại"),
    ("Crashed for want of memory, rejoining", "Văng do hết RAM, đang vào lại"),
    ("Waiting for memory to rejoin", "Chờ đủ RAM để vào lại"),
    ("Lost connection, restarting Roblox", "Rớt mạng, đang mở lại Roblox"),
    ("Disconnected, reason unknown", "Bị văng, chưa rõ lý do"),
    ("Closed by Bloxkeep to rejoin", "Bloxkeep đóng để vào lại"),
    ("Held by Roblox's human check", "Bị Roblox giữ ở bước xác minh"),
    ("Disconnected · code {0}", "Bị văng · mã {0}"),
    ("Teleporting", "Đang dịch chuyển"),
    ("Waiting for a server", "Đang chờ server"),
    ("Server full, waiting", "Server đầy, đang chờ"),
    ("Server full · #{0} in line", "Server đầy · xếp hàng thứ {0}"),
    ("Didn't get into the game", "Không vào được game"),
    ("Kicked by the game, rejoining", "Bị game kick, đang vào lại"),
    ("Server shut down, joining another", "Server đã tắt, đang vào server khác"),
    ("Couldn't get into the server, joining another", "Không vào được server, đang vào server khác"),
    ("{0} hit Roblox's human check in the game: solve it in the Roblox window. If Roblox drops it, Bloxkeep rejoins once Roblox lets it in.", "{0} gặp xác minh con người của Roblox trong game: hãy xác minh trong cửa sổ Roblox. Nếu Roblox ngắt kết nối, Bloxkeep sẽ vào lại khi Roblox cho phép."),
    ("{0} hit Roblox's human check: solve it in the Roblox window (or on Roblox's site or app). Bloxkeep rejoins by itself once Roblox lets it in.", "{0} gặp xác minh con người của Roblox: hãy xác minh trong cửa sổ Roblox (hoặc trên web hay app Roblox). Bloxkeep tự vào lại khi Roblox cho phép."),
    ("{0} is still held by Roblox's human check, so Bloxkeep stopped waiting. Solve it, then open the account again.", "{0} vẫn bị Roblox đòi xác minh con người, nên Bloxkeep thôi chờ. Hãy xác minh xong rồi mở lại tài khoản."),
    ("{0} passed Roblox's human check, rejoining…", "{0} đã qua xác minh của Roblox, đang vào lại…"),
    ("{0} couldn't get into that server, joining another: {1}", "{0} không vào được server đó, đang vào server khác: {1}"),
    ("the server has closed", "server đã đóng"),
    ("the server is full", "server đã đầy"),
    ("its teleport never reached a server", "dịch chuyển không tới được server nào"),
    ("no server took it within {0} s", "không server nào nhận trong {0} giây"),
    ("Roblox's human check: solve it to go on", "Roblox đòi xác minh con người: xác minh để tiếp tục"),
    ("Solve it in the Roblox window, or on Roblox's site or app. Bloxkeep rejoins by itself once Roblox lets the account in.", "Xác minh trong cửa sổ Roblox, hoặc trên web hay app Roblox. Bloxkeep tự vào lại khi Roblox cho tài khoản vào."),
    ("Human check passed, rejoining", "Đã qua xác minh, đang vào lại"),
    ("Still held by Roblox's human check", "Vẫn bị Roblox đòi xác minh"),
    ("Bloxkeep stopped waiting. Solve the check, then open the account again.", "Bloxkeep đã thôi chờ. Xác minh xong rồi mở lại tài khoản."),
    ("Waiting for manual Roblox verification", "Đang chờ xác minh Roblox thủ công"),
    ("Couldn't get into the game, trying again", "Không vào được game, đang thử lại"),
    ("Roblox won't let it in, not trying again", "Roblox không cho vào, không thử lại"),
    ("{0} (Error Code: {1})", "{0} (Mã lỗi: {1})"),
    ("Roblox wants a bot check, not trying again", "Roblox đòi xác minh không phải bot, không thử lại"),
    ("{0} isn't held by a bot check right now.", "{0} hiện không bị đòi xác minh bot."),
    ("Roblox no longer asks {0} for a check. Opening its window again…", "Roblox không còn đòi {0} xác minh. Đang mở lại cửa sổ…"),
    ("Roblox asked {0} for a kind of check Bloxkeep can't show yet ({1}). It was noted, to be added.", "Roblox đòi {0} một kiểu xác minh Bloxkeep chưa hỗ trợ ({1}). Bloxkeep đã ghi lại để bổ sung."),
    ("The check was solved, but Roblox still won't let {0} join.", "Đã xác minh xong nhưng Roblox vẫn chưa cho {0} vào game."),
    ("Check passed. Opening {0}'s window again…", "Đã xác minh. Đang mở lại cửa sổ của {0}…"),
    ("{0}: Roblox asked for a bot check (proof of work); Bloxkeep worked it out by itself.", "{0}: Roblox đòi xác minh bot (proof of work), Bloxkeep đã tự giải."),
    ("{0}: Roblox asked for a bot check (press and hold). It's waiting for you in Bloxkeep.", "{0}: Roblox đòi xác minh bot (bấm giữ), đang chờ bạn giải trong Bloxkeep."),
    ("{0}: Roblox asked for a bot check (Arkose puzzle). It's waiting for you in Bloxkeep.", "{0}: Roblox đòi xác minh bot (giải đố Arkose), đang chờ bạn giải trong Bloxkeep."),
    ("{0}: Roblox asked for a bot check (press and hold); Bloxkeep is pressing it.", "{0}: Roblox đòi xác minh bot (bấm giữ), Bloxkeep đang tự bấm."),
    ("{0}: Bloxkeep solved the press-and-hold check.", "{0}: Bloxkeep đã tự giải xong xác minh bấm giữ."),
    ("{0}: Bloxkeep couldn't solve the press-and-hold check. It's waiting for you in Bloxkeep.", "{0}: Bloxkeep không tự giải được xác minh bấm giữ, đang chờ bạn giải trong Bloxkeep."),
    ("{0}: Bloxkeep got no answer pressing the press-and-hold check. It's waiting for you in Bloxkeep.", "{0}: Bloxkeep bấm giữ nhưng không nhận được kết quả, đang chờ bạn giải trong Bloxkeep."),
    ("Bot check", "Xác minh bot"),
    ("Bot check didn't go through", "Xác minh bot không thành công"),
    ("{0}: Bloxkeep already opened {1} bot checks for it this hour. The next one waits for you.", "{0}: Bloxkeep đã tự mở {1} lần xác minh bot trong giờ này, lần sau sẽ chờ bạn."),
    ("Bot check: Arkose puzzle", "Xác minh bot: giải đố Arkose"),
    ("Bot check: press and hold", "Xác minh bot: bấm giữ"),
    ("Bot check: proof of work", "Xác minh bot: proof of work"),
    ("Press and hold solved", "Đã giải xong bấm giữ"),
    ("Press and hold not solved", "Không giải được bấm giữ"),
    ("It's waiting for you in Bloxkeep.", "Đang chờ bạn giải trong Bloxkeep."),
    ("Bloxkeep is pressing it by itself.", "Bloxkeep đang tự bấm."),
    ("Bloxkeep solved the bot check by itself.", "Bloxkeep đã tự giải xong."),
    ("Bloxkeep worked it out by itself.", "Bloxkeep đã tự giải."),
    ("Only accounts playing in a public server can switch to another one.", "Chỉ tài khoản đang chơi ở server công khai mới đổi sang server khác được."),
    ("Roblox won't give the server list right now. Try again in a minute.", "Roblox tạm chưa cho tải danh sách server. Thử lại sau một phút."),
    ("No other server of {0} has room right now.", "Hiện không còn server nào khác của {0} đủ chỗ."),
    ("Not enough servers with room were found for every account to have its own: Roblox picks for the rest.", "Không đủ server còn chỗ để mỗi tài khoản một server: Roblox tự chọn cho các tài khoản còn lại."),
    ("No server of {0} has {1} or fewer players right now. Bloxkeep looks again in a few minutes.", "Hiện không có server nào của {0} từ {1} người trở xuống. Vài phút nữa Bloxkeep tìm lại."),
    ("{0} account's server got crowded, so it moves to a quieter one…", "Server của {0} tài khoản đã đông, đang chuyển sang server vắng hơn…"),
    ("{0} accounts' servers got crowded, so they move to quieter ones…", "Server của {0} tài khoản đã đông, đang chuyển sang server vắng hơn…"),
    ("this game", "game này"),
    ("{0} is moving to another server…", "{0} đang sang server khác…"),
    ("{0} accounts are moving to another server…", "{0} tài khoản đang sang server khác…"),
    ("Keeps getting disconnected", "Liên tục bị văng"),
    ("Bloxkeep keeps rejoining every 10 seconds.", "Bloxkeep vẫn tự vào lại mỗi 10 giây."),
    ("Couldn't rejoin", "Không vào lại được"),
    ("Kicked for being AFK", "Bị kick vì AFK"),
    ("Banned on Roblox", "Bị Roblox ban"),
    ("Banned by the game", "Bị game ban"),
    ("Ban ends", "Hết ban lúc"),
    ("Bloxkeep won't rejoin this game for this account.", "Tài khoản này sẽ không tự vào lại game này nữa."),
    ("Bloxkeep won't open this account. Once the ban is over, Check sign-in clears it.", "Bloxkeep sẽ không mở tài khoản này. Khi hết ban, bấm Kiểm tra đăng nhập để bỏ đánh dấu."),
    ("{0} accounts banned on Roblox", "{0} tài khoản bị Roblox ban"),
    ("Bloxkeep won't open these accounts. Once a ban is over, Check sign-in clears it.", "Bloxkeep sẽ không mở các tài khoản này. Khi hết ban, bấm Kiểm tra đăng nhập để bỏ đánh dấu."),
    ("{0} account needs signing in again", "{0} tài khoản cần đăng nhập lại"),
    ("{0} accounts need signing in again", "{0} tài khoản cần đăng nhập lại"),
    ("Roblox signed this account out. Sign in again in Bloxkeep to keep it playing.", "Roblox đã đăng xuất tài khoản này. Đăng nhập lại trong Bloxkeep để chơi tiếp."),
    ("Roblox signed these accounts out. Sign them in again in Bloxkeep to keep them playing.", "Roblox đã đăng xuất các tài khoản này. Đăng nhập lại trong Bloxkeep để chơi tiếp."),
    ("RAM is running low", "RAM sắp đầy"),
    ("Close some Roblox windows if things get slow.", "Đóng bớt cửa sổ Roblox nếu thấy lag."),
    ("RAM in use", "RAM đang dùng"),
    ("Roblox windows", "Cửa sổ Roblox"),
    ("Roblox closed {0} window", "Roblox đã đóng {0} cửa sổ"),
    ("Roblox closed {0} windows", "Roblox đã đóng {0} cửa sổ"),
    ("Roblox may have blocked running several windows at once. Multi-Roblox may need an update.", "Có thể Roblox đã chặn mở nhiều cửa sổ cùng lúc, cần cập nhật Multi-Roblox."),
    ("{0} account didn't open", "{0} tài khoản không mở được"),
    ("{0} accounts didn't open", "{0} tài khoản không mở được"),
    ("Open Bloxkeep to see why.", "Mở Bloxkeep để xem lý do."),
    ("Preset {0} started", "Preset {0} đã chạy"),
    ("Its accounts were already open.", "Tài khoản của Preset đã mở sẵn."),
    ("Opened", "Đã mở"),
    ("Preset {0}: {1} account didn't open", "Preset {0}: {1} tài khoản không mở được"),
    ("Preset {0}: {1} accounts didn't open", "Preset {0}: {1} tài khoản không mở được"),
    ("Preset {0} didn't run", "Preset {0} không chạy"),
    ("It was due at {0}.", "Lịch chạy lúc {0}."),
    ("Preset {0} finished", "Preset {0} đã hết giờ"),
    ("Closing its {0} account.", "Đang đóng {0} tài khoản của Preset."),
    ("Closing its {0} accounts.", "Đang đóng {0} tài khoản của Preset."),
    ("Played", "Đã chơi"),
    ("Reason", "Lý do"),
    ("Bloxkeep · Board", "Bloxkeep · Bảng trạng thái"),
    ("Bloxkeep · Board · updates every {0} min", "Bloxkeep · Bảng trạng thái · cập nhật mỗi {0} phút"),
    ("Nobody is playing", "Không tài khoản nào đang chơi"),
    ("{0} account in game", "{0} tài khoản đang chơi"),
    ("{0} accounts in game", "{0} tài khoản đang chơi"),
    ("{0} of {1} accounts in game", "{0}/{1} tài khoản đang chơi"),
    ("in game", "đang chơi"),
    ("joining", "đang vào game"),
    ("in the menu", "ở màn hình chính"),
    ("disconnected", "bị văng"),
    ("signed out", "đã đăng xuất"),
    ("Signed out", "Đã đăng xuất"),
    ("Roblox is using {0} of RAM", "Roblox đang dùng {0} RAM"),
    ("Bloxkeep was closed", "Bloxkeep đã đóng"),
    ("Bloxkeep is locked", "Bloxkeep đang khóa"),
    ("This board updates again when you open Bloxkeep and unlock it.", "Bảng sẽ cập nhật lại khi bạn mở và mở khóa Bloxkeep."),
    ("This board updates again when you unlock Bloxkeep.", "Bảng sẽ cập nhật lại khi bạn mở khóa Bloxkeep."),
    ("Bloxkeep is connected", "Bloxkeep đã kết nối"),
    ("Bloxkeep · Test", "Bloxkeep · Tin thử"),
    ("Play time today", "Thời gian chơi hôm nay"),
    ("Play time in the last 24 hours", "Thời gian chơi 24 giờ qua"),
    ("Play time in the last 7 days", "Thời gian chơi 7 ngày qua"),
    ("Play time in the last 30 days", "Thời gian chơi 30 ngày qua"),
    ("Play time for one day", "Thời gian chơi trong một ngày"),
    ("Play time for 7 days", "Thời gian chơi trong 7 ngày"),
    ("Play time for 30 days", "Thời gian chơi trong 30 ngày"),
    ("Bloxkeep · Daily summary", "Bloxkeep · Tổng kết hằng ngày"),
    ("Bloxkeep · Weekly summary", "Bloxkeep · Tổng kết hằng tuần"),
    ("Bloxkeep · Daily and weekly summary", "Bloxkeep · Tổng kết ngày và tuần"),
    ("Bloxkeep · Summary", "Bloxkeep · Tổng kết"),
    ("{0} chosen account", "{0} tài khoản đã chọn"),
    ("{0} chosen accounts", "{0} tài khoản đã chọn"),
    ("Sent late: it was due {0}.", "Gửi muộn, đúng lịch là {0}."),
    ("{0} older message couldn't be sent while offline and was dropped.", "{0} tin cũ không gửi được lúc mất mạng nên đã bỏ qua."),
    ("{0} older messages couldn't be sent while offline and were dropped.", "{0} tin cũ không gửi được lúc mất mạng nên đã bỏ qua."),
    ("OK", "OK"),
    ("Cancel", "Hủy"),
    ("Quit anyway", "Vẫn thoát"),
    ("Keep Bloxkeep open", "Không thoát"),
    ("Install", "Cài ngay"),
    ("Not now", "Để sau"),
    ("Delete your accounts too?", "Xóa luôn tài khoản?"),
    ("Bloxkeep is being removed from this PC. Your accounts and settings stay unless you delete them.", "Đang gỡ Bloxkeep khỏi máy này. Tài khoản và cài đặt vẫn giữ nguyên, trừ khi bạn chọn xóa."),
    ("Keep my accounts and settings", "Giữ tài khoản và cài đặt"),
    ("Installing Bloxkeep again picks up where you left off.", "Cài lại Bloxkeep là dùng tiếp như cũ."),
    ("Delete my accounts and settings", "Xóa tài khoản và cài đặt"),
    ("Deletes the vault with your saved accounts, your settings and logs in {0}. This can't be undone.", "Xóa vault chứa tài khoản đã lưu, cài đặt và nhật ký trong {0}. Không thể hoàn tác."),
    ("Kept if you don't choose within 20 seconds.", "Không chọn trong 20 giây thì sẽ giữ lại tất cả."),
    ("Bloxkeep can post to this channel. Choose what it sends under Settings › Discord.", "Bloxkeep gửi được tin vào kênh này. Chọn tin cần gửi ở Cài đặt › Discord."),
    // Macros (Beta)
    ("Give the macro a name.", "Đặt tên cho macro."),
    ("Add at least one step.", "Thêm ít nhất một bước."),
    ("A macro can have up to {0} steps.", "Macro có tối đa {0} bước."),
    ("Pick at least one account for the macro.", "Chọn ít nhất một tài khoản cho macro."),
    ("Unknown way to start the macro.", "Cách chạy macro không hợp lệ."),
    ("Repeat every 10 seconds to 24 hours.", "Lặp lại mỗi 10 giây đến 24 giờ."),
    ("A macro that starts by itself needs its accounts: choose All or pick them.", "Macro tự chạy cần biết tài khoản: chọn Tất cả hoặc chọn từng tài khoản."),
    ("The hotkey is Ctrl+Alt+1 to Ctrl+Alt+9.", "Phím tắt là Ctrl+Alt+1 đến Ctrl+Alt+9."),
    ("Ctrl+Alt+{0} already runs {1}.", "Ctrl+Alt+{0} đang dùng cho {1}."),
    ("Random click offset is 0 to 20 px.", "Lệch điểm bấm ngẫu nhiên từ 0 đến 20 px."),
    ("A run lasts 1 to 240 minutes.", "Mỗi lần chạy dài 1 đến 240 phút."),
    ("Step {0} is empty.", "Bước {0} đang trống."),
    ("Step {0}: {1}", "Bước {0}: {1}"),
    ("The macro's pictures are too big together. Use smaller ones.", "Ảnh trong macro quá nặng. Dùng ảnh nhỏ hơn."),
    ("Unknown mouse button.", "Nút chuột không hợp lệ."),
    ("Turn the camera by at most 100000 in each direction.", "Xoay camera tối đa 100000 mỗi hướng."),
    ("Scroll 1 to 50 notches up or down.", "Cuộn lên hoặc xuống 1 đến 50 nấc."),
    ("ntfy says too many alerts went out. They go again in a while.", "ntfy báo gửi quá nhiều. Lát nữa sẽ gửi lại."),
    ("ntfy didn't take the alert (error {0}).", "ntfy không nhận tin (lỗi {0})."),
    ("ntfy didn't answer. Check the internet connection.", "ntfy không trả lời. Kiểm tra mạng."),
    ("A topic is 6 to 64 letters, digits, - or _ (or https://your-server/topic).", "Tên kênh gồm 6 đến 64 chữ, số, - hoặc _ (hoặc https://máy-chủ/kênh)."),
    ("Bloxkeep can reach this phone. Alerts will come here.", "Bloxkeep đã gửi được tới điện thoại này. Thông báo sẽ về đây."),
    ("Restarting {0}'s Roblox: it used {1} GB of RAM…", "Đang mở lại Roblox của {0}: dùng tới {1} GB RAM…"),
    ("A heavy Roblox window restarted", "Đã mở lại một cửa sổ Roblox nặng"),
    ("That game isn't in the news any more.", "Game này không còn trong Tin game."),
    ("That link isn't in the news any more.", "Link này không còn trong Tin game."),
    ("That link isn't in the wiki any more.", "Link này không còn trong Wiki."),
    ("That isn't a wiki Bloxkeep can read.", "Bloxkeep không đọc được wiki này."),
    ("The wiki can't be reached right now.", "Chưa kết nối được tới wiki."),
    ("That wiki page is too big to show here.", "Trang wiki này quá lớn để hiện ở đây."),
    ("Paste a link to a page of the game's wiki (Fandom or wiki.gg).", "Dán link một trang trên wiki của game (Fandom hoặc wiki.gg)."),
    ("The wiki can't be reached right now. Try again in a moment.", "Chưa tải được wiki. Thử lại sau chút nhé."),
    ("Choose where to read from.", "Chọn chỗ cần đọc."),
    ("Choose where to write.", "Chọn chỗ cần ghi."),
    ("Choose the macro to run.", "Chọn macro cần chạy."),
    ("A file's name is letters, digits, spaces, - and _.", "Tên file chỉ gồm chữ, số, dấu cách, - và _."),
    ("A web address starts with https://.", "Địa chỉ web phải bắt đầu bằng https://."),
    ("The macro to run isn't there any more. Choose another.", "Macro cần chạy không còn nữa. Chọn macro khác."),
    ("A macro can't run itself.", "Macro không thể tự chạy chính nó."),
    ("“{0}” runs this macro back: they would go round forever.", "“{0}” lại chạy macro này, sẽ lặp mãi không dừng."),
    ("Macros can run other macros {0} deep at most.", "Chỉ lồng macro tối đa {0} lớp."),
    ("a macro it runs is gone", "macro được gọi không còn nữa"),
    ("Choose the area to read.", "Chọn vùng cần đọc."),
    ("some math went wrong", "một phép tính bị lỗi"),
    ("The math divides by 0 or gets too big.", "Phép tính chia cho 0 hoặc ra số quá lớn."),
    ("The math can be up to {0} characters.", "Phép tính dài tối đa {0} ký tự."),
    ("The math stops too soon.", "Phép tính còn thiếu ở cuối."),
    ("The math is wrong near “{0}”.", "Phép tính sai ở chỗ “{0}”."),
    ("The math has too many brackets.", "Phép tính có quá nhiều ngoặc."),
    ("Can’t read “{0}”. It can use random, round, min, max.", "Không hiểu “{0}”. Dùng được: random, round, min, max."),
    ("“{0}” takes {1} to {2} numbers.", "“{0}” cần từ {1} đến {2} số."),
    ("“{0}” isn't a number.", "“{0}” không phải là số."),
    ("Enter a number.", "Nhập một số."),
    ("The smallest patch is 1 to 500 px.", "Mảng màu nhỏ nhất từ 1 đến 500 px."),
    ("Draw the area the bar is in.", "Vẽ vùng có thanh."),
    ("Unknown way to follow.", "Cách bám không hợp lệ."),
    ("Strength and damping are 0 to 10.", "Lực và giảm chấn từ 0 đến 10."),
    ("Unknown step.", "Bước không hợp lệ."),
    ("Choose what to check.", "Chọn điều cần kiểm tra."),
    ("Unknown comparison.", "Phép so sánh không hợp lệ."),
    ("Choose a key.", "Chọn một phím."),
    ("Alt only works as Hold and Release, around another key.", "Alt chỉ dùng được với Giữ và Thả, bao quanh một phím khác."),
    ("The place must be inside the window.", "Điểm phải nằm trong cửa sổ."),
    ("The area must be inside the window.", "Vùng phải nằm trong cửa sổ."),
    ("Enter the text.", "Nhập chữ."),
    ("Text can be up to {0} characters.", "Chữ tối đa {0} ký tự."),
    ("Text can't have line breaks or tabs.", "Chữ không được xuống dòng hay có tab."),
    ("Choose a color.", "Chọn một màu."),
    ("Cut a picture of up to {0}×{0} px from the window.", "Cắt ảnh tối đa {0}×{0} px từ cửa sổ."),
    ("Match 50 to 100 %.", "Độ khớp từ 50 đến 100 %."),
    ("Step {0}: a macro has one If stuck part.", "Bước {0}: mỗi macro chỉ có một phần Khi bị kẹt."),
    ("Stuck after 1 to 60 minutes.", "Bị kẹt sau 1 đến 60 phút."),
    ("A panel can have up to {0} tabs.", "Bảng có tối đa {0} tab."),
    ("A tab's name is 1 to {0} characters.", "Tên tab dài 1 đến {0} ký tự."),
    ("Two tabs have the same name.", "Hai tab trùng tên."),
    ("{0} of {1}", "{0}/{1}"),
    ("Click after 0 to 10 seconds.", "Bấm sau 0 đến 10 giây."),
    ("A list has up to {0} words of 1 to 100 characters.", "Danh sách có tối đa {0} chữ, mỗi chữ 1 đến 100 ký tự."),
    ("Steps can be nested {0} deep at most.", "Các bước lồng nhau tối đa {0} tầng."),
    ("That isn't a macro.", "Đây không phải macro."),
    ("Choose the marker's color.", "Chọn màu của vạch."),
    ("Macro {0} stopped: step {1} didn't find its picture.", "Macro {0} đã dừng: bước {1} không thấy ảnh."),
    ("Macro {0} stopped: step {1} waited too long.", "Macro {0} đã dừng: bước {1} chờ quá lâu."),
    ("Macro {0} stopped: it found nothing for {1} minutes.", "Macro {0} đã dừng: {1} phút không thấy gì."),
    ("That isn't a TinyTask recording.", "Đây không phải bản ghi TinyTask."),
    ("That recording has nothing Bloxkeep can play.", "Bản ghi này không có gì Bloxkeep phát được."),
    ("Windows didn't let Bloxkeep record. Try again.", "Windows không cho Bloxkeep ghi. Thử lại nhé."),
    ("Step {0}", "Bước {0}"),
    ("Target", "Mục tiêu"),
    ("Left edge", "Mép trái"),
    ("Right edge", "Mép phải"),
    ("Marker", "Vạch"),
    ("distance (px)", "khoảng cách (px)"),
    ("target not found", "không thấy mục tiêu"),
    ("marker not found", "không thấy vạch"),
    ("Found", "Thấy"),
    ("patches found", "mảng màu tìm thấy"),
    ("Color matches", "Đúng màu"),
    ("Color differs", "Sai màu"),
    ("color matches", "đúng màu"),
    ("Match {0}%", "Khớp {0}%"),
    ("picture match", "độ khớp ảnh"),
    ("\"{0}\" not read", "Không đọc được \"{0}\""),
    ("Every", "Mỗi"),
    ("Waits for a button of a color to show up in an area, clicks it, and waits for the next one.", "Chờ nút có màu đã chọn hiện trong vùng, bấm vào rồi chờ nút tiếp theo."),
    ("Button area", "Vùng nút"),
    ("Button color", "Màu nút"),
    ("Then wait", "Rồi chờ"),
    ("Holds the mouse to cast, waits for the bar, then keeps the marker on the target until the bar goes.", "Giữ chuột để quăng, chờ thanh hiện ra, rồi giữ vạch trên mục tiêu đến khi thanh biến mất."),
    ("Bar area", "Vùng thanh"),
    ("Target color", "Màu mục tiêu"),
    ("Marker color", "Màu vạch"),
    ("Strength", "Lực"),
    ("Wait for the bar", "Chờ thanh"),
    ("Blank", "Trống"),
    ("An option is 1 to {0} characters.", "Mỗi lựa chọn từ 1 đến {0} ký tự."),
    ("Two options are the same.", "Có hai lựa chọn giống nhau."),
    ("Pick", "Chọn"),
    ("Edit areas", "Sửa vùng"),
    ("Macro alert", "Cảnh báo macro"),
    ("Bloxkeep didn't open this window into a game, so it can't rejoin it.", "Bloxkeep không mở cửa sổ này vào game nên không vào lại được."),
    ("This account can't be opened again now.", "Hiện chưa mở lại được tài khoản này."),
    ("Turn on Multi-Roblox to rejoin while other windows are open.", "Bật Multi-Roblox để vào lại khi đang mở cửa sổ khác."),
    ("That macro isn't there any more.", "Macro này không còn nữa."),
    ("You can save up to {0} macros.", "Lưu được tối đa {0} macro."),
    ("Select the accounts to run the macro on.", "Chọn tài khoản để chạy macro."),
    ("None of the macro's accounts is there.", "Không còn tài khoản nào của macro."),
    ("This account's Roblox isn't open.", "Roblox của tài khoản này chưa mở."),
    ("None of these accounts has Roblox open.", "Chưa tài khoản nào đang mở Roblox."),
    ("Couldn't take a picture of this window. Try again.", "Không chụp được cửa sổ này. Thử lại nhé."),
    ("A macro is using the window. Try again in a moment.", "Macro đang dùng cửa sổ này. Thử lại sau giây lát."),
    ("Windows can't read text on this PC: add a language with text recognition in Settings › Time & language.", "Windows trên máy này chưa đọc được chữ: thêm ngôn ngữ có nhận dạng chữ ở Cài đặt › Thời gian & ngôn ngữ."),
    ("A recording is already going on.", "Đang ghi rồi."),
    ("This Roblox runs as administrator, so Bloxkeep can't record or play into it.", "Roblox này chạy bằng quyền admin nên Bloxkeep không ghi hay phát vào được."),
    ("Add a macro from a file", "Thêm macro từ file"),
    ("Macros", "Macro"),
    ("Bloxkeep macro", "Macro Bloxkeep"),
    ("TinyTask recording", "Bản ghi TinyTask"),
    ("Python macro script", "Script macro Python"),
    ("Roblox mods", "Mod Roblox"),
    ("Add a mod from a file", "Thêm mod từ file"),
    ("That script has nothing Bloxkeep can play.", "Script này không có gì Bloxkeep phát được."),
    ("played until stopped", "chạy đến khi dừng"),
    ("no point to click", "không rõ chỗ bấm"),
    ("{0} lines of the script aren't steps Bloxkeep can play and were left out: {1}", "{0} dòng trong script không phát được nên đã bỏ: {1}"),
    ("That file is too big to be a macro.", "File quá lớn, không phải macro."),
    ("Save the macro as a file", "Lưu macro thành file"),
    ("Run {0} from Bloxkeep once first: it doesn't know which accounts to use.", "Chạy {0} từ Bloxkeep một lần trước: chưa biết dùng tài khoản nào."),
    ("{0}: none of its accounts has Roblox open.", "{0}: chưa tài khoản nào của nó đang mở Roblox."),
    ("{0}: no Roblox window to run it in.", "{0}: không có cửa sổ Roblox để chạy."),
    ("you're using the PC", "bạn đang dùng máy"),
    ("the PC is locked", "máy đang khóa"),
    ("a full-screen app is in front", "có ứng dụng toàn màn hình ở trên"),
    ("couldn't bring the window forward", "không đưa được cửa sổ lên trước"),
    ("not in a game", "chưa vào game"),
    ("another window covers the game", "cửa sổ khác che game"),
    ("another window's turn", "đang tới lượt cửa sổ khác"),
    ("recording", "đang ghi"),
    ("Vietnamese typing is on", "đang bật gõ tiếng Việt"),
    ("waiting", "đang chờ"),
    ("Nothing found: check the colors, areas and settings.", "Không thấy gì: kiểm tra lại màu, vùng và cài đặt."),
    ("No step looks at the game: add a color, picture or text step.", "Chưa có bước nào nhìn game: thêm bước màu, ảnh hoặc chữ."),
    ("New macro", "Macro mới"),
    ("Start from nothing and build your own.", "Bắt đầu từ trống và tự làm."),
    ("A macro can have up to {0} settings for the player.", "Một macro có tối đa {0} cài đặt cho người chơi."),
    ("A setting for the player is empty.", "Có một cài đặt bị trống."),
    ("Two settings for the player have the same name.", "Hai cài đặt trùng tên."),
    ("A macro can have up to {0} areas.", "Một macro có tối đa {0} vùng."),
    ("An area is empty.", "Có một vùng bị trống."),
    ("Two areas have the same name.", "Hai vùng trùng tên."),
    ("A setting for the player has no name.", "Có một cài đặt chưa có tên."),
    ("A setting's label is 1 to {0} characters.", "Tên cài đặt dài 1 đến {0} ký tự."),
    ("Unknown kind of setting.", "Loại cài đặt không rõ."),
    ("A choice has 1 to {0} options.", "Danh sách chọn có 1 đến {0} mục."),
    ("An area has no name.", "Có một vùng chưa có tên."),
    ("An area's name is 1 to {0} characters.", "Tên vùng dài 1 đến {0} ký tự."),
    ("{0}: the area must be inside the window.", "{0}: vùng phải nằm trong cửa sổ."),
    ("That setting isn't there any more.", "Cài đặt này không còn nữa."),
    ("That value doesn't fit the setting.", "Giá trị này không hợp với cài đặt."),
    ("Choose the account whose game to pick on.", "Chọn tài khoản có game để chọn."),
    ("Choose the account to try it on.", "Chọn tài khoản để thử."),
    ("It's running on this account already. Stop it first.", "Macro đang chạy ở tài khoản này. Dừng trước."),
    ("{0} is running on this account. Stop it first.", "{0} đang chạy ở tài khoản này. Dừng trước."),
    ("Another macro is running on these accounts. Stop it first.", "Các tài khoản này đang chạy macro khác. Dừng trước."),
    ("A macro can have up to {0} features.", "Macro có tối đa {0} chức năng."),
    ("A feature has no name.", "Một chức năng chưa có tên."),
    ("A feature has lost its switch.", "Một chức năng mất công tắc."),
    ("{0}: play it every 1 second to 24 hours.", "{0}: chạy mỗi 1 giây đến 24 giờ."),
    ("Step {0}: “If stuck…” goes in the main steps only.", "Bước {0}: “Khi bị kẹt…” chỉ đặt ở vòng chính."),
    ("Tried: it ran to the end.", "Đã thử: chạy hết."),
    ("Tried: it stopped ({0}).", "Đã thử: dừng lại ({0})."),
    ("Tried: stopped.", "Đã thử: đã dừng."),
    ("a wait ran out of time", "chờ quá lâu"),
    ("what it looks for wasn't there", "không thấy thứ cần tìm"),
    ("a setting or area is missing", "thiếu cài đặt hoặc vùng"),
    ("the window closed", "cửa sổ đã đóng"),
    ("it ran its longest time", "đã chạy hết thời gian"),
    ("it got stuck", "bị kẹt"),
    ("Key", "Phím"),
    ("Hold to cast", "Giữ để quăng"),
    ("{0} isn't a setting of the macro.", "{0} không phải cài đặt của macro."),

    // ── P1a panel ──
    ("s", "giây"),
    ("Runs wait while recording.", "Đang ghi, macro chờ."),
    ("Open the game in an account first", "Mở game ở một tài khoản trước"),
    ("Can't use this key", "Không dùng được phím này"),
    ("That isn't a number.", "Đây không phải số."),
    ("Max is {0}", "Tối đa {0}"),
    ("Min is {0}", "Tối thiểu {0}"),
    // ── end P1a ──

    // ── P1b panel design ──
    // ── end P1b ──

    // ── P2 macro editor ──
    ("Random extra wait is 0 to 0.5 s.", "Chờ thêm ngẫu nhiên từ 0 đến 0,5 giây."),
    ("Hold a key 0.03 to 10 s.", "Giữ phím từ 0,03 đến 10 giây."),
    ("Hold the button 0.03 to 10 s.", "Giữ nút từ 0,03 đến 10 giây."),
    ("A camera turn takes 0 to 10 s.", "Xoay camera mất từ 0 đến 10 giây."),
    ("Wait up to 1 hour.", "Chờ tối đa 1 giờ."),
    ("Still for 0.1 to 60 s.", "Đứng yên từ 0,1 đến 60 giây."),
    ("Repeat up to 100000 times.", "Lặp tối đa 100000 lần."),
    ("Check 15 to 240 times a second.", "Kiểm tra 15 đến 240 lần mỗi giây."),
    ("Gone for up to 60 s.", "Biến mất tối đa 60 giây."),
    ("Color closeness is 0 to 255.", "Độ gần màu từ 0 đến 255."),
    ("A counter's name is letters, digits and _ (up to 32), not starting with a digit.", "Tên bộ đếm gồm chữ, số và _ (tối đa 32), không bắt đầu bằng số."),
    ("{0} is held down and never let go. Add a “Let go of a key” step.", "{0} được giữ mà không thả. Thêm bước “Thả phím”."),
    ("Step {0}: {1} is already held down.", "Bước {0}: {1} đang được giữ rồi."),
    ("Step {0}: lets go of {1}, which isn't held down.", "Bước {0}: thả {1} trong khi chưa giữ."),
    ("Step {0}: “Otherwise” needs an “If…” before it.", "Bước {0}: “Nếu không” cần có “Nếu…” ở trước."),
    ("Step {0}: “End if” has no If to end.", "Bước {0}: “Hết nếu” không có Nếu nào để kết thúc."),
    ("Step {0}: “End repeat” has no repeat to end.", "Bước {0}: “Hết lặp” không có vòng lặp nào để kết thúc."),
    ("Step {0}: “If stuck…” can't be inside a repeat or an If.", "Bước {0}: “Khi bị kẹt…” không được nằm trong vòng lặp hay Nếu."),
    ("Step {0}: “Leave the repeat” only works inside a repeat.", "Bước {0}: “Thoát vòng lặp” chỉ dùng được trong vòng lặp."),
    ("Step {0}: this repeat never ends. Add “End repeat”.", "Bước {0}: vòng lặp này chưa có điểm kết thúc. Thêm “Hết lặp”."),
    ("Step {0}: this If never ends. Add “End if”.", "Bước {0}: Nếu này chưa có điểm kết thúc. Thêm “Hết nếu”."),
    ("Press a key every few minutes", "Bấm phím định kỳ"),
    ("Roblox kicks idle players after 20 minutes; this presses a key before that.", "Roblox kick người chơi đứng yên sau 20 phút; bước này bấm phím trước lúc đó."),
    ("The player can change how long on the panel", "Người chơi đổi thời gian này trên bảng"),
    ("Presses a key now and then, so the game doesn't take you for away.", "Thỉnh thoảng bấm một phím để game không coi bạn là vắng mặt."),
    ("Click a button when it shows", "Bấm nút khi nó hiện"),
    ("Move the box to where the button appears", "Kéo khung tới chỗ nút hiện ra"),
    ("Pick the button's color on the game", "Chọn màu nút trên game"),
    ("Counts the clicks, shown on the panel", "Đếm số lần bấm, hiện trên bảng"),
    ("Cast and reel", "Thả câu và kéo"),
    ("Fishing macro settings", "Thiết lập macro câu cá"),
    ("Glorp hasn't saved its settings next to it yet, so its own defaults were used.", "Glorp chưa lưu thiết lập cạnh file exe, nên dùng mặc định của nó."),
    ("No fishing macro settings next to that program. Open it once so it saves them (GlorpSettings.json or Config.txt), then pick it again.", "Không thấy thiết lập câu cá cạnh file exe này. Mở tool đó một lần để nó lưu (GlorpSettings.json hoặc Config.txt), rồi chọn lại."),
    ("The bar's area wasn't in the file: move the box onto the bar.", "File không có vùng thanh câu: kéo khung vào đúng thanh."),
    ("Its steering (kp, kd) is on another scale and wasn't copied: change Strength on the panel if the marker overshoots.", "Độ bám (kp, kd) của nó dùng thang khác nên không chép sang: chỉnh Lực trên bảng nếu vạch bị vượt quá."),
    ("Its perfect cast (letting go when the power bar is full) isn't a step here: the cast holds for the time on the panel.", "Kiểu thả câu hoàn hảo (nhả khi thanh lực đầy) chưa có ở đây: lần thả sẽ giữ chuột theo thời gian trên bảng."),
    ("Its shake step isn't copied: add a Click a color step for the shake button if your game has one.", "Bước lắc chưa chép sang: thêm bước Bấm theo màu cho nút lắc nếu game của bạn có."),
    ("Holds to cast: drag dot 2 to where you cast", "Giữ để quăng: kéo chấm 2 tới chỗ quăng"),
    ("Keeps the marker on the target until the bar goes", "Giữ vạch trên mục tiêu đến khi thanh biến mất"),
    ("Counts each catch", "Đếm số lần câu được"),
    ("A short break before the next cast", "Nghỉ một chút trước lần quăng sau"),
    ("Rejoin and walk back", "Vào lại rồi đi về chỗ cũ"),
    ("Give the game time to load", "Chờ game tải xong"),
    ("Walks forward for 2 s: change it to your way back", "Đi tới 2 giây: đổi theo đường về của bạn"),
    ("Stops for a moment", "Dừng một chút"),
    ("Uses what is there", "Dùng thứ ở đó"),
    ("After a rejoin, waits for the game to load, walks back and presses E.", "Sau khi vào lại, chờ game tải, đi về chỗ cũ rồi bấm E."),
    // ── end P2 ──

    // ── P3 accounts ──
    ("This link has no Place ID.", "Link không có Place ID."),
    // ── end P3 ──

    // ── P4 presets ──
    // ── end P4 ──

    // ── P5 sign-in ──
    // ── end P5 ──

    // ── P6 settings ──
    ("Can't write to this folder.", "Không ghi được vào thư mục này."),
    // ── end P6 ──

    // ── P7 native ──
    // ── end P7 ──

    // ── P8 ──
    // ── end P8 ──
];

/// Every English sentence the table knows, in its order (the port's check against the C# table: core/selftest.rs).
pub fn keys() -> Vec<&'static str> {
    PAIRS.iter().map(|(k, _)| *k).collect()
}
