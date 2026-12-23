// Two boxes of the frame's, as the web page had them.
//
// Send feedback (ui/src/Feedback.tsx; app.js's feedbackModal): what it is (something that doesn't work, or an idea),
// the message, how to reach you (optional), whether Bloxkeep's error log goes along, and "See exactly what will be
// sent" (the app's "feedbackPreview"); Send is the app's "sendFeedback".
//
// What's new (ui/src/WhatsNew.tsx; app.js's showWhatsNew): the newest release first, its headline features (each may
// lead to a place), then what is new, improved, fixed and removed; the releases skipped since fold below. Shown by
// itself after an update (the app's state carries whatsNew once), and from Settings.
use bk_base::cmd::{Cmd, FeedbackAsk};
use gpui_kit::component::WindowExt as _;
use gpui_kit::component::dialog::DialogEntrance;
use gpui_kit::{prelude::*, *};
use serde_json::json;
use bk_base::state::ReleaseDto;
use crate::ask::answer;

use crate::{
    kit::*,
    pages::Page,
    shell::Root,
    theme::*,
};

#[derive(Default)]
pub struct Data {
    /// Feedback: open; an idea (not something broken); the error log goes along; what would be sent, when asked to
    /// see it; what is wrong; and whether it is being sent.
    fb_open: bool,
    idea: bool,
    log: bool,
    preview: Option<String>,
    error: Option<String>,
    busy: bool,
    /// What's new: the releases before the newest are unfolded.
    older: bool,
}

// ───────────────────────── feedback ─────────────────────────

/// What is typed changed: an open preview is shut again rather than left out of date, and the old problem goes.
pub fn edited(r: &mut Root) {
    r.extras.preview = None;
    r.extras.error = None;
}

fn values(r: &Root, cx: &App) -> FeedbackAsk {
    FeedbackAsk {
        kind: if r.extras.idea { "idea" } else { "bug" }.into(),
        text: r.fb_text.read(cx).value().to_string(),
        contact: r.fb_contact.read(cx).value().to_string(),
        log: r.extras.log,
    }
}

fn send(r: &mut Root, window: &mut Window, cx: &mut Context<Root>) {
    if r.extras.busy {
        return;
    }
    let v = values(r, cx);
    if v.text.trim().chars().count() < 3 {
        r.extras.error = Some(r.tr("fb.needText"));
        window.refresh();
        return;
    }
    let Some(link) = r.link.clone() else { return };
    r.extras.busy = true;
    r.extras.error = None;
    window.refresh();
    let rx = link.typed::<()>(Cmd::SendFeedback(v));
    cx.spawn_in(window, async move |this, cx| {
        let answer = rx.await;
        let _ = this.update_in(cx, |r, window, cx| {
            // Still this box's sending: open, and not a box opened again since (which starts idle). Else the box it was
            // sent from is gone, and whatever is on top now isn't closed.
            let mine = r.extras.fb_open && r.extras.busy;
            r.extras.busy = false;
            match answer {
                Ok(Ok(_)) => {
                    if mine {
                        r.extras.fb_open = false;
                        window.close_dialog(cx);
                    }
                    r.toast = Some((r.tr("fb.sent"), "ok".into()));
                }
                // Shut meanwhile (the send went on without it): the problem as a toast, else nobody would see it.
                Ok(Err(e)) if !mine => r.toast = Some((e.to_string(), "error".into())),
                Ok(Err(e)) => r.extras.error = Some(e.to_string()),
                Err(_) => {}
            }
            window.refresh();
            cx.notify();
        });
    })
    .detach();
}

/// "See exactly what will be sent": asked from the app, or shut again.
fn look(r: &mut Root, window: &mut Window, cx: &mut Context<Root>) {
    if r.extras.preview.take().is_some() {
        window.refresh();
        return;
    }
    let Some(link) = r.link.clone() else { return };
    let rx = link.typed::<bk_base::reply::FeedbackPreview>(Cmd::FeedbackPreview(values(r, cx)));
    cx.spawn_in(window, async move |this, cx| {
        if let Ok(Ok(v)) = rx.await {
            let _ = this.update_in(cx, |r, window, _| {
                if r.extras.fb_open {
                    r.extras.preview = Some(v.preview);
                    window.refresh();
                }
            });
        }
    })
    .detach();
}

