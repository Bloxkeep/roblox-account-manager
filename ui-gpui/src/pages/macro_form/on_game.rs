// ───────────────────────── the game ─────────────────────────
use super::*;
use super::form_boxes::fill;

/// The accounts with a Roblox window: their ids and names.
pub(super) fn windows(root: &Root) -> Vec<(String, String)> {
    root.accounts()
        .iter()
        .filter(|a| a.state.as_str() == "running" && a.session.as_ref().map(|x| &x.pid).map(|v| *v as i64).unwrap_or(0) > 0)
        .map(|a| (a.id.as_str().to_string(), crate::pages::accounts::label(a)))
        .collect()
}

/// The window the form uses: the one chosen, else the first open.
pub(super) fn window_of(root: &Root, f: &Form) -> Option<(String, String)> {
    let wins = windows(root);
    wins.iter().find(|(id, _)| *id == f.account).or(wins.first()).cloned()
}

pub(super) fn sniff(b: &[u8]) -> Option<ImageFormat> {
    Some(match b {
        [0x89, b'P', b'N', b'G', ..] => ImageFormat::Png,
        [0xff, 0xd8, ..] => ImageFormat::Jpeg,
        [b'B', b'M', ..] => ImageFormat::Bmp,
        _ if b.iter().take(256).copied().collect::<Vec<u8>>().windows(4).any(|w| w == b"<svg") => ImageFormat::Svg,
        _ => return None,
    })
}

/// A picture from the app: a data: address (a PNG in base64; the dev mock's SVG), or a bare base64 PNG.
pub(super) fn decode_image(src: &str) -> Option<Arc<Image>> {
    let b64 = base64::engine::general_purpose::STANDARD;
    let bytes = match src.strip_prefix("data:") {
        Some(rest) => {
            let (meta, body) = rest.split_once(',')?;
            if meta.ends_with(";base64") { b64.decode(body).ok()? } else { percent_encoding::percent_decode_str(body).collect() }
        }
        None => b64.decode(src.trim()).ok()?,
    };
    let format = sniff(&bytes)?;
    Some(Arc::new(Image::from_bytes(format, bytes)))
}

/// A step's picture for its thumbnail, decoded once while the form is open (a few kept).
pub(super) fn thumb(f: &Form, b64: &str, cx: &mut App) -> Option<Arc<Image>> {
    if b64.is_empty() {
        return None;
    }
    use std::hash::{Hash, Hasher};
    let mut h = std::collections::hash_map::DefaultHasher::new();
    b64.hash(&mut h);
    let key = h.finish();
    let mut kept = f.thumbs.borrow_mut();
    if let Some((_, i)) = kept.iter().find(|(k, _)| *k == key) {
        return Some(i.clone());
    }
    let image = decode_image(b64)?;
    if kept.len() >= THUMBS {
        let (_, old) = kept.remove(0);
        old.remove_asset(cx);
    }
    kept.push((key, image.clone()));
    Some(image)
}

/// A still of the window (macroPicture): the dots and boxes are placed on it, pictures cut from it.
pub(super) fn take_picture(r: &mut Root, window: &mut Window, cx: &mut Context<Root>) {
    let Some(f) = r.auto.macro_form.as_ref() else { return };
    let Some((acc, _)) = window_of(r, f) else {
        let e = r.tr("macro.need.game");
        if let Some(f) = r.auto.macro_form.as_mut() {
            f.error = Some(e);
        }
        return cx.notify();
    };
    let Some(link) = r.link.clone() else { return };
    let mut id = 0;
    if let Some(f) = r.auto.macro_form.as_mut() {
        f.taking = true;
        id = f.id;
    }
    let rx = link.typed::<MacroPicture>(Cmd::MacroPicture { account_id: acc.to_string() });
    cx.notify();
    cx.spawn_in(window, async move |this, cx| {
        let answer = rx.await;
        let _ = this.update_in(cx, |r, window, cx| {
            let Some(f) = form_of(r, id) else { return };
            f.taking = false;
            match answer {
                Ok(Ok(v)) => {
                    let pic = v;
                    if pic.w > 0 && pic.h > 0
                        && let Some(image) = decode_image(&pic.image)
                    {
                        let (w, h) = (pic.w as f32, pic.h as f32);
                        if let Some(old) = f.picture.replace(Pic { image, w, h }) {
                            old.image.remove_asset(cx);
                        }
                        if let Some(old) = f.seen.take() {
                            old.pic.image.remove_asset(cx);
                        }
                        if f.m.recorded_size.is_none() {
                            f.m.recorded_size = Some(bk_base::macro_doc::Size { w: w.round() as i64, h: h.round() as i64 });
                        }
                        #[cfg(feature = "shot")]
                        shot_drag(r, window, cx);
                        let _ = window;
                    }
                }
                Ok(Err(e)) => f.error = Some(e),
                Err(_) => {}
            }
            cx.notify();
        });
    })
    .detach();
}

