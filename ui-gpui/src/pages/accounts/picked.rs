// ───────────────────────── what the picked accounts can do ─────────────────────────
use super::*;
/// Launch order (app.js's launchOrderModal): every account, moved up or down into the order Play opens them in; Done
/// hands the order to the app ("setLaunchOrder"). The web page's list could also be dragged.
pub fn open_order(r: &mut Root, window: &mut Window, cx: &mut Context<Root>) {
    use gpui_kit::component::WindowExt as _;
    use gpui_kit::component::dialog::DialogEntrance;
    let order: Vec<String> = r.state.settings.as_ref().map(|x| x.launch_order.iter().map(|g| g.to_string()).collect()).unwrap_or_default();
    let mut ids: Vec<String> = r.accounts().iter().map(id_of).collect();
    if ids.is_empty() {
        r.toast = Some((r.tr("rc.noAccounts"), "info".into()));
        cx.notify();
        return;
    }
    // (Accounts the order doesn't name yet go last, as they are.)
    ids.sort_by_key(|id| order.iter().position(|o| o == id).unwrap_or(usize::MAX));
    r.order_edit = ids;
    let this = cx.weak_entity();
    window.open_dialog(cx, move |dialog, _, cx| {
        let Some(root) = this.upgrade() else { return dialog };
        // Names and pictures first: a picture's load needs the app, which the read of Root holds.
        let (people, tips, words): (Vec<Option<AccountDto>>, [SharedString; 4], [SharedString; 4]) = {
            let r = root.read(cx);
            let people = r
                .order_edit
                .iter()
                .map(|id| r.accounts().iter().find(|a| a.id.as_str() == id).cloned())
                .collect();
            (
                people,
                [r.tr("lo.up").into(), r.tr("lo.down").into(), r.tr("common.cancel").into(), r.tr("common.done").into()],
                [r.tr("lo.title").into(), r.tr("lo.text").into(), r.tr("common.close").into(), SharedString::default()],
            )
        };
        let count = people.len();
        let mut rows = div().flex().flex_col();
        for (i, a) in people.iter().enumerate() {
            let step = |to: usize, key: &'static str, icon_name: &'static str, off: bool| {
                let this = this.clone();
                IconButton::new((key, i), icon_name).size(H_S).disabled(off).tip(if to < i { tips[0].clone() } else { tips[1].clone() }).on_click(move |_, w, cx| {
                    let _ = this.update(cx, |r, _| {
                        if i < r.order_edit.len() && to < r.order_edit.len() {
                            r.order_edit.swap(i, to);
                        }
                    });
                    w.refresh();
                })
            };
            // (The face the list has: its picture or first letter, with its state.)
            let name = a.as_ref().map(label).unwrap_or_default();
            let face = a.as_ref().map(|a| avatar(a, 32., RAISED, cx));
            rows = rows.child(
                div()
                    .h(px(46.))
                    .px(px(10.))
                    .when(i > 0, |d| d.border_t_1().border_color(c(LINE)))
                    .flex()
                    .items_center()
                    .gap(px(10.))
                    .child(crate::kit::grip())
                    .children(face)
                    .child(div().min_w_0().flex_1().truncate().text_size(px(T_M)).font_weight(FontWeight::MEDIUM).child(name))
                    .child(step(i.saturating_sub(1), "lo-up", "chevronUp", i == 0))
                    .child(step((i + 1).min(count - 1), "lo-down", "chevronDown", i + 1 >= count)),
            );
        }
        let done = this.clone();
        let list = crate::kit::scroll_list("lo-list", &crate::scrolled::handle("lo-list"), 420., rows);
        crate::kit::framed(dialog, words[0].clone(), words[2].clone(), |_, w, cx| w.close_dialog(cx))
            .w(px(crate::kit::DIALOG_W))
            .centered()
            .overlay_closable(false)
            .entrance(DialogEntrance::FadeSlide)
            .child(crate::kit::dialog_body(div().flex().flex_col().gap(px(12.)).child(div().text_size(px(T_M)).line_height(px(20.)).text_color(c(TEXT_2)).child(words[1].clone())).child(list)))
            .footer(
                crate::kit::dialog_foot()
                    .child(Button::new("lo-cancel", tips[2].clone()).on_click(|_, w, cx| w.close_dialog(cx)))
                    .child(Button::new("lo-done", tips[3].clone()).primary().on_click(move |_, w, cx| {
                        w.close_dialog(cx);
                        let _ = done.update(cx, |r, cx| {
                            let ids = r.order_edit.clone();
                            r.ask_typed::<()>(Cmd::SetLaunchOrder { ids: ids.iter().map(|x| x.to_string()).collect() }, cx, |_, _| {});
                        });
                    })),
            )
    });
}

