//! In-window auto-solve: press the HUMAN button directly inside Roblox's own WebView2
//! bot check page through CDP (remote debugging port over websocket), so the account joins
//! straight into its game with no rejoin (no window close + reopen).
//!
//! The simulation reuses the same CaptchaRng, bezier curves, Gaussian tremor and easing from
//! `captcha_form.rs`, but over the remote CDP connection instead of the in-process COM one.

use std::time::{Duration, Instant};

use crate::core::base::{Fail, Res};
use crate::core::forms::captcha_form::{self, CaptchaRng};
use crate::core::log;
use crate::core::remote_cdp::CdpSession;

/// Try to solve the bot check inside Roblox's own window on `pid`.
/// Returns `Ok(true)` if solved, `Ok(false)` if no challenge page was found, `Err` on failure.
/// Runs on a worker thread (blocking I/O over websocket).
pub fn try_solve(pid: i32) -> Res<bool> {
    let port = match crate::core::roblox_site::debug_port_of(pid) {
        Some(p) => p,
        None => return Ok(false),
    };

    let mut cdp = match CdpSession::connect(port, "challenge", Duration::from_secs(5)) {
        Ok(c) => c,
        Err(_) => return Ok(false),
    };

    cdp.enable_domains()?;
    cdp.add_script_on_load(captcha_form::SPOOF_SCRIPT)?;
    cdp.evaluate(captcha_form::SPOOF_SCRIPT)?;

    let button = match find_button(&mut cdp)? {
        Some(b) => b,
        None => return Ok(false),
    };

    log::note(&format!(
        "In-window solve: pressing HUMAN button on pid {pid} port {port} ({:.0}×{:.0} at {:.0},{:.0}).",
        button.w, button.h, button.x, button.y
    ));

    press_hold(&mut cdp, &button)?;

    let deadline = Instant::now() + Duration::from_secs(15);
    loop {
        std::thread::sleep(Duration::from_millis(500));
        if Instant::now() > deadline {
            return Err(Fail::other("in-window solve: timed out waiting for challenge completion"));
        }
        match cdp.evaluate("document.querySelector('#px-captcha') !== null") {
            Ok(r) => {
                if r.get("result").and_then(|r| r["value"].as_bool()) != Some(true) {
                    log::note(&format!("In-window solve: challenge done on pid {pid}."));
                    return Ok(true);
                }
            }
            Err(_) => {
                log::note(&format!("In-window solve: page navigated away on pid {pid}, likely done."));
                return Ok(true);
            }
        }
    }
}

struct ButtonBox {
    x: f64,
    y: f64,
    w: f64,
    h: f64,
}

fn find_button(cdp: &mut CdpSession) -> Res<Option<ButtonBox>> {
    let doc = cdp.get_document()?;
    let root_id = doc
        .get("root")
        .and_then(|r| r["nodeId"].as_u64())
        .ok_or_else(|| Fail::other("CDP: no root node"))?;

    let result = cdp.query_selector(root_id, "#px-captcha")?;
    let node_id = result["nodeId"].as_u64().unwrap_or(0);
    if node_id == 0 {
        return Ok(None);
    }

    let model = cdp.get_box_model(node_id)?;
    let content = model.get("model").and_then(|m| m["content"].as_array());
    let content = match content {
        Some(c) if c.len() >= 8 => c,
        _ => return Ok(None),
    };

    let x = content[0].as_f64().unwrap_or(0.0);
    let y = content[1].as_f64().unwrap_or(0.0);
    let w = content[2].as_f64().unwrap_or(0.0) - x;
    let h = content[5].as_f64().unwrap_or(0.0) - y;

    if w < 10.0 || h < 10.0 {
        return Ok(None);
    }

    Ok(Some(ButtonBox { x, y, w, h }))
}

