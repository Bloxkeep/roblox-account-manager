//! The pets' place in the window (what they do: pet/brain.rs, their pictures: pet.rs): the ground it walks on (the
//! window's foot, the status bar's pills standing on it), the mouse on it, and its menu. It is painted alone at each of
//! its frames in the part over the page, under the pills taken out of the bar, the notices, the menus and the dialogs;
//! with the window behind it stands still and asks for nothing.
use std::{cell::RefCell, rc::Rc, time::Duration};

use gpui_kit::{
    component::input::{InputEvent, InputState},
    prelude::*,
    *,
};

use super::{Root, capsule};
use crate::{
    kit::*,
    pages::accounts::pop_alive,
    pet::{self, Pet, Press, brain},
    theme::*,
};

/// The menu's width.
const MENU: f32 = 352.;
/// And its height.
const MENU_TALL: f32 = 116.;
/// How far the button goes down before what it holds is carried.
const CARRY: f32 = 5.;

#[derive(Default)]
pub struct Data {
    pet: Rc<RefCell<Pet>>,
    menu: bool,
    /// Whose menu it is.
    whose: usize,
    /// Its name being changed.
    name: Option<Entity<InputState>>,
}

fn xy(p: Point<Pixels>) -> (f32, f32) {
    (f32::from(p.x), f32::from(p.y))
}

impl Root {
    pub(super) fn pet_layer(&mut self, window: &mut Window, cx: &mut Context<Self>) -> Option<AnyElement> {
        #[cfg(feature = "shot")]
        let on = pet::on() || std::env::var_os("BLOXKEEP_SHOT_PET").is_some();
        #[cfg(not(feature = "shot"))]
        let on = pet::on();
        if !on || self.frame.locked || self.frame.lost {
            self.pet.pet.borrow_mut().gone();
            (self.pet.menu, self.pet.name) = (false, None);
            return None;
        }
        let v = window.viewport_size();
        let (w, h) = (f32::from(v.width), f32::from(v.height));
        let mut pills = Vec::new();
        for p in capsule::Pill::ALL {
            if self.fly.out(p) || (p == capsule::Pill::Music && self.music(cx).is_none()) {
                continue;
            }
            if let Some(b) = capsule::pill_at(p) {
                pills.push(brain::Ledge { x0: f32::from(b.left()), x1: f32::from(b.right()), y: f32::from(b.top()) });
            }
        }
        let ground = brain::Ground { x0: RAIL + GAP, x1: w - GAP, foot: h - 6., pills, rests: Vec::new() };
        let open = self.accounts_in(cx).iter().filter(|a| crate::pages::accounts::is_local(a)).count();
        {
            let mut p = self.pet.pet.borrow_mut();
            p.here(ground, &pet::out());
            // (One more Roblox window came up: they are glad.)
            if p.open.replace(open).is_some_and(|was| open > was) {
                p.cats.iter_mut().for_each(|c| c.cheer());
            }
        }
        #[cfg(feature = "shot")]
        self.pet_shot(window, cx);

        let (pet, this) = (self.pet.pet.clone(), cx.entity());
        let body = canvas(
            |bounds, window, _| window.insert_hitbox(bounds, HitboxBehavior::Normal),
            move |_, hitbox, window, cx| {
                pet_mouse(&this, &pet, &hitbox, window);
                let pet = pet.clone();
                window.paint_live(
                    Rc::new(move |window, cx| {
                        let mut p = pet.borrow_mut();
                        #[cfg(feature = "shot")]
                        let began = std::time::Instant::now();
                        let looked = look_round(&p, window);
                        #[cfg(feature = "shot")]
                        if std::env::var_os("BLOXKEEP_SHOT_CARD").is_some() {
                            eprintln!("[pet] looked round in {} us, {}", began.elapsed().as_micros(), if looked.is_some() { "anew" } else { "the same" });
                        }
                        if let Some((found, free)) = looked {
                            p.sees(found, free);
                        }
                        let moving = looping();
                        let next = if moving {
                            p.go_on()
                        } else {
                            p.set_down();
                            Duration::ZERO
                        };
                        if p.cats.is_empty() {
                            return;
                        }
                        pet::draw(&p.cats, window);
                        if p.over || p.press.is_some() {
                            window.set_window_cursor_style(match p.press {
                                Some((_, Press::Cat { lifted: true, .. } | Press::Ball)) => CursorStyle::ClosedHand,
                                _ => CursorStyle::PointingHand,
                            });
                        }
                        if moving && next.is_zero() {
                            crate::motion::ask_step(window, cx);
                        } else if moving {
                            crate::motion::ask_after(window, next, cx);
                        }
                    }),
                    cx,
                );
            },
        )
        .absolute()
        .inset_0();
        let menu = pop_alive("pet-pop", self.pet.menu).then(|| self.pet_menu((w, h), cx));
        Some(div().absolute().inset_0().child(body).children(menu).into_any_element())
    }

