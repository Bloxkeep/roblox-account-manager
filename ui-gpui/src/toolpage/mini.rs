// The mini window: one bar over everything (its drawing: strip.rs) saying how many accounts play and what memory they
// take. Pressed, it opens to its sides: each account with its game, a click on one brings its window forward, its cross
// closes it; at the end Open Bloxkeep, Close all (asked first in the bar itself, as the main page asks) and Hide. The
// core sends the list every two seconds ("mini"); each account keeps its place in it.
//
// Its window is wider than the bar and see-through: the bar grows inside it, so nothing is sized while it moves. What of
// the window takes clicks is said to the core (`PageMsg::Shape`): the rest of it lets them through to the game.
use bk_base::page_msg::{MiniAct, PageMsg};
use std::{
    cell::Cell,
    collections::HashMap,
    rc::Rc,
    time::{Duration, Instant},
};

use gpui_kit::{prelude::*, *};
use bk_base::events::{MiniRow, MiniView};

use super::{
    Body, ToolPage, drag_row_with, life::{self, Life}, mb,
    strip::{self, Ask, Bar, Did, Over, Who},
};
use crate::theme::*;

/// The glass flows from one thing under the mouse to the next when the mouse was on nothing no longer than this.
const FLOWS: Duration = Duration::from_millis(260);
/// No click this soon after an account appeared or moved: it was meant for what was there before.
const SETTLE: Duration = Duration::from_millis(500);
/// After Close, its buttons stay off this long; Roblox normally ends well within it, and the account with it.
const CLOSE_WAIT: Duration = Duration::from_secs(10);
/// The bar has come to rest: what it no longer covers lets clicks through again.
const RESTS: Duration = Duration::from_millis(650);

/// The part of the window the bar takes: its middle from the window's, and its width.
type Shape = (f32, f32);

pub struct Mini {
    data: MiniView,
    open: bool,
    asking: bool,
    remember: bool,
    over: Option<Over>,
    /// With many accounts: the one last under the mouse, the first one seen, what the wheel has turned past it, and how
    /// far it may roll.
    named: Option<String>,
    /// The drop of glass over what the mouse is on: which drop it is, what it was last on, and since when it has left.
    drop: (usize, Option<Over>, Option<Instant>),
    /// Every game seen, in the order they came: a game keeps its colour whoever comes or goes.
    games: Vec<String>,
    first: usize,
    turned: f32,
    last: Cell<usize>,
    closing: HashMap<String, Instant>,
    /// Where each account was last drawn, and since when.
    places: HashMap<String, (usize, Instant)>,
    from: Rc<Cell<Option<Point<Pixels>>>>,
    /// The size its window is to have.
    pub want: Rc<Cell<(f32, f32)>>,
    /// The bar's part of the window as it will rest, and as the core was last told.
    shape: Cell<Shape>,
    told: Cell<Shape>,
    /// How it comes, goes and is carried.
    pub life: Life,
    /// How often its window was put somewhere else under it, and where the bar's middle stood in it then.
    pub moves: (usize, f32),
}

impl Mini {
    pub fn new(data: MiniView) -> Mini {
        let mut m = Mini {
            data: MiniView::default(),
            open: false,
            asking: false,
            remember: false,
            over: None,
            named: None,
            drop: (0, None, None),
            games: Vec::new(),
            first: 0,
            turned: 0.,
            last: Cell::new(0),
            closing: HashMap::new(),
            places: HashMap::new(),
            from: Rc::new(Cell::new(None)),
            want: Rc::new(Cell::new((0., 0.))),
            shape: Cell::new((0., 0.)),
            told: Cell::new((0., 0.)),
            life: Life::new(),
            moves: (0, 0.),
        };
        m.set(data);
        m
    }

    pub fn set(&mut self, data: MiniView) {
        self.data = data;
        // (With more than can be seen at once, those dropped from their game come first.)
        if self.data.clients.len() > strip::FEW {
            self.data.clients.sort_by_key(|c| !dropped(c));
        }
        for c in self.data.clients.iter().filter(|c| c.state == "game") {
            if !self.games.contains(&c.game) {
                self.games.push(c.game.clone());
            }
        }
        let now = Instant::now();
        let ids: Vec<String> = self.clients().iter().map(|c| c.id.clone()).collect();
        for (i, id) in ids.iter().enumerate() {
            if self.places.get(id).is_none_or(|(at, _)| *at != i) {
                self.places.insert(id.clone(), (i, now));
            }
        }
        self.places.retain(|id, _| ids.contains(id));
        self.closing.retain(|id, at| at.elapsed() < CLOSE_WAIT && ids.contains(id));
        if matches!(&self.over, Some(Over::Who(id)) if !ids.contains(id)) {
            self.over = None;
        }
        self.first = self.first.min(self.data.clients.len().saturating_sub(1));
        if !self.can_close_all() {
            self.asking = false;
        }
    }

