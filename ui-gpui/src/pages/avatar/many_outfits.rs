// ───────────────────────── one thing changed in many outfits ─────────────────────────
use super::*;

/// Changing one thing in many saved outfits: the outfits' things (read when it opens), the thing to change, what goes
/// in its place (None: not picked; Some(None): just taken out), what is owned of that kind, the outfits left out, and
/// how it went (each outfit's things before it, for Undo).
#[derive(Default)]
pub struct Swap {
    pub(super) parts: Option<Result<Vec<roblox::OutfitParts>, String>>,
    pub(super) from: Option<i64>,
    pub(super) with: Option<Option<i64>>,
    pub(super) owned: Option<Result<(Vec<Owned>, String), String>>,
    pub(super) skip: std::collections::HashSet<i64>,
    /// Under way: how many outfits are done of how many.
    pub(super) running: Option<(usize, usize)>,
    /// Done: how many were changed and how many Roblox refused; the ones changed, as they were before.
    pub(super) done: Option<(usize, usize)>,
    pub(super) before: Vec<roblox::OutfitParts>,
    pub(super) undone: bool,
}

pub(super) fn open_swap(r: &mut Root, cx: &mut Context<Root>) {
    let Some((_, user, cookie)) = friends::signed(r) else { return };
    let Some(Ok(a)) = &r.avatar.got else { return };
    let outfits = a.outfits.clone();
    r.avatar.swap = Some(Swap::default());
    cx.notify();
    let rx = crate::requests::outfit_parts(cookie, outfits);
    reply(rx, cx, move |r, got, cx| {
        if r.avatar.of != user {
            return;
        }
        if let Some(sw) = r.avatar.swap.as_mut() {
            sw.parts = Some(got);
            cx.notify();
        }
    });
}

/// The thing to change is picked: what else of its kind is owned is asked, and every outfit with it is ticked.
pub(super) fn pick_from(r: &mut Root, id: i64, kind: i64, cx: &mut Context<Root>) {
    let Some((_, user, cookie)) = friends::signed(r) else { return };
    let Some(sw) = r.avatar.swap.as_mut() else { return };
    if sw.running.is_some() || sw.done.is_some() {
        return;
    }
    sw.from = Some(id);
    sw.with = None;
    sw.owned = None;
    sw.skip.clear();
    cx.notify();
    let rx = crate::requests::owned_of_kind(cookie, user, kind);
    reply(rx, cx, move |r, got, cx| {
        if let Some(sw) = r.avatar.swap.as_mut().filter(|sw| sw.from == Some(id)) {
            sw.owned = Some(got);
            cx.notify();
        }
    });
}

/// The change made in every ticked outfit with the thing, one after another (Roblox's limits), then the avatar read
/// again so the outfits' pictures follow.
pub(super) fn run_swap(r: &mut Root, cx: &mut Context<Root>) {
    let Some((_, user, cookie)) = friends::signed(r) else { return };
    let Some(sw) = r.avatar.swap.as_mut() else { return };
    let (Some(from), Some(with), Some(Ok(parts))) = (sw.from, sw.with, &sw.parts) else { return };
    if sw.running.is_some() {
        return;
    }
    let to = with.and_then(|id| match &sw.owned {
        Some(Ok((l, kind_name))) => l.iter().find(|o| o.id == id).map(|_| (id, kind_name.clone())),
        _ => None,
    });
    if with.is_some() && to.is_none() {
        return;
    }
    let kind = parts.iter().flat_map(|p| p.items.iter()).find(|i| i.id == from).map(|i| i.kind_id()).unwrap_or(0);
    let todo: Vec<roblox::OutfitParts> = parts.iter().filter(|p| p.items.iter().any(|i| i.id == from) && !sw.skip.contains(&p.id)).cloned().collect();
    if todo.is_empty() {
        return;
    }
    let total = todo.len();
    sw.running = Some((0, total));
    // (What each outfit held is kept as soon as it is changed, so Undo has it even if the run is cut short.)
    sw.before.clear();
    sw.undone = false;
    cx.notify();
    cx.spawn(async move |this, cx| {
        let (mut ok, mut bad) = (0, 0);
        for (i, outfit) in todo.into_iter().enumerate() {
            // (A breath between saves: Roblox turns away many in a row.)
            if i > 0 {
                cx.background_executor().timer(std::time::Duration::from_millis(300)).await;
            }
            let (c, o, t) = (cookie.clone(), outfit.clone(), to.clone().map(|(id, name)| (id, kind, name)));
            let done = crate::requests::swap_in_outfit(c, o, from, t).await.unwrap_or_else(|_| Err(String::new()));
            if done.is_ok() {
                ok += 1;
            } else {
                bad += 1;
            }
            let on = this
                .update(cx, |r, cx| {
                    let Some(sw) = r.avatar.swap.as_mut().filter(|_| r.avatar.of == user) else { return false };
                    if done.is_ok() {
                        sw.before.push(outfit);
                    }
                    sw.running = Some((i + 1, total));
                    cx.notify();
                    true
                })
                .unwrap_or(false);
            if !on {
                return;
            }
        }
        let _ = this.update(cx, |r, cx| {
            if let Some(sw) = r.avatar.swap.as_mut() {
                sw.running = None;
                sw.done = Some((ok, bad));
            }
            if ok > 0 {
                load(r, cx);
            }
            cx.notify();
        });
    })
    .detach();
}

