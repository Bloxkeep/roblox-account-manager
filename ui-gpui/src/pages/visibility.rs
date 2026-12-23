// Visibility on Roblox for the picked accounts: who sees them online and who may join them in a game. These are each
// account's own Roblox privacy settings (Settings › Privacy › Visibility), read and written from here (roblox.rs's
// visibility and set_visibility) with the sign-in the app hands over for each account ("robloxSignIn"). "No one" for
// online is how an account appears offline to everybody. Nothing is kept by Bloxkeep.
use bk_base::cmd::Cmd;
use gpui_kit::component::WindowExt as _;
use gpui_kit::component::dialog::DialogEntrance;
use gpui_kit::{prelude::*, *};
use serde_json::{Value, json};

use crate::{kit::*, roblox, shell::Root, theme::*};
use crate::val::s;

const VALUES: [&str; 3] = ["AllUsers", "Friends", "NoOne"];

#[derive(Default)]
pub struct Data {
    ids: Vec<String>,
    /// What Roblox says each account has now (None while it is read).
    rows: Option<Vec<Value>>,
    /// What Apply will set: None leaves that setting as it is.
    online: Option<&'static str>,
    join: Option<&'static str>,
    /// The same for the settings past those two (roblox::MORE_PRIVACY, in its order): who may chat with the accounts,
    /// party with them and see their inventory, in Roblox's words.
    more: Vec<Option<String>>,
    busy: bool,
    /// What the last Apply did: its words, and whether something failed.
    said: Option<(String, bool)>,
    /// Which opening of the box this is, and whether it is still open: a reply for a box closed or opened again since
    /// does nothing (gpui's close_dialog shuts the newest box, not a given one). And which reading of the settings is
    /// the latest: an older one's answer is dropped.
    seq: u64,
    open: bool,
    asked: u64,
}

/// Why an account couldn't be read or set, in words.
fn why(r: &Root, row: &Value) -> String {
    match s(row, "why") {
        "" => s(row, "error").to_string(),
        w => r.tr(&format!("vis.skip.{w}")),
    }
}

/// Each account's sign-in, handed over by the app one by one ("robloxSignIn"); None for one that has none that
/// works, or that is a Roblox VNG account.
async fn signs(link: crate::link::Link, ids: Vec<String>) -> Vec<(String, Option<String>)> {
    let mut out = Vec::new();
    for id in ids {
        let got = link.typed::<bk_base::reply::RobloxSession>(Cmd::RobloxSignIn { id: Some(id.to_string()) }).await.ok().and_then(Result::ok);
        let cookie = got.filter(|v| v.id.is_some_and(|a| a.to_string() == id)).and_then(|v| v.cookie).filter(|c| !c.is_empty());
        out.push((id, cookie));
    }
    out
}

fn bad_row(id: &str, error: String) -> Value {
    if error.is_empty() { json!({ "id": id, "ok": false, "why": "signin", "error": "" }) } else { json!({ "id": id, "ok": false, "why": "", "error": error }) }
}

fn load(r: &mut Root, window: &mut Window, cx: &mut Context<Root>) {
    let Some(link) = r.link.clone() else { return };
    let ids = r.vis.ids.clone();
    r.vis.asked = r.vis.asked.wrapping_add(1);
    let asked = r.vis.asked;
    // (A shot has no Roblox to ask: made-up settings, the third account without a sign-in.)
    #[cfg(feature = "shot")]
    if std::env::var("BLOXKEEP_SHOT_ASK").is_ok() {
        let more: serde_json::Map<String, Value> = roblox::MORE_PRIVACY.iter().map(|k| (k.to_string(), json!({ "now": "Friends", "options": VALUES }))).collect();
        r.vis.rows = Some(ids.iter().enumerate().map(|(i, id)| if i == 2 { bad_row(id, String::new()) } else { json!({ "id": id, "ok": true, "online": "Friends", "join": if i == 0 { "AllUsers" } else { "Friends" }, "more": more }) }).collect());
        return;
    }
    let all = ids.clone();
    cx.spawn_in(window, async move |this, cx| {
        let signs = signs(link, ids).await;
        let rows = roblox::run(move || {
            signs
                .into_iter()
                .map(|(id, cookie)| match cookie {
                    None => bad_row(&id, String::new()),
                    Some(cookie) => match roblox::visibility(&cookie) {
                        Ok((online, join)) => {
                            // (The other settings: each with the choices Roblox offers this account; none when not read.)
                            let more: serde_json::Map<String, Value> = roblox::privacy_more(&cookie).unwrap_or_default().into_iter().map(|(k, c)| (k, json!({ "now": c.now, "options": c.options }))).collect();
                            json!({ "id": id, "ok": true, "online": online.map(|c| c.now).unwrap_or_default(), "join": join.map(|c| c.now).unwrap_or_default(), "more": more })
                        }
                        Err(e) => bad_row(&id, e),
                    },
                })
                .collect::<Vec<Value>>()
        })
        .await;
        let _ = this.update_in(cx, |r, window, cx| {
            // (A later reading, or the box opened again for other accounts, has the say.)
            if r.vis.asked != asked {
                return;
            }
            // (The reading itself failed: each account says so, not an empty list.)
            let rows = rows.unwrap_or_else(|_| all.iter().map(|id| bad_row(id, r.tr("ps.failed"))).collect());
            r.vis.rows = Some(rows);
            window.refresh();
            cx.notify();
        });
    })
    .detach();
}

