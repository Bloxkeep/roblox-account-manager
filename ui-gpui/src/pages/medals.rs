// Bloxkeep's own badges on a profile, in a row under the name, as Discord shows its badges: how long the account has
// been on Roblox, how many hours (its own profile) and how many games it has played, each the highest step reached,
// its words under the mouse. The pictures are Bloxkeep's own (assets/badges, drawn in Inkscape at 44 px: twice the
// side, so a 2x screen shows them sharp and a 1x one halves them evenly).
use gpui_kit::{prelude::*, *};

use crate::{kit::Tip, shell::Root};

/// Years on Roblox: a calendar on a hanging banner, more days marked and a grander banner each step.
const AGE: [(i64, &str); 5] = [(1, "badges/age_1.png"), (3, "badges/age_2.png"), (5, "badges/age_3.png"), (7, "badges/age_4.png"), (10, "badges/age_5.png")];
/// Hours played: an hourglass, its sand falling, in a round, eight-sided, shield, star and winged frame.
const HOURS: [(i64, &str); 5] = [(10, "badges/hours_1.png"), (50, "badges/hours_2.png"), (100, "badges/hours_3.png"), (500, "badges/hours_4.png"), (1000, "badges/hours_5.png")];
/// Games played: a die on a puzzle piece, one knob more each step (a gold-rimmed red piece at the last).
const GAMES: [(i64, &str); 5] = [(10, "badges/games_1.png"), (50, "badges/games_2.png"), (100, "badges/games_3.png"), (250, "badges/games_4.png"), (500, "badges/games_5.png")];

const SIDE: f32 = 22.;

/// The highest step `n` reached, if any.
fn step(steps: &[(i64, &'static str)], n: i64) -> Option<&'static str> {
    steps.iter().rev().find(|s| n >= s.0).map(|s| s.1)
}

fn medal(id: &'static str, file: &'static str, words: String) -> Option<AnyElement> {
    Some(
        div()
            .id(id)
            .size(px(SIDE))
            .flex_none()
            .child(img(file).size_full())
            .tooltip(move |_, cx| cx.new(|_| Tip(words.clone().into())).into())
            .into_any_element(),
    )
}

/// The row: `joined` as Roblox writes it (2019-08-20T…), `hours` the minutes played kept from Roblox's Screen time and
/// the first day kept (the account's own profile only), `games` the games their badges came from and whether every
/// page of them was read (None while counted, or when Roblox doesn't tell). None when no step is reached.
pub fn row(root: &Root, joined: &str, hours: Option<&(i64, String)>, games: Option<(i64, bool)>, _cx: &App) -> Option<AnyElement> {
    let mut all: Vec<AnyElement> = Vec::new();
    if let Some(at) = crate::time::iso_secs(joined) {
        let years = ((crate::time::now_secs() - at) / 86_400).max(0) / 365;
        if let Some(name) = step(&AGE, years) {
            let day = super::profile::day(joined);
            all.extend(medal("pf-medal-age", name, root.i18n.tn("pf.medalAge", years, &[("d", &day)])));
        }
    }
    if let Some((minutes, since)) = hours
        && let Some(name) = step(&HOURS, minutes / 60)
    {
        let day = super::profile::day(since);
        all.extend(medal("pf-medal-hours", name, root.i18n.tn("pf.medalHours", minutes / 60, &[("d", &day)])));
    }
    if let Some((n, whole)) = games
        && let Some(name) = step(&GAMES, n)
    {
        all.extend(medal("pf-medal-games", name, root.i18n.tn(if whole { "pf.medalGames" } else { "pf.medalGamesMore" }, n, &[])));
    }
    (!all.is_empty()).then(|| div().flex().items_center().gap(px(4.)).pt(px(4.)).children(all).into_any_element())
}