/// Every outfit changed goes back to what it held before.
pub(super) fn undo_swap(r: &mut Root, cx: &mut Context<Root>) {
    let Some((_, user, cookie)) = friends::signed(r) else { return };
    let Some(sw) = r.avatar.swap.as_mut() else { return };
    if sw.running.is_some() || sw.before.is_empty() || sw.undone {
        return;
    }
    let back = sw.before.clone();
    let total = back.len();
    sw.running = Some((0, total));
    cx.notify();
    cx.spawn(async move |this, cx| {
        let mut bad = 0;
        for (i, outfit) in back.into_iter().enumerate() {
            if i > 0 {
                cx.background_executor().timer(std::time::Duration::from_millis(300)).await;
            }
            let c = cookie.clone();
            if !matches!(crate::requests::set_outfit_items(c, outfit.id, outfit.items).await, Ok(Ok(()))) {
                bad += 1;
            }
            let on = this
                .update(cx, |r, cx| {
                    let Some(sw) = r.avatar.swap.as_mut().filter(|_| r.avatar.of == user) else { return false };
                    sw.running = Some((i + 1, total));
                    cx.notify();
                    true
                })
                .unwrap_or(false);
            if !on {
                return;
            }
        }
        let _ = this.update(cx, |r, cx| {
            if let Some(sw) = r.avatar.swap.as_mut() {
                sw.running = None;
                // (Some not put back: Undo stays, to try them all again; putting one back twice does no harm.)
                sw.undone = bad == 0;
            }
            if bad > 0 {
                r.toast = Some((r.i18n.tv("sw.undoSome", &[("n", &bad.to_string())]), "bad".into()));
            }
            load(r, cx);
            cx.notify();
        });
    })
    .detach();
}

/// A small square to pick (a thing, "take it out"): its picture or mark, its name and a line under it; ringed yellow
/// when picked.
pub(super) fn pick_tile(id: impl Into<ElementId>, w: f32, url: &str, mark: Option<&'static str>, name: String, under: Option<String>, picked: bool, cx: &mut App) -> Stateful<Div> {
    let side = w - 18.;
    let pic = (!url.is_empty()).then(|| images::pic_pair(url, side, side, cx)).flatten();
    div()
        .id(id)
        .w(px(w))
        .flex()
        .flex_col()
        .gap(px(6.))
        .cursor_pointer()
        .child(
            div()
                .w(px(w))
                .h(px(w))
                .rounded(px(R_L))
                .bg(c(RAISED))
                .border_2()
                .border_color(if picked { c(FACE) } else { gpui_kit::transparent_black() })
                .hover(|d| d.bg(c(RAISED_2)))
                .flex()
                .items_center()
                .justify_center()
                .map(|d| match (pic, mark) {
                    (Some((src, key)), _) => d.child(fade_in(img(src).size(px(side)).object_fit(ObjectFit::Contain), &key)),
                    (None, Some(m)) => d.child(icon(m, 22., c(MUTED))),
                    (None, None) => d.child(icon("image", 20., c(DIM))),
                }),
        )
        .child(div().text_size(px(T_S)).line_height(px(16.)).text_color(c(if picked { TEXT } else { TEXT_2 })).line_clamp(2).child(name))
        .when_some(under, |d, u| d.child(div().text_size(px(T_XS)).text_color(c(MUTED)).child(u)))
}