/// A point or a colour picked by clicking on the game itself (the click doesn't reach Roblox; Esc gives up).
pub(super) fn pick_on_game(r: &mut Root, i: usize, colour: Option<&'static str>, window: &mut Window, cx: &mut Context<Root>) {
    let Some(f) = r.auto.macro_form.as_ref() else { return };
    let Some((acc, label)) = window_of(r, f) else {
        let e = r.tr("macro.need.game");
        if let Some(f) = r.auto.macro_form.as_mut() {
            f.error = Some(e);
        }
        return cx.notify();
    };
    let Some(link) = r.link.clone() else { return };
    let say = r.i18n.tv("macro.pickNow", &[("name", &label)]);
    let mut id = 0;
    if let Some(f) = r.auto.macro_form.as_mut() {
        f.picking = true;
        f.pick_at = Some(i);
        f.say = Some(say);
        id = f.id;
    }
    let rx = link.typed::<Option<GamePick>>(Cmd::PickOnGame { account_id: acc.to_string() });
    cx.notify();
    cx.spawn_in(window, async move |this, cx| {
        let answer = rx.await;
        let _ = this.update_in(cx, |r, window, cx| {
            if let Some(f) = form_of(r, id) {
                f.picking = false;
                f.say = None;
                // The step it was for, where it is now (it may have moved, or gone, while the click was awaited).
                let at = f.pick_at.take();
                match answer {
                    Ok(Ok(v)) => {
                        if let (Some(i), Some(pick)) = (at, v) {
                            let (x, y) = (pick.x as f32, pick.y as f32);
                            match colour {
                                None => f.set_xy(i, x, y),
                                Some(path) => {
                                    // A colour at a point: the point goes with it (Wait for a colour, If a colour shows, without an area).
                                    let at = f.steps().get(i).is_some_and(|st| match st.kind.as_str() {
                                        "waitColour" => st.region.is_none(),
                                        k if is_test(k) => path == "test.colour" && !st.test.as_ref().is_some_and(|t| t.region.is_some()),
                                        _ => false,
                                    });
                                    if at {
                                        f.set_xy(i, x, y);
                                    }
                                    if let Some(h) = hexv(&pick.colour) {
                                        f.put_val(i, path, OptVal::One(Val::Text(format!("#{h:06x}"))));
                                    }
                                }
                            }
                            fill(f, window, cx);
                        }
                    }
                    Ok(Err(e)) => f.error = Some(e),
                    _ => {}
                }
            }
            push_game(r);
            cx.notify();
        });
    })
    .detach();
}

/// A picture step's picture is cut next, from the still (taken first when there is none).
pub(super) fn start_cut(r: &mut Root, i: usize, window: &mut Window, cx: &mut Context<Root>) {
    let Some(f) = r.auto.macro_form.as_ref() else { return };
    let none = f.picture.is_none() && f.seen.is_none();
    let win = window_of(r, f).is_some();
    if none && !win {
        let e = r.tr("macro.need.game");
        if let Some(f) = r.auto.macro_form.as_mut() {
            f.error = Some(e);
        }
        return cx.notify();
    }
    if let Some(f) = r.auto.macro_form.as_mut() {
        f.cutting = if f.cutting == Some(i) { None } else { Some(i) };
    }
    if none && !r.auto.macro_form.as_ref().is_some_and(|f| f.taking) {
        take_picture(r, window, cx);
    }
    cx.notify();
}

