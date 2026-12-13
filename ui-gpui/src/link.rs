// The line to the C# app (AppController): the same JSON messages the web page sends and gets, one per line, over two
// one-way named pipes made by the app: `<name>` brings its messages, `<name>-up` takes ours. (One two-way pipe opened
// for synchronous use would hold a write until the pending read finished.)
//
// Ours are written by one thread kept for the life of the line, never by the one that draws: a write to a pipe waits for the app to read
// it, and the app, laying this window inside its own, waits for this window to answer (2026-11-11: each waited for
// the other, and both stood still).
//
// Ours:   {"id":1,"cmd":"getState","args":{…}}            a command, answered by a reply with the same id
//         {"type":"hello","hwnd":123}                       once, so the app can put this window inside its own
// Theirs: {"type":"reply","id":1,"ok":true,"result":…}     or ok:false with "error"
//         {"type":"event","name":"state","data":…}         the whole state, metrics, toasts, progress…
use crate::threads::Hold;
use std::{
    collections::HashMap,
    fs::{File, OpenOptions},
    io::{BufRead, BufReader, Write},
    sync::{
        Arc, Mutex,
        atomic::{AtomicU32, Ordering},
        mpsc::{Sender, channel},
    },
};

use futures::channel::{mpsc, oneshot};
use bk_base::cmd::Cmd;
use serde_json::{Value, json};

/// What the window sends: a command with its id, or (over a pipe) its own handle.
enum Out {
    Command(u32, Cmd),
    Hello(isize),
}

impl Out {
    /// The line it is on a pipe: {id, cmd, args} or {type: "hello", hwnd}.
    fn line(self) -> Value {
        match self {
            Out::Command(id, cmd) => {
                let mut v = serde_json::to_value(&cmd).unwrap_or(Value::Null);
                if let Some(o) = v.as_object_mut() {
                    o.insert("id".into(), id.into());
                }
                v
            }
            Out::Hello(hwnd) => json!({ "type": "hello", "hwnd": hwnd }),
        }
    }
}

/// What a command came back with: its result, or the app's sentence for why it failed.
pub type Reply = Result<Value, String>;

struct Pending {
    reply: oneshot::Sender<Reply>,
    #[cfg(feature = "core")]
    command: String,
    #[cfg(feature = "core")]
    started: std::time::Instant,
    #[cfg(feature = "core")]
    reported: bool,
}

type Waiting = Mutex<HashMap<u32, Pending>>;

#[cfg(feature = "core")]
static LOCAL: std::sync::OnceLock<std::sync::Weak<Waiting>> = std::sync::OnceLock::new();

/// The independent window watcher can still see stalled calls when either event loop is blocked.
/// A dialogue may legitimately take this long. Never time it out or retain any arguments.
#[cfg(feature = "core")]
pub fn check_pending() {
    if let Some(waiting) = LOCAL.get().and_then(std::sync::Weak::upgrade) {
        for command in overdue(&waiting) {
            crate::core::log::warning(&format!("Interface: {command} still waiting for a reply after 30 s"));
        }
    }
}

#[cfg(feature = "core")]
fn overdue(waiting: &Waiting) -> Vec<String> {
    let mut waiting = waiting.hold();
    waiting.retain(|_, task| !task.reply.is_canceled());
    waiting.values_mut()
        .filter(|task| !task.reported && task.started.elapsed().as_secs() >= 30)
        .map(|task| {
            task.reported = true;
            task.command.clone()
        })
        .collect()
}

#[track_caller]
fn link_error(reason: &'static str) {
    #[cfg(feature = "core")]
    crate::core::log::problem(&format!("Interface: {reason}"));
    #[cfg(not(feature = "core"))]
    eprintln!("Interface: {reason}");
}

#[derive(Clone)]
pub struct Link {
    /// The app's core is in this process (src/core): no pipes, the window's handle goes straight to its shell.
    local: bool,
    /// Our messages, in order, to the thread that writes them (as lines on the pipe; handed over as they are in this process).
    writer: Sender<Out>,
    next: Arc<AtomicU32>,
    waiting: Arc<Waiting>,
}

