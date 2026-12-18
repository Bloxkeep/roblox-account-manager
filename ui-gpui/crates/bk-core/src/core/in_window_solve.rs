//! In-window auto-solve: HUMAN's press-and-hold is pressed inside Roblox's own window, through the
//! browser's debug port (see remote_cdp), so the account goes straight into its game. Bloxkeep's own
//! solve window answers the check away from the client and leaves a window that has to be closed and
//! reopened; this one leaves the window where it is.
//!
//! The reach, the hold and the letting go follow captcha_form's press_hold, whose timings were set
//! against real refusals and passes; only the way they reach the page differs.

use std::time::{Duration, Instant};

use crate::core::base::Res;
use crate::core::forms::captcha_form::{self, CaptchaRng};
use crate::core::log;
use crate::core::hwnd_input::HwndInput;
use crate::core::remote_cdp::CdpSession;
use crate::core::roblox_site;

/// What the address of a bot check page holds. Roblox's own check is served under /challenge, and the
/// press-and-hold itself comes from PerimeterX's captcha host.
const CHECK_PAGES: [&str; 4] = ["challenge", "cdn/hybrid", "px-captcha", "captcha.px"];

/// How many presses to make before leaving the check to Bloxkeep's own solve window. HUMAN refuses a
/// first press often enough that one try is not an answer.
const PRESSES: i32 = 3;

/// Presses the bot check inside Roblox's window on `pid`.
/// `Ok(true)`: the check is through and the window is going in. `Ok(false)`: there was nothing to
/// press, or it was refused every time, so the caller falls back to Bloxkeep's own solve window.
/// Runs on a worker thread: every step here blocks on the socket.
pub fn try_solve(pid: i32) -> Res<bool> {
    let Some(port) = roblox_site::debug_port_of(pid) else {
        log::note(&format!(
            "In-window solve: no debug port for pid {pid}; the window started before Auto-solve captcha was on."
        ));
        return Ok(false);
    };

    let mut cdp = match CdpSession::connect(port, &CHECK_PAGES, Duration::from_secs(5)) {
        Ok(session) => session,
        Err(e) => {
            log::note(&format!("In-window solve: {e}."));
            return Ok(false);
        }
    };
    cdp.prepare()?;

    // The sensor reads the browser as the page loads, so what it is told has to be in place before
    // that: the spoof goes in as a script every new document runs first, and the check page is loaded
    // again under it. Evaluated into a page already up, it would land after the readings were taken.
    cdp.add_script_on_load(captcha_form::SPOOF_SCRIPT)?;
    let was_at = cdp.url().unwrap_or_default();
    cdp.reload()?;

    // Window messages into Roblox's WebView2 renderer instead of DevTools' injected input events;
    // DevTools input is the fallback when the renderer window isn't found.
    let hwnd = HwndInput::find(pid);
    if hwnd.is_none() {
        log::note("In-window solve: renderer HWND not found, falling back to CDP synthetic input.");
    }

    if !wait_for_button(&mut cdp, Duration::from_secs(12)) {
        let now_at = cdp.url().unwrap_or_default();
        if !is_check_page(&now_at) {
            log::note(&format!(
                "In-window solve: loading it again took the window off the check (now at {now_at}); it is going in."
            ));
            return Ok(true);
        }
        log::note(&format!(
            "In-window solve: no press-and-hold on the page 12 s after loading it again (was at {was_at}, now {now_at})."
        ));
        return Ok(false);
    }

    // Measured with the page loaded again, since zoom and layout are the page's.
    if let Some(hw) = hwnd.as_ref() {
        let scale = cdp.pixel_scale();
        hw.set_scale(scale);
        log::note(&format!("In-window solve: window messages into the renderer, {scale:.2} window pixels to a CSS pixel."));
    }

    let seed = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap_or_default()
        .as_nanos() as u64;
    let mut rng = CaptchaRng::new(seed);

    for press in 1..=PRESSES {
        let Some(button) = human_button(&mut cdp) else {
            log::note(&format!("In-window solve: the press-and-hold left the page before press {press}."));
            return Ok(false);
        };
        log::note(&format!(
            "In-window solve: press {press} of {PRESSES} on pid {pid}; the button is {:.0}×{:.0} at {:.0},{:.0}, {} of its parts span it.",
            button.w, button.h, button.x, button.y, button.spans
        ));
        press_hold(&mut cdp, hwnd.as_ref(), &mut rng, &button);

        if wait_for_pass(&mut cdp, Duration::from_secs(12)) {
            log::note(&format!("In-window solve: the check is through on pid {pid} after press {press}."));
            return Ok(true);
        }
        log::note(&format!(
            "In-window solve: press {press} was refused; the press-and-hold is still on the page."
        ));
        // A person who was refused doesn't press again at once.
        std::thread::sleep(Duration::from_millis(1200 + rng.next_range(0, 1800) as u64));
    }

    log::note(&format!(
        "In-window solve: {PRESSES} presses refused on pid {pid}; leaving the check to Bloxkeep's own window."
    ));
    Ok(false)
}