pub fn open_feedback(r: &mut Root, window: &mut Window, cx: &mut Context<Root>) {
    r.extras = Data { fb_open: true, log: true, older: r.extras.older, ..Default::default() };
    let hint = r.tr("fb.textPh");
    r.fb_text.update(cx, |st, cx| {
        st.set_value("", window, cx);
        st.set_placeholder(hint, window, cx);
    });
    let hint = r.tr("fb.contactPh");
    r.fb_contact.update(cx, |st, cx| {
        st.set_value("", window, cx);
        st.set_placeholder(hint, window, cx);
    });
    let this = cx.weak_entity();
    // The words' box has the keyboard as the box opens (given here, once).
    let keys = r.fb_text.read(cx).focus_handle(cx);
    window.open_dialog(cx, move |dialog, window, cx| {
        let Some(root) = this.upgrade() else { return dialog };
        let r = root.read(cx);
        let f = &r.extras;
        let label = |key: &str, hint: Option<&str>| {
            div()
                .flex()
                .items_center()
                .gap(px(6.))
                .text_size(px(T_S))
                .font_weight(FontWeight::MEDIUM)
                .text_color(c(TEXT_2))
                .child(r.tr(key))
                .when_some(hint, |d, h| d.child(div().font_weight(FontWeight::NORMAL).text_color(c(MUTED)).child(r.tr(h))))
        };
        // Two answers: a pair to pick from, not a list to open.
        let mut kind = div().relative().flex().gap(px(2.)).p(px(3.)).rounded(px(R_M)).bg(c(INSET)).child(flow_from("fb-kind"));
        for (key, idea) in [("fb.bug", false), ("fb.idea", true)] {
            let this = this.clone();
            kind = kind.child(
                segment(key, f.idea == idea)
                    .flex_1()
                    .h(px(H_L - 6.))
                    .px(px(10.))
                    .justify_center()
                    .text_size(px(T_M))
                    .cursor_pointer()
                    .child(r.tr(key))
                    .on_click(move |_, w, cx| {
                        let _ = this.update(cx, |r, _| {
                            if r.extras.idea != idea {
                                edited(r);
                                r.extras.idea = idea;
                                // An idea rarely needs the log; a report of something broken usually does.
                                r.extras.log = !idea;
                            }
                        });
                        w.refresh();
                    }),
            );
        }
        kind = kind.child(flow_to());
        let (log, see, cancel, go) = (this.clone(), this.clone(), this.clone(), this.clone());
        let mut body = div()
            .flex()
            .flex_col()
            .gap(px(14.))
            .child(div().flex().flex_col().gap(px(6.)).child(label("fb.kind", None)).child(kind))
            .child(
                div().flex().flex_col().gap(px(6.)).child(label("fb.text", None)).child(text_area(&r.fb_text)),
            )
            .child(div().flex().flex_col().gap(px(6.)).child(label("fb.contact", Some("fb.optional"))).child(field(&r.fb_contact, None)))
            // (Its sentence wraps inside the dialog instead of running past its edge.)
            .child(div().w_full().flex().child(Check::new("fb-log", f.log).label(r.tr("fb.log")).on_toggle(move |on, w, cx| {
                let on = *on;
                let _ = log.update(cx, |r, _| {
                    edited(r);
                    r.extras.log = on;
                });
                w.refresh();
            })))
            .child(div().flex().child(Button::new("fb-look", r.tr("fb.preview")).icon("eye").quiet().small().on_click(move |_, w, cx| {
                let _ = see.update(cx, |r, cx| look(r, w, cx));
            })));
        if let Some(text) = &f.preview {
            let mut lines = div().id("fb-preview").max_h(px(180.)).overflow_y_scroll().p(px(10.)).rounded(px(R_M)).bg(c(INSET)).flex().flex_col().text_size(px(T_S)).line_height(px(16.)).text_color(c(TEXT_2));
            for line in text.lines() {
                lines = lines.child(if line.is_empty() { div().h(px(8.)) } else { div().child(line.to_string()) });
            }
            body = body.child(lines);
        }
        body = body.child(
            div().flex().gap(px(8.)).text_size(px(T_S)).line_height(px(16.)).text_color(c(MUTED)).child(div().mt(px(1.)).flex_none().child(icon("shield", 13., c(MUTED)))).child(div().min_w_0().flex_1().child(r.tr("fb.fine"))),
        );
        if let Some(why) = f.error.clone() {
            body = body.child(form_error(why));
        }
        let shut = this.clone();
        let foot = dialog_foot()
            .child(Button::new("fb-cancel", r.tr("common.cancel")).on_click(move |_, w, cx| {
                let _ = cancel.update(cx, |r, cx| leave_feedback(r, w, cx));
            }))
            // While it goes: says so and takes no second press (it took seconds with nothing to show, so it was closed or
            // pressed again).
            .child(Button::new("fb-send", r.tr(if f.busy { "fb.sending" } else { "fb.send" })).primary().disabled(f.busy).on_click(move |_, w, cx| {
                let _ = go.update(cx, |r, cx| send(r, w, cx));
            }));
        let esc = shut.clone();
        esc_closes(framed(dialog, r.tr("fb.title"), r.tr("common.close"), move |_, w, cx| {
            let _ = shut.update(cx, |r, cx| leave_feedback(r, w, cx));
        }), move |w, cx| {
            let _ = esc.update(cx, |r, cx| leave_feedback(r, w, cx));
        })
        .w(px(DIALOG_W))
        .centered()
        // (A click beside it doesn't close it: that would throw away what was written.)
        .overlay_closable(false)
        .entrance(DialogEntrance::FadeSlide)
        .child(dialog_body(body))
        .footer(foot)
    });
    window.focus(&keys, cx);
}