fn press_hold(cdp: &mut CdpSession, button: &ButtonBox) -> Res<()> {
    let seed = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap_or_default()
        .as_nanos() as u64;
    let mut rng = CaptchaRng::new(seed);

    let tx = button.x + button.w * (0.3 + rng.next_f64() * 0.4);
    let ty = button.y + button.h * (0.3 + rng.next_f64() * 0.4);

    let mut cx = tx + (rng.next_f64() - 0.5) * 200.0;
    let mut cy = ty + (rng.next_f64() - 0.5) * 200.0;

    // Idle movements before approach
    let idle = 3 + (rng.next_f64() * 4.0) as i32;
    for _ in 0..idle {
        cx += (rng.next_f64() - 0.5) * 30.0;
        cy += (rng.next_f64() - 0.5) * 30.0;
        cdp.mouse("mouseMoved", cx, cy, "none", 0.0)?;
        std::thread::sleep(Duration::from_millis(30 + (rng.next_f64() * 60.0) as u64));
    }

    // Scroll
    if rng.next_f64() < 0.3 {
        cdp.mouse("mouseWheel", cx, cy, "none", 0.0)?;
        std::thread::sleep(Duration::from_millis(100 + (rng.next_f64() * 200.0) as u64));
    }

    // Tab key
    if rng.next_f64() < 0.15 {
        cdp.key("keyDown", "Tab")?;
        cdp.key("keyUp", "Tab")?;
        std::thread::sleep(Duration::from_millis(50 + (rng.next_f64() * 100.0) as u64));
    }

    // Bezier approach curve
    let steps = 20 + (rng.next_f64() * 15.0) as i32;
    let overshoot = 5.0 + rng.next_f64() * 15.0;
    let cp1x = cx + (tx - cx) * 0.3 + rng.gaussian() * 20.0;
    let cp1y = cy + (ty - cy) * 0.3 + rng.gaussian() * 20.0;
    let cp2x = tx + rng.gaussian() * overshoot;
    let cp2y = ty + rng.gaussian() * overshoot;

    for i in 0..steps {
        let t = captcha_form::ease_in_out((i + 1) as f64 / steps as f64);
        let (bx, by) = captcha_form::cubic_bezier(cx, cy, cp1x, cp1y, cp2x, cp2y, tx, ty, t);
        cdp.mouse("mouseMoved", bx, by, "none", 0.0)?;
        std::thread::sleep(Duration::from_millis(8 + (rng.next_f64() * 12.0) as u64));
    }

    // Press
    let pressure = 0.4 + rng.next_f64() * 0.3;
    cdp.mouse("mousePressed", tx, ty, "left", pressure)?;

    // Hold with tremor, checking the fill bar
    let hold = Duration::from_secs(4) + Duration::from_millis((rng.next_f64() * 3000.0) as u64);
    let started = Instant::now();
    while started.elapsed() < hold {
        let dx = rng.gaussian() * 1.5;
        let dy = rng.gaussian() * 1.5;
        cdp.mouse("mouseMoved", tx + dx, ty + dy, "left", pressure)?;
        std::thread::sleep(Duration::from_millis(30 + (rng.next_f64() * 40.0) as u64));

        if started.elapsed() > Duration::from_secs(2) {
            if let Ok(r) = cdp.evaluate(
                "(function(){var e=document.querySelector('#px-captcha');if(!e)return -1;\
                 var s=e.querySelectorAll('span');for(var i=0;i<s.length;i++){var w=s[i].style.width;\
                 if(w&&w.endsWith('%'))return parseFloat(w)}return 0})()",
            ) {
                let fill = r.get("result").and_then(|r| r["value"].as_f64()).unwrap_or(0.0);
                if fill < 0.0 {
                    break;
                }
                if fill >= 95.0 {
                    std::thread::sleep(Duration::from_millis(200 + (rng.next_f64() * 300.0) as u64));
                    break;
                }
            }
        }
    }

    // Release with drift
    let dx = rng.gaussian() * 3.0;
    let dy = rng.gaussian() * 3.0;
    cdp.mouse("mouseReleased", tx + dx, ty + dy, "left", 0.0)?;

    Ok(())
}
