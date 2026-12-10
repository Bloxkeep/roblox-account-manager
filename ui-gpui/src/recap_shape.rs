// The Recap's share card, laid out once for the last page (pages/recap.rs) and for the picture saved or copied
// (core/recap_card.rs), in the picture's own pixels: a player card in a yellow frame on a dark ground with slow rays,
// the month's game picture with the account that played most on it, the player type, the month's hours huge and three
// figures under them.

/// The picture: 4:5, the shape a phone's feed shows whole.
pub const W: f32 = 1080.;
pub const H: f32 = 1350.;
/// The card in it (its base, the frame's darker edge, shows DEPTH under it).
pub const CARD_X: f32 = 90.;
pub const CARD_Y: f32 = 60.;
pub const CARD_W: f32 = 900.;
pub const CARD_H: f32 = 1210.;
pub const DEPTH: f32 = 20.;
pub const FRAME_R: f32 = 52.;
/// The dark inside of the frame.
pub const RIM: f32 = 18.;
pub const BODY_R: f32 = 38.;
/// From here on, places inside the card (its top left is 0, 0).
/// The head: Bloxkeep's mark, "Recap · November 2026" and BLOXKEEP at the right.
pub const PAD: f32 = 44.;
pub const LOGO_X: f32 = 52.;
pub const LOGO_Y: f32 = 50.;
pub const LOGO: f32 = 52.;
pub const TITLE_X: f32 = 118.;
pub const TITLE_Y: f32 = 56.;
pub const TITLE: f32 = 34.;
pub const BRAND: f32 = 24.;
/// The game's picture.
pub const ART_Y: f32 = 140.;
pub const ART_H: f32 = 420.;
pub const ART_R: f32 = 28.;
/// The account's face on a tile over the picture's foot, its name and the squad line beside.
pub const FACE_X: f32 = 68.;
pub const FACE_Y: f32 = 440.;
pub const FACE: f32 = 190.;
pub const FACE_R: f32 = 36.;
pub const FACE_DEPTH: f32 = 10.;
pub const NAME_X: f32 = 280.;
pub const NAME_Y: f32 = 572.;
pub const NAME: f32 = 40.;
pub const SUB_Y: f32 = 628.;
pub const SUB: f32 = 27.;
/// The player type, with its mark.
pub const TYPE_Y: f32 = 700.;
pub const TYPE: f32 = 58.;
pub const MARK: f32 = 56.;
/// The month's hours.
pub const BIG_Y: f32 = 792.;
pub const BIG: f32 = 150.;
/// Three figures in boxes along the foot.
pub const STAT_Y: f32 = 1016.;
pub const STAT_H: f32 = 150.;
pub const STAT_GAP: f32 = 16.;
pub const STAT_R: f32 = 24.;
pub const STAT_VALUE: f32 = 50.;
pub const STAT_LABEL: f32 = 24.;

/// The colours: the video's dark ground, panels, Bloxkeep's yellow and its darker edge, words.
pub const GROUND: u32 = 0x111215;
pub const RAY: u32 = 0x1a1b20;
pub const BODY: u32 = 0x141518;
pub const RAISED: u32 = 0x25262c;
pub const YELLOW: u32 = 0xf6c63a;
pub const YELLOW_BASE: u32 = 0x9a7a12;
pub const IVORY: u32 = 0xf7f6f2;
pub const TEXT: u32 = 0xf7f6f2;
pub const MUTED: u32 = 0x9a9890;

/// The width inside the card's pads.
pub const fn inner() -> f32 {
    CARD_W - 2. * PAD
}

/// Each figure's box: its left (inside the card) and width.
pub fn stat_box(i: usize) -> (f32, f32) {
    let w = (inner() - 2. * STAT_GAP) / 3.;
    (PAD + i as f32 * (w + STAT_GAP), w)
}

/// The app's font's line (Be Vietnam Pro: ascent 1, descent 0.265 of its size): text is placed by its line's top, the
/// baseline its size under it, on the page and in the picture alike.
pub const LINE: f32 = 1.265;

/// The size `text` that measures `width` at `size` takes to fit `room`, not under `least`.
pub fn fit_size(size: f32, width: f32, room: f32, least: f32) -> f32 {
    if width <= room || width <= 0. { size } else { (size * room / width).max(least) }
}
