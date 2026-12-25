// What a pill shows while it hangs on the window's top edge (fly.rs moves it there): an icon beside an open one, a line
// at rest, more of it with the mouse on it, and all of it once it is pressed. Not the bar's forms again: the left one
// opens as a stage with the game behind and the accounts playing it standing on it, the song as its cover, the right one
// as five strips of cloth hung on the edge, the ones that are on a little lower.
use bk_base::cmd::Cmd;

use super::capsule::{Pill, Show, lift, multi_now, song_ground};
use super::fly::{BUTTONS, Face, LEFT, mix, quiet, sm};
use super::*;

const LINE: f32 = 40.;
const MORE: f32 = 82.;
const STAGE: (f32, f32) = (760., 250.);
/// The stage's own place in it: from its left, and how tall the picture is.
const STAGE_AT: f32 = 244.;
const STAGE_H: f32 = 190.;
const SONG: (f32, f32) = (560., 214.);
const STRIPS: (f32, f32) = (700., 188.);
const STRIP_H: f32 = 150.;
/// How much lower a strip hangs that is on, and one the mouse is on.
const ON_BY: f32 = 16.;
const PULLED_BY: f32 = 7.;
/// The accounts on the stage: as far apart as they stand at most and at least.
const APART: (f32, f32) = (144., 80.);
const ICON: f32 = 24.;

/// What the left one tells about the windows.
struct Now {
    open: Vec<AccountDto>,
    /// The games they are in, the one with the most of them first: its name, its picture, its place.
    games: Vec<(String, Option<String>, i64)>,
    since: Option<i64>,
    windows: i64,
    ram: f64,
}

fn time(t: i64) -> String {
    crate::time::clock(crate::time::now_secs() - t)
}

fn picture(url: Option<&str>, size: f32, r: f32, cx: &mut App) -> Div {
    let d = div().size(px(size)).flex_none().rounded(px(r)).overflow_hidden();
    match url.filter(|u| !u.is_empty()).and_then(|u| images::pic_sq(u, size, cx)) {
        Some(p) => d.child(img(p).size_full().rounded(px(r)).object_fit(ObjectFit::Cover)),
        None => d.bg(ca(WHITE, 0.08)).flex().items_center().justify_center().child(icon("roblox", (size * 0.5).round(), ca(TEXT, 0.7))),
    }
}

/// Pressed for itself, not for the pill it is in. (`no_pick` stands around it, which takes no room around what is placed
/// by hand.)
fn its_own(el: Stateful<Div>) -> Stateful<Div> {
    el.on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
}

/// A switch as it stands, not one to press.
fn switch(on: bool) -> Div {
    div()
        .relative()
        .w(px(28.))
        .h(px(16.))
        .flex_none()
        .rounded_full()
        .bg(if on { c(FACE) } else { ca(TEXT, 0.22) })
        .child(div().absolute().top(px(2.)).left(px(if on { 14. } else { 2. })).size(px(12.)).rounded_full().bg(if on { c(INK) } else { c(TEXT) }))
}

impl Root {
    fn windows_now(&self, cx: &App) -> Now {
        let m = self.metrics(cx);
        let open: Vec<AccountDto> = self.accounts_in(cx).iter().filter(|a| pages::accounts::is_local(a)).cloned().collect();
        let mut games: Vec<(String, Option<String>, i64, usize)> = Vec::new();
        for g in open.iter().filter_map(|a| a.game()) {
            let name = crate::pages::home::clean(&g.name);
            match games.iter_mut().find(|x| x.0 == name) {
                Some(x) => x.3 += 1,
                None => games.push((name, g.icon_url.clone(), if g.start_place_id > 0 { g.start_place_id } else { g.place_id }, 1)),
            }
        }
        games.sort_by_key(|g| std::cmp::Reverse(g.3));
        let since = open.iter().filter_map(|a| a.since()).min();
        let ram = m.accounts.iter().filter(|x| open.iter().any(|a| a.id == x.id)).map(|x| x.ram_mb as f64).sum();
        Now { games: games.into_iter().map(|g| (g.0, g.1, g.2)).collect(), since, windows: (m.roblox_count as i64).max(open.len() as i64), ram, open }
    }

    fn line_name(&self, now: &Now) -> String {
        match now.games.len() {
            1 if !now.games[0].0.is_empty() => now.games[0].0.clone(),
            _ if now.windows == 0 => self.tr("bar.none"),
            _ => self.i18n.tn("bar.windows", now.windows, &[]),
        }
    }