/// An event from the app: its whole state (typed, as bk-base's `State`), or another by its name and data.
pub enum Event {
    State(Arc<bk_base::state::State>),
    Named(String, Value),
}

fn open(name: &str, write: bool) -> std::io::Result<File> {
    OpenOptions::new().read(!write).write(write).open(format!(r"\\.\pipe\{name}"))
}

/// Connects to the app's two pipes; the events come on the receiver. Fails when the app isn't there.
pub fn connect(name: &str) -> anyhow::Result<(Link, mpsc::UnboundedReceiver<Event>)> {
    let down = open(name, false)?;
    let up = open(&format!("{name}-up"), true)?;
    let (lines, written) = channel::<Out>();
    let mut up = up;
    crate::threads::own("link-write", move || {
        for out in written {
            let line = out.line();
            if writeln!(up, "{line}").and_then(|_| up.flush()).is_err() {
                break;
            }
        }
    })?;
    let link = Link { local: false, writer: lines, next: Arc::new(AtomicU32::new(1)), waiting: Arc::default() };
    let (tx, rx) = mpsc::unbounded();
    let waiting = link.waiting.clone();
    crate::threads::own("link-read", move || {
        for line in BufReader::new(down).lines() {
            let Ok(line) = line else { break };
            if !take(&line, &waiting, &tx) {
                break;
            }
        }
        // The app went away: whatever waits gets an error, and the window closes (main.rs).
        {
            let mut m = waiting.hold();
            for (_, w) in m.drain() {
                let _ = w.reply.send(Err("Can't reach the app.".into()));
            }
        }
        let _ = tx.unbounded_send(Event::Named("linkClosed".into(), Value::Null));
    })?;
    Ok((link, rx))
}

/// One of the app's lines: a reply goes to whoever waits for it, an event to the window. False once nobody listens.
fn take(line: &str, waiting: &Waiting, tx: &mpsc::UnboundedSender<Event>) -> bool {
    // The parsed line is taken apart, not copied: a state event is the whole state, and a copy of it doubled what one
    // message held while it was handed over.
    let Ok(Value::Object(mut msg)) = serde_json::from_str::<Value>(line) else {
        link_error("invalid JSON received from the core");
        return true;
    };
    match msg.get("type").and_then(Value::as_str) {
        Some("reply") => {
            let Some(id) = msg.get("id").and_then(Value::as_u64).and_then(|v| u32::try_from(v).ok()) else {
                link_error("reply has no valid command id");
                return true;
            };
            if !msg.get("ok").is_some_and(Value::is_boolean) {
                link_error("reply missing its success flag");
            }
            let reply = if msg.get("ok").and_then(Value::as_bool) == Some(true) {
                Ok(msg.remove("result").unwrap_or(Value::Null))
            } else {
                Err(msg.get("error").and_then(Value::as_str).unwrap_or("Unknown error").to_string())
            };
            deliver(waiting, id, reply);
        }
        Some("event") => {
            let data = msg.remove("data").unwrap_or(Value::Null);
            let name = match msg.remove("name") {
                Some(Value::String(name)) => name,
                _ => String::new(),
            };
            // (The state as JSON, from the shot harness's stand-in app: read into the same type the core hands over.)
            let event = if name == "state" {
                match serde_json::from_value(data) {
                    Ok(state) => Event::State(Arc::new(state)),
                    Err(_) => {
                        link_error("state from the core doesn't read as one");
                        return true;
                    }
                }
            } else {
                Event::Named(name, data)
            };
            if tx.unbounded_send(event).is_err() {
                return false;
            }
        }
        _ => link_error("unknown message type from the core"),
    }
    true
}