    /// Its window went `by` to the right: the bar stays where it is on the screen.
    pub fn moved(&mut self, by: f32) {
        for s in [&self.shape, &self.told] {
            s.set((s.get().0 - by, s.get().1));
        }
        self.moves = (self.moves.0 + 1, self.shape.get().0);
    }

    /// Shut: the next time it opens it starts at the first account again.
    fn shut(&mut self) {
        (self.open, self.first, self.turned, self.named) = (false, 0, 0., None);
        // (The mouse may still be on something when it opens again.)
        self.drop = (self.drop.0, self.over.clone(), None);
    }

    fn clients(&self) -> &[MiniRow] {
        &self.data.clients
    }
    fn settled(&self, id: &str) -> bool {
        self.places.get(id).is_none_or(|(_, since)| since.elapsed() >= SETTLE)
    }
    fn can_close_all(&self) -> bool {
        self.data.unlocked && (!self.clients().is_empty() || self.data.roblox_count > 0)
    }

    #[cfg(feature = "shot")]
    pub fn stand(&mut self, open: bool, asking: bool) {
        (self.open, self.asking) = (open, asking);
        self.life.settle();
    }
}

fn dropped(c: &MiniRow) -> bool {
    !matches!(c.state.as_str(), "game" | "menu")
}

fn mini(t: &mut ToolPage) -> Option<&mut Mini> {
    match &mut t.body {
        Body::Mini(m) => Some(m),
        _ => None,
    }
}

/// Esc takes back the question, then closes the bar, then hides it.
pub fn key(t: &mut ToolPage, key: &str, cx: &mut Context<ToolPage>) -> bool {
    if key != "escape" {
        return false;
    }
    let link = t.link;
    if let Some(m) = mini(t) {
        if m.asking {
            m.asking = false;
        } else if m.open {
            m.shut();
        } else {
            link.act(MiniAct::Hide);
        }
        cx.notify();
    }
    true
}

fn did(t: &mut ToolPage, what: Did, cx: &mut Context<ToolPage>) {
    let link = t.link;
    let Some(m) = mini(t) else { return };
    if !m.life.here() {
        return;
    }
    match what {
        Did::Press if m.asking => return,
        Did::Press if m.open => m.shut(),
        Did::Press => m.open = true,
        Did::Over(what, true) => {
            if let Over::Who(id) = &what {
                m.named = Some(id.clone());
            }
            // (Off everything for a moment, it is a new one, where the mouse is now; else it flows there.)
            if m.drop.1.is_none() || m.drop.2.is_some_and(|left| left.elapsed() > FLOWS) {
                m.drop.0 += 1;
            }
            (m.drop.1, m.drop.2) = (Some(what.clone()), None);
            m.over = Some(what);
        }
        Did::Roll(by) => {
            m.turned += by;
            let whole = m.turned.trunc();
            m.turned -= whole;
            let to = (m.first.min(m.last.get()) as f32 + whole).clamp(0., m.last.get() as f32) as usize;
            if to == m.first {
                return;
            }
            m.first = to;
        }
        // (The next one may have said it is under the mouse already.)
        Did::Over(what, false) if m.over.as_ref() == Some(&what) => {
            m.over = None;
            m.drop.2 = Some(Instant::now());
        }
        Did::Over(..) => return,
        Did::Show(id) => {
            if m.settled(&id) && !m.closing.contains_key(&id) {
                link.act(MiniAct::Show { id });
            }
        }
        Did::Close(id) => {
            if !m.settled(&id) || m.closing.contains_key(&id) {
                return;
            }
            m.closing.insert(id.clone(), Instant::now());
            link.act(MiniAct::Close { id });
            // A close that didn't take (Roblox asked something, or hung): its buttons come back.
            cx.spawn(async move |this, cx| {
                cx.background_executor().timer(CLOSE_WAIT).await;
                let _ = this.update(cx, |t, cx| {
                    if let Some(m) = mini(t) {
                        m.closing.retain(|_, at| at.elapsed() < CLOSE_WAIT);
                    }
                    cx.notify();
                });
            })
            .detach();
        }
        Did::Home => link.act(MiniAct::Open),
        Did::Off => {
            if !m.can_close_all() {
                return;
            }
            if m.data.ask_close_all {
                (m.remember, m.asking) = (false, true);
            } else {
                link.act(MiniAct::CloseAll { remember: false });
            }
        }
        Did::Hide => {
            m.shut();
            m.over = None;
            link.act(MiniAct::Hide);
        }
        Did::Remember => m.remember = !m.remember,
        Did::No => m.asking = false,
        Did::Yes => {
            m.asking = false;
            link.act(MiniAct::CloseAll { remember: m.remember });
        }
    }
    cx.notify();
}