/// The part of a still inside a box, as a PNG in base64 (cut down to 256 × 256 px), and whether it was cut down.
/// `recorded`: the window's width the macro's pictures are measured by; a cut from a window of another width is sized to it,
/// as the player scales every picture from that one width.
pub(super) fn crop(pic: &Arc<Image>, r: [f32; 4], recorded: Option<i64>, cx: &App) -> Option<(String, bool)> {
    let data = pic.to_image_data(cx.svg_renderer()).ok()?;
    let size = data.size(0);
    let (iw, ih) = (u32::try_from(size.width.0).ok()?, u32::try_from(size.height.0).ok()?);
    if iw == 0 || ih == 0 {
        return None;
    }
    let bytes = data.as_bytes(0)?;
    let sx = ((r[0].max(0.) * iw as f32).round() as u32).min(iw - 1);
    let sy = ((r[1].max(0.) * ih as f32).round() as u32).min(ih - 1);
    let w0 = ((r[2].max(0.) * iw as f32).round() as u32).clamp(1, iw - sx);
    let h0 = ((r[3].max(0.) * ih as f32).round() as u32).clamp(1, ih - sy);
    let scale = recorded.filter(|w| *w > 0).map_or(1., |w| w as f32 / iw as f32);
    let most = ((MAX_CUT as f32 / scale.max(1.)) as u32).max(1);
    let (w, h) = (w0.min(most), h0.min(most));
    let mut out = Vec::with_capacity((w * h * 4) as usize);
    for y in sy..sy + h {
        let at = ((y * iw + sx) * 4) as usize;
        let row = bytes.get(at..at + (w * 4) as usize)?;
        // GPUI keeps its pixels as BGRA.
        for p in row.chunks_exact(4) {
            if let [b, g, r, a] = *p {
                out.extend_from_slice(&[r, g, b, a]);
            }
        }
    }
    let mut img = image::RgbaImage::from_raw(w, h, out)?;
    let sized = |n: u32| ((n as f32 * scale).round() as u32).clamp(1, MAX_CUT);
    if (sized(w), sized(h)) != (w, h) {
        img = image::imageops::resize(&img, sized(w), sized(h), image::imageops::FilterType::Triangle);
    }
    let mut png = Vec::new();
    img.write_to(&mut std::io::Cursor::new(&mut png), image::ImageFormat::Png).ok()?;
    Some((base64::engine::general_purpose::STANDARD.encode(png), w < w0 || h < h0))
}

/// The still's point under the mouse, as shares of the window, and the frame's size in pixels.
pub(super) fn frac(f: &Form, pos: Point<Pixels>) -> Option<(f32, f32, f32, f32)> {
    let b = f.frame.get()?;
    let (w, h) = (f32::from(b.size.width), f32::from(b.size.height));
    if w <= 0. || h <= 0. {
        return None;
    }
    Some((cl((f32::from(pos.x) - f32::from(b.origin.x)) / w, 0., 1.), cl((f32::from(pos.y) - f32::from(b.origin.y)) / h, 0., 1.), w, h))
}

/// Where the dragged dot or box is now ([x, y, w, h]).
pub(super) fn moved(d: &Drag) -> [f32; 4] {
    let (dx, dy) = (d.to.0 - d.from.0, d.to.1 - d.from.1);
    let o = d.orig;
    match d.kind {
        DragKind::Dot(_) => [cl(o[0] + dx, 0., 1.), cl(o[1] + dy, 0., 1.), 0., 0.],
        DragKind::Move(_) => [cl(o[0] + dx, 0., 1. - o[2]), cl(o[1] + dy, 0., 1. - o[3]), o[2], o[3]],
        DragKind::Size(_) => [o[0], o[1], cl(o[2] + dx, MIN_BOX, 1. - o[0]), cl(o[3] + dy, MIN_BOX, 1. - o[1])],
        DragKind::Cut | DragKind::Draw(_) => [d.from.0.min(d.to.0), d.from.1.min(d.to.1), dx.abs(), dy.abs()],
    }
}