    fn pet_menu_shut(&mut self, cx: &mut Context<Self>) {
        self.pet_name_kept(cx);
        self.pet.menu = false;
        self.pet.pet.borrow_mut().cats.iter_mut().for_each(|c| c.asked = false);
        self.over_changed(cx);
    }

    /// Esc: the name box, the menu, then what it plays with (true when there was one to put away).
    pub(super) fn pet_esc(&mut self, cx: &mut Context<Self>) -> bool {
        if self.pet.name.take().is_some() {
            self.over_changed(cx);
            return true;
        }
        if self.pet.menu {
            self.pet_menu_shut(cx);
            return true;
        }
        let mut p = self.pet.pet.borrow_mut();
        let mut had = false;
        for c in &mut p.cats {
            if c.light.is_some() {
                c.light_out();
                had = true;
            } else if c.ball.is_some_and(|b| b.how == brain::Hold::Hand) {
                c.take_ball_away();
                had = true;
            }
        }
        had
    }

    /// The name typed is kept.
    fn pet_name_kept(&mut self, cx: &mut Context<Self>) {
        if let Some(e) = self.pet.name.take() {
            pet::set_name(self.pet.whose, &input_text(&e, cx));
            self.over_changed(cx);
        }
    }

    fn pet_rename(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let e = cx.new(|cx| InputState::new(window, cx).default_value(pet::name(self.pet.whose)));
        cx.subscribe(&e, |r: &mut Root, e, ev: &InputEvent, cx| {
            if matches!(ev, InputEvent::PressEnter { .. } | InputEvent::Blur) && r.pet.name.as_ref() == Some(&e) {
                r.pet_name_kept(cx);
            }
        })
        .detach();
        e.update(cx, |s, cx| {
            s.focus(window, cx);
            s.select_all(window, cx);
        });
        self.pet.name = Some(e);
        self.over_changed(cx);
    }

