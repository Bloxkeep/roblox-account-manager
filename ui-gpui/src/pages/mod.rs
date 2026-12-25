// The app's places, one per rail button. Since 2026-11-09 five and Settings: the Roblox windows (the old Game monitor)
// live in Accounts, beside the accounts they belong to; a game's own page is in Games; Presets and Macros share
// Automation (things Bloxkeep does for you). Each is designed new for 1.1 in the "Tiết chế" look; the behaviour (the
// commands and what they do) is the app's as it is.
pub mod account_form;
pub mod accounts;
#[cfg(feature = "core")]
mod remote_watch;
pub mod auto;
pub mod extras;
pub mod farm;
pub mod release_notes;
pub mod farm_hub;
pub mod find;
mod ghost;
pub mod first;
pub mod avatar;
pub mod friends;
pub mod preset_form;
pub mod preset_menu;
pub mod profile;
pub mod deco;
pub mod medals;
pub mod profile_media;
pub mod quick;
pub mod recap;
pub mod settings;
pub mod lock;
pub mod log_ink;
pub mod macro_form;
pub mod palette;
pub mod passes;
pub mod badges;
pub mod price_chart;
pub mod password;
pub mod picker;
pub mod collection;
pub mod servers;
pub mod snap;
pub mod stats;
pub mod network;
pub mod tabs;
pub mod visibility;
pub mod game_privacy;
pub mod easy_setup;
pub mod games;
pub mod clips;
pub mod home;
pub mod import_vault;
pub mod inbox;
pub mod communities;
pub mod mods;
pub mod owned;
pub mod rsettings;
pub mod join;
pub mod wiki;
pub mod blocks;

use gpui_kit::{prelude::*, *};

use crate::{kit::IconButton, shell::Root, theme::*};

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Page {
    Home,
    Accounts,
    Games,
    Auto,
    Stats,
    /// The numbers each account's own script sends from its game (farm.rs).
    Farm,
    /// Who carries what, across every account's kept bag (find.rs).
    Find,
    Settings,
}

impl Page {
    pub const ALL: [Page; 8] = [Page::Home, Page::Accounts, Page::Games, Page::Auto, Page::Stats, Page::Farm, Page::Find, Page::Settings];

    /// The place for a saved view's name, the old places' names included (they moved into the new ones).
    pub fn from_key(key: &str) -> Option<Page> {
        match key {
            "monitor" => Some(Page::Accounts),
            "macros" => Some(Page::Auto),
            k => Page::ALL.into_iter().find(|p| p.key() == k),
        }
    }

    /// The name the app keeps in its saved view (keepView) and app.js used.
    pub fn key(self) -> &'static str {
        match self {
            Page::Home => "home",
            Page::Accounts => "accounts",
            Page::Games => "news",
            Page::Auto => "presets",
            Page::Stats => "stats",
            Page::Farm => "farm",
            Page::Find => "find",
            Page::Settings => "settings",
        }
    }

    pub fn icon(self) -> &'static str {
        match self {
            Page::Home => "home",
            Page::Accounts => "users",
            Page::Games => "roblox",
            Page::Auto => "repeat",
            Page::Stats => "clock",
            Page::Farm => "trendUp",
            Page::Find => "gem",
            Page::Settings => "sliders",
        }
    }

    pub fn label_key(self) -> &'static str {
        match self {
            Page::Home => "nav.home",
            Page::Accounts => "nav.accounts",
            Page::Games => "nav.roblox",
            Page::Auto => "nav.auto",
            Page::Stats => "nav.stats",
            Page::Farm => "nav.farm",
            Page::Find => "nav.find",
            Page::Settings => "nav.settings",
        }
    }
}

/// A place not made yet: its name, so the frame can be checked around it.
pub fn not_yet(root: &Root, page: Page) -> impl IntoElement {
    div()
        .size_full()
        .flex()
        .flex_col()
        .items_center()
        .justify_center()
        .gap(px(6.))
        .child(div().text_size(px(T_TITLE)).font_weight(FontWeight::SEMIBOLD).child(root.i18n.t(page.label_key())))
        .child(div().text_size(px(T_M)).text_color(c(MUTED)).child("1.1"))
}

/// Tiles a page in the lists loaded from Roblox a page at a time (servers, the shop, an avatar's things…): only the page
/// shown is made, its pictures and its facts asked for; the next page of Roblox's is asked for when one goes to it.
pub const LIST_PAGE: usize = 24;

/// The page to show of `have` loaded, `per` a page: the one asked for, kept within those loaded; or the one just past
/// them while Roblox's next page is on its way (`busy`).
pub fn page_in(page: usize, have: usize, per: usize, busy: bool) -> usize {
    let last = have.div_ceil(per).saturating_sub(1);
    if busy && have > 0 && have % per == 0 && page == last + 1 { page } else { page.min(last) }
}

/// Whether going to `page` needs Roblox's next page: the ones loaded don't fill it and Roblox has more.
pub fn page_wants_more(page: usize, have: usize, per: usize, more: bool) -> bool {
    more && have < (page + 1) * per
}

/// A list's page bar: the page before, which are shown ("1–24 of 164"), the next. `more`: Roblox has more past those
/// loaded; `busy`: a page of them is on its way. None when everything fits on one page.
#[allow(clippy::too_many_arguments)]
pub fn pager(root: &Root, id: &'static str, page: usize, per: usize, have: usize, more: bool, busy: bool, go: impl Fn(&mut Root, usize, &mut Context<Root>) + Clone + 'static, cx: &mut Context<Root>) -> Option<Div> {
    if have <= per && !more && page == 0 {
        return None;
    }
    let (a, b) = (page * per + 1, ((page + 1) * per).min(have));
    let can_next = (page + 1) * per < have || (more && !busy);
    let back = go.clone();
    let words = if a <= b {
        let n = |v: usize| crate::kit::thousands(v as i64);
        root.i18n.tv("club.showing", &[("a", &n(a)), ("b", &n(b)), ("n", &n(have))])
    } else {
        String::new()
    };
    Some(
        div()
            .pt(px(4.))
            .flex()
            .justify_center()
            .items_center()
            .gap(px(8.))
            .child(IconButton::new((id, 0usize), "chevronLeft").size(28.).tip(root.tr("rx.prev")).disabled(page == 0).on_click(cx.listener(move |r, _, _, cx| back(r, page.saturating_sub(1), cx))))
            .child(div().min_w(px(120.)).text_center().text_size(px(T_S)).text_color(crate::scene::bare_words(c(MUTED), cx)).font_features(tnum()).child(words))
            .child(IconButton::new((id, 1usize), "chevronRight").size(28.).tip(root.tr("rx.next")).disabled(!can_next).on_click(cx.listener(move |r, _, _, cx| go(r, page + 1, cx)))),
    )
}
