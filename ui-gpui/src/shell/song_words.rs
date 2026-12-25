// The song's words in its card (lyrics.rs finds them): a key makes the card longer and they lie in the room that gives,
// the line being sung bright, gliding up with the song. A line pressed is where the song goes; the wheel looks ahead or
// back, and they come back to the song by themselves. The card carried off grows down from where it stands, the one on
// the bar grows up from it (fly.rs, `Body::grown`).
use std::sync::Arc;
use std::time::Instant;

use super::capsule::{Pill, Show};
use super::fly::{mix, sm};
use super::*;
use crate::lyrics::{self, Line, Look};
use crate::media::Playing;
use crate::motion::Sp;

/// Kept between runs: the person turned the words on.
const KEPT: &str = "songWords";
/// How much longer they make the card carried off and the one on the bar.
const MORE: [f32; 2] = [184., 164.];
/// What is left free over and under them of that.
const FREE: [(f32, f32); 2] = [(9., 3.), (6., 2.)];
/// A line comes to its place as it is sung, so it sets off a little before.
const LEAD: u64 = 160;
/// Looked for this long before the card says so; none found, how long it says that before it is short again.
const ASKED: f32 = 0.5;
const SAID: f32 = 3.;
/// Turned with the wheel they stay there this long.
const HAND: f32 = 3.;
/// (`Sp` rests within 0.05 of its place: what goes from 0 to 1 is kept a hundred times larger.)
const WHOLE: f32 = 100.;

#[derive(Clone, Default)]
enum Face {
    #[default]
    None,
    Lines(Arc<Vec<Line>>),
    Said(&'static str),
}

impl Face {
    fn is(&self, other: &Face) -> bool {
        match (self, other) {
            (Face::None, Face::None) => true,
            (Face::Lines(a), Face::Lines(b)) => Arc::ptr_eq(a, b),
            (Face::Said(a), Face::Said(b)) => a == b,
            _ => false,
        }
    }
}

/// What is known of the song's words.
enum Found {
    Wait,
    Lines(Arc<Vec<Line>>),
    None,
    Fail,
}

/// One text's place in the card: how large it is, its line's height and the room to the next.
struct Type {
    size: f32,
    row: f32,
    gap: f32,
    /// How far down the line being sung stands.
    at: f32,
}

const TYPES: [Type; 2] = [Type { size: 21., row: 26., gap: 14., at: 48. }, Type { size: 18., row: 23., gap: 12., at: 41. }];

pub(super) struct Words {
    on: Option<bool>,
    /// The card is open; it is long.
    open: bool,
    long: bool,
    grow: Sp,
    /// Their key is there: it comes and goes with the song that has any.
    key: Sp,
    /// How much longer they make each card in this window.
    full: [f32; 2],
    face: Face,
    next: Option<Face>,
    seen: f32,
    /// How far they have gone up, and which line is bright.
    glide: Sp,
    lit: Sp,
    /// Their lines were laid out: 1 once, 2 their places are known.
    laid: u8,
    scroll: ScrollHandle,
    set: f32,
    hand: Option<Instant>,
    /// Nothing to show for this song since then.
    empty: Option<(String, u8, Instant)>,
    /// When something changes by itself next, in ms.
    wake: Option<u64>,
}

impl Default for Words {
    fn default() -> Self {
        let s = |d| Sp::new(0., d, 0.);
        Self {
            on: None,
            open: false,
            long: false,
            grow: s(0.5),
            key: s(0.35),
            full: MORE,
            face: Face::None,
            next: None,
            seen: 0.,
            glide: s(0.6),
            lit: s(0.45),
            laid: 0,
            scroll: ScrollHandle::new(),
            set: 0.,
            hand: None,
            empty: None,
            wake: None,
        }
    }
}

/// What of the song's words is known, or asked for with `ask`.
fn found(s: &Playing, len: u64, ask: bool) -> Option<Found> {
    let look = if ask { lyrics::find(&s.title, &s.artist, false) } else { lyrics::known(&s.title, &s.artist)? };
    Some(match look {
        Look::Asking => Found::Wait,
        Look::Failed(_) => Found::Fail,
        Look::Found(takes) => lyrics::pick(&takes, len).map_or(Found::None, |t| Found::Lines(t.lines.clone())),
    })
}

fn length(s: &Playing) -> Option<u64> {
    s.at().map(|(_, len)| len).filter(|len| *len > 0)
}

impl Words {
    fn is_on(&mut self) -> bool {
        #[cfg(feature = "shot")]
        if std::env::var_os("BLOXKEEP_SHOT_LYRICS_ON").is_some() {
            return *self.on.get_or_insert(true);
        }
        *self.on.get_or_insert_with(|| crate::prefs::get(KEPT).and_then(|v| v.as_bool()).unwrap_or(false))
    }

