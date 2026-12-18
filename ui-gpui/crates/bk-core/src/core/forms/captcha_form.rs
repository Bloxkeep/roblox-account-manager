// CaptchaForm.cs: the captcha Roblox put in front of a password sign-in (or a join), shown as roblox.com would.
use std::{
    cell::{Cell, RefCell},
    collections::{HashSet, VecDeque},
    io::Read,
    path::PathBuf,
    rc::Rc,
    sync::{Arc, LazyLock, Mutex},
    time::{Duration, Instant},
};

use futures::channel::oneshot;
use regex::Regex;
use serde_json::{Value, json};
use webview2_com::{CallDevToolsProtocolMethodCompletedHandler, Microsoft::Web::WebView2::Win32::*, NewWindowRequestedEventHandler, WebMessageReceivedEventHandler, WebResourceRequestedEventHandler};
use windows::core::{HSTRING, Interface};
use windows_sys::Win32::{
    Foundation::{HWND, LPARAM, WPARAM},
    UI::Input::KeyboardAndMouse::EnableWindow,
    UI::WindowsAndMessaging::{
        DestroyWindow, GetForegroundWindow, IsIconic, IsWindowVisible, SW_SHOW, SWP_NOACTIVATE, SWP_NOZORDER, SetWindowPos,
        WM_CLOSE, WM_DESTROY, WM_DPICHANGED, WM_ERASEBKGND, WM_SIZE,
        WS_CLIPCHILDREN, WS_MAXIMIZEBOX, WS_MINIMIZEBOX, WS_OVERLAPPEDWINDOW,
    },
};

/// What became of pressing the press-and-hold for the person, told to whoever opened the window as it happens (the
/// window stays open on a failure, so that can't wait for it to close).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AutoSolve {
    /// Its turn came and the hold started.
    Started,
    /// HUMAN took the hold and Roblox gave its answer.
    Solved,
    /// HUMAN refused the hold, or Roblox asked again after it: left for the person.
    Failed,
    /// No button to press, or no answer within 20 s: left for the person.
    NoResult,
}

/// One captcha window at a time, whatever asked for it (a join's bot check, a friend request's, a sign-in's puzzle):
/// the person sees whose it is instead of a pile of windows over one another, and the windows share one browser
/// profile (HUMAN's cookies too), so two holds at once could write over each other's. The others wait their turn, in
/// the order they asked. A join's check Bloxkeep presses by itself takes no turn: its window has a profile of its own.
/// Kept by the core (its thread only).
#[derive(Default)]
pub struct CaptchaTurns {
    busy: Cell<bool>,
    waiting: RefCell<VecDeque<oneshot::Sender<()>>>,
}

/// The turn to show a captcha window; given on to the next in line when dropped.
pub struct CaptchaTurn(Rc<CaptchaTurns>);

impl CaptchaTurns {
    /// Waits for the windows asked for before this one to close.
    pub async fn take(self: &Rc<Self>) -> CaptchaTurn {
        if !self.busy.replace(true) {
            return CaptchaTurn(self.clone());
        }
        let (tx, rx) = oneshot::channel();
        self.waiting.borrow_mut().push_back(tx);
        log::note(&format!("Captcha window: another one is open; this one waits its turn ({} in line).", self.waiting.borrow().len()));
        let mut line = InLine { rx: Some(rx), turns: self.clone() };
        if let Some(rx) = line.rx.as_mut() {
            let _ = rx.await;
        }
        line.rx = None;
        CaptchaTurn(self.clone())
    }

    fn pass_on(&self) {
        loop {
            let next = self.waiting.borrow_mut().pop_front();
            match next {
                // One that stopped waiting is skipped.
                Some(tx) => {
                    if tx.send(()).is_ok() {
                        return;
                    }
                }
                None => {
                    self.busy.set(false);
                    return;
                }
            }
        }
    }
}

impl Drop for CaptchaTurn {
    fn drop(&mut self) {
        self.0.pass_on();
    }
}

/// A place in line; handed the turn but gone before taking it (its task dropped), it gives it on.
struct InLine {
    rx: Option<oneshot::Receiver<()>>,
    turns: Rc<CaptchaTurns>,
}

impl Drop for InLine {
    fn drop(&mut self) {
        if let Some(mut rx) = self.rx.take()
            && matches!(rx.try_recv(), Ok(Some(())))
        {
            self.turns.pass_on();
        }
    }
}

use super::chrome_view::host::{self, DialogResult, Invoker, Timer, WebHost};
use crate::core::{
    l, log,
    roblox_api::realm,
    themes::{self, Color},
    ui, vault, web_view2_setup,
    win_kit::Rect,
};

const PROFILE_PREFIX: &str = "Bloxkeep-captcha-";
/// A blocked connection hangs instead of failing, so don't wait for the puzzle forever.
const SLOW_AFTER: Duration = Duration::from_secs(20);

/// Runs before any page script (via CDP Page.addScriptToEvaluateOnNewDocument): makes WebView2 look like Chrome to the
/// HUMAN sensor, which fingerprints the browser environment before and during the hold.
pub(crate) const SPOOF_SCRIPT: &str = r#"(() => {
  const origUA = navigator.userAgent;
  const cleanUA = origUA.replace(/ Edg\/[\d.]+/g, '');
  // Lie through Function.prototype.toString: a mock function shows "function ... { [native code] }" like the real native
  // one would. HUMAN and other sensors inspect .toString() on anything they think is suspicious.
  const origToString = Function.prototype.toString;
  const nativeStr = origToString.call(Object.getPrototypeOf(() => {}).toString).replace('toString', '%NAME%');
  const nativeFakes = new WeakSet();
  const asNative = (fn, name) => {
    nativeFakes.add(fn);
    try { Object.defineProperty(fn, 'name', { value: name }); } catch {}
    return fn;
  };
  Function.prototype.toString = asNative(function toString() {
    if (nativeFakes.has(this)) return nativeStr.replace('%NAME%', this.name || '');
    return origToString.call(this);
  }, 'toString');
  // Delete from the prototype so `'webdriver' in navigator` reads false, not just the getter returning undefined.
  try { delete Object.getPrototypeOf(navigator).webdriver; } catch {}
  try { delete Navigator.prototype.webdriver; } catch {}
  Object.defineProperty(navigator, 'userAgent', { get: asNative(function get() { return cleanUA; }, 'get userAgent') });
  Object.defineProperty(navigator, 'appVersion', { get: asNative(function get() { return cleanUA.slice(8); }, 'get appVersion') });
  Object.defineProperty(navigator, 'vendor', { get: asNative(function get() { return 'Google Inc.'; }, 'get vendor') });
  if (!window.chrome) window.chrome = {};
  // chrome.runtime.sendMessage in a real page (no extension) throws TypeError: a mock that silently returns undefined is
  // a signal; match the real shape.
  if (!window.chrome.runtime) {
    window.chrome.runtime = {
      connect: asNative(function connect() { throw new TypeError("Error in invocation of runtime.connect(optional string extensionId, optional object connectInfo): chrome.runtime.connect() called from a webpage must specify an Extension ID (string) for its first argument."); }, 'connect'),
      sendMessage: asNative(function sendMessage() { throw new TypeError("Error in invocation of runtime.sendMessage(optional string extensionId, any message, optional object options, optional function callback): chrome.runtime.sendMessage() called from a webpage must specify an Extension ID (string) for its first argument."); }, 'sendMessage'),
      id: undefined,
    };
  }
  if (!window.chrome.loadTimes) window.chrome.loadTimes = asNative(function loadTimes() { return {}; }, 'loadTimes');
  if (!window.chrome.csi) window.chrome.csi = asNative(function csi() { return { startE: Date.now(), onloadT: Date.now(), pageT: 300, tran: 15 }; }, 'csi');
  const names = ['PDF Viewer', 'Chrome PDF Viewer', 'Chromium PDF Viewer', 'Microsoft Edge PDF Viewer', 'WebKit built-in PDF'];
  Object.defineProperty(navigator, 'plugins', {
    get: () => {
      const a = names.map(n => ({ name: n, filename: 'internal-pdf-viewer', description: 'Portable Document Format', length: 1 }));
      a.item = i => a[i]; a.namedItem = n => a.find(x => x.name === n); a.refresh = () => {};
      return a;
    }
  });
  try { Object.defineProperty(Notification, 'permission', { get: () => 'default' }); } catch {}
  if (!navigator.connection) {
    Object.defineProperty(navigator, 'connection', { get: () => ({ effectiveType: '4g', rtt: 50, downlink: 10, saveData: false }) });
  }
  if (!navigator.deviceMemory) Object.defineProperty(navigator, 'deviceMemory', { get: () => 8 });
  for (const k of Object.getOwnPropertyNames(window)) {
    if (/^(cdc_|__webdriver_|calledSelenium|_phantom|__nightmare|_selenium|domAutomation|domAutomationController)/.test(k)) {
      try { delete window[k]; } catch {}
    }
  }
  const origHasFocus = document.hasFocus.bind(document);
  document.hasFocus = () => origHasFocus() || true;
  if (!navigator.getBattery) {
    navigator.getBattery = () => Promise.resolve({
      charging: true, chargingTime: 0, dischargingTime: Infinity, level: 1,
      addEventListener() {}, removeEventListener() {}, dispatchEvent() { return true; }
    });
  }
  if (window.chrome && window.chrome.webview) {
    const wv = window.chrome.webview;
    delete window.chrome.webview;
    Object.defineProperty(window.chrome, 'webview', { value: wv, enumerable: false, configurable: false });
  }
  // --- Canvas fingerprint noise: add tiny invisible noise so the hash differs each session ---
  const origToDataURL = HTMLCanvasElement.prototype.toDataURL;
  HTMLCanvasElement.prototype.toDataURL = asNative(function toDataURL(...args) {
    const ctx = this.getContext('2d');
    if (ctx && this.width > 0 && this.height > 0) {
      try {
        const px = ctx.getImageData(0, 0, 1, 1);
        px.data[3] = (px.data[3] + 1) % 256;
        ctx.putImageData(px, 0, 0);
      } catch {}
    }
    return origToDataURL.apply(this, args);
  }, 'toDataURL');
  const origToBlob = HTMLCanvasElement.prototype.toBlob;
  HTMLCanvasElement.prototype.toBlob = asNative(function toBlob(cb, ...args) {
    const ctx = this.getContext('2d');
    if (ctx && this.width > 0 && this.height > 0) {
      try {
        const px = ctx.getImageData(0, 0, 1, 1);
        px.data[3] = (px.data[3] + 1) % 256;
        ctx.putImageData(px, 0, 0);
      } catch {}
    }
    return origToBlob.call(this, cb, ...args);
  }, 'toBlob');

  // --- WebGL: spoof renderer/vendor to look like a normal GPU, not headless ---
  const origGetParam = WebGLRenderingContext.prototype.getParameter;
  const glSpoof = (ctx, pname) => {
    const ext = ctx.getExtension('WEBGL_debug_renderer_info');
    if (ext) {
      if (pname === ext.UNMASKED_VENDOR_WEBGL) return 'Google Inc. (NVIDIA)';
      if (pname === ext.UNMASKED_RENDERER_WEBGL) return 'ANGLE (NVIDIA, NVIDIA GeForce GTX 1650 Direct3D11 vs_5_0 ps_5_0, D3D11)';
    }
    return null;
  };
  WebGLRenderingContext.prototype.getParameter = asNative(function getParameter(pname) {
    const s = glSpoof(this, pname);
    return s !== null ? s : origGetParam.call(this, pname);
  }, 'getParameter');
  if (typeof WebGL2RenderingContext !== 'undefined') {
    const origGetParam2 = WebGL2RenderingContext.prototype.getParameter;
    WebGL2RenderingContext.prototype.getParameter = asNative(function getParameter(pname) {
      const s = glSpoof(this, pname);
      return s !== null ? s : origGetParam2.call(this, pname);
    }, 'getParameter');
  }

  // --- AudioContext fingerprint: tiny offset so the waveform hash differs ---
  const origCreateOsc = AudioContext.prototype.createOscillator;
  AudioContext.prototype.createOscillator = asNative(function createOscillator() {
    const osc = origCreateOsc.call(this);
    try { osc.frequency.value = osc.frequency.value + 0.001; } catch {}
    return osc;
  }, 'createOscillator');
  if (typeof OfflineAudioContext !== 'undefined') {
    const origOffCreateOsc = OfflineAudioContext.prototype.createOscillator;
    OfflineAudioContext.prototype.createOscillator = asNative(function createOscillator() {
      const osc = origOffCreateOsc.call(this);
      try { osc.frequency.value = osc.frequency.value + 0.001; } catch {}
      return osc;
    }, 'createOscillator');
  }

  // --- Screen consistency: innerWidth/outerWidth must match (headless mismatch is a tell) ---
  Object.defineProperty(window, 'outerWidth', { get: asNative(function get() { return window.innerWidth; }, 'get outerWidth') });
  Object.defineProperty(window, 'outerHeight', { get: asNative(function get() { return window.innerHeight + 85; }, 'get outerHeight') });
  Object.defineProperty(screen, 'width', { get: asNative(function get() { return 1920; }, 'get width') });
  Object.defineProperty(screen, 'height', { get: asNative(function get() { return 1080; }, 'get height') });
  Object.defineProperty(screen, 'availWidth', { get: asNative(function get() { return 1920; }, 'get availWidth') });
  Object.defineProperty(screen, 'availHeight', { get: asNative(function get() { return 1040; }, 'get availHeight') });
  Object.defineProperty(screen, 'colorDepth', { get: asNative(function get() { return 24; }, 'get colorDepth') });
  Object.defineProperty(screen, 'pixelDepth', { get: asNative(function get() { return 24; }, 'get pixelDepth') });

  // --- Permissions API: return realistic results ---
  if (navigator.permissions) {
    const origQuery = navigator.permissions.query.bind(navigator.permissions);
    navigator.permissions.query = asNative(function query(desc) {
      if (desc && desc.name === 'notifications') return Promise.resolve({ state: 'default', onchange: null });
      return origQuery(desc);
    }, 'query');
  }

  // WebRTC local-IP leak: a real browser gives candidate strings with the PC's private IP (192.168.x.x / 10.x.x.x), which
  // the sensor cross-checks with the public IP. From a VPN or datacenter the mismatch is a tell; filter them out.
  if (window.RTCPeerConnection) {
    const origGather = RTCPeerConnection.prototype.setLocalDescription;
    RTCPeerConnection.prototype.setLocalDescription = asNative(function setLocalDescription(desc, ...rest) {
      if (desc && typeof desc.sdp === 'string') {
        desc.sdp = desc.sdp.replace(/^a=candidate:.*(?:host|srflx|prflx).*(?:192\.168\.|10\.|172\.(?:1[6-9]|2\d|3[01])\.|169\.254\.|fe80:|fc00:|fd[0-9a-f]{2}:).*\r?\n/gm, '');
      }
      return origGather.call(this, desc, ...rest);
    }, 'setLocalDescription');
  }
})();"#;