    fn pet_menu(&self, (w, h): (f32, f32), cx: &mut Context<Self>) -> AnyElement {
        let (x, y) = self.pet.pet.borrow_mut().cat(self.pet.whose).map_or((w / 2., h), |c| (c.x, c.y));
        // (Over where it stands, a hop's height clear of it.)
        let p = self.pet.pet.borrow();
        let on = p.cats.iter().find(|c| c.kind == self.pet.whose).and_then(|c| c.on);
        let y = p.world.level(on).at(x).max(y);
        drop(p);
        // One thing to do with it: its mark over its name.
        let act = |id: &'static str, mark: &'static str, words: String, f: fn(&mut Pet, usize, (f32, f32))| {
            hot(id)
                .flex_1()
                .min_w_0()
                .h(px(62.))
                .px(px(2.))
                .rounded(px(R_M))
                .flex()
                .flex_col()
                .items_center()
                .justify_center()
                .gap(px(6.))
                .cursor_pointer()
                .child(icon(mark, 20., c(TEXT)))
                .child(div().w_full().text_center().truncate().text_size(px(T_S)).text_color(c(TEXT_2)).child(words))
                .on_click(cx.listener(move |r, e: &ClickEvent, _, cx| {
                    r.pet_menu_shut(cx);
                    f(&mut r.pet.pet.borrow_mut(), r.pet.whose, xy(e.position()));
                    if id == "pet-light" {
                        r.toast = Some((r.tr("pet.lightOut"), "info".into()));
                        cx.notify();
                    }
                }))
        };
        let head = match &self.pet.name {
            Some(e) => div().h(px(32.)).child(field(e, None).h(px(32.))),
            None => div()
                .h(px(32.))
                .pl(px(8.))
                .flex()
                .items_center()
                .gap(px(4.))
                .child(div().min_w_0().truncate().text_size(px(T_M)).font_weight(FontWeight::SEMIBOLD).text_color(c(TEXT)).child(pet::name(self.pet.whose)))
                .child(IconButton::new("pet-rename", "edit").size(28.).tip(self.tr("pet.rename")).on_click(cx.listener(|r, _, window, cx| r.pet_rename(window, cx))))
                .child(div().flex_1())
                .child(
                    hot("pet-away")
                        .h(px(28.))
                        .px(px(10.))
                        .rounded(px(R_S))
                        .flex()
                        .items_center()
                        .cursor_pointer()
                        .text_size(px(T_S))
                        .text_color(c(TEXT_2))
                        .child(self.tr("pet.away"))
                        .on_click(cx.listener(|r, _, _, cx| {
                            r.pet_menu_shut(cx);
                            pet::set_out(r.pet.whose, false);
                            r.toast = Some((r.tr("pet.awaySaid").replace("{name}", &pet::name(r.pet.whose)), "info".into()));
                            cx.notify();
                        })),
                ),
        };
        let menu = div()
            .id("pet-menu")
            .occlude()
            .w(px(MENU))
            .p(px(6.))
            .rounded(px(R_L))
            .bg(c(RAISED))
            .border_1()
            .border_color(c(LINE))
            .flex()
            .flex_col()
            .gap(px(4.))
            .on_mouse_down_out(cx.listener(|r, _, _, cx| {
                if r.pet.menu {
                    r.pet_menu_shut(cx);
                }
            }))
            .child(head)
            .child(
                div()
                    .flex()
                    .gap(px(2.))
                    .child(act("pet-stroke", "petStroke", self.tr("pet.stroke"), |p, k, _| on_one(p, k, |c, _| c.pat())))
                    .child(act("pet-feed", "petFeed", self.tr("pet.feed"), |p, k, _| on_one(p, k, |c, g| c.feed(g))))
                    .child(act("pet-yarn", "petYarn", self.tr("pet.yarn"), give_ball))
                    .child(act("pet-light", "petLight", self.tr("pet.light"), |p, _, at| shine(p, at)))
                    .child(act("pet-bed", "petSleep", self.tr("pet.bed"), |p, k, _| on_one(p, k, |c, g| c.to_bed(g)))),
            );
        let left = (x - MENU / 2.).clamp(RAIL + GAP, (w - MENU - GAP).max(RAIL + GAP));
        // (High up in the window there is no room over it: under what it stands on.)
        let at = div().absolute().left(px(left));
        if y - brain::TALL - 26. < MENU_TALL + 48. {
            return at.top(px(y + 12.)).child(pop("pet-pop", self.pet.menu, menu)).into_any_element();
        }
        at.bottom(px(h - y + brain::TALL + 26.)).child(pop("pet-pop", self.pet.menu, menu).rising()).into_any_element()
    }