fn is_check_page(url: &str) -> bool {
    CHECK_PAGES.iter().any(|part| url.contains(part))
}

/// Waits for the press-and-hold to be on the page, as the page finishes loading.
fn wait_for_button(cdp: &mut CdpSession, within: Duration) -> bool {
    let deadline = Instant::now() + within;
    while Instant::now() < deadline {
        if human_button(cdp).is_some() {
            return true;
        }
        std::thread::sleep(Duration::from_millis(400));
    }
    false
}

/// Waits for the check to be through after a press: the press-and-hold goes off the page, or the page
/// leaves the check for the game. HUMAN's own answer isn't readable from out here, so the page is.
/// A read that failed is not an answer: only a page seen without the button (twice running, so one
/// half-built tree doesn't pass for it), a page off the check, or a window that is gone counts.
fn wait_for_pass(cdp: &mut CdpSession, within: Duration) -> bool {
    let deadline = Instant::now() + within;
    let mut seen_gone = 0;
    while Instant::now() < deadline {
        std::thread::sleep(Duration::from_millis(400));
        match cdp.url() {
            Ok(url) if !is_check_page(&url) => return true,
            Ok(_) => {}
            // The window closed or went in: either way this check is no longer standing.
            Err(_) if cdp.dropped() => return true,
            // Slow to answer: look again.
            Err(_) => continue,
        }
        match look(cdp) {
            Look::Button(_) => seen_gone = 0,
            Look::Gone => {
                seen_gone += 1;
                if seen_gone >= 2 {
                    return true;
                }
            }
            Look::Unreadable if cdp.dropped() => return true,
            Look::Unreadable => {}
        }
    }
    false
}

/// HUMAN's press-and-hold button as DevTools sees it, in the page's CSS pixels, and how many of its
/// parts span it.
struct HumanButton {
    x: f64,
    y: f64,
    w: f64,
    h: f64,
    spans: usize,
    /// The widths of its parts that don't span it, added up: it grows as the fill runs across.
    partial: f64,
}

/// What one look at the page found.
enum Look {
    Button(HumanButton),
    /// The page was read and the button is not on it.
    Gone,
    /// The window couldn't be asked: nothing is known.
    Unreadable,
}

fn human_button(cdp: &mut CdpSession) -> Option<HumanButton> {
    match look(cdp) {
        Look::Button(b) => Some(b),
        Look::Gone | Look::Unreadable => None,
    }
}