/// The relay to HUMAN's hosts: no cookies of its own, any compression undone, 20 s at most.
static RELAY: LazyLock<ureq::Agent> = LazyLock::new(|| crate::net::builder().timeout(Duration::from_secs(20)).build());
// PORT: HttpClient's AutomaticDecompression = All; ureq 2 undoes gzip (its default feature) but not brotli or deflate.

/// HUMAN's first-party routes: /{app id without "PX"}/init.js, /xhr/…, /captcha/….
static FIRST_PARTY: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"^/(?<app>[A-Za-z0-9]{6,12})/(?<kind>init\.js|xhr|captcha)(?<rest>/.*)?$").expect("first-party pattern"));

/// The page's word for a 404 on solving: Roblox forgot the challenge (it expires about a minute after it is asked).
const EXPIRED: &str = "session not found";

/// Shows the captcha Roblox put in front of a password sign-in, as roblox.com would:
/// - Arkose Labs' FunCaptcha ("captcha") from arkoselabs.roblox.com; `token` is its token.
/// - HUMAN's press-and-hold ("captchav2") from apis.roblox.com/v2/captcha; `token` is Roblox's redemption token.
///
/// The host page is served by the app under the realm's site (www.roblox.com), which some networks (Vietnam) block while
/// the captcha and API hosts aren't; HUMAN's "first-party" requests there are passed on to HUMAN's own hosts.
///
/// Made and shown from the core's thread; the window runs on a thread of its own.
pub struct CaptchaForm {
    site: String,
    page: String,
    relay_human: bool,
    /// Settings' "Auto-solve captcha", read by the caller: presses the press-and-hold for the person. Always false
    /// for Arkose's puzzle, which this doesn't attempt.
    auto_solve: bool,
    /// Where `AutoSolve` news goes (`auto_outcomes`); None: told to no one.
    outcomes: Option<futures::channel::mpsc::UnboundedSender<AutoSolve>>,
    /// From opening the window to the puzzle being ready, and to it being solved: written to the log.
    clock: Instant,
    window: Arc<Mutex<Slot>>,
    /// Never shown (the checks).
    unseen: bool,
    /// The window's title: whose puzzle it is, when an account asked for it.
    title: String,
}

#[derive(Default)]
struct Slot {
    invoker: Option<Invoker>,
    hwnd: isize,
    close_asked: bool,
    token: Option<String>,
    result: Option<DialogResult>,
    /// Roblox no longer knows the puzzle (404 on solving it): its challenge expired while it waited.
    expired: bool,
}

impl CaptchaForm {
    fn new(site: &str, page: String, relay_human: bool) -> CaptchaForm {
        CaptchaForm {
            site: site.to_string(),
            page,
            relay_human,
            auto_solve: false,
            outcomes: None,
            clock: Instant::now(),
            window: Arc::new(Mutex::new(Slot::default())),
            unseen: false,
            title: l::t("Solve the puzzle"),
        }
    }

    /// The account the puzzle is for, in the window's title (several accounts' checks come one after another).
    pub fn for_account(mut self, name: &str) -> CaptchaForm {
        if !name.trim().is_empty() {
            self.title = format!("{} — {}", l::t("Solve the puzzle"), name.trim());
        }
        self
    }

    /// What becomes of pressing the press-and-hold for the person, as it happens. Ask before `show_dialog`.
    pub fn auto_outcomes(&mut self) -> futures::channel::mpsc::UnboundedReceiver<AutoSolve> {
        let (tx, rx) = futures::channel::mpsc::unbounded();
        self.outcomes = Some(tx);
        rx
    }

    /// The hidden window lifetime test needs a stable page. A dummy session on the
    /// live service can expire and close the window before the test calls close().
    pub(crate) fn unseen(mut self) -> CaptchaForm {
        self.page = "<!doctype html><title>Window lifetime test</title>".into();
        self.unseen = true;
        self
    }

    /// One kept profile for the puzzle windows, so Arkose's scripts stay cached and its "Verifying browser…" step knows the
    /// browser. It holds only the puzzle pages' data, never a Roblox sign-in.
    pub fn profile_dir() -> PathBuf {
        vault::cache_folder("captcha")
    }

    /// Arkose Labs' FunCaptcha, on the site of the realm whose key it is (as the press-and-hold is).
    pub fn arkose(realm: &str, public_key: &str, blob: &str) -> CaptchaForm {
        CaptchaForm::new(realm::website(realm), arkose_page(public_key, blob), false)
    }

    /// A fingerprint test: opens the given URL (bot.sannysoft.com, creepjs, nowsecure.nl…) in the captcha window, with
    /// the spoof script and UA override the real HUMAN flow uses, so the page shows exactly what a HUMAN sensor would
    /// see. No Roblox relay, no auto-solve: closed by the person. The served page redirects into the URL so the spoof
    /// (installed for every navigation) applies to it just as it would to a HUMAN page.
    pub fn spoof_check(url: &str) -> CaptchaForm {
        let redirect = format!("<!doctype html><title>Loading…</title><script>location.replace({});</script>", serde_json::to_string(url).unwrap_or_else(|_| "'about:blank'".into()));
        let mut form = CaptchaForm::new(url, redirect, false);
        form.title = format!("Fingerprint check — {url}");
        form
    }

    /// HUMAN's press-and-hold, for the "captchav2" challenge with this id. `auto_solve`: Settings' "Auto-solve
    /// captcha" — press it for the person instead of waiting for them.
    pub fn human(realm: &str, captcha_challenge_id: &str, auto_solve: bool) -> CaptchaForm {
        let mut form = CaptchaForm::new(realm::website(realm), human_page(&realm::api(realm, "apis"), captcha_challenge_id), true);
        form.auto_solve = auto_solve;
        form
    }

    /// Token: set once the puzzle is solved.
    pub fn token(&self) -> Option<String> {
        self.window.lock().unwrap_or_else(|e| e.into_inner()).token.clone()
    }

    /// Closed because Roblox no longer knew the puzzle: a fresh one can be asked for and shown at once.
    pub fn expired(&self) -> bool {
        self.window.lock().unwrap_or_else(|e| e.into_inner()).expired
    }

    /// ShowDialog(owner): over the owner (disabled meanwhile) until solved (Ok) or closed (Cancel).
    pub async fn show_dialog(&self, owner: isize) -> DialogResult {
        // Closed before its turn came (the screen locked while it waited): never shown.
        if self.window.lock().unwrap_or_else(|e| e.into_inner()).close_asked {
            return DialogResult::Cancel;
        }
        let (done_tx, done_rx) = oneshot::channel::<()>();
        let spec = Spec {
            title: self.title.clone(),
            site: self.site.clone(),
            page: self.page.clone(),
            relay_human: self.relay_human,
            auto_solve: self.auto_solve,
            outcomes: self.outcomes.clone(),
            clock: self.clock,
            slot: self.window.clone(),
            unseen: self.unseen,
        };
        log::note(if self.relay_human { "Captcha window: opening (press and hold)." } else { "Captcha window: opening (puzzle)." });
        if !host::start_thread("captcha window", move || CaptchaWindow::open(owner, spec, done_tx)) {
            log::note("Captcha window: its thread couldn't start.");
            return DialogResult::Cancel;
        }
        let _ = done_rx.await;
        // The app is usable again however the window went (a window whose thread failed never gave it back).
        if owner != 0 {
            // SAFETY: plain call; enabling an enabled window does nothing.
            unsafe { EnableWindow(owner as HWND, 1) };
        }
        self.window.lock().unwrap_or_else(|e| e.into_inner()).result.unwrap_or(DialogResult::Cancel)
    }

