// The afk suite's checks on real windows, run on a desktop that is never shown (hidden_desktop.rs): Windows' raw input
// (roblox_input.rs), and a nudge's windows made unseen and click-through and put back (window_loan.rs with
// How::NUDGE, as anti_afk::nudge_held lends them). No key is sent and the keyboard is never given: a desktop not in
// view can't take it.
use std::cell::Cell;

use windows_sys::Win32::{
    UI::{
        Input::{GetRegisteredRawInputDevices, RAWINPUTDEVICE},
        WindowsAndMessaging::{
            GWL_EXSTYLE, GetLayeredWindowAttributes, GetWindowLongW, HWND_TOPMOST, LWA_ALPHA, SWP_NOACTIVATE, SWP_NOMOVE, SWP_NOSIZE, SetLayeredWindowAttributes,
            SetWindowLongW, SetWindowPos, WS_EX_LAYERED, WS_EX_TOPMOST, WS_EX_TRANSPARENT, WS_OVERLAPPEDWINDOW,
        },
    },
};

use super::hidden_desktop::{self as hd, Rec, make_windows, rank, stacking, top};
use crate::core::{
    anti_afk::{self, HIDDEN_ALPHA},
    roblox_input::RobloxInput,
    window_loan::{self as wl, How},
};

pub fn checks(r: &mut Rec<'_>) {
    raw_input(r);
    unseen(r);
}

const RIDEV_INPUTSINK: u32 = 0x100;

/// What this process has registered for raw input.
fn registered() -> Vec<RAWINPUTDEVICE> {
    let size = std::mem::size_of::<RAWINPUTDEVICE>() as u32;
    let mut count = 0u32;
    // SAFETY: asked for the count first, then filled into a list of that length.
    unsafe {
        GetRegisteredRawInputDevices(std::ptr::null_mut(), &mut count, size);
        let mut list: Vec<RAWINPUTDEVICE> = Vec::with_capacity(count as usize);
        let got = GetRegisteredRawInputDevices(list.as_mut_ptr(), &mut count, size);
        if got == u32::MAX {
            return Vec::new();
        }
        list.set_len(got as usize);
        list
    }
}

/// Mouse and keyboard (generic desktop page 1, usages 2 and 6), each to a window, also in the background.
fn for_the_background(list: &[RAWINPUTDEVICE]) -> bool {
    let has = |usage: u16| list.iter().any(|d| d.usUsagePage == 1 && d.usUsage == usage && d.dwFlags & RIDEV_INPUTSINK != 0 && !d.hwndTarget.is_null());
    has(2) && has(6)
}

fn raw_input(r: &mut Rec<'_>) {
    let mut input = RobloxInput::new();
    let set_up = registered();
    r.check(
        "Windows' raw input set up, for the background too",
        input.working() && for_the_background(&set_up),
        set_up.iter().map(|d| (d.usUsage, d.dwFlags)).collect::<Vec<_>>(),
    );
    // The process check turns it off with no Roblox window (app/processes.rs: listen(!pids.is_empty())).
    input.listen(false);
    let gone = hd::wait_for(2000, || registered().is_empty());
    r.check("…and let go with no Roblox window", gone, registered().len());
    input.listen(true);
    let back = hd::wait_for(2000, || for_the_background(&registered()));
    r.check("…taken again when one opens", back, registered().len());
    input.dispose();
}

fn ex_style(w: isize) -> u32 {
    // SAFETY: plain query.
    unsafe { GetWindowLongW(hd::h(w), GWL_EXSTYLE) as u32 }
}

/// Its layered alpha, when it is layered by alpha.
fn alpha(w: isize) -> Option<u8> {
    let (mut key, mut a, mut flags) = (0u32, 0u8, 0u32);
    // SAFETY: plain query; three out values on the stack.
    let ok = unsafe { GetLayeredWindowAttributes(hd::h(w), &mut key, &mut a, &mut flags) } != 0;
    (ok && ex_style(w) & WS_EX_LAYERED != 0 && flags & LWA_ALPHA != 0).then_some(a)
}

/// Faded by its own program, as an app can be.
fn fade(w: isize, a: u8) {
    // SAFETY: plain calls on a window of the test's own.
    unsafe {
        SetWindowLongW(hd::h(w), GWL_EXSTYLE, (ex_style(w) | WS_EX_LAYERED) as i32);
        SetLayeredWindowAttributes(hd::h(w), 0, a, LWA_ALPHA);
    }
}