/// How far the screen the window's middle stands on goes to its left and right.
fn reach(window: &Window) -> (f32, f32) {
    use windows_sys::Win32::{
        Foundation::{HWND, POINT},
        Graphics::Gdi::{GetMonitorInfoW, MONITOR_DEFAULTTONEAREST, MONITORINFO, MonitorFromPoint},
        UI::WindowsAndMessaging::{GetParent, GetWindowRect},
    };
    let far = (-4000., 4000.);
    let Some(h) = crate::hwnd_of(window) else { return far };
    // SAFETY: plain queries of our own window and its screen into structs on the stack.
    unsafe {
        let mut r = std::mem::zeroed();
        if GetWindowRect(GetParent(h as HWND), &mut r) == 0 {
            return far;
        }
        let at = POINT { x: (r.left + r.right) / 2, y: (r.top + r.bottom) / 2 };
        let mut info: MONITORINFO = std::mem::zeroed();
        info.cbSize = std::mem::size_of::<MONITORINFO>() as u32;
        if GetMonitorInfoW(MonitorFromPoint(at, MONITOR_DEFAULTTONEAREST), &mut info) == 0 {
            return far;
        }
        let k = window.scale_factor();
        ((info.rcWork.left - at.x) as f32 / k, (info.rcWork.right - at.x) as f32 / k)
    }
}

/// Where the window stands on the screen, in its own pixels.
fn place(window: &Window) -> Option<(f32, f32)> {
    use windows_sys::Win32::{
        Foundation::HWND,
        UI::WindowsAndMessaging::{GetParent, GetWindowRect},
    };
    let h = crate::hwnd_of(window)?;
    // SAFETY: a plain query of our own window into a struct on the stack.
    unsafe {
        let mut r = std::mem::zeroed();
        (GetWindowRect(GetParent(h as HWND), &mut r) != 0).then(|| (r.left as f32 / window.scale_factor(), r.top as f32 / window.scale_factor()))
    }
}

/// Its check carries it without a mouse button.
#[cfg(feature = "core")]
pub static CARRIED: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

fn still_held() -> bool {
    #[cfg(feature = "core")]
    if CARRIED.load(std::sync::atomic::Ordering::Relaxed) {
        return true;
    }
    crate::motion::button_down()
}

/// Its motion on to this frame, the next one asked for while there is any.
fn live(m: &mut Mini, window: &mut Window, cx: &App) {
    if cx.reduce_motion() {
        m.life.let_go();
        m.life.settle();
        return;
    }
    // (The button itself says it was let go: the page is told nothing while Windows moves its window.)
    if m.life.held() && !still_held() {
        m.life.let_go();
    }
    let ids: Vec<String> = m.clients().iter().map(|c| c.id.clone()).collect();
    if m.life.step(&ids, || place(window)) {
        window.request_animation_frame();
    }
}

/// Tells the core which part of the window is the bar's: at once when it takes more, once it rests when it takes less.
fn tell_shape(t: &ToolPage, m: &Mini, now: Shape, cx: &mut Context<ToolPage>) {
    if m.shape.replace(now) == now {
        return;
    }
    let link = t.link;
    let say = move |s: Shape| link.send(PageMsg::Shape { x: s.0, w: s.1 });
    let told = m.told.get();
    let ends = |s: Shape| (s.0 - s.1 / 2., s.0 + s.1 / 2.);
    let (a, b) = (ends(told), ends(now));
    let both = if told.1 <= 0. { b } else { (a.0.min(b.0), a.1.max(b.1)) };
    let both = ((both.0 + both.1) / 2., both.1 - both.0);
    m.told.set(both);
    say(both);
    if both == now {
        return;
    }
    cx.spawn(async move |this, cx| {
        cx.background_executor().timer(RESTS).await;
        let _ = this.update(cx, |t, _| {
            if let Some(m) = mini(t)
                && m.shape.get() == now
                && m.told.replace(now) != now
            {
                say(now);
            }
        });
    })
    .detach();
}