    /// Close(): from the controller (the screen locked, the vault closed).
    pub fn close(&self) {
        let mut slot = self.window.lock().unwrap_or_else(|e| e.into_inner());
        slot.close_asked = true;
        if let Some(invoker) = slot.invoker {
            let hwnd = slot.hwnd;
            invoker.run(move || host::close(hwnd));
        }
    }

    /// How long ago this profile was first used (its Local State made), as a log words.
    fn profile_age(dir: &std::path::Path) -> String {
        let made = std::fs::metadata(dir.join("EBWebView").join("Local State")).and_then(|m| m.created());
        match made.ok().and_then(|t| t.elapsed().ok()) {
            Some(age) if age.as_secs() < 3600 => format!("{} min old", age.as_secs() / 60),
            Some(age) if age.as_secs() < 86_400 * 2 => format!("{} h old", age.as_secs() / 3600),
            Some(age) => format!("{} days old", age.as_secs() / 86_400),
            None => "age unknown".into(),
        }
    }

    /// Removes the per-window profiles older versions made in %TEMP%.
    pub fn cleanup_leftover_profiles() {
        // The one-per-window solving profiles some 1.1.11 alphas kept in the cache: every window uses the shared one.
        let _ = std::fs::remove_dir_all(vault::cache_dir().join("captcha-solving"));
        let Ok(entries) = std::fs::read_dir(std::env::temp_dir()) else { return };
        for entry in entries.flatten() {
            let is_dir = entry.file_type().map(|t| t.is_dir()).unwrap_or(false);
            if is_dir && entry.file_name().to_string_lossy().starts_with(PROFILE_PREFIX) {
                let _ = std::fs::remove_dir_all(entry.path());
            }
        }
    }
}

struct Spec {
    title: String,
    site: String,
    page: String,
    relay_human: bool,
    auto_solve: bool,
    outcomes: Option<futures::channel::mpsc::UnboundedSender<AutoSolve>>,
    clock: Instant,
    slot: Arc<Mutex<Slot>>,
    unseen: bool,
}

/// The window, on its own thread.
struct CaptchaWindow {
    hwnd: isize,
    owner: isize,
    site: String,
    page_url: String,
    page: String,
    relay_human: bool,
    background: Color,
    slow: Rc<Timer>,
    unknown_paths: RefCell<HashSet<String>>,
    web: RefCell<Option<Rc<WebHost>>>,
    profile_dir: RefCell<Option<PathBuf>>,
    closing: Cell<bool>,
    clock: Instant,
    ready_noted: Cell<bool>,
    solve_trigger: RefCell<Option<oneshot::Sender<(i32, i32)>>>,
    hold_done: Cell<Option<bool>>,
    /// The button's middle as the page last told it, in the page's own (CSS) pixels; it moves when the window is resized.
    button_at: Cell<Option<(i32, i32)>>,
    /// The page's size in the same pixels, told with it.
    page_size: Cell<(i32, i32)>,
    /// The hold pressed for the person: 0 none, 1 holding, 2 taken by HUMAN and waiting on Roblox's answer.
    auto_state: Cell<u8>,
    /// Refused holds Auto-solve still presses again (one).
    retries_left: Cell<u8>,
    /// The hold-pressing task is still at work (the person's hold is timed only once it is done).
    auto_running: Cell<bool>,
    /// Counts the buttons HUMAN drew, so a timing of the person's hold stops when a new button replaces its own.
    person_watch: Cell<u32>,
    outcomes: Option<futures::channel::mpsc::UnboundedSender<AutoSolve>>,
    slot: Arc<Mutex<Slot>>,
    done: RefCell<Option<oneshot::Sender<()>>>,
}

impl CaptchaWindow {
    fn open(owner: isize, spec: Spec, done: oneshot::Sender<()>) {
        let background = themes::current().background;
        let style = (WS_OVERLAPPEDWINDOW | WS_CLIPCHILDREN) & !(WS_MINIMIZEBOX | WS_MAXIMIZEBOX);
        let hwnd = host::create_window(host::CLASS_FORM, &spec.title, style, 0, owner, Rect::default());
        if hwnd == 0 {
            log::note("Captcha window: Windows didn't make the window.");
            let _ = done.send(());
            return;
        }
        let unseen = spec.unseen;
        host::set_icon(hwnd);
        let dpi = host::dpi(if owner != 0 { owner } else { hwnd });
        let (w, h) = if spec.relay_human { (host::logical(460, dpi), host::logical(340, dpi)) } else { (host::logical(500, dpi), host::logical(640, dpi)) };
        let around = if owner != 0 { host::window_rect(owner) } else { crate::core::win_kit::screen_from_handle(hwnd).working_area };
        host::set_bounds(hwnd, Rect::new(around.x + (around.width - w) / 2, around.y + (around.height - h) / 2, w, h));

        let me = Rc::new(CaptchaWindow {
            hwnd,
            owner,
            page_url: format!("{}/bloxkeep/captcha", spec.site),
            site: spec.site,
            page: spec.page,
            relay_human: spec.relay_human,
            background,
            slow: Timer::new(SLOW_AFTER.as_millis() as u32),
            unknown_paths: RefCell::new(HashSet::new()),
            web: RefCell::new(None),
            profile_dir: RefCell::new(None),
            closing: Cell::new(false),
            clock: spec.clock,
            ready_noted: Cell::new(false),
            solve_trigger: RefCell::new(None),
            hold_done: Cell::new(None),
            button_at: Cell::new(None),
            page_size: Cell::new((0, 0)),
            auto_state: Cell::new(0),
            retries_left: Cell::new(1),
            auto_running: Cell::new(spec.auto_solve),
            person_watch: Cell::new(0),
            outcomes: spec.outcomes,
            slot: spec.slot,
            done: RefCell::new(Some(done)),
        });
        {
            let mut s = me.slot.lock().unwrap_or_else(|e| e.into_inner());
            s.invoker = Some(Invoker::current());
            s.hwnd = hwnd;
            if s.close_asked {
                host::close(hwnd);
            }
        }
        let weak = Rc::downgrade(&me);
        me.slow.on_tick({
            let weak = weak.clone();
            move || {
                if let Some(me) = weak.upgrade() {
                    me.slow.stop();
                    me.say(&l::t("Couldn't load the puzzle. Check your internet connection and try again."));
                }
            }
        });
        // The window keeps its own state for as long as Windows keeps the window (the handler goes at WM_NCDESTROY):
        // held only by the task that opens the page, it went once the page was up (see the sign-in window).
        host::set_handler(hwnd, {
            let me = me.clone();
            move |h: HWND, msg: u32, w: WPARAM, l: LPARAM| me.on_message(h, msg, w, l)
        });
        // OnHandleCreated: the themed title bar.
        ui::use_themed_title_bar(hwnd, &themes::current());
        // Load.
        {
            let me = me.clone();
            host::spawn(async move { me.open_page().await });
        }
        if spec.auto_solve {
            let (tx, rx) = oneshot::channel::<(i32, i32)>();
            *me.solve_trigger.borrow_mut() = Some(tx);
            let me2 = me.clone();
            host::spawn(async move {
                me2.clone().auto_solve_human(rx).await;
                me2.auto_running.set(false);
            });
        }
        if owner != 0 {
            // SAFETY: plain call; the owner is enabled again when this window closes.
            unsafe { EnableWindow(owner as HWND, 0) };
        }
        if !unseen {
            host::show(hwnd, SW_SHOW);
        }
        let r = host::window_rect(hwnd);
        log::note(&format!("Captcha window: {}, {}×{}.", if unseen { "made (not shown)" } else { "shown" }, r.width, r.height));
    }

    fn on_message(self: &Rc<Self>, h: HWND, msg: u32, w: WPARAM, l: LPARAM) -> Option<isize> {
        match msg {
            WM_SIZE => {
                if let Some(web) = self.web.borrow().as_ref() {
                    let s = host::client_size(self.hwnd);
                    web.set_bounds(Rect::new(0, 0, s.width, s.height));
                }
                Some(0)
            }
            WM_ERASEBKGND => Some(host::fill_background(h, w, self.background)),
            WM_DPICHANGED => {
                // SAFETY: lparam is the RECT Windows suggests for the new scale.
                let r = unsafe { &*(l as *const windows_sys::Win32::Foundation::RECT) };
                // SAFETY: plain call.
                unsafe { SetWindowPos(h, std::ptr::null_mut(), r.left, r.top, r.right - r.left, r.bottom - r.top, SWP_NOZORDER | SWP_NOACTIVATE) };
                Some(0)
            }
            WM_CLOSE => {
                if self.owner != 0 {
                    // SAFETY: plain call; enabled before this window goes so the owner gets the activation back.
                    unsafe { EnableWindow(self.owner as HWND, 1) };
                }
                // SAFETY: plain call on this window.
                unsafe { DestroyWindow(h) };
                Some(0)
            }
            WM_DESTROY => {
                self.on_form_closed();
                host::quit();
                Some(0)
            }
            _ => None,
        }
    }

