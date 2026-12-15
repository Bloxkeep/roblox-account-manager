// GpuiHost.cs: Bloxkeep 1.1's interface drawn with GPUI in place of the WebView2 page. The C# started it as a second
// process (bloxkeep-ui.exe, behind the switch BLOXKEEP_UI=gpui), talked to it over two named pipes, one JSON message per
// line, and laid its window inside the shell as a child. Here the interface is in the same process: what still matters is
// kept (what it is given at start: the cache and pictures folders; the messages both ways, the same JSON the page traded
// with the controller; its window, once made, handed to the shell, which keeps the title bar's frame, tray, hotkeys and
// cover); the process, the pipes, the reparenting and the keyboard hand-over went with the second process.
use std::sync::{Arc, Mutex, OnceLock};

use bk_base::reply::CommandReply;
use bk_base::events::CoreEvent;

use windows_sys::Win32::UI::{
    HiDpi::{GetDpiForWindow, GetSystemMetricsForDpi},
    WindowsAndMessaging::{SM_CXPADDEDBORDER, SM_CYSIZEFRAME},
};

use super::{app::App, log, rt, shell_form, vault, win_kit::hwnd};

/// One message to the interface, as the controller's postJson carried it as a JSON line, handed over as it is (no text).
pub enum Message {
    /// {"type":"event","name":…,"data":…}
    Event(CoreEvent),
    /// The whole state, as the event named "state": shared with the controller, which keeps it to tell whether the next one differs.
    State(Arc<crate::core::app::state::State>),
    /// {"type":"reply","id":…,"ok":…,"result":… or "error":…}
    Reply(i64, Result<CommandReply, String>),
}

impl Message {
    /// The JSON line this message was before it was handed over as it is (for the checks that read lines).
    pub fn line(&self) -> String {
        let quoted = |text: &str| serde_json::to_string(text).unwrap_or_else(|_| "\"\"".into());
        match self {
            Message::Event(event) => {
                let mut wire = serde_json::to_value(event).expect("serializable event");
                wire["type"] = "event".into();
                if wire.get("data").is_none() { wire["data"] = serde_json::Value::Null; }
                wire.to_string()
            },
            Message::State(data) => format!("{{\"type\":\"event\",\"name\":\"state\",\"data\":{}}}", serde_json::to_string(&**data).unwrap_or_default()),
            Message::Reply(id, Ok(result)) => format!("{{\"type\":\"reply\",\"id\":{id},\"ok\":true,\"result\":{}}}", serde_json::to_string(result).unwrap_or_else(|_| "null".into())),
            Message::Reply(id, Err(error)) => format!("{{\"type\":\"reply\",\"id\":{id},\"ok\":false,\"error\":{}}}", quoted(error)),
        }
    }
}

type Receiver = Box<dyn Fn(Message) + Send + Sync>;
type Runner = Box<dyn FnOnce() + Send>;

/// Where the controller's messages go (the interface's side of the old pipe "name").
static RECEIVER: Mutex<Option<Receiver>> = Mutex::new(None);
/// What runs the interface until it closes (the binary's own: GPUI's application), set before program::main_core.
static RUNNER: Mutex<Option<Runner>> = Mutex::new(None);
static STARTED: OnceLock<()> = OnceLock::new();

/// The interface's message loop, given by the binary before it calls program::main_core; run where the C# ran
/// Application.Run(shell).
pub fn set_runner(run: impl FnOnce() + Send + 'static) {
    *RUNNER.lock().unwrap_or_else(|e| e.into_inner()) = Some(Box::new(run));
}

/// What the interface is passed at start (the old command line's --cache and --pictures): where what Roblox said may be
/// kept between runs, and the pictures the user chose (a vault's face, the page's "user/…" files). Once.
pub fn start() {
    if STARTED.set(()).is_err() {
        return;
    }
    crate::roblox::keep_in(Some(vault::cache_dir()));
    crate::images::keep_user(Some(vault::pictures_dir()));
}

/// Runs the interface to its end (Application.Run): the runner the binary gave; false when none was given.
pub fn run() -> bool {
    start();
    let runner = RUNNER.lock().unwrap_or_else(|e| e.into_inner()).take();
    match runner {
        Some(run) => {
            run();
            true
        }
        None => {
            log::note("The interface has no runner (gpui_host::set_runner wasn't called); nothing shown.");
            false
        }
    }
}

/// The interface listens here for the controller's messages (the page's postJson).
pub fn set_receiver(f: impl Fn(Message) + Send + Sync + 'static) {
    *RECEIVER.lock().unwrap_or_else(|e| e.into_inner()) = Some(Box::new(f));
}

/// Whether the interface listens (it has started: set_receiver was called).
pub fn listening() -> bool {
    RECEIVER.lock().unwrap_or_else(|e| e.into_inner()).is_some()
}

/// A message for the interface (AppController's postJson); in order, from any thread.
pub fn post(message: Message) {
    if let Some(f) = RECEIVER.lock().unwrap_or_else(|e| e.into_inner()).as_ref() {
        f(message);
    }
}

/// A message from the interface: as the page's messages, on the core's thread, outside the reading, so a command may
/// open a modal window.
pub fn on_command(id: i64, cmd: bk_base::cmd::Cmd) {
    rt::post(move || {
        App::with(|app| {
            let app = app.clone();
            rt::spawn(async move {
                app.handle_typed(id, cmd).await;
            });
        })
    });
}

/// The interface's window exists (the old "hello" with its handle): the shell takes it over (its place, the tray,
/// hotkeys, the start cover). From the interface's thread, which then is the windows thread.
pub fn window_made(h: isize) {
    shell_form::attach(h);
}

/// How far a maximised window's frame reaches past the screen's edge, at the window's scale.
pub fn frame_thickness(form: isize) -> i32 {
    // SAFETY: plain queries.
    unsafe {
        let dpi = GetDpiForWindow(hwnd(form));
        GetSystemMetricsForDpi(SM_CYSIZEFRAME, dpi) + GetSystemMetricsForDpi(SM_CXPADDEDBORDER, dpi)
    }
}