/// The panel under Saved outfits: 1 the thing to change (the things the outfits hold, the most used first), 2 what goes
/// in its place (what is owned of that kind, or take it out), 3 the outfits it is changed in, then Change.
pub(super) fn swap_panel(root: &Root, w: f32, cx: &mut Context<Root>) -> impl IntoElement {
    let Some(sw) = &root.avatar.swap else { return div() };
    const T: f32 = 96.;
    let step = |n: &str, title: String| {
        div()
            .flex()
            .items_center()
            .gap(px(8.))
            .child(div().size(px(20.)).flex_none().rounded_full().bg(c(RAISED_2)).flex().items_center().justify_center().text_size(px(T_XS)).font_weight(FontWeight::BOLD).child(n.to_string()))
            .child(div().text_size(px(T_M)).font_weight(FontWeight::SEMIBOLD).child(title))
    };
    let close = IconButton::new("sw-close", "x").size(H_M).disabled(sw.running.is_some()).tip(root.tr("sw.close")).on_click(cx.listener(|r, _, _, cx| {
        r.avatar.swap = None;
        cx.notify();
    }));
    let mut panel = surface()
        .w(px(w))
        .p(px(16.))
        .flex()
        .flex_col()
        .gap(px(16.))
        .child(
            div()
                .flex()
                .items_center()
                .gap(px(10.))
                .child(icon("shuffle", 16., c(MUTED)))
                .child(div().flex_1().text_size(px(T_L)).font_weight(FontWeight::SEMIBOLD).child(root.tr("sw.title")))
                .child(close),
        );
    let parts = match &sw.parts {
        None => return panel.child(div().text_size(px(T_M)).text_color(c(MUTED)).child(root.tr("sw.reading"))),
        Some(Err(why)) => return panel.child(div().text_size(px(T_M)).text_color(c(WARN)).child(root.i18n.tv("av.failed", &[("why", crate::net::why_words(&root.i18n, why).as_str())]))),
        Some(Ok(p)) => p,
    };
    // 1: the things the outfits hold, each once, those in the most outfits first.
    let mut things: Vec<(&roblox::Item, usize)> = Vec::new();
    for p in parts {
        for i in &p.items {
            match things.iter_mut().find(|(t, _)| t.id == i.id) {
                Some(t) => t.1 += 1,
                None => things.push((i, 1)),
            }
        }
    }
    things.sort_by(|a, b| b.1.cmp(&a.1).then(a.0.name.cmp(&b.0.name)));
    let locked = sw.running.is_some() || sw.done.is_some();
    let firsts: Vec<AnyElement> = things
        .iter()
        .take(60)
        .map(|(i, n)| {
            let (id, kind) = (i.id, i.kind_id());
            pick_tile(("sw-from", id as u64 as usize), T, &i.pic, None, i.name.clone(), Some(root.i18n.tv("sw.inN", &[("n", &n.to_string())])), sw.from == Some(id), cx)
                .when(!locked, |d| d.on_click(cx.listener(move |r, _, _, cx| pick_from(r, id, kind, cx))))
                .into_any_element()
        })
        .collect();
    panel = panel.child(div().flex().flex_col().gap(px(10.)).child(step("1", root.tr("sw.step1"))).child(div().flex().flex_wrap().gap(px(10.)).children(firsts)));
    let Some(from) = sw.from else { return panel };
    let from_name = things.iter().find(|(t, _)| t.id == from).map(|(t, _)| t.name.clone()).unwrap_or_default();

    // 2: what goes in its place.
    let mut seconds: Vec<AnyElement> = vec![
        pick_tile("sw-none", T, "", Some("x"), root.tr("sw.takeOut"), None, sw.with == Some(None), cx)
            .when(!locked, |d| {
                d.on_click(cx.listener(|r, _, _, cx| {
                    if let Some(sw) = r.avatar.swap.as_mut() {
                        sw.with = Some(None);
                    }
                    cx.notify();
                }))
            })
            .into_any_element(),
    ];
    let mut owned_note: Option<String> = None;
    match &sw.owned {
        None => owned_note = Some(root.tr("sw.reading")),
        Some(Err(_)) => owned_note = Some(root.tr("sw.noOwned")),
        Some(Ok((l, _))) => {
            for o in l.iter().filter(|o| o.id != from).take(48) {
                let id = o.id;
                seconds.push(
                    pick_tile(("sw-to", id as u64 as usize), T, &o.pic, None, o.name.clone(), None, sw.with == Some(Some(id)), cx)
                        .when(!locked, |d| {
                            d.on_click(cx.listener(move |r, _, _, cx| {
                                if let Some(sw) = r.avatar.swap.as_mut() {
                                    sw.with = Some(Some(id));
                                }
                                cx.notify();
                            }))
                        })
                        .into_any_element(),
                );
            }
            if l.iter().all(|o| o.id == from) {
                owned_note = Some(root.tr("sw.noOwned"));
            }
        }
    }
    panel = panel.child(
        div()
            .flex()
            .flex_col()
            .gap(px(10.))
            .child(step("2", root.i18n.tv("sw.step2", &[("name", &from_name)])))
            .child(div().flex().flex_wrap().gap(px(10.)).children(seconds))
            .when_some(owned_note, |d, n| d.child(div().text_size(px(T_S)).text_color(c(MUTED)).child(n))),
    );
    let Some(with) = sw.with else { return panel };

    // 3: the outfits with it, ticked unless left out.
    let with_it: Vec<&roblox::OutfitParts> = parts.iter().filter(|p| p.items.iter().any(|i| i.id == from)).collect();
    let n_on = with_it.iter().filter(|p| !sw.skip.contains(&p.id)).count();
    let rows: Vec<AnyElement> = with_it
        .iter()
        .map(|p| {
            let id = p.id;
            let on = !sw.skip.contains(&id);
            let pic = (!p.pic.is_empty()).then(|| images::pic_sq(&p.pic, 40., cx)).flatten();
            div()
                .id(("sw-of", id as u64 as usize))
                .h(px(52.))
                .pl(px(6.))
                .pr(px(12.))
                .rounded(px(R_M))
                .bg(c(if on { RAISED_2 } else { RAISED }))
                .border_1()
                .border_color(if on { ca(FACE, 0.55) } else { c(LINE) })
                .flex()
                .items_center()
                .gap(px(10.))
                .when(!locked, |d| d.cursor_pointer())
                .child(div().size(px(40.)).flex_none().rounded(px(R_S)).bg(c(INSET)).overflow_hidden().when_some(pic, |d, p| d.child(img(p).size_full().object_fit(ObjectFit::Contain))))
                .child(div().max_w(px(160.)).truncate().text_size(px(T_M)).text_color(c(if on { TEXT } else { MUTED })).child(p.name.clone()))
                .child(icon(if on { "check" } else { "plus" }, 14., c(if on { FACE } else { MUTED })))
                .when(!locked, |d| {
                    d.on_click(cx.listener(move |r, _, _, cx| {
                        if let Some(sw) = r.avatar.swap.as_mut() {
                            if !sw.skip.remove(&id) {
                                sw.skip.insert(id);
                            }
                        }
                        cx.notify();
                    }))
                })
                .into_any_element()
        })
        .collect();
    panel = panel.child(div().flex().flex_col().gap(px(10.)).child(step("3", root.i18n.tv("sw.step3", &[("n", &n_on.to_string()), ("all", &with_it.len().to_string())]))).child(div().flex().flex_wrap().gap(px(8.)).children(rows)));

    // The foot: what will happen, and Change; under way, how far; done, how it went and Undo.
    let to_name = with.map(|id| match &sw.owned {
        Some(Ok((l, _))) => l.iter().find(|o| o.id == id).map(|o| o.name.clone()).unwrap_or_default(),
        _ => String::new(),
    });
    let said = match (sw.running, sw.done) {
        (Some((d, t)), _) => root.i18n.tv(if sw.done.is_some() { "sw.undoing" } else { "sw.running" }, &[("d", &d.to_string()), ("t", &t.to_string())]),
        (None, Some((ok, _))) if sw.undone => root.i18n.tv("sw.undone", &[("n", &ok.to_string())]),
        (None, Some((ok, 0))) => root.i18n.tv("sw.doneAll", &[("n", &ok.to_string())]),
        (None, Some((ok, bad))) => root.i18n.tv("sw.doneSome", &[("n", &ok.to_string()), ("bad", &bad.to_string())]),
        (None, None) => match &to_name {
            Some(t) => root.i18n.tv("sw.plan", &[("from", &from_name), ("to", t), ("n", &n_on.to_string())]),
            None => root.i18n.tv("sw.planOut", &[("from", &from_name), ("n", &n_on.to_string())]),
        },
    };
    let mut foot = div().pt(px(14.)).border_t_1().border_color(c(LINE)).flex().items_center().gap(px(10.)).child(div().flex_1().min_w_0().text_size(px(T_M)).text_color(c(TEXT_2)).child(said));
    foot = match (sw.running, sw.done) {
        (Some(_), _) => foot.child(Button::new("sw-wait", root.tr("sw.wait")).disabled(true)),
        (None, Some((ok, _))) => foot
            .when(ok > 0 && !sw.undone, |d| d.child(Button::new("sw-undo", root.tr("sw.undo")).icon("history").on_click(cx.listener(|r, _, _, cx| undo_swap(r, cx)))))
            .child(Button::new("sw-done", root.tr("sw.finish")).primary().on_click(cx.listener(|r, _, _, cx| {
                r.avatar.swap = None;
                cx.notify();
            }))),
        (None, None) => foot.child(Button::new("sw-go", root.i18n.tv("sw.go", &[("n", &n_on.to_string())])).primary().disabled(n_on == 0).on_click(cx.listener(|r, _, _, cx| run_swap(r, cx)))),
    };
    panel.child(foot)
}