    async fn open_page(self: Rc<Self>) {
        // One check window at a time, all in the shared profile: the browser HUMAN knows from the checks people solved.
        let dir = CaptchaForm::profile_dir();
        if self.auto_running.get() {
            log::note("Captcha window: pressing by itself, in the shared profile.");
        }
        *self.profile_dir.borrow_mut() = Some(dir.clone());
        let web = WebHost::new(self.hwnd, self.background);
        let s = host::client_size(self.hwnd);
        web.set_bounds(Rect::new(0, 0, s.width, s.height));
        *self.web.borrow_mut() = Some(web.clone());
        let result: host::WinResult<()> = async {
            let env = host::environment(&dir.to_string_lossy(), Some(web_view2_setup::captcha_options().into())).await?;
            let core = web.ensure(&env, None).await?;
            if self.closing.get() || web.is_disposed() {
                return Ok(());
            }
            let weak = Rc::downgrade(&self);
            let mut token = 0i64;
            // SAFETY: COM calls on this window thread; the handlers run here too.
            unsafe {
                let settings = core.Settings()?;
                let settings4 = settings.cast::<ICoreWebView2Settings4>()?;
                settings4.SetIsPasswordAutosaveEnabled(false)?;
                settings4.SetIsGeneralAutofillEnabled(false)?;
                settings.SetAreDevToolsEnabled(false)?;
                core.add_NewWindowRequested(
                    &NewWindowRequestedEventHandler::create(Box::new(|_, args| {
                        if let Some(args) = args {
                            args.SetHandled(true)?;
                        }
                        Ok(())
                    })),
                    &mut token,
                )?;
                // The page itself, and (for HUMAN) anything else asked of the site, is answered here; the rest goes out.
                let filter = if self.relay_human { format!("{}/*", self.site) } else { self.page_url.clone() };
                core.AddWebResourceRequestedFilter(&HSTRING::from(filter), COREWEBVIEW2_WEB_RESOURCE_CONTEXT_ALL)?;
                let w = weak.clone();
                let e = env.clone();
                core.add_WebResourceRequested(
                    &WebResourceRequestedEventHandler::create(Box::new(move |_, args| {
                        if let (Some(me), Some(args)) = (w.upgrade(), args) {
                            me.on_site_request(&e, args);
                        }
                        Ok(())
                    })),
                    &mut token,
                )?;
                let w = weak.clone();
                core.add_WebMessageReceived(
                    &WebMessageReceivedEventHandler::create(Box::new(move |_, args| {
                        let (Some(me), Some(args)) = (w.upgrade(), args) else { return Ok(()) };
                        let json = host::text(|p| args.WebMessageAsJson(p));
                        me.on_page_message(&json);
                        Ok(())
                    })),
                    &mut token,
                )?;
            }
            // Mask WebView2's fingerprint for every captcha page: HUMAN and Arkose both score the browser before showing
            // their puzzle, and the --captcha-spoof-check tool runs through the same path.
            devtools(&core, "Page.addScriptToEvaluateOnNewDocument", json!({ "source": SPOOF_SCRIPT })).await;
            // Read WebView2's actual Chromium version from the environment, so the spoofed UA matches what feature
            // detection would turn up (Chrome 131 spoofed on a Chrome 159 build is caught: some APIs only 159 has show up).
            // SAFETY: plain COM call; env.BrowserVersionString returns an HSTRING we drop at the end of this block.
            let full = unsafe { host::text(|p| env.BrowserVersionString(p)) };
            let full = full.split(' ').next().unwrap_or(&full).to_string();
            let major = full.split('.').next().unwrap_or("131").to_string();
            let ua = format!("Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/{full} Safari/537.36");
            devtools(&core, "Emulation.setUserAgentOverride", json!({
                "userAgent": ua,
                "platform": "Win32",
                "userAgentMetadata": {
                    "brands": [
                        { "brand": "Google Chrome", "version": major },
                        { "brand": "Chromium", "version": major },
                        { "brand": "Not_A Brand", "version": "24" }
                    ],
                    "fullVersionList": [
                        { "brand": "Google Chrome", "version": full },
                        { "brand": "Chromium", "version": full },
                        { "brand": "Not_A Brand", "version": "24.0.0.0" }
                    ],
                    "fullVersion": full,
                    "platform": "Windows",
                    "platformVersion": "15.0.0",
                    "architecture": "x86",
                    "bitness": "64",
                    "model": "",
                    "mobile": false,
                    "wow64": false
                }
            })).await;
            // navigator.userAgentData: CDP Emulation may leave WebView2's own brand in it ("Microsoft Edge WebView2"),
            // and site-side BrowserScan reads brands directly — override here with the spoofed version.
            let brands_js = format!(
                "[{{brand:'Google Chrome',version:'{major}'}},{{brand:'Chromium',version:'{major}'}},{{brand:'Not_A Brand',version:'24'}}]"
            );
            let fvl_js = format!(
                "[{{brand:'Google Chrome',version:'{full}'}},{{brand:'Chromium',version:'{full}'}},{{brand:'Not_A Brand',version:'24.0.0.0'}}]"
            );
            let uad_script = format!(
                r#"(() => {{
                  const brands = {brands_js};
                  const fvl = {fvl_js};
                  const data = {{
                    brands, mobile: false, platform: 'Windows',
                    toJSON() {{ return {{ brands, mobile: false, platform: 'Windows' }}; }},
                    getHighEntropyValues(hints) {{
                      return Promise.resolve({{
                        architecture: 'x86', bitness: '64', brands, fullVersionList: fvl,
                        mobile: false, model: '', platform: 'Windows', platformVersion: '15.0.0',
                        uaFullVersion: '{full}', wow64: false
                      }});
                    }}
                  }};
                  Object.defineProperty(navigator, 'userAgentData', {{ get: () => data }});
                }})();"#
            );
            devtools(&core, "Page.addScriptToEvaluateOnNewDocument", json!({ "source": uad_script })).await;
            // SAFETY: plain COM calls on the window thread.
            unsafe {
                self.slow.start();
                core.Navigate(&HSTRING::from(self.page_url.as_str()))?;
                log::note("Captcha window: its browser is up, the puzzle page asked for.");
            }
            Ok(())
        }
        .await;
        if let Err(e) = result {
            log::note(&format!("Captcha window: its browser couldn't start ({}).", e.message()));
            if host::runtime_missing(&e) {
                ui::error(Some(self.hwnd), &l::t("Microsoft Edge WebView2 isn't installed. Install it, or add the account with a cookie."));
                host::close(self.hwnd);
            } else if !self.closing.get() {
                ui::error(Some(self.hwnd), &l::f("Couldn't open the captcha: {0}", &[&e.message()]));
                host::close(self.hwnd);
            }
        }
    }

    fn on_site_request(self: &Rc<Self>, env: &ICoreWebView2Environment, e: ICoreWebView2WebResourceRequestedEventArgs) {
        // SAFETY: COM calls on this window thread, inside the event.
        let uri = unsafe { e.Request().map(|r| host::text(|p| r.Uri(p))).unwrap_or_default() };
        let Ok(parsed) = url::Url::parse(&uri) else { return };
        let path = parsed.path().to_string();
        if path == "/bloxkeep/captcha" {
            if let Ok(response) = host::response(env, Some(self.page.as_bytes()), 200, "OK", "Content-Type: text/html; charset=utf-8\r\nCache-Control: no-store") {
                // SAFETY: plain COM call.
                unsafe {
                    let _ = e.SetResponse(&response);
                }
            }
            return;
        }
        if !self.relay_human {
            return;
        }
        let Some(m) = FIRST_PARTY.captures(&path) else {
            // Not something this window knows how to serve; it goes to the network (and fails where the site is blocked).
            if self.unknown_paths.borrow_mut().insert(path.clone()) {
                log::note(&format!("Captcha page asked the site for {path}"));
            }
            return;
        };
        let app = format!("PX{}", &m["app"]);
        let query = parsed.query().map(|q| format!("?{q}")).unwrap_or_default();
        let rest = format!("{}{}", m.name("rest").map(|r| r.as_str()).unwrap_or(""), query);
        let target = match &m["kind"] {
            "init.js" => format!("https://client.px-cloud.net/{app}/main.min.js"),
            "xhr" => format!("https://collector-{}.px-cloud.net{rest}", app.to_lowercase()),
            _ => format!("https://captcha.px-cdn.net/{app}{rest}"),
        };
        let me = self.clone();
        let env = env.clone();
        host::spawn(async move { me.relay(env, e, target).await });
    }

    /// Passes one of HUMAN's first-party requests on to HUMAN's own host and hands the answer back to the page.
    async fn relay(self: Rc<Self>, env: ICoreWebView2Environment, e: ICoreWebView2WebResourceRequestedEventArgs, target: String) {
        // SAFETY: COM calls on this window thread.
        let deferral = unsafe { e.GetDeferral() };
        // What the request says, read here (the COM objects stay on this thread); sent from a thread of its own.
        let read: host::WinResult<(String, Option<Vec<u8>>, Vec<(String, String)>)> = (|| {
            // SAFETY: COM calls on this window thread.
            unsafe {
                let request = e.Request()?;
                let method = host::text(|p| request.Method(p));
                let body = request.Content().ok().map(|s| host::read_stream(&s));
                let mut headers = Vec::new();
                let iterator = request.Headers()?.GetIterator()?;
                while host::flag(|b| iterator.HasCurrentHeader(b)) {
                    let mut name = windows::core::PWSTR::null();
                    let mut value = windows::core::PWSTR::null();
                    iterator.GetCurrentHeader(&mut name, &mut value)?;
                    headers.push((webview2_com::take_pwstr(name), webview2_com::take_pwstr(value)));
                    if !host::flag(|b| iterator.MoveNext(b)) {
                        break;
                    }
                }
                Ok((method, body, headers))
            }
        })();
        let answer: Result<(i32, String, Vec<u8>, String), String> = match read {
            Err(err) => Err(err.message().to_string()),
            Ok((method, body, headers)) => {
                let to = target.clone();
                host::blocking(move || send(&method, &to, body, &headers)).await.unwrap_or_else(|| Err("relay thread ended".into()))
            }
        };
        match answer {
            Ok((status, reason, bytes, kind)) => {
                if !self.closing.get() {
                    if let Ok(response) = host::response(&env, Some(&bytes), status, &reason, &format!("Content-Type: {kind}\r\nCache-Control: no-store")) {
                        // SAFETY: plain COM call.
                        unsafe {
                            let _ = e.SetResponse(&response);
                        }
                    }
                }
            }
            Err(message) => {
                let host_name = url::Url::parse(&target).ok().and_then(|u| u.host_str().map(str::to_string)).unwrap_or_default();
                log::note(&format!("Captcha relay to {host_name} failed: {message}"));
                if !self.closing.get() {
                    if let Ok(response) = host::response(&env, None, 502, "Bad Gateway", "") {
                        // SAFETY: plain COM call.
                        unsafe {
                            let _ = e.SetResponse(&response);
                        }
                    }
                }
            }
        }
        if let Ok(deferral) = deferral {
            // SAFETY: plain COM call; the request is answered.
            unsafe {
                let _ = deferral.Complete();
            }
        }
    }

    fn on_page_message(self: &Rc<Self>, json: &str) {
        if self.closing.get() {
            return;
        }
        let Ok(m) = serde_json::from_str::<Value>(json) else { return };
        let Some(o) = m.as_object() else { return };
        let secs = self.clock.elapsed().as_secs_f64();
        if o.contains_key("ready") {
            self.slow.stop();
            if !self.ready_noted.get() {
                log::note(&format!("Captcha ready after {secs:.1} s"));
            }
            self.ready_noted.set(true);
        } else if let Some(note) = o.get("log") {
            // PORT: GetString() on a value that isn't a string threw in the C# (not caught); read as "" here.
            let note = note.as_str().unwrap_or("");
            log::note(&format!("Captcha: {note}"));
            if note == "press-and-hold rendered" && self.relay_human {
                let watch = self.person_watch.get().wrapping_add(1);
                self.person_watch.set(watch);
                let me = self.clone();
                host::spawn(async move { me.time_person_hold(watch).await });
            }
        } else if let Some(value) = o.get("token").and_then(Value::as_str).filter(|v| !v.is_empty()) {
            {
                let mut s = self.slot.lock().unwrap_or_else(|e| e.into_inner());
                s.token = Some(value.to_string());
                s.result = Some(DialogResult::Ok);
            }
            log::note(&format!("Captcha solved after {secs:.1} s"));
            // Told here, not by the hold's task: the window closes now and its thread may not run that task again.
            if self.auto_state.replace(0) == 2 {
                self.tell(AutoSolve::Solved);
            }
            host::close(self.hwnd);
        } else if let (Some(at), true) = (o.get("buttonAt"), self.relay_human) {
            let x = at.get("x").and_then(Value::as_i64).unwrap_or(0) as i32;
            let y = at.get("y").and_then(Value::as_i64).unwrap_or(0) as i32;
            let w = at.get("w").and_then(Value::as_i64).unwrap_or(0) as i32;
            let h = at.get("h").and_then(Value::as_i64).unwrap_or(0) as i32;
            self.button_at.set(Some((x, y)));
            self.page_size.set((w, h));
            if let Some(tx) = self.solve_trigger.borrow_mut().take() {
                let _ = tx.send((x, y));
            }
        } else if let Some(ok) = o.get("holdResult").and_then(Value::as_bool) {
            self.hold_done.set(Some(ok));
            if self.auto_state.get() == 1 {
                self.auto_state.set(if ok { 2 } else { 0 });
                // A first refusal is pressed once more (auto_solve_human): told only when the person takes over.
                if !ok && self.retries_left.get() == 0 {
                    self.tell(AutoSolve::Failed);
                }
            }
        } else if o.contains_key("puzzle") {
            // A new press-and-hold after one HUMAN took: Roblox wasn't satisfied.
            if self.auto_state.replace(0) == 2 {
                log::note("Captcha: Roblox asked for the hold again after it was taken; left for the person.");
                self.tell(AutoSolve::Failed);
            }
        } else if let Some(error) = o.get("error") {
            if self.auto_state.replace(0) != 0 {
                self.tell(AutoSolve::Failed);
            }
            self.slow.stop();
            let error = error.as_str().unwrap_or("");
            log::note(&format!("Captcha error: {error}"));
            if error == EXPIRED {
                // Nothing to solve here any more: closed, so whoever opened it can ask Roblox for a fresh puzzle.
                self.slot.lock().unwrap_or_else(|e| e.into_inner()).expired = true;
                host::close(self.hwnd);
            } else {
                self.say(&l::t("The puzzle couldn't load. Close this window and sign in again."));
            }
        }
    }

    /// Puts a message in place of the puzzle.
    fn say(&self, text: &str) {
        let core = self.web.borrow().as_ref().and_then(|w| w.core());
        if let Some(core) = core {
            // SAFETY: plain COM call on this window thread.
            unsafe {
                let _ = core.PostWebMessageAsJson(&HSTRING::from(json!({ "say": text }).to_string()));
            }
        }
    }

    fn on_form_closed(&self) {
        log::note(&format!("Captcha window: closed after {:.1} s.", self.clock.elapsed().as_secs_f32()));
        self.closing.set(true);
        self.slow.stop();
        self.slow.dispose();
        if let Some(web) = self.web.borrow_mut().take() {
            web.dispose();
        }
        if let Some(done) = self.done.borrow_mut().take() {
            let _ = done.send(());
        }
    }

    fn tell(&self, outcome: AutoSolve) {
        if let Some(tx) = &self.outcomes {
            let _ = tx.unbounded_send(outcome);
        }
    }

    /// The window as HUMAN's page can tell it: shown, hidden or minimised, in front or not.
    fn window_state(&self) -> String {
        let h = self.hwnd as HWND;
        // SAFETY: plain calls on this window's handle.
        let (front, shown, min) = unsafe { (GetForegroundWindow() == h, IsWindowVisible(h) != 0, IsIconic(h) != 0) };
        let how = if min { "minimised" } else if shown { "shown" } else { "hidden" };
        format!("a {how} window{}", if front { " in front" } else { " not in front" })
    }

    /// Times a hold the person does on the button HUMAN just drew: when the fill began, when it spanned the button and
    /// when HUMAN answered, set beside the machine's own holds in error.log. Waits out the machine's hold first; stops
    /// at an answer, a new button, the window closing or 3 minutes.
    async fn time_person_hold(self: Rc<Self>, watch: u32) {
        let shown = Instant::now();
        let gone = |me: &Self| me.closing.get() || me.person_watch.get() != watch;
        while self.auto_running.get() {
            if gone(&self) || shown.elapsed() > Duration::from_secs(30) {
                return;
            }
            captcha_sleep(200).await;
        }
        self.hold_done.set(None);
        let Some(core) = self.web.borrow().as_ref().and_then(|w| w.core()) else { return };
        let mut base: Option<(usize, f64)> = None;
        let (mut began, mut full, mut early): (Option<Instant>, Option<Instant>, u32) = (None, None, 0);
        loop {
            captcha_sleep(250).await;
            if gone(&self) || shown.elapsed() > Duration::from_secs(180) {
                return;
            }
            if let Some(ok) = self.hold_done.get() {
                let at = |t: Option<Instant>| t.map(|t| format!("{:.1} s", t.duration_since(shown).as_secs_f32())).unwrap_or_else(|| "not seen".into());
                log::note(&format!(
                    "Captcha: the person's hold: the fill began {} after the button showed and spanned it at {}; HUMAN answered {} after that ({}){}.",
                    at(began),
                    at(full),
                    full.map(|t| format!("{:.1} s", t.elapsed().as_secs_f32())).unwrap_or_else(|| "-".into()),
                    if ok { "passed" } else { "refused" },
                    if early > 0 { format!("; let go early {early} times") } else { String::new() },
                ));
                return;
            }
            let Some(b) = human_button(&core).await else { continue };
            let (spans0, partial0) = *base.get_or_insert((b.spans, b.partial));
            let running = b.partial > partial0 + 4.0;
            if full.is_none() && b.spans > spans0 {
                full = Some(Instant::now());
                began.get_or_insert(Instant::now());
            } else if began.is_none() && running {
                began = Some(Instant::now());
            } else if began.is_some() && full.is_none() && !running {
                // The fill ran back: let go before it spanned the button.
                early += 1;
                began = None;
            }
        }
    }

    /// Moves in on the button along a curved path, holds it until its fill spans it, lets go, and waits for the page's
    /// own `_pxOnCaptchaSuccess` callback. A refused hold is pressed once more on the button HUMAN draws next (a person
    /// who was refused passed on that next one); refused again, the person takes over.
    async fn auto_solve_human(self: Rc<Self>, rx: oneshot::Receiver<(i32, i32)>) {
        // The button showed. With no button within 60 s (the page never got that far), nothing is pressed.
        let first = futures::future::select(rx, Box::pin(captcha_sleep(60_000))).await;
        let futures::future::Either::Left((Ok(_), _)) = first else {
            if !self.closing.get() {
                log::note("Captcha: no button to press within 60 s; left for the person.");
                self.tell(AutoSolve::NoResult);
            }
            return;
        };
        let mut rng = CaptchaRng::new(self.hwnd as u64 ^ (self.clock.elapsed().as_nanos() as u64));
        let mut first_press = true;
        loop {
            // HUMAN's buttons drawn so far: a refusal is followed by a new one.
            let drawn = self.person_watch.get();
            let Some(ok) = self.press_hold(&mut rng, first_press).await else { return };
            first_press = false;
            match ok {
                Some(true) => {
                    // Roblox's answer: the window closes on a solve, `auto_state` drops to 0 on a refusal.
                    let asked = Instant::now();
                    while !self.closing.get() && self.auto_state.get() == 2 && asked.elapsed() < Duration::from_secs(15) {
                        captcha_sleep(200).await;
                    }
                    if !self.closing.get() && self.auto_state.replace(0) == 2 {
                        log::note("Captcha: no answer from Roblox 15 s after the hold; left for the person.");
                        self.tell(AutoSolve::NoResult);
                    }
                }
                Some(false) if self.retries_left.get() > 0 => {
                    self.retries_left.set(0);
                    log::note("Captcha: hold refused; pressing once more on the button HUMAN draws next.");
                    // HUMAN draws its button again a few seconds after a refusal.
                    let asked = Instant::now();
                    while self.person_watch.get() == drawn {
                        if self.closing.get() {
                            return;
                        }
                        if asked.elapsed() >= Duration::from_secs(15) {
                            log::note("Captcha: no new button 15 s after the refusal; left for the person.");
                            self.tell(AutoSolve::Failed);
                            return;
                        }
                        captcha_sleep(200).await;
                    }
                    // A person reads "That didn't work" before reaching for it again.
                    captcha_sleep(800 + rng.next_range(0, 1200) as u32).await;
                    continue;
                }
                // Told as Failed when the answer came (see holdResult).
                Some(false) => log::note("Captcha: hold refused again; left for the person."),
                None => {
                    self.auto_state.set(0);
                    log::note("Captcha: no answer from HUMAN 10 s after letting go; left for the person.");
                    self.tell(AutoSolve::NoResult);
                }
            }
            return;
        }
    }

    /// One press of HUMAN's button: reaches for it, holds it until its fill spans it and a little more, lets go, and
    /// waits up to 10 s for HUMAN's answer (`None` inside: no answer). `None`: nothing pressed or the window closed.
    /// `first`: the first press tells the core the hold is being pressed by itself.
    async fn press_hold(&self, rng: &mut CaptchaRng, first: bool) -> Option<Option<bool>> {
        // A person sees the button before reaching for it.
        captcha_sleep(700 + rng.next_range(0, 1100) as u32).await;
        if self.closing.get() {
            return None;
        }
        // Where the button is now (the window may have been resized meanwhile).
        let Some((cx, cy)) = self.button_at.get() else { return None };
        let Some(core) = self.web.borrow().as_ref().and_then(|w| w.core()) else {
            log::note("Captcha: the page's browser wasn't there to press in; left for the person.");
            self.tell(AutoSolve::NoResult);
            return None;
        };
        let (w, h) = self.page_size.get();
        // HUMAN's own button (role=button, in a frame and closed parts the page can't reach), found as DevTools sees it.
        let found = human_button(&core).await;
        let base_partial = found.as_ref().map(|b| b.partial).unwrap_or(0.0);
        let (cx, cy, spans_before) = match found {
            Some(b) => {
                log::note(&format!(
                    "Captcha: HUMAN's button found, {:.0}×{:.0} at {:.0},{:.0}, {} of its parts span it.",
                    b.w, b.h, b.x, b.y, b.spans
                ));
                ((b.x + b.w / 2.0) as i32, (b.y + b.h / 2.0) as i32, Some(b.spans))
            }
            None => {
                log::note("Captcha: HUMAN's button not found through DevTools; pressing the middle of its box.");
                (cx, cy, None)
            }
        };
        // Where it presses and in what, so a press that lands wrong shows in error.log (no account in it).
        log::note(&format!("Captcha: pressing the press-and-hold for the person at {cx},{cy} on a {w}×{h} page."));
        // What HUMAN may weigh on this side, so refusals can be set beside passes: the window's state, the profile's age.
        let profile = self.profile_dir.borrow().as_ref().map(|d| CaptchaForm::profile_age(d)).unwrap_or_else(|| "no profile".into());
        log::note(&format!("Captcha: pressing in {}; profile {profile}.", self.window_state()));
        if first {
            self.tell(AutoSolve::Started);
        }
        let mouse = |kind: &str, x: f64, y: f64, held: bool| page_mouse(&core, kind, x, y, held);

        // Idle behavior before heading for the button: the sensor watches from the moment it loads, and a cursor that
        // only appears when the button does is a sign of a script. Mouse moves, a small scroll, and a stray keypress
        // give it the kind of input a person leaves while reading a page.
        let mut idle_x = rng.next_f64() * w.max(1) as f64;
        let mut idle_y = rng.next_f64() * h.max(1) as f64;
        for _ in 0..(3 + rng.next_range(0, 4)) {
            if self.closing.get() { return None; }
            let dx = (rng.next_f64() - 0.5) * 60.0;
            let dy = (rng.next_f64() - 0.5) * 40.0;
            idle_x = (idle_x + dx).clamp(10.0, (w - 10).max(11) as f64);
            idle_y = (idle_y + dy).clamp(10.0, (h - 10).max(11) as f64);
            mouse("mouseMoved", idle_x, idle_y, false);
            captcha_sleep(40 + rng.next_range(0, 80) as u32).await;
        }
        // A small scroll, as if reading the page.
        devtools(&core, "Input.dispatchMouseEvent", json!({
            "type": "mouseWheel", "x": idle_x, "y": idle_y, "deltaX": 0, "deltaY": 60 + rng.next_range(0, 80) as i32,
            "pointerType": "mouse"
        })).await;
        captcha_sleep(200 + rng.next_range(0, 300) as u32).await;
        // A stray Tab press: the sensor sees diverse input types.
        devtools(&core, "Input.dispatchKeyEvent", json!({ "type": "keyDown", "key": "Tab", "code": "Tab", "windowsVirtualKeyCode": 9 })).await;
        captcha_sleep(50 + rng.next_range(0, 60) as u32).await;
        devtools(&core, "Input.dispatchKeyEvent", json!({ "type": "keyUp", "key": "Tab", "code": "Tab", "windowsVirtualKeyCode": 9 })).await;
        captcha_sleep(100 + rng.next_range(0, 300) as u32).await;

        // Approach from a random point nearby along a curve, like a hand reaching for the button rather than a cursor
        // teleporting onto it. Right-handed by default (70 % of users): the bezier is biased to swing in from upper-left
        // with a slight rightward hook.
        let righty = rng.next_f64() < 0.7;
        let angle = rng.next_f64() * std::f64::consts::TAU;
        let radius = 90.0 + rng.next_f64() * 90.0;
        let sx = (cx as f64 + angle.cos() * radius).clamp(20.0, (w - 20).max(21) as f64);
        let sy = (cy as f64 + angle.sin() * radius).clamp(20.0, (h - 20).max(21) as f64);
        let hook = if righty { 1.0 } else { -1.0 };
        let c1x = sx + (cx as f64 - sx) * 0.3 + rng.gaussian() * 18.0 + hook * 10.0;
        let c1y = sy + (cy as f64 - sy) * 0.3 + rng.gaussian() * 14.0;
        let c2x = sx + (cx as f64 - sx) * 0.7 + rng.gaussian() * 20.0 - hook * 8.0;
        let c2y = sy + (cy as f64 - sy) * 0.7 + rng.gaussian() * 16.0;
        let steps = 20 + rng.next_range(0, 10);
        for i in 1..=steps {
            if self.closing.get() { return None; }
            let e = ease_in_out(i as f64 / steps as f64);
            let (bx, by) = cubic_bezier(sx, sy, c1x, c1y, c2x, c2y, cx as f64, cy as f64, e);
            let jx = bx + rng.gaussian() * 0.6;
            let jy = by + rng.gaussian() * 0.5;
            mouse("mouseMoved", jx, jy, false);
            // Variable timing peaks around 10 ms, tails out to 30-50 ms occasionally (mid-course corrections).
            let base = (8.0 + rng.gaussian().abs() * 6.0).min(30.0) as u32;
            let delay = if rng.next_range(0, 10) == 0 { base + 15 + rng.next_range(0, 25) as u32 } else { base };
            captcha_sleep(delay).await;
        }
        // Overshoot + correction (60 % of attempts): a hand often shoots a few pixels past the target, catches it, drifts
        // back. The sensor sees two direction changes and a deceleration, like a real arm.
        if rng.next_f64() < 0.6 {
            let osx = cx as f64 + rng.gaussian() * 5.0;
            let osy = cy as f64 + rng.gaussian() * 4.0;
            mouse("mouseMoved", osx, osy, false);
            captcha_sleep(30 + rng.next_range(0, 50) as u32).await;
            // Short correction back toward centre.
            for _ in 0..(2 + rng.next_range(0, 3)) {
                let bx = cx as f64 + rng.gaussian() * 1.5;
                let by = cy as f64 + rng.gaussian() * 1.2;
                mouse("mouseMoved", bx, by, false);
                captcha_sleep(15 + rng.next_range(0, 20) as u32).await;
            }
        }
        if self.closing.get() { return None; }

        // Pre-click micro-stop: a short pause just before pressing, as the hand settles on the target.
        captcha_sleep(80 + rng.next_range(0, 160) as u32).await;
        // Press slightly off the exact centre, like a real click, then hold.
        let px = cx + rng.next_range(-5, 5);
        let py = cy + rng.next_range(-5, 5);
        self.hold_done.set(None);
        self.auto_state.set(1);
        captcha_sleep(80 + rng.next_range(0, 160) as u32).await;
        mouse("mousePressed", px as f64, py as f64, true);

        // HUMAN scores the hold when it is let go: hold until the button's fill spans it, then a few seconds more.
        // With the fill out of sight, a person's few seconds; a fill not full 15 s in is let go.
        let unseen_hold = Duration::from_millis(4000 + rng.next_range(0, 4000) as u64);
        let after_full = Duration::from_millis(2500 + rng.next_range(0, 2500) as u64);
        let (mut hx, mut hy) = (px as f64, py as f64);
        let held = Instant::now();
        let (mut fill_began, mut filled_at): (Option<Instant>, Option<Instant>) = (None, None);
        let why = loop {
            // A hand's small tremor while it holds.
            captcha_sleep(80 + rng.next_range(0, 170) as u32).await;
            if self.closing.get() {
                return None;
            }
            if self.hold_done.get().is_some() {
                break "HUMAN answered while held";
            }
            match spans_before {
                // The fill is the part that grows to the button's width: one more part spanning it is a full button.
                Some(before) => {
                    if let Some(now) = human_button(&core).await {
                        if fill_began.is_none() && (now.partial > base_partial + 4.0 || now.spans > before) {
                            fill_began = Some(Instant::now());
                        }
                        if now.spans > before && filled_at.is_none() {
                            filled_at = Some(Instant::now());
                        }
                    }
                    // A person's hold that passed a long fill went on about 4.7 s past the full button, where the
                    // machine's refused ones let go within half a second: hold on a few seconds more, still trembling.
                    if filled_at.is_some_and(|t| t.elapsed() >= after_full) {
                        break "the button filled, held on a little";
                    }
                }
                None if held.elapsed() >= unseen_hold => break "the fill can't be seen, a person's few seconds",
                None => {}
            }
            if filled_at.is_none() && held.elapsed() >= Duration::from_secs(15) {
                break "the button not full 15 s in";
            }
            // Variable dwell: 30 % of ticks hold completely still (hand resting), the rest tremor Gaussian ±1 px toward
            // the press point rather than wandering off (a real grip pulls back to centre).
            if rng.next_f64() > 0.3 {
                let pull_x = (px as f64 - hx) * 0.15;
                let pull_y = (py as f64 - hy) * 0.15;
                hx = (hx + pull_x + rng.gaussian() * 0.7).clamp(px as f64 - 3.0, px as f64 + 3.0);
                hy = (hy + pull_y + rng.gaussian() * 0.5).clamp(py as f64 - 2.5, py as f64 + 2.5);
                mouse("mouseMoved", hx, hy, true);
            }
        };
        mouse("mouseReleased", hx, hy, false);
        // A hand lifting drifts the cursor a few pixels.
        for _ in 0..(2 + rng.next_range(0, 3)) {
            captcha_sleep(15 + rng.next_range(0, 25) as u32).await;
            hx += (rng.next_f64() - 0.5) * 4.0;
            hy += (rng.next_f64() - 0.3) * 3.0;
            mouse("mouseMoved", hx, hy, false);
        }
        let since = |t: Option<Instant>| t.map(|t| format!("{:.1} s", t.duration_since(held).as_secs_f32())).unwrap_or_else(|| "not seen".into());
        log::note(&format!(
            "Captcha: let go after {:.1} s ({why}); the fill began {} into the hold and spanned the button {} in; let go {} after that.",
            held.elapsed().as_secs_f32(),
            since(fill_began),
            since(filled_at),
            filled_at.map(|t| format!("{:.2} s", t.elapsed().as_secs_f32())).unwrap_or_else(|| "-".into()),
        ));

        // HUMAN's answer comes after the release.
        let released = Instant::now();
        let ok = loop {
            if self.closing.get() {
                return None;
            }
            if let Some(ok) = self.hold_done.take() {
                break Some(ok);
            }
            if released.elapsed() >= Duration::from_secs(10) {
                break None;
            }
            captcha_sleep(150).await;
        };
        if ok == Some(true) {
            log::note(&format!("Captcha: hold taken {:.1} s after letting go.", released.elapsed().as_secs_f32()));
        }
        Some(ok)
    }
}

