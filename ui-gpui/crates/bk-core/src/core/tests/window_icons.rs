// Tests/Bloxkeep.Tests/WindowIconsSuite.cs: the account's picture as its window's icon (WindowIcons). Which client is
// checked when and a closed client's icons forgotten are pure and run on the desktop in view; the icons themselves are put
// on windows of the test's own on a desktop that is never shown (hidden_desktop.rs) and read back from them.
use std::{
    cell::Cell,
    collections::HashSet,
    sync::atomic::{AtomicI64, Ordering},
};

use windows_sys::Win32::UI::WindowsAndMessaging::{IDI_APPLICATION, IDI_WARNING, LoadIconW, SMTO_ABORTIFHUNG, SendMessageTimeoutW, WS_OVERLAPPEDWINDOW};

use super::{
    Checks,
    hidden_desktop::{self as hd, Rec, make_windows},
};
use crate::core::window_icons;

static NOW: AtomicI64 = AtomicI64::new(1_000_000);

fn now() -> i64 {
    NOW.load(Ordering::SeqCst)
}

pub async fn run(c: &mut Checks, dir: &str) {
    *window_icons::CLOCK.lock().unwrap() = Some(now);
    if hd::in_view() {
        pure(c);
        hd::run_there(c, dir, "window-icons", 60_000);
        return;
    }
    let mut r = Rec::new(c);
    on_windows(&mut r);
    r.save(dir);
}

fn pure(c: &mut Checks) {
    let none: &[isize] = &[];
    // 4242 was given its picture at 1 030 000, 4244 a second later: 2.5 s on, only 4242 is due; both are 3 s on, and
    // then none until 3 s after that.
    NOW.store(1_030_000, Ordering::SeqCst);
    window_icons::apply(4242, none, "https://tr.rbxcdn.com/avatar.png", &|| window_icons::initials("Avatar"), false);
    NOW.fetch_add(1_000, Ordering::SeqCst);
    window_icons::apply(4244, none, "initials:Account 3", &|| window_icons::initials("Account 3"), false);
    NOW.fetch_add(2_000, Ordering::SeqCst);
    let first = window_icons::due_to_check(&[4242, 4244]);
    NOW.fetch_add(1_000, Ordering::SeqCst);
    let second = window_icons::due_to_check(&[4242, 4244]);
    let third = window_icons::due_to_check(&[4242, 4244]);
    c.check(
        "every client due is checked in the same pass, each every 3 s",
        first == [4242] && second == [4244] && third.is_empty(),
        (first, second, third),
    );
    window_icons::remove(4242, none);
    window_icons::remove(4244, none);

    window_icons::apply(4243, none, "initials:Account 2", &|| window_icons::initials("Account 2"), false);
    window_icons::forget(&HashSet::new());
    c.check("a client that closed: its icons go", !window_icons::pids().contains(&4243), window_icons::pids());

    let some = window_icons::initials("");
    c.check("a name without letters still gets a picture", some.width == 96, some.width);
}

const WM_GETICON: u32 = 0x7F;
const WM_SETICON: u32 = 0x80;
const BIG: usize = 1;
const SMALL: usize = 0;

/// The icon a window answers it has (0: none, or no answer).
fn icon(w: isize, which: usize) -> isize {
    let mut got = 0usize;
    // SAFETY: plain message with a timeout to a window of the test's own.
    unsafe { SendMessageTimeoutW(hd::h(w), WM_GETICON, which, 0, SMTO_ABORTIFHUNG, 1000, &mut got) };
    got as isize
}

fn icons(w: isize) -> (isize, isize) {
    (icon(w, BIG), icon(w, SMALL))
}

/// Gives the window these icons as its program would (Roblox puts its own back now and then).
fn give(w: isize, big: isize, small: isize) {
    let mut got = 0usize;
    // SAFETY: plain messages with a timeout to a window of the test's own.
    unsafe {
        SendMessageTimeoutW(hd::h(w), WM_SETICON, BIG, big, SMTO_ABORTIFHUNG, 1000, &mut got);
        SendMessageTimeoutW(hd::h(w), WM_SETICON, SMALL, small, SMTO_ABORTIFHUNG, 1000, &mut got);
    }
}

/// One of Windows' own icons (shared: never destroyed).
fn stock(which: *const u16) -> isize {
    // SAFETY: a system icon, loaded by its id.
    unsafe { LoadIconW(std::ptr::null_mut(), which) as isize }
}