/// A press on the still: a dot or a box's corner under it is dragged; else the open step's point goes there, an area
/// is moved, or the open step's area is drawn; while a picture is being cut, the drag goes around it.
pub(super) fn pic_down(r: &mut Root, pos: Point<Pixels>, cx: &mut Context<Root>) {
    let Some(f) = r.auto.macro_form.as_mut() else { return };
    if f.picture.is_none() && f.seen.is_none() {
        return;
    }
    let Some((x, y, w, h)) = frac(f, pos) else { return };
    let at = (x, y);
    let start = |kind: DragKind, orig: [f32; 4]| Drag { kind, from: at, to: at, orig };
    let drag = if f.cutting.is_some() {
        start(DragKind::Cut, [x, y, 0., 0.])
    } else {
        let steps = f.steps();
        let dot = steps
            .iter()
            .enumerate()
            .filter_map(|(i, st)| point_of(st, &f.m).map(|(px_, py_)| (i, ((px_ - x) * w).hypot((py_ - y) * h), px_, py_)))
            .filter(|d| d.1 <= 12.)
            .min_by(|a, b| a.1.total_cmp(&b.1));
        let areas = &f.m.areas;
        let corner = areas.iter().rev().find(|a| {
            let r = area_rect(a);
            ((r[0] + r[2] - x) * w).abs() <= 10. && ((r[1] + r[3] - y) * h).abs() <= 10.
        });
        let inside = areas.iter().rev().find(|a| {
            let r = area_rect(a);
            x >= r[0] && x <= r[0] + r[2] && y >= r[1] && y <= r[1] + r[3]
        });
        let open = f.open.and_then(|i| steps.get(i).map(|st| (i, st)));
        if let Some((i, _, px_, py_)) = dot {
            start(DragKind::Dot(i), [px_, py_, 0., 0.])
        } else if let Some(a) = corner {
            start(DragKind::Size(a.name.clone()), area_rect(a))
        } else if let Some(a) = inside {
            start(DragKind::Move(a.name.clone()), area_rect(a))
        } else if let Some((i, _)) = open.filter(|(_, st)| point_of(st, &f.m).is_some()) {
            start(DragKind::Dot(i), [x, y, 0., 0.])
        } else {
            start(DragKind::Draw(f.open), [x, y, 0., 0.])
        }
    };
    f.drag = Some(drag);
    cx.notify();
}

pub(super) fn pic_move(r: &mut Root, pos: Point<Pixels>, cx: &mut Context<Root>) {
    let Some(f) = r.auto.macro_form.as_mut() else { return };
    if f.drag.is_none() {
        return;
    }
    let Some((x, y, _, _)) = frac(f, pos) else { return };
    if let Some(d) = f.drag.as_mut() {
        d.to = (x, y);
    }
    cx.notify();
}

pub(super) fn pic_up(r: &mut Root, pos: Point<Pixels>, window: &mut Window, cx: &mut Context<Root>) {
    let Some(f) = r.auto.macro_form.as_mut() else { return };
    let to = frac(f, pos);
    let Some(mut d) = f.drag.take() else { return };
    if let Some((x, y, _, _)) = to {
        d.to = (x, y);
    }
    finish_drag(r, d, window, cx);
}