/// HUMAN's press-and-hold button as DevTools sees it, in the page's CSS pixels, and how many of its parts span it.
struct HumanButton {
    x: f64,
    y: f64,
    w: f64,
    h: f64,
    spans: usize,
    /// The widths of its parts that don't span it, added up: it grows as the fill runs across the button.
    partial: f64,
}

/// One DevTools call into the page, answered as JSON.
async fn devtools(core: &ICoreWebView2, method: &str, params: Value) -> Option<Value> {
    let (tx, rx) = oneshot::channel::<Option<Value>>();
    let handler = CallDevToolsProtocolMethodCompletedHandler::create(Box::new(move |result, answer| {
        let _ = tx.send(result.ok().and_then(|()| serde_json::from_str(&answer).ok()));
        Ok(())
    }));
    // SAFETY: a COM call on the thread that made the WebView; the answer comes through the handler.
    unsafe { core.CallDevToolsProtocolMethod(&HSTRING::from(method), &HSTRING::from(params.to_string()), &handler) }.ok()?;
    rx.await.ok().flatten()
}

/// The content box of a DevTools node, or None when it has none worth pressing (hidden decoys have none).
async fn node_box(core: &ICoreWebView2, node: i64) -> Option<(f64, f64, f64, f64)> {
    let model = devtools(core, "DOM.getBoxModel", json!({ "nodeId": node })).await?;
    let q: Vec<f64> = model["model"]["content"].as_array()?.iter().filter_map(Value::as_f64).collect();
    let (w, h) = (q.get(2)? - q.first()?, q.get(5)? - q.get(1)?);
    (w >= 4.0 && h >= 4.0).then_some((q[0], q[1], w, h))
}