    /// How large each pill's faces on the top edge are, from an icon to all of it.
    pub(super) fn top_sizes(&self, view: (f32, f32), window: &Window, cx: &App) -> [[(f32, f32); 4]; 3] {
        let tw = |s: &str, size: f32| bar_text_w(window, s, size, FontWeight::SEMIBOLD);
        // (All that is left of the edge beside the others' icons and the window's own buttons.)
        let beside = |p: Pill| Pill::ALL.into_iter().filter(|q| *q != p && self.fly.hangs(*q)).count() as f32 * 64.;
        let most = |p: Pill, w: f32| w.min(view.0 - BUTTONS - LEFT - beside(p));
        let bud = (58., LINE);
        let left = match self.fly.launch_coming() {
            Some(l) => {
                let (w, h) = l.borrow().size(view);
                [bud, (320., LINE), (320., LINE), (most(Pill::Left, w), h)]
            }
            None => {
                let now = self.windows_now(cx);
                let icons = if now.windows == 0 { 16. } else { ICON + 13. * (now.games.len().clamp(1, 3) - 1) as f32 };
                let clock = now.since.map_or(0., |_| 14. + tw("00:00:00", 12.5));
                let w = (15. + icons + 9. + tw(&self.line_name(&now), 13.5).min(150.) + clock + 17.).ceil();
                [bud, (w, LINE), (w.max(372.), MORE), if now.open.is_empty() { (most(Pill::Left, 620.), STAGE.1) } else { (most(Pill::Left, STAGE.0), STAGE.1) }]
            }
        };
        let song = self.fly.song.as_ref().map_or(0., |s| tw(&s.title, 13.5).min(150.));
        let word = tw(&self.right_word(cx).0, 13.5).min(150.);
        [
            left,
            [bud, (15. + ICON + 9. + song + 14. + 18. + 16., LINE), (330., MORE), (most(Pill::Music, SONG.0), SONG.1)],
            [bud, (16. + 20. + 9. + word + 12. + 28. + 16., LINE), (330., MORE), (most(Pill::Right, STRIPS.0), STRIPS.1)],
        ]
    }

    /// What the right one says at rest: an update that waits, or Multi-Roblox (in orange when it needs a look).
    fn right_word(&self, cx: &App) -> (String, bool, bool) {
        let st = self.state_in(cx);
        let ready = st.update.status.as_str() == "ready" && !st.update.quiet;
        let (_, _, warn) = multi_now(&st);
        (if ready { self.tr("bar.update") } else { self.tr("multi.title") }, ready, warn)
    }

    /// The ground one hangs with, and whether its words are white on it whatever the theme.
    pub(super) fn top_ground(&self, p: Pill, cx: &mut App) -> (Hsla, bool) {
        match p {
            Pill::Music => (song_ground(self.fly.song.as_ref().and_then(|s| s.cover.as_deref()).and_then(|u| images::tone(u, cx))), true),
            Pill::Left if self.fly.shows(p) && self.fly.launch_shown().is_some_and(|l| l.borrow().items.len() == 1) => (hsla(0., 0., 0.05, 1.), true),
            _ => (c(RAISED_2), !crate::theme::light()),
        }
    }

    /// One face, `size` large. `body`: how far in it its left end is, and how large the body is now with its corner;
    /// `opened`: how open that is; `much`: how much of this face shows.
    #[allow(clippy::too_many_arguments)]
    pub(super) fn top_face(&mut self, p: Pill, face: Face, size: (f32, f32), body: (f32, f32, f32, f32), opened: f32, much: f32, scale: f32, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        match p {
            Pill::Left => match self.fly.launch_shown() {
                Some(l) => match face {
                    Face::Open => {
                        let (at, w, h, r) = body;
                        let show = Show { q: opened, gone: !self.fly.shows(p), inset: (at, 0.), small: (at + 8., 4.), scale, flat: true };
                        let (picture, content, _) = self.launch_form(&l, &show, (w, h, r), size, 1., window, cx);
                        div().relative().size_full().children(picture.map(|p| div().absolute().left(px(-at)).top_0().w(px(w)).h(px(h)).child(p))).child(content).into_any_element()
                    }
                    _ => {
                        let url = l.borrow().items.first().and_then(|i| i.row.game.as_ref()).and_then(|g| g.icon_url.clone());
                        let one = l.borrow().items.len() == 1;
                        if face == Face::Bud {
                            return div().size_full().flex().items_center().justify_center().child(picture(url.as_deref(), ICON, 7., cx)).into_any_element();
                        }
                        let line = self.launch_pill(&l, size.0 - 12., cx);
                        div().relative().size_full().child(div().absolute().left(px(8.)).top(px(4.)).child(line)).when(one, |d| d.child(div().absolute().left(px(13.)).top(px(9.)).child(picture(url.as_deref(), 22., 6., cx)))).into_any_element()
                    }
                },
                None => self.top_windows(face, size, much, cx),
            },
            Pill::Music => self.top_song(face, size, cx).unwrap_or_else(|| div().into_any_element()),
            Pill::Right => self.top_app(face, size, cx),
        }
    }