    fn turn(&mut self, on: bool) {
        self.on = Some(on);
        self.long = on;
        self.empty = None;
        crate::prefs::set(KEPT, serde_json::json!(on));
    }

    /// How much longer the two cards are now, on whole pixels of the screen.
    fn more(&self, scale: f32) -> [f32; 2] {
        let k = self.grow.x / WHOLE;
        self.full.map(|m| (m * k * scale).round() / scale)
    }

    pub(super) fn step(&mut self, dt: f32) {
        for s in [&mut self.grow, &mut self.key, &mut self.glide, &mut self.lit] {
            s.step(dt);
            if s.still() {
                s.snap(s.to);
            }
        }
        if let Some(next) = &self.next {
            self.seen -= dt / 0.13;
            if self.seen <= 0. {
                (self.seen, self.face) = (0., next.clone());
                (self.next, self.laid, self.hand) = (None, 0, None);
            }
        } else if !matches!(self.face, Face::Lines(_)) || self.laid > 1 {
            self.seen = (self.seen + dt / 0.24).min(1.);
        }
    }

    pub(super) fn settled(&self) -> bool {
        !self.open || self.grow.still() && self.key.still() && self.glide.still() && self.lit.still() && self.next.is_none() && self.seen >= 1.
    }

    fn show(&mut self, face: Face) {
        if self.next.as_ref().unwrap_or(&self.face).is(&face) {
            return;
        }
        self.next = (!self.face.is(&face)).then_some(face);
    }

    /// Before each frame: whether the card is long, and what lies in it. `open`: the card is; `gone`: it is a pill.
    fn follow(&mut self, song: Option<&Playing>, open: bool, gone: bool) {
        let fresh = open && !std::mem::replace(&mut self.open, open);
        self.wake = None;
        if gone {
            self.grow.snap(0.);
            (self.long, self.face, self.next, self.seen, self.laid, self.hand, self.empty) = (false, Face::None, None, 0., 0, None, None);
        }
        let Some(s) = song.filter(|_| open) else { return };
        if self.is_on() {
            let now = length(s).and_then(|len| found(s, len, true)).unwrap_or(Found::Wait);
            if fresh {
                self.long = !matches!(now, Found::None | Found::Fail);
            }
            let kind = match now {
                Found::Lines(lines) => {
                    (self.long, self.empty) = (true, None);
                    self.show(Face::Lines(lines));
                    0
                }
                Found::Wait => 1,
                Found::None => 2,
                Found::Fail => 3,
            };
            if kind > 0 {
                let name = format!("{}\u{1}{}", s.title, s.artist);
                if self.empty.as_ref().is_none_or(|e| (e.0.as_str(), e.1) != (name.as_str(), kind)) {
                    self.empty = Some((name, kind, Instant::now()));
                }
                let waited = self.empty.as_ref().map_or(0., |e| e.2.elapsed().as_secs_f32());
                // (Without its place in the song the words can't follow it: as good as none.)
                let placed = length(s).is_some();
                self.show(if waited < ASKED { Face::None } else { Face::Said(["music.wordsFind", "music.wordsNone", "music.wordsFail"][if placed { kind as usize - 1 } else { 1 }]) });
                if self.long && waited > SAID && (kind > 1 || !placed) {
                    self.long = false;
                }
                if self.long || kind == 1 {
                    self.wake = Some(100);
                }
            }
        } else {
            self.long = false;
        }
        let to = if self.long { WHOLE } else { 0. };
        // (A song they can't follow, or known to have none, is without the key.)
        let key = if self.long || length(s).is_some_and(|len| !matches!(found(s, len, false), Some(Found::None))) { WHOLE } else { 0. };
        if fresh {
            self.grow.snap(to);
            self.key.snap(key);
        } else {
            if self.grow.to != to {
                self.grow.go(to, 0.5, 0.);
            }
            if self.key.to != key {
                self.key.go(key, 0.35, 0.);
            }
        }
        // ── Where they stand ──
        let Face::Lines(lines) = &self.face else { return };
        let Some((pos, len)) = s.at() else { return };
        let pos = crate::pages::profile_media::held("cap-music").map_or(pos, |p| (len as f32 * p) as u64) + if s.playing { LEAD } else { 0 };
        let i = lyrics::line_at(lines, pos);
        if s.playing {
            self.wake = lines.get(i + 1).filter(|_| lines[i].at <= pos).or_else(|| lines.get(i)).filter(|l| l.at > pos).map(|l| l.at - pos + 4);
        }
        if self.laid == 0 {
            return;
        }
        let top = |i: usize| self.scroll.bounds_for_item(i).map(|b| f32::from(b.top()));
        let (Some(first), Some(line)) = (top(0), top(i)) else { return };
        let (to, lit) = (line - first, i as f32 * WHOLE);
        if self.laid == 1 {
            self.laid = 2;
            (self.set, self.hand) = (to, None);
            self.glide.snap(to);
            self.lit.snap(lit);
            return;
        }
        // (Turned with the wheel: they stand where that left them.)
        let at = -f32::from(self.scroll.offset().y);
        if (at - self.set.min(f32::from(self.scroll.max_offset().y))).abs() > 1. {
            self.hand = Some(Instant::now());
            self.glide.snap(at);
            self.set = at;
        }
        if self.hand.is_some_and(|t| s.playing && t.elapsed().as_secs_f32() >= HAND) {
            self.hand = None;
        }
        if self.hand.is_none() && (self.glide.to - to).abs() > 0.01 {
            self.glide.go(to, 0.6, 0.);
        }
        if self.lit.to != lit {
            self.lit.go(lit, 0.45, 0.);
        }
    }