/// The role=button inside #px-captcha, through frames and closed shadow roots (DOM.getDocument with pierce), as the
/// public press-and-hold solvers find it.
async fn human_button(core: &ICoreWebView2) -> Option<HumanButton> {
    let doc = devtools(core, "DOM.getDocument", json!({ "depth": -1, "pierce": true })).await?;
    let mut found = Vec::new();
    let mut stack: Vec<(&Value, bool)> = vec![(&doc["root"], false)];
    while let Some((node, inside)) = stack.pop() {
        let attrs: Vec<&str> = node["attributes"].as_array().map(|a| a.iter().filter_map(Value::as_str).collect()).unwrap_or_default();
        let attr = |name: &str| attrs.chunks(2).find(|p| p[0] == name).and_then(|p| p.get(1).copied());
        let inside = inside || attr("id") == Some("px-captcha");
        if inside && attr("role") == Some("button") {
            if let Some(id) = node["nodeId"].as_i64() {
                found.push(id);
            }
        }
        let mut kids: Vec<&Value> = Vec::new();
        for key in ["shadowRoots", "children"] {
            if let Some(list) = node[key].as_array() {
                kids.extend(list.iter());
            }
        }
        if node["contentDocument"].is_object() {
            kids.push(&node["contentDocument"]);
        }
        stack.extend(kids.into_iter().rev().map(|k| (k, inside)));
    }
    for id in found {
        let Some((x, y, w, h)) = node_box(core, id).await else { continue };
        let parts = devtools(core, "DOM.querySelectorAll", json!({ "nodeId": id, "selector": "div" })).await;
        let (mut spans, mut partial) = (0, 0.0);
        for part in parts.as_ref().and_then(|p| p["nodeIds"].as_array()).into_iter().flatten().filter_map(Value::as_i64) {
            match node_box(core, part).await {
                Some((_, _, pw, _)) if pw >= w - 1.0 => spans += 1,
                Some((_, _, pw, _)) => partial += pw,
                None => {}
            }
        }
        return Some(HumanButton { x, y, w, h, spans, partial });
    }
    None
}