/// How often it was drawn (`--mini-window-try` says it: none while nothing changes).
#[cfg(feature = "core")]
pub static DRAWN: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);

pub fn render(t: &mut ToolPage, window: &mut Window, cx: &mut Context<ToolPage>) -> AnyElement {
    if let Some(m) = mini(t) {
        live(m, window, cx);
    }
    let t = &*t;
    let Body::Mini(m) = &t.body else { return div().into_any_element() };
    #[cfg(feature = "core")]
    DRAWN.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    let clients = m.clients();
    let n = clients.len() as i64;
    let all = m.data.roblox_count as i64;
    let playing = clients.iter().filter(|c| c.state == "game").count();
    let out = clients.iter().filter(|c| dropped(c)).count() as i64;
    let (lead, head) = if !m.data.unlocked {
        ("lock", t.t("mini.locked"))
    } else if n == 0 {
        ("screens", if all > 0 { t.tn("tray.openCount", all) } else { t.t("mini.none") })
    } else if playing > 0 {
        ("", t.i18n.tv("gs.playingN", &[("n", &playing.to_string())]))
    } else {
        ("", if out == n { t.t("mini.dropped") } else { t.tn("tray.openCount", n) })
    };
    let ram: i64 = clients.iter().map(|c| c.ram_mb).sum();
    let pictures = cx.has_global::<crate::images::Images>();
    let hues = crate::pages::stats::hues_of(m.games.iter().map(String::as_str));
    let who = clients
        .iter()
        .map(|c| {
            let off = m.closing.contains_key(&c.id);
            Who {
                id: c.id.clone(),
                pop: m.life.pop(&c.id),
                face: c.avatar_url.as_deref().filter(|_| pictures).and_then(|url| crate::images::pic_sq(url, 28., cx)),
                icon: c.icon_url.as_deref().filter(|_| pictures).and_then(|url| crate::images::pic_sq(url, 28., cx)),
                hue: hues.get(&c.game).copied().unwrap_or(250.),
                name: c.name.clone(),
                note: if off { t.t("mini.closing") } else { c.game.clone() },
                ram: if c.ram_mb > 0 { mb(c.ram_mb) } else { String::new() },
                bad: dropped(c),
                off,
            }
        })
        .collect();
    let b = Bar {
        who,
        lead,
        head,
        ram: if ram > 0 { mb(ram) } else { String::new() },
        open: m.open,
        asking: m.asking,
        ask: Ask { title: t.t("t.closeAllTitle"), more: t.tn("t.closeAllN", all.max(n)), again: t.t("common.dontAsk"), no: t.t("common.cancel"), yes: t.t("t.closeAllOk"), remember: m.remember },
        over: m.over.clone(),
        named: m.named.clone(),
        from: m.first,
        drop: m.drop.1.clone().map(|what| (m.drop.0, what)),
        can_close: m.can_close_all(),
        names: [t.t("tray.open"), t.t("sys.closeAll"), t.t("mini.hide")],
        reach: reach(window),
        moves: m.moves,
        now: m.life.now(),
    };
    let s = b.sizes(window);
    m.last.set(clients.len() - s.seen.min(clients.len()));
    m.want.set((s.window, strip::BAR + strip::ROOM * 2.));
    // (Room for the glass that trails behind it.)
    tell_shape(t, m, (s.dx, s.now + if m.life.held() { life::TAIL.0 * 2. } else { 0. }), cx);
    let page = cx.entity().downgrade();
    let carry = {
        let (page, link) = (page.clone(), t.link);
        move |cx: &mut App| {
            let _ = page.update(cx, |t, cx| {
                if let Some(m) = mini(t).filter(|m| m.life.here()) {
                    m.life.hold();
                    link.drag();
                }
                cx.notify();
            });
        }
    };
    let tell: strip::Tell = Rc::new(move |what, _, cx| {
        let _ = page.update(cx, |t, cx| did(t, what, cx));
    });
    // (On the bar itself: it keeps the mouse from what is under it.)
    let from = m.from.clone();
    div().id("mini").size_full().relative().text_color(c(WHITE)).child(strip::bar(b, s, tell, move |d| drag_row_with(d, from, carry))).into_any_element()
}