/// A drag on the still done: the cut picture, the dot, the box or the drawn area kept.
pub(super) fn finish_drag(r: &mut Root, d: Drag, window: &mut Window, cx: &mut Context<Root>) {
    let r4 = moved(&d);
    let cut_max = r.tr("macro.pic.cutMax");
    let full = r.i18n.tv("macro.area.full", &[("n", &MAX_AREAS.to_string())]);
    let Some(f) = r.auto.macro_form.as_mut() else { return };
    match d.kind {
        DragKind::Cut => {
            let Some(i) = f.cutting else { return };
            if r4[2] < 0.005 || r4[3] < 0.005 {
                return cx.notify();
            }
            let Some(pic) = f.seen.as_ref().map(|x| x.pic.image.clone()).or_else(|| f.picture.as_ref().map(|p| p.image.clone())) else { return };
            let recorded = f.m.recorded_size.map(|s| s.w);
            let got = crop(&pic, r4, recorded, cx);
            let Some(f) = r.auto.macro_form.as_mut() else { return };
            if let Some((b64, down)) = got {
                let path = f.steps().get(i).and_then(image_path).unwrap_or("image");
                if let Some(st) = f.step_mut(i) {
                    put(st, path, b64);
                }
                f.cutting = None;
                f.say = down.then_some(cut_max);
            }
        }
        DragKind::Dot(i) => f.set_xy(i, r4[0], r4[1]),
        DragKind::Move(ref n) | DragKind::Size(ref n) => f.set_area_rect(n, r4),
        DragKind::Draw(i) => {
            if r4[2] >= MIN_BOX && r4[3] >= MIN_BOX {
                draw_area(f, i, r4, full);
            }
        }
    }
    if let Some(f) = r.auto.macro_form.as_mut() {
        fill(f, window, cx);
    }
    push_game(r);
    cx.notify();
}

/// Reuse the open step's area when possible. With no region field, create a standalone area.
fn draw_area(f: &mut Form, open: Option<usize>, rect: [f32; 4], full: String) {
    let target = open.and_then(|i| f.steps().get(i).and_then(region_path).map(|path| (i, path)));
    if let Some((i, path)) = target {
        let current = f.steps().get(i).and_then(|st| area_ref(st.region_at(path))).map(str::to_string);
        if let Some(name) = current.filter(|n| f.m.area(n).is_some()) {
            f.set_area_rect(&name, rect);
            return;
        }
    }
    let Some(area) = f.new_area(rect) else { f.error = Some(full); return };
    if let Some((i, path)) = target && let Some(st) = f.step_mut(i) {
        st.set_region(path, Some(Region::Area(area)));
    }
}

/// The macro with the steps shown as its own (Edit on game draws these; a feature's Try plays them alone).
pub(super) fn shown_macro(f: &Form) -> MacroDoc {
    let mut m = f.m.clone();
    if f.sec.is_some() {
        m.steps = f.steps().to_vec();
        m.features = Vec::new();
    }
    strip_marks(&mut m);
    m
}

/// Edit on game turned on (a template's "Place the area"): with no window it says so.
pub(super) fn edit_on_game(r: &mut Root, cx: &mut Context<Root>) {
    let has_win = r.auto.macro_form.as_ref().and_then(|f| window_of(r, f)).is_some();
    let e = r.tr("macro.need.game");
    let Some(f) = r.auto.macro_form.as_mut() else { return };
    if !has_win {
        f.error = Some(e);
    } else if !f.on_game {
        f.on_game = true;
        push_game(r);
    }
    cx.notify();
}

/// Edit on game: the window's dots and boxes drawn again from the form.
pub(super) fn push_game(r: &Root) {
    let Some(f) = r.auto.macro_form.as_ref() else { return };
    if !f.on_game {
        return;
    }
    let Some((acc, _)) = window_of(r, f) else { return };
    r.send(Cmd::EditOnGame { account_id: Some(acc), id: Some(f.m.id.clone()), draft: Some(shown_macro(f).into()) });
}

