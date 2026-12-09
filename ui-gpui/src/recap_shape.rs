// The Recap's last card, laid out once for the page (pages/recap.rs) and for the picture saved or copied
// (core/recap_card.rs), in the picture's own pixels: a dark card with Roblox's studs fading down its top, the accounts
// as round busts as big as their hours (each with its name and hours on a tag), the month's hours huge, and the three
// games played most, each row filled as far as its share of the hours.

/// 4:5, the shape a phone's feed shows whole.
pub const W: f32 = 1080.;
pub const H: f32 = 1350.;
pub const PAD: f32 = 56.;
pub const RADIUS: f32 = 28.;
/// The head line: Bloxkeep's mark and name and RECAP at the left, the month in a frame at the right.
pub const HEAD_Y: f32 = 52.;
pub const HEAD_H: f32 = 48.;
pub const HEAD: f32 = 30.;
/// Studs in rows over the card's top, fading out before STUDS_TO.
pub const STUD: f32 = 14.;
pub const STUD_STEP: f32 = 54.;
pub const STUDS_TO: f32 = 620.;
/// The tags under the busts: their height, the name and the hours under it, and the most they may take across.
pub const TAG_H: f32 = 60.;
pub const TAG: f32 = 22.;
pub const TAG_HOURS: f32 = 18.;
pub const TAG_MAX: f32 = 250.;
/// Where a bust's tag sits over its circle's foot.
pub const TAG_OVER: f32 = 14.;
/// The words over the figure, the figure (the month's hours) and its unit, and the line under them.
pub const KICKER_Y: f32 = 628.;
pub const KICKER: f32 = 28.;
pub const VALUE_Y: f32 = 656.;
pub const VALUE: f32 = 200.;
pub const UNIT: f32 = 64.;
pub const SUB_Y: f32 = 880.;
pub const SUB: f32 = 30.;
pub const CHIP_H: f32 = 40.;
/// The games played most: each row with its rank's tag on its top edge, and the shadow cast down and right.
pub const GAMES_Y: f32 = 950.;
pub const RANK_H: f32 = 28.;
pub const ROW_H: f32 = 82.;
pub const ROW_GAP: f32 = 10.;
pub const ROW_LINE: f32 = 2.;
pub const SHADOW: f32 = 6.;
pub const ICON: f32 = 54.;
pub const ROW: f32 = 32.;
/// How many accounts are shown at most; the rest are counted in a circle of their own.
pub const SHOWN: usize = 5;
/// The circles' grounds, one each in turn.
pub const CIRCLES: [u32; 5] = [0xFF7AB8, 0x62C6FF, 0x84E08E, 0xFFD33D, 0xB892FF];
/// Bloxkeep's yellow: the figure and the change.
pub const YELLOW: u32 = 0xFFD33D;
/// The circle counting the accounts not shown.
pub const MORE_D: f32 = 84.;
pub const MORE_Y: f32 = 136.;

/// One account's bust: its circle's middle, its width, and the most its tag may take across.
pub struct Face {
    pub x: f32,
    pub y: f32,
    pub d: f32,
    pub tag: f32,
}

/// The busts for the accounts shown (their shares of the most hours, the most first): the most at the left, big, the
/// rest round it by turns, each as big as its place allows and its hours make it, none touching another or another's
/// tag. One account alone is big in the middle.
pub fn faces(shares: &[f32]) -> Vec<Face> {
    // (Middle across, middle down, the biggest it may be.)
    const ALL: [(f32, f32, f32); 5] = [(330., 288., 270.), (720., 228., 220.), (885., 468., 190.), (560., 468., 180.), (130., 488., 150.)];
    let places: Vec<(f32, f32, f32)> = match shares.len() {
        0 => vec![],
        1 => vec![(540., 330., 330.)],
        2 => vec![(360., 320., 280.), (760., 290., 240.)],
        3 => vec![ALL[0], ALL[1], ALL[3]],
        4 => ALL[..4].to_vec(),
        _ => ALL.to_vec(),
    };
    places
        .iter()
        .zip(shares)
        .map(|(&(x, y, most), &share)| Face { x, y, d: most * (0.72 + 0.28 * share.clamp(0., 1.)), tag: TAG_MAX.min(2. * (x.min(W - x) - 24.)) })
        .collect()
}

/// The top of a bust's tag.
pub fn tag_top(f: &Face) -> f32 {
    f.y + f.d / 2. - TAG_OVER
}

/// The top of the `i`th game's row (its rank's tag sits over it).
pub fn row_top(i: usize) -> f32 {
    GAMES_Y + RANK_H + i as f32 * (ROW_H + RANK_H + ROW_GAP)
}

/// The app's font's line (Be Vietnam Pro: ascent 1, descent 0.265 of its size): text is placed by its line's top, the
/// baseline its size under it, on the page and in the picture alike.
pub const LINE: f32 = 1.265;

/// The share of a standing figure's square under its feet and over its head (the pages' accounts standing on bricks):
/// every figure is drawn as tall as the square leaves between them, its feet on the same line, whatever room Roblox's
/// picture left round it.
pub const FOOT: f32 = 0.19;
pub const OVER_HEAD: f32 = 0.05;

/// Where a figure's picture (the box round it: images::figure_box) is drawn in its `size` square so the figure is as
/// tall as OVER_HEAD and FOOT leave, its feet FOOT over the square's foot: the picture's left, top and side. (A wide
/// figure, wings or a cape, is kept within the square's width and a bit.)
pub fn figure_in(size: f32, fig: (f32, f32, f32, f32)) -> (f32, f32, f32) {
    let (l, t, r, b) = fig;
    let scale = (size * (1. - OVER_HEAD - FOOT) / (b - t).max(0.2)).min(size * 1.15 / (r - l).max(0.2));
    (size / 2. - (l + r) / 2. * scale, size * (1. - FOOT) - b * scale, scale)
}