// Fitting what is worn: Roblox's accessory adjustment.

/// Moving, turning and sizing what is worn, as Roblox's own avatar editor lets ("Adjust accessories": hats and face,
/// neck, shoulder, front and back accessories, as far as Roblox's avatar rules say). The avatar shows big with the
/// worn things that can be fitted listed beside it; the one picked opens its three ways (place, turn, size), a slider
/// for each axis, its middle where Roblox puts the thing on. A slider let go saves to Roblox (the thing's meta, sent
/// with what is worn), and Roblox's own model of the avatar replaces the one shown seconds later. Meanwhile the thing
/// moves on the model as the slider is dragged, once it was found among the model's parts: by the faces of its own
/// model (Roblox's 3D picture of it alone), or, after a save, as the part that moved.
pub struct FitView {
    /// The thing picked (its asset) and which of its ways shows (0 place, 1 turn, 2 size).
    pub(super) pick: Option<i64>,
    pub(super) way: usize,
    /// Each thing that can be fitted: as Roblox has it, as set here (what the sliders show), and as the model shown was
    /// drawn by Roblox (`base`).
    pub(super) saved: Vec<(i64, roblox::Fitting)>,
    pub(super) set: Vec<(i64, roblox::Fitting)>,
    pub(super) drawn: Vec<(i64, roblox::Fitting)>,
    /// A slider held; a save on its way, what it sends, and another wanted after it.
    pub(super) held: bool,
    pub(super) saving: bool,
    pub(super) sending: Vec<(i64, roblox::Fitting)>,
    pub(super) again: bool,
    /// When Roblox last took a save (said for a moment).
    pub(super) saved_at: Option<std::time::Instant>,
    /// Roblox's model as drawn with `drawn`, and which of its parts (OBJ groups) is which thing; the asking for them
    /// under way.
    pub(super) base: Option<std::sync::Arc<crate::mesh::Model>>,
    pub(super) groups: std::collections::HashMap<i64, String>,
    pub(super) finding: bool,
    /// "Reset all" clicked once: a second click does it.
    pub(super) armed: bool,
    /// Shown big before this opened: what Back goes back to.
    pub(super) was_big: bool,
}

/// The worn things Roblox lets be fitted, each with how far it may be.
pub(super) fn fittable(a: &Avatar) -> Vec<(&roblox::Item, &roblox::FitRule)> {
    a.items.iter().filter_map(|i| a.fits.iter().find(|f| f.kind == i.kind_id()).map(|f| (i, f))).collect()
}

/// Whether the avatar can be fitted from here: signed in as this very account (a hidden shot, BLOXKEEP_SHOT_FIT, too).
pub(super) fn can_fit(root: &Root) -> bool {
    let shot = cfg!(feature = "shot") && std::env::var("BLOXKEEP_SHOT_FIT").is_ok();
    shot || friends::signed(root).is_some_and(|(_, u, c)| !c.is_empty() && u == root.avatar.of)
}

/// The fittings of the things that can be fitted, as Roblox has them now.
pub(super) fn fittings(a: &Avatar) -> Vec<(i64, roblox::Fitting)> {
    fittable(a).into_iter().map(|(i, _)| (i.id, i.fitting())).collect()
}

pub(super) fn open_fit(r: &mut Root, cx: &mut Context<Root>) {
    let Some(Ok(a)) = &r.avatar.got else { return };
    let saved = fittings(a);
    if saved.is_empty() {
        return;
    }
    r.avatar.fit = Some(FitView {
        pick: saved.first().map(|s| s.0),
        way: 0,
        set: saved.clone(),
        drawn: saved.clone(),
        saved,
        held: false,
        saving: false,
        sending: Vec::new(),
        again: false,
        saved_at: None,
        base: r.avatar.solid.clone(),
        groups: Default::default(),
        finding: false,
        armed: false,
        was_big: r.avatar.big,
    });
    r.avatar.big = true;
    find_parts(r, cx);
    draw(r, cx);
    cx.notify();
}