/// What the app says about the form's game: a recording's steps (macroRecorded), what Try it sees (macroSeen), a dot or
/// box dragged on the window (onGameEdit).
pub fn on_event(r: &mut Root, event: bk_base::events::CoreEvent, window: &mut Window, cx: &mut Context<Root>) {
    use bk_base::events::{CoreEvent, GameEdit};
    let nothing = r.tr("macro.nothingRecorded");
    let full = r.i18n.tv("macro.area.full", &[("n", &MAX_AREAS.to_string())]);
    let acc = r.auto.macro_form.as_ref().and_then(|f| window_of(r, f)).map(|(a, _)| a);
    let Some(f) = r.auto.macro_form.as_mut() else { return };
    match event {
        CoreEvent::MacroRecorded { steps, w, h } => {
            if !f.recording {
                return;
            }
            f.recording = false;
            if steps.is_empty() {
                r.toast = Some((nothing, "info".into()));
            } else if f.steps().is_empty() {
                if let Some(l) = f.steps_mut() {
                    l.extend(steps);
                }
                f.m.recorded_size = Some(bk_base::macro_doc::Size { w: w as i64, h: h as i64 });
                f.adding = false;
            } else {
                f.pending = Some((steps, bk_base::macro_doc::Size { w: w as i64, h: h as i64 }));
            }
        }
        CoreEvent::MacroSeen { account_id, image, w, h, boxes, .. } => {
            if f.trial.is_none() || acc.is_some_and(|a| a != account_id.to_string()) || w <= 0 || h <= 0 { return; }
            let Some(image) = image.as_deref().and_then(decode_image) else { return };
            let boxes = boxes.into_iter().map(|b| [b.x as f32, b.y as f32, b.w as f32, b.h as f32]).collect();
            let pic = Pic { image, w: w as f32, h: h as f32 };
            if let Some(old) = f.seen.replace(Seen { pic, boxes }) {
                old.pic.image.remove_asset(cx);
            }
        }
        CoreEvent::OnGameEdit(edit) => {
            let redraw = matches!(&edit, GameEdit::Draw { .. });
            match edit {
                GameEdit::Draw { drawn } => {
                    if !f.on_game { return; }
                    draw_area(f, f.open, [drawn.x as f32, drawn.y as f32, drawn.w as f32, drawn.h as f32], full);
                }
                GameEdit::Done { done } => { if done { f.on_game = false; } }
                GameEdit::Move { step, x, y } => {
                    if let Ok(i) = usize::try_from(step) { f.set_xy(i, x as f32, y as f32); }
                }
                GameEdit::Area { area, rect } => f.set_area_rect(&area, [rect.x as f32, rect.y as f32, rect.w as f32, rect.h as f32]),
                GameEdit::Region { region, test, rect } => {
                    if let Ok(i) = usize::try_from(region) && let Some(st) = f.step_mut(i) {
                        let region = rect4([rect.x as f32, rect.y as f32, rect.w as f32, rect.h as f32]);
                        st.set_region(if test { "test.region" } else { "region" }, Some(Region::Box(region)));
                    }
                }
            }
            fill(f, window, cx);
            if redraw { push_game(r); }
        }
        _ => return,
    }
    cx.notify();
}

/// The app's templates (macroTemplates), for a new macro to start from.
pub(super) fn want_templates(r: &mut Root, cx: &mut Context<Root>) {
    let Some(link) = r.link.clone() else { return };
    let id = r.auto.macro_form.as_ref().map_or(0, |f| f.id);
    let rx = link.typed::<MacroTemplates>(Cmd::MacroTemplates);
    answer(rx, cx, move |r, answer, cx| {
        if let (Some(f), Ok(Ok(v))) = (form_of(r, id), answer) {
            f.templates = Some(v.macros);
            cx.notify();
        }
    });
}

/// A template taken: the macro starts as it is (its steps, settings and areas), as a new one.
pub(super) fn use_template(r: &mut Root, k: usize, window: &mut Window, cx: &mut Context<Root>) {
    let Some(f) = r.auto.macro_form.as_mut() else { return };
    let Some(t) = f.templates.as_ref().and_then(|l| l.get(k)) else { return };
    // The template over what the form has (what the template leaves out stays).
    let mut m = t.r#macro.clone();
    m.id = String::new();
    m.stuck_minutes = m.stuck_minutes.or(f.m.stuck_minutes);
    m.recorded_size = m.recorded_size.or(f.m.recorded_size);
    for (key, v) in &f.m.extra {
        m.extra.entry(key.clone()).or_insert_with(|| v.clone());
    }
    // Its to-dos (the fields it marked on its steps) are said over the form until each is set.
    mark_todos(&mut m);
    f.switch_to(None);
    f.m = m;
    f.remap(|_| None);
    f.tab_sel = None;
    f.open = None;
    f.adding = false;
    f.error = None;
    load_top(f, window, cx);
    fill(f, window, cx);
    push_game(r);
    cx.notify();
}