/// BLOXKEEP_SHOT_STRIP=<a picture's file>: the bar over that picture, in place of the app, with the shot's accounts;
/// _N=<how many>, _OPEN=1 open, _BAD=1 one dropped, _ASK=1 asking, _LOCK=1 locked, _OVER=<a1, a2… or off> the mouse on it, _PICS=<the folder of the site's game pictures>.
#[cfg(feature = "shot")]
pub fn shot(root: &crate::shell::Root, window: &mut Window, cx: &mut Context<crate::shell::Root>) -> Option<AnyElement> {
    use std::cell::RefCell;
    thread_local!(static PAGE: RefCell<Option<Entity<ToolPage>>> = const { RefCell::new(None) });
    let file = std::env::var_os("BLOXKEEP_SHOT_STRIP")?;
    let has = |k: &str| std::env::var_os(format!("BLOXKEEP_SHOT_STRIP_{k}")).is_some();
    let accounts: Vec<_> = root.accounts().to_vec();
    if accounts.is_empty() {
        return None;
    }
    let page = PAGE.with_borrow(|p| p.clone()).unwrap_or_else(|| {
        let n = std::env::var("BLOXKEEP_SHOT_STRIP_N").ok().and_then(|v| v.parse().ok()).unwrap_or(3usize);
        let pic = |i: usize| {
            let dir = std::env::var("BLOXKEEP_SHOT_STRIP_PICS").unwrap_or_default();
            format!("{dir}/{}.png", ["6aba8aa4fe519c21", "747504bd4ce48903", "f7d1c331896aad33", "39e2c108796739e9"][i % 4])
        };
        let clients = (0..n)
            .map(|i| {
                let a = &accounts[i % accounts.len()];
                let bad = has("BAD") && (i == 1 || i == 20);
                MiniRow {
                    id: format!("a{i}"),
                    name: a.label.clone(),
                    game: if bad { root.tr("mini.dropped") } else { ["Blox Fruits", "Grow a Garden", "Adopt Me!", "Brookhaven"][i % 4].into() },
                    pid: 10 + i as i32,
                    ram_mb: 960 + 70 * i as i64,
                    state: if bad { "disconnected" } else { "game" }.into(),
                    avatar_url: a.avatar_url.clone(),
                    icon_url: Some(pic(i)),
                }
            })
            .collect();
        let lock = has("LOCK");
        let view = MiniView { unlocked: !lock, clients: if lock { Vec::new() } else { clients }, roblox_count: if lock { 0 } else { n as i32 }, ask_close_all: true, ..Default::default() };
        let words = root.i18n.clone();
        let made = cx.new(|cx| {
            let mut t = ToolPage::new(0, bk_base::events::ToolKind::Mini, words, window, cx);
            let mut m = Mini::new(view);
            m.stand(has("OPEN"), has("ASK"));
            if let Ok(on) = std::env::var("BLOXKEEP_SHOT_STRIP_OVER") {
                m.over = Some(if on == "off" { Over::Off } else { Over::Who(on) });
                m.drop = (1, m.over.clone(), None);
            }
            t.body = Body::Mini(m);
            t
        });
        PAGE.with_borrow_mut(|p| *p = Some(made.clone()));
        made
    });
    Some(
        div()
            .absolute()
            .inset_0()
            .occlude()
            .bg(c(RAISED))
            .child(img(std::path::PathBuf::from(file)).absolute().inset_0().size_full().object_fit(ObjectFit::Cover))
            .child(div().absolute().left_0().right_0().top(px(42.)).h(px(82.)).child(page))
            .into_any_element(),
    )
}

#[cfg(test)]
mod tests {
    use super::{Mini, MiniRow, MiniView};

    #[test]
    fn dropped_accounts_come_first_only_among_many() {
        let view = |n: usize| MiniView {
            unlocked: true,
            clients: (0..n).map(|i| MiniRow { id: i.to_string(), state: if i % 3 == 2 { "disconnected" } else { "game" }.into(), ..Default::default() }).collect(),
            ..Default::default()
        };
        let order = |n| Mini::new(view(n)).clients().iter().map(|c| c.id.clone()).collect::<Vec<_>>().join(" ");
        assert_eq!(order(4), "0 1 2 3");
        assert_eq!(order(8), "2 5 0 1 3 4 6 7");
    }
}
