// ───────────────────────── prices ─────────────────────────
use super::*;

pub(super) fn prices(root: &Root, id: &str, width: f32, cx: &mut Context<Root>) -> impl IntoElement {
    let Some(info) = root.games.prices.get(id).filter(|v| !v.is_null()) else {
        let key = if root.games.prices.contains_key(id) { "wiki.offline" } else { "news.connecting" };
        return div().pt(px(8.)).text_size(px(T_M)).text_color(c(MUTED)).child(root.tr(key));
    };
    let items: &[Value] = info.get("items").and_then(Value::as_array).map(Vec::as_slice).unwrap_or(&[]);
    let mut kinds: Vec<String> = Vec::new();
    for it in items {
        let k = s(it, "category").to_string();
        if !k.is_empty() && !kinds.contains(&k) {
            kinds.push(k);
        }
    }
    let kind = root.games.kind.clone().filter(|k| kinds.contains(k));
    // The search: every word typed, in the item's name, rarity or kind, accents aside (PriceList.tsx); dearest first.
    let query = root.price_search.read(cx).value().trim().to_string();
    // (Worked out again only when the list, the words or the kind change, not on every frame.)
    let key = {
        use std::hash::{Hash, Hasher};
        let mut h = std::collections::hash_map::DefaultHasher::new();
        sig_of(info, &mut h);
        (id, &query, &kind).hash(&mut h);
        h.finish()
    };
    let order = match root.games.price_cache.borrow().as_ref() {
        Some((k, o)) if *k == key => Some(o.clone()),
        _ => None,
    };
    let order = order.unwrap_or_else(|| {
        let q = folded(&query);
        let mut o: Vec<usize> = (0..items.len())
            .filter(|i| kind.as_deref().is_none_or(|k| s(&items[*i], "category") == k))
            .filter(|i| {
                let it = &items[*i];
                let hay = folded(&format!("{} {} {}", s(it, "name"), s(it, "rarity"), s(it, "category")));
                q.split_whitespace().all(|w| hay.contains(w))
            })
            .collect();
        let val = |i: usize| items[i].get("value").and_then(Value::as_f64).unwrap_or(0.);
        o.sort_by(|a, b| val(*b).total_cmp(&val(*a)));
        let o = std::rc::Rc::new(o);
        *root.games.price_cache.borrow_mut() = Some((key, o.clone()));
        o
    });
    // A long list is drawn a page at a time.
    let page = crate::pages::page_in(match root.games.price_cap.get() {
        (k, n) if k == key => n,
        _ => 0,
    }, order.len(), PRICE_ROWS, false);
    let have = order.len();
    let shown: Vec<&Value> = order.iter().skip(page * PRICE_ROWS).take(PRICE_ROWS).map(|i| &items[*i]).collect();
    let site_url = info.pointer("/source/url").and_then(Value::as_str).filter(|u| u.starts_with("http")).map(str::to_string);
    let narrow = width < 760.;
    let site = info.pointer("/source/name").and_then(Value::as_str).unwrap_or_default().to_string();
    let when = info.get("at").and_then(Value::as_f64).map(|t| crate::time::ago(crate::time::now_secs() - (t / 1000.) as i64, &root.i18n)).unwrap_or_default();
    let vi = root.i18n.vietnamese;
    let money = |v: Option<f64>| match v {
        Some(v) if v > 0. => big(root, v),
        _ => "–".to_string(),
    };

    // The kinds as the Accounts page's filters: no track, the one shown a yellow block, each with its count.
    let count = |k: Option<&str>| items.iter().filter(|it| k.is_none_or(|k| s(it, "category") == k)).count();
    let pick = |key: Option<String>, label: String, on: bool, n: usize, cx: &mut Context<Root>| {
        chip(SharedString::from(format!("pk-{}", key.clone().unwrap_or_default())), on).h(px(TOOL_H)).px(px(12.)).child(label).child(chip_count(n, on)).on_click(cx.listener(move |r, _, _, cx| {
            r.games.kind = key.clone();
            cx.notify();
        }))
    };
    let mut chips = div().relative().flex().flex_wrap().items_center().gap(px(4.)).child(flow_from("price-kinds")).child(pick(None, root.tr("news.all"), kind.is_none(), count(None), cx));
    for k in &kinds {
        chips = chips.child(pick(Some(k.clone()), k.clone(), kind.as_deref() == Some(k), count(Some(k)), cx));
    }
    let chips = chips.child(flow_to());

    // The items as cards on the page's grid, dearest first: the picture on its own colour, the name and kind, the value
    // large, then the permanent price, the demand and how it moves. (A table put the value 1300 px from its name on a
    // wide window, or left the right half empty.)
    let (_, card_w) = grid_fit(width, 280., GRID_GAP);
    let cards: Vec<AnyElement> = shown
        .iter()
        .enumerate()
        .map(|(i, it)| {
            let url = Some(s(it, "img")).filter(|u| u.starts_with("http"));
            let pic = url.and_then(|u| images::pic_sq(u, 52., cx));
            let tone = url.and_then(|u| images::tone(u, cx));
            // (Its kind and rarity, the rarity alone when it only repeats the kind: "Limiteds · Limited" said it twice,
            // review 3b.5.)
            let (kind, rarity) = (s(it, "category"), s(it, "rarity"));
            let same = !rarity.is_empty() && kind.to_lowercase().starts_with(&rarity.to_lowercase());
            let sub = if same { rarity.to_string() } else { [kind, rarity].into_iter().filter(|x| !x.is_empty()).collect::<Vec<_>>().join(", ") };
            let trend = s(it, "trend");
            let trend_col = match trend {
                "Stable" => Some(OK),
                "Unstable" | "Fluctuating" => Some(WARN),
                "Overpaid" => Some(ONLINE),
                "Underpaid" => Some(MUTED),
                _ => None,
            };
            let trend_word = if trend.is_empty() { String::new() } else { root.tr(&format!("prices.trend.{trend}")) };
            let demand = it.get("demand").and_then(Value::as_f64);
            let perm = it.get("perm").and_then(Value::as_f64).filter(|v| *v > 0.);
            let name = div().id(("pk-item", i)).text_size(px(T_L)).font_weight(FontWeight::SEMIBOLD).truncate().child(s(it, "name").to_string());
            let name = div().flex().child(match Some(s(it, "url").to_string()).filter(|u| u.starts_with("http")) {
                Some(url) => focusable(name).cursor_pointer().hover(|st| st.underline()).on_click(cx.listener(move |r, _, _, _| r.send(Cmd::WikiOpen { url: url.to_string() }))).min_w_0().into_any_element(),
                None => name.into_any_element(),
            });
            let mut figures: Vec<(String, Option<Hsla>)> = Vec::new();
            if let Some(p) = perm {
                figures.push((format!("{} {}", root.tr("prices.perm"), big(root, p)), None));
            }
            if let Some(d) = demand {
                figures.push((format!("{} {d:.0}/10", root.tr("prices.demand")), None));
            }
            block()
                    .w(px(card_w))
                    .p(px(14.))
                    .flex()
                    .flex_col()
                    .gap(px(12.))
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap(px(12.))
                            .child(
                                div()
                                    .size(px(52.))
                                    .flex_none()
                                    .rounded(px(R_M))
                                    .overflow_hidden()
                                    .bg(match tone {
                                        Some(t) => mix(c(t), c(PANEL), 0.6),
                                        None => ca(WHITE, 0.05),
                                    })
                                    .flex()
                                    .items_center()
                                    .justify_center()
                                    .map(|d| match pic {
                                        Some(p) => d.child(img(p).size_full().object_fit(ObjectFit::Contain)),
                                        None => d.child(icon("tag", 18., c(MUTED))),
                                    }),
                            )
                            .child(div().flex_1().min_w_0().flex().flex_col().gap(px(2.)).child(name).child(div().text_size(px(T_S)).text_color(c(MUTED)).truncate().child(sub))),
                    )
                    .child(
                        div()
                            .flex()
                            .items_end()
                            .gap(px(10.))
                            .child(
                                div()
                                    .flex_1()
                                    .min_w_0()
                                    .flex()
                                    .flex_col()
                                    .gap(px(2.))
                                    .child(div().text_size(px(T_S)).text_color(c(MUTED)).child(root.tr("prices.value")))
                                    .child(div().text_size(px(T_FIG)).line_height(px(28.)).font_weight(FontWeight::SEMIBOLD).font_features(tnum()).child(money(it.get("value").and_then(Value::as_f64)))),
                            )
                            .when_some(trend_col.filter(|_| !trend_word.is_empty()), |d, col| {
                                d.child(
                                    div()
                                        .mb(px(4.))
                                        .h(px(22.))
                                        .px(px(8.))
                                        .flex()
                                        .flex_none()
                                        .items_center()
                                        .gap(px(6.))
                                        .rounded(px(R_XS))
                                        .bg(ca(col, 0.12))
                                        .text_size(px(T_S))
                                        .font_weight(FontWeight::SEMIBOLD)
                                        .text_color(c(col))
                                        .child(div().size(px(6.)).rounded_full().bg(c(col)))
                                        .child(trend_word.clone()),
                                )
                            }),
                    )
                    .when(!figures.is_empty(), |d| d.child(crate::kit::facts(figures).text_size(px(T_S))))
            .into_any_element()
        })
        .collect();
    let _ = (vi, narrow);
    div()
        .pt(px(4.))
        .flex()
        .flex_col()
        .gap(px(16.))
        .child(
            div()
                .flex()
                .flex_wrap()
                .items_center()
                .gap(px(12.))
                .child(div().w(px(260.)).flex_shrink(1.).min_w(px(160.)).child(field(&root.price_search, Some("search"))))
                .when(kinds.len() > 1, |d| d.child(chips))
                .child(div().flex_1())
                .when(!site.is_empty(), |d| {
                    let from = div().id("pk-from").min_w_0().truncate().text_size(px(T_S)).text_color(c(MUTED)).child(root.i18n.tv("prices.from", &[("site", &site), ("t", &when)]));
                    d.child(match site_url.clone() {
                        Some(url) => focusable(from).cursor_pointer().hover(|st| st.text_color(c(TEXT_2))).on_click(cx.listener(move |r, _, _, _| r.send(Cmd::WikiOpen { url: url.to_string() }))).into_any_element(),
                        None => from.into_any_element(),
                    })
                }),
        )
        .child(if shown.is_empty() {
            div().pt(px(8.)).text_size(px(T_M)).text_color(c(MUTED)).child(root.i18n.tv("prices.none", &[("q", &query)]))
        } else {
            crate::kit::grid(GRID_GAP).pb(px(4.)).children(cards)
        })
        .children(crate::pages::pager(root, "pk-page", page, PRICE_ROWS, have, false, false, move |r, to, cx| {
            r.games.price_cap.set((key, to));
            cx.notify();
        }, cx))
}

/// Price cards a page.
pub(super) const PRICE_ROWS: usize = 48;