fn on_windows(r: &mut Rec<'_>) {
    let ws = make_windows(4, WS_OVERLAPPEDWINDOW);
    let (w, own_w, crashed, later) = (ws.all[0], ws.all[1], ws.all[2], ws.all[3]);
    let me = std::process::id() as i32;
    let draws = Cell::new(0);
    let draw = |name: &'static str| {
        let draws = &draws;
        move || {
            draws.set(draws.get() + 1);
            window_icons::initials(name)
        }
    };
    const PID: i32 = 7001;

    // Put on, kept while the same, put back when lost, drawn again for a new picture.
    NOW.store(2_000_000, Ordering::SeqCst);
    let before = icons(w);
    window_icons::apply(PID, &[w], "initials:Account 1", &draw("Account 1"), false);
    let given = icons(w);
    r.check(
        "the account's picture is put on its window",
        given.0 != 0 && given.1 != 0 && given != before && draws.get() == 1,
        (before, given, draws.get()),
    );
    window_icons::apply(PID, &[w], "initials:Account 1", &draw("Account 1"), true);
    r.check("…and kept, not drawn again, while it is the same", icons(w) == given && draws.get() == 1, (icons(w), draws.get()));
    NOW.fetch_add(2_000, Ordering::SeqCst);
    let soon = window_icons::due_to_check(&[PID]);
    NOW.fetch_add(1_000, Ordering::SeqCst);
    let after = window_icons::due_to_check(&[PID]);
    r.check("a window isn't asked about its icon again within 3 s", soon.is_empty() && after == [PID], (soon, after));
    give(w, 0, 0);
    let dropped = icons(w);
    window_icons::apply(PID, &[w], "initials:Account 1", &draw("Account 1"), true);
    r.check(
        "a window that dropped it gets it again at its next check",
        dropped == (0, 0) && icons(w) == given && draws.get() == 1,
        (dropped, icons(w), draws.get()),
    );
    window_icons::apply(PID, &[w], "https://tr.rbxcdn.com/avatar.png", &draw("Avatar"), false);
    let new = icons(w);
    r.check(
        "a new picture (the avatar has loaded) replaces the initials",
        draws.get() == 2 && new.0 != 0 && new.0 != given.0 && new.1 != given.1,
        (given, new, draws.get()),
    );
    window_icons::remove(PID, &[w]);

    // Turned off: the window's own icons back.
    let own = (stock(IDI_APPLICATION), stock(IDI_WARNING));
    give(own_w, own.0, own.1);
    window_icons::apply(PID + 1, &[own_w], "initials:Account 2", &draw("Account 2"), false);
    let taken = icons(own_w);
    window_icons::remove(PID + 1, &[own_w]);
    r.check("turned off: the window's own icon back", taken != own && icons(own_w) == own, (own, taken, icons(own_w)));

    // Written down, and cleared at the next start after a run that ended suddenly.
    let file = crate::core::vault::data_dir().join("window-icons.txt");
    window_icons::apply(PID + 2, &[w], "initials:Account 3", &draw("Account 3"), false);
    let written = std::fs::read_to_string(&file).unwrap_or_default();
    r.check(
        "the windows given icons are written down",
        written.lines().any(|l| l == format!("{} {}", PID + 2, w as i64)),
        &written,
    );
    window_icons::remove(PID + 2, &[w]);
    // A run that ended with `crashed` wearing its icon: the icon is gone with it (here: one of Windows' own stands in),
    // and only the file says so. Windows of this process, so the pid written is this one's.
    let leftover = stock(IDI_WARNING);
    give(crashed, leftover, leftover);
    let _ = std::fs::write(&file, format!("{me} {}", crashed as i64));
    let cleared = window_icons::clear_leftovers();
    r.check(
        "the next start takes a crashed run's icons off its windows",
        cleared == 1 && icons(crashed) == (0, 0) && !file.exists(),
        (cleared, icons(crashed), file.exists()),
    );
    window_icons::apply(PID + 3, &[crashed], "initials:Account 4", &draw("Account 4"), false);
    window_icons::remove(PID + 3, &[crashed]);
    r.check("…and none of them is put back later as a window's own", icons(crashed) == (0, 0), icons(crashed));

    // A window of another process named in the file isn't touched.
    give(later, leftover, leftover);
    let _ = std::fs::write(&file, format!("{} {}", me + 1, later as i64));
    let cleared = window_icons::clear_leftovers();
    r.check("…a window not of the process written down is left alone", cleared == 0 && icons(later) == (leftover, leftover), (cleared, icons(later)));
}