/// Cancel, Esc and the ×: closed, asking first when something was written. (While it is being sent it just closes: the
/// report goes on its way.)
fn leave_feedback(r: &mut Root, window: &mut Window, cx: &mut Context<Root>) {
    let close = |r: &mut Root, window: &mut Window, cx: &mut Context<Root>| {
        r.extras.fb_open = false;
        window.close_dialog(cx);
    };
    if !r.extras.busy && !r.fb_text.read(cx).value().trim().is_empty() {
        r.ask_discard(window, cx, close);
    } else {
        close(r, window, cx);
    }
}

// ───────────────────────── what's new ─────────────────────────

/// Where a headline's button leads: a place by its name, a part of Settings ("settings:perf", or a row in it brought
/// into view, "settings:appearance:language"), or Bloxkeep on GitHub.
fn go_to(r: &mut Root, target: &str) {
    if let Some(rest) = target.strip_prefix("settings:") {
        let (part, spot) = rest.split_once(':').unwrap_or((rest, ""));
        if let Some(p) = crate::pages::settings::Part::ALL.into_iter().find(|p| p.key() == part) {
            r.settings.part = p;
        }
        r.settings.scroll.set_offset(point(px(0.), px(0.)));
        r.settings.spot = (!spot.is_empty()).then(|| (spot.to_string(), std::time::Instant::now(), Default::default()));
        r.go(Page::Settings);
    } else if target == "github" {
        r.send(Cmd::OpenGitHub);
    } else if let Some(p) = Page::from_key(target) {
        r.go(p);
    }
}

/// "2026-11-08" as "November 8, 2026", "8 tháng 11, 2026", "8 de noviembre de 2026".
fn day(date: &str) -> String {
    let mut parts = date.split('-').filter_map(|p| p.parse::<i64>().ok());
    let (Some(y), Some(m), Some(d)) = (parts.next(), parts.next(), parts.next()) else { return String::new() };
    if !(1..=12).contains(&m) {
        return String::new();
    }
    crate::lang::cur().date_long(d, m, y)
}

/// A release's lines in the language shown (English where there is no translation).
fn pick(en: &[String], own: &[String], vi: bool) -> Vec<String> {
    if vi && !own.is_empty() { own.to_vec() } else { en.to_vec() }
}

/// "Title: what it does" as its title and its words; a note without a short title before its first ": " is all words.
fn split_note(note: &str) -> (Option<String>, String) {
    match note.find(": ") {
        Some(i) if i > 0 && note[..i].chars().count() <= 60 && !note[..i].contains('.') => {
            let text = &note[i + 2..];
            // (Under its own title it starts a sentence: "choose it…" reads "Choose it…".)
            let mut chars = text.chars();
            let text = match chars.next() {
                Some(first) => first.to_uppercase().collect::<String>() + chars.as_str(),
                None => String::new(),
            };
            (Some(note[..i].to_string()), text)
        }
        _ => (None, note.to_string()),
    }
}

/// A kind's notes: a bullet each, its short title (when it has one) before its words. `quiet`: in the second colour
/// (what was fixed reads after what is new).
fn notes(items: Vec<String>, quiet: bool) -> Div {
    let mut list = div().flex().flex_col().gap(px(6.));
    for note in items {
        let (title, text) = split_note(&note);
        list = list.child(
            div().flex().gap(px(10.)).text_size(px(T_M)).line_height(px(20.))
                .child(div().mt(px(8.)).size(px(4.)).flex_none().rounded_full().bg(c(if quiet { MUTED } else { TEXT_2 })))
                .child(
                    div()
                        .min_w_0()
                        .flex_1()
                        .flex()
                        .flex_col()
                        .when_some(title, |d, t| d.child(div().font_weight(FontWeight::SEMIBOLD).text_color(c(TEXT)).child(t)))
                        .child(div().text_color(c(if quiet { TEXT_2 } else { TEXT })).child(text)),
                ),
        );
    }
    list
}