/// The role=button inside #px-captcha, through frames and closed shadow roots. The widget is not in
/// the page's own document, so a plain querySelector on the root finds nothing at all.
fn look(cdp: &mut CdpSession) -> Look {
    let Ok(doc) = cdp.document_pierced() else { return Look::Unreadable };
    let mut found = Vec::new();
    let mut stack: Vec<(&serde_json::Value, bool)> = vec![(&doc["root"], false)];
    while let Some((node, inside)) = stack.pop() {
        let attrs: Vec<&str> = node["attributes"]
            .as_array()
            .map(|a| a.iter().filter_map(serde_json::Value::as_str).collect())
            .unwrap_or_default();
        let attr = |name: &str| attrs.chunks(2).find(|p| p[0] == name).and_then(|p| p.get(1).copied());
        let inside = inside || attr("id") == Some("px-captcha");
        if inside && attr("role") == Some("button") {
            if let Some(id) = node["nodeId"].as_i64() {
                found.push(id);
            }
        }
        let mut kids: Vec<&serde_json::Value> = Vec::new();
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
        let (x, y, w, h) = match cdp.box_model(id) {
            Ok(Some(b)) => b,
            Ok(None) => continue,
            Err(_) => return Look::Unreadable,
        };
        let Ok(parts) = cdp.query_all(id, "div") else { return Look::Unreadable };
        let part_ids: Vec<i64> = parts["nodeIds"]
            .as_array()
            .map(|a| a.iter().filter_map(serde_json::Value::as_i64).collect())
            .unwrap_or_default();
        let (mut spans, mut partial) = (0usize, 0.0);
        for part in part_ids {
            match cdp.box_model(part) {
                Ok(Some((_, _, part_w, _))) if part_w >= w - 1.0 => spans += 1,
                Ok(Some((_, _, part_w, _))) => partial += part_w,
                Ok(None) => {}
                Err(_) => return Look::Unreadable,
            }
        }
        return Look::Button(HumanButton { x, y, w, h, spans, partial });
    }
    Look::Gone
}