    /// A hidden shot's cat: BLOXKEEP_SHOT_PET=<what it is asked to do>, a second in.
    #[cfg(feature = "shot")]
    fn pet_shot(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        thread_local!(static ASKED: std::cell::Cell<bool> = const { std::cell::Cell::new(false) });
        let Ok(what) = std::env::var("BLOXKEEP_SHOT_PET") else { return };
        if ASKED.with(|a| a.replace(true)) {
            return;
        }
        let at = window.viewport_size();
        let at = (f32::from(at.width) * 0.7, f32::from(at.height) - 60.);
        let again = what.strip_prefix("poke").map(|n| n.parse::<usize>().unwrap_or(0));
        cx.spawn(async move |this, cx| {
            cx.background_executor().timer(Duration::from_millis(800)).await;
            let _ = this.update(cx, |r, cx| {
                r.pet.menu = what == "menu";
                {
                    let mut p = r.pet.pet.borrow_mut();
                    let p = &mut *p;
                    let Some(kind) = p.cats.first().map(|c| c.kind) else { return };
                    r.pet.whose = kind;
                    p.cats.iter_mut().for_each(|c| c.mouse_at(Some(at)));
                    match what.as_str() {
                        "menu" => on_one(p, kind, |c, _| c.called()),
                        "dizzy" => on_one(p, kind, |c, _| c.dizzy()),
                        "stroke" => on_one(p, kind, |c, _| c.pat()),
                        "feed" => on_one(p, kind, |c, g| c.feed(g)),
                        "yarn" => {
                            let x = p.cats[0].x;
                            give_ball(p, kind, (x, at.1 - 200.));
                            on_one(p, kind, |c, _| c.throw((420., -200.)));
                        }
                        "light" => shine(p, at),
                        "bed" => on_one(p, kind, |c, g| c.to_bed(g)),
                        "lift" => {
                            p.cats[0].lift(at);
                            p.cats[0].mouse_at(Some((at.0 - 200., at.1 - 260.)));
                        }
                        _ => {}
                    }
                }
                r.over_changed(cx);
            });
            // ("poke<n>": every pet answers a click, each another way, again and again.)
            while let Some(n) = again {
                cx.background_executor().timer(Duration::from_millis(1700)).await;
                let went = this.update(cx, |r, cx| {
                    r.pet.pet.borrow_mut().cats.iter_mut().enumerate().for_each(|(i, c)| c.answer((n + i) % brain::ANSWERS));
                    r.over_changed(cx);
                });
                if went.is_err() {
                    return;
                }
            }
        })
        .detach();
    }
}

fn on_one(p: &mut Pet, kind: usize, f: impl FnOnce(&mut brain::Cat, &brain::Ground)) {
    let on = p.cat(kind).and_then(|c| c.on);
    let ground = p.world.level(on);
    if let Some(c) = p.cat(kind) {
        f(c, &ground);
    }
}

thread_local! {
    /// The page as the pets last looked at it, summed up.
    static SEEN: std::cell::Cell<u64> = const { std::cell::Cell::new(0) };
    /// How many views had been painted then, how wide and high the ground was, and when.
    static LOOKED: std::cell::Cell<(u64, u64, Option<std::time::Instant>)> = const { std::cell::Cell::new((0, 0, None)) };
}

/// What the page shows for them to stand on, when it isn't what it was. (Of the frame being painted: what lies under
/// them is in it by now, and nothing has to tell of itself.)
fn look_round(p: &Pet, window: &Window) -> Option<(Vec<brain::Found>, Vec<(f32, f32)>)> {
    let k = 1. / window.scale_factor();
    let base = &p.world.base;
    // (Only they moved since: the page is as it was. What lies outside the pages, a menu or a notice, is not told of by
    // that number: looked at now and then.)
    let ground = [base.x0, base.x1, base.foot, base.pills.len() as f32].iter().fold(0u64, |s, v| (s.rotate_left(7) ^ v.to_bits() as u64).wrapping_mul(0x9e37_79b9_7f4a_7c15));
    let (views, was, at) = LOOKED.get();
    if (views, was) == (window.views_painted(), ground) && at.is_some_and(|t| t.elapsed() < Duration::from_millis(200)) {
        return None;
    }
    LOOKED.set((window.views_painted(), ground, Some(std::time::Instant::now())));
    let mut seen = Vec::new();
    let mut sum = 0u64;
    let whole = window.viewport_size();
    let whole = f32::from(whole.width) * f32::from(whole.height);
    window.painted_so_far(|q| {
        let (bounds, mask) = match q {
            Painted::Box { bounds, mask, .. } | Painted::Mark { bounds, mask, .. } | Painted::Picture { bounds, mask, .. } => (bounds, mask),
        };
        let shown = bounds.intersect(&mask);
        let [x0, y0, x1, y1] = [shown.left(), shown.top(), shown.right(), shown.bottom()].map(|v| v.0 * k);
        if x1 <= x0 || y1 <= y0 {
            return;
        }
        // (Its own top edge is out of sight: nothing to stand on there.)
        let cut = bounds.top().0 * k < y0 - 1.;
        let large = (x1 - x0) * (y1 - y0) > whole * 0.8;
        let what = match q {
            Painted::Box { fill, edge, .. } => {
                if x1 - x0 < 24. || y1 - y0 < 26. || large || (fill < 0.02 && edge < 0.04) {
                    return;
                }
                if cut && fill < 0.9 {
                    return;
                }
                brain::Seen::Box { x0, y0: if cut { -1. } else { y0 }, x1, y1, whole: fill > 0.9 }
            }
            Painted::Mark { id, .. } => brain::Seen::Mark { x0, y0, x1, y1, id },
            Painted::Picture { id, round, .. } => {
                if large {
                    return;
                }
                // (A card's own picture, as wide as it: one stands on it. Small ones are things to see.)
                if round && x1 - x0 >= 110. && y1 - y0 >= 60. && !cut {
                    seen.push(brain::Seen::Box { x0, y0, x1, y1, whole: true });
                    return;
                }
                if y1 - y0 > 120. {
                    return;
                }
                brain::Seen::Mark { x0, y0, x1, y1, id }
            }
        };
        let bits = |v: f32| (v * 4.).round() as i32 as u32 as u64;
        for v in [bits(x0) << 32 | bits(y0), bits(x1) << 32 | bits(y1)] {
            sum = (sum.rotate_left(7) ^ v).wrapping_mul(0x9e37_79b9_7f4a_7c15);
        }
        if let brain::Seen::Mark { id, .. } = what {
            sum = (sum.rotate_left(7) ^ id).wrapping_mul(0x9e37_79b9_7f4a_7c15);
        }
        seen.push(what);
    });
    sum = sum.rotate_left(7) ^ ground;
    (SEEN.replace(sum) != sum || p.world.bare()).then(|| (brain::find(&seen, base), brain::free(&seen, base)))
}