/// A release's lists: its own lines, then New, Improved, Fixed and Removed, each under its small tag.
fn release(root: &Root, rel: &ReleaseDto, also: bool) -> Vec<Div> {
    let vi = root.i18n.vietnamese;
    let section = |text: Option<String>, tint: Option<u32>, items| {
        let tag = |title: String| {
            let (ground, words) = match tint {
                Some(t) => (ca(t, 0.14), c(t)),
                None => (ca(WHITE, 0.07), c(TEXT_2)),
            };
            div().flex().child(div().h(px(22.)).px(px(10.)).flex().items_center().rounded(px(R_XS)).bg(ground).text_size(px(T_S)).font_weight(FontWeight::SEMIBOLD).text_color(words).child(title))
        };
        div().flex().flex_col().gap(px(8.)).when_some(text, |d, title| d.child(tag(title))).child(notes(items, tint.is_none()))
    };
    let mut out = Vec::new();
    let own = pick(rel.en.as_deref().unwrap_or_default(), rel.vi.as_deref().unwrap_or_default(), vi);
    if !own.is_empty() {
        out.push(section(also.then(|| root.tr("wn.also")), Some(FACE), own));
    }
    for (part, k, tint) in [(&rel.new, "new", Some(OK)), (&rel.improved, "improved", Some(ONLINE)), (&rel.fixed, "fixed", None), (&rel.removed, "removed", None)] {
        let items = part.as_ref().map(|n| pick(&n.en, &n.vi, vi)).unwrap_or_default();
        if !items.is_empty() {
            out.push(section(Some(root.tr(&format!("wn.kind.{k}"))), tint, items));
        }
    }
    out
}

/// Settings' What's new: the app's notes for the version running, or that there are none.
pub fn ask_whats_new(r: &mut Root, cx: &mut Context<Root>) {
    let Some(link) = r.link.clone() else { return };
    let rx = link.typed::<Vec<ReleaseDto>>(Cmd::WhatsNew);
    answer(rx, cx, move |r, answer, cx| {
        match answer {
            Ok(Ok(list)) if !list.is_empty() => r.show_whats_new(list, cx),
            Ok(Ok(_)) => r.toast = Some((r.tr("wn.none"), "info".into())),
            Ok(Err(e)) => r.toast = Some((e.to_string(), "error".into())),
            Err(_) => {}
        }
        cx.notify();
    });
}

/// A feature's picture ("whatsnew/1.0.16-macros.{lang}.webp") as a file: in the "wwwroot" folder beside the program
/// (BLOXKEEP_WWWROOT: another), else the source tree's for a run from it. Only a plain name inside that folder.
fn wn_picture(rel: &str, vi: bool) -> Option<String> {
    let rel = rel.replace("{lang}", if vi { "vi" } else { "en" });
    if rel.is_empty() || rel.contains("..") || rel.contains(':') || rel.contains('\\') || rel.starts_with('/') {
        return None;
    }
    let exe = std::env::current_exe().ok().and_then(|p| p.parent().map(|p| p.to_path_buf()));
    let mut roots: Vec<std::path::PathBuf> = Vec::new();
    if let Some(d) = std::env::var_os("BLOXKEEP_WWWROOT").filter(|d| !d.is_empty()) {
        roots.push(d.into());
    }
    roots.extend(exe.iter().map(|e| e.join("wwwroot")));
    if let Some(a) = std::env::var_os("BLOXKEEP_UI_ASSETS") {
        roots.push(std::path::PathBuf::from(a).join("..").join("..").join("RobloxManager").join("wwwroot"));
    }
    roots.into_iter().map(|r| r.join(&rel)).find(|f| f.is_file()).map(|f| f.to_string_lossy().into_owned())
}

/// A feature's demo as a clip: the MP4 beside its picture ("….webp" → "….mp4"), played by the video player. GPUI
/// draws an animated WebP as its first frame only (it decodes every frame of a GIF alone), and all of a demo's frames
/// held at once would be ~370 MB (184 at 900×562); the player keeps a few frames ahead and stops when not drawn.
fn wn_clip(rel: &str, vi: bool) -> Option<String> {
    rel.strip_suffix(".webp").and_then(|stem| wn_picture(&format!("{stem}.mp4"), vi))
}

