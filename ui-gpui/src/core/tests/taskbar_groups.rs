// Tests/Bloxkeep.Tests/TaskbarGroupsSuite.cs: Settings › Taskbar buttons (TaskbarGroups). Every check reads the group id
// back from a real window: windows of the test's own on a desktop that is never shown (hidden_desktop.rs).
use std::collections::HashSet;

use windows_sys::Win32::{
    System::Com::{COINIT_APARTMENTTHREADED, CoInitializeEx},
    UI::WindowsAndMessaging::WS_OVERLAPPEDWINDOW,
};

use super::{
    Checks,
    hidden_desktop::{self as hd, Rec, make_windows},
};
use crate::core::taskbar_groups as tg;

pub async fn run(c: &mut Checks, dir: &str) {
    if hd::in_view() {
        hd::run_there(c, dir, "taskbar-groups", 60_000);
        return;
    }
    let mut r = Rec::new(c);
    on_windows(&mut r);
    r.save(dir);
}

fn on_windows(r: &mut Rec<'_>) {
    // The app's UI thread has COM; this test's thread is given it as the app's is.
    // SAFETY: plain call; a second init on the thread is harmless.
    unsafe { CoInitializeEx(std::ptr::null(), COINIT_APARTMENTTHREADED as u32) };
    let ws = make_windows(4, WS_OVERLAPPEDWINDOW);
    let (w, own_w, left, other) = (ws.all[0], ws.all[1], ws.all[2], ws.all[3]);
    const PID: i32 = 8001;
    let (a, b) = ("Bloxkeep.Account.aaaa", "Bloxkeep.Account.bbbb");

    r.check("a window of its own program has no group id of its own", tg::read(w).is_none(), tg::read(w));
    tg::apply(PID, &[w], a);
    r.check("an account's group is put on its window", tg::read(w).as_deref() == Some(a), tg::read(w));
    tg::apply(PID, &[w], b);
    r.check("…moved when the grouping changes", tg::read(w).as_deref() == Some(b), tg::read(w));
    tg::remove(PID, &[w]);
    r.check("turned off: the window's grouping back (none of its own: none)", tg::read(w).is_none(), tg::read(w));

    // A window with an id of its own program's (as an app sets one): put back as it was. The id is put on by a client
    // whose list is then forgotten, so nothing of Bloxkeep's remembers it.
    tg::apply(PID + 1, &[own_w], "Roblox.Player.Own");
    tg::forget(&HashSet::new());
    tg::apply(PID + 2, &[own_w], a);
    let grouped = tg::read(own_w);
    tg::remove(PID + 2, &[own_w]);
    r.check(
        "turned off: the window's own grouping back",
        grouped.as_deref() == Some(a) && tg::read(own_w).as_deref() == Some("Roblox.Player.Own"),
        (grouped, tg::read(own_w)),
    );

    // Left by a crash: the run that put it on ended without taking it off (its list forgotten here).
    tg::apply(PID + 3, &[left], a);
    tg::forget(&HashSet::new());
    tg::apply(PID + 4, &[left], a);
    tg::remove(PID + 4, &[left]);
    r.check("left by a crash, the same group found again: turned off, the window's own grouping back", tg::read(left).is_none(), tg::read(left));
    tg::apply(PID + 5, &[left], a);
    tg::forget(&HashSet::new());
    tg::apply(PID + 6, &[left], b);
    tg::remove(PID + 6, &[left]);
    r.check("…another group: the leftover isn't taken for the window's own", tg::read(left).is_none(), tg::read(left));
    tg::apply(PID + 7, &[left], a);
    tg::forget(&HashSet::new());
    let cleared = tg::clear_leftovers(&[left, other]);
    r.check("…the setting off: taken off at the first look at the windows", cleared == 1 && tg::read(left).is_none(), (cleared, tg::read(left)));
    tg::apply(PID + 8, &[other], "Roblox.Player.Own");
    tg::forget(&HashSet::new());
    let cleared = tg::clear_leftovers(&[other]);
    r.check("…an id not of Bloxkeep's is left alone", cleared == 0 && tg::read(other).as_deref() == Some("Roblox.Player.Own"), (cleared, tg::read(other)));
}