/// One press of HUMAN's button: reaches for it, holds it until its fill spans it and a little more,
/// then lets go. Follows captcha_form's press_hold step for step.
fn press_hold(cdp: &mut CdpSession, hwnd: Option<&HwndInput>, rng: &mut CaptchaRng, button: &HumanButton) {
    // A person sees the button before reaching for it.
    std::thread::sleep(Duration::from_millis(700 + rng.next_range(0, 1100) as u64));

    let (w, h) = cdp.viewport();
    let (cx, cy) = (button.x + button.w / 2.0, button.y + button.h / 2.0);
    let base_partial = button.partial;
    let spans_before = button.spans;

    // Idle behaviour before heading for the button: the sensor watches from the moment it loads, and
    // a cursor that only appears when the button does is a sign of a script. Mouse moves, a small
    // scroll and a stray keypress give it the kind of input a person leaves while reading a page.
    let mut idle_x = rng.next_f64() * w;
    let mut idle_y = rng.next_f64() * h;
    for _ in 0..(3 + rng.next_range(0, 4)) {
        idle_x = (idle_x + (rng.next_f64() - 0.5) * 60.0).clamp(10.0, (w - 10.0).max(11.0));
        idle_y = (idle_y + (rng.next_f64() - 0.5) * 40.0).clamp(10.0, (h - 10.0).max(11.0));
        if let Some(hw) = hwnd.as_ref() { hw.mouse_move(idle_x, idle_y); } else { cdp.mouse("mouseMoved", idle_x, idle_y, false); }
        std::thread::sleep(Duration::from_millis(40 + rng.next_range(0, 80) as u64));
    }
    if let Some(hw) = hwnd.as_ref() { hw.wheel(idle_x, idle_y, (60 + rng.next_range(0, 80)) * 120 / 60); } else { cdp.wheel(idle_x, idle_y, 60.0 + rng.next_range(0, 80) as f64); }
    std::thread::sleep(Duration::from_millis(200 + rng.next_range(0, 300) as u64));
    if let Some(hw) = hwnd.as_ref() { hw.key_down(0x09); } else { cdp.key("keyDown", "Tab", "Tab", 9); }
    std::thread::sleep(Duration::from_millis(50 + rng.next_range(0, 60) as u64));
    if let Some(hw) = hwnd.as_ref() { hw.key_up(0x09); } else { cdp.key("keyUp", "Tab", "Tab", 9); }
    std::thread::sleep(Duration::from_millis(100 + rng.next_range(0, 300) as u64));

    // Approach from a random point nearby along a curve, like a hand reaching for the button rather
    // than a cursor teleporting onto it. Right-handed by default (70 % of users): the bezier swings in
    // from upper-left with a slight rightward hook.
    let righty = rng.next_f64() < 0.7;
    let angle = rng.next_f64() * std::f64::consts::TAU;
    let radius = 90.0 + rng.next_f64() * 90.0;
    let sx = (cx + angle.cos() * radius).clamp(20.0, (w - 20.0).max(21.0));
    let sy = (cy + angle.sin() * radius).clamp(20.0, (h - 20.0).max(21.0));
    let hook = if righty { 1.0 } else { -1.0 };
    let c1x = sx + (cx - sx) * 0.3 + rng.gaussian() * 18.0 + hook * 10.0;
    let c1y = sy + (cy - sy) * 0.3 + rng.gaussian() * 14.0;
    let c2x = sx + (cx - sx) * 0.7 + rng.gaussian() * 20.0 - hook * 8.0;
    let c2y = sy + (cy - sy) * 0.7 + rng.gaussian() * 16.0;
    let steps = 20 + rng.next_range(0, 10);
    for i in 1..=steps {
        let e = captcha_form::ease_in_out(i as f64 / steps as f64);
        let (bx, by) = captcha_form::cubic_bezier(sx, sy, c1x, c1y, c2x, c2y, cx, cy, e);
        { let mx = bx + rng.gaussian() * 0.6; let my = by + rng.gaussian() * 0.5; if let Some(hw) = hwnd.as_ref() { hw.mouse_move(mx, my); } else { cdp.mouse("mouseMoved", mx, my, false); } }
        // Variable timing peaks around 10 ms, tails out to 30-50 ms occasionally (mid-course corrections).
        let base = (8.0 + rng.gaussian().abs() * 6.0).min(30.0) as u64;
        let delay = if rng.next_range(0, 10) == 0 { base + 15 + rng.next_range(0, 25) as u64 } else { base };
        std::thread::sleep(Duration::from_millis(delay));
    }
    // Overshoot + correction (60 % of attempts): a hand often shoots a few pixels past the target,
    // catches it, drifts back. The sensor sees two direction changes and a deceleration, like an arm.
    if rng.next_f64() < 0.6 {
        { let mx = cx + rng.gaussian() * 5.0; let my = cy + rng.gaussian() * 4.0; if let Some(hw) = hwnd.as_ref() { hw.mouse_move(mx, my); } else { cdp.mouse("mouseMoved", mx, my, false); } }
        std::thread::sleep(Duration::from_millis(30 + rng.next_range(0, 50) as u64));
        for _ in 0..(2 + rng.next_range(0, 3)) {
            { let mx = cx + rng.gaussian() * 1.5; let my = cy + rng.gaussian() * 1.2; if let Some(hw) = hwnd.as_ref() { hw.mouse_move(mx, my); } else { cdp.mouse("mouseMoved", mx, my, false); } }
            std::thread::sleep(Duration::from_millis(15 + rng.next_range(0, 20) as u64));
        }
    }

    // Pre-press micro-stop: a short pause as the hand settles on the target.
    std::thread::sleep(Duration::from_millis(80 + rng.next_range(0, 160) as u64));
    // Press slightly off the exact centre, like a real click, then hold.
    let px = cx + rng.next_range(-5, 5) as f64;
    let py = cy + rng.next_range(-5, 5) as f64;
    std::thread::sleep(Duration::from_millis(80 + rng.next_range(0, 160) as u64));
    if let Some(hw) = hwnd.as_ref() { hw.mouse_down(px, py); } else { cdp.mouse("mousePressed", px, py, true); }

    // HUMAN scores the hold when it is let go: hold until the button's fill spans it, then a few
    // seconds more. With the fill out of sight, a person's few seconds; a fill not full 15 s in is let go.
    let unseen_hold = Duration::from_millis(4000 + rng.next_range(0, 4000) as u64);
    let after_full = Duration::from_millis(2500 + rng.next_range(0, 2500) as u64);
    let (mut hx, mut hy) = (px, py);
    let held = Instant::now();
    let (mut fill_began, mut filled_at): (Option<Instant>, Option<Instant>) = (None, None);
    let why = loop {
        // A hand's small tremor while it holds.
        std::thread::sleep(Duration::from_millis(80 + rng.next_range(0, 170) as u64));
        // The fill is the part that grows to the button's width: one more part spanning it is full.
        match look(cdp) {
            Look::Button(now) => {
                if fill_began.is_none() && (now.partial > base_partial + 4.0 || now.spans > spans_before) {
                    fill_began = Some(Instant::now());
                }
                if now.spans > spans_before && filled_at.is_none() {
                    filled_at = Some(Instant::now());
                }
            }
            // The widget went off the page while it was held: HUMAN took it.
            Look::Gone => break "the press-and-hold went off the page while held",
            Look::Unreadable if cdp.dropped() => break "the window closed while the press-and-hold was held",
            // A look that failed shows nothing either way: keep holding.
            Look::Unreadable => {}
        }
        // A person's hold that passed a long fill went on about 4.7 s past the full button, where the
        // machine's refused ones let go within half a second: hold on a few seconds more, still trembling.
        if filled_at.is_some_and(|t| t.elapsed() >= after_full) {
            break "the button filled, held on a little";
        }
        if filled_at.is_none() && fill_began.is_none() && held.elapsed() >= unseen_hold {
            break "the fill can't be seen, a person's few seconds";
        }
        if filled_at.is_none() && held.elapsed() >= Duration::from_secs(15) {
            break "the button not full 15 s in";
        }
        // Variable dwell: 30 % of ticks hold completely still (hand resting), the rest tremor Gaussian
        // ±1 px toward the press point rather than wandering off (a real grip pulls back to centre).
        if rng.next_f64() > 0.3 {
            hx = (hx + (px - hx) * 0.15 + rng.gaussian() * 0.7).clamp(px - 3.0, px + 3.0);
            hy = (hy + (py - hy) * 0.15 + rng.gaussian() * 0.5).clamp(py - 2.5, py + 2.5);
            if let Some(hw) = hwnd.as_ref() { hw.mouse_move_held(hx, hy); } else { cdp.mouse("mouseMoved", hx, hy, true); }
        }
    };
    if let Some(hw) = hwnd.as_ref() { hw.mouse_up(hx, hy); } else { cdp.mouse("mouseReleased", hx, hy, false); }
    // A hand lifting drifts the cursor a few pixels.
    for _ in 0..(2 + rng.next_range(0, 3)) {
        std::thread::sleep(Duration::from_millis(15 + rng.next_range(0, 25) as u64));
        hx += (rng.next_f64() - 0.5) * 4.0;
        hy += (rng.next_f64() - 0.3) * 3.0;
        if let Some(hw) = hwnd.as_ref() { hw.mouse_move(hx, hy); } else { cdp.mouse("mouseMoved", hx, hy, false); }
    }

    let since = |t: Option<Instant>| {
        t.map(|t| format!("{:.1} s", t.duration_since(held).as_secs_f32())).unwrap_or_else(|| "not seen".into())
    };
    log::note(&format!(
        "In-window solve: let go after {:.1} s ({why}); the fill began {} into the hold and spanned the button {} in.",
        held.elapsed().as_secs_f32(),
        since(fill_began),
        since(filled_at),
    ));
}
