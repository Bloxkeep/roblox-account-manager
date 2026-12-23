// ───────────────────────── news ─────────────────────────
use super::*;

/// Seconds from now to a time, in words: "in 5 min" ahead, "5 minutes ago" past.
pub(super) fn rel(root: &Root, t: i64) -> String {
    let d = t - crate::time::now_secs();
    if d <= 0 {
        return crate::time::ago(-d, &root.i18n);
    }
    if d < 3600 {
        root.i18n.tv("ui.inMin", &[("n", &(d / 60).max(1).to_string())])
    } else {
        root.i18n.tv("ui.inHour", &[("n", &(d / 3600).to_string())])
    }
}

/// Discord's words as plain text: the times said in words, the servers' emoji and the marks left out, a masked link
/// its words. (The pictures of the emoji in a field's name come in front of it: emoji_of.)
pub(super) fn plain(root: &Root, text: &str) -> String {
    let mut out = String::new();
    let mut rest = text;
    while let Some(i) = rest.find(['<', '[', '*', '_', '~', '|', '`']) {
        out.push_str(&rest[..i]);
        let tail = &rest[i..];
        if let Some(t) = tail.strip_prefix("<t:") {
            if let Some(end) = t.find('>') {
                let secs = t[..end].split(':').next().and_then(|n| n.parse::<i64>().ok());
                if let Some(secs) = secs {
                    out.push_str(&rel(root, secs));
                    rest = &t[end + 1..];
                    continue;
                }
            }
        }
        if tail.starts_with("<:") || tail.starts_with("<a:") {
            if let Some(end) = tail.find('>') {
                rest = &tail[end + 1..];
                continue;
            }
        }
        if tail.starts_with('[') {
            if let (Some(close), true) = (tail.find("]("), true) {
                if let Some(end) = tail[close..].find(')') {
                    out.push_str(&tail[1..close]);
                    rest = &tail[close + end + 1..];
                    continue;
                }
            }
        }
        let ch = tail.chars().next().unwrap_or_default();
        if matches!(ch, '*' | '_' | '~' | '|' | '`') {
            // Marks come doubled ("**", "__", "~~", "||"); one alone is a mark too, except a "_" inside a word.
            let n = tail.chars().take_while(|c| *c == ch).count();
            let inside = ch == '_' && out.chars().last().is_some_and(char::is_alphanumeric);
            if inside {
                out.push_str(&tail[..n]);
            }
            rest = &tail[n..];
            continue;
        }
        out.push(ch);
        rest = &tail[ch.len_utf8()..];
    }
    out.push_str(rest);
    out.lines()
        .map(|l| {
            let l = l.trim_end();
            let l = l.strip_prefix("-# ").unwrap_or(l);
            match l.strip_prefix("- ") {
                Some(item) => format!("•  {item}"),
                None => l.trim_start_matches('>').trim_start().to_string(),
            }
        })
        .collect::<Vec<_>>()
        .join("\n")
}

/// The first of a server's emoji in some words, as a picture's address on Discord's servers.
pub(super) fn emoji_of(text: &str) -> Option<String> {
    let i = text.find("<:").or_else(|| text.find("<a:"))?;
    let t = &text[i + 1..];
    let end = t.find('>')?;
    let id = t[..end].rsplit(':').next()?;
    id.chars().all(|c| c.is_ascii_digit()).then(|| format!("https://cdn.discordapp.com/emojis/{id}.png?size=32"))
}