    // ── The windows ───────────────────────────────────────────────────────────────────────────────────────────────
    fn top_windows(&mut self, face: Face, size: (f32, f32), much: f32, cx: &mut Context<Self>) -> AnyElement {
        let now = self.windows_now(cx);
        let clock = now.since.map(time);
        let icons = |size: f32, r: f32, by: f32, cx: &mut App| {
            let mut row = div().flex().flex_none();
            if now.games.is_empty() {
                return row.child(picture(None, size, r, cx));
            }
            for (i, g) in now.games.iter().take(3).enumerate() {
                row = row.child(picture(g.1.as_deref(), size, r, cx).when(i > 0, |d| d.ml(px(by - size))));
            }
            row
        };
        match face {
            Face::Bud => div().size_full().flex().items_center().justify_center().child(if now.windows == 0 { div().child(icon("roblox", 17., ca(TEXT, 0.75))) } else { picture(now.games.first().and_then(|g| g.1.as_deref()), ICON, 7., cx) }).into_any_element(),
            Face::Pill | Face::Rest => div()
                .size_full()
                .pl(px(15.))
                .pr(px(17.))
                .flex()
                .items_center()
                .gap(px(9.))
                .font_features(tnum())
                .child(if now.windows == 0 { div().flex_none().child(icon("roblox", 16., ca(TEXT, 0.75))) } else { icons(ICON, 7., 13., cx) })
                .child(div().min_w_0().flex_1().truncate().text_size(px(13.5)).font_weight(FontWeight::SEMIBOLD).text_color(c(TEXT)).child(self.line_name(&now)))
                .children(clock.map(|t| div().flex_none().text_size(px(12.5)).text_color(quiet()).child(t)))
                .into_any_element(),
            Face::Peek => {
                let title = if now.windows == 0 { self.tr("pill.noWindows") } else { self.line_name(&now) };
                let sub = match now.games.len() {
                    0 => self.windows_room(cx),
                    1 => Some(self.i18n.tn("mon.nOk", now.open.len() as i64, &[])),
                    _ => Some(now.games.iter().map(|g| g.0.as_str()).collect::<Vec<_>>().join(", ")),
                };
                div()
                    .size_full()
                    .px(px(16.))
                    .flex()
                    .items_center()
                    .gap(px(13.))
                    .font_features(tnum())
                    .child(icons(54., 14., 18., cx))
                    .child(
                        div()
                            .min_w_0()
                            .flex_1()
                            .child(div().truncate().text_size(px(16.)).line_height(px(21.)).font_weight(FontWeight::BOLD).text_color(c(TEXT)).child(title))
                            .children(sub.map(|s| div().truncate().text_size(px(12.5)).line_height(px(18.)).text_color(quiet()).child(s))),
                    )
                    .children(clock.map(|t| {
                        div()
                            .flex_none()
                            .flex()
                            .flex_col()
                            .items_end()
                            .child(div().text_size(px(16.)).line_height(px(21.)).font_weight(FontWeight::BOLD).text_color(c(TEXT)).child(t))
                            .child(div().text_size(px(12.5)).line_height(px(18.)).text_color(quiet()).child(pages::accounts::mb_text(now.ram)))
                    }))
                    .into_any_element()
            }
            Face::Open => self.top_stage(now, size, much, cx),
        }
    }

    /// The accounts' busts, asked for once each.
    fn want_busts(&mut self, open: &[AccountDto], cx: &mut Context<Self>) {
        let ids: Vec<i64> = open.iter().map(|a| a.user_id).filter(|u| *u > 0).filter(|u| self.fly.busts_asked.insert(*u)).collect();
        if ids.is_empty() {
            return;
        }
        let rx = crate::roblox::run(move || Some(crate::roblox::busts(&ids)));
        crate::ask::answer(rx, cx, |r, got, cx| {
            if let Some(got) = got.ok().flatten() {
                r.fly.busts.extend(got);
                r.over_changed(cx);
            }
        });
    }