/// One mouse step into the page through WebView2's own DevTools door (Input.dispatchMouseEvent), in the page's CSS
/// pixels. Window messages posted to the browser's input window reached the page as hover only (no pointerdown,
/// the pointer snapped back to where the real cursor was); this goes in as real input, without the system mouse or
/// the window's focus.
fn page_mouse(core: &ICoreWebView2, kind: &str, x: f64, y: f64, held: bool) {
    let mut params = json!({
        "type": kind,
        "x": x,
        "y": y,
        "button": if kind == "mouseMoved" && !held { "none" } else { "left" },
        "buttons": if held { 1 } else { 0 },
        "clickCount": if kind == "mouseMoved" { 0 } else { 1 },
        "pointerType": "mouse",
    });
    // A pressed mouse button reads as pressure ~0.5 to a page; without force a DevTools press reads 0.
    // Real values vary with the grip and the surface — two sine waves at different phases widen the range (~0.35-0.70)
    // without any truly random noise (the same cursor position always reads the same pressure, like a real sensor).
    if held {
        let a = (x * 7.0 + y * 3.0).sin();
        let b = (x * 2.3 - y * 5.7).sin();
        params["force"] = json!(0.5 + a * 0.12 + b * 0.08);
    }
    let params = params.to_string();
    let kind = kind.to_string();
    let handler = CallDevToolsProtocolMethodCompletedHandler::create(Box::new(move |result, _answer| {
        if let Err(e) = result {
            log::note(&format!("Captcha: the browser refused a {kind} ({e})."));
        }
        Ok(())
    }));
    // SAFETY: a COM call on the thread that made the WebView; the answer comes through the handler.
    if let Err(e) = unsafe { core.CallDevToolsProtocolMethod(&HSTRING::from("Input.dispatchMouseEvent"), &HSTRING::from(params), &handler) } {
        log::note(&format!("Captcha: couldn't send a mouse step to the page ({e})."));
    }
}

pub(crate) struct CaptchaRng(u64);

impl CaptchaRng {
    pub(crate) fn new(seed: u64) -> Self {
        CaptchaRng(seed ^ 0x9e37_79b9_7f4a_7c15)
    }

    fn next_u64(&mut self) -> u64 {
        self.0 = self.0.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
        self.0
    }

    pub(crate) fn next_f64(&mut self) -> f64 {
        (self.next_u64() >> 11) as f64 / (1u64 << 53) as f64
    }

    pub(crate) fn next_range(&mut self, lo: i32, hi: i32) -> i32 {
        lo + (self.next_f64() * (hi - lo + 1) as f64) as i32
    }

    /// Standard-normal (mean 0, stdev 1) via Box-Muller: a hand's tremor is bell-shaped, not uniform.
    pub(crate) fn gaussian(&mut self) -> f64 {
        let u1 = (self.next_f64()).max(f64::MIN_POSITIVE);
        let u2 = self.next_f64();
        (-2.0 * u1.ln()).sqrt() * (std::f64::consts::TAU * u2).cos()
    }
}

pub(crate) fn ease_in_out(t: f64) -> f64 {
    if t < 0.5 { 4.0 * t * t * t } else { 1.0 - (-2.0 * t + 2.0).powi(3) / 2.0 }
}

pub(crate) fn cubic_bezier(x0: f64, y0: f64, x1: f64, y1: f64, x2: f64, y2: f64, x3: f64, y3: f64, t: f64) -> (f64, f64) {
    let mt = 1.0 - t;
    let x = mt * mt * mt * x0 + 3.0 * mt * mt * t * x1 + 3.0 * mt * t * t * x2 + t * t * t * x3;
    let y = mt * mt * mt * y0 + 3.0 * mt * mt * t * y1 + 3.0 * mt * t * t * y2 + t * t * t * y3;
    (x, y)
}

async fn captcha_sleep(ms: u32) {
    let (tx, rx) = oneshot::channel::<()>();
    host::once(ms, move || { let _ = tx.send(()); });
    let _ = rx.await;
}

/// The relay's request, as HttpClient sent it: the page's headers but Host and Content-Length, its body (with its
/// Content-Type) when it had one. Any answer from the host is passed on, an error status too.
fn send(method: &str, target: &str, body: Option<Vec<u8>>, headers: &[(String, String)]) -> Result<(i32, String, Vec<u8>, String), String> {
    let mut req = RELAY.request(method, target);
    let mut content_type = None;
    for (key, value) in headers {
        if key.eq_ignore_ascii_case("Content-Type") {
            content_type = Some(value.clone());
        } else if key.eq_ignore_ascii_case("Cookie") || key.eq_ignore_ascii_case("Cookies") {
            // Only HUMAN's own cookies go on to HUMAN: the page's other roblox.com cookies stay here (the C# app sent
            // them all; HUMAN's own enforcers drop the Cookie header as sensitive, so this is no less than they send).
            if let Some(px) = px_cookies(value) {
                req = req.set("Cookie", &px);
            }
        } else if key.eq_ignore_ascii_case("Accept-Encoding") {
            // Not the page's ("gzip, deflate, br, zstd"): ureq undoes only gzip, so a brotli answer reached the page
            // still packed and without its Content-Encoding (HttpClient undid them all). ureq asks for gzip itself.
        } else if !key.eq_ignore_ascii_case("Host") && !key.eq_ignore_ascii_case("Content-Length") {
            req = req.set(key, value);
        }
    }
    let result = match body {
        Some(body) => {
            if let Some(kind) = &content_type {
                req = req.set("Content-Type", kind);
            }
            req.send_bytes(&body)
        }
        None => req.call(),
    };
    let res = match result {
        Ok(res) => res,
        Err(ureq::Error::Status(_, res)) => res,
        Err(e) => return Err(e.to_string()),
    };
    let status = res.status() as i32;
    let reason = res.status_text().to_string();
    let kind = res.header("Content-Type").unwrap_or("application/octet-stream").to_string();
    let mut bytes = Vec::new();
    res.into_reader().read_to_end(&mut bytes).map_err(|e| e.to_string())?;
    Ok((status, reason, bytes, kind))
}

/// The cookies of a Cookie header that are HUMAN's own (_px…, pxcts), none when there are none.
pub(crate) fn px_cookies(header: &str) -> Option<String> {
    let kept: Vec<&str> = header
        .split(';')
        .map(str::trim)
        .filter(|c| {
            let name = c.split('=').next().unwrap_or_default().trim();
            name.starts_with("_px") || name == "pxcts"
        })
        .collect();
    (!kept.is_empty()).then(|| kept.join("; "))
}

/// JsonSerializer.Serialize(s) with its default encoder: a JS string literal, everything outside printable ASCII and
/// the HTML-sensitive characters written as \uXXXX (safe inside a <script>).
fn js(s: &str) -> String {
    let mut out = String::from("\"");
    for unit in s.encode_utf16() {
        match unit {
            0x22 => out.push_str("\\u0022"),
            0x5C => out.push_str("\\\\"),
            0x0A => out.push_str("\\n"),
            0x0D => out.push_str("\\r"),
            0x09 => out.push_str("\\t"),
            0x08 => out.push_str("\\b"),
            0x0C => out.push_str("\\f"),
            0x3C | 0x3E | 0x26 | 0x27 | 0x2B | 0x60 => out.push_str(&format!("\\u{unit:04X}")),
            u if !(0x20..0x7F).contains(&u) => out.push_str(&format!("\\u{u:04X}")),
            u => out.push(u as u8 as char),
        }
    }
    out.push('"');
    out
}

/// WebUtility.HtmlEncode.
fn esc(s: &str) -> String {
    let mut out = String::new();
    for c in s.chars() {
        match c {
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            '&' => out.push_str("&amp;"),
            '\'' => out.push_str("&#39;"),
            c if ('\u{A0}'..='\u{FF}').contains(&c) || c as u32 > 0xFFFF => out.push_str(&format!("&#{};", c as u32)),
            c => out.push(c),
        }
    }
    out
}

/// Uri.EscapeDataString: all but the unreserved characters percent-encoded.
fn escape_data_string(s: &str) -> String {
    const SET: &percent_encoding::AsciiSet = &percent_encoding::NON_ALPHANUMERIC.remove(b'-').remove(b'_').remove(b'.').remove(b'~');
    percent_encoding::utf8_percent_encode(s, SET).to_string()
}

fn lang() -> &'static str {
    match crate::lang::known(&l::language()) {
        // (Arkose names Brazilian Portuguese so.)
        "pt" => "pt-br",
        code => code,
    }
}

fn hex(c: Color) -> String {
    format!("#{:02x}{:02x}{:02x}", c.r, c.g, c.b)
}

/// The page around the puzzle, in the app's theme.
fn style() -> String {
    let t = themes::current();
    fill(STYLE, &[("BACKGROUND", hex(t.background)), ("TEXT2", hex(t.text2)), ("TEXT", hex(t.text))])
}