fn apply(r: &mut Root, window: &mut Window, cx: &mut Context<Root>) {
    if r.vis.busy || idle(&r.vis) {
        return;
    }
    let Some(link) = r.link.clone() else { return };
    r.vis.busy = true;
    r.vis.said = None;
    window.refresh();
    let (ids, online, join) = (r.vis.ids.clone(), r.vis.online, r.vis.join);
    let more: Vec<(String, String)> = roblox::MORE_PRIVACY.iter().zip(r.vis.more.iter()).filter_map(|(k, v)| v.clone().map(|v| (k.to_string(), v))).collect();
    let seq = r.vis.seq;
    cx.spawn_in(window, async move |this, cx| {
        let signs = signs(link, ids).await;
        // One account after another, a short pause between them, so Roblox doesn't rate-limit a dozen.
        let failed = roblox::run(move || {
            let mut failed: Vec<Value> = Vec::new();
            let mut done = 0i64;
            for (id, cookie) in signs {
                let Some(cookie) = cookie else {
                    failed.push(bad_row(&id, String::new()));
                    continue;
                };
                if done > 0 {
                    std::thread::sleep(std::time::Duration::from_millis(400));
                }
                let vis = if online.is_some() || join.is_some() { roblox::set_visibility(&cookie, online, join) } else { Ok(()) };
                let rest = if more.is_empty() { Ok(()) } else { roblox::set_privacies(&cookie, &more) };
                match vis.and(rest) {
                    Ok(()) => done += 1,
                    Err(e) => failed.push(bad_row(&id, e)),
                }
            }
            (done, failed)
        })
        .await;
        let _ = this.update_in(cx, |r, window, cx| {
            // The box was opened again since: this reply is the old box's, and that box is gone.
            if r.vis.seq != seq {
                return;
            }
            r.vis.busy = false;
            // The box was closed meanwhile: nothing is closed (what was set stays set).
            if !r.vis.open {
                return;
            }
            if let Ok((done, failed)) = failed {
                let mut text = r.i18n.tv("vis.done", &[("n", &done.to_string())]);
                if failed.is_empty() {
                    window.close_dialog(cx);
                    r.vis.open = false;
                    r.toast = Some((text, "ok".into()));
                } else {
                    let names: Vec<String> = failed.iter().map(|f| format!("{} ({})", crate::pages::accounts::label_by_id(r, s(f, "id")).unwrap_or_default(), why(r, f))).collect();
                    text = format!("{text} {}", r.i18n.tv("vis.failed", &[("n", &failed.len().to_string()), ("names", &names.join(", "))]));
                    r.vis.said = Some((text, true));
                    // (What the ones that went through have now.)
                    r.vis.rows = None;
                    load(r, window, cx);
                }
            } else {
                r.vis.said = Some((r.tr("ps.failed"), true));
            }
            window.refresh();
            cx.notify();
        });
    })
    .detach();
}

/// Nothing picked to change.
fn idle(d: &Data) -> bool {
    d.online.is_none() && d.join.is_none() && d.more.iter().all(Option::is_none)
}

/// The marks of roblox::MORE_PRIVACY's settings, in its order.
const MORE_ICONS: [(&str, u32); 4] = [("message", ONLINE), ("users", FACE), ("userPlus", FACE), ("backpack", WARN)];

/// One of a setting's choices. Keep, chosen, is told quietly: yellow is for what Apply will change.
fn choice(id: impl Into<ElementId>, on: bool, keep: bool) -> Hot {
    let quiet = on && keep;
    flow_pill(id, on && !quiet, true).when(quiet, |d| d.tones(ca(TEXT, 0.13), ca(TEXT, 0.13)).text_color(c(TEXT)))
}