/// Every Roblox window laid out on the main screen, as Settings › Launching says, and how many were (app.js's arrange).
pub fn arrange(r: &mut Root, cx: &mut Context<Root>) {
    let monitor = Some(&r.state.monitors).and_then(|l| l.iter().find(|m| m.primary)).map_or(0, |m| m.index as i64);
    r.ask_typed::<i64>(Cmd::ArrangeWindows { monitor: monitor as i64 }, cx, |r, v| {
        let n = v;
        r.toast = Some(if n > 0 { (r.i18n.tn("t.arranged", n, &[("n", &n.to_string())]), "ok".into()) } else { (r.tr("t.noWindows"), "info".into()) });
    });
}

/// Close these accounts' windows (or end them, forced), and say how many (app.js's closeIds).
pub(super) fn close(r: &mut Root, ids: Vec<String>, force: bool, cx: &mut Context<Root>) {
    r.ask_typed::<i64>(Cmd::CloseAccounts { force, ids: ids.iter().map(|x| x.to_string()).collect() }, cx, move |r, v| {
        let n = v;
        r.toast = Some(if n > 0 { (r.i18n.tn(if force { "t.killing" } else { "t.closing" }, n, &[("n", &n.to_string())]), "ok".into()) } else { (r.tr("t.noneRunning"), "info".into()) });
    });
}

/// Copies one thing of an account's (the app puts it on the clipboard) and says what; a 2FA code says how long it
/// still works (app.js's copy).
pub fn copy(r: &mut Root, id: String, field: &'static str, cx: &mut Context<Root>) {
    r.ask_typed::<bk_base::reply::CopyResult>(Cmd::Copy { field: field.to_string(), id: id.to_string() }, cx, move |r, v| {
        let result = v;
        let text = if field == "totp" {
            r.i18n.tv("t.copiedCode", &[("s", &result.seconds.unwrap_or(0).to_string())])
        } else if result.secret {
            r.tr("t.copiedSecret")
        } else {
            r.tr(match field {
                "username" => "t.copiedUser",
                "pid" => "t.copiedPid",
                _ => "t.copied",
            })
        };
        r.toast = Some((text, "ok".into()));
    });
}

/// Asks Roblox whether these accounts are still signed in, and says how many are, how many need signing in again, how
/// many couldn't be asked; the ones Roblox holds back (a warning to accept) are said apart (app.js's checkAccounts).
pub(super) fn check_accounts(r: &mut Root, ids: Vec<String>, cx: &mut Context<Root>) {
    r.ask_typed::<bk_base::reply::AccountsChecked>(Cmd::CheckAccounts { ids: ids.iter().map(|x| x.to_string()).collect() }, cx, |r, v| {
        let (ok, bad, failed, refused) = (v.ok, v.bad, v.failed, v.refused);
        let mut text = r.i18n.tn(if failed > 0 { "t.checkedFail" } else { "t.checked" }, bad, &[("ok", &ok.to_string()), ("bad", &bad.to_string()), ("f", &failed.to_string())]);
        if refused > 0 {
            let key = if v.moderated == refused { "t.checkedModerated" } else { "t.checkedRefused" };
            text = format!("{text} {}", r.i18n.tn(key, refused, &[("n", &refused.to_string())]));
        }
        r.toast = Some((text, if bad > 0 || refused > 0 { "warn" } else { "ok" }.into()));
    });
}