/// Back to the page as it was (big or not). A slider moved and not yet saved is saved first.
pub(super) fn close_fit(r: &mut Root, cx: &mut Context<Root>) {
    save_fit(r, cx);
    let Some(f) = r.avatar.fit.take() else { return };
    r.avatar.big = f.was_big;
    draw(r, cx);
    cx.notify();
}

/// Finds which part of the model shown each thing is, by the faces of the thing's own model: asked once per thing
/// (kept for the run, roblox::item_faces), all at once. What it finds is in error.log, so whether the model moves as
/// the sliders are dragged on a real PC shows there.
pub(super) fn find_parts(r: &mut Root, cx: &mut Context<Root>) {
    let Some(f) = r.avatar.fit.as_mut() else { return };
    let Some(base) = f.base.clone() else { return };
    let ids: Vec<i64> = f.saved.iter().map(|s| s.0).filter(|id| !f.groups.contains_key(id)).collect();
    if ids.is_empty() || f.finding {
        return;
    }
    // BLOXKEEP_SHOT_HAT=1: the blocks' hat (mesh::blocks) is the first thing listed.
    #[cfg(feature = "shot")]
    if std::env::var("BLOXKEEP_SHOT_HAT").is_ok() {
        f.groups.insert(ids[0], "Handle1".into());
        return;
    }
    let Some((_, user, cookie)) = friends::signed(r).filter(|(_, u, c)| !c.is_empty() && *u == r.avatar.of) else { return };
    let Some(f) = r.avatar.fit.as_mut() else { return };
    f.finding = true;
    let rx = roblox::run(move || -> Vec<(i64, Option<usize>, Option<String>)> {
        crate::threads::scope(|s| {
            let asks: Vec<_> = ids
                .iter()
                .map(|&id| {
                    let (cookie, base) = (&cookie, &base);
                    s.spawn(move || {
                        let faces = roblox::item_faces(cookie, id);
                        (id, faces, faces.and_then(|n| base.handle_with(n)))
                    })
                })
                .collect();
            asks.into_iter().filter_map(|a| a.join().ok()).collect()
        })
    });
    cx.spawn(async move |this, cx| {
        let got = rx.await.unwrap_or_default();
        let _ = this.update(cx, |r, cx| {
            if r.avatar.of != user {
                return;
            }
            let Some(f) = r.avatar.fit.as_mut() else { return };
            f.finding = false;
            let found = got.iter().filter(|g| g.2.is_some()).count();
            let said: Vec<String> = got.iter().map(|(id, n, g)| format!("{id}: {} faces, {}", n.map_or("no model".into(), |n| n.to_string()), g.as_deref().unwrap_or("not found"))).collect();
            crate::net::note_worked(&format!("Avatar fit: {found} of {} worn things found in the model by their own model's faces ({}).", got.len(), said.join("; ")));
            for (id, _, g) in got {
                if let Some(g) = g {
                    f.groups.insert(id, g);
                }
            }
            preview(r, cx);
        });
    })
    .detach();
}

/// Roblox's model came (after a save, or when the page opened): it is what the things are drawn on from now. The thing
/// whose fitting changed since the one before is the part that moved between the two, when just one did each.
pub(super) fn fit_model_came(r: &mut Root, cx: &mut Context<Root>) {
    let (Some(model), Some(Ok(a))) = (r.avatar.solid.clone(), &r.avatar.got) else { return };
    let now = fittings(a);
    let Some(f) = r.avatar.fit.as_mut() else { return };
    if let Some(old) = &f.base {
        let changed: Vec<i64> = now.iter().filter(|(id, fit)| f.drawn.iter().any(|d| d.0 == *id && d.1 != *fit)).map(|n| n.0).collect();
        let moved = old.moved(&model);
        if let ([id], [group]) = (changed.as_slice(), moved.as_slice()) {
            if f.groups.get(id) != Some(group) {
                crate::net::note_worked(&format!("Avatar fit: {id} found in the model as the part that moved ({group})."));
                f.groups.insert(*id, group.clone());
            }
        }
    }
    let first = f.base.is_none();
    f.base = Some(model);
    f.drawn = now;
    if first {
        find_parts(r, cx);
    }
    preview(r, cx);
}

/// The model shown with each thing as set here (from Roblox's, moved by what the sliders say since it was drawn).
pub(super) fn preview(r: &mut Root, cx: &mut Context<Root>) {
    let Some(f) = &r.avatar.fit else { return };
    let Some(base) = f.base.clone() else { return };
    let as_mesh = |v: roblox::Fitting| crate::mesh::Fit {
        at: [v[0][0] as f32, v[0][1] as f32, v[0][2] as f32],
        turn: [v[1][0] as f32, v[1][1] as f32, v[1][2] as f32],
        size: v[2][0] as f32,
    };
    let mut model: Option<crate::mesh::Model> = None;
    for (id, to) in &f.set {
        let (Some(from), Some(group)) = (f.drawn.iter().find(|d| d.0 == *id).map(|d| d.1), f.groups.get(id)) else { continue };
        if from != *to {
            model = Some(model.as_ref().unwrap_or(&base).fitted(group, as_mesh(from), as_mesh(*to)));
        }
    }
    let shown = model.map(std::sync::Arc::new).unwrap_or(base);
    if !r.avatar.solid.as_ref().is_some_and(|s| std::sync::Arc::ptr_eq(s, &shown)) {
        r.avatar.solid = Some(shown);
        draw(r, cx);
    }
    cx.notify();
}

/// A slider moved: the thing's way (0 place, 1 turn, 2 size: the same for all three axes) on one axis, to `v`.
pub(super) fn set_fit(r: &mut Root, id: i64, way: usize, axis: usize, v: f64, cx: &mut Context<Root>) {
    let Some(f) = r.avatar.fit.as_mut() else { return };
    let Some(s) = f.set.iter_mut().find(|s| s.0 == id) else { return };
    if way == 2 {
        s.1[2] = [v; 3];
    } else {
        s.1[way][axis] = v;
    }
    f.armed = false;
    preview(r, cx);
}