/// The live run of Try it, or how it ended.
pub(super) fn trial_run<'a>(root: &'a Root, f: &Form) -> Option<&'a MacroRunDto> {
    let t = f.trial.as_ref()?;
    root.state
        .macro_runs
        .iter()
        .filter(|x| x.trial == Some(true) && x.macro_id == t.id && x.account_id == t.account)
        .filter(|x| x.started_at.is_none_or(|at| at.unix_secs() >= t.since - 5))
        .last()
}

pub(super) fn live(run: &MacroRunDto) -> bool {
    run.live()
}

/// The steps that look for something: passed, Try it says it "found" it (MacroEditor.tsx's LOOKS).
pub(super) const LOOKS: [&str; 9] = ["waitImage", "clickImage", "waitColour", "clickColour", "waitText", "if", "loopUntil", "follow", "read"];
/// The steps Try it says nothing of (MacroEditor.tsx's BLOCKS).
pub(super) const BLOCKS: [&str; 5] = ["loop", "endLoop", "else", "endIf", "break"];

/// Try it's lines followed as its run moves (MacroEditor.tsx's effect on run.step and run.status): each step it got past
/// is a line ("found" for those that look for something), and the step it stopped on says why (a setting empty, or
/// nothing seen). While a feature plays in the middle of the main steps, the lines wait where those were.
pub(super) fn track_trial(root: &Root, f: &Form, run: Option<&MacroRunDto>, names: &[(String, String)]) {
    let (Some(t), Some(run)) = (f.trial.as_ref(), run) else { return };
    if f.trial_over.get() {
        return;
    }
    let tried: &[StepDoc] = match t.sec.as_deref().and_then(|id| feat_of(&f.m, id)) {
        Some(fe) => &fe.steps,
        None => &f.m.steps,
    };
    let mut lines = f.lines.borrow_mut();
    let mut line = |k: usize, outcome: &str| {
        let Some(st) = tried.get(k) else { return };
        let n = (k + 1).to_string();
        let what = step_text(root, &f.m, names, st, k + 1);
        let (ok, text) = match outcome {
            "found" => (true, root.i18n.tv("macro.try.found", &[("n", &n), ("what", &what)])),
            "done" => (true, root.i18n.tv("macro.try.done", &[("n", &n), ("what", &what)])),
            "missingValue" => (false, root.i18n.tv("macro.try.empty", &[("n", &n)])),
            _ => (false, root.i18n.tv("macro.try.notSeen", &[("n", &n), ("what", &what)])),
        };
        lines.retain(|x| x.step != k);
        lines.push(TryLine { step: k, ok, text });
    };
    let passed = |k: usize, line: &mut dyn FnMut(usize, &str)| {
        if let Some(st) = tried.get(k) {
            let kind = st.kind.as_str();
            if !BLOCKS.contains(&kind) {
                line(k, if LOOKS.contains(&kind) { "found" } else { "done" });
            }
        }
    };
    let in_feature = run.section.as_deref().is_some_and(|x| !x.is_empty());
    let last = f.last_step.get();
    let at = if in_feature { last } else { run.step.and_then(|x| usize::try_from(x).ok()) };
    let over = !live(run);
    match last {
        Some(l) if at != Some(l) && over => {
            let why = run.reason.as_deref().unwrap_or_default();
            if run.status == "failed" && matches!(why, "missingValue" | "notFound" | "timeout") {
                line(l, if why == "missingValue" { "missingValue" } else { "notFound" });
            } else if run.status == "done" {
                passed(l, &mut line);
            }
        }
        Some(l) if at.is_some_and(|a| a != l) => passed(l, &mut line),
        _ => {}
    }
    if over {
        f.trial_over.set(true);
    }
    f.last_step.set(at);
}

/// Each state the app sends (Root::set_state, after the state is kept): Try it's lines follow every step the run is
/// seen on, not only the one the next frame shows (several states can come between two frames).
pub fn on_state(root: &Root) {
    let Some(f) = root.auto.macro_form.as_ref() else { return };
    if f.trial.is_none() || f.trial_over.get() {
        return;
    }
    let others: Vec<(String, String)> = saved_macros(root).iter().filter(|o| o.id != f.m.id).map(|o| (o.id.clone(), o.name.clone())).collect();
    track_trial(root, f, trial_run(root, f), &others);
}