/// The C#'s interpolated raw strings: each %%NAME%% of the template replaced by its value in one pass, so a value (a
/// blob from Roblox) is never read again as a template.
fn fill(template: &str, values: &[(&str, String)]) -> String {
    let mut out = String::with_capacity(template.len() + 1024);
    let mut rest = template;
    while let Some(start) = rest.find("%%") {
        out.push_str(&rest[..start]);
        let after = &rest[start + 2..];
        match after.find("%%").map(|end| (&after[..end], end)) {
            Some((name, end)) if values.iter().any(|(n, _)| *n == name) => {
                let value = &values.iter().find(|(n, _)| *n == name).expect("found above").1;
                out.push_str(value);
                rest = &after[end + 2..];
            }
            _ => {
                out.push_str("%%");
                rest = after;
            }
        }
    }
    out.push_str(rest);
    out
}

const STYLE: &str = r#"html, body { margin: 0; height: 100%; background: %%BACKGROUND%%; color: %%TEXT2%%; font: 14px/1.5 "Segoe UI", system-ui, sans-serif; }
#msg { position: fixed; inset: 0; display: grid; place-items: center; padding: 24px; text-align: center; }
#msg > div { width: min(340px, 100%); }
#px-captcha { margin-top: 16px; }
button { margin-top: 14px; height: 38px; padding: 0 18px; border: 0; border-radius: 11px; background: %%TEXT%%; color: %%BACKGROUND%%; font: 600 13.5px "Segoe UI", sans-serif; cursor: pointer; }
[hidden] { display: none !important; }"#;

fn arkose_page(public_key: &str, blob: &str) -> String {
    fill(
        ARKOSE,
        &[
            ("LANG_ATTR", lang().to_string()),
            ("STYLE", style()),
            ("LOADING", esc(&l::t("Loading the puzzle…"))),
            ("AGAIN", esc(&l::t("Show the puzzle again"))),
            ("BLOB", js(blob)),
            ("LANG", js(lang())),
            ("CLOSED", js(&l::t("The puzzle was closed."))),
            ("KEY", escape_data_string(public_key)),
        ],
    )
}

const ARKOSE: &str = r#"<!doctype html>
<html lang="%%LANG_ATTR%%">
<head>
<meta charset="utf-8">
<meta name="viewport" content="width=device-width, initial-scale=1">
<title>Captcha</title>
<style>%%STYLE%%</style>
</head>
<body>
<div id="msg"><div><div id="text">%%LOADING%%</div><button id="again" hidden>%%AGAIN%%</button></div></div>
<script>
  const post = m => window.chrome.webview.postMessage(m);
  const text = document.getElementById('text'), again = document.getElementById('again');
  let enforcement = null;
  window.chrome.webview.addEventListener('message', e => { if (e.data && e.data.say) { text.textContent = e.data.say; again.hidden = true; } });
  again.onclick = () => { again.hidden = true; enforcement && enforcement.run(); };
  window.setupEnforcement = e => {
    enforcement = e;
    e.setConfig({
      data: { blob: %%BLOB%% },
      language: %%LANG%%,
      onReady: () => { post({ ready: true }); text.textContent = ''; e.run(); },
      onHide: () => { text.textContent = %%CLOSED%%; again.hidden = false; },
      onCompleted: r => post({ token: r.token }),
      onError: r => post({ error: String((r && r.error && r.error.error) || 'unknown') }),
    });
  };
</script>
<script src="https://arkoselabs.roblox.com/v2/%%KEY%%/api.js" data-callback="setupEnforcement" async defer></script>
</body>
</html>"#;

/// Mirrors roblox.com's captchav2 flow (Challenge.js, Oct 2026): load HUMAN's sensor, wait briefly for its _px3 cookie,
/// POST {challenge_id} to /v2/captcha. 200 carries the redemption token; 403 the puzzle (window._px* settings and a
/// block script), after which HUMAN calls _pxOnCaptchaSuccess and the POST is sent again.
fn human_page(api_base: &str, challenge_id: &str) -> String {
    let t = themes::current();
    fill(
        HUMAN,
        &[
            ("LANG_ATTR", lang().to_string()),
            ("STYLE", style()),
            ("LOADING_HTML", esc(&l::t("Loading the puzzle…"))),
            ("TRY_AGAIN", esc(&l::t("Try again"))),
            ("API", js(&format!("{api_base}/v2/captcha"))),
            ("CHALLENGE", js(challenge_id)),
            ("LOADING", js(&l::t("Loading the puzzle…"))),
            ("SURFACE", hex(t.surface)),
            ("TEXT", hex(t.text)),
            ("PRESS", js(&l::t("Press and hold"))),
            ("CHECKING", js(&l::t("Checking…"))),
            ("FAILED", js(&l::t("That didn't work. Try again."))),
            ("HOLD", js(&l::t("Press and hold the button until it fills up."))),
        ],
    )
}

const HUMAN: &str = r#"<!doctype html>
<html lang="%%LANG_ATTR%%">
<head>
<meta charset="utf-8">
<meta name="viewport" content="width=device-width, initial-scale=1">
<title>Captcha</title>
<style>%%STYLE%%</style>
</head>
<body>
<div id="msg"><div><div id="text">%%LOADING_HTML%%</div><div id="px-captcha"></div><button id="again" hidden>%%TRY_AGAIN%%</button></div></div>
<script>
  const API = %%API%%, CHALLENGE = %%CHALLENGE%%;
  const SENSOR = 'https://client.px-cloud.net/PXbf8PROpW/main.min.js';
  const post = m => window.chrome.webview.postMessage(m);
  const log = t => post({ log: t });
  const text = document.getElementById('text'), again = document.getElementById('again');
  const sleep = ms => new Promise(r => setTimeout(r, ms));
  let csrf = '', busy = false;
  window.chrome.webview.addEventListener('message', e => { if (e.data && e.data.say) { text.textContent = e.data.say; again.hidden = true; } });
  again.onclick = () => { again.hidden = true; text.textContent = %%LOADING%%; attempt(); };

  const loadScript = (id, src) => new Promise(done => {
    document.getElementById(id)?.remove();
    const s = document.createElement('script');
    s.id = id; s.src = src; s.async = true;
    s.onload = () => done(true); s.onerror = () => done(false);
    document.head.appendChild(s);
  });
  const hasPx3 = () => document.cookie.split('; ').some(c => c.startsWith('_px3='));

  async function submit() {
    for (let i = 0; i < 3; i++) {
      const headers = { 'Content-Type': 'application/json', 'Accept': 'application/json' };
      if (csrf) headers['x-csrf-token'] = csrf;
      const r = await fetch(API, { method: 'POST', credentials: 'include', headers, body: JSON.stringify({ challenge_id: CHALLENGE }) });
      let body = null;
      try { body = await r.json(); } catch {}
      const fresh = r.headers.get('x-csrf-token');
      const block = body && (body.appId ? body : body.data && body.data.appId ? body.data : null);
      if (r.status === 403 && fresh && fresh !== csrf && !block) { csrf = fresh; continue; }
      return { status: r.status, body, block };
    }
    return { status: 0, body: null, block: null };
  }

  function show(b) {
    window._pxAppId = b.appId; window._pxJsClientSrc = b.jsClientSrc; window._pxFirstPartyEnabled = b.firstPartyEnabled === true;
    window._pxVid = b.vid; window._pxUuid = b.uuid; window._pxHostUrl = b.hostUrl;
    if (typeof b.blockedUrl === 'string') window._pxBlockedUrl = b.blockedUrl;
    window['_' + b.appId] = { challenge: {
      view: { width: '100%', height: 48, backgroundColor: '%%SURFACE%%', fillColor: '#22c55e', borderColor: '%%SURFACE%%', borderWidth: 0,
        innerMargin: 0, textColor: '%%TEXT%%', borderRadius: 12, textFont: 'Segoe UI, sans-serif', texSize: 14, fontWeight: 600,
        textTransform: 'none', animation: false },
      translation: { default: { btn: %%PRESS%% } },
      context: { failed: { color: 'transparent', fontSize: '0px' } },
    } };
    window[b.appId + '_asyncInit'] = px => px.Events.on('captcha', ev => {
      log('press-and-hold ' + ev);
    });
    window._pxOnCaptchaSuccess = ok => {
      post({ holdResult: !!ok });
      if (ok) { text.textContent = %%CHECKING%%; attempt(); }
      else { text.textContent = %%FAILED%%; again.hidden = false; }
    };
    text.textContent = %%HOLD%%;
    post({ ready: true });
    post({ puzzle: true });
    loadScript('captcha-v2-block-script', b.blockScript).then(ok => {
      if (!ok) { post({ error: 'block script failed to load' }); return; }
      // HUMAN draws its button in #px-captcha (a button, or a frame holding one); its middle is where a hand would
      // press. Told again whenever it moves (the window resized, moved to another screen), so the press lands on it.
      const box = document.getElementById('px-captcha');
      // The rect of what to press, in this page's pixels (the core finds HUMAN's own button through DevTools; this only says it showed).
      const pressRect = () => {
        const e = [...box.querySelectorAll('button, iframe, [role=button]')]
          .find(e => { const r = e.getBoundingClientRect(); return r.width >= 20 && r.height >= 20; }) || box;
        const r = e.getBoundingClientRect();
        return { left: r.left, top: r.top, width: r.width, height: r.height, what: e === box ? 'box' : e.tagName.toLowerCase() };
      };
      let last = '';
      const report = () => {
        const r = pressRect();
        if (r.width < 20 || r.height < 20) return;
        const at = { x: Math.round(r.left + r.width / 2), y: Math.round(r.top + r.height / 2), w: innerWidth, h: innerHeight };
        const key = at.x + ',' + at.y + ' ' + r.what;
        if (key !== last) {
          last = key;
          post({ buttonAt: at });
        }
      };
      new ResizeObserver(report).observe(box);
      new MutationObserver(report).observe(box, { childList: true, subtree: true });
      window.addEventListener('resize', report);
      report();
    });
  }

  async function attempt() {
    if (busy) return;
    busy = true;
    try {
      const r = await submit();
      log('v2/captcha HTTP ' + r.status + ', fields ' + (r.body ? Object.keys(r.body).join(', ') : 'none')
        + (r.block ? ', puzzle fields ' + Object.keys(r.block).join(', ') : ''));
      if (r.status === 200 && r.body && r.body.redemption_token) return post({ token: r.body.redemption_token });
      if (r.status === 403 && r.block) return show(r.block);
      post({ error: r.status === 404 ? 'session not found' : 'HTTP ' + r.status });
    } catch (e) {
      post({ error: String(e && e.message || e) });
    } finally {
      busy = false;
    }
  }

  (async () => {
    const loaded = await loadScript('captcha-v2-sensor', SENSOR);
    if (!loaded) log('sensor failed to load');
    post({ ready: true });
    for (let t = 0; t < 40 && !hasPx3(); t++) await sleep(50);
    attempt();
  })();
</script>
</body>
</html>"#;