    pub(super) fn wake(&self) -> Option<u64> {
        self.wake
    }
}

impl Root {
    /// Before each frame of the pills: the song's words go with the song. How much longer they make its two cards, in a
    /// window with `room` for the one carried off to grow.
    pub(super) fn follow_song_words(&mut self, song: Option<&Playing>, room: f32, scale: f32) -> [f32; 2] {
        let (open, gone) = (self.fly.shows(Pill::Music) && !self.fly.at_rest(Pill::Music), self.fly.at_rest(Pill::Music));
        let w = &mut self.fly.words;
        w.full = [MORE[0].min(room), MORE[1]];
        w.follow(song, open, gone);
        w.more(scale)
    }

    /// The key that makes the card longer: white while the words are there. None for a song they can't follow or that
    /// is known to have none.
    pub(super) fn song_words_key(&self, s: &Playing, cx: &mut Context<Self>) -> Option<Div> {
        let w = &self.fly.words;
        if w.key.x <= 0. {
            return None;
        }
        let lit = w.long;
        let (title, artist) = (s.title.clone(), s.artist.clone());
        let key = super::launch_form::key("song-words-key", None, "", super::launch_form::Look::Picture, Some(self.tr(if lit { "music.wordsOff" } else { "music.words" })), cx.listener(move |r, _, _, cx| {
            r.fly.words.turn(!lit);
            if !lit {
                lyrics::find(&title, &artist, true);
            }
            r.over_changed(cx);
        }));
        let ink = if lit { hsla(0., 0., 0.08, 1.) } else { hsla(0., 0., 0.96, 1.) };
        Some(no_pick(key.opacity((w.key.x / WHOLE).clamp(0., 1.)).when(lit, |d| d.bg(hsla(0., 0., 1., 0.95)).hover(|d| d.bg(hsla(0., 0., 1., 1.)))).child(icon("lyrics", 17., ink))))
    }