/// More for the picked accounts, as the web page's account menu: check their sign-ins, main account, hide or show
/// their windows, another server, roblox.com and Copy for one account, force close, and Delete (after a question).
pub(super) fn more(root: &Root, picked: &[AccountDto], cx: &mut Context<Root>) -> Div {
    let open = root.acc_menu;
    let ids: Vec<String> = picked.iter().filter(|a| !foreign(a)).map(id_of).collect();
    let local: Vec<String> = picked.iter().filter(|a| !foreign(a) && is_local(a)).map(id_of).collect();
    let one = (ids.len() == 1).then(|| picked.iter().find(|a| !foreign(a)).cloned()).flatten();
    let all_main = !ids.is_empty() && picked.iter().filter(|a| !foreign(a)).all(|a| a.is_main);
    let any_hidden = picked.iter().any(hidden);
    let any_shown = picked.iter().any(|a| !foreign(a) && is_local(a) && !hidden(a));
    let row = |key: &'static str, icon_name: &'static str, label: String, danger: bool| {
        menu_row(key)
            .gap(px(10.))
            .text_color(c(if danger { BAD } else { TEXT }))
            .child(icon(icon_name, 14., c(if danger { BAD } else { TEXT_2 })))
            .child(div().flex_1().min_w_0().truncate().child(label))
    };
    let line = || div().h(px(1.)).my(px(4.)).mx(px(6.)).bg(c(LINE));
    let mut menu = div()
        .id("acc-more-menu")
        .occlude()
        .w(px(250.))
        .p(px(4.))
        .rounded(px(R_L))
        .border_1()
        .border_color(ca(WHITE, 0.))
        .flex()
        .flex_col()
        .on_mouse_down_out(cx.listener(|r, _, _, cx| {
            if r.acc_menu {
                r.acc_menu = false;
                // (A press on the ⋮ button itself closed it here first; its click then opened it again.)
                r.acc_drop_closed = Some(("acc-more", std::time::Instant::now()));
                cx.notify();
            }
        }));
    {
        let ids = ids.clone();
        menu = menu.child(row("am-check", "refresh", root.tr("m.check"), false).on_click(cx.listener(move |r, _, _, cx| {
            r.acc_menu = false;
            check_accounts(r, ids.clone(), cx);
            cx.notify();
        })));
    }
    // Who sees them online and who may join them: their own Roblox privacy settings.
    {
        let ids = ids.clone();
        menu = menu.child(row("am-vis", "eye", root.tr("vis.menu"), false).on_click(cx.listener(move |r, _, window, cx| {
            r.acc_menu = false;
            crate::pages::visibility::open(r, ids.clone(), window, cx);
        })));
    }
    {
        let ids = ids.clone();
        menu = menu.child(
            row("am-main", if all_main { "starFill" } else { "star" }, root.tr("m.main"), false)
                .when(all_main, |d| d.child(icon("check", 14., c(TEXT))))
                .on_click(cx.listener(move |r, _, _, cx| {
                    r.acc_menu = false;
                    r.send(Cmd::SetMain { on: !all_main, ids: ids.iter().map(|x| x.to_string()).collect() });
                    cx.notify();
                })),
        );
    }
    {
        // Roblox's own app for these accounts, without a game.
        let ids = ids.clone();
        menu = menu.child(row("am-app", "monitor", root.tr("dock.openAppTip"), false).on_click(cx.listener(move |r, _, _, cx| {
            r.acc_menu = false;
            r.launch(Cmd::Launch { ids: ids.iter().map(|x| x.to_string()).collect(), app_only: true, force: false, place_input: "".into(), job_id: "".into() }, false, cx);
            cx.notify();
        })));
    }
    // Every Roblox window of this PC hidden (their games run on) or shown again, whichever can apply; and all of
    // them laid out on the main screen as Settings › Launching says.
    {
        let all = root.accounts();
        let can_hide = all.iter().any(|a| is_local(a) && !hidden(a));
        let can_show = all.iter().any(hidden);
        menu = menu.child(line());
        if can_hide {
            menu = menu.child(row("am-hide-all", "eyeOff", root.tr("m.hideAll"), false).on_click(cx.listener(|r, _, _, cx| {
                r.acc_menu = false;
                r.send(Cmd::HideWindows { ids: Vec::new() });
                cx.notify();
            })));
        }
        if can_show {
            menu = menu.child(row("am-show-all", "eye", root.tr("m.showAll"), false).on_click(cx.listener(|r, _, _, cx| {
                r.acc_menu = false;
                r.send(Cmd::ShowWindows { ids: Vec::new() });
                cx.notify();
            })));
        }
        let monitor = Some(&root.state.monitors).and_then(|l| l.iter().find(|m| m.primary)).map_or(0, |m| m.index as i64);
        menu = menu.child(row("am-arrange", "grid", root.tr("m.arrange"), false).on_click(cx.listener(move |r, _, _, cx| {
            r.acc_menu = false;
            r.ask_typed::<i64>(Cmd::ArrangeWindows { monitor: monitor as i64 }, cx, |r, v| {
                let n = v;
                r.toast = Some(if n > 0 { (r.i18n.tn("t.arranged", n, &[("n", &n.to_string())]), "ok".into()) } else { (r.tr("t.noWindows"), "info".into()) });
            });
            cx.notify();
        })));
    }
    if !local.is_empty() {
        let (ids, ids2, ids3) = (local.clone(), local.clone(), local.clone());
        menu = menu
            .child(line())
            // (Some hidden and some not: each way has its own line.)
            .when(any_shown, |d| {
                d.child(row("am-hide", "eyeOff", root.tr("m.hideWindow"), false).on_click(cx.listener(move |r, _, _, cx| {
                    r.acc_menu = false;
                    r.send(Cmd::HideWindows { ids: ids.clone() });
                    cx.notify();
                })))
            })
            .when(any_hidden, |d| {
                d.child(row("am-show", "eye", root.tr("m.showWindow"), false).on_click(cx.listener(move |r, _, _, cx| {
                    r.acc_menu = false;
                    r.send(Cmd::ShowWindows { ids: ids3.clone() });
                    cx.notify();
                })))
            })
            .child(row("am-switch", "shuffle", root.tr("m.switchServer"), false).on_click(cx.listener(move |r, _, _, cx| {
                r.acc_menu = false;
                r.ask_typed::<()>(Cmd::SwitchServer { ids: ids2.iter().map(|x| x.to_string()).collect() }, cx, |_, _| {});
                cx.notify();
            })));
    }
    if let Some(a) = one {
        let id = id_of(&a);
        let vng = a.realm.as_str() == "vng";
        let (has_pw, has_code) = (a.has_password, a.has_authenticator);
        menu = menu.child(line());
        {
            let id = id.clone();
            menu = menu.child(row("am-edit", "edit", root.tr("m.edit"), false).on_click(cx.listener(move |r, _, window, cx| {
                r.acc_menu = false;
                crate::pages::account_form::open(r, Some(id.clone()), window, cx);
                cx.notify();
            })));
        }
        if !vng {
            let id = id.clone();
            // roblox.com signed in as this account, in a window of Bloxkeep's own.
            menu = menu.child(row("am-web", "globe", root.tr("m.website"), false).on_click(cx.listener(move |r, _, _, cx| {
                r.acc_menu = false;
                r.send(Cmd::OpenWebsite { page: String::new(), place_id: 0, id: id.to_string() });
                cx.notify();
            })));
        }
        for (key, label, field, has, none) in [("am-copy-user", "m.copyUser", "username", true, ""), ("am-copy-pw", "m.copyPw", "password", has_pw, "m.noPw"), ("am-copy-code", "m.copyCode", "totp", has_code, "m.noCode")] {
            let id = id.clone();
            menu = menu.child(row(key, "copy", root.tr(label), false).on_click(cx.listener(move |r, _, _, cx| {
                r.acc_menu = false;
                // Nothing saved to copy: picking it says why (a sign-in never keeps the password).
                if has {
                    copy(r, id.clone(), field, cx);
                } else {
                    r.toast = Some((r.tr(none), "info".into()));
                }
                cx.notify();
            })));
        }
    }
    menu = menu.child(line());
    if !local.is_empty() {
        let ids = local.clone();
        menu = menu.child(row("am-kill", "x", root.tr("m.kill"), true).on_click(cx.listener(move |r, _, _, cx| {
            r.acc_menu = false;
            close(r, ids.clone(), true, cx);
            cx.notify();
        })));
    }
    {
        let n = ids.len() as i64;
        let names: Vec<String> = picked.iter().filter(|a| !foreign(a)).map(label).collect();
        let label = if n > 1 { root.i18n.tv("m.deleteN", &[("n", &n.to_string())]) } else { root.tr("m.delete") };
        menu = menu.child(row("am-delete", "trash", label, true).on_click(cx.listener(move |r, _, window, cx| {
            r.acc_menu = false;
            ask_delete(r, ids.clone(), names.clone(), window, cx);
            cx.notify();
        })));
    }
    div()
        .relative()
        .flex_none()
        .child(IconButton::new("bar-more", "more").size(H_L).selected(open).tip(root.tr("acc.moreTip")).on_click(cx.listener(|r, _, _, cx| {
            let just = r.acc_drop_closed.is_some_and(|(k, at)| k == "acc-more" && at.elapsed().as_millis() < 300);
            r.acc_drop_closed = None;
            r.acc_menu = !just && !r.acc_menu;
            cx.notify();
        })))
        .child(popup(PopAt::AboveRight(H_L + 6.), "acc-more-pop", open, menu))
}