/// A nudge's round of one window: lent (unseen and click-through), brought forward as the nudge brings it, `meanwhile`
/// looked at, then given back.
fn nudged(w: isize, meanwhile: &mut dyn FnMut()) {
    let mut round = wl::borrow_round(&[w], How::NUDGE);
    round.forget_front();
    let _ = round.lend(w);
    top(w);
    meanwhile();
    round.put_away(w);
    round.give_back_with(Some(false), wl::WAIT);
}

/// Over `b` in the stack.
fn over(a: isize, b: isize) -> bool {
    let order = stacking();
    matches!((rank(&order, a), rank(&order, b)), (Some(x), Some(y)) if x < y)
}

fn unseen(r: &mut Rec<'_>) {
    let ws = make_windows(8, WS_OVERLAPPEDWINDOW);
    let (w, own, above, below, on_top, first, faded, left) = (ws.all[0], ws.all[1], ws.all[2], ws.all[3], ws.all[4], ws.all[5], ws.all[6], ws.all[7]);
    hd::settle();

    let ex_before = ex_style(w);
    let mut during = (0u32, None);
    nudged(w, &mut || during = (ex_style(w), alpha(w)));
    r.check(
        "hidden: layered and click-through",
        during.0 & WS_EX_LAYERED != 0 && during.0 & WS_EX_TRANSPARENT != 0,
        format!("{:#x}", during.0),
    );
    r.check("hidden: all but invisible", during.1 == Some(HIDDEN_ALPHA), during.1);
    r.check("shown again: its own style back", ex_style(w) == ex_before, (format!("{ex_before:#x}"), format!("{:#x}", ex_style(w))));

    fade(own, 200);
    let mut during = None;
    nudged(own, &mut || during = alpha(own));
    r.check("own opacity: hidden all the same", during == Some(HIDDEN_ALPHA), during);
    r.check(
        "own opacity: back to its own, still layered, not click-through",
        alpha(own) == Some(200) && ex_style(own) & WS_EX_TRANSPARENT == 0,
        (alpha(own), format!("{:#x}", ex_style(own))),
    );

    // Its place in the stack: between the same windows, twice running.
    for what in ["its place: under the shown window that was above it", "put back under the same window"] {
        top(below);
        top(w);
        top(above);
        hd::settle();
        let mut was_in_front = false;
        nudged(w, &mut || was_in_front = over(w, above));
        r.check(what, was_in_front && over(above, w) && over(w, below), (was_in_front, over(above, w), over(w, below)));
    }

    // An always-on-top window over it: given back under it, and not made always on top itself.
    // SAFETY: plain call on a window of the test's own.
    unsafe { SetWindowPos(hd::h(on_top), HWND_TOPMOST, 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE) };
    top(first);
    hd::settle();
    nudged(first, &mut || {});
    r.check(
        "first of the usual windows: goes under none of the always-on-top ones",
        over(on_top, first) && ex_style(first) & WS_EX_TOPMOST == 0,
        (over(on_top, first), format!("{:#x}", ex_style(first))),
    );

    // A nudge cut short (Bloxkeep closing midway) leaves its window unseen; the next start's recover undoes it, and only it.
    fade(left, HIDDEN_ALPHA);
    // SAFETY: plain call on a window of the test's own: left click-through too, as a cut-short nudge leaves it.
    unsafe { SetWindowLongW(hd::h(left), GWL_EXSTYLE, (ex_style(left) | WS_EX_TRANSPARENT) as i32) };
    fade(faded, 128);
    anti_afk::recover(&[left, faded]);
    r.check(
        "recovered: neither layered nor click-through",
        ex_style(left) & (WS_EX_LAYERED | WS_EX_TRANSPARENT) == 0,
        format!("{:#x}", ex_style(left)),
    );
    r.check("another app's faded window untouched", alpha(faded) == Some(128) && ex_style(faded) & WS_EX_TRANSPARENT == 0, alpha(faded));

    // Turned off before the first window: none reached, no key, nothing changed on it.
    let ex_before = ex_style(w);
    let pressed = Cell::new(0);
    let press = |_h: isize| pressed.set(pressed.get() + 1);
    let reached = anti_afk::nudge(&[w], &|| false, Some(&press));
    r.check(
        "turned off: no window reached, its style untouched",
        reached.is_empty() && pressed.get() == 0 && ex_style(w) == ex_before,
        (reached, pressed.get()),
    );
}