    /// One more account for the game, or the first: chosen on Home.
    fn top_add(&mut self, place: Option<i64>, cx: &mut Context<Self>) {
        self.pill_led_away(Pill::Left, cx);
        if place.is_some() {
            self.picked = place;
        }
        self.go(Page::Home);
        cx.notify();
    }

    fn top_stage(&mut self, now: Now, size: (f32, f32), much: f32, cx: &mut Context<Self>) -> AnyElement {
        self.want_busts(&now.open, cx);
        let place = now.games.first().map(|g| g.2).filter(|p| *p > 0).or_else(|| crate::pages::home::hero_place(self).filter(|_| now.windows == 0));
        let wide = (size.0 - STAGE_AT - 12.).max(160.);
        let cover = place.and_then(|p| crate::pages::home::look(self, p, "cover")).map(str::to_string);
        let back = match &cover {
            Some(u) => images::pic_at(u, wide, STAGE_H, cx),
            None => now.games.first().and_then(|g| g.1.clone()).filter(|u| !u.is_empty()).and_then(|u| images::pic_at(&u, wide, STAGE_H, cx)),
        };

        // ── What stands beside it ──
        let words = div()
            .absolute()
            .left(px(24.))
            .top(px(20.))
            .w(px(STAGE_AT - 24. - 12.))
            .bottom(px(20.))
            .flex()
            .flex_col()
            .font_features(tnum());
        let ids: Vec<String> = now.open.iter().map(|a| a.id.clone()).collect();
        let button = |el: Button| no_pick(el).flex_1().min_w_0();
        let words = if now.open.is_empty() {
            let m = self.metrics(cx);
            let figure = |name: &str, pct: f64, i: usize| div().child(div().text_size(px(26.)).line_height(px(30.)).font_weight(FontWeight::BOLD).text_color(c(TEXT)).child(format!("{pct:.0}%"))).child(div().text_size(px(12.)).font_weight(FontWeight::SEMIBOLD).text_color(super::capsule::tone(i)).child(name.to_string()));
            words
                .child(div().text_size(px(19.)).line_height(px(24.)).font_weight(FontWeight::BOLD).text_color(c(TEXT)).line_clamp(2).child(if now.windows == 0 { self.tr("pill.noWindows") } else { self.i18n.tn("pill.windows", now.windows, &[]) }))
                .children(self.windows_room(cx).map(|s| div().mt(px(3.)).text_size(px(12.)).line_height(px(17.)).text_color(quiet()).line_clamp(2).child(s)))
                .child(div().mt(px(14.)).flex().gap(px(26.)).child(figure("CPU", m.pc_cpu_pct.unwrap_or(0.), 0)).child(figure("RAM", f64::from(m.used_pct), 1)))
                .child(div().mt_auto().flex().child(no_pick(Button::new("top-pick", self.tr("home.pickAccounts")).small().pill().primary().on_click(cx.listener(move |r, _, _, cx| r.top_add(place, cx))))))
        } else {
            let title = self.line_name(&now);
            words
                .child(div().truncate().text_size(px(17.)).line_height(px(22.)).font_weight(FontWeight::BOLD).text_color(c(TEXT)).child(title))
                .children(now.since.map(|t| div().mt(px(2.)).text_size(px(43.)).line_height(px(54.)).font_weight(FontWeight::BOLD).text_color(c(TEXT)).child(time(t))))
                .child(div().mt(px(4.)).truncate().text_size(px(T_M)).text_color(quiet()).child(format!("{} RAM", pages::accounts::mb_text(now.ram))))
                .child(div().truncate().text_size(px(T_M)).text_color(quiet()).child(self.i18n.tn("mon.nOk", now.open.len() as i64, &[])))
                .child(
                    div()
                        .mt_auto()
                        .flex()
                        .items_center()
                        .gap(px(8.))
                        .child(button(Button::new("top-see", self.i18n.tn("home.windowsN", now.open.len() as i64, &[])).small().pill().primary().on_click(cx.listener(|r, _, _, cx| {
                            r.pill_led_away(Pill::Left, cx);
                            crate::pages::accounts::set_win_view(r, true);
                            r.go(Page::Accounts);
                            cx.notify();
                        }))))
                        .child(no_pick(IconButton::new("top-close-all", "power").size(32.).round().filled().tip(self.tr("sys.closeAll")).on_click(cx.listener(|r, _, window, cx| r.close_all(false, window, cx))))),
                )
        };

        // ── Who stands on it ──
        self.fly.cast(&ids);
        let n = now.open.len();
        let room = wide - 16.;
        let fits = ((room / APART.1).floor() as usize).saturating_sub(1).max(1);
        let shown = if n > fits { fits.saturating_sub(1).max(1) } else { n };
        let slots = shown + 1 + usize::from(n > shown);
        let apart = (room / slots as f32).clamp(APART.1.min(room / slots as f32), APART.0);
        let tall = (apart + 28.).clamp(92., 168.);
        let mut stage = div().absolute().left(px(STAGE_AT)).top_0().w(px(wide)).h(px(STAGE_H)).rounded_b(px(18.)).overflow_hidden().bg(ca(WHITE, 0.07)).children(back.map(|p| img(p).absolute().inset_0().size_full().rounded_b(px(18.)).object_fit(ObjectFit::Cover)));
        let mut under = div().absolute().left(px(STAGE_AT)).top(px(STAGE_H)).w(px(wide)).h(px(size.1 - STAGE_H));
        let middle = |i: usize| 8. + apart * (i as f32 + 0.5);
        let label = |i: usize, a: String, b: Option<String>| {
            let w = apart.max(76.) - 8.;
            div()
                .absolute()
                .left(px(middle(i) - w / 2.))
                .top(px(9.))
                .w(px(w))
                .text_center()
                .font_features(tnum())
                .child(div().truncate().text_size(px(13.)).line_height(px(18.)).font_weight(FontWeight::SEMIBOLD).text_color(c(TEXT)).child(a))
                .children(b.map(|b| div().truncate().text_size(px(12.)).line_height(px(16.)).text_color(quiet()).child(b)))
        };
        for (i, a) in now.open.iter().take(shown).enumerate() {
            let (rise, grow) = self.fly.stage.get(i).map_or((1., 0.), |s| (s.rise.x, s.grow.x));
            let side = tall * (1. + 0.09 * grow);
            let bust = self.fly.busts.get(&a.user_id).cloned();
            let face = match bust.as_deref().and_then(|u| images::pic_sq(u, 168., cx)) {
                Some(p) => div().size_full().child(img(p).size_full().object_fit(ObjectFit::Cover)),
                // (No picture of it yet: its face on a disc.)
                None => div().size_full().flex().items_end().justify_center().pb(px(16.)).child(pages::accounts::stacked(a, (tall * 0.56).round(), RAISED_2, cx)),
            };
            let (id, tip): (String, SharedString) = (a.id.clone(), pages::accounts::label(a).into());
            stage = stage.child(its_own(
                div()
                    .id(("top-actor", i))
                    .absolute()
                    .left(px(middle(i) - side / 2.))
                    .top(px(STAGE_H - side * mix(-0.1, 1., rise)))
                    .size(px(side))
                    .cursor_pointer()
                    .child(face)
                    // (Its name is told here only where there is no room for it under it.)
                    .when(apart < 76., |d| d.tooltip(move |_, cx| cx.new(|_| Tip(tip.clone())).into()))
                    .on_hover(cx.listener(move |r, over: &bool, _, cx| {
                        if let Some(s) = r.fly.stage.get_mut(i) {
                            s.grow.to = if *over { 1. } else { 0. };
                        }
                        r.over_changed(cx);
                    }))
                    .on_click(cx.listener(move |r, _, _, _| r.send(Cmd::FrontWindow { id: id.clone() }))),
            ));
            if apart >= 76. {
                let game = a.game().map(|g| crate::pages::home::clean(&g.name)).filter(|_| now.games.len() > 1);
                under = under.child(label(i, pages::accounts::label(a), game.or_else(|| a.since().map(time))));
            }
        }
        let disc = |id: &'static str, i: usize, el: AnyElement| {
            div()
                .id(id)
                .absolute()
                .left(px(middle(i) - 26.))
                .top(px(STAGE_H - 84.))
                .size(px(52.))
                .rounded_full()
                .bg(hsla(0., 0., 1., 0.92))
                .hover(|d| d.bg(hsla(0., 0., 1., 1.)))
                .cursor_pointer()
                .flex()
                .items_center()
                .justify_center()
                .text_color(hsla(0., 0., 0.09, 1.))
                .text_size(px(15.))
                .font_weight(FontWeight::BOLD)
                .opacity(sm(0.4, 1., much))
                .child(el)
        };
        if n > shown {
            let more = disc("top-more", shown, format!("+{}", n - shown).into_any_element()).on_click(cx.listener(|r, _, _, cx| {
                r.pill_led_away(Pill::Left, cx);
                crate::pages::accounts::set_win_view(r, true);
                r.go(Page::Accounts);
                cx.notify();
            }));
            stage = stage.child(its_own(more));
        }
        // An empty place on it, for one more: the game picked on Home, where they are chosen.
        let last = slots - 1;
        let tip: SharedString = self.tr(if n > 0 { "home.addMore" } else { "home.pickAccounts" }).into();
        let words_plus = tip.to_string();
        stage = stage.child(its_own(disc("top-add", last, icon("plus", 22., hsla(0., 0., 0.09, 1.)).into_any_element()).tooltip(move |_, cx| cx.new(|_| Tip(tip.clone())).into()).on_click(cx.listener(move |r, _, _, cx| r.top_add(place, cx)))));
        if apart >= 100. && n > 0 {
            under = under.child(label(last, words_plus, None));
        }
        if n == 0 {
            let hint = self.tr("pill.openOne");
            under = under.child(div().absolute().left(px(14.)).right(px(6.)).top(px(11.)).text_size(px(12.5)).line_height(px(17.)).text_color(quiet()).line_clamp(2).child(hint));
        }
        div().relative().size_full().child(words).child(stage).child(under).into_any_element()
    }

    // ── The song ──────────────────────────────────────────────────────────────────────────────────────────────────
    fn top_song(&mut self, face: Face, size: (f32, f32), cx: &mut Context<Self>) -> Option<AnyElement> {
        let s = self.fly.song.clone()?;
        let white = |a: f32| hsla(0., 0., 1., a);
        let tone = s.cover.as_deref().and_then(|p| images::tone(p, cx)).map_or(c(OK), |t| lift(c(t)));
        let cover = |side: f32, round: Corners<Pixels>, cx: &mut App| {
            let d = div().size(px(side)).flex_none();
            let d = match s.cover.as_deref().and_then(|p| images::pic(p, cx)) {
                Some(p) => {
                    let mut el = img(p).size_full().object_fit(ObjectFit::Cover);
                    el.style().corner_radii = CornersRefinement { top_left: Some(round.top_left.into()), top_right: Some(round.top_right.into()), bottom_left: Some(round.bottom_left.into()), bottom_right: Some(round.bottom_right.into()) };
                    d.child(el)
                }
                None => d.rounded(round.bottom_left).bg(white(0.1)).flex().items_center().justify_center().child(icon(s.player.icon(), (side * 0.5).round(), c(s.player.colour()))),
            };
            d
        };
        let at = s.at().filter(|(_, len)| *len > 0);
        Some(match face {
            Face::Bud => div().size_full().flex().items_center().justify_center().child(cover(ICON, Corners::all(px(ICON / 2.)), cx)).into_any_element(),
            Face::Pill | Face::Rest => div()
                .size_full()
                .pl(px(15.))
                .pr(px(16.))
                .flex()
                .items_center()
                .gap(px(9.))
                .child(cover(ICON, Corners::all(px(ICON / 2.)), cx))
                .child(div().min_w_0().flex_1().truncate().text_size(px(13.5)).font_weight(FontWeight::SEMIBOLD).text_color(white(1.)).child(s.title.clone()))
                .child(playing_bars("top-eq", s.playing, tone))
                .into_any_element(),
            Face::Peek => {
                self.song_ticks(&s, cx);
                div()
                    .size_full()
                    .px(px(16.))
                    .flex()
                    .items_center()
                    .gap(px(13.))
                    .child(cover(54., Corners::all(px(14.)), cx))
                    .child(
                        div()
                            .min_w_0()
                            .flex_1()
                            .child(div().truncate().text_size(px(16.)).line_height(px(21.)).font_weight(FontWeight::BOLD).text_color(white(1.)).child(s.title.clone()))
                            .when(!s.artist.trim().is_empty(), |d| d.child(div().truncate().text_size(px(12.5)).line_height(px(18.)).text_color(white(0.72)).child(s.artist.clone())))
                            .children(at.map(|(pos, len)| {
                                div().mt(px(5.)).h(px(4.)).w_full().rounded_full().bg(white(0.2)).child(div().h_full().w(relative((pos as f32 / len as f32).clamp(0., 1.))).rounded_full().bg(tone))
                            })),
                    )
                    .child(playing_bars("top-eq-more", s.playing, tone))
                    .into_any_element()
            }
            Face::Open => {
                self.song_ticks(&s, cx);
                let side = SONG.1 - 14.;
                let inner = size.0 - side - 14. - 28. - 26.;
                let round = Corners { top_left: px(0.), top_right: px(0.), bottom_left: px(20.), bottom_right: px(20.) };
                div()
                    .relative()
                    .size_full()
                    .font_features(tnum())
                    .child(div().absolute().left(px(14.)).top_0().child(cover(side, round, cx)))
                    .child(
                        div()
                            .absolute()
                            .left(px(side + 14. + 28.))
                            .top(px(20.))
                            .w(px(inner))
                            .child(div().flex().items_center().gap(px(7.)).h(px(18.)).text_size(px(12.5)).text_color(white(0.7)).child(icon(s.player.icon(), 16., c(s.player.colour()))).child(s.player.name()))
                            .child(div().mt(px(6.)).truncate().text_size(px(24.)).line_height(px(30.)).font_weight(FontWeight::BOLD).text_color(white(1.)).child(s.title.clone()))
                            .child(div().h(px(19.)).truncate().text_size(px(T_M)).line_height(px(19.)).text_color(white(0.72)).child(s.artist.clone()))
                            .children(at.map(|at| div().mt(px(8.)).child(self.song_bar(at, inner, cx))))
                            .child(div().mt(px(if at.is_some() { 2. } else { 22. })).child(self.song_keys(&s, cx))),
                    )
                    .into_any_element()
            }
        })
    }

    // ── Bloxkeep and Roblox ───────────────────────────────────────────────────────────────────────────────────────
    fn top_app(&mut self, face: Face, size: (f32, f32), cx: &mut Context<Self>) -> AnyElement {
        let st = self.state_in(cx);
        let (multi, _, warn) = multi_now(&st);
        let (word, ready, _) = self.right_word(cx);
        let (mini, widgets) = (st.mini_open, crate::widgets::on());
        let own = if st.update.current.is_empty() { "Bloxkeep".to_string() } else { format!("Bloxkeep {}", st.update.current) };
        let rbx = st.roblox_installed.then(|| self.roblox_version_words(&st)).flatten();
        let (version, old) = rbx.map_or((if st.roblox_installed { "…".to_string() } else { "—".to_string() }, false), |(v, old, _)| (v, old));
        match face {
            Face::Bud => div().size_full().flex().items_center().justify_center().child(div().size(px(22.)).child(crate::crisp::mark(22.))).into_any_element(),
            Face::Pill | Face::Rest => div()
                .size_full()
                .px(px(16.))
                .flex()
                .items_center()
                .gap(px(9.))
                .child(div().flex_none().size(px(20.)).child(crate::crisp::mark(20.)))
                .child(div().min_w_0().flex_1().truncate().text_size(px(13.5)).font_weight(FontWeight::SEMIBOLD).text_color(if ready { crate::kit::readable(c(FACE), c(RAISED_2)) } else if warn { c(WARN) } else { c(TEXT) }).child(word))
                .child(div().ml(px(3.)).flex_none().child(if ready { div().w(px(28.)).flex().justify_end().child(icon("chevronDown", 14., quiet())) } else { switch(multi) }))
                .into_any_element(),
            Face::Peek => {
                let key = |id: &'static str, mark: &'static str, on: bool, tip: String| {
                    let tip: SharedString = tip.into();
                    div()
                        .id(id)
                        .size(px(44.))
                        .rounded_full()
                        .flex()
                        .items_center()
                        .justify_center()
                        .cursor_pointer()
                        .bg(if on { c(FACE) } else { ca(TEXT, 0.1) })
                        .hover(move |d| d.bg(if on { c(FACE_HI) } else { ca(TEXT, 0.17) }))
                        .child(icon(mark, 19., if on { c(INK) } else { c(TEXT) }))
                        .tooltip(move |_, cx| cx.new(|_| Tip(tip.clone())).into())
                };
                div()
                    .size_full()
                    .pl(px(18.))
                    .pr(px(16.))
                    .flex()
                    .items_center()
                    .gap(px(8.))
                    .child(
                        div()
                            .min_w_0()
                            .flex_1()
                            .child(div().truncate().text_size(px(15.)).line_height(px(20.)).font_weight(FontWeight::BOLD).text_color(c(TEXT)).child(own))
                            .child(div().truncate().text_size(px(12.5)).line_height(px(18.)).text_color(if old { c(WARN) } else { quiet() }).child(format!("Roblox {version}"))),
                    )
                    .child(no_pick(key("top-multi", "layers", multi && !warn, self.tr("multi.title")).on_click(cx.listener(|r, _, window, cx| r.multi_pressed(window, cx)))))
                    .child(no_pick(key("top-mini", "screens", mini, self.tr("sys.mini")).on_click(cx.listener(|r, _, _, _| r.send(Cmd::ToggleMini)))))
                    .child(no_pick(key("top-widgets", "grid", widgets, self.tr("pill.widgets")).on_click(cx.listener(|r, _, _, cx| r.widgets_pressed(cx)))))
                    .into_any_element()
            }
            Face::Open => {
                let state = |on: bool| self.tr(if on { "pill.on" } else { "pill.off" });
                let strips: [(&'static str, Option<&'static str>, String, String, bool, bool); 5] = [
                    ("top-s-rbx", Some("roblox"), version, "Roblox".to_string(), false, old),
                    ("top-s-multi", Some("layers"), self.tr("multi.title"), if warn { self.tr("pill.check") } else { state(multi) }, multi && !warn, warn),
                    ("top-s-mini", Some("screens"), self.tr("sys.mini"), state(mini), mini, false),
                    ("top-s-widgets", Some("grid"), self.tr("pill.widgets"), state(widgets), widgets, false),
                    ("top-s-app", None, own.trim_start_matches("Bloxkeep ").to_string(), self.tr(if ready { "bar.update" } else { "pill.news" }), ready, false),
                ];
                let gap = 8.;
                let w = (size.0 - 28. - 4. * gap) / 5.;
                let (pad, letters) = if w < 120. { (10., 13.) } else { (13., 14.5) };
                let mut row = div().relative().size_full().font_features(tnum());
                for (i, (id, mark, name, sub, on, bad)) in strips.into_iter().enumerate() {
                    let by = self.fly.strips[i];
                    // (It hangs lower while it is on: pressed, it drops or is drawn up.)
                    let low = if on { ON_BY } else { 0. };
                    if by.to != low && by.to != low + PULLED_BY {
                        self.fly.strips[i].to = low;
                        self.over_changed(cx);
                    }
                    let (ink, dim) = if on { (c(INK), ca(INK, 0.72)) } else { (c(TEXT), quiet()) };
                    row = row.child(its_own(
                        div()
                            .id(id)
                            .absolute()
                            .left(px(14. + (w + gap) * i as f32))
                            .top_0()
                            .w(px(w))
                            .h(px((STRIP_H + by.x).max(60.)))
                            .rounded_b(px(18.))
                            .bg(if on { c(FACE) } else { ca(TEXT, 0.075) })
                            .hover(move |d| d.bg(if on { c(FACE_HI) } else { ca(TEXT, 0.12) }))
                            .cursor_pointer()
                            .px(px(pad))
                            .pb(px(14.))
                            .flex()
                            .flex_col()
                            .justify_end()
                            .child(match mark {
                                Some(m) => div().child(icon(m, 24., ink)),
                                None => div().size(px(26.)).child(crate::crisp::mark(26.)),
                            })
                            .child(div().mt(px(26.)).truncate().text_size(px(letters)).line_height(px(19.)).font_weight(FontWeight::BOLD).text_color(if bad { c(WARN) } else { ink }).child(name))
                            .child(div().truncate().text_size(px(12.)).line_height(px(17.)).text_color(if bad { c(WARN) } else { dim }).child(sub))
                            .on_hover(cx.listener(move |r, over: &bool, _, cx| {
                                r.fly.strips[i].to = low + if *over { PULLED_BY } else { 0. };
                                r.over_changed(cx);
                            }))
                            .on_click(cx.listener(move |r, _, window, cx| {
                                match i {
                                    0 => r.version_pressed(cx),
                                    1 => r.multi_pressed(window, cx),
                                    2 => r.send(Cmd::ToggleMini),
                                    3 => r.widgets_pressed(cx),
                                    _ => r.app_pressed(cx),
                                }
                            })),
                    ));
                }
                row.into_any_element()
            }
        }
    }
}