/// Try it: the macro as it is in the form, once, on the window chosen; again, it stops.
pub(super) fn try_it(r: &mut Root, window: &mut Window, cx: &mut Context<Root>) {
    start_trial(r, window, cx, false);
}

pub(super) fn start_trial(r: &mut Root, window: &mut Window, cx: &mut Context<Root>, single: bool) {
    let Some(f) = r.auto.macro_form.as_ref() else { return };
    if let (Some(t), Some(run)) = (f.trial.as_ref(), trial_run(r, f)) {
        if live(run) {
            r.send(Cmd::StopMacros { account_id: t.account.to_string(), trial: true, id: t.id.to_string() });
            return;
        }
    }
    let Some((acc, _)) = window_of(r, f) else {
        let e = r.tr("macro.need.try");
        if let Some(f) = r.auto.macro_form.as_mut() {
            f.error = Some(e);
        }
        return cx.notify();
    };
    let name = text(&f.name, cx).trim().to_string();
    // A feature's Try plays its steps alone: the main steps' problems don't stop it.
    let first = problems(&r.i18n, &f.m, &name, saved_macros(r)).into_iter().find(|p| !p.warn && (f.sec.is_none() || (p.sec == f.sec && p.step.is_some())));
    if let Some(p) = first {
        let e = r.tr("macro.tryFix");
        if let Some(f) = r.auto.macro_form.as_mut() {
            f.error = Some(if p.step.is_some() { e } else { p.text });
            f.tried = true;
            show_at(f, (p.step, p.sec), window, cx);
        }
        return cx.notify();
    }
    let mut draft = shown_macro(f);
    draft.name = name;
    let Some(link) = r.link.clone() else { return };
    let rx = link.typed::<MacroTrial>(Cmd::MacroTryRun { single, breaks: if !f.debug {Vec::new()} else {f.breakpoints.iter().filter_map(|(sec,i)| (sec == &f.sec).then_some(*i as i32)).collect()}, account_id: acc.clone(), draft: draft.into() });
    let mut id = 0;
    if let Some(f) = r.auto.macro_form.as_mut() {
        f.error = None;
        id = f.id;
    }
    answer(rx, cx, move |r, answer, cx| {
        let Some(f) = form_of(r, id) else { return };
        match answer {
            Ok(Ok(trial)) => {
                {
                    f.trial = Some(Trial { id: trial.macro_id.to_string(), account: acc, since: crate::time::now_secs(), sec: f.sec.clone() });
                    // A new try's lines start over (MacroEditor.tsx's tryIt: setLines([]), lastStep = null).
                    f.lines.borrow_mut().clear();
                    f.last_step.set(None);
                    f.trial_over.set(false);
                }
            }
            Ok(Err(e)) => f.error = Some(e),
            Err(_) => {}
        }
        cx.notify();
    });
}

/// Record: what is done on the window comes in as steps (macroRecorded) once it is stopped.
pub(super) fn record(r: &mut Root, cx: &mut Context<Root>) {
    let Some(f) = r.auto.macro_form.as_ref() else { return };
    let Some((acc, _)) = window_of(r, f) else {
        let e = r.tr("macro.need.record");
        if let Some(f) = r.auto.macro_form.as_mut() {
            f.error = Some(e);
        }
        return cx.notify();
    };
    let Some(link) = r.link.clone() else { return };
    let mut id = 0;
    if let Some(f) = r.auto.macro_form.as_mut() {
        f.recording = true;
        f.pending = None;
        id = f.id;
    }
    let rx = link.typed::<()>(Cmd::RecordMacro { account_id: acc.to_string() });
    cx.notify();
    answer(rx, cx, move |r, answer, cx| {
        if let (Some(f), Ok(Err(e))) = (form_of(r, id), answer) {
            f.recording = false;
            f.error = Some(e);
        }
        cx.notify();
    });
}