/// The one ball there is, in the hand for `kind`.
fn give_ball(p: &mut Pet, kind: usize, at: (f32, f32)) {
    for c in p.cats.iter_mut().filter(|c| c.kind != kind) {
        c.light_out();
        if c.ball.is_some() {
            c.take_ball_away();
        }
    }
    on_one(p, kind, |c, _| c.give_ball(at));
}

/// The light, for all of them.
fn shine(p: &mut Pet, at: (f32, f32)) {
    // (Side by side in the order they stand, so none hides another.)
    let mut all: Vec<_> = p.cats.iter_mut().filter(|c| c.held.is_none() && !c.asleep()).collect();
    all.sort_by(|a, b| a.x.total_cmp(&b.x));
    let mid = (all.len() as f32 - 1.) / 2.;
    for (i, c) in all.into_iter().enumerate() {
        c.aside = (i as f32 - mid) * 54.;
        c.shine(at);
    }
}

/// The mouse on the pets and on their ball. (They move at every frame, and the page under them is kept as it was drawn: no
/// box of theirs can be laid for the mouse, so what it does is looked at before anything else gets it. Under a menu, a
/// dialog, a notice or a pill's form the mouse is not theirs: `hitbox`, the window's whole box, doesn't have it then.)
fn pet_mouse(root: &Entity<Root>, pet: &Rc<RefCell<Pet>>, hitbox: &Hitbox, window: &mut Window) {
    let (p, box_) = (pet.clone(), hitbox.clone());
    window.on_mouse_event(move |e: &MouseMoveEvent, phase, window, cx| {
        if phase != DispatchPhase::Capture {
            return;
        }
        let mut p = p.borrow_mut();
        let p = &mut *p;
        let at = xy(e.position);
        p.note(at);
        // (Let go where no word of it came.)
        if p.press.is_some() && e.pressed_button != Some(MouseButton::Left) {
            let_go(p);
        }
        let mine = box_.is_hovered(window);
        let look = |p: &Pet| (p.cats.iter().map(|c| (c.look().strip, c.on_the_move())).collect::<Vec<_>>(), p.over);
        let was = look(p);
        if let Some((kind, Press::Cat { from, lifted })) = p.press.as_mut()
            && !*lifted
            && (at.0 - from.0).hypot(at.1 - from.1) > CARRY
        {
            *lifted = true;
            let kind = *kind;
            on_one(p, kind, |c, _| c.lift(at));
        }
        let to = (mine || p.press.is_some()).then_some(at);
        p.cats.iter_mut().for_each(|c| c.mouse_at(to));
        p.over = mine && p.cats.iter().all(|c| c.light.is_none()) && p.cats.iter().any(|c| c.hit(at.0, at.1) || c.on_ball(at.0, at.1));
        if look(p) != was {
            window.redraw();
        }
        if p.press.is_some() {
            cx.stop_propagation();
        }
    });
    let p = pet.clone();
    window.on_mouse_event(move |_: &MouseExitEvent, phase, _, _| {
        if phase == DispatchPhase::Capture {
            p.borrow_mut().cats.iter_mut().for_each(|c| c.mouse_at(None));
        }
    });
    let (p, box_, root_) = (pet.clone(), hitbox.clone(), root.clone());
    window.on_mouse_event(move |e: &MouseDownEvent, phase, window, cx| {
        if phase != DispatchPhase::Capture || !box_.is_hovered(window) {
            return;
        }
        let at = xy(e.position);
        let mut asked = None;
        {
            let mut p = p.borrow_mut();
            let p = &mut *p;
            let of = |f: &dyn Fn(&brain::Cat) -> bool| p.cats.iter().rev().find(|c| f(c)).map(|c| c.kind);
            let in_hand = of(&|c| c.ball.is_some_and(|b| b.how == brain::Hold::Hand));
            let lit = of(&|c| c.light.is_some()).is_some();
            let (ball, cat) = (of(&|c| c.on_ball(at.0, at.1)), of(&|c| c.hit(at.0, at.1)));
            match (e.button, in_hand, ball, cat) {
                (MouseButton::Left, Some(k), ..) => p.press = Some((k, Press::Ball)),
                (MouseButton::Left, ..) if lit => return,
                // (Wherever it is: the light is where the mouse is.)
                (MouseButton::Right, ..) if lit => p.cats.iter_mut().for_each(|c| c.light_out()),
                (MouseButton::Left, _, Some(k), _) => {
                    give_ball(p, k, at);
                    p.press = Some((k, Press::Ball));
                }
                (MouseButton::Left, _, _, Some(k)) => p.press = Some((k, Press::Cat { from: at, lifted: false })),
                (MouseButton::Right, Some(k), ..) => on_one(p, k, |c, _| c.take_ball_away()),
                (MouseButton::Right, _, _, Some(k)) => asked = Some(k),
                _ => return,
            }
        }
        if let Some(k) = asked {
            root_.update(cx, |r, cx| ask(r, k, cx));
        }
        window.redraw();
        cx.stop_propagation();
    });
    let (p, root) = (pet.clone(), root.clone());
    window.on_mouse_event(move |e: &MouseUpEvent, phase, window, cx| {
        if phase != DispatchPhase::Capture || e.button != MouseButton::Left || p.borrow().press.is_none() {
            return;
        }
        let clicked = p.borrow().press.and_then(|p| matches!(p.1, Press::Cat { lifted: false, .. }).then_some(p.0));
        let_go(&mut p.borrow_mut());
        if let Some(k) = clicked {
            root.update(cx, |r, cx| ask(r, k, cx));
        }
        window.redraw();
        cx.stop_propagation();
    });
}

/// What the button held goes: the pet drops, the ball flies.
fn let_go(p: &mut Pet) {
    let v = p.speed();
    match p.press.take() {
        Some((k, Press::Cat { lifted: true, .. })) => on_one(p, k, |c, _| c.let_go(v)),
        Some((k, Press::Ball)) => p.throw(k),
        _ => {}
    }
}

/// Clicked: it answers, and its menu comes (clicked again, it answers again and the menu stays).
fn ask(r: &mut Root, kind: usize, cx: &mut Context<Root>) {
    if r.pet.menu && r.pet.whose != kind {
        r.pet_menu_shut(cx);
    }
    (r.pet.menu, r.pet.whose) = (true, kind);
    on_one(&mut r.pet.pet.borrow_mut(), kind, |c, _| c.called());
    r.over_changed(cx);
}