/// A setting: its mark, its name, what the accounts have now, and its choices.
fn one((mark, tone): (&str, u32), title: String, now: Option<String>, choices: Div) -> Div {
    div().py(px(12.)).flex().gap(px(12.)).child(super::release_notes::tile(mark, tone, 34.)).child(
        div()
            .flex_1()
            .min_w_0()
            .flex()
            .flex_col()
            .child(div().text_size(px(T_M)).line_height(px(18.)).font_weight(FontWeight::SEMIBOLD).text_color(c(TEXT)).child(title))
            .children(now.map(|t| div().text_size(px(T_S)).line_height(px(16.)).text_color(c(MUTED)).child(t)))
            .child(choices.mt(px(8.))),
    )
}

/// Opens the box for these accounts.
pub fn open(r: &mut Root, ids: Vec<String>, window: &mut Window, cx: &mut Context<Root>) {
    if ids.is_empty() {
        r.toast = Some((r.tr("t.selectFirst"), "warn".into()));
        cx.notify();
        return;
    }
    // (The counts go on from the last box's, so its replies can't pass for this one's.)
    let seq = r.vis.seq.wrapping_add(1);
    r.vis = Data { ids, seq, open: true, asked: r.vis.asked, ..Default::default() };
    r.help_open = true;
    load(r, window, cx);
    let this = cx.weak_entity();
    window.open_dialog(cx, move |dialog, _, cx| {
        let Some(root) = this.upgrade() else { return dialog };
        let r = root.read(cx);
        let d = &r.vis;
        let n = d.ids.len();
        let note = if n == 1 { r.i18n.tv("vis.note1", &[("name", &crate::pages::accounts::label_by_id(r, &d.ids[0]).unwrap_or_default())]) } else { r.i18n.tv("vis.noteN", &[("n", &n.to_string())]) };
        let mut body = div().flex().flex_col().gap(px(12.)).child(div().text_size(px(T_M)).line_height(px(20.)).text_color(c(TEXT_2)).child(note));

        // What the accounts have now, said under each setting: one value when they agree.
        let read: Vec<&Value> = d.rows.iter().flatten().filter(|row| row.get("ok").and_then(Value::as_bool) == Some(true)).collect();
        let now = |key: &str| -> Option<String> {
            let mut seen: Vec<&str> = read.iter().map(|row| s(row, key)).filter(|v| !v.is_empty()).collect();
            seen.sort_unstable();
            seen.dedup();
            match seen.as_slice() {
                [] => None,
                [one] => Some(r.i18n.tv("vis.now", &[("v", &crate::pages::rsettings::vis_word(r, one))])),
                _ => Some(r.tr("vis.mixed")),
            }
        };
        let setting = |key: &'static str, title: String, picked: Option<&'static str>, set: fn(&mut Data, Option<&'static str>)| {
            let mut row = div().relative().flex().flex_wrap().gap(px(6.)).child(flow_from(key));
            let choices = std::iter::once((None, r.tr("vis.keep"))).chain(VALUES.iter().map(|v| (Some(*v), r.tr(&format!("vis.{v}")))));
            for (i, (value, label)) in choices.enumerate() {
                let this = this.clone();
                row = row.child(choice((key, i), picked == value, value.is_none()).child(label).on_click(move |_, w, cx| {
                    let _ = this.update(cx, |r, _| {
                        set(&mut r.vis, value);
                        r.vis.said = None;
                    });
                    w.refresh();
                }));
            }
            let online = key == "vis-online";
            one(if online { ("eye", OK) } else { ("userGo", ONLINE) }, title, now(if online { "online" } else { "join" }), row.child(flow_to()))
        };
        let card = || div().rounded(px(R_L)).bg(super::release_notes::on_dialog()).px(px(14.)).flex().flex_col();
        let line = || div().h(px(1.)).bg(c(LINE));
        body = body.child(
            card()
                .child(setting("vis-online", r.tr("vis.online"), d.online, |d, v| d.online = v))
                .child(line())
                .child(setting("vis-join", r.tr("vis.join"), d.join, |d, v| d.join = v))
                .child(div().pb(px(12.)).text_size(px(T_S)).line_height(px(17.)).text_color(c(MUTED)).child(r.tr("vis.offlineHint"))),
        );
        let mut more: Vec<Div> = Vec::new();
        // Who may chat, party and see the inventory: the choices the accounts read offer (in Roblox's order), each with
        // Keep, and what they have now.
        for (i, key) in roblox::MORE_PRIVACY.iter().enumerate() {
            let mut options: Vec<String> = Vec::new();
            let mut seen: Vec<String> = Vec::new();
            for row in &read {
                let Some(m) = row.pointer(&format!("/more/{key}")) else { continue };
                for o in m.get("options").and_then(Value::as_array).into_iter().flatten().filter_map(Value::as_str) {
                    if !options.iter().any(|x| x == o) {
                        options.push(o.to_string());
                    }
                }
                let now = s(m, "now");
                if !now.is_empty() && !seen.iter().any(|x| x == now) {
                    seen.push(now.to_string());
                }
            }
            if options.is_empty() {
                continue;
            }
            let now = match seen.as_slice() {
                [] => None,
                [one] => Some(r.i18n.tv("vis.now", &[("v", &crate::pages::rsettings::vis_word(r, one))])),
                _ => Some(r.tr("vis.mixed")),
            };
            let picked = d.more.get(i).cloned().flatten();
            let mut row = div().relative().flex().flex_wrap().gap(px(6.)).child(flow_from(("vis-more-row", i)));
            let choices = std::iter::once((None, r.tr("vis.keep"))).chain(options.iter().map(|v| (Some(v.clone()), crate::pages::rsettings::vis_word(r, v))));
            for (j, (value, label)) in choices.enumerate() {
                let this = this.clone();
                let on = picked == value;
                row = row.child(choice(("vis-more", (i * 100 + j) as u64), on, value.is_none()).child(label).on_click(move |_, w, cx| {
                    let value = value.clone();
                    let _ = this.update(cx, |r, _| {
                        if r.vis.more.len() < roblox::MORE_PRIVACY.len() {
                            r.vis.more.resize(roblox::MORE_PRIVACY.len(), None);
                        }
                        r.vis.more[i] = value;
                        r.vis.said = None;
                    });
                    w.refresh();
                }));
            }
            more.push(one(MORE_ICONS.get(i).copied().unwrap_or(("shield", ONLINE)), r.tr(&format!("rs.p.{key}")), now, row.child(flow_to())));
        }
        if !more.is_empty() {
            let mut rest = card();
            for (i, el) in more.into_iter().enumerate() {
                rest = rest.when(i > 0, |d| d.child(line())).child(el);
            }
            body = body.child(rest);
        }

        if d.rows.is_none() {
            body = body.child(div().flex().items_center().gap(px(8.)).text_size(px(T_S)).text_color(c(MUTED)).child(spinner(13., c(MUTED))).child(r.tr("vis.reading")));
        }
        // The accounts Roblox couldn't be asked for.
        let skipped: Vec<String> = d.rows.iter().flatten().filter(|row| row.get("ok").and_then(Value::as_bool) != Some(true)).map(|row| format!("{} ({})", crate::pages::accounts::label_by_id(r, s(row, "id")).unwrap_or_default(), why(r, row))).collect();
        if !skipped.is_empty() && d.said.is_none() {
            body = body.child(div().flex().gap(px(8.)).text_size(px(T_S)).line_height(px(17.)).text_color(c(WARN)).child(div().mt(px(1.)).flex_none().child(icon("alert", 13., c(WARN)))).child(div().min_w_0().flex_1().child(skipped.join(", "))));
        }
        if let Some((text, bad)) = d.said.clone() {
            body = body.child(if bad { form_error(text) } else { div().text_size(px(T_M)).line_height(px(19.)).text_color(c(OK)).child(text) });
        }

        let go = this.clone();
        let (cancel, closed, shut) = (this.clone(), this.clone(), this.clone());
        let idle = idle(d);
        let foot = dialog_foot()
            .child(Button::new("vis-cancel", r.tr("common.cancel")).on_click(move |_, w, cx| {
                let _ = cancel.update(cx, |r, _| {
                    if r.vis.seq == seq {
                        r.vis.open = false;
                    }
                });
                w.close_dialog(cx);
            }))
            .child(Button::new("vis-apply", r.tr("vis.apply")).icon("check").primary().disabled(idle || d.busy).on_click(move |_, w, cx| {
                let _ = go.update(cx, |r, cx| apply(r, w, cx));
            }));
        framed(dialog, r.tr("vis.title"), r.tr("common.close"), move |_, w, cx| {
            let _ = shut.update(cx, |r, _| {
                if r.vis.seq == seq {
                    r.vis.open = false;
                }
            });
            w.close_dialog(cx);
        })
        .w(px(DIALOG_W))
        .centered()
        .entrance(DialogEntrance::FadeSlide)
            // (Esc or a click beside it.)
            .on_close(move |_, _, cx| {
                let _ = closed.update(cx, |r, _| {
                    if r.vis.seq == seq {
                        r.vis.open = false;
                    }
                });
            })
        .child(dialog_body(body))
        .footer(foot)
    });
}