/// Things back as Roblox puts them on (one, or all), saved at once.
pub(super) fn reset_fit(r: &mut Root, only: Option<i64>, cx: &mut Context<Root>) {
    let Some(f) = r.avatar.fit.as_mut() else { return };
    for s in f.set.iter_mut().filter(|s| only.is_none_or(|id| s.0 == id)) {
        s.1 = roblox::FIT_NONE;
    }
    f.armed = false;
    preview(r, cx);
    save_fit(r, cx);
}

/// Saves to Roblox the things set otherwise than Roblox has them: one save at a time, another after it when a slider
/// was let go meanwhile. Roblox's new model is then asked for, as after any change (`load`, after_change).
pub(super) fn save_fit(r: &mut Root, cx: &mut Context<Root>) {
    let Some((_, user, cookie)) = friends::signed(r) else { return };
    if user != r.avatar.of || cookie.is_empty() {
        return;
    }
    let Some(f) = r.avatar.fit.as_mut() else { return };
    let changed: Vec<(i64, roblox::Fitting)> = f.set.iter().filter(|(id, s)| f.saved.iter().any(|x| x.0 == *id && x.1 != *s)).cloned().collect();
    if changed.is_empty() {
        return;
    }
    if f.saving {
        f.again = true;
        return;
    }
    f.saving = true;
    f.again = false;
    f.sending = changed.clone();
    r.avatar.refused = None;
    cx.notify();
    let rx = roblox::run(move || {
        let done = roblox::set_fits(&cookie, user, &changed);
        // (Roblox has started on the new picture by then.)
        if done.is_ok() {
            std::thread::sleep(std::time::Duration::from_millis(1200));
        }
        done
    });
    reply(rx, cx, move |r, done, cx| {
        if r.avatar.of != user {
            return;
        }
        let ok = done.is_ok();
        let again = match r.avatar.fit.as_mut() {
            Some(f) => {
                f.saving = false;
                for (id, s) in std::mem::take(&mut f.sending) {
                    if let (true, Some(x)) = (ok, f.saved.iter_mut().find(|x| x.0 == id)) {
                        x.1 = s;
                    }
                }
                if ok {
                    f.saved_at = Some(std::time::Instant::now());
                }
                std::mem::take(&mut f.again)
            }
            None => false,
        };
        match done {
            Ok(()) => {
                MODELS.with(|m| m.borrow_mut().remove(&user));
                r.avatar.asked_solid = true;
                r.avatar.solid_ask = 0;
                r.avatar.swapping = true;
                load(r, cx);
                // ("Saved" goes after a moment.)
                cx.spawn(async move |this, cx| {
                    cx.background_executor().timer(std::time::Duration::from_millis(2600)).await;
                    let _ = this.update(cx, |_, cx| cx.notify());
                })
                .detach();
            }
            Err(why) => r.avatar.refused = Some(if why.is_empty() { "Roblox".into() } else { why }),
        }
        if again {
            save_fit(r, cx);
        }
        cx.notify();
    });
}

/// A slider's place (-1 to 1, its middle where Roblox puts the thing on) for a value, and the value for a place:
/// each half runs to its own end (Roblox's lower and upper bounds), as Roblox's own sliders do; some axes run the
/// other way, so that a slider moved right moves the thing to the right as the avatar is seen (Roblox's editor
/// inverts X and Z of the place and X of the turn).
pub(super) fn slider_at(v: f64, lo: f64, mid: f64, hi: f64, inverted: bool) -> f32 {
    let s = if v >= mid { (v - mid) / (hi - mid).max(1e-9) } else { -(mid - v) / (mid - lo).max(1e-9) };
    (if inverted { -s } else { s }).clamp(-1., 1.) as f32
}

pub(super) fn slider_value(s: f32, lo: f64, mid: f64, hi: f64, inverted: bool) -> f64 {
    let s = if inverted { -s as f64 } else { s as f64 };
    if s >= 0. { mid + s * (hi - mid) } else { mid + s * (mid - lo) }
}

/// The axes Roblox's editor runs the other way (place X and Z, turn X).
pub(super) fn inverted(way: usize, axis: usize) -> bool {
    matches!((way, axis), (0, 0) | (0, 2) | (1, 0))
}

/// Steps each way from a slider's middle (Roblox's own: 50, a step of 2 in -100 to 100).
pub(super) const FIT_STEPS: i32 = 50;