/// The update box (the mockup "Cập nhật trong app", B+): the theme's picture across its head with Bloxkeep's logo, the
/// version and where it stands (downloading or downloaded, the version you have); the download's bar with its share and
/// megabytes; the new version's notes as the package carries them, two of each group (New, Improved, Fixed) as tiles;
/// then Skip this version, Later and Restart to update (held back until the download is whole). Opened as the download
/// starts and follows it live. Later closes it for now; Skip this version keeps it from coming back for that version
/// (it still installs at a quiet moment by itself).
pub fn update_ready(r: &mut Root, version: String, window: &mut Window, cx: &mut Context<Root>) {
    const W: f32 = 560.;
    const HEAD: f32 = 132.;
    let this = cx.weak_entity();
    // The theme's picture for the head, drawn ahead (it comes in on a later drawing once made).
    let scale = window.scale_factor();
    let (pw, ph) = ((W * scale).round() as u32, (HEAD * scale).round() as u32);
    if let Some(b) = crate::theme::backdrop().filter(|b| !b.file.is_empty() && b.video.is_none()) {
        let _ = crate::scene::thumb(&b.file, b.under, b.veil, pw, ph, cx);
    }
    let words = [
        "upd.pillDownloading",
        "upd.pillDownloaded",
        "upd.youHave",
        "upd.dlPct",
        "upd.mbOf",
        "upd.readyShort",
        "upd.closesHint",
        "upd.skip",
        "upd.later",
        "upd.restart",
        "upd.popBody",
        "wn.kind.new",
        "wn.kind.improved",
        "wn.kind.fixed",
    ]
    .map(|k| r.tr(k));
    let vi = r.i18n.vietnamese;
    window.open_dialog(cx, move |dialog, window, cx| {
        let [pill_dl, pill_done, you_have, dl_pct, mb_of, ready_short, closes, skip, later, restart, fallback, k_new, k_imp, k_fix] = words.clone();
        let u = this.upgrade().map(|root| root.read(cx).state.update.clone()).unwrap_or_default();
        let ready = u.status == "ready";
        let v = u.version.clone().filter(|v| !v.is_empty()).unwrap_or_else(|| version.clone());
        let skip_v = v.clone();
        let put_off = move |_: &ClickEvent, w: &mut Window, cx: &mut App| {
            crate::prefs::set("updPopupLater", json!(skip_v.clone()));
            w.close_dialog(cx);
        };
        let close = |_: &ClickEvent, w: &mut Window, cx: &mut App| w.close_dialog(cx);
        let go = this.clone();

        // Head: the theme's picture (its ground colour without one), a shade for the words, the logo and the version.
        let back = crate::theme::backdrop();
        let pic = back
            .as_ref()
            .filter(|b| !b.file.is_empty() && b.video.is_none())
            .and_then(|b| crate::scene::thumb_kept(&b.file, b.veil, pw, ph, cx));
        let under = back.as_ref().map_or_else(|| c(RAISED), |b| b.under);
        let pill = |text: String, bg: Hsla, fg: Hsla| div().px(px(8.)).py(px(2.)).rounded_full().bg(bg).text_size(px(T_S)).line_height(px(16.)).font_weight(FontWeight::SEMIBOLD).text_color(fg).child(text);
        let state_pill = if ready {
            pill(pill_done, rgba_(0x34d399, 0.22), rgb_(0xa7f3d0))
        } else {
            pill(pill_dl, rgba_(0x000000, 0.32), c(TEXT))
        };
        let head = div()
            .relative()
            .w_full()
            .h(px(HEAD))
            .bg(under)
            .overflow_hidden()
            .children(pic.map(|p| img(ImageSource::Render(p)).absolute().inset_0().size_full()))
            .child(div().absolute().inset_0().bg(rgba_(0x1e0a23, 0.42)))
            .child(div().absolute().top(px(12.)).right(px(12.)).child(dialog_x(later.clone(), close)))
            .child(
                div()
                    .absolute()
                    .left(px(24.))
                    .bottom(px(20.))
                    .flex()
                    .items_center()
                    .gap(px(16.))
                    .child(img(crate::crisp::logo(60., window)).size(px(60.)))
                    .child(
                        div()
                            .flex()
                            .flex_col()
                            .gap(px(4.))
                            .child(div().text_size(px(T_FIG)).line_height(px(28.)).font_weight(FontWeight::BOLD).text_color(c(TEXT)).child(format!("Bloxkeep {v}")))
                            .child(
                                div()
                                    .flex()
                                    .items_center()
                                    .gap(px(8.))
                                    .child(state_pill)
                                    .child(div().text_size(px(T_S)).line_height(px(16.)).text_color(c(TEXT_2)).child(you_have.replace("{v}", &u.current))),
                            ),
                    ),
            );

        // The download: its share and megabytes, or that it is whole and what installing does.
        let pct = if ready { 100 } else { u.progress.clamp(0, 100) };
        let (left, right) = if ready {
            (ready_short, closes)
        } else {
            let mb = |b: f64| format!("{:.1}", b / 1_048_576.);
            let of = if u.size > 0 {
                mb_of.replace("{a}", &mb(u.size as f64 * pct as f64 / 100.)).replace("{b}", &mb(u.size as f64))
            } else {
                String::new()
            };
            (dl_pct.replace("{p}", &pct.to_string()), of)
        };
        let bar = div()
            .px(px(24.))
            .py(px(16.))
            .flex()
            .flex_col()
            .gap(px(8.))
            .border_b_1()
            .border_color(c(LINE))
            .child(
                div()
                    .flex()
                    .items_baseline()
                    .gap(px(12.))
                    .child(div().text_size(px(T_M)).font_weight(FontWeight::SEMIBOLD).text_color(c(TEXT)).child(left))
                    .child(div().ml_auto().text_size(px(T_S)).text_color(c(MUTED)).child(right)),
            )
            .child(
                div()
                    .h(px(6.))
                    .w_full()
                    .rounded(px(3.))
                    .bg({
                        let mut t = c(TEXT);
                        t.a = 0.12;
                        t
                    })
                    .relative()
                    .child(div().absolute().left_0().top_0().h(px(6.)).w(px((W - 48.) * pct as f32 / 100.)).rounded(px(3.)).bg(c(FACE))),
            );

        // The notes: two of each group, as tiles.
        let groups = notes_groups(&u.notes, vi);
        let kinds = [("new", k_new, 0x34d399u32, 0xa7f3d0u32, "star"), ("improved", k_imp, 0x60a5fa, 0xbfdbfe, "trendUp"), ("fixed", k_fix, 0xfbbf24, 0xfde68a, "wrench")];
        let mut list = div().px(px(24.)).pt(px(18.)).pb(px(20.)).flex().flex_col().gap(px(14.));
        let mut any = false;
        for (kind, label, tone, soft, glyph) in kinds {
            let items: Vec<&(String, String)> = groups.iter().filter(|(k, _)| *k == kind).flat_map(|(_, l)| l.iter()).take(2).collect();
            if items.is_empty() {
                continue;
            }
            any = true;
            let tiles = items.into_iter().map(|(title, rest)| {
                div()
                    .flex()
                    .items_center()
                    .gap(px(10.))
                    .p(px(10.))
                    .rounded(px(R_L))
                    .bg(rgba_(0xffffff, 0.05))
                    .min_w_0()
                    .child(div().size(px(34.)).flex_none().rounded(px(R_S)).bg(rgba_(tone, 0.15)).flex().items_center().justify_center().child(icon(glyph, 18., rgb_(tone))))
                    .child(
                        div()
                            .flex()
                            .flex_col()
                            .min_w_0()
                            .child(div().text_size(px(T_M)).line_height(px(18.)).font_weight(FontWeight::SEMIBOLD).text_color(c(TEXT)).truncate().child(title.clone()))
                            .children((!rest.is_empty()).then(|| div().text_size(px(T_S)).line_height(px(16.)).text_color(c(MUTED)).truncate().child(rest.clone()))),
                    )
            });
            list = list.child(
                div()
                    .flex()
                    .flex_col()
                    .gap(px(8.))
                    .child(
                        div()
                            .flex()
                            .child(div().px(px(8.)).py(px(1.)).rounded(px(R_XS)).bg(rgba_(tone, 0.15)).text_size(px(T_XS)).line_height(px(16.)).font_weight(FontWeight::BOLD).text_color(rgb_(soft)).child(label.to_uppercase())),
                    )
                    .child(div().grid().grid_cols(2).gap(px(8.)).children(tiles)),
            );
        }
        if !any {
            list = list.child(div().text_size(px(T_M)).line_height(px(21.)).text_color(c(TEXT_2)).child(fallback));
        }

        dialog
            .close_button(false)
            .p_0()
            .gap_0()
            .w(px(W))
            .centered()
            .entrance(DialogEntrance::FadeSlide)
            .child(div().flex().flex_col().rounded_t(px(R_HERO)).overflow_hidden().child(head).child(bar).child(list))
            .footer(
                dialog_foot()
                    .child(Button::new("upd-skip", skip).quiet().on_click(put_off))
                    .child(div().flex_1())
                    .child(Button::new("upd-later", later).on_click(close))
                    .child(Button::new("upd-now", restart).icon("refresh").primary().disabled(!ready).on_click(move |_, w, cx| {
                        w.close_dialog(cx);
                        let _ = go.update(cx, |r, cx| {
                            r.ask_typed::<()>(Cmd::ApplyUpdate, cx, |_, _| {});
                            cx.notify();
                        });
                    })),
            )
    });
}