pub(super) fn news(root: &Root, feed: FeedGameDto, width: f32, cx: &mut Context<Root>) -> impl IntoElement {
    let id = feed.id.clone();
    let Some(cards) = &root.games.cards else {
        return div().pt(px(8.)).text_size(px(T_M)).text_color(c(MUTED)).child(root.tr("news.connecting"));
    };
    // The game's sources (its Discord channels, its site…): with more than one, a row to show one of them alone.
    let sources: Vec<(String, String)> = feed.sources.iter().map(|v| (v.id.clone(), v.title.clone())).filter(|(i, _)| !i.is_empty()).collect();
    let source = root.games.source.clone().filter(|now| sources.len() > 1 && sources.iter().any(|(i, _)| i == now));
    let mut list: Vec<_> = cards.iter().filter(|c| c.game == id && source.as_deref().is_none_or(|src| c.src == src)).collect();
    list.sort_by_key(|c| std::cmp::Reverse(c.at));
    let mut tell = surface().px(px(12.)).py(px(9.)).flex().flex_wrap().items_center().gap(px(16.)).child(alerts(root, &feed, cx));
    if sources.len() > 1 {
        let mut seg = div().relative().flex().flex_wrap().gap(px(2.)).p(px(3.)).rounded(px(R_M)).bg(c(RAISED)).child(flow_from("news-src-row"));
        let all: Vec<(Option<String>, String)> = std::iter::once((None, root.tr("news.all"))).chain(sources.iter().map(|(i, t)| (Some(i.clone()), t.clone()))).collect();
        for (n, (key, title)) in all.into_iter().enumerate() {
            let on = key == source;
            seg = seg.child(segment(("news-src", n), on).h(px(H_M - 6.)).px(px(10.)).text_size(px(T_M)).cursor_pointer().child(title).on_click(cx.listener(move |r, _, _, cx| {
                r.games.source = key.clone();
                cx.notify();
            })));
        }
        tell = tell.child(seg.child(flow_to()));
    }
    if list.is_empty() {
        return div()
            .pt(px(8.))
            .flex()
            .flex_col()
            .gap(px(4.))
            .child(div().pb(px(10.)).child(tell))
            .child(div().text_size(px(T_H)).font_weight(FontWeight::SEMIBOLD).child(root.tr("news.nothingYet")))
            .child(div().text_size(px(T_M)).text_color(c(MUTED)).child(root.tr("news.nothingYetText")));
    }
    let before = root.games.mark.as_ref().filter(|(g, _, _)| *g == id).map(|(_, r, _)| *r).unwrap_or(f64::INFINITY);
    // As many columns as fit (a message reads best about 560 wide), the messages dealt across them in turn, so the
    // newest stand along the top and a wide window isn't half empty.
    let cols = ((width + GAP) / (520. + GAP)).floor().clamp(1., 3.) as usize;
    let w = ((width - GAP * (cols as f32 - 1.)) / cols as f32).floor();
    // The newest first, a page of them at a time (a game with hundreds of posts drew them all on every frame).
    let at = format!("{id}|{}", source.as_deref().unwrap_or_default());
    let have = list.len();
    let page = crate::pages::page_in(match root.games.news_cap.borrow().as_ref() {
        Some((k, n)) if *k == at => *n,
        _ => 0,
    }, have, NEWS_ROWS, false);
    // In rows, each row's cards as tall as its tallest: dealt into columns, the cards' feet stood at every height and
    // the page read as a jumble.
    let mut rows: Vec<Vec<AnyElement>> = Vec::new();
    for (i, post) in list.into_iter().enumerate().skip(page * NEWS_ROWS).take(NEWS_ROWS) {
        let i = i - page * NEWS_ROWS;
        if i % cols == 0 {
            rows.push(Vec::new());
        }
        if let Some(row) = rows.last_mut() {
            row.push(news_card(root, post, i, before, w, cx).into_any_element());
        }
    }
    div()
        .pt(px(4.))
        .flex()
        .flex_col()
        .gap(px(GAP))
        .child(tell)
        .children(rows.into_iter().map(|row| div().flex().items_stretch().gap(px(GAP)).children(row)))
        .children(crate::pages::pager(root, "news-page", page, NEWS_ROWS, have, false, false, move |r, to, cx| {
            *r.games.news_cap.borrow_mut() = Some((at.clone(), to));
            cx.notify();
        }, cx))
}

/// News cards a page.
pub(super) const NEWS_ROWS: usize = 30;