/// A reply to whoever waits for it; one said as late (check_pending) says when it came.
fn deliver(waiting: &Waiting, id: u32, reply: Reply) {
    let w = waiting.hold().remove(&id);
    if let Some(w) = w {
        #[cfg(feature = "core")]
        if w.reported {
            let outcome = if reply.is_ok() { "finished" } else { "failed" };
            crate::core::log::note(&format!("Interface: {} {outcome} after {} s", w.command, w.started.elapsed().as_secs()));
        }
        let _ = w.reply.send(reply);
    }
}

/// The line to the core in this process (src/core, the C# app moved to Rust): the same messages both ways, handed
/// over in memory (core::gpui_host) instead of through pipes.
#[cfg(feature = "core")]
pub fn local() -> (Link, mpsc::UnboundedReceiver<Event>) {
    let (lines, written) = channel::<Out>();
    let _ = crate::threads::own("link-write", move || {
        for out in written {
            match out {
                Out::Command(id, cmd) => crate::core::gpui_host::on_command(id.into(), cmd),
                Out::Hello(_) => {}
            }
        }
    });
    let link = Link { local: true, writer: lines, next: Arc::new(AtomicU32::new(1)), waiting: Arc::default() };
    let (tx, rx) = mpsc::unbounded();
    let waiting = link.waiting.clone();
    let _ = LOCAL.set(Arc::downgrade(&waiting));
    crate::core::gpui_host::set_receiver(move |message| take_local(message, &waiting, &tx));
    (link, rx)
}

/// One of the core's messages, handed over as it is: a reply goes to whoever waits for it, an event to the window.
#[cfg(feature = "core")]
fn take_local(message: crate::core::gpui_host::Message, waiting: &Waiting, tx: &mpsc::UnboundedSender<Event>) {
    use crate::core::gpui_host::Message;
    match message {
        Message::Reply(id, reply) => match u32::try_from(id) {
            Ok(id) => deliver(waiting, id, reply),
            Err(_) => link_error("reply has no valid command id"),
        },
        Message::Event(name, data) => {
            let _ = tx.unbounded_send(Event::Named(name, data));
        }
        // (The core keeps its copy to tell whether the next state differs; the window shares it.)
        Message::State(state) => {
            let _ = tx.unbounded_send(Event::State(state));
        }
    }
}

impl Link {
    #[track_caller]
    fn write(&self, msg: Out) -> bool {
        if self.writer.send(msg).is_err() {
            link_error("command channel closed before dispatch");
            return false;
        }
        true
    }

    /// A command to the app (one of bridge.ts's COMMANDS); the receiver gets its reply.
    #[track_caller]
    pub fn call(&self, cmd: Cmd) -> oneshot::Receiver<Reply> {
        let id = self.next.fetch_add(1, Ordering::Relaxed);
        let (tx, rx) = oneshot::channel();
        self.waiting.hold().insert(id, Pending {
            reply: tx,
            #[cfg(feature = "core")]
            command: cmd.name().into(),
            #[cfg(feature = "core")]
            started: std::time::Instant::now(),
            #[cfg(feature = "core")]
            reported: false,
        });
        if !self.write(Out::Command(id, cmd))
            && let Some(task) = self.waiting.hold().remove(&id)
        {
            let _ = task.reply.send(Err("Can't reach the app.".into()));
        }
        rx
    }

    /// A command whose answer nobody waits for.
    #[track_caller]
    pub fn send(&self, cmd: Cmd) {
        // (Not put among the waiting: a command the app never answered left its entry there for good.)
        let id = self.next.fetch_add(1, Ordering::Relaxed);
        let _ = self.write(Out::Command(id, cmd));
    }

    /// Tells the app this window's handle, so it can lay the window inside its own.
    #[track_caller]
    pub fn hello(&self, hwnd: isize) {
        #[cfg(feature = "core")]
        if self.local {
            return crate::core::gpui_host::window_made(hwnd);
        }
        let _ = self.local;
        let _ = self.write(Out::Hello(hwnd));
    }
}