/// One axis: its letter in Roblox's colour for it (X red, Y green, Z blue, as its editor's), the track with its middle
/// marked and the part from the middle filled, and the value in words. Pressed or dragged anywhere on the track, the
/// knob goes there; let go, it is saved.
pub(super) fn fit_slider(id: usize, pic: bool, lead: Option<Div>, s: f32, shown: String, off: bool, cx: &mut Context<Root>, set: impl Fn(&mut Root, f32, &mut Context<Root>) + 'static) -> Div {
    let set = std::rc::Rc::new(set);
    let mut zones = div().absolute().inset_0().flex();
    for i in (-FIT_STEPS..=FIT_STEPS).filter(|_| !off) {
        let at = i as f32 / FIT_STEPS as f32;
        let (a, b) = (set.clone(), set.clone());
        zones = zones.child(
            div()
                .id((if pic { "pic-z" } else { "fit-z" }, id * 1000 + (i + FIT_STEPS) as usize))
                .flex_1()
                .h_full()
                .cursor_pointer()
                .on_mouse_down(MouseButton::Left, cx.listener(move |r, _, _, cx| {
                    hold_slider(r, pic, true);
                    a(r, at, cx);
                }))
                .on_mouse_move(cx.listener(move |r, e: &MouseMoveEvent, _, cx| {
                    if e.pressed_button == Some(MouseButton::Left) && slider_held(r, pic) {
                        b(r, at, cx);
                    }
                })),
        );
    }
    let part = (s + 1.) / 2.;
    let fill = if s >= 0. { (0.5, part - 0.5) } else { (part, 0.5 - part) };
    let let_go = move |r: &mut Root, cx: &mut Context<Root>| {
        if slider_held(r, pic) {
            hold_slider(r, pic, false);
            if pic {
                save_pic(r, cx);
            } else {
                save_fit(r, cx);
            }
        }
    };
    div()
        .flex()
        .items_center()
        .gap(px(10.))
        .when(off, |d| d.opacity(0.45))
        .children(lead)
        .child(
            div()
                .id((if pic { "pic-track" } else { "fit-track" }, id))
                .relative()
                .flex_1()
                .h(px(24.))
                .child(
                    // (The knob's half reaches past each end: the track runs between its middles.)
                    div()
                        .absolute()
                        .top_0()
                        .bottom_0()
                        .left(px(8.))
                        .right(px(8.))
                        .child(div().absolute().left_0().right_0().top(px(10.)).h(px(4.)).rounded_full().bg(ca(WHITE, 0.12)))
                        .child(div().absolute().left(relative(0.5)).top(px(6.)).w(px(2.)).h(px(12.)).ml(px(-1.)).rounded_full().bg(ca(WHITE, 0.28)))
                        .child(div().absolute().left(relative(fill.0)).w(relative(fill.1)).top(px(10.)).h(px(4.)).rounded_full().bg(c(FACE)))
                        .child(div().absolute().left(relative(part)).top(px(4.)).size(px(16.)).ml(px(-8.)).rounded_full().bg(c(FACE)).border_2().border_color(c(INK))),
                )
                .child(zones)
                .on_mouse_up(MouseButton::Left, cx.listener(move |r, _, _, cx| let_go(r, cx)))
                .on_mouse_up_out(MouseButton::Left, cx.listener(move |r, _, _, cx| let_go(r, cx))),
        )
        .child(div().w(px(52.)).flex_none().text_right().text_size(px(T_S)).font_features(tnum()).text_color(c(TEXT_2)).child(shown))
}

/// Whether a slider of Adjust accessories (or of Profile picture) is held; held or let go.
pub(super) fn slider_held(r: &Root, pic: bool) -> bool {
    if pic { r.avatar.pic.as_ref().is_some_and(|p| p.held) } else { r.avatar.fit.as_ref().is_some_and(|f| f.held) }
}

pub(super) fn hold_slider(r: &mut Root, pic: bool, on: bool) {
    if pic {
        if let Some(p) = r.avatar.pic.as_mut() {
            p.held = on;
        }
    } else if let Some(f) = r.avatar.fit.as_mut() {
        f.held = on;
    }
}

/// A value in words: a place in studs with its sign, a turn in degrees, a size in per cent.
pub(super) fn fit_words(way: usize, v: f64) -> String {
    match way {
        0 if v.abs() < 0.005 => "0.00".into(),
        0 => format!("{v:+.2}"),
        1 if v.abs() < 0.5 => "0°".into(),
        1 => format!("{v:+.0}°"),
        _ => format!("{:.0}%", v * 100.),
    }
}