/// One message from the game's bot: who sent it and when, its title and words, its fields in columns, its picture.
pub(super) fn news_card(root: &Root, post: &bk_base::events::FeedCard, n: usize, before: f64, w: f32, cx: &mut Context<Root>) -> impl IntoElement {
    let at = post.at as f64;
    let is_new = before.is_finite() && at > before;
    let author = post.author.as_ref().map(|a| a.name.clone()).unwrap_or_default();
    // (Pictures from Discord's own servers only: one from any host would tell it the viewer's IP.)
    let face = post.author.as_ref().and_then(|a| a.icon.as_deref()).filter(|u| super::super::blocks::discord_media(u)).and_then(|u| images::pic_sq(u, 18., cx));
    let title = plain(root, post.title.as_str());
    // (A card with no id goes by its place in the list: two with the same element id would mix up their clicks.)
    let card_id = Some(post.id.as_str()).filter(|x| !x.is_empty()).map_or_else(|| format!("#{n}"), str::to_string);
    let parts: Option<Vec<Value>> = post.blocks.as_ref().and_then(Value::as_array).filter(|l| !l.is_empty()).cloned();
    let blocks = parts.as_ref().map(|l| super::super::blocks::blocks(root, &card_id, l, &author, post.spoiler, w - 34., cx));
    let text = if blocks.is_some() { String::new() } else { plain(root, post.text.as_str()) };
    let until = post.until.map(|u| u / 1000).filter(|u| *u > crate::time::now_secs());
    let picture = post.image.as_deref().filter(|u| super::super::blocks::discord_media(u) && parts.is_none()).and_then(|u| images::pic(u, cx));
    let link = post.link.as_deref().filter(|u| u.starts_with("http")).map(str::to_string);
    let fields: Vec<(Option<String>, String, String)> = Some(&post.fields)
        .filter(|_| parts.is_none())
        .into_iter()
        .flatten()
        .map(|f| (emoji_of(&f.name), plain(root, &f.name).trim().to_string(), plain(root, &f.value).trim().to_string()))
        .collect();
    let cols = if w > 560. { 3. } else { 2. };
    let field_w = ((w - 32. - 16. * (cols - 1.)) / cols).floor();
    div()
        .id(SharedString::from(format!("nc-{card_id}")))
        .w(px(w))
        .px(px(16.))
        .py(px(14.))
        .flex()
        .flex_col()
        .gap(px(10.))
        .rounded(px(R_L))
        .map(|d| {
            if crate::theme::glass_blocks() {
                glass_ground(d, R_L).border_1().border_color(if is_new { c(FACE) } else { glass_edge().0 })
            } else if rich() {
                let (ground, line) = block_tones();
                d.bg(ground).border_1().border_color(if is_new { game_ink().unwrap_or(ca(TEXT, 0.25)) } else { line }).shadow(block_edge())
            } else {
                d.bg(ca(WHITE, 0.045)).border_1().border_color(if is_new { ca(TEXT, 0.25) } else { c(LINE) })
            }
        })
        .child(
            div()
                .flex()
                .items_center()
                .gap(px(8.))
                .text_size(px(T_S))
                .text_color(c(MUTED))
                .when_some(face, |d, f| d.child(img(f).size(px(18.)).rounded_full()))
                .child(div().min_w_0().truncate().font_weight(FontWeight::MEDIUM).text_color(c(TEXT_2)).child(author))
                .child(div().flex_1())
                .when(is_new, |d| d.child(div().text_color(c(TEXT)).font_weight(FontWeight::SEMIBOLD).child(root.tr("news.new"))))
                .when_some(until, |d, u| d.child(div().text_color(c(TEXT_2)).font_features(tnum()).child(root.i18n.tv("news.left", &[("t", &rel_bare(root, u))]))))
                .child(div().font_features(tnum()).child(rel(root, (at / 1000.) as i64))),
        )
        .when(!title.is_empty(), |d| {
            // With a link the title opens it, as the old page's did (the card's blocks carry their own buttons).
            let head = div().id(SharedString::from(format!("nc-title-{card_id}"))).text_size(px(T_H)).font_weight(FontWeight::SEMIBOLD).child(title);
            d.child(div().flex().child(match link.clone() {
                Some(url) => head
                    .min_w_0()
                    .cursor_pointer()
                    .hover(|s| s.underline())
                    .on_click(cx.listener(move |r, _, _, _| r.send(Cmd::FeedOpen { url: url.to_string() })))
                    .into_any_element(),
                None => head.into_any_element(),
            }))
        })
        // Drawn as Discord drew it when the bot sent its blocks; else the words, fields and picture of before.
        .when_some(blocks, |d, b| d.child(b))
        .when(!text.trim().is_empty(), |d| d.child(div().text_size(px(T_M)).line_height(px(19.)).text_color(c(TEXT_2)).child(text)))
        .when(!fields.is_empty(), |d| {
            d.child(div().flex().flex_wrap().gap_x(px(16.)).gap_y(px(10.)).children(fields.into_iter().map(|(emoji, name, value)| {
                let pic = emoji.as_deref().and_then(|u| images::pic_sq(u, 16., cx));
                div()
                    .w(px(field_w))
                    .flex()
                    .flex_col()
                    .gap(px(2.))
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap(px(6.))
                            .text_size(px(T_S))
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(c(MUTED))
                            .when_some(pic, |d, p| d.child(img(p).size(px(16.))))
                            .child(div().min_w_0().truncate().child(name)),
                    )
                    .child(div().text_size(px(T_M)).font_features(tnum()).child(value))
                    .into_any_element()
            })))
        })
        .when_some(picture, |d, p| d.child(div().max_h(px(260.)).rounded(px(R_M)).overflow_hidden().child(img(p).w_full().object_fit(ObjectFit::Cover))))
        .when_some(link.filter(|_| parts.is_none()), |d, url| {
            d.child(div().flex().child(Button::new(SharedString::from(format!("nc-open-{card_id}")), root.tr("ui.openLink")).icon("external").quiet().small().on_click(
                cx.listener(move |r, _, _, _| r.send(Cmd::FeedOpen { url: url.to_string() })),
            )))
        })
}

/// How long until a time, without "in": 5 min, 2 h, 0:42.
pub(super) fn rel_bare(_root: &Root, t: i64) -> String {
    let d = (t - crate::time::now_secs()).max(0);
    if d < 3600 { format!("{}:{:02}", d / 60, d % 60) } else { format!("{}:{:02}:{:02}", d / 3600, d / 60 % 60, d % 60) }
}