    /// The words, `w` wide, in the `more` the card is longer now. `card`: the one on the bar.
    pub(super) fn song_words(&mut self, card: bool, w: f32, more: f32, show: &Show, cx: &mut Context<Self>) -> Option<Div> {
        let (ty, (over, under)) = (&TYPES[card as usize], FREE[card as usize]);
        let words = &mut self.fly.words;
        if more <= 0. {
            return None;
        }
        let white = |a: f32| hsla(0., 0., 1., a);
        let full = words.full[card as usize];
        let whole = full - over - under;
        let there = sm(0.25, 0.95, more / full) * if show.gone { sm(0.55, 0.98, show.q) } else { show.part(3) } * sm(0., 1., words.seen);
        let body = match &words.face {
            Face::None => None,
            Face::Said(key) => {
                let key = *key;
                Some(div().absolute().left_0().right_0().top(px(ty.at)).text_size(px(15.)).line_height(px(ty.row)).text_color(white(0.66)).child(self.tr(key)).into_any_element())
            }
            Face::Lines(lines) => {
                if words.laid > 1 && words.hand.is_none() {
                    words.set = show.px(words.glide.x);
                    words.scroll.set_offset(point(px(0.), px(-words.set)));
                } else if words.laid == 0 {
                    words.laid = 1;
                    words.scroll.set_offset(point(px(0.), px(0.)));
                }
                let lit = words.lit.x / WHOLE;
                let lines = lines.clone();
                let mut list = div().id("song-words").w(px(w)).h(px((more - over - under).clamp(1., whole.max(1.)))).overflow_y_scroll().track_scroll(&words.scroll).scroll_fade(px(30.)).pt(px(ty.at)).pb(px((whole - ty.at - ty.row - ty.gap).max(0.)));
                for (i, l) in lines.iter().enumerate() {
                    let far = (i as f32 - lit).abs();
                    let a = if far < 1. { mix(1., 0.5, sm(0., 1., far)) } else { mix(0.5, 0.3, sm(1., 2., far)) };
                    let at = l.at;
                    list = list.child(
                        div()
                            .id(("song-line", i))
                            .flex_none()
                            .w_full()
                            .pb(px(ty.gap))
                            .text_size(px(ty.size))
                            .line_height(px(ty.row))
                            .font_weight(FontWeight::BOLD)
                            .text_color(white(a))
                            .hover(move |d| d.text_color(white(a.max(0.8))))
                            .cursor_pointer()
                            .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                            .on_click(cx.listener(move |r, _, _, cx| {
                                r.fly.words.hand = None;
                                r.change_music(cx, |m| m.sought(at));
                                cx.background_executor().spawn(async move { crate::media::seek(at) }).detach();
                                r.over_changed(cx);
                            }))
                            .map(|d| if l.words.is_empty() { d.child(div().h(px(ty.row)).flex().items_center().child(icon("music", ty.size, white(a)))) } else { d.child(l.words.clone()) }),
                    );
                }
                Some(list.into_any_element())
            }
        };
        Some(div().relative().w(px(w)).h(px(more)).overflow_hidden().opacity(there).child(div().absolute().left_0().top(px(over)).w(px(w)).h(px(whole)).children(body)))
    }
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use super::{Face, WHOLE, Words};

    /// A second without a song's words and with them: what is shown gives way to the next, never both, and comes to rest.
    #[test]
    fn one_gives_way_to_the_next() {
        let mut w = Words { open: true, seen: 1., ..Default::default() };
        w.show(Face::Said("a"));
        w.show(Face::Said("a"));
        assert!(!w.settled());
        for _ in 0..480 {
            w.step(1. / 480.);
        }
        assert!(matches!(w.face, Face::Said("a")) && w.settled());
        // (Lines are seen once their places are known.)
        w.show(Face::Lines(Arc::new(Vec::new())));
        for _ in 0..480 {
            w.step(1. / 480.);
        }
        assert!(w.seen == 0. && !w.settled());
        w.laid = 2;
        for _ in 0..480 {
            w.step(1. / 480.);
        }
        assert!(w.settled());
        // (Back before it went: it stays.)
        w.show(Face::None);
        w.show(w.face.clone());
        assert!(w.next.is_none());
    }

    #[test]
    fn longer_on_whole_pixels() {
        let mut w = Words { full: [168., 164.], ..Default::default() };
        w.grow.go(WHOLE, 0.5, 0.);
        let mut was = [0.; 2];
        for _ in 0..960 {
            w.step(1. / 480.);
            let now = w.more(1.5);
            for i in 0..2 {
                assert!((now[i] * 1.5).fract().abs() < 1e-3 || (now[i] * 1.5).fract() > 0.999);
                assert!(now[i] >= was[i]);
            }
            was = now;
        }
        assert_eq!(was, [168., 164.]);
    }
}