/// Beside the big avatar: Back and the title, what saving is doing, each thing that can be fitted (the picked one
/// opened: its three ways and their sliders, Reset this one), how saving works and Reset all.
pub(super) fn fit_panel(root: &Root, a: &Avatar, w: f32, cx: &mut Context<Root>) -> Div {
    let av = &root.avatar;
    let Some(f) = &av.fit else { return div() };
    let list = fittable(a);
    let status: Option<Div> = if f.saving {
        Some(div().flex().items_center().gap(px(6.)).text_size(px(T_S)).text_color(c(TEXT_2)).child(spinner(12., c(TEXT_2))).child(root.tr("av.fit.saving")))
    } else if f.saved_at.is_some_and(|t| t.elapsed().as_secs_f32() < 2.5) {
        Some(div().flex().items_center().gap(px(6.)).text_size(px(T_S)).text_color(c(OK)).child(icon("check", 13., c(OK))).child(root.tr("av.fit.saved")))
    } else {
        None
    };
    let mut rows: Vec<Div> = Vec::new();
    for (it, rule) in &list {
        let id = it.id;
        let n = (id as u64 % 1_000_000_007) as usize;
        let picked = f.pick == Some(id);
        let set = f.set.iter().find(|s| s.0 == id).map(|s| s.1).unwrap_or(roblox::FIT_NONE);
        let fitted = set != roblox::FIT_NONE;
        let head = div()
            .id(("fit-row", n))
            .flex()
            .items_center()
            .gap(px(10.))
            .cursor_pointer()
            .child(
                div().size(px(44.)).flex_none().rounded(px(R_M)).overflow_hidden().bg(c(RAISED_2)).flex().items_center().justify_center()
                    .when_some(picture(&it.pic, cx), |d, p| d.child(img(p).size_full().object_fit(ObjectFit::Contain))),
            )
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .flex()
                    .flex_col()
                    .gap(px(2.))
                    .child(div().text_size(px(T_M)).font_weight(FontWeight::SEMIBOLD).text_color(c(TEXT)).truncate().child(it.name.clone()))
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap(px(6.))
                            .text_size(px(T_S))
                            .text_color(c(MUTED))
                            .child(root.tr(&format!("av.fit.kind.{}", rule.kind)))
                            .when(fitted, |d| d.child(sep()).child(div().text_color(c(FACE)).child(root.tr("av.fit.adjusted")))),
                    ),
            )
            .child(icon(if picked { "chevronUp" } else { "chevronDown" }, 14., c(MUTED)))
            .on_click(cx.listener(move |r, _, _, cx| {
                if let Some(f) = r.avatar.fit.as_mut() {
                    f.pick = if f.pick == Some(id) { None } else { Some(id) };
                    f.armed = false;
                }
                cx.notify();
            }));
        let mut row = div()
            .p(px(10.))
            .rounded(px(R_M))
            .border_1()
            .border_color(if picked { c(FACE) } else { c(LINE) })
            .bg(ca(WHITE, if picked { 0.05 } else { 0.025 }))
            .flex()
            .flex_col()
            .gap(px(14.))
            .child(head);
        if picked {
            let way = f.way;
            let this = cx.entity().downgrade();
            let ways = Segmented::new("fit-way", way.to_string())
                .item("0", root.tr("av.fit.position"))
                .item("1", root.tr("av.fit.rotation"))
                .item("2", root.tr("av.fit.size"))
                .on_select(move |v, _, cx| {
                    let way: usize = v.parse().unwrap_or(0);
                    let _ = this.update(cx, |r, cx| {
                        if let Some(f) = r.avatar.fit.as_mut() {
                            f.way = way;
                        }
                        cx.notify();
                    });
                });
            // (Roblox's editor colours its axes so: X red, Y green, Z blue.)
            const TONES: [u32; 3] = [0xf24044, 0x0b9758, 0x567afc];
            let axes: Vec<usize> = if way == 2 { vec![0] } else { vec![0, 1, 2] };
            let mid = if way == 2 { 1. } else { 0. };
            let mut sliders = div().flex().flex_col().gap(px(10.));
            for axis in axes {
                let (lo, hi, v) = (rule.lo[way][axis], rule.hi[way][axis], set[way][axis]);
                let inv = inverted(way, axis);
                let letter = (way != 2).then(|| ["X", "Y", "Z"][axis]);
                // (The number goes the way the knob does: on an axis Roblox runs the other way it is said with its
                // sign turned, so a knob right of the middle never reads as minus.)
                let lead = match letter {
                    Some(l) => div().size(px(20.)).flex_none().rounded_full().bg(c(TONES[axis])).flex().items_center().justify_center().text_size(px(T_XS)).font_weight(FontWeight::BOLD).text_color(c(WHITE)).child(l),
                    None => div().size(px(20.)).flex_none().flex().items_center().justify_center().child(icon("focus", 14., c(TEXT_2))),
                };
                sliders = sliders.child(fit_slider(way * 3 + axis, false, Some(lead), slider_at(v, lo, mid, hi, inv), fit_words(way, if inv { -v } else { v }), false, cx, move |r, s, cx| {
                    set_fit(r, id, way, axis, slider_value(s, lo, mid, hi, inv), cx)
                }));
            }
            row = row.child(div().flex().child(ways)).child(sliders).child(
                div()
                    .flex()
                    .items_center()
                    .justify_between()
                    .gap(px(10.))
                    .child(div().flex_1().min_w_0().text_size(px(T_S)).text_color(c(MUTED)).child(root.tr(match way {
                        0 => "av.fit.howPosition",
                        1 => "av.fit.howRotation",
                        _ => "av.fit.howSize",
                    })))
                    .child(Button::new(("fit-reset-one", n), root.tr("av.fit.resetOne")).icon("refresh").small().quiet().disabled(!fitted).on_click(cx.listener(move |r, _, _, cx| reset_fit(r, Some(id), cx)))),
            );
        }
        rows.push(row);
    }
    let any_fitted = f.set.iter().any(|s| s.1 != roblox::FIT_NONE);
    let armed = f.armed;
    surface()
        .w(px(w))
        .flex_none()
        .p(px(18.))
        .flex()
        .flex_col()
        .gap(px(14.))
        .child(
            div()
                .flex()
                .items_center()
                .gap(px(10.))
                .child(Button::new("fit-back", root.tr("av.back")).icon("chevronLeft").small().quiet().on_click(cx.listener(|r, _, _, cx| close_fit(r, cx))))
                .child(div().flex_1().min_w_0().truncate().text_size(px(T_GROUP)).font_weight(FontWeight::SEMIBOLD).child(root.tr("av.fit.open")))
                .children(status),
        )
        .when_some(av.refused.clone(), |d, why| d.child(div().text_size(px(T_S)).text_color(c(WARN)).child(root.i18n.tv("av.refused", &[("why", &why)]))))
        .children(rows)
        .child(div().text_size(px(T_S)).line_height(px(18.)).text_color(c(MUTED)).child(root.tr("av.fit.which")))
        .child(
            div()
                .flex()
                .items_center()
                .justify_between()
                .gap(px(10.))
                .child(div().flex_1().min_w_0().text_size(px(T_S)).line_height(px(18.)).text_color(c(MUTED)).child(root.tr("av.fit.how")))
                .child(Button::new("fit-reset-all", root.tr(if armed { "av.fit.resetAllSure" } else { "av.fit.resetAll" })).small().disabled(!any_fitted).on_click(cx.listener(|r, _, _, cx| {
                    if r.avatar.fit.as_ref().is_some_and(|f| f.armed) {
                        reset_fit(r, None, cx);
                    } else if let Some(f) = r.avatar.fit.as_mut() {
                        f.armed = true;
                        cx.notify();
                    }
                }))),
        )
}