/// The notes the update package carries (release-notes.ps1's Markdown) as (group, [(title, words)]), in the app's
/// language: English before "**Tiếng Việt**", Vietnamese after. A line's "**Title**: words" splits there; a line
/// without a title is its own title. Lines before any group heading count as new.
fn notes_groups(md: &str, vi: bool) -> Vec<(&'static str, Vec<(String, String)>)> {
    let part = match md.split_once("**Tiếng Việt**") {
        Some((en, v)) => if vi { v } else { en },
        None => md,
    };
    let mut out: Vec<(&'static str, Vec<(String, String)>)> = vec![("new", vec![])];
    for line in part.lines().map(str::trim) {
        if let Some(head) = line.strip_prefix("#### ") {
            let kind = match head.trim() {
                "New" | "Mới" => "new",
                "Improved" | "Cải thiện" => "improved",
                "Fixed" | "Đã sửa" => "fixed",
                _ => "removed",
            };
            out.push((kind, vec![]));
        } else if let Some(item) = line.strip_prefix("- ") {
            let pair = match item.strip_prefix("**").and_then(|t| t.split_once("**:")) {
                Some((title, rest)) => (title.trim().to_string(), rest.trim().to_string()),
                None => (item.trim().to_string(), String::new()),
            };
            if let Some(last) = out.last_mut() {
                last.1.push(pair);
            }
        }
    }
    out
}

fn rgb_(hex: u32) -> Hsla {
    rgb(hex).into()
}

fn rgba_(hex: u32, a: f32) -> Hsla {
    let mut h: Hsla = rgb(hex).into();
    h.a = a;
    h
}

pub fn whats_new(r: &mut Root, releases: Vec<ReleaseDto>, window: &mut Window, cx: &mut Context<Root>) {
    if releases.is_empty() {
        return;
    }
    r.extras.older = false;
    // The pictures' files, found once as the box opens (in both languages), not on every drawing of it.
    let files: Vec<[Option<String>; 2]> = releases[0]
        .highlights
        .as_ref()
        .map(|l| l.iter().map(|h| [wn_picture(h.image.as_deref().unwrap_or_default(), false), wn_picture(h.image.as_deref().unwrap_or_default(), true)]).collect())
        .unwrap_or_default();
    // Each demo's clip in both languages, made once as the box opens; none plays until drawn, and they go with the box.
    // One that can't play on this PC (no decoder) leaves its picture in its place.
    let failed: std::rc::Rc<std::cell::RefCell<std::collections::HashSet<String>>> = Default::default();
    let clips: Vec<[Option<(String, Entity<crate::video::Video>)>; 2]> = releases[0]
        .highlights
        .as_ref()
        .map(|l| {
            l.iter()
                .map(|h| {
                    [false, true].map(|vi| {
                        let path = wn_clip(h.image.as_deref().unwrap_or_default(), vi)?;
                        let video = cx.new(|cx| crate::video::Video::quiet(std::path::PathBuf::from(&path), cx));
                        let (gone, key) = (failed.clone(), path.clone());
                        cx.subscribe(&video, move |_, _, _: &crate::video::Failed, cx| {
                            gone.borrow_mut().insert(key.clone());
                            cx.notify();
                        })
                        .detach();
                        Some((path, video))
                    })
                })
                .collect()
        })
        .unwrap_or_default();
    let this = cx.weak_entity();
    window.open_dialog(cx, move |dialog, window, cx| {
        let Some(root) = this.upgrade() else { return dialog };
        let vi = root.read(cx).i18n.vietnamese;
        let latest = &releases[0];
        let highlights = latest.highlights.clone().unwrap_or_default();
        // Each feature's picture or demo, in the app's language (loaded as the box shows; the box draws again then),
        // with its shape: drawn whole at the card's width, never cut to a strip (review 9.1).
        let pictures: Vec<Option<(std::sync::Arc<Image>, f32)>> = highlights
            .iter()
            .enumerate()
            .map(|(i, _)| {
                let path = files.get(i).and_then(|f| f[usize::from(vi)].clone())?;
                let p = crate::images::pic(&path, cx)?;
                let shape = crate::images::dims(&path, cx).map(|(w, h)| w as f32 / h as f32).filter(|a| a.is_finite() && *a > 0.2 && *a < 6.).unwrap_or(16. / 10.);
                Some((p, shape))
            })
            .collect();
        let has_pictures = files.iter().any(|f| f[usize::from(vi)].is_some());
        // (A reading column, as the mock-up: 560 of words, wider only for its pictures.)
        let wide = (f32::from(window.viewport_size().width) - 40.).clamp(320., if has_pictures { 680. } else { 560. });
        let r = root.read(cx);
        let older = &releases[1..];
        let when = day(&latest.date);
        let mut body = div().flex().flex_col().gap(px(16.));
        for (i, h) in highlights.iter().enumerate() {
            let words = pick(&h.en, &h.vi, vi);
            let (title, text, button) = (words.first().cloned().unwrap_or_default(), words.get(1).cloned().unwrap_or_default(), words.get(2).cloned().unwrap_or_default());
            let target = h.go.clone().unwrap_or_default();
            let go = this.clone();
            let picture = pictures.get(i).cloned().flatten();
            let clip = clips
                .get(i)
                .and_then(|c| c[usize::from(vi)].clone())
                .filter(|(path, _)| !failed.borrow().contains(path))
                .map(|(_, v)| (v, picture.as_ref().map(|(_, shape)| *shape).unwrap_or(16. / 10.)));
            // Its name and words, then its picture or clip whole at the card's width, then its button. (The picture used to
            // lead; after a feature without one it read as the one above's.)
            let words = div().min_w_0().flex().flex_col().items_start().gap(px(6.))
                .child(div().text_size(px(T_GROUP)).font_weight(FontWeight::SEMIBOLD).child(title))
                .child(div().text_size(px(T_M)).line_height(px(20.)).text_color(c(TEXT_2)).child(text));
            body = body.child(
                div().flex().flex_col().items_start().gap(px(12.))
                    .child(words)
                    .when_some(clip.clone(), |d, (video, shape)| {
                        d.child(div().w_full().aspect_ratio(shape).rounded(px(R_M)).border_1().border_color(c(LINE)).bg(c(GROUND)).overflow_hidden().child(video))
                    })
                    .when_some(picture.filter(|_| clip.is_none()), |d, (p, shape)| {
                        d.child(div().w_full().aspect_ratio(shape).rounded(px(R_M)).border_1().border_color(c(LINE)).bg(c(GROUND)).overflow_hidden()
                            .child(img(p).size_full().object_fit(ObjectFit::Contain)))
                    })
                    .when(!target.is_empty() && !button.is_empty(), |d| {
                        d.child(Button::new(("wn-go", i), button).icon_end("chevronRight").small().on_click(move |_, w, cx| {
                            w.close_dialog(cx);
                            let _ = go.update(cx, |r, cx| {
                                go_to(r, &target);
                                cx.notify();
                            });
                        }))
                    }),
            );
        }
        for part in release(r, latest, !highlights.is_empty()) {
            body = body.child(part);
        }
        // (Older versions fold from the foot, beside Got it.)
        let open = r.extras.older;
        let fold = this.clone();
        let n = older.len() as i64;
        let older_fold = (!older.is_empty()).then(|| {
            focusable(div().id("wn-older"))
                .flex()
                .items_center()
                .gap(px(6.))
                .text_size(px(T_M))
                .text_color(c(TEXT_2))
                .cursor_pointer()
                .hover(|st| st.text_color(c(TEXT)))
                .child(icon(if open { "chevronUp" } else { "chevronDown" }, 14., c(MUTED)))
                .child(r.i18n.tv("wn.olderN", &[("n", &n.to_string())]))
                .on_click(move |_, w, cx| {
                    let _ = fold.update(cx, |r, _| r.extras.older = !r.extras.older);
                    w.refresh();
                })
        });
        if !older.is_empty() {
            if open {
                for rel in older {
                    body = body.child(
                        div()
                            .pt(px(8.))
                            .flex()
                            .items_center()
                            .gap(px(8.))
                            .child(div().text_size(px(T_M)).font_weight(FontWeight::SEMIBOLD).child(rel.version.clone()))
                            .child(div().text_size(px(T_S)).text_color(c(MUTED)).child(day(&rel.date))),
                    );
                    for part in release(r, rel, false) {
                        body = body.child(part);
                    }
                }
            }
        }
        let star = this.clone();
        // The head: what this is, its version and day, the × at its end.
        let version = if when.is_empty() { r.i18n.tv("wn.version", &[("v", &latest.version)]) } else { format!("{}, {when}", r.i18n.tv("wn.version", &[("v", &latest.version)])) };
        let head = div().w_full().px(px(22.)).pt(px(20.)).pb(px(14.)).flex().items_center().gap(px(12.))
            .child(div().size(px(40.)).flex_none().rounded(px(R_S)).bg(ca(FACE, 0.14)).flex().items_center().justify_center().child(icon("news", 20., c(FACE))))
            .child(div().min_w_0().flex_1().flex().flex_col().gap(px(2.))
                .child(div().text_size(px(T_GROUP)).line_height(px(24.)).font_weight(FontWeight::SEMIBOLD).text_color(c(TEXT)).child(r.tr("wn.title")))
                .child(div().text_size(px(T_M)).font_weight(FontWeight::NORMAL).text_color(c(TEXT_2)).child(version)))
            .child(dialog_x(r.tr("common.close"), |_, w, cx| w.close_dialog(cx)));
        dialog.close_button(false).p_0().gap_0().title(head)
            .w(px(wide))
            .centered()
            .entrance(DialogEntrance::FadeSlide)
            .child(dialog_body(body))
            .footer(dialog_foot()
                .children(older_fold)
                .child(div().flex_1())
                .child(Button::new("wn-star", r.tr("star.open")).icon("star").quiet().small().on_click(move |_, _, cx| {
                    let _ = star.update(cx, |r, _| r.send(Cmd::OpenGitHub));
                }))
                .child(Button::new("wn-ok", r.tr("wn.ok")).primary().on_click(|_, w, cx| w.close_dialog(cx))))
    });
}
