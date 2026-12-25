// The controls every screen uses, one way each, as ui/src/kit.tsx is for the web page: Button, IconButton, Switch,
// Check, Badge, Segmented, Tab, the text Field and icons. A screen never draws its own button or switch.
//
// Every control is a tab stop: Tab and Shift+Tab walk them (main.rs binds the keys), Enter or Space presses the one
// that has the focus, and the focused one shows a light ring, only when the keyboard put it there.
//
// They behave as the web page's did (RobloxManager/wwwroot/app.css, "controls" and "Bloxkeep's springs"): a ground
// and an edge that ease in under the mouse instead of switching, a button that sinks when pressed and springs back
// past where it rests, a switch whose knob stretches toward where it goes and bounces into place, a text box whose
// edge lights up when you type in it. The colours and sizes are this interface's own (theme.rs).
use gpui_kit::base::motion::{Presence, Transition as Move};
use gpui_kit::component::dialog::Dialog;
use gpui_kit::component::input::{Input, InputState, Textarea, TextareaState};
// Select the Kit derive macro explicitly. Its prelude also exports GPUI's native derive.
use gpui_kit::{IntoElement, prelude::*, *};

use crate::theme::*;

// ───────────────────────── touch ─────────────────────────

/// A hover, a menu opening: there in about 0.15 s, no overshoot (app.css's --dur-2, ease).
pub const EASE: SpringConfig = SpringConfig::new(1600., 80., 1.);
/// A press going down: at once (0.07 s, ease-out).
pub const SNAP: SpringConfig = SpringConfig::new(6400., 160., 1.);
/// A press let go, a knob landing: past where it rests (about a fifth) and back, in half a second (app.css's --spring).
pub const BOUNCE: SpringConfig = SpringConfig::new(430., 17.5, 1.);
/// The same for bigger things, softer (--spring-soft: 8 % past).
pub const BOUNCE_SOFT: SpringConfig = SpringConfig::new(260., 20., 1.);

/// What the mouse is doing to a control.
#[derive(Default, Clone, Copy)]
pub struct Touch {
    pub over: bool,
    pub down: bool,
}

/// A control's touch, kept between draws under its id.
pub fn touch(id: &ElementId, window: &mut Window, cx: &mut App) -> Entity<Touch> {
    window.with_element_namespace(id.clone(), |w| w.use_keyed_state("touch", cx, |_, _| Touch::default()))
}

/// Has the control tell its touch what the mouse does.
pub fn sense(d: Stateful<Div>, st: &Entity<Touch>) -> Stateful<Div> {
    let (a, b, u, o) = (st.clone(), st.clone(), st.clone(), st.clone());
    d.on_hover(move |over, _, cx| {
        a.update(cx, |t, cx| {
            t.over = *over;
            if !*over {
                t.down = false;
            }
            cx.notify();
        })
    })
    .on_mouse_down(MouseButton::Left, move |_, _, cx| {
        b.update(cx, |t, cx| {
            t.down = true;
            cx.notify();
        })
    })
    .on_mouse_up(MouseButton::Left, move |_, _, cx| {
        u.update(cx, |t, cx| {
            t.down = false;
            cx.notify();
        })
    })
    .on_mouse_up_out(MouseButton::Left, move |_, _, cx| {
        o.update(cx, |t, cx| {
            if t.down {
                t.down = false;
                cx.notify();
            }
        })
    })
}

/// A colour part of the way from one to another (by red, green and blue: GPUI's own goes round the hues, and a grey
/// on its way to a red passed through purple).
pub fn mix(a: Hsla, b: Hsla, t: f32) -> Hsla {
    let (a, b): (Rgba, Rgba) = (a.into(), b.into());
    let t = t.clamp(0., 1.);
    let f = |x: f32, y: f32| x + (y - x) * t;
    // Blended with the alpha carried in (as CSS blends colours): a clear end lends no colour of its own. Plain
    // blending took a clear white's white along, so a ground easing from clear to a dark one flashed grey on the way.
    let alpha = f(a.a, b.a);
    if alpha <= 0. {
        return Rgba { r: f(a.r, b.r), g: f(a.g, b.g), b: f(a.b, b.b), a: 0. }.into();
    }
    let g = |x: f32, y: f32| f(x * a.a, y * b.a) / alpha;
    Rgba { r: g(a.r, b.r), g: g(a.g, b.g), b: g(a.b, b.b), a: alpha }.into()
}

/// Live glass as the ground of what floats over a page or a picture: what lies behind shows through it, bent at its
/// edge (Window::paint_drop). It goes in first, under what it holds, and that is `relative`. Every one of them costs a
/// copy of what is behind it at each frame: for what floats, a few at a time, never for a list's rows.
#[derive(Clone, Copy)]
pub struct Glassy {
    pub radius: f32,
    pub tint: Hsla,
    /// How strongly what is behind is blurred (0 a small button, 1 a panel).
    pub blur: f32,
    /// How much of a shadow it throws on what is under it.
    pub shadow: f32,
    /// A light glass, for dark words.
    pub light: bool,
    /// Painted past the box it is in (a dialog's ground, from the content the dialog clips).
    pub over: bool,
}

impl Glassy {
    /// A panel's, in the theme's own ground.
    pub fn panel(radius: f32) -> Self {
        Self { radius, tint: c(RAISED_2), blur: 1., shadow: 0.8, light: crate::theme::light(), over: false }
    }

    pub fn paint(self, b: Bounds<Pixels>, window: &mut Window) {
        let (x, y) = (f32::from(b.center().x), f32::from(b.center().y));
        let (hw, hh) = (f32::from(b.size.width) / 2., f32::from(b.size.height) / 2.);
        if hw <= 0. || hh <= 0. {
            return;
        }
        let tint = self.tint.to_rgb();
        let light = if self.light { 1. } else { 0. };
        let look = DropLook {
            at: [x, y],
            half_size: [hw, hh],
            rest_at: [x, y],
            rest_half: [0.01, 0.01],
            tint: [tint.r, tint.g, tint.b, tint.a],
            radius: self.radius.min(hw).min(hh),
            neck: 0.,
            unit: 1.,
            open: self.blur,
            off: self.shadow,
            light,
            day: if crate::theme::light() { 1. } else { 0. },
            glass: 1.,
            ..Default::default()
        };
        // BLOXKEEP_SHOT_SOLID: as before there was glass, to measure what it costs.
        #[cfg(feature = "shot")]
        let look = DropLook { glass: if std::env::var_os("BLOXKEEP_SHOT_SOLID").is_some() { 0. } else { look.glass }, ..look };
        let around = b.dilate(px(if self.shadow > 0. { 90. } else { 2. }));
        if self.over { window.paint_drop_over(around, look) } else { window.paint_drop(around, look) }
    }

    pub fn ground(self) -> AnyElement {
        canvas(|_, _, _| {}, move |b, _, window, _| self.paint(b, window)).absolute().inset_0().into_any_element()
    }
}

/// A menu's or a small panel's ground of glass, for one that opens over the page: put in first; the panel is `relative`
/// and rounded by `radius`, with no ground, edge or shadow of its own.
pub fn menu_glass(radius: f32) -> AnyElement {
    Glassy { shadow: 0.7, ..Glassy::panel(radius) }.ground()
}

/// Smoked glass for white words, in a window of its own that lets what is behind it through: near black, clearing
/// towards its foot. It draws nothing of what is behind it, so a game running there costs it nothing.
pub fn smoke_glass(radius: f32) -> AnyElement {
    smoke_drop(radius, (0., 0.), 0.)
}

/// The same being carried: `tail`: how far its glass trails behind it, drawn out as a drop is; `lift`: how much it has
/// swelled, taken hold of (0 to 1).
pub fn smoke_drop(radius: f32, tail: (f32, f32), lift: f32) -> AnyElement {
    canvas(|_, _, _| {}, move |b, _, window, _| {
        let (x, y) = (f32::from(b.center().x), f32::from(b.center().y));
        let (hw, hh) = (f32::from(b.size.width) / 2., f32::from(b.size.height) / 2.);
        if hw <= 0. || hh <= 0. {
            return;
        }
        let (hw, hh) = (hw + lift, hh + lift);
        let far = tail.0.abs().max(tail.1.abs() * 3.);
        let look = DropLook {
            at: [x, y],
            half_size: [hw, hh],
            rest_at: [x + tail.0, y + tail.1],
            rest_half: [(hw - tail.0.abs() - tail.1.abs() * 2.5).max(hh * 0.5), hh],
            tint: [0., 0., 0., 1.],
            radius: (radius + lift).min(hw).min(hh),
            neck: if far < 0.3 { 0. } else { 0.02 + 24. * (tail.1.abs() / 4.).min(1.) },
            unit: 1.,
            open: 1.,
            off: 0.42,
            light: 0.,
            day: 0.,
            glass: 2.,
            ..Default::default()
        };
        window.paint_drop(b.dilate(px(18. + far)), look)
    })
    .absolute()
    .inset_0()
    .into_any_element()
}

/// A clear lens of glass over what is already drawn in `b` (words and pictures stay sharp under it): what the mouse is on.
/// `show`: how much of it is there. It costs a copy of what is under it at each frame that is drawn.
pub fn paint_lens(b: Bounds<Pixels>, show: f32, window: &mut Window) {
    let (hw, hh) = (f32::from(b.size.width) / 2., f32::from(b.size.height) / 2.);
    if hw <= 0. || hh <= 0. || show <= 0.01 {
        return;
    }
    let at = [f32::from(b.center().x), f32::from(b.center().y)];
    let look = DropLook { at, half_size: [hw, hh], rest_at: at, rest_half: [0.01, 0.01], tint: [0., 0., 0., show.min(1.)], radius: hw.min(hh), neck: 0., unit: 1., open: 1., off: 0.3 * show.min(1.), light: 0., day: 0., glass: 3., ..Default::default() };
    window.paint_drop(b.dilate(px(12.)), look)
}

/// Quieter words on glass: `MUTED` is too pale over whatever may lie behind it.
pub fn glass_quiet() -> Hsla {
    ca(TEXT, if crate::theme::light() { 0.74 } else { 0.66 })
}

/// White words and icons on `picture_glass`, which is dark in every theme.
pub fn on_glass(a: f32) -> Hsla {
    hsla(0., 0., 1., a)
}

/// A note's or a small control's ground of dark glass over a picture, for white words.
pub fn picture_glass(radius: f32) -> AnyElement {
    Glassy { radius, tint: hsla(0., 0., 0.2, 1.), blur: 0.3, shadow: 0., light: false, over: false }.ground()
}

/// A button's ground of glass over a picture: lighter under the mouse, giving a little while it is pressed.
fn liquid_ground(radius: f32, round: bool, (rest, hot): (Hsla, Hsla), light: bool, over: bool, down: bool, give: f32) -> impl IntoElement {
    let radius = if round { 999. } else { radius };
    let back = div().absolute().inset_0().with_spring("ground", SpringAnimation::new(EASE).to(over), move |d, p| {
        d.child(Glassy { radius, tint: mix(rest, hot, p.0), blur: 0., shadow: 0., light, over: false }.ground())
    });
    div().absolute().inset_0().child(back).with_spring("sink", SpringAnimation::new(if down { SNAP } else { BOUNCE }).to(if down { 1f32 } else { 0. }), move |d, v| {
        d.top(px(v * give * 0.5)).bottom(px(v * give * 0.5)).left(px(v * give)).right(px(v * give))
    })
}

/// A control's ground: its fill and edge, easing between how it rests and how it is under the mouse, and sinking a
/// little while it is pressed (the web page's scale .96; the words stay, only the ground gives). The control puts it
/// in first, under its icon and words, and is `relative`.
fn ground(radius: f32, round: bool, (bg, hot): (Hsla, Hsla), (edge, edge_hot): (Hsla, Hsla), over: bool, down: bool, give: f32) -> impl IntoElement {
    let back = div()
        .size_full()
        .map(|d| if round { d.rounded_full() } else { d.rounded(px(radius)) })
        .border_1()
        .with_spring("ground", SpringAnimation::new(EASE).to(over), move |d, p| d.bg(mix(bg, hot, p.0)).border_color(mix(edge, edge_hot, p.0)));
    div().absolute().inset_0().child(back).with_spring("sink", SpringAnimation::new(if down { SNAP } else { BOUNCE }).to(if down { 1f32 } else { 0. }), move |d, v| {
        d.top(px(v * give * 0.5)).bottom(px(v * give * 0.5)).left(px(v * give)).right(px(v * give))
    })
}

/// Keep both lines under a game cover legible over a scene, including when panels are transparent.
/// The backing starts behind the cover's lower corners so it never covers the art or its hover clip.
pub struct GameCaption {
    pub ground: Option<Hsla>,
    pub inset: f32,
    pub secondary: Hsla,
}

impl GameCaption {
    pub fn new() -> Self {
        if backdrop().is_none() {
            return Self { ground: None, inset: 0., secondary: c(MUTED) };
        }
        let ground = Hsla { a: if light() { 0.91 } else { 0.84 }, ..solid_panel() };
        Self { ground: Some(ground), inset: 10., secondary: on_picture(0.88) }
    }

    pub fn tile(&self, id: impl Into<ElementId>, art_h: f32, pad: f32) -> Hot {
        let tile = hot(id);
        let Some(ground) = self.ground else { return tile };
        tile.relative().text_color(on_picture(1.)).child(
            div().absolute().top(px(pad + art_h - R_L)).left(px(pad)).right(px(pad))
                .bottom(px((pad - 2.).max(0.))).rounded_b(px(R_L)).bg(ground),
        )
    }

    /// The same backing for a tile that isn't pressed (a thing's picture, its name and price under it): its lines
    /// keep `inset` from the backing's sides, and the picture on top keeps the tile's whole width (`bleed`).
    pub fn frame(&self, d: Div, art_h: f32) -> Div {
        let Some(ground) = self.ground else { return d };
        d.relative().px(px(self.inset)).text_color(on_picture(1.)).child(
            div().absolute().top(px(art_h - R_L)).left_0().right_0().bottom_0().rounded_b(px(R_L)).bg(ground),
        )
    }

    /// How far the picture of a [`frame`](Self::frame) reaches past its lines' inset, to stand the tile's full width.
    pub fn bleed(&self) -> f32 {
        if self.ground.is_some() { -self.inset } else { 0. }
    }

    // Share the space above the text with the bottom edge without changing the grid's row height.
    pub fn gap(&self, plain: f32) -> f32 {
        if self.ground.is_some() { 6. } else { plain }
    }
}

/// A game's tile as one block: the game's picture to the block's edges at the top, its name and figures under it on
/// the game's own colour (its picture's main colour, kept dark, so the words are white on every theme). `tone` is the
/// picture's colour (images::tone); none yet: a neutral dark. The block's corners clip the picture. Under the mouse its
/// ground lightens and it stays in its place: raised, it stood out of its row's line as if it were another size.
pub fn game_block(id: impl Into<ElementId>, tone: Option<u32>) -> Hot {
    let ground = game_ground(tone);
    let over = Hsla { l: ground.l + 0.05, ..ground };
    hot(id).tones(ground, over).rounded(px(GAME_R)).overflow_hidden().text_color(GAME_INK)
}

pub const GAME_R: f32 = 12.;
pub const GAME_INK: Hsla = Hsla { h: 0., s: 0., l: 1., a: 1. };
/// The figures' words on a game block.
pub const GAME_INK_2: Hsla = Hsla { h: 0., s: 0., l: 1., a: 0.78 };
/// The words' room on a game block: from its sides, above the name, below the last line.
pub const GAME_PAD_X: f32 = 11.;
pub const GAME_PAD_TOP: f32 = 9.;
pub const GAME_PAD_BOTTOM: f32 = 11.;

/// A game block's ground: the picture's hue at a fixed dark lightness and a fixed colourfulness (a grey picture stays
/// grey), so every game's block is as dark as the next.
pub fn game_ground(tone: Option<u32>) -> Hsla {
    match tone {
        Some(t) => {
            let h = c(t);
            Hsla { h: h.h, s: if h.s < 0.08 { h.s } else { 0.45 }, l: 0.21, a: 1. }
        }
        None => Hsla { h: 0., s: 0., l: 0.18, a: 1. },
    }
}

/// Anything else you point at and press (a row, a pill, a card, a menu's line): a div whose ground eases in under the
/// mouse and deepens while pressed, a tab stop like every control. Styled and given children and clicks as a div is.
#[derive(IntoElement)]
pub struct Hot {
    id: ElementId,
    base: Stateful<Div>,
    rest: Hsla,
    over: Hsla,
    down: Hsla,
    edge: Option<(Hsla, Hsla)>,
    /// How far it rises under the mouse, and how far off its place it stands now (kit::cascade moves it in).
    lift: f32,
    stationary: bool,
    offset: f32,
    /// A glass block's (`hot_block`), shared with its pane.
    glass: Option<std::rc::Rc<Glass>>,
    /// A ring over its edge (picked, in trouble) and its corners' radius: drawn on the block itself, so it rises with
    /// it under the mouse (a ring left on the base below showed the block's edge and the ring apart).
    ring: Option<(Hsla, f32)>,
}

/// What a pressable glass block tells its pane as it is drawn: how far under the mouse it is (0 to 2), and its plain
/// ground at rest and under the mouse (`Hot::tones`), for where it isn't on the page (scene::on_page).
struct Glass {
    level: std::cell::Cell<f32>,
    plain: std::cell::Cell<(Hsla, Hsla)>,
}

/// `hot` for a block (a card, a tile). With glass on the blocks only (theme::glass_blocks) its ground is the glass,
/// brightening under the mouse, and its edge a light one unless `edge` gives another; `radius` is its corners'.
pub fn hot_block(id: impl Into<ElementId>, radius: f32) -> Hot {
    let mut it = hot(id);
    if !crate::theme::glass_blocks() {
        return it;
    }
    let ground = block_ground();
    let glass = std::rc::Rc::new(Glass { level: std::cell::Cell::new(0.), plain: std::cell::Cell::new((ground, mix(ground, c(TEXT), 0.05))) });
    let clear = ca(WHITE, 0.);
    (it.rest, it.over, it.down, it.edge, it.glass) = (clear, clear, clear, Some(glass_edge()), Some(glass.clone()));
    let (rest, over) = glass_panes();
    it.relative().child(crate::scene::frost_lazy(Corners::all(px(radius - 1.)), move |on_page| {
        let (a, b) = if on_page { (rest, over) } else { glass.plain.get() };
        mix(a, b, glass.level.get().clamp(0., 1.))
    }))
}

/// See [`Hot`]. It rests clear and takes the page's hover and pressed tints (app.css's --hover and --active).
pub fn hot(id: impl Into<ElementId>) -> Hot {
    let id = id.into();
    Hot { base: focusable(div().id(id.clone())), id, rest: ca(WHITE, 0.), over: ca(WHITE, 0.06), down: ca(WHITE, 0.09), edge: None, lift: 0., stationary: false, offset: 0., glass: None, ring: None }
}

/// The same for something you only point at (a row with its own buttons): its ground eases, but it is no tab stop
/// and takes no ring.
pub fn hover_only(id: impl Into<ElementId>) -> Hot {
    let id = id.into();
    Hot { base: div().id(id.clone()), id, rest: ca(WHITE, 0.), over: ca(WHITE, 0.06), down: ca(WHITE, 0.06), edge: None, lift: 0., stationary: false, offset: 0., glass: None, ring: None }
}

impl Hot {
    /// Its ground at rest and under the mouse (pressed: a step further the same way).
    pub fn tones(mut self, rest: Hsla, over: Hsla) -> Self {
        // (A glass block: the glass is its ground; these are kept for where it isn't on the page.)
        if let Some(glass) = &self.glass {
            glass.plain.set((rest, over));
            return self;
        }
        self.down = mix(rest, over, 1.) ;
        self.down.a = (over.a + (over.a - rest.a) * 0.5).clamp(0., 1.);
        self.rest = rest;
        self.over = over;
        self
    }
    /// An edge that eases with the ground (a card's hairline brightening). The div needs a border width.
    pub fn edge(mut self, rest: Hsla, over: Hsla) -> Self {
        self.edge = Some((rest, over));
        self
    }
    /// Keep the hitbox under the pointer, even at the edge of a sprung card.
    /// Tint, border and glass still ease on hover and press.
    pub fn stationary(mut self) -> Self {
        self.stationary = true;
        self
    }
    /// It rises this far under the mouse (the web page's tiles and game cards: translateY(-2px), -3px). A tile that
    /// rises takes no tint of its own (unless `tones` gives one after): a tinted block behind a picture's caption read
    /// as a base under it.
    pub fn lift(mut self, by: f32) -> Self {
        self.lift = by;
        if self.over == ca(WHITE, 0.06) {
            (self.rest, self.over, self.down) = (ca(WHITE, 0.), ca(WHITE, 0.), ca(WHITE, 0.));
        }
        self
    }
    /// A ring over its edge in a colour (`ring_for`: picked, in trouble), `radius` its corners'. None: no ring.
    pub fn ring(mut self, col: Option<Hsla>, radius: f32) -> Self {
        self.ring = col.map(|c| (c, radius));
        self
    }
    /// It stands this far below its place now (a move in, driven from outside).
    pub fn offset(mut self, y: f32) -> Self {
        self.offset = y;
        self
    }
}

impl Styled for Hot {
    fn style(&mut self) -> &mut StyleRefinement {
        self.base.style()
    }
}

impl InteractiveElement for Hot {
    fn interactivity(&mut self) -> &mut Interactivity {
        self.base.interactivity()
    }
}

impl StatefulInteractiveElement for Hot {}

impl ParentElement for Hot {
    fn extend(&mut self, elements: impl IntoIterator<Item = AnyElement>) {
        self.base.extend(elements)
    }
}

impl RenderOnce for Hot {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let st = touch(&self.id, window, cx);
        let Touch { over, down } = *st.read(cx);
        let (rest, hot, deep, edge, lift, offset) = (self.rest, self.over, self.down, self.edge, self.lift, self.offset);
        let glass = self.glass;
        let stationary = self.stationary;
        let base = match self.ring {
            Some((col, radius)) => self.base.relative().child(div().absolute().top_0().left_0().right_0().bottom_0().rounded(px(radius)).border_2().border_color(col)),
            None => self.base,
        };
        // One spring for both: 0 at rest, 1 under the mouse, 2 pressed.
        sense(base, &st).with_spring(self.id, SpringAnimation::new(if down { SNAP } else { EASE }).to(if down { 2f32 } else if over { 1. } else { 0. }), move |d, v| {
            // Under the mouse it rises by its lift; pressed, it gives a little (the web page's translateY(1px)).
            if let Some(glass) = &glass {
                glass.level.set(v);
            }
            let d = d.top(px(if stationary { offset } else { offset - lift * v.clamp(0., 1.) + (v - 1.).max(0.) * 1.5 }));
            let d = d.bg(if v <= 1. { mix(rest, hot, v) } else { mix(hot, deep, v - 1.) });
            match edge {
                Some((a, b)) => d.border_color(mix(a, b, v)),
                None => d,
            }
        })
    }
}

type Click = Box<dyn Fn(&ClickEvent, &mut Window, &mut App) + 'static>;
type Toggle = Box<dyn Fn(&bool, &mut Window, &mut App) + 'static>;

/// One of Bloxkeep's icons (assets/icons), in a colour.
pub fn icon(name: &str, size: f32, color: Hsla) -> Svg {
    svg().path(icon_file(name)).size(px(size)).flex_none().text_color(color)
}

/// The file `icon` draws for `name`: Bloxkeep's own drawing of it when it has one, both its layers in the one colour
/// (see `icon2`).
fn icon_file(name: &str) -> SharedString {
    SharedString::from(if rich() && crate::duo_icons::DUO.contains(&name) { format!("icons/duo/{name}.full.svg") } else { format!("icons/{name}.svg") })
}

/// Bloxkeep's rounded icon family: the silhouette in `base`, a functional detail in `accent`.
/// Shared signs and other companies' marks use their existing drawing in `base`.
pub fn icon2(name: &str, size: f32, base: Hsla, accent: Hsla) -> Div {
    let duo = if name == "starFill" { "star" } else { name };
    let frame = div().size(px(size)).flex_none().relative();
    if !rich() || !crate::duo_icons::DUO.contains(&duo) {
        return frame.child(icon(name, size, base));
    }
    let layer = |file: String, col: Hsla| svg().path(SharedString::from(file)).size(px(size)).absolute().top_0().left_0().text_color(col);
    frame.child(layer(format!("icons/duo/{duo}.svg"), base)).child(layer(format!("icons/duo/{duo}.a.svg"), accent))
}

/// "ROBLOX" as Roblox writes it (its tilted square for the first O), `h` high, in a colour: the Roblox part's title.
pub fn roblox_word(h: f32, color: Hsla) -> Svg {
    svg().path("icons/roblox-word.svg").h(px(h)).w(px(h * 5.14)).flex_none().text_color(color)
}

/// The keyboard's ring: a hairline that is there all along (clear), so showing it moves nothing.
pub fn focusable(d: Stateful<Div>) -> Stateful<Div> {
    d.tab_index(0).border_1().border_color(ca(WHITE, 0.)).focus_visible(|s| s.border_color(ca(TEXT, 0.75)))
}

/// What a button does, in words: icon-only buttons say it here.
pub struct Tip(pub SharedString);

thread_local! {
    /// The tip drawn last, whether it came in warm (another was on screen a moment before it: no fade then) and when
    /// it was last drawn.
    static TIP_LAST: std::cell::RefCell<Option<(SharedString, bool, std::time::Instant)>> = const { std::cell::RefCell::new(None) };
}

impl Render for Tip {
    fn render(&mut self, window: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        // Moving along a row of buttons, each tip shows at once (GPUI's warm tooltips) and without a fade; the first
        // fades in.
        let warm = TIP_LAST.with(|l| {
            let mut l = l.borrow_mut();
            let now = std::time::Instant::now();
            let warm = match l.as_ref() {
                Some((text, warm, _)) if *text == self.0 => *warm,
                Some((_, _, drawn)) => drawn.elapsed() < std::time::Duration::from_millis(300),
                None => false,
            };
            *l = Some((self.0.clone(), warm, now));
            warm
        });
        let tip = div()
            .max_w(px(340.).min((window.viewport_size().width - px(16.)).max(px(1.))))
            .whitespace_normal()
            .px(px(11.)).py(px(7.)).rounded(px(R_M))
            .shadow(menu_shadow(0.48)).bg(c(RAISED_2))
            .border_1()
            .border_color(c(LINE))
            .font(ui_font())
            .text_size(px(T_S))
            .text_color(c(TEXT))
            .child(self.0.clone());
        if warm || !motion_allowed() {
            tip.into_any_element()
        } else {
            tip.with_animation("tip", Animation::new(std::time::Duration::from_millis(110)), |d, t| d.opacity(t)).into_any_element()
        }
    }
}

fn with_tip(d: Stateful<Div>, tip: Option<SharedString>) -> Stateful<Div> {
    match tip {
        Some(t) => d.tooltip(move |_, cx| cx.new(|_| Tip(t.clone())).into()),
        None => d,
    }
}

#[derive(Clone, Copy, PartialEq)]
pub enum Kind {
    /// The one main action of a place: the face yellow.
    Primary,
    /// Every other button: a step above what it sits on.
    Ghost,
    /// Text only, for small acts in a row's end and "See all".
    Quiet,
    /// Deletes or stops something for good.
    Danger,
    /// Something that asks for you now (Rejoin on a dropped account): the warning orange, faint.
    Tint,
    /// Smoked glass beside a main one on a hero: a shade darker than what it stands on, with a hairline of light (Apple's
    /// dark glass); white glass there read a muddy grey on Sunset's purple.
    Smoke,
}

#[derive(IntoElement)]
pub struct Button {
    id: ElementId,
    label: SharedString,
    kind: Kind,
    icon: Option<&'static str>,
    icon_end: Option<&'static str>,
    lead: Option<AnyElement>,
    small: bool,
    big: bool,
    /// The hero's acts: taller than `big`, their words larger.
    hero: bool,
    pill: bool,
    wide: bool,
    disabled: bool,
    tip: Option<SharedString>,
    on_click: Option<Click>,
}

impl Button {
    pub fn new(id: impl Into<ElementId>, label: impl Into<SharedString>) -> Self {
        Self {
            id: id.into(),
            label: label.into(),
            kind: Kind::Ghost,
            icon: None,
            icon_end: None,
            lead: None,
            small: false,
            big: false,
            hero: false,
            pill: false,
            wide: false,
            disabled: false,
            tip: None,
            on_click: None,
        }
    }
    /// As wide as the row it stands in (a card's one act across its foot, as Roblox's event tiles have Join).
    pub fn wide(mut self) -> Self {
        self.wide = true;
        self
    }
    /// What it does in more words, under the mouse (none for empty words).
    pub fn tip(mut self, t: impl Into<SharedString>) -> Self {
        self.tip = Some(t.into()).filter(|t| !t.is_empty());
        self
    }
    pub fn primary(mut self) -> Self {
        self.kind = Kind::Primary;
        self
    }
    pub fn quiet(mut self) -> Self {
        self.kind = Kind::Quiet;
        self
    }
    pub fn tint(mut self) -> Self {
        self.kind = Kind::Tint;
        self
    }
    pub fn smoke(mut self) -> Self {
        self.kind = Kind::Smoke;
        self
    }
    /// Round ends, as a hero's buttons (Steam's redesigned library hero, dribbble.com/shots/26698011).
    pub fn pill(mut self) -> Self {
        self.pill = true;
        self
    }
    pub fn danger(mut self) -> Self {
        self.kind = Kind::Danger;
        self
    }
    pub fn icon(mut self, name: &'static str) -> Self {
        self.icon = Some(name);
        self
    }
    /// A picture before the words, in place of an icon (a game's own stat mark: "Ranked by" with the coin).
    pub fn lead(mut self, e: impl IntoElement) -> Self {
        self.lead = Some(e.into_any_element());
        self
    }
    /// An icon after the words ("See all ›").
    pub fn icon_end(mut self, name: &'static str) -> Self {
        self.icon_end = Some(name);
        self
    }
    pub fn small(mut self) -> Self {
        self.small = true;
        self
    }
    /// The main acts of a stage or a banner.
    pub fn big(mut self) -> Self {
        self.big = true;
        self
    }
    /// The acts on Home's hero, a step over `big`. With no words (`hero_w` found no room for them) a round button of
    /// its icon alone, its words its tip.
    pub fn hero(mut self) -> Self {
        self.big = true;
        self.hero = true;
        self
    }
    pub fn disabled(mut self, d: bool) -> Self {
        self.disabled = d;
        self
    }
    pub fn on_click(mut self, f: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static) -> Self {
        self.on_click = Some(Box::new(f));
        self
    }
}

impl RenderOnce for Button {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let st = touch(&self.id, window, cx);
        let Touch { over, down } = *st.read(cx);
        let live = !self.disabled;
        // Its ground and edge, at rest and under the mouse, and its words.
        let (bg, edge, fg) = match self.kind {
            Kind::Primary => ((c(FACE), c(FACE_HI)), (ca(FACE, 0.), ca(FACE, 0.)), c(INK)),
            Kind::Ghost => ((c(RAISED), c(RAISED_2)), (ca(WHITE, 0.08), ca(WHITE, 0.17)), c(TEXT)),
            Kind::Quiet => ((ca(WHITE, 0.), ca(WHITE, 0.07)), (ca(WHITE, 0.), ca(WHITE, 0.)), if over && live { c(TEXT) } else { c(TEXT_2) }),
            Kind::Danger => ((ca(BAD, 0.12), ca(BAD, 0.22)), (ca(BAD, 0.32), ca(BAD, 0.45)), c(BAD)),
            Kind::Tint => ((ca(WARN, 0.16), ca(WARN, 0.26)), (ca(WARN, 0.), ca(WARN, 0.)), c(WARN)),
            Kind::Smoke if crate::theme::light() => ((c(RAISED), c(RAISED_2)), (ca(WHITE, 0.), ca(WHITE, 0.)), on_picture(1.)),
            Kind::Smoke => ((hsla(0., 0., 0.2, 1.), hsla(0., 0., 0.34, 1.)), (ca(WHITE, 0.), ca(WHITE, 0.)), on_picture(1.)),
        };
        let h = if self.small { H_M } else if self.hero || self.big { H_XL } else { H_L };
        let bare = self.label.is_empty() && self.icon.is_some();
        let block = matches!(self.kind, Kind::Primary);
        let key = self.id.clone();
        let size = if self.small { 14. } else if self.hero { 18. } else { 16. };
        let radius = if self.small { R_S } else { R_M };
        let mut b = focusable(div().id(self.id))
            .relative()
            .h(px(h))
            .px(px(if bare { 0. } else if self.small { 10. } else if self.hero { 24. } else if self.big { 20. } else { 14. }))
            .when(bare, |d| d.w(px(h)))
            .flex_none()
            .when(self.wide, |d| d.flex_1().min_w_0())
            .flex()
            .items_center()
            .justify_center()
            .gap(px(if self.small { 6. } else { 8. }))
            .map(|d| if self.pill { d.rounded_full() } else { d.rounded(px(radius + 1.)) })
            .text_color(fg)
            .text_size(px(if self.hero { T_SEC } else if self.big { T_H } else if self.small { T_S } else { T_M }))
            .font_weight(FontWeight::SEMIBOLD)
            .whitespace_nowrap()
            .map(|d| match self.kind {
                Kind::Smoke => d.child(liquid_ground(radius, self.pill, bg, crate::theme::light(), over && live, down && live, 1.6)),
                _ => d.child(ground(radius, self.pill, bg, edge, over && live, down && live, 1.6)),
            })
            .when_some(self.lead, |d, e| d.child(e))
            .when_some(self.icon, |d, i| d.child(icon(i, size, fg)))
            // (An icon alone has no words after it: an empty one still took the row's gap, and pushed the icon left.)
            .when(!self.label.is_empty(), |d| d.child(self.label))
            .when_some(self.icon_end, |d, i| d.child(icon(i, size - 2., fg)));
        if let Some(t) = self.tip {
            b = b.tooltip(move |_, cx| cx.new(|_| Tip(t.clone())).into());
        }
        if self.disabled {
            // (Greyed, a press on it is still on it: not on the card it sits in.)
            b = b.opacity(0.45).on_click(|_, _, cx| cx.stop_propagation());
        } else {
            b = sense(b, &st).cursor_pointer();
            // (A press on a button is the button's alone: not also a press on what it lies over, a picture that opens
            // its game under a ×, or the card it sits in.)
            if let Some(f) = self.on_click {
                b = b.on_click(move |e, w, cx| {
                    cx.stop_propagation();
                    f(e, w, cx)
                });
            }
        }
        // Flat, every kind: the raised yellow block on a darker base was taken out. The press still shows through
        // `ground`.
        let _ = (block, key);
        b.into_any_element()
    }
}

/// How wide a `Button::hero` is with `label` (its padding, its icon and the gap, its words).
pub fn hero_w(cx: &App, label: &str) -> f32 {
    48. + 18. + 8. + text_w(cx, label, T_SEC, true)
}

/// How wide `s` is drawn in the page's font at `size`.
pub fn text_w(cx: &App, s: &str, size: f32, bold: bool) -> f32 {
    if s.is_empty() {
        return 0.;
    }
    let mut f = gpui_kit::font(font_name());
    if bold {
        f.weight = FontWeight::BOLD;
    }
    let ts = cx.text_system();
    let id = ts.resolve_font(&f);
    s.chars().map(|ch| f32::from(ts.layout_width(id, px(size), ch))).sum::<f32>().ceil()
}

/// A square (or round) button with an icon only; `tip` says what it does, under the mouse.
#[derive(IntoElement)]
pub struct IconButton {
    id: ElementId,
    icon: &'static str,
    size: f32,
    on: bool,
    selected: bool,
    filled: bool,
    primary: bool,
    glass: bool,
    plate: bool,
    round: bool,
    off: bool,
    busy: bool,
    /// What its icon moves for, and how (icon_play.rs).
    plays: Option<(SharedString, crate::icon_play::Move)>,
    tip: Option<SharedString>,
    on_click: Option<Click>,
}

impl IconButton {
    /// Its icon moves so when `name` happens (icon_play::start).
    pub fn plays(mut self, name: impl Into<SharedString>, m: crate::icon_play::Move) -> Self {
        self.plays = Some((name.into(), m));
        self
    }

    /// No tip while `open` (its menu is open: the tip would sit over the menu).
    pub fn when_open_no_tip(self, open: bool) -> Self {
        if open { self.no_tip() } else { self }
    }

    /// No tip (while its menu is open: the tip would sit over the menu).
    pub fn no_tip(mut self) -> Self {
        self.tip = None;
        self
    }

    pub fn new(id: impl Into<ElementId>, icon: &'static str) -> Self {
        Self {
            id: id.into(),
            icon,
            size: H_M,
            on: false,
            selected: false,
            filled: false,
            primary: false,
            glass: false,
            plate: false,
            round: false,
            off: false,
            busy: false,
            plays: None,
            tip: None,
            on_click: None,
        }
    }
    /// What it started is under way: its icon turns, and it takes no press until that is done (the web page's
    /// .icon-btn.busy).
    pub fn busy(mut self, b: bool) -> Self {
        self.busy = b;
        self
    }
    pub fn size(mut self, s: f32) -> Self {
        self.size = s;
        self
    }
    pub fn on(mut self, on: bool) -> Self {
        self.on = on;
        self
    }
    /// The place you're on, in the rail: a faint yellow square and a yellow icon.
    pub fn selected(mut self, s: bool) -> Self {
        self.selected = s;
        self
    }
    /// Over a picture: a dark see-through square.
    pub fn glass(mut self) -> Self {
        self.glass = true;
        self
    }
    /// Over a picture in a list of many: `glass`'s place taken by a plain see-through square, which costs nothing.
    pub fn plate(mut self) -> Self {
        self.plate = true;
        self
    }
    /// Round instead of square (a preset's Run).
    pub fn round(mut self) -> Self {
        self.round = true;
        self
    }
    /// Greyed and deaf (Back with nowhere to go back to).
    pub fn disabled(mut self, off: bool) -> Self {
        self.off = off;
        self
    }
    /// On a raised square even when the mouse isn't over it.
    pub fn filled(mut self) -> Self {
        self.filled = true;
        self
    }
    /// In the main button's yellow: the arrow half of a split button (Add account ▾), as `Button::primary`.
    pub fn primary(mut self) -> Self {
        self.primary = true;
        self
    }
    pub fn tip(mut self, t: impl Into<SharedString>) -> Self {
        self.tip = Some(t.into());
        self
    }
    pub fn on_click(mut self, f: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static) -> Self {
        self.on_click = Some(Box::new(f));
        self
    }
}

impl RenderOnce for IconButton {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let st = touch(&self.id, window, cx);
        let Touch { over, down } = *st.read(cx);
        let live = !self.off && !self.busy;
        let fg = if self.off {
            c(DIM)
        } else if self.primary {
            c(INK)
        } else if self.selected || self.on || self.glass || self.plate || self.filled || over {
            c(TEXT)
        } else {
            c(TEXT_2)
        };
        let clear = ca(WHITE, 0.);
        // (The place you're on: its mark is a layer of its own, below.)
        let (bg, edge) = if self.selected {
            ((clear, clear), (clear, clear))
        } else if self.primary {
            ((c(FACE), c(FACE_HI)), (clear, clear))
        } else if self.glass {
            ((c(RAISED), c(RAISED_2)), (clear, clear))
        } else if self.plate {
            ((ca(GROUND, 0.55), ca(GROUND, 0.75)), (ca(WHITE, 0.12), ca(WHITE, 0.22)))
        } else if self.filled {
            ((c(RAISED_2), ca(WHITE, 0.16)), (clear, clear))
        } else if self.on {
            ((c(RAISED), c(RAISED_2)), (clear, clear))
        } else {
            ((clear, ca(WHITE, 0.07)), (clear, clear))
        };
        let radius = if self.size >= 40. { R_L } else { R_M };
        let d = focusable(div().id(self.id))
            .relative()
            .size(px(self.size))
            .flex_none()
            .flex()
            .items_center()
            .justify_center()
            .when(self.round, |d| d.rounded_full())
            .when(!self.round, |d| d.rounded(px(radius + 1.)))
            // (The web page's icon buttons give more than its buttons: scale .88.) The mark of the place you're on grows in
            // on the spring and shrinks away when you leave (nav-bar). (A quiet tile, not the face colour: the yellow is
            // kept for the one main action of a place.)
            .child(div().absolute().rounded(px(radius)).bg(ca(TEXT, 0.12)).with_spring("here", SpringAnimation::new(BOUNCE).to(self.selected), |d, p| {
                let k = p.0.max(0.);
                d.inset(px((1. - k) * 9.)).opacity(k.min(1.))
            }))
            .map(|d| {
                let give = (self.size * 0.055).max(1.4);
                if self.glass && !self.selected && !self.primary {
                    d.child(liquid_ground(radius, self.round, bg, crate::theme::light(), over && live, down && live, give))
                } else {
                    d.child(ground(radius, self.round, bg, edge, over && live, down && live, give))
                }
            })
            .map(|d| {
                let size = (self.size * 0.48).round().min(20.);
                let accent = if self.selected { c(FACE) } else { fg };
                match self.plays {
                    _ if self.busy => d.child(spinner(size, fg)),
                    Some((name, m)) if rich() => d.child(crate::icon_play::icon(name, m, size, fg, accent)),
                    _ => d.child(icon2(self.icon, size, fg, accent)),
                }
            })
            .when(live, |d| sense(d, &st).cursor_pointer());
        // (Its press is its own, as a Button's: not also one on the picture or card under it.)
        with_tip(d, self.tip).when(!live, |d| d.on_click(|_, _, cx| cx.stop_propagation())).when_some(self.on_click.filter(|_| live), |d, f| {
            d.on_click(move |e, w, cx| {
                cx.stop_propagation();
                f(e, w, cx)
            })
        })
    }
}

#[derive(IntoElement)]
pub struct Switch {
    id: ElementId,
    on: bool,
    disabled: bool,
    small: bool,
    on_toggle: Option<Toggle>,
}

impl Switch {
    pub fn new(id: impl Into<ElementId>, on: bool) -> Self {
        Self { id: id.into(), on, disabled: false, small: false, on_toggle: None }
    }
    /// The status bar's: 30×18 and on in the words' own light, not the accent (the one yellow is the page's main action).
    pub fn small(mut self) -> Self {
        self.small = true;
        self
    }
    pub fn disabled(mut self, d: bool) -> Self {
        self.disabled = d;
        self
    }
    pub fn on_toggle(mut self, f: impl Fn(&bool, &mut Window, &mut App) + 'static) -> Self {
        self.on_toggle = Some(Box::new(f));
        self
    }
}

impl RenderOnce for Switch {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let on = self.on;
        let st = touch(&self.id, window, cx);
        let Touch { over, down } = *st.read(cx);
        let live = !self.disabled;
        let down = down && live;
        // The track is 42×24 with a 16 px knob (app.css .switch); the box around it is what takes the press and the ring. The knob
        // slides with a spring and, while pressed, stretches toward the side it will go to.
        let small = self.small;
        let (w, h, k) = if small { (30., 18., 12.) } else { (42., 24., 16.) };
        let travel = w - k - 8.;
        let stretch = if small { 3. } else { 5. };
        let lit = c(FACE);
        let knob = div().absolute().top_0().h(px(k)).rounded_full().with_spring("knob", SpringAnimation::new(if down { SNAP } else { BOUNCE }).to(if down { 1f32 } else { 0. }), move |d, v| {
            let grow = (v * stretch).max(-2.);
            d.w(px(k + grow)).left(px(if on { -grow } else { 0. })).bg(if on { c(INK) } else { c(KNOB) })
        });
        let slide = div().absolute().top(px((h - k) / 2. - 1.)).size(px(k)).child(knob).with_spring("slide", SpringAnimation::new(BOUNCE).to(on), move |d, p| d.left(px(3. + travel * p.0.clamp(-0.1, 1.1))));
        let track = div()
            .relative()
            .w(px(w))
            .h(px(h))
            .rounded_full()
            .border_1()
            .child(slide)
            .with_spring("track", SpringAnimation::new(EASE).to(on), move |d, p| {
                let off = if over && live { ca(WHITE, 0.2) } else { c(RAISED_2) };
                d.bg(mix(off, lit, p.0)).border_color(mix(ca(TEXT, 0.3), ca(WHITE, 0.), p.0))
            });
        focusable(div().id(self.id))
            // (Its track ends where the buttons above and below it end, not its press room.)
            .when(!small, |d| d.mr(px(-3.)))
            .p(px(3.))
            .rounded_full()
            .flex_none()
            .child(track)
            .when(self.disabled, |d| d.opacity(0.45))
            .when(live, |d| sense(d, &st).cursor_pointer().when_some(self.on_toggle, |d, f| d.on_click(move |_, w, cx| f(&!on, w, cx))))
    }
}

#[derive(IntoElement)]
pub struct Check {
    id: ElementId,
    checked: bool,
    label: Option<SharedString>,
    sub: Option<SharedString>,
    on_toggle: Option<Toggle>,
}

impl Check {
    pub fn new(id: impl Into<ElementId>, checked: bool) -> Self {
        Self { id: id.into(), checked, label: None, sub: None, on_toggle: None }
    }
    /// A quiet second line under the label (an account's @name). With one, each line stays on one line, cut with …
    /// where it runs out of room (a tick list of accounts in narrow cells).
    pub fn sub(mut self, s: impl Into<SharedString>) -> Self {
        self.sub = Some(s.into());
        self
    }
    pub fn label(mut self, l: impl Into<SharedString>) -> Self {
        self.label = Some(l.into());
        self
    }
    pub fn on_toggle(mut self, f: impl Fn(&bool, &mut Window, &mut App) + 'static) -> Self {
        self.on_toggle = Some(Box::new(f));
        self
    }
}

impl RenderOnce for Check {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let checked = self.checked;
        let st = touch(&self.id, window, cx);
        let over = st.read(cx).over;
        // The web page's tick box (app.css input[type=checkbox]): a dark box with a clear edge, filled with the
        // on-colour (its accent green) and a dark tick once ticked. The box fills as it is ticked, and the tick pops in
        // past its size and settles.
        let tick = icon("check", 12., c(INK)).with_spring("tick", SpringAnimation::new(BOUNCE).to(checked), |s, p| {
            let k = p.0.max(0.);
            s.with_transformation(Transformation::scale(size(k, k)))
        });
        let bx = div()
            .size(px(17.))
            .mt(px(1.))
            .flex_none()
            .flex()
            .items_center()
            .justify_center()
            .rounded(px(R_XS))
            .border_1()
            .child(tick)
            .with_spring("box", SpringAnimation::new(EASE).to(checked), move |d, p| {
                d.bg(mix(c(INSET), c(OK), p.0)).border_color(mix(if over { ca(TEXT, 0.6) } else { ca(TEXT, 0.38) }, c(OK), p.0))
            });
        let (label, sub) = (self.label, self.sub);
        let alone = if sub.is_none() { label.clone() } else { None };
        // A label wraps in the room it has (a long one under a dialog's edge), its first line beside the box.
        sense(focusable(div().id(self.id)), &st)
            .px(px(2.))
            .min_w_0()
            .rounded(px(R_S))
            .flex()
            .items_start()
            .gap(px(9.))
            .cursor_pointer()
            .child(bx)
            .when_some(alone, |d, l| d.child(div().min_w_0().flex_1().text_size(px(T_M)).line_height(px(19.)).text_color(if over { c(TEXT) } else { c(TEXT_2) }).child(l)))
            .when_some(sub, |d, sub| {
                d.child(
                    div()
                        .min_w_0()
                        .flex_1()
                        .flex()
                        .flex_col()
                        .when_some(label, |d, l| d.child(div().truncate().text_size(px(T_M)).line_height(px(19.)).text_color(if over { c(TEXT) } else { c(TEXT_2) }).child(l)))
                        .child(div().truncate().text_size(px(T_S)).line_height(px(16.)).text_color(c(MUTED)).child(sub)),
                )
            })
            .when_some(self.on_toggle, |d, f| d.on_click(move |_, w, cx| f(&!checked, w, cx)))
    }
}

/// The mark of a picked thing (a row, a tile, a menu item): a solid yellow square with a dark tick, `size` across. One
/// place for it: five were drawn by hand at four sizes and three corner rounds.
pub fn tick_mark(size: f32) -> Div {
    div().size(px(size)).flex_none().rounded(px((size * 0.3).round())).bg(c(FACE)).flex().items_center().justify_center().child(icon("check", (size * 0.64).round(), c(INK)))
}

#[derive(Clone, Copy)]
pub enum Tone {
    Ok,
    Warn,
    Bad,
    Muted,
}

/// A small state word: "Playing", "Dropped"…
pub fn badge(text: impl Into<SharedString>, tone: Tone) -> Div {
    let col = match tone {
        Tone::Ok => OK,
        Tone::Warn => WARN,
        Tone::Bad => BAD,
        Tone::Muted => TEXT_2,
    };
    // The word in its colour, no dot before it; only trouble gets a ground of its own (a tinted pill on every state
    // read as a row of stickers, and nothing stood out).
    let bad = matches!(tone, Tone::Bad);
    div()
        .h(px(22.))
        .flex()
        .items_center()
        .gap(px(6.))
        .text_color(c(col))
        .text_size(px(T_S))
        .font_weight(FontWeight::SEMIBOLD)
        .when(bad, |d| d.px(px(9.)).rounded_full().bg(ca(col, 0.14)))
        .child(text.into())
}

/// A row of choices, one of them chosen: a two-way view switch.
#[derive(IntoElement)]
pub struct Segmented {
    id: ElementId,
    items: Vec<(SharedString, SharedString)>,
    selected: SharedString,
    on_select: Option<Box<dyn Fn(&SharedString, &mut Window, &mut App) + 'static>>,
}

impl Segmented {
    pub fn new(id: impl Into<ElementId>, selected: impl Into<SharedString>) -> Self {
        Self { id: id.into(), items: Vec::new(), selected: selected.into(), on_select: None }
    }
    pub fn item(mut self, value: impl Into<SharedString>, label: impl Into<SharedString>) -> Self {
        self.items.push((value.into(), label.into()));
        self
    }
    pub fn on_select(mut self, f: impl Fn(&SharedString, &mut Window, &mut App) + 'static) -> Self {
        self.on_select = Some(Box::new(f));
        self
    }
}

impl RenderOnce for Segmented {
    fn render(self, _: &mut Window, _: &mut App) -> impl IntoElement {
        let f = self.on_select.map(std::rc::Rc::new);
        div().id(self.id.clone()).relative().flex().flex_none().gap(px(2.)).p(px(3.)).rounded(px(R_M)).bg(c(INSET)).border_1().border_color(c(LINE)).child(flow_from(self.id)).children(self.items.into_iter().enumerate().map(
            |(i, (value, label))| {
                let on = value == self.selected;
                let f = f.clone();
                segment(i, on).h(px(H_L - 8.)).px(px(14.)).child(label)
                    .when_some(f, move |d, f| d.on_click(move |_, w, cx| f(&value, w, cx)))
            },
        )).child(flow_to())
    }
}

/// One choice in a row of them (a Segmented's, a strip of pills): its ground eases in under the mouse, and the chosen
/// one is Bloxkeep's yellow with dark words: the row's one bright thing.
pub fn segment(id: impl Into<ElementId>, on: bool) -> Hot {
    let id = id.into();
    let h = hot(id.clone()).flex().flex_none().items_center().rounded(px(R_S - 2.)).text_size(px(T_M)).font_weight(FontWeight::SEMIBOLD);
    if on {
        let clear = ca(WHITE, 0.);
        let ink = chosen_ink(&id);
        h.relative().tones(clear, clear).child(chosen_mark(id, R_S - 2.)).text_color(ink)
    } else {
        h.tones(ca(WHITE, 0.), ca(WHITE, 0.05)).text_color(c(TEXT_2)).cursor_pointer().hover(|d| d.text_color(c(TEXT)))
    }
}

// ── The chosen one's mark, flowing ──
// In a row between `flow_from` and `flow_to` the yellow under the chosen `segment` runs to the next one chosen as a drop
// does: its front goes ahead, its tail follows and thins, and it is round while it moves. Anywhere else it stands still.

/// Where a row's mark is, across, from the row's left: its two ends, each a spring of its own.
struct Flow {
    on: Option<ElementId>,
    /// The chosen one's box, as last laid out.
    to: Option<Bounds<Pixels>>,
    /// How high it was.
    line: Option<Pixels>,
    radius: f32,
    ends: [(f32, f32); 2],
    at: std::time::Instant,
    moving: bool,
    /// How long it was when the move began.
    was: f32,
    /// It has reached the chosen one: from then on its words are the ones on yellow.
    there: bool,
}

thread_local! {
    static FLOWS: std::cell::RefCell<std::collections::HashMap<(WindowId, ElementId), Flow>> = Default::default();
    /// The row being laid out.
    static FLOW_NOW: std::cell::RefCell<Option<ElementId>> = const { std::cell::RefCell::new(None) };
}

/// The first child of a row of segments of which one is chosen, the row being `relative`; `flow_to` is its last. `key`
/// is the row's own: two rows on a page never share one.
pub fn flow_from(key: impl Into<ElementId>) -> AnyElement {
    let key = key.into();
    let same = key.clone();
    canvas(move |_, _, _| FLOW_NOW.with(|n| *n.borrow_mut() = Some(same)), move |row, _, window, _| flow_paint(&key, row, window)).absolute().inset_0().into_any_element()
}

/// See `flow_from`.
pub fn flow_to() -> AnyElement {
    canvas(|_, _, _| FLOW_NOW.with(|n| *n.borrow_mut() = None), |_, _, _, _| {}).absolute().size_0().into_any_element()
}

/// The yellow under the chosen segment: its row's to draw, or its own where it is in none.
pub fn chosen_mark(id: impl Into<ElementId>, radius: f32) -> AnyElement {
    let id = id.into();
    canvas(
        move |b, window, _| {
            let Some(key) = FLOW_NOW.with(|n| n.borrow_mut().take()) else { return false };
            FLOWS.with(|f| {
                let mut f = f.borrow_mut();
                if f.len() > 256 {
                    f.retain(|_, f| f.moving);
                }
                let f = f.entry((window.window_handle().window_id(), key)).or_insert_with(|| Flow { on: None, to: None, line: None, radius, ends: [(0., 0.); 2], at: std::time::Instant::now(), moving: false, was: 0., there: true });
                // (Never to another line of a row that wraps, nor to a place another row had.)
                let line = f.line.replace(b.top());
                if f.on.as_ref().is_some_and(|on| *on != id) && line == Some(b.top()) {
                    (f.moving, f.was) = (true, f.ends[1].0 - f.ends[0].0);
                }
                (f.on, f.to, f.radius) = (Some(id), Some(b), radius);
            });
            true
        },
        move |b, flows, window, _| {
            if !flows {
                window.paint_quad(fill(b, c(FACE)).corner_radii(px(radius)));
            }
        },
    )
    .absolute()
    .inset_0()
    .into_any_element()
}

/// The chosen one's words: the ones on yellow, or a plain light until the mark on its way is under them.
pub fn chosen_ink(id: &ElementId) -> Hsla {
    let waits = FLOWS.with(|f| f.borrow().values().any(|f| !f.there && f.on.as_ref() == Some(id)));
    if waits { c(TEXT) } else { crate::theme::on_text() }
}

fn flow_paint(key: &ElementId, row: Bounds<Pixels>, window: &mut Window) {
    let key = (window.window_handle().window_id(), key.clone());
    let Some((to, ends, moving, r)) = FLOWS.with(|f| {
        let mut f = f.borrow_mut();
        let f = f.get_mut(&key)?;
        let to = f.to.take()?;
        let left = f32::from(row.left());
        let want = [f32::from(to.left()) - left, f32::from(to.right()) - left];
        let now = std::time::Instant::now();
        let dt = now.duration_since(f.at).as_secs_f32();
        f.at = now;
        if !f.moving || !motion_allowed() {
            (f.moving, f.there) = (false, true);
            f.ends = [(want[0], 0.), (want[1], 0.)];
        } else {
            // (The first frame of a move follows a long rest.)
            let dt = if dt > 0.1 { 1. / 120. } else { dt };
            let right = want[0] + want[1] > f.ends[0].0 + f.ends[1].0;
            let steps = (dt * 480.).ceil().max(1.);
            for _ in 0..steps as usize {
                for (i, (x, v)) in f.ends.iter_mut().enumerate() {
                    let (w, damp) = if (i == 1) == right { (36., 0.86) } else { (21., 0.92) };
                    let h = dt / steps;
                    *v += ((want[i] - *x) * w * w - 2. * damp * w * *v) * h;
                    *x += *v * h;
                }
            }
            // (However far it goes it stays one drop: its tail is never left more than this behind.)
            let long = f.was.max(want[1] - want[0]) + 40.;
            let (front, tail) = if right { (1, 0) } else { (0, 1) };
            if (f.ends[1].0 - f.ends[0].0) > long {
                f.ends[tail] = (f.ends[front].0 + if right { -long } else { long }, f.ends[front].1);
            }
            f.moving = f.ends.iter().zip(want).any(|((x, v), w)| (x - w).abs() > 0.25 || v.abs() > 6.);
            if !f.moving {
                f.ends = [(want[0], 0.), (want[1], 0.)];
            }
            f.there = !f.moving || f.ends[1].0.min(want[1]) - f.ends[0].0.max(want[0]) > (want[1] - want[0]) * 0.5;
        }
        Some((to, f.ends, f.moving, f.radius))
    }) else {
        return;
    };
    if !moving {
        window.paint_quad(fill(to, c(FACE)).corner_radii(px(r)));
        return;
    }
    window.request_animation_frame();
    let (x0, x1) = (f32::from(row.left()) + ends[0].0, f32::from(row.left()) + ends[1].0);
    let (cy, half, long) = (f32::from(to.center().y), f32::from(to.size.height) / 2., (x1 - x0).max(2.));
    let stretch = (long / f32::from(to.size.width).max(1.) - 1.).clamp(0., 1.2);
    // The end that lags is the thin one; between the two it narrows as it is drawn out.
    let thin = half * (1. - 0.42 * stretch.min(1.));
    let (hl, hr) = if ends[0].1.abs() + ends[1].1.abs() < 1. {
        (half, half)
    } else if ends[1].1 + ends[0].1 > 0. {
        (thin, half)
    } else {
        (half, thin)
    };
    let waist = hl.min(hr) * (1. - 0.45 * stretch.min(1.));
    let round = |h: f32| (r + (h - r).max(0.) * (stretch * 2.5).min(1.)).min(h).min(long / 2.);
    let (rl, rr) = (round(hl), round(hr));
    let (a, b) = (x0 + rl, x1 - rr);
    let bend = (b - a) * 0.42;
    const K: f32 = 0.552;
    let at = |x: f32, y: f32| point(px(x), px(cy + y));
    let mut p = PathBuilder::fill();
    p.move_to(at(a, -hl));
    p.cubic_bezier_to(at(b, -hr), at(a + bend, -waist), at(b - bend, -waist));
    p.cubic_bezier_to(at(x1, rr - hr), at(b + rr * K, -hr), at(x1, rr * (1. - K) - hr));
    p.line_to(at(x1, hr - rr));
    p.cubic_bezier_to(at(b, hr), at(x1, hr - rr * (1. - K)), at(b + rr * K, hr));
    p.cubic_bezier_to(at(a, hl), at(b - bend, waist), at(a + bend, waist));
    p.cubic_bezier_to(at(x0, hl - rl), at(a - rl * K, hl), at(x0, hl - rl * (1. - K)));
    p.line_to(at(x0, rl - hl));
    p.cubic_bezier_to(at(a, -hl), at(x0, rl * (1. - K) - hl), at(a - rl * K, -hl));
    p.close();
    if let Ok(path) = p.build() {
        window.paint_path(path, c(FACE));
    }
}

/// A filter over a list (the web page's .chip): no track around the row; the chosen one is Bloxkeep's yellow with dark
/// words, the one bright thing in the row, the others' ground eases in under the mouse.
pub fn chip(id: impl Into<ElementId>, on: bool) -> Hot {
    let id = id.into();
    let h = hot(id.clone()).h(px(H_M)).px(px(10.)).flex().flex_none().items_center().gap(px(7.)).rounded(px(R_S)).text_size(px(T_M)).font_weight(FontWeight::SEMIBOLD).cursor_pointer();
    if on {
        let clear = ca(WHITE, 0.);
        let ink = chosen_ink(&id);
        h.relative().tones(clear, clear).child(chosen_mark(id, R_S)).text_color(ink)
    } else {
        h.tones(ca(WHITE, 0.), ca(WHITE, 0.07)).text_color(c(TEXT_2)).hover(|d| d.text_color(c(TEXT)))
    }
}

/// Empties a text box from where no window is at hand (what Enter in it runs): just after, in the app's window.
pub fn empty_field<T: 'static>(state: &Entity<InputState>, cx: &mut Context<T>) {
    let Some(h) = cx.windows().first().copied() else { return };
    let state = state.clone();
    cx.spawn(async move |_, cx| {
        let _ = cx.update_window(h, |_, window, cx| state.update(cx, |s, cx| s.set_value("", window, cx)));
    })
    .detach();
}

/// The count on a [`chip`]: a small pill, ringed on the chosen one.
pub fn chip_count(n: usize, on: bool) -> Div {
    div()
        .h(px(18.))
        .min_w(px(18.))
        .px(px(6.))
        .flex()
        .flex_none()
        .items_center()
        .justify_center()
        .rounded_full()
        .text_size(px(T_S))
        .font_weight(FontWeight::SEMIBOLD)
        .font_features(tnum())
        .map(|d| {
            if on {
                let ink = crate::theme::on_text();
                d.bg(Hsla { a: 0.14, ..ink }).text_color(ink)
            } else {
                d.bg(ca(WHITE, 0.09)).text_color(c(TEXT_2))
            }
        })
        .child(n.to_string())
}

/// A choice among a few, a [`chip`]'s shape on a faint ground (a preset's server, a log's kind): the chosen one is ringed, the others' ground eases in
/// under the mouse. `live` is false for one that can't be picked now.
pub fn pill(id: impl Into<ElementId>, on: bool, live: bool) -> Hot {
    let h = hot(id).h(px(H_M)).px(px(12.)).flex().flex_none().items_center().rounded(px(R_S)).text_size(px(T_M)).font_weight(FontWeight::MEDIUM).border_1();
    if on {
        h.tones(c(FACE), c(FACE_HI)).edge(ca(FACE, 0.), ca(FACE, 0.)).text_color(crate::theme::on_text())
    } else if live {
        h.tones(ca(WHITE, 0.04), ca(WHITE, 0.09)).edge(ca(WHITE, 0.), ca(WHITE, 0.)).text_color(c(TEXT_2)).cursor_pointer().hover(|d| d.text_color(c(TEXT)))
    } else {
        h.tones(ca(WHITE, 0.04), ca(WHITE, 0.04)).edge(ca(WHITE, 0.), ca(WHITE, 0.)).text_color(c(TEXT_2)).opacity(0.4)
    }
}

/// A `pill` of a row between `flow_from` and `flow_to`: the chosen one's yellow is the row's to draw. (Out over the
/// pill's own edge, so it is as large as the others.)
pub fn flow_pill(id: impl Into<ElementId>, on: bool, live: bool) -> Hot {
    let id = id.into();
    pill(id.clone(), on, live).when(on, |d| {
        let clear = ca(WHITE, 0.);
        d.relative().tones(clear, clear).text_color(chosen_ink(&id)).child(div().absolute().inset(px(-1.)).child(chosen_mark(id, R_S)))
    })
}

/// A text box in Bloxkeep's look around gpui-component's Input (which does the typing, IME and selection), with an
/// icon in front when it has one. Inset: a shade darker than what it sits on, with a hairline.
///
/// As the web page's did, its edge lights up while you type in it (easing in), and brightens a little under the mouse.
pub fn field(state: &Entity<InputState>, lead: Option<&'static str>) -> Field {
    Field {
        state: state.clone(),
        lead,
        end: Vec::new(),
        base: div().gap(px(8.)).h(px(H_L)).px(px(12.)).flex().items_center().rounded(px(R_M)).bg(c(INSET)).border_1().border_color(ca(TEXT, FIELD_EDGE)).text_size(px(T_M)).text_color(c(TEXT)),
    }
}

/// A text box's hairline at rest (app.css --line-field: strong enough that the box itself can be seen), under the
/// mouse, and while you type in it (the web page's focus line and its 1 px ring on it).
const FIELD_EDGE: f32 = 0.26;
const FIELD_NEAR: f32 = 0.4;
const FIELD_TYPING: f32 = 0.78;

/// The edge of a text box as the mouse and the typing move it (0 rest, 1 under the mouse, 2 typing).
fn field_edge(rest: Hsla, v: f32) -> Hsla {
    // (A box that clears its resting edge, a search box on a panel, comes up from clear.)
    let near = if rest.a < 0.01 { ca(TEXT, FIELD_NEAR * 0.6) } else { ca(TEXT, FIELD_NEAR.max(rest.a)) };
    if v <= 1. { mix(rest, near, v) } else { mix(near, ca(TEXT, FIELD_TYPING), v - 1.) }
}

/// See [`field`]. Styled as a div is (a search box rounds it and clears its resting edge). Children go after the
/// words, inside the box (a password's eye, as app.css .pw puts it).
#[derive(IntoElement)]
pub struct Field {
    state: Entity<InputState>,
    lead: Option<&'static str>,
    end: Vec<AnyElement>,
    base: Div,
}

impl Styled for Field {
    fn style(&mut self) -> &mut StyleRefinement {
        self.base.style()
    }
}

impl ParentElement for Field {
    fn extend(&mut self, elements: impl IntoIterator<Item = AnyElement>) {
        self.end.extend(elements)
    }
}

impl RenderOnce for Field {
    fn render(mut self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let id = ElementId::View(self.state.entity_id());
        let typing = self.state.read(cx).focus_handle(cx).is_focused(window);
        let st = touch(&id, window, cx);
        let over = st.read(cx).over;
        let rest = self.base.style().border_color.unwrap_or(ca(WHITE, 0.));
        let lead = self.lead;
        let state = self.state;
        let o = st.clone();
        self.base
            .id(id.clone())
            .on_hover(move |over, _, cx| {
                o.update(cx, |t, cx| {
                    t.over = *over;
                    cx.notify();
                })
            })
            .when_some(lead, |d, i| d.child(icon(i, 15., if typing { c(TEXT_2) } else { c(MUTED) })))
            // (The box's own 12 px are the words' room: the input's own side room would double it.)
            .child(div().flex_1().min_w_0().child(Input::new(&state).appearance(false).px_0()))
            .when(!self.end.is_empty(), |d| d.pr(px(4.)).children(self.end))
            .with_spring(id, SpringAnimation::new(EASE).to(if typing { 2f32 } else if over { 1. } else { 0. }), move |d, v| d.border_color(field_edge(rest, v)))
    }
}

/// A box for a few lines of words (a note, a message): the [`field`]'s look around gpui-component's Textarea, which
/// grows to the rows its state was made with (app.css textarea.field: 64 px at least).
pub fn text_area(state: &Entity<TextareaState>) -> TextArea {
    TextArea { state: state.clone(), base: div().min_h(px(64.)).px(px(12.)).py(px(9.)).rounded(px(R_M)).bg(c(INSET)).border_1().border_color(ca(TEXT, FIELD_EDGE)).text_size(px(T_M)).line_height(px(20.)).text_color(c(TEXT)) }
}

/// See [`text_area`].
#[derive(IntoElement)]
pub struct TextArea {
    state: Entity<TextareaState>,
    base: Div,
}

impl Styled for TextArea {
    fn style(&mut self) -> &mut StyleRefinement {
        self.base.style()
    }
}

impl RenderOnce for TextArea {
    fn render(mut self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let id = ElementId::View(self.state.entity_id());
        let typing = self.state.read(cx).focus_handle(cx).is_focused(window);
        let st = touch(&id, window, cx);
        let over = st.read(cx).over;
        let rest = self.base.style().border_color.unwrap_or(ca(WHITE, 0.));
        let o = st.clone();
        self.base
            .id(id.clone())
            .on_hover(move |over, _, cx| {
                o.update(cx, |t, cx| {
                    t.over = *over;
                    cx.notify();
                })
            })
            .child(Textarea::new(&self.state).appearance(false))
            .with_spring(id, SpringAnimation::new(EASE).to(if typing { 2f32 } else if over { 1. } else { 0. }), move |d, v| d.border_color(field_edge(rest, v)))
    }
}

/// The fuller look of blocks, tried out (the blocks: a grey film with a hairline, grey words in it): a solid
/// block with a finished edge, each figure with its own mark and colour, states as pills. Off until
/// taken; a hidden shot turns it on with BLOXKEEP_SHOT_CARDS=2.
pub fn rich() -> bool {
    // (Taken. BLOXKEEP_SHOT_CARDS=1: a hidden shot of the look before.)
    static RICH: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *RICH.get_or_init(|| !(cfg!(feature = "shot") && std::env::var("BLOXKEEP_SHOT_CARDS").is_ok_and(|v| v == "1")))
}

thread_local! {
    /// The colour of the game whose page is being drawn (pages/games.rs sets it for its page, and takes it off after).
    static GAME_TINT: std::cell::Cell<Option<u32>> = const { std::cell::Cell::new(None) };
}

/// A game's own colour for what is drawn from here on: its page's blocks stand on a ground faintly of it, their heads
/// and marks carry it, its wiki's links are of it. The old page did this everywhere a game was shown (app.css's --gt,
/// from the game's picture: the wiki's grounds 7 to 16 % of it, its links 60 %); without it every game's page was the
/// same grey.
pub fn set_game_tint(tone: Option<u32>) {
    GAME_TINT.with(|t| t.set(tone));
}

/// That colour as it is.
pub fn game_tint() -> Option<Hsla> {
    GAME_TINT.with(|t| t.get()).map(|t| rgb(t).into())
}

/// …and made to read on a dark or a light block (a mark's colour, a link's): the same hue, never dull or too dark.
pub fn game_ink() -> Option<Hsla> {
    let t = game_tint()?;
    let dark = crate::theme::lightness(c(PANEL)) < 50.;
    Some(Hsla { h: t.h, s: t.s.clamp(0.45, 0.9), l: if dark { t.l.clamp(0.62, 0.78) } else { t.l.clamp(0.28, 0.42) }, a: 1. })
}

/// A block that is about one game among others (an account's card while it plays): its ground, its ground under the
/// mouse, its hairline and that under the mouse, faintly of that game's colour; the theme's own when it has none.
pub fn toned(_tone: Option<u32>) -> (Hsla, Hsla, Hsla, Hsla) {
    // The theme's charcoal for every card, whatever game it is about (see `block_tones`): mixed with its game's
    // colour, a row of cards was a brown one, a red one and a grey one (a user's mock-up of Accounts, has them all
    // the one charcoal). What says which game it is stays on the card: the game's own picture and name. (No hairline
    // at rest, only under the mouse: see `surface`.)
    (block_ground(), c(RAISED), ca(WHITE, 0.), ca(WHITE, 0.17))
}

/// The ground of a block or a card: the theme's charcoal a step above the panel (the mock-up's #202124 on #18191C).
pub fn block_ground() -> Hsla {
    // (A step more than it was, 0.55: blocks have no hairline round them now, their ground alone sets them apart.)
    let ground = mix(c(PANEL), c(RAISED), 0.8);
    if let Some(a) = crate::theme::card_opacity() { return Hsla { a, ..c(RAISED) }; }
    // On a picture theme the panel under it is glass already: a card nearly solid on it (the custom theme's 94 %)
    // read as a slab laid on the glass. It is a thin pane of light over the glass instead, as glass cards are, and
    // the picture goes on showing through both. (A thin layer of the card's own colour was tried first: on the
    // panel's near-same colour the card lost its shape.)
    if crate::theme::backdrop().is_none() {
        return ground;
    }
    // BLOXKEEP_SHOT_GLASS=thin: a hidden shot of that first try, to set beside this one.
    #[cfg(feature = "shot")]
    if std::env::var("BLOXKEEP_SHOT_GLASS").is_ok_and(|v| v == "thin") {
        return Hsla { a: ground.a.min(0.36), ..ground };
    }
    if crate::theme::light() { ca(WHITE, 0.5) } else { ca(WHITE, 0.075) }
}

/// A colour of a game's picture made to read as words on the theme's blocks: its hue, never dull or too dark.
pub fn ink_of(tone: u32) -> Hsla {
    let t: Hsla = rgb(tone).into();
    let dark = crate::theme::lightness(c(PANEL)) < 50.;
    Hsla { h: t.h, s: t.s.clamp(0.5, 0.92), l: if dark { t.l.clamp(0.64, 0.78) } else { t.l.clamp(0.3, 0.42) }, a: 1. }
}

/// The colour, darker or lighter in its own hue until small words in it read on `ground` (4.5 to 1).
pub fn readable(mut ink: Hsla, ground: Hsla) -> Hsla {
    let step = if crate::theme::lightness(ground) < 50. { 0.02 } else { -0.02 };
    while crate::theme::contrast(ink, ground) < 4.5 && (0.04..0.96).contains(&ink.l) {
        ink.l += step;
    }
    ink
}

/// A game's name in the game's own colours (beside Blox Fruits' blue and orange logo): the colours of its picture at
/// `url` (its icon), the name in the first and, when the picture has a second colour and the name more than one word,
/// its last word in that. One run of text, so it is cut short as any name is. A game with no picture yet, or a grey
/// one, is written as before.
pub fn game_name(name: impl Into<SharedString>, url: Option<&str>, cx: &mut App) -> StyledText {
    let name: SharedString = name.into();
    let Some(first) = url.filter(|_| rich()).and_then(|u| crate::images::tone(u, cx)) else { return StyledText::new(name) };
    let second = url.and_then(crate::images::tone2);
    let colour = |c: Hsla| HighlightStyle { color: Some(c), ..Default::default() };
    let cut = name.rfind(' ').filter(|_| second.is_some()).map(|i| i + 1).unwrap_or(name.len());
    let mut marks = vec![(0..cut, colour(ink_of(first)))];
    if let (Some(c2), true) = (second, cut < name.len()) {
        marks.push((cut..name.len(), colour(ink_of(c2))));
    }
    StyledText::new(name).with_highlights(marks)
}

/// A block's ground and hairline, on every page: the theme's own charcoal, a step between the panel and a raised
/// block, with the theme's hairline. Mixed with the game's colour (11 % of it, the page 6 %) an orange game's page
/// read brown all over, its figures, its table and its side column most (with a mock-up in charcoal: page #18191C,
/// blocks #202124). The game's colour stays where it is a colour: its picture and logo, the marks on its blocks'
/// heads, its name, its wiki.
pub fn block_tones() -> (Hsla, Hsla) {
    (block_ground(), c(LINE))
}

/// A block's finished edge: a hair of light along its top inside, a close dark line under it. No glow, no spread.
pub fn block_edge() -> Vec<BoxShadow> {
    vec![
        BoxShadow { color: hsla(0., 0., 0., 0.34), offset: point(px(0.), px(1.)), blur_radius: px(2.), spread_radius: px(0.), inset: false },
        BoxShadow { color: hsla(0., 0., 1., 0.05), offset: point(px(0.), px(1.)), blur_radius: px(0.), spread_radius: px(0.), inset: true },
    ]
}

/// The row of buttons a form ends with (Delete, Cancel, Save), standing still under it: a strip along the panel's
/// foot; with the picture behind the page a bar of its own, as the picked accounts' is (words straight on the picture
/// couldn't be read there).
pub fn form_foot() -> Div {
    if crate::theme::glass_blocks() {
        return div().flex_none().mx(px(PAGE_X - 8.)).mt(px(8.)).mb(px(10.)).px(px(12.)).py(px(9.)).rounded(px(R_L)).bg(c(RAISED)).border_1().border_color(c(LINE));
    }
    div().flex_none().px(px(PAGE_X)).py(px(14.)).border_t_1().border_color(c(LINE)).bg(ca(TEXT, 0.035))
}

/// A card on a panel: barely lighter, with a hairline. Every page's cards are this one.
pub fn surface() -> Div {
    // No hairline round it: every block of every page in a 1-px outline, boxes in boxes, read as a plain HTML page.
    // Its ground a step above the panel and its finished edge (a hair of light on top, a close shadow under) set it
    // apart. Glass on the blocks only: the block is the glass itself (the frosted picture, a pane of light, a light
    // edge).
    if crate::theme::glass_blocks() {
        return glass_block(div());
    }
    if rich() {
        return div().rounded(px(R_L)).bg(block_ground()).shadow(block_edge());
    }
    div().rounded(px(R_L)).bg(ca(WHITE, 0.045)).border_1().border_color(c(LINE))
}

/// A block as frosted glass over the sharp picture (theme::glass_blocks): what it holds is laid over the glass.
fn glass_block<E: Styled + ParentElement>(el: E) -> E {
    el.relative().rounded(px(R_L)).border_1().border_color(glass_edge().0).child(glass_pane(R_L - 1.))
}

/// A block with a ground and a hairline of its own (a list, a sheet beside it), `radius` at its corners: `ground` and
/// the theme's hairline, or glass with glass on the blocks only.
pub fn block_of(radius: f32, ground: Hsla) -> Div {
    let ground = crate::theme::card_opacity().map_or(ground, |a| Hsla { a, ..c(RAISED) });
    let d = div().rounded(px(radius)).border_1();
    if crate::theme::glass_blocks() {
        return d.relative().border_color(glass_edge().0).child(glass_pane(radius - 1.));
    }
    d.bg(ground).border_color(c(LINE))
}

/// A block's ground with no hairline of its own (a figure's tile, a band, a panel of rows): the theme's block
/// ground, or with glass on the blocks only the glass itself. That ground alone is a tenth of white, made to lie on a
/// frosted panel; with glass on the blocks the panel under the page is clear, and on it the sharp picture and the
/// theme's moving things showed through the block's words. Give it before the block's children: the glass lies
/// under them.
pub fn glass_ground<E: Styled + ParentElement>(el: E, radius: f32) -> E {
    if crate::theme::glass_blocks() {
        return el.relative().child(glass_pane(radius));
    }
    el.bg(block_ground())
}

/// A glass block's edge: as it rests, and under the mouse.
pub fn glass_edge() -> (Hsla, Hsla) {
    (ca(WHITE, 0.16), ca(WHITE, 0.4))
}

/// The glass itself, to lie under what a block holds: over the page the frosted picture and a pane of light, in a box
/// (a dialog, a menu) the block's plain ground.
pub fn glass_pane(radius: f32) -> AnyElement {
    glass_pane_at(Corners::all(px(radius)))
}

/// `glass_pane`, each corner with its own radius (a block that fills a panel's corner).
pub fn glass_pane_at(corners: Corners<Pixels>) -> AnyElement {
    let (pane, ground) = (glass_panes().0, block_ground());
    crate::scene::frost_lazy(corners, move |glass| if glass { pane } else { ground })
}

/// A glass block's pane of light: as it rests, and under the mouse (a block that can be pressed).
fn glass_panes() -> (Hsla, Hsla) {
    if let Some(a) = crate::theme::card_opacity() {
        return (Hsla { a, ..c(RAISED) }, Hsla { a: (a + 0.08).min(1.), ..c(RAISED_2) });
    }
    if crate::theme::light() { (ca(WHITE, 0.42), ca(WHITE, 0.56)) } else { (ca(WHITE, 0.10), ca(WHITE, 0.18)) }
}

/// A figure's or a block's own mark: its icon in its colour, on a ground faintly of that colour.
pub fn mark_chip(name: &'static str, tone: u32, size: f32) -> Div {
    let r = if size <= 22. { R_XS } else if size <= 40. { R_S } else { R_M };
    div().size(px(size)).flex_none().rounded(px(r)).bg(ca(tone, 0.13)).flex().items_center().justify_center().child(icon2(name, (size * 0.56).round(), c(TEXT), c(tone)))
}

/// A state as a pill in its colour ("In game", "Banned").
pub fn tint_pill(text: impl Into<SharedString>, tone: u32) -> Div {
    div().h(px(22.)).max_w_full().min_w_0().px(px(9.)).flex().flex_none().items_center().gap(px(6.))
        .rounded_full().bg(ca(tone, 0.13)).text_color(c(tone)).text_size(px(T_S)).font_weight(FontWeight::SEMIBOLD)
        .child(div().min_w_0().truncate().child(text.into()))
}

/// A card you can press (a preset to run, a row that opens): the same card, its ground and hairline brightening
/// under the mouse.
pub fn card(id: impl Into<ElementId>) -> Hot {
    // (Glass on the blocks only: glass too, its pane and its edge brightening under the mouse.)
    if crate::theme::glass_blocks() {
        return hot_block(id, R_L).rounded(px(R_L)).border_1();
    }
    if rich() {
        // (Its hairline only under the mouse, as the blocks have none: see `surface`.)
        let (ground, line) = block_tones();
        return hot(id).rounded(px(R_L)).border_1().tones(ground, mix(ground, c(TEXT), 0.05)).edge(Hsla { a: 0., ..line }, mix(line, c(TEXT), 0.25));
    }
    hot(id).rounded(px(R_L)).border_1().tones(ca(WHITE, 0.045), ca(WHITE, 0.08)).edge(c(LINE), ca(WHITE, 0.17))
}

/// A line in a menu: its ground eases in under the mouse.
pub fn menu_row(id: impl Into<ElementId>) -> Hot {
    hot(id).h(px(32.)).px(px(10.)).rounded(px(R_S)).flex().items_center().gap(px(10.)).text_size(px(T_M)).text_color(c(TEXT_2)).cursor_pointer().hover(|d| d.text_color(c(TEXT)))
}

/// A panel: a step above the ground, with a hairline.
pub fn panel() -> Div {
    div().rounded(px(R_PANEL)).bg(c(PANEL)).border_1().border_color(c(LINE))
}

/// Room between facts on one line: space only, no mark (a dot between every two facts read as filler).
pub fn sep() -> Div {
    div().w(px(4.)).h(px(1.)).flex_none()
}

/// A short bar for how full something is: quiet until it matters, orange from 80 %, red from 90 %.
/// Its fill eases to a new figure instead of jumping (the web page's width transition); `id` is the bar's own.
pub fn bar(id: impl Into<ElementId>, part: f32, w: Option<f32>) -> Div {
    let part = part.clamp(0., 1.);
    let fill = if part >= 0.9 { c(BAD) } else if part >= 0.8 { c(WARN) } else { ca(TEXT, 0.45) };
    div()
        .when_some(w, |d, w| d.w(px(w)))
        .h(px(4.))
        .flex_none()
        .rounded_full()
        .bg(c(RAISED_2))
        .child(div().h_full().rounded_full().bg(fill).with_spring(id, SpringAnimation::new(EASE).to(part), |d, v| d.w(relative(v.clamp(0., 1.)))))
}

/// How far a download has come: the face colour on a quiet track, easing to each new figure (no warning colours: a
/// full bar here is good news, unlike `bar`'s).
pub fn progress(id: impl Into<ElementId>, part: f32, w: f32) -> Div {
    let part = part.clamp(0., 1.);
    div()
        .w(px(w))
        .h(px(6.))
        .flex_none()
        .rounded_full()
        .bg(c(RAISED_2))
        .child(div().h_full().rounded_full().bg(c(FACE)).with_spring(id, SpringAnimation::new(EASE).to(part), |d, v| d.w(relative(v.clamp(0., 1.)))))
}

// ───────────────────────── page parts ─────────────────────────
// The pieces a page is laid out with (the Accounts page first, then every tab): an 8 px rhythm, sections 32 apart,
// each with its head (title and count, its actions at the right), a grid whose columns come from the room there is,
// blocks standing on their base, a calm panel for what needs a hand, and a toolbar of quiet controls of one height.

/// Between a page's sections, and the gap in its grids (8 px rhythm).
pub const SECTION_GAP: f32 = 32.;
pub const GRID_GAP: f32 = 16.;
/// The height of every control in a toolbar row (tool, view switch, Select all).
pub const TOOL_H: f32 = H_M;

/// A grid's columns: as many as fit with each at least `min` wide, and the width each then gets so a full row ends
/// exactly where the room does. Sections that ask with the same `min` line up in the same columns.
pub fn grid_fit(width: f32, min: f32, gap: f32) -> (usize, f32) {
    let cols = ((width + gap) / (min + gap)).floor().max(1.);
    (cols as usize, ((width - gap * (cols - 1.)) / cols).floor())
}

/// A grid: its items (each as wide as [`grid_fit`] said) in rows, `gap` apart both ways.
pub fn grid(gap: f32) -> Div {
    div().w_full().flex().flex_wrap().items_start().gap(px(gap))
}

/// A section's head: its title (16 px, semibold) and its count after it in muted. Its actions go after (`.child`):
/// they sit at the right edge, one tidy cluster.
pub fn section_head(title: impl Into<SharedString>, count: Option<usize>) -> Div {
    div()
        .w_full()
        .min_h(px(32.))
        .flex()
        .items_center()
        .gap(px(8.))
        .child(div().flex_none().text_size(px(T_SEC)).font_weight(FontWeight::SEMIBOLD).text_color(c(TEXT)).child(title.into()))
        .when_some(count, |d, n| d.child(div().flex_none().text_size(px(T_SEC)).text_color(c(MUTED)).font_features(tnum()).child(n.to_string())))
        .child(div().flex_1().min_w_0())
}

/// A group's head (a game over its windows): its picture (a block of `PIC` px), its name at 18 px and its facts in
/// muted under it. Its actions go after (`.child`), at the right edge.
pub fn group_head(picture: impl IntoElement, title: impl Into<SharedString>, facts: impl IntoElement) -> Div {
    div()
        .w_full()
        .flex()
        .items_center()
        .gap(px(14.))
        .child(picture)
        .child(
            div()
                .flex_1()
                .min_w_0()
                .flex()
                .flex_col()
                .gap(px(2.))
                .child(div().text_size(px(T_GROUP)).line_height(px(24.)).font_weight(FontWeight::SEMIBOLD).text_color(c(TEXT)).truncate().child(title.into()))
                .child(facts),
        )
}
/// The size of a [`group_head`]'s picture.
pub const GROUP_PIC: f32 = 44.;

/// Facts on one line, a small dot between them, in muted tabular figures ("2 windows · 1.7 GB"); a fact with its own
/// colour (a warning) keeps it.
pub fn facts(parts: Vec<(String, Option<Hsla>)>) -> Div {
    // (As `dotted`, each fact's words straight in the room that carries its dot: no box of their own around them.)
    dotted_with(parts.into_iter().map(|(text, col)| dot_room().when_some(col, |d, col| d.text_color(col)).child(text)))
        .text_size(px(T_M))
        .text_color(c(MUTED))
        .font_features(tnum())
        .whitespace_nowrap()
}

/// Parts in a line with a dot between them, going to another line where they don't fit (on a narrow window, at
/// 200 %, the last was cut mid-word). Each part carries its dot before it, in a room of its own at its left, and the
/// row is pulled left by that room and cut there: the first part of every line shows no dot. (With the dot as a
/// part of its own, a line that wrapped ended on a dot: "3 playing · 1.6 GB ·" / "2 need a look".)
pub fn dotted(parts: Vec<AnyElement>) -> Div {
    dotted_with(parts.into_iter().map(|part| dot_room().child(part)))
}

/// The room at a dotted part's left, the space between it and the part before: what the part shows goes in it.
/// (Space only: no dot in it.)
const DOT_ROOM: f32 = 16.;
fn dot_room() -> Div {
    div().flex_none().relative().pl(px(DOT_ROOM)).flex().items_center()
}

/// `dotted`'s line, of parts each already in its `dot_room`.
fn dotted_with(parts: impl Iterator<Item = Div>) -> Div {
    let row = div().flex().flex_wrap().items_center().gap_y(px(2.)).ml(px(-DOT_ROOM)).children(parts);
    // (Cut across only: cut both ways, a column short of room squeezed the line to half its height first, as a box
    // that hides what overflows may be shrunk to nothing: Home's hero in a narrow panel, the shots of 2026-11-18.)
    div().min_w_0().overflow_x_hidden().child(row)
}

/// Bloxkeep's block: `el` standing on a base of `base`, `rise` px of it showing under it (the main button's base, a
/// tile's game colour). The base is as round as the block.
///
/// Flat since 2026-11-12 (then "Flatten cards too"): nothing stands on a raised base any more. What the base used to
/// say is kept as an edge: picked (the face's base) a yellow ring, in trouble (`bad_base`) a red one; a game's own
/// colour or the plain dark base, nothing.
///
/// A block that rises under the mouse (`Hot::lift`) takes its ring itself (`Hot::ring` with `ring_for`) and stands in
/// `on_base` with a base that has none, or the ring stays below while the block rises.
pub fn on_base(base: Hsla, rise: f32, radius: f32, el: impl IntoElement) -> Div {
    let _ = rise;
    let ring = ring_for(base);
    div()
        .relative()
        .flex_none()
        .child(el)
        .when_some(ring, |d, col| d.child(div().absolute().top_0().left_0().right_0().bottom_0().rounded(px(radius)).border_2().border_color(col)))
}

/// The ring a base stands for: picked (the face's base) yellow, in trouble (`bad_base`) red, else none.
pub fn ring_for(base: Hsla) -> Option<Hsla> {
    if base == c(FACE_BASE) {
        Some(ca(FACE, 0.9))
    } else if base == bad_base() {
        Some(ca(BAD, 0.7))
    } else {
        None
    }
}

/// The base under a block of this colour: the colour gone dark, as a block's side is (never the bright colour itself,
/// which read as a coloured underline).
pub fn base_of(col: Hsla) -> Hsla {
    let mut b = mix(col, c(SHADE), 0.5);
    b.a = 1.;
    b
}

/// The base of a block in trouble (a dropped window): red, a step darker than the red of the words, so it reads as
/// the block's side and not as a line.
pub fn bad_base() -> Hsla {
    let mut b = mix(c(BAD), c(SHADE), 0.25);
    b.a = 1.;
    b
}

/// The plain dark base of a block that has no colour of its own.
pub fn base_dark() -> Hsla {
    let mut b = mix(c(GROUND), c(SHADE), 0.45);
    b.a = 1.;
    b
}

/// A ground of `col` tinted toward `tint` by `k` (a picked card's warm yellow, a problem tile's red), solid.
pub fn tinted(col: u32, tint: u32, k: f32) -> Hsla {
    mix(c(col), c(tint), k)
}

/// A block to stand on a base ([`on_base`]): a [`surface`] with a solid ground, so the base under it never shows
/// through (a see-through card on its base read as a dark card with a light top edge).
pub fn block() -> Div {
    block_of(R_L, c(RAISED))
}

/// A block you can press: [`card`] with solid grounds, for standing on a base.
pub fn block_card(id: impl Into<ElementId>) -> Hot {
    let it = hot_block(id, R_L).rounded(px(R_L)).border_1().tones(c(RAISED), c(RAISED_2));
    // (Glass keeps its own light edge.)
    if crate::theme::glass_blocks() { it } else { it.edge(c(LINE), ca(WHITE, 0.17)) }
}

/// One calm panel for what needs a hand: a ground faintly of `tone`, a head with an alert mark, the title and the
/// count. Its rows go after (`.child`), each after an [`alert_line`].
pub fn alert_panel(tone: u32, title: impl Into<SharedString>, count: usize) -> Div {
    div()
        .w_full()
        .flex()
        .flex_col()
        .p(px(4.))
        .rounded(px(R_L + 2.))
        // (Its tone in its hairline and its mark, not under it all: 7 % of amber read as one more brown block.)
        .map(|d| glass_ground(d, R_L + 1.))
        .border_1()
        .border_color(ca(tone, 0.3))
        .child(
            div()
                .h(px(44.))
                .px(px(12.))
                .flex()
                .items_center()
                .gap(px(10.))
                .child(icon("alert", 15., c(tone)).flex_none())
                .child(div().text_size(px(T_SEC)).font_weight(FontWeight::SEMIBOLD).text_color(c(TEXT)).child(title.into()))
                .child(div().text_size(px(T_SEC)).text_color(c(MUTED)).font_features(tnum()).child(count.to_string())),
        )
}

/// The hairline between an [`alert_panel`]'s rows, in its tone.
pub fn alert_line(tone: u32) -> Div {
    div().h(px(1.)).mx(px(12.)).flex_none().bg(ca(tone, 0.16))
}

/// A row in an [`alert_panel`]: full width, 64 high, its ground easing in under the mouse. Face, name and what is
/// wrong go in; its fix (`alert_fix`) at the right.
pub fn alert_row(id: impl Into<ElementId>) -> Hot {
    hot(id).w_full().h(px(64.)).px(px(12.)).flex().items_center().gap(px(14.)).rounded(px(R_M)).cursor_pointer().tones(ca(WHITE, 0.), ca(WHITE, 0.045))
}

/// The column a row's fix sits in, as wide in every row so the buttons line up.
pub fn alert_fix(el: impl IntoElement) -> Div {
    div().w(px(150.)).flex_none().flex().justify_end().child(el)
}

/// A quiet control in a toolbar ("Sort  Name ▾", "Windows ▾", "Select all"): `TOOL_H` high, its icon muted, its
/// ground easing in under the mouse, a step lit while its list is open. Put its words in (`tool_words`), then
/// `tool_chev` for one that opens a list.
pub fn tool(id: impl Into<ElementId>, mark: Option<&'static str>, open: bool) -> Hot {
    let h = hot(id)
        .h(px(TOOL_H))
        .px(px(10.))
        .flex()
        .flex_none()
        .items_center()
        .gap(px(7.))
        .rounded(px(R_S))
        .cursor_pointer()
        .whitespace_nowrap()
        .text_size(px(T_M))
        .font_weight(FontWeight::MEDIUM)
        .text_color(if open { c(TEXT) } else { c(TEXT_2) })
        .hover(|d| d.text_color(c(TEXT)))
        .when_some(mark, |d, m| d.child(icon(m, 15., c(MUTED))));
    if open { h.tones(ca(WHITE, 0.08), ca(WHITE, 0.08)) } else { h.tones(ca(WHITE, 0.), ca(WHITE, 0.06)) }
}

/// A tool's words: its name in muted, then the value chosen ("Sort: Name"); the value alone when room is short.
pub fn tool_words(name: Option<String>, value: String) -> Div {
    div().flex().items_center().gap(px(5.)).when_some(name, |d, n| d.child(div().text_color(c(MUTED)).child(format!("{n}:")))).child(value)
}

/// The mark of a tool that opens a list.
pub fn tool_chev() -> Svg {
    icon("chevronDown", 12., c(MUTED))
}

/// A short upright hairline between groups of tools.
pub fn tool_rule() -> Div {
    div().w(px(1.)).h(px(18.)).mx(px(4.)).flex_none().bg(c(LINE))
}

/// A view switch at a toolbar's height (cards | list): its [`view_choice`]s, icons only, each with its tip and click
/// given by the caller; the chosen one is the yellow block.
pub fn view_switch(key: impl Into<ElementId>, items: Vec<Hot>) -> Div {
    div().relative().h(px(TOOL_H)).flex().flex_none().items_center().gap(px(2.)).p(px(2.)).rounded(px(R_S + 1.)).bg(c(INSET)).border_1().border_color(c(LINE)).child(flow_from(key)).children(items).child(flow_to())
}

/// One choice of a [`view_switch`].
pub fn view_choice(id: impl Into<ElementId>, mark: &'static str, on: bool) -> Hot {
    segment(id, on).h(px(TOOL_H - 6.)).w(px(32.)).justify_center().rounded(px(R_S - 2.)).child(icon(mark, 15., if on { crate::theme::on_text() } else { c(TEXT_2) }))
}

// ───────────────────────── motion ─────────────────────────
// What moves, and how: a place steps in (a short rise and fade) when it replaces another, a picture fades in when it
// has loaded, a menu fades in as it opens, and what is still loading breathes instead of standing still. All short
// and eased out, so nothing is waited for; none of it holds a click back.

/// The web page's two springs as curves over a move's time (app.css's --spring and --spring-soft, the same samples):
/// past where it lands and back.
const SPRING: [f32; 25] = [0., 0.09, 0.307, 0.572, 0.826, 1.028, 1.161, 1.225, 1.23, 1.194, 1.137, 1.074, 1.019, 0.978, 0.954, 0.946, 0.949, 0.96, 0.974, 0.988, 1., 1.008, 1.012, 1.013, 1.];
const SPRING_SOFT: [f32; 25] = [0., 0.042, 0.146, 0.284, 0.435, 0.582, 0.715, 0.828, 0.919, 0.987, 1.035, 1.064, 1.079, 1.084, 1.08, 1.071, 1.059, 1.047, 1.034, 1.023, 1.014, 1.006, 1.001, 0.997, 1.];

fn sampled(curve: &'static [f32; 25]) -> impl Fn(f32) -> f32 {
    move |t| {
        let x = t.clamp(0., 1.) * 24.;
        let i = (x.floor() as usize).min(23);
        curve[i] + (curve[i + 1] - curve[i]) * (x - i as f32)
    }
}

/// The web page's --spring at `t` of a move's time (0 to 1): past where it lands and back.
pub fn spring(t: f32) -> f32 {
    sampled(&SPRING)(t)
}

/// …and its --spring-soft.
pub fn spring_soft(t: f32) -> f32 {
    sampled(&SPRING_SOFT)(t)
}

/// CSS's cubic-bezier(x1, y1, x2, y2) at `x` of a move's time.
pub fn bezier(x1: f32, y1: f32, x2: f32, y2: f32, x: f32) -> f32 {
    let at = |a: f32, b: f32, s: f32| 3. * a * s * (1. - s) * (1. - s) + 3. * b * s * s * (1. - s) + s * s * s;
    let (mut lo, mut hi) = (0f32, 1f32);
    for _ in 0..24 {
        let mid = (lo + hi) / 2.;
        if at(x1, x2, mid) < x { lo = mid } else { hi = mid }
    }
    at(y1, y2, (lo + hi) / 2.)
}

/// A move that waits its turn: nothing for `delay`, then `curve` over `run` (both in milliseconds).
fn after(delay: f32, run: f32, curve: impl Fn(f32) -> f32 + 'static) -> Animation {
    let whole = delay + run;
    Animation::new(std::time::Duration::from_millis(whole as u64)).with_easing(move |t| curve(((t * whole - delay) / run).clamp(0., 1.)))
}

/// A place that has just replaced another: it comes in from the side it lies on (`from` 1. from below, for a place
/// further down the rail; -1. from above), a little past its place and back, as the web page's views did (view-in:
/// .42 s on --spring-soft). `key` names what is shown, so the step plays when that changes and not on every draw.
pub fn step_in(key: impl Into<SharedString>, from: f32, body: impl IntoElement) -> impl IntoElement {
    let fades = see_through_fades();
    div().size_full().relative().child(body).with_animation(ElementId::Name(key.into()), Animation::new(std::time::Duration::from_millis(420)).with_easing(sampled(&SPRING_SOFT)), move |d, t| {
        d.when(fades, |d| d.opacity(t.clamp(0., 1.))).top(px((1. - t) * 14. * from))
    })
}

/// One of many that come in together (a grid's tiles, a row's cards): each a moment after the one before it, rising
/// a little as it fades in (the web page's "pop", dealt out along the row). `scope` names what the row shows, so a
/// row showing something else comes in anew.
pub fn cascade(scope: impl Into<SharedString>, i: usize, el: Hot) -> impl IntoElement {
    let fades = see_through_fades();
    el.with_animation(ElementId::NamedInteger(scope.into(), i as u64), after(i.min(16) as f32 * 22., 300., ease_out_quint()), move |e, t| e.when(fades, |e| e.opacity(t)).offset((1. - t) * 8.))
}

/// Whether a page or a block coming in may fade as it moves in. Over a theme's picture a half-seen page is the
/// picture with the page's ghost on it, its glass blocks see-through with the sharp picture under their words, for
/// the whole of the step: there they move in whole.
fn see_through_fades() -> bool {
    backdrop().is_none()
}

/// A line of a screen that builds itself (the lock screen's): after `i` others, rising into place on the soft spring.
pub fn line_in<E: Styled + IntoElement + 'static>(scope: impl Into<SharedString>, i: usize, el: E) -> impl IntoElement {
    el.with_animation(ElementId::NamedInteger(scope.into(), i as u64), after(90. + i as f32 * 70., 600., sampled(&SPRING_SOFT)), |e, t| e.opacity(t.clamp(0., 1.)).relative().top(px((1. - t) * 12.)))
}

/// How long the app's entrance lasts (`app_in`), in ms: Windows' longest standard step (its motion guide: 167, 250 or
/// 333 ms for what enters the scene).
pub const ENTER_MS: f32 = 333.;

/// A part of the app (the rail, the top bar, the page, the accounts' column, the status bar) as the app opens, at start
/// or from the lock screen. All of them together, in one quick fade where they stand: the way Fluent 2 brings in a
/// whole view ("a quick fade" rather than moving or sliding parts that large), on Windows' curve for what enters,
/// cubic-bezier(0, 0, 0, 1), over ENTER_MS. (Before, each came on its own: the rail's buttons from the left one by one,
/// the bars and the page rising on the springy curve, the accounts' column not at all, for most of a second.)
/// `intro` (Root::intro) counts the openings, so it plays at each and not on every draw; None: not yet (the window's
/// start logo still covers it), drawn unseen. `fill`: the box fills its place, else it keeps its own height (the bars).
pub fn app_in(scope: &'static str, intro: Option<u32>, fill: bool, el: impl IntoElement) -> AnyElement {
    app_in_or_not(scope, intro, fill, true, el)
}

/// `app_in`, or, with `fade` false, there at once when it comes in: a part that brings in what is on it itself (the
/// lock screen's opening). The same element either way, so a fade wanted again later doesn't start over.
pub fn app_in_or_not(scope: &'static str, intro: Option<u32>, fill: bool, fade: bool, el: impl IntoElement) -> AnyElement {
    let d = div().relative().map(|d| if fill { d.size_full() } else { d.flex_none() }).child(el);
    match intro {
        None => d.opacity(0.).into_any_element(),
        Some(n) => d
            .with_animation(ElementId::NamedInteger(scope.into(), n as u64), after(0., ENTER_MS, |t| bezier(0., 0., 0., 1., t)), move |d, t| d.opacity(if fade { t.clamp(0., 1.) } else { 1. }))
            .into_any_element(),
    }
}

/// A part's own ground (its frosted picture, its glass) as the app opens: unseen until the part's words come in, then
/// in the same fade (`app_in`; `fade` false: there at once, as `app_in_or_not`). Left out of it, the empty panels
/// stood under the opening's bricks before anything was on them.
pub fn ground_in(scope: &'static str, intro: Option<u32>, fade: bool, el: AnyElement) -> AnyElement {
    let d = div().absolute().inset_0().child(el);
    match intro {
        None => d.opacity(0.).into_any_element(),
        Some(n) => d
            .with_animation(ElementId::NamedInteger(scope.into(), n as u64), after(0., ENTER_MS, |t| bezier(0., 0., 0., 1., t)), move |d, t| d.opacity(if fade { t.clamp(0., 1.) } else { 1. }))
            .into_any_element(),
    }
}

/// A block that comes into a column after the rest is drawn (Home's Recap banner, once its month is worked out): it
/// opens from nothing to its height, fading in as it does, and the `gap` after it opens with it, so what lies below
/// slides down instead of jumping (it pushed Home's games down in one frame). `most`: the most it is high. Plays the
/// first time it is drawn, on ENTER_MS and the entrance's curve.
pub fn open_in(id: &'static str, most: f32, gap: f32, el: impl IntoElement) -> AnimationElement<Div> {
    div().flex_none().overflow_hidden().child(el).with_animation(id, after(0., ENTER_MS, |t| bezier(0., 0., 0., 1., t)), move |d, t| {
        let k = t.clamp(0., 1.);
        d.max_h(px(most * k)).mb(px(-gap * (1. - k))).opacity(k)
    })
}

/// A pill coming into a row of them (the status bar's Restart to update): it opens from nothing to its `width`,
/// fading in as it does, and the `gap` after it closes with it, so the pills beside it slide over instead of jumping
/// (it appeared in one frame, 2026-11-19). Plays each time it appears: its state goes when it isn't drawn.
pub fn pill_in(id: &'static str, width: f32, gap: f32, el: impl IntoElement) -> AnimationElement<Div> {
    div().flex_none().overflow_hidden().child(el).with_animation(id, after(0., 520., sampled(&SPRING_SOFT)), move |d, t| {
        let k = t.clamp(0., 1.);
        d.w(px(width * k)).mr(px(-gap * (1. - k))).opacity(k)
    })
}

/// Something that pops out as the screen comes up (the lock screen's logo): from small to its size, past it and back
/// (logo-pop: .7 s on --spring). It stands in a box of its size, so growing moves nothing round it.
pub fn pop_out(key: impl Into<SharedString>, size: f32, picture: impl Fn(f32) -> AnyElement + 'static) -> impl IntoElement {
    div().size(px(size)).flex_none().flex().items_center().justify_center().with_animation(ElementId::Name(key.into()), Animation::new(std::time::Duration::from_millis(700)).with_easing(sampled(&SPRING)), move |d, t| {
        d.opacity((t * 3.).clamp(0., 1.)).child(picture(size * (0.4 + 0.6 * t)))
    })
}

/// A no: left and right and still again (the web page's shake, .4 s). `times` counts the noes, so each one shakes.
pub fn shake<E: Styled + IntoElement + 'static>(times: u32, el: E) -> AnyElement {
    if times == 0 {
        return el.into_any_element();
    }
    el.with_animation(ElementId::NamedInteger("shake".into(), times as u64), Animation::new(std::time::Duration::from_millis(400)), |e, t| {
        // Out to -8 at a fifth of the way, +8 at two fifths, -8, +8, and home.
        let k = t * 5.;
        let x = match k as u32 {
            0 => -8. * k,
            1 => -8. + 16. * (k - 1.),
            2 => 8. - 16. * (k - 2.),
            3 => -8. + 16. * (k - 3.),
            _ => 8. * (5. - k).max(0.),
        };
        e.relative().left(px(x))
    })
    .into_any_element()
}

/// Something pressed on a card that must not press the card too (a card that opens, a button on it that runs).
pub fn no_pick(el: impl IntoElement) -> Div {
    div().flex_none().on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation()).child(el)
}

thread_local! {
    static AWAY: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
    /// The window's screen scale (1.5 at 150 %), noted once a frame by the window (`set_screen_scale`).
    static SCALE: std::cell::Cell<f32> = const { std::cell::Cell::new(1.) };
}

/// How many of the screen's dots a point is, on the screen the window is on: for what is worked out where the window
/// isn't at hand (whether a picture has the dots for its box).
pub fn screen_scale() -> f32 {
    SCALE.with(|s| s.get())
}

pub fn set_screen_scale(scale: f32) {
    SCALE.with(|s| s.set(scale.max(0.5)));
}

/// Whether what moves stands still while Bloxkeep's window is behind another (Settings > Appearance; on unless turned
/// off): it keeps the processor and the graphics card for the game in front.
pub fn still_behind() -> bool {
    crate::prefs::get("stillBehind").and_then(|v| v.as_bool()).unwrap_or(true)
}

thread_local! {
    /// When the mouse last moved over the window while another app was in front.
    static MOUSE_OVER: std::cell::Cell<Option<std::time::Instant>> = const { std::cell::Cell::new(None) };
}

/// How long a mouse moved over the window, with another app in front, keeps what moves moving.
const MOUSE_WAKES: std::time::Duration = std::time::Duration::from_millis(2500);

/// Whether the mouse moved over the window a moment ago while another app was in front: someone is looking at it, so
/// what moves goes on smoothly (the theme and the hover motion stood still between moves and jumped on each one).
pub fn mouse_over_lately() -> bool {
    MOUSE_OVER.with(|m| m.get().is_some_and(|t| t.elapsed() < MOUSE_WAKES))
}

/// Watches the mouse over the whole window while another app is in front (nothing to see; the shell's last layer).
pub fn mouse_watch() -> AnyElement {
    canvas(
        |_, _, _| {},
        |_, _, window, _| {
            if window.is_window_active() {
                return;
            }
            window.on_mouse_event(|_: &MouseMoveEvent, phase, window, _| {
                if phase != DispatchPhase::Bubble {
                    return;
                }
                let was = mouse_over_lately();
                MOUSE_OVER.with(|m| m.set(Some(std::time::Instant::now())));
                // (Standing still: drawn again so it starts moving at once; once moving, it draws itself.)
                if !was {
                    window.refresh();
                }
            });
        },
    )
    .absolute()
    .size_0()
    .into_any_element()
}

/// Set by the window as it draws: true while another app is in front (Roblox, mostly).
pub fn set_away(away: bool) {
    // (BLOXKEEP_SHOT_FRONT: a test build measured as if it stood in front, whatever is.)
    #[cfg(feature = "shot")]
    let away = away && std::env::var("BLOXKEEP_SHOT_FRONT").is_err();
    AWAY.with(|a| a.set(away));
}

/// Whether a loop (a turning mark, breathing dots, a ring going round) runs now: only while Bloxkeep's window is in
/// front. Every frame of a loop draws the whole window again, so with Roblox in front they stand still and Bloxkeep
/// draws nothing for them; the window draws again as it comes back, and they go on.
pub fn looping() -> bool {
    !AWAY.with(|a| a.get())
}

thread_local! {
    /// Each marquee's words, how wide they are and how wide their box is, as last drawn (by its id).
    static MARQUEES: std::cell::RefCell<std::collections::HashMap<&'static str, (String, f32, f32)>> = Default::default();
}

thread_local! {
    /// Each marquee's clock (by its id): the words it runs, the seconds run before, and since when it runs now.
    static MARQUEE_CLOCKS: std::cell::RefCell<std::collections::HashMap<&'static str, (String, f32, Option<std::time::Instant>)>> = Default::default();
}

/// How long marquee `id` has run with `text` (new words start at 0), going on only while `running`.
fn marquee_clock(id: &'static str, text: &str, running: bool) -> f32 {
    MARQUEE_CLOCKS.with(|m| {
        let mut m = m.borrow_mut();
        let k = m.entry(id).or_insert_with(|| (text.to_string(), 0., None));
        if k.0 != text {
            *k = (text.to_string(), 0., None);
        }
        match (running, k.2) {
            (true, None) => k.2 = Some(std::time::Instant::now()),
            (false, Some(since)) => {
                k.1 += since.elapsed().as_secs_f32();
                k.2 = None;
            }
            _ => {}
        }
        k.1 + k.2.map_or(0., |s| s.elapsed().as_secs_f32())
    })
}

/// Words that may be longer than their box (a song's title): still when they fit; else they run leftward, round and
/// round, slowly, as a music player's title does (still, cut at the box's edge, while the window is behind). The
/// box takes the width it is given; the words' size, weight and colour come from around it.
///
/// Running, the words are laid out in the box as when still, unseen, and drawn by the motion layer (motion.rs) from a
/// line shaped here with the style around them: each of their steps draws the window again, not the part of the app
/// they are in (the status bar's, 0.8 ms of layout a frame at 60 frames a second while a song with a long title played).
pub fn marquee(id: &'static str, text: String) -> Div {
    const GAP: f32 = 56.;
    const SPEED: f32 = 34.;
    let (own, room) = MARQUEES.with(|m| m.borrow().get(id).filter(|k| k.0 == text).map_or((0., 0.), |k| (k.1, k.2)));
    // (What was drawn is kept for the next frame, and one is asked for when it differs.)
    let keep = |own_side: bool, text: String| {
        canvas(
            move |bounds: Bounds<Pixels>, window, _| {
                let w = f32::from(bounds.size.width);
                MARQUEES.with(|m| {
                    let mut m = m.borrow_mut();
                    let k = m.entry(id).or_insert_with(|| (text.clone(), 0., 0.));
                    if k.0 != text {
                        *k = (text.clone(), 0., 0.);
                    }
                    let slot = if own_side { &mut k.1 } else { &mut k.2 };
                    if (*slot - w).abs() > 0.5 {
                        *slot = w;
                        window.request_animation_frame();
                    }
                });
            },
            |_, _, _, _| {},
        )
        .absolute()
        .inset_0()
    };
    let word = || div().flex_none().whitespace_nowrap().child(text.clone());
    let long = room > 0. && own > room + 1.;
    let span = own + GAP;
    // Where the words are comes from the marquee's own clock, which stands while the window is behind and goes on from
    // there: they stop where they are and go on from there, instead of jumping back to the start each time (the mouse
    // over the window and off it again started them over every few seconds).
    let said = text.clone();
    let at = move |running: bool| (marquee_clock(id, &said, running) * SPEED) % span;
    let row = div().flex().flex_none().gap(px(GAP)).child(word().relative().child(keep(true, text.clone()))).when(long, |d| d.child(word()));
    let frame = || div().relative().w_full().min_w_0().overflow_hidden().flex();
    if long && looping() {
        // (The line as the words here would be drawn: the font, size, weight and colour around them, and their line's
        // height; shaped as the box is laid out, drawn at each of the layer's frames. Its clock goes on only while the
        // layer moves, so it stands while the window is behind, as above.)
        let shaped: std::rc::Rc<std::cell::RefCell<Option<(ShapedLine, Pixels)>>> = Default::default();
        let (into, words) = (shaped.clone(), text.clone());
        let shape = canvas(
            move |_, window, _| {
                let style = window.text_style();
                let rem = window.rem_size();
                let line = window.text_system().shape_line(SharedString::from(words.clone()), style.font_size.to_pixels(rem), &[style.to_run(words.len())], None);
                *into.borrow_mut() = Some((line, style.line_height_in_pixels(rem)));
            },
            |_, _, _, _| {},
        )
        .absolute()
        .size_0();
        let running = crate::motion::place(move |b, t, window, cx| {
            let Some((line, height)) = &*shaped.borrow() else { return };
            let x = at(t.is_some());
            for from in [0., span] {
                let _ = line.paint(point(b.origin.x + px(from - x), b.origin.y), *height, TextAlign::Left, None, window, cx);
            }
        })
        .absolute()
        .inset_0();
        return frame().child(row.text_color(transparent_black())).child(shape).child(running).child(keep(false, text));
    }
    let row = if long { row.ml(px(-at(false))) } else { row };
    frame().child(row).child(keep(false, text))
}

/// A song that plays, as music apps mark it in their lists (Spotify's, Apple Music's): four short bars rising and
/// falling, each at its own pace. Low and still while it is paused, or the window is behind. They move in the motion
/// layer over the app (motion.rs), so their frames don't make the page over again.
pub fn playing_bars(_id: &'static str, live: bool, color: Hsla) -> Div {
    const TALL: f32 = 12.;
    const LOW: f32 = 3.;
    const BARS: [(f32, f32); 4] = [(0.9, 0.0), (0.7, 0.35), (1.1, 0.6), (0.8, 0.15)];
    let mut row = div().h(px(TALL)).flex_none().flex().items_end().gap(px(2.));
    for (pace, phase) in BARS {
        row = row.child(if live {
            // (Each bar in the place the row gives it, a column as tall as the row: laid out as the bars always were.)
            crate::motion::spot(3., TALL, move |b, t, window, _| {
                let h = t.map_or(LOW, |t| {
                    let wave = (std::f32::consts::TAU * ((t / pace).fract() + phase)).sin() * 0.5 + 0.5;
                    LOW + (TALL - LOW) * wave
                });
                let bar = Bounds::new(point(b.origin.x, b.bottom() - px(h)), size(b.size.width, px(h)));
                crate::motion::fill_round(window, bar, 1., color);
            })
        } else {
            div().w(px(3.)).h(px(LOW)).rounded(px(1.)).bg(color)
        });
    }
    row
}

/// What a game is doing, before the word for it: being played (a green dot whose ring spreads and fades, as a
/// stream's "live" mark; still while the window is behind) or played before (a clock with its arrow back). Both were
/// a plain dot, grey or green. `id` names its motion among its neighbours; `quiet` is the clock's colour. The ring
/// moves in the motion layer over the app (motion.rs).
pub fn state_mark(_id: &'static str, live: bool, size: f32, quiet: Hsla) -> AnyElement {
    if !live {
        return icon("history", size + 6., quiet).into_any_element();
    }
    let spread = size * 1.8;
    let ring = crate::motion::spot(size, size, move |b, t, window, _| {
        // (Still: half spread, faint.)
        let (grow, alpha) = t.map_or((spread / 2., 0.25), |t| {
            let k = (t / 1.6).fract();
            (spread * k, 0.55 * (1. - k))
        });
        let d = size + grow;
        let at = point(b.origin.x - px(grow / 2.), b.origin.y - px(grow / 2.));
        crate::motion::fill_round(window, Bounds::new(at, gpui_kit::size(px(d), px(d))), d / 2., c(OK).opacity(alpha));
    });
    div().relative().size(px(size)).flex_none().child(div().absolute().inset_0().rounded_full().bg(c(OK))).child(ring.absolute().inset_0()).into_any_element()
}

/// Something under way, as a turning mark (the web page's spin): for a button that is busy. It turns in the motion
/// layer (motion.rs), once each 0.8 s: its frames draw the window again, not the part of the app it is in.
pub fn spinner(size: f32, color: Hsla) -> AnyElement {
    if !looping() {
        return icon("refresh", size, color).into_any_element();
    }
    let file = icon_file("refresh");
    crate::motion::spot(size, size, move |b, t, window, cx| {
        // (Turned about its middle, as an icon's `with_transformation` turns it.)
        let turn = radians(t.map_or(0., |t| (t / 0.8).fract()) * std::f32::consts::TAU);
        let k = window.scale_factor();
        let m = TransformationMatrix::unit().translate(b.center().scale(k)).rotate(turn).scale(gpui_kit::size(1., 1.)).translate(b.center().scale(-k));
        let _ = window.paint_svg(b, file.clone(), None, m, color, cx);
    })
    .into_any_element()
}

/// `n` waiting shapes `w`×`h`, `gap` apart, breathing: 0.35 to 1 and back each 1.3 s, or still at 0.6 while the window
/// is behind. Each breathes in the motion layer (motion.rs): its frames draw the window again, not the page.
fn breathing(n: usize, w: f32, h: f32, gap: f32) -> AnyElement {
    // (On a picture a twentieth of white is lost on the picture's own light and dark: the blocks' own raised ground
    // there, which is what the tiles that come in its place stand on.)
    let ground = if backdrop().is_some() { c(RAISED) } else { ca(WHITE, 0.045) };
    let shapes = div().flex().flex_wrap().gap(px(gap));
    if !looping() {
        return shapes.children((0..n).map(|_| div().w(px(w)).h(px(h)).rounded(px(R_L)).bg(ground))).opacity(0.6).into_any_element();
    }
    let breath = std::rc::Rc::new(pulsating_between(0.35, 1.));
    shapes
        .children((0..n).map(|_| {
            let breath = breath.clone();
            crate::motion::spot(w, h, move |b, t, window, _| crate::motion::fill_round(window, b, R_L, ground.opacity(t.map_or(0.6, |t| breath((t / 1.3).fract())))))
        }))
        .into_any_element()
}

/// A bar of a chart as the chart comes up: it grows to its height, each a moment after the one before (cmp-grow).
pub fn grow_in(scope: impl Into<SharedString>, i: usize, part: f32, bar: Div) -> impl IntoElement {
    bar.with_animation(ElementId::NamedInteger(scope.into(), i as u64), after(80. + i as f32 * 18., 600., ease_out_quint()), move |b, t| b.h(relative((part * t).max(0.02))))
}

/// A picture that has just loaded fades in, once: the key is the picture itself, and a picture that has faded in is
/// drawn as it is from then on (`FADED`). The fade's clock is the element's own, which goes when it isn't drawn for a
/// frame: a tile cut from a long list while it was out of view (near.rs) faded in again each time it came back.
pub fn fade_in(picture: Img, of: &std::sync::Arc<Image>) -> AnyElement {
    let key = std::sync::Arc::as_ptr(of) as *const () as usize;
    if faded(key, of) {
        return picture.into_any_element();
    }
    let weak = std::sync::Arc::downgrade(of);
    picture
        .with_animation(ElementId::Integer(key as u64), Animation::new(std::time::Duration::from_millis(220)).with_easing(ease_out_quint()), move |i, t| {
            if t >= 1. {
                faded_in(key, &weak);
            }
            i.opacity(t)
        })
        .into_any_element()
}

thread_local! {
    /// The pictures that have faded in (fade_in), by their address, each held weakly: one let go (images.rs drops
    /// pictures not drawn for a while) no longer counts, and another picture later made at its address fades in as new.
    static FADED: std::cell::RefCell<(std::collections::HashMap<usize, std::sync::Weak<Image>>, usize)> = Default::default();
}

/// Whether this picture has faded in (`fade_in`) and is drawn as it is.
pub fn has_faded_in(of: &std::sync::Arc<Image>) -> bool {
    faded(std::sync::Arc::as_ptr(of) as *const () as usize, of)
}

fn faded(key: usize, of: &std::sync::Arc<Image>) -> bool {
    FADED.with(|f| f.borrow().0.get(&key).and_then(std::sync::Weak::upgrade).is_some_and(|p| std::sync::Arc::ptr_eq(&p, of)))
}

fn faded_in(key: usize, of: &std::sync::Weak<Image>) {
    FADED.with(|f| {
        let (map, room) = &mut *f.borrow_mut();
        map.insert(key, of.clone());
        // (Those let go are swept as the list doubles: what stays is about what the pictures' cache holds.)
        if map.len() > (*room).max(256) {
            map.retain(|_, p| p.strong_count() > 0);
            *room = map.len() * 2;
        }
    });
}

thread_local! {
    /// The page shown (its place and view, as the shell counts them) and since when: what comes after it is a late
    /// arrival (`arrive`).
    static PAGE_SINCE: std::cell::Cell<(u64, std::time::Instant)> = std::cell::Cell::new((u64::MAX, std::time::Instant::now()));
}

/// The shell says which page is drawn (any number that changes when the page or its view does).
pub fn page_is(key: u64) {
    PAGE_SINCE.with(|p| {
        if p.get().0 != key {
            p.set((key, std::time::Instant::now()));
        }
    });
}

/// A part of a page that comes later than the page (its data came from Roblox or the bot a moment or seconds after):
/// it fades in and settles 8 px up into place over 240 ms, as a section does on a web page that shows its parts as
/// they come (Radix's and shadcn's "fade-in slide-in-from-bottom-2"), instead of standing there all at once. One that
/// is there when the page opens (within 150 ms) just shows: the page doesn't come in slower for it. `key` names it on
/// the page: the same key shown again later (another account's list) stays put.
#[derive(IntoElement)]
pub struct Arrive {
    key: ElementId,
    el: AnyElement,
}

pub fn arrive(key: impl Into<ElementId>, el: impl IntoElement) -> Arrive {
    Arrive { key: key.into(), el: el.into_any_element() }
}

impl RenderOnce for Arrive {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        const MS: f32 = 240.;
        let late = PAGE_SINCE.with(|p| p.get().1.elapsed() > std::time::Duration::from_millis(150));
        let since = window.use_keyed_state(ElementId::NamedChild(std::sync::Arc::new(self.key.clone()), "arrive".into()), cx, move |_, _| late.then(std::time::Instant::now));
        let t = since.read(cx).map_or(1., |at| (at.elapsed().as_secs_f32() * 1000. / MS).min(1.));
        if t >= 1. {
            return div().child(self.el);
        }
        window.request_animation_frame();
        // (Quint out, as pictures fade: most of the way early, settling gently.)
        let e = 1. - (1. - t).powi(5);
        div().relative().top(px((1. - e) * 8.)).when(see_through_fades(), |d| d.opacity(e)).child(self.el)
    }
}

/// How far in something that comes and goes is: None once it has gone, 0..1 on its way in or out, 1 while it stays.
/// GPUI Base's Presence keeps the time, so what leaves is still drawn for its last beat (the web page's ".out").
pub fn present(id: impl Into<ElementId>, here: bool, ms: u64, window: &mut Window, cx: &mut App) -> Option<f32> {
    let s = Presence::new(id.into(), here).transition(Move::new(std::time::Duration::from_millis(ms)).ease(ease_out_quint())).sample(window, cx);
    (s.should_render() && (here || s.progress > 0.001)).then_some(s.progress.clamp(0., 1.))
}

/// A menu: it fades in and settles down into place as it opens (the web page's "pop") and goes back the same way as
/// it closes. The page builds it open or not; it is drawn only while it is there or leaving.
#[derive(IntoElement)]
pub struct Pop {
    key: SharedString,
    open: bool,
    menu: AnyElement,
    rising: bool,
}

pub fn pop(key: impl Into<SharedString>, open: bool, menu: impl IntoElement) -> Pop {
    Pop { key: key.into(), open, menu: menu.into_any_element(), rising: false }
}

impl Pop {
    /// It opens over its button, so it comes up from it (and goes back down into it) instead of dropping away from it.
    pub fn rising(mut self) -> Self {
        self.rising = true;
        self
    }
}

impl RenderOnce for Pop {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let at = present(ElementId::Name(self.key), self.open, if motion_allowed() { 185 } else { 1 }, window, cx);
        // Its ground is glass, with its shadow, so it reads as lying on top and not as part of what is under it: a menu
        // brings no ground, edge or shadow of its own (one that does lies over the glass, solid).
        let rising = self.rising;
        div().when_some(at, |d, t| {
            let offset = (1. - t) * if motion_allowed() { 7. } else { 0. };
            let d = d.relative().top(px(if rising { offset } else { -offset }));
            d.opacity(t).child(menu_glass(R_L)).child(div().relative().child(self.menu))
        })
    }
}

/// The shadow under a menu or anything else that lies over the page, `t` of the way in.
pub fn menu_shadow(t: f32) -> Vec<BoxShadow> {
    vec![
        BoxShadow { color: hsla(0., 0., 0., if light() { 0.14*t } else { 0.29*t }), offset: point(px(0.), px(12.)), blur_radius: px(32.), spread_radius: px(0.), inset: false },
        BoxShadow { color: hsla(0., 0., 0., 0.14 * t), offset: point(px(0.), px(2.)), blur_radius: px(6.), spread_radius: px(0.), inset: false },
    ]
}

// ───────────────────────── dialogs ─────────────────────────
// The web page's dialog (app.css .modal): a head with the title and an × that closes it, then the body, then a foot
// with the buttons, the head and the foot cut off from the body by a hairline. GPUI Component's Dialog keeps the
// cover, the coming and going and the keys; these are what goes in it.

/// The width of most dialogs (app.css .modal: 520), and of the sign-in one (.modal.auth: 420).
pub const DIALOG_W: f32 = 520.;
/// Bloxkeep owns its animation preferences. The installer uses the OS policy separately.
pub fn motion_allowed() -> bool {
    crate::prefs::get("popupMotion").and_then(|v| v.as_bool()).unwrap_or(true)
}
pub const DIALOG_AUTH_W: f32 = 420.;

/// A dialog in the web page's frame: no padding of GPUI Component's own (the head, body and foot bring theirs), and
/// the head as its title. `close` is what the × does (the same as the dialog's Cancel or Close).
pub fn framed(dialog: Dialog, title: impl Into<SharedString>, close_tip: impl Into<SharedString>, close: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static) -> Dialog {
    dialog.close_button(false).entrance(gpui_kit::component::dialog::DialogEntrance::FadeSlide).rounded(px(R_HERO)).p_0().gap_0().title(dialog_head(title, close_tip, close))
}

/// Esc does what the dialog's × does, for one that may hold something typed: `close` closes it, or asks first.
pub fn esc_closes(dialog: Dialog, close: impl Fn(&mut Window, &mut App) + 'static) -> Dialog {
    dialog.keyboard(true).on_cancel(move |_, window, cx| {
        close(window, cx);
        // (Closed there, or kept open by its question: the dialog itself does nothing more.)
        false
    })
}

/// The sign-in dialog's frame (app.css .modal.auth): its title in the middle and no hairline under it, the × at the
/// top right.
pub fn framed_center(dialog: Dialog, title: impl Into<SharedString>, close_tip: impl Into<SharedString>, close: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static) -> Dialog {
    dialog.close_button(false).entrance(gpui_kit::component::dialog::DialogEntrance::FadeSlide).rounded(px(R_HERO)).p_0().gap_0().title(
        div()
            .w_full()
            .relative()
            .pt(px(24.))
            .px(px(48.))
            .flex()
            .justify_center()
            .child(div().text_size(px(T_GROUP)).line_height(px(24.)).font_weight(FontWeight::SEMIBOLD).text_color(c(TEXT)).text_center().child(title.into()))
            .child(div().absolute().top(px(10.)).right(px(10.)).child(dialog_x(close_tip, close))),
    )
}

/// What the app refused, in a red box (app.css .form-error), under the boxes it is about.
pub fn form_error(text: impl Into<SharedString>) -> Div {
    div().w_full().px(px(12.)).py(px(9.)).rounded(px(R_M)).bg(ca(BAD, 0.12)).border_1().border_color(ca(BAD, 0.35)).text_size(px(T_M)).line_height(px(19.)).text_color(mix(c(BAD), c(WHITE), 0.35)).child(text.into())
}

/// The × of a dialog.
pub fn dialog_x(tip: impl Into<SharedString>, close: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static) -> IconButton {
    IconButton::new("dialog-x", "x").size(32.).round().tip(tip).on_click(close)
}

/// A dialog's head: its title (app.css .modal-head h3: 18 px, 650) and the ×, over a hairline.
pub fn dialog_head(title: impl Into<SharedString>, close_tip: impl Into<SharedString>, close: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static) -> Div {
    div()
        .w_full()
        .flex()
        .items_center()
        .gap(px(12.))
        .pl(px(24.))
        .pr(px(14.))
        .pt(px(17.))
        .pb(px(9.))
        .child(div().min_w_0().flex_1().text_size(px(T_GROUP)).line_height(px(24.)).font_weight(FontWeight::SEMIBOLD).text_color(c(TEXT)).child(title.into()))
        .child(dialog_x(close_tip, close))
}

/// A dialog's body (.modal-body: 24 px at the sides). GPUI Component already leaves 8 px under the head.
/// The body is never taller than the window leaves it: the dialog keeps DIALOG_GUTTER clear above and below (off the
/// title bar), its head and foot stay put, and only the body scrolls, its bar always shown while there is more.
pub fn dialog_body(content: impl IntoElement) -> DialogBody {
    DialogBody { content: content.into_any_element(), foot: true }
}

impl DialogBody {
    /// Of a dialog without a foot: it has that room too.
    pub fn no_foot(mut self) -> Self {
        self.foot = false;
        self
    }
}

/// What a dialog keeps clear of the window's top and bottom edges.
pub const DIALOG_GUTTER: f32 = 56.;
/// A dialog's head and foot together, with GPUI Component's gaps between them and the body (dialog_head ≈ 58,
/// dialog_foot ≈ 69, two gaps of 8 and the hairline frame).
const DIALOG_CHROME: f32 = 146.;
/// The foot's share of it, with its gap.
const DIALOG_FOOT: f32 = 77.;

#[derive(IntoElement)]
pub struct DialogBody {
    content: AnyElement,
    foot: bool,
}

impl RenderOnce for DialogBody {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let room = (f32::from(window.viewport_size().height) - 2. * DIALOG_GUTTER - DIALOG_CHROME + if self.foot { 0. } else { DIALOG_FOOT }).max(120.);
        let h = window.with_element_namespace("dialog-body", |w| w.use_keyed_state("scroll", cx, |_, _| ScrollHandle::new())).read(cx).clone();
        // (GPUI draws a clipping box that lies wholly outside the body's clip unclipped: a picture in a box with
        // overflow_hidden, scrolled below the body, showed over the foot. Pictures in a body keep their own corners.)
        div()
            .relative()
            .w_full()
            .child(div().id("dialog-body").w_full().max_h(px(room)).overflow_y_scroll().track_scroll(&h).px(px(24.)).pt(px(8.)).pb(px(18.)).child(self.content))
            .child(div().absolute().top_0().bottom_0().right(px(4.)).w(px(10.)).child(gpui_kit::component::scroll::Scrollbar::vertical(&h).id("dialog-body-bar").mode(gpui_kit::component::scroll::ScrollbarMode::Scrolling).viewport_from_layout()))
    }
}

/// A dialog's foot (.modal-foot): its buttons at the right, over a hairline. Put the buttons (or a row of them) in.
pub fn dialog_foot() -> Div {
    div().w_full().flex().items_center().justify_end().gap(px(10.)).px(px(24.)).pt(px(12.)).pb(px(16.)).rounded_b(px(R_HERO)).bg(ca(TEXT,0.035))
}

/// Someone's face in a list (an account in a file, in the launch order): their picture, or their initials on a
/// raised square while there is none (the web page's .avatar .initials).
pub fn face(name: &str, picture: Option<std::sync::Arc<Image>>, size: f32) -> Div {
    let initials: String = name.split_whitespace().filter_map(|w| w.chars().next()).take(2).flat_map(char::to_uppercase).collect();
    let initials = if initials.is_empty() { "?".to_string() } else { initials };
    let r = (size * 0.3).round();
    div()
        .size(px(size))
        .flex_none()
        .flex()
        .items_center()
        .justify_center()
        .rounded(px(r))
        .bg(c(RAISED_2))
        .border_1()
        .border_color(ca(WHITE, 0.08))
        .text_size(px((size * 0.36).round()))
        .font_weight(FontWeight::SEMIBOLD)
        .text_color(c(TEXT_2))
        .map(|d| match picture {
            Some(p) => d.child(img(p).size_full().rounded(px(r))),
            None => d.child(initials),
        })
}

/// A drag handle's dots at the start of a row you can put in order (the web page's grip).
pub fn grip() -> Svg {
    icon("grip", 15., c(MUTED))
}

/// A list that scrolls inside a dialog or a card, at most `max_h` tall, with its scrollbar always there so a list
/// longer than its box can be seen to go on (its rows fade at an edge they go on past, as every scrolling box's:
/// scrolled::EDGE). `handle` keeps where it is.
pub fn scroll_list(id: impl Into<ElementId>, handle: &ScrollHandle, max_h: f32, content: impl IntoElement) -> Div {
    div()
        .relative()
        .w_full()
        .rounded(px(R_M))
        .border_1()
        .border_color(c(LINE))
        .bg(ca(WHITE, 0.02))
        .child(div().id(id).max_h(px(max_h)).overflow_y_scroll().track_scroll(handle).pl(px(10.)).pr(px(16.)).child(content))
        .child(gpui_kit::base::Scrollbar::vertical(handle).mode(gpui_kit::base::ScrollbarMode::Scrolling))
}

/// The same notice said again: it gives a short sideways shake instead of sliding in anew (the web page's "nudge").
pub fn nudge(n: u32, notice: impl IntoElement) -> impl IntoElement {
    div().child(notice).with_animation(ElementId::NamedInteger("nudge".into(), n as u64), Animation::new(std::time::Duration::from_millis(300)), |d, t| {
        d.left(px(-6. * (t * std::f32::consts::TAU).sin() * (1. - t)))
    })
}

/// A notice as it appears: it drops into place from above, a little past it and back (the web page's toast, which
/// rose from the foot; here it sits in the title bar, over no button of the page).
pub fn slide_in(key: impl Into<SharedString>, notice: impl IntoElement + Styled + 'static) -> impl IntoElement {
    notice.with_spring(ElementId::Name(key.into()), SpringAnimation::new(BOUNCE_SOFT).to(true).from(!motion_allowed()), |n, p| n.opacity(p.0.clamp(0., 1.)).mt(px((p.0 - 1.) * 12.)))
}

/// Tiles still on their way: the shapes they will have, breathing.
pub fn waiting_tiles(n: usize, w: f32, gap: f32) -> AnyElement {
    breathing(n, w, w + 58., gap)
}

/// Rows still on their way (a list of people, of lines): the same, as bars.
pub fn waiting_rows(n: usize, w: f32, h: f32, gap: f32) -> AnyElement {
    breathing(n, w, h, gap)
}

/// A page still on its way (a profile, a community), `inner` wide inside the page's margins: its head as one block
/// `head` tall, a row of short bars (its tabs, its numbers) and two blocks under them, breathing as the tiles do. A
/// lone "Loading…" in the middle of an empty page read as stuck for the seconds Roblox takes.
pub fn waiting_page(inner: f32, head: f32) -> AnyElement {
    let inner = inner.max(120.);
    div()
        .w_full()
        .min_h_0()
        .overflow_hidden()
        .px(px(PAGE_X))
        .flex()
        .flex_col()
        .gap(px(14.))
        .child(breathing(1, inner, head, 0.))
        .child(breathing(4, ((inner - 3. * 10.) / 4.).min(120.).floor(), 34., 10.))
        .child(breathing(2, ((inner - GRID_GAP) / 2.).floor(), 180., GRID_GAP))
        .into_any_element()
}

/// A talk's lines still on their way: bubbles of a few widths, theirs at the left and the account's own at the right.
pub fn waiting_talk() -> AnyElement {
    const LINES: [(f32, bool); 6] = [(240., false), (180., false), (300., true), (150., false), (260., true), (200., true)];
    div()
        .flex()
        .flex_col()
        .gap(px(8.))
        .children(LINES.iter().map(|&(w, mine)| div().flex().when(mine, |d| d.justify_end()).child(breathing(1, w, 39., 0.))))
        .into_any_element()
}

/// How well a game's name answers what was typed, as a player types it: None when it doesn't, lower is better. The
/// name and the words are folded and their marks (emoji, brackets, "+", "[UPD]") read as spaces, then, best first: the
/// whole name, its start, a word's start, its initials ("gpo" Grand Piece Online, "ps99" Pet Simulator 99, "bf" Blox
/// Fruits), anywhere in it, run together ("growagarden"), each word typed starting a word of it ("gun for"), one
/// letter wrong in a word of 4 or more ("bloks", "simulatr"), and its letters in order ("gnfrg"). A plain "contains"
/// found nothing for any of those.
pub fn name_match(name: &str, typed: &str) -> Option<u32> {
    let norm = |t: &str| folded(t).chars().map(|ch| if ch.is_alphanumeric() { ch } else { ' ' }).collect::<String>().split_whitespace().collect::<Vec<_>>().join(" ");
    let (n, q) = (norm(name), norm(typed));
    if q.is_empty() {
        return Some(0);
    }
    let words: Vec<&str> = n.split(' ').filter(|w| !w.is_empty()).collect();
    let (compact, qc) = (n.replace(' ', ""), q.replace(' ', ""));
    let initials: String = words.iter().map(|w| if w.chars().all(|ch| ch.is_ascii_digit()) { (*w).to_string() } else { w.chars().take(1).collect() }).collect();
    let typed_words: Vec<&str> = q.split(' ').collect();
    if n == q {
        return Some(0);
    }
    if n.starts_with(&q) {
        return Some(1);
    }
    if words.iter().any(|w| w.starts_with(&q)) {
        return Some(2);
    }
    if qc.chars().count() >= 2 && initials.starts_with(&qc) {
        return Some(3);
    }
    if n.contains(&q) {
        return Some(4);
    }
    if compact.contains(&qc) {
        return Some(5);
    }
    if typed_words.iter().all(|t| words.iter().any(|w| w.starts_with(t))) {
        return Some(6);
    }
    // One letter wrong, left out or added in each word typed of 4 letters or more (shorter ones still start a word).
    let near = |t: &str| {
        let tl = t.chars().count();
        words.iter().any(|w| {
            if tl < 4 {
                return w.starts_with(t);
            }
            let head: String = w.chars().take(tl).collect();
            edits(t, w) <= 1 || edits(t, &head) <= 1 || (w.chars().count() > tl && edits(t, &w.chars().take(tl + 1).collect::<String>()) <= 1)
        })
    };
    if typed_words.iter().any(|t| t.chars().count() >= 4) && typed_words.iter().all(|t| near(t)) {
        return Some(7);
    }
    if qc.chars().count() >= 4 {
        let mut letters = compact.chars();
        if qc.chars().all(|ch| letters.any(|x| x == ch)) {
            return Some(8);
        }
    }
    None
}

/// Letters to change, add, take away or swap with the next to make one word the other (Damerau's: "grnad" is one
/// step from "grand", as a quick hand types it).
fn edits(a: &str, b: &str) -> usize {
    let (a, b): (Vec<char>, Vec<char>) = (a.chars().collect(), b.chars().collect());
    let mut d = vec![vec![0usize; b.len() + 1]; a.len() + 1];
    for (i, row) in d.iter_mut().enumerate() {
        row[0] = i;
    }
    for j in 0..=b.len() {
        d[0][j] = j;
    }
    for i in 1..=a.len() {
        for j in 1..=b.len() {
            let cost = usize::from(a[i - 1] != b[j - 1]);
            let mut best = (d[i - 1][j] + 1).min(d[i][j - 1] + 1).min(d[i - 1][j - 1] + cost);
            if i > 1 && j > 1 && a[i - 1] == b[j - 2] && a[i - 2] == b[j - 1] {
                best = best.min(d[i - 2][j - 2] + 1);
            }
            d[i][j] = best;
        }
    }
    d[a.len()][b.len()]
}

/// The games that answer what was typed, best first (name_match), the order they had kept among equals.
pub fn ranked<T>(items: impl IntoIterator<Item = T>, typed: &str, name: impl Fn(&T) -> &str) -> Vec<T> {
    let mut hits: Vec<(u32, usize, T)> = items.into_iter().enumerate().filter_map(|(i, x)| name_match(name(&x), typed).map(|s| (s, i, x))).collect();
    hits.sort_by_key(|(s, i, _)| (*s, *i));
    hits.into_iter().map(|(_, _, x)| x).collect()
}

/// Words as a search compares them: lower case, Vietnamese accents taken off, đ as d (ui/src/text.ts's fold).
pub fn folded(text: &str) -> String {
    const GROUPS: [(&str, char); 7] = [
        ("àáảãạăằắẳẵặâầấẩẫậ", 'a'),
        ("èéẻẽẹêềếểễệ", 'e'),
        ("ìíỉĩị", 'i'),
        ("òóỏõọôồốổỗộơờớởỡợ", 'o'),
        ("ùúủũụưừứửữự", 'u'),
        ("ỳýỷỹỵ", 'y'),
        ("đ", 'd'),
    ];
    text.chars()
        .flat_map(char::to_lowercase)
        .map(|ch| if ch.is_ascii() { ch } else { GROUPS.iter().find(|(from, _)| from.contains(ch)).map_or(ch, |(_, to)| *to) })
        .collect()
}

/// `folded` with every mark a space, so "anti afk" finds "Anti-AFK" and "@name" its name.
pub fn plain(text: &str) -> String {
    folded(text).chars().map(|ch| if ch.is_whitespace() || ch.is_ascii_punctuation() || "–—…“”‘’·、。「」".contains(ch) { ' ' } else { ch }).collect()
}

/// The words of a search, each looked for by itself (`has_words`).
pub fn search_words(q: &str) -> Vec<String> {
    plain(q).split_whitespace().map(str::to_string).collect()
}

/// Words said around what is looked for ("đổi ngôn ngữ", "turn off sound"): left out when the search with them finds
/// nothing. None when there are no such words, or nothing else.
pub fn looser(words: &[String]) -> Option<Vec<String>> {
    const AROUND: [&str; 26] = [
        "doi", "bat", "tat", "chinh", "sua", "dat", "chon", "mo", "xem", "cach", "cai", "lam", "sao", "o", "dau", "change", "set", "turn", "on", "off", "enable", "disable", "how", "to", "the", "my",
    ];
    let rest: Vec<String> = words.iter().filter(|w| !AROUND.contains(&w.as_str())).cloned().collect();
    (!rest.is_empty() && rest.len() < words.len()).then_some(rest)
}

/// Whether each of `words` is in `text` (made `plain`): a short one only where a word starts, so "ram" isn't in "program".
pub fn has_words(words: &[String], text: &str) -> bool {
    words.iter().all(|w| {
        if w.len() >= 4 || !w.is_ascii() {
            return text.contains(w.as_str());
        }
        text.match_indices(w.as_str()).any(|(i, _)| i == 0 || text.as_bytes()[i - 1] == b' ')
    })
}

#[cfg(test)]
mod search_words_tests {
    use super::{has_words, looser, plain, search_words};

    #[test]
    fn found_word_by_word() {
        let has = |q: &str, text: &str| has_words(&search_words(q), &plain(text));
        assert!(has("anti afk", "Chống AFK Anti-AFK"));
        assert!(has("file lỗi", "Nhật ký lỗi file lỗi"));
        assert!(has("fps", "Giới hạn FPS"));
        assert!(has("rejoin auto", "Auto-rejoin"));
        assert!(!has("ram", "Program"));
        assert!(!has("nền tối", "Màu nền"));
    }

    #[test]
    fn the_words_around_are_left_out() {
        let q = search_words("đổi ngôn ngữ");
        assert!(!has_words(&q, &plain("Ngôn ngữ")));
        assert!(has_words(&looser(&q).unwrap(), &plain("Ngôn ngữ")));
        assert_eq!(looser(&search_words("tắt")), None);
        assert_eq!(looser(&search_words("dọn ram")), None);
    }
}

#[cfg(test)]
mod name_match_tests {
    use super::name_match;

    /// What a player types for the games in a user's list, and what must come of it.
    #[test]
    fn finds_as_players_type() {
        let hit = |name: &str, typed: &str| name_match(name, typed).is_some();
        assert!(hit("Grand Piece Online", "gpo"));
        assert!(hit("Blox Fruits", "bf"));
        assert!(hit("Pet Simulator 99", "ps99"));
        assert!(hit("Pet Simulator 99", "pet sim"));
        assert!(hit("Grow a Garden", "growagarden"));
        assert!(hit("Blox Fruits", "fruts"));
        assert!(hit("Blox Fruits", "blxo fruits"));
        assert!(hit("Grow a Garden", "gardne"));
        assert!(hit("Tap Simulator REBORN", "simulatr"));
        assert!(hit("+1 Gun Forge", "gun forge"));
        assert!(hit("+1 Gun Forge", "1 gun"));
        assert!(hit("[🎃HALLOWEEN PT 2] Grand Piece Online", "grand piece"));
        assert!(hit("Steal An Egg 🥚", "steal egg"));
        assert!(hit("Bắn Cá Online", "ban ca"));
        assert!(!hit("Adopt Me!", "blox"));
        assert!(!hit("Murder Mystery 2", "gpo"));
        // Best first: its start before a word's start before initials before a letter wrong.
        assert!(name_match("Blox Fruits", "blox") < name_match("Super Blox Fight", "blox"));
        assert!(name_match("Grand Piece Online", "gpo") < name_match("Grand Piece Online", "grnad"));
    }
}

/// How full a figure (CPU, RAM, GPU percent) has to be to read busy, and near the limit.
pub const LOAD_BUSY: f64 = 75.;
pub const LOAD_FULL: f64 = 90.;

/// A load figure's colour: as text until busy, then orange, then red near the limit.
pub fn load_colour(pct: f64) -> Hsla {
    c(if pct >= LOAD_FULL { BAD } else if pct >= LOAD_BUSY { WARN } else { TEXT_2 })
}

/// A ring filled to `pct` from the top, clockwise: a figure's gauge, `size` across, its line `width`, the filled part
/// `tone` over a quiet track.
pub fn ring(pct: f32, size: f32, width: f32, tone: Hsla) -> impl IntoElement {
    ring_on(pct, size, width, tone, c(LINE))
}

/// The same over a track of its own colour (the desktop widgets' glass).
pub fn ring_on(pct: f32, size: f32, width: f32, tone: Hsla, track: Hsla) -> impl IntoElement {
    canvas(|_, _, _| (), move |b, _, window, _| paint_ring(b, pct / 100., width, tone, track, window)).size(px(size)).flex_none()
}

/// That ring painted in `b`, `part` of it (0 to 1) filled.
pub fn paint_ring(b: Bounds<Pixels>, part: f32, width: f32, tone: Hsla, track: Hsla, window: &mut Window) {
    let (part, size) = (part.clamp(0., 1.), f32::from(b.size.width));
    let r = (size - width) / 2.;
    let (x0, y0) = (f32::from(b.origin.x) + size / 2., f32::from(b.origin.y) + size / 2.);
    let at = |t: f32| {
        let a = t * std::f32::consts::TAU - std::f32::consts::FRAC_PI_2;
        point(px(x0 + r * a.cos()), px(y0 + r * a.sin()))
    };
    // An arc from one part of the ring to another, in halves (an arc of over half a turn draws wrong).
    let arc = |window: &mut Window, to: f32, colour: Hsla| {
        let to = to.min(0.9995);
        let mut pb = PathBuilder::stroke(px(width));
        pb.move_to(at(0.));
        if to > 0.5 {
            pb.arc_to(point(px(r), px(r)), px(0.), false, true, at(0.5));
        }
        pb.arc_to(point(px(r), px(r)), px(0.), false, true, at(to));
        if let Ok(path) = pb.build() {
            window.paint_path(path, colour);
        }
    };
    arc(window, 1., track);
    if part > 0.004 {
        arc(window, part, tone);
    }
}

/// A page's word in the middle of its empty space: nothing here yet, reading…, why not.
pub fn empty_note(text: String) -> Div {
    div().flex_1().flex().items_center().justify_center().child(note_ground(text_block(text)))
}

fn text_block(text: String) -> Div {
    div().text_size(px(T_M)).text_color(c(MUTED)).child(text)
}

/// What a page says when it has nothing to show, on a ground of its own where the panel is clear over the theme's
/// picture (glass on the blocks only): the picture ran through the words there.
pub fn note_ground(words: Div) -> Div {
    if !crate::theme::glass_blocks() {
        return words;
    }
    block_of(R_L, block_ground()).px(px(28.)).py(px(20.)).child(words)
}

/// A quiet line under a form's field.
pub fn small_note(text: String) -> Div {
    div().text_size(px(T_S)).line_height(px(17.)).text_color(c(MUTED)).child(text)
}

/// A whole number with its thousands marked: 1.234 in Vietnamese, 1,234 in English.
/// A number that changes while it is watched (a game's stats as reports come in): each digit in the room of the font's
/// widest one at `size` and `weight`, centred in it, so the number keeps its width and its other digits their places as
/// it counts. The app's font has no tabular figures (its "tnum" changes nothing), so 1s and 8s made the number grow and
/// shrink with every report and everything beside it moved. Words without a digit, or long ones, stay plain text.
pub fn steady_number(text: impl Into<SharedString>, size: f32, weight: FontWeight, cx: &App) -> AnyElement {
    let text: SharedString = text.into();
    if !text.chars().any(|ch| ch.is_ascii_digit()) || text.chars().count() > 24 {
        return div().min_w_0().truncate().child(text).into_any_element();
    }
    let digit_w = digit_room(size, weight, cx);
    let mut row = div().flex().flex_none().items_baseline().whitespace_nowrap();
    let mut run = String::new();
    for ch in text.chars() {
        if ch.is_ascii_digit() {
            if !run.is_empty() {
                row = row.child(div().flex_none().child(std::mem::take(&mut run)));
            }
            row = row.child(div().flex_none().w(px(digit_w)).flex().justify_center().child(ch.to_string()));
        } else {
            run.push(ch);
        }
    }
    if !run.is_empty() {
        row = row.child(div().flex_none().child(run));
    }
    row.into_any_element()
}

/// The widest digit's advance in the app's font at `size` and `weight`, measured once for each.
fn digit_room(size: f32, weight: FontWeight, cx: &App) -> f32 {
    thread_local! {
        static ROOM: std::cell::RefCell<Vec<((u32, u32), f32)>> = const { std::cell::RefCell::new(Vec::new()) };
    }
    let key = (size.to_bits(), weight.0.to_bits());
    if let Some(w) = ROOM.with(|r| r.borrow().iter().find(|(k, _)| *k == key).map(|(_, w)| *w)) {
        return w;
    }
    let ts = cx.text_system();
    let mut f = gpui_kit::font(font_name());
    f.weight = weight;
    let id = ts.resolve_font(&f);
    let w = ('0'..='9').filter_map(|d| ts.advance(id, px(size), d).ok()).map(|a| f32::from(a.width)).fold(0f32, f32::max);
    let w = if w > 0. { w } else { size * 0.62 };
    ROOM.with(|r| r.borrow_mut().push((key, w)));
    w
}

pub fn thousands(n: i64) -> String {
    crate::lang::cur().thousands(n)
}

/// A key for something worked out once and kept (a line's marks, a page's parts).
pub fn hash_of(x: impl std::hash::Hash) -> u64 {
    use std::hash::Hasher;
    let mut h = std::collections::hash_map::DefaultHasher::new();
    x.hash(&mut h);
    h.finish()
}

/// What a box holds, trimmed.
pub fn input_text(e: &Entity<InputState>, cx: &App) -> String {
    e.read(cx).value().trim().to_string()
}

/// Where a pop-up opens against its button: under or over it, lined up with its right or left edge, this far off it.
#[derive(Clone, Copy)]
pub enum PopAt {
    BelowRight(f32),
    BelowLeft(f32),
    AboveRight(f32),
    AboveLeft(f32),
    /// Right under the box, whatever its height, lined up with its left edge.
    Under,
}

/// A pop-up menu or panel (`pop`'s fade) at `at` of the box it is put in (that box `.relative()`), drawn over the page
/// and kept inside the window. One way for every page's menus (each spelled it out).
pub fn popup(at: PopAt, key: impl Into<SharedString>, open: bool, menu: impl IntoElement) -> Div {
    let menu = pop(key, open, menu);
    float(at, 1, if matches!(at, PopAt::AboveRight(_) | PopAt::AboveLeft(_)) { menu.rising() } else { menu })
}

/// `popup` for a piece that brings its own fade (a panel, a box with its own `pop`); `priority` 2 puts it over the
/// other pop-ups (a menu opened from inside one).
pub fn float(at: PopAt, priority: usize, el: impl IntoElement) -> Div {
    let (spot, anchor) = match at {
        PopAt::BelowRight(y) => (div().absolute().top(px(y)).right_0(), Anchor::TopRight),
        PopAt::BelowLeft(y) => (div().absolute().top(px(y)).left_0(), Anchor::TopLeft),
        PopAt::AboveRight(y) => (div().absolute().bottom(px(y)).right_0(), Anchor::BottomRight),
        PopAt::AboveLeft(y) => (div().absolute().bottom(px(y)).left_0(), Anchor::BottomLeft),
        PopAt::Under => (div().absolute().top(relative(1.)).left_0(), Anchor::TopLeft),
    };
    // Only while the spot it hangs from is in what the page shows of itself: kept inside the window as it is, a menu
    // whose button had scrolled away stood at the window's top over whatever was there (a user's server-country and
    // privacy menus over the account tabs).
    let seen = std::rc::Rc::new(std::cell::Cell::new(true));
    let mark = seen.clone();
    let el = anchored().anchor(anchor).snap_to_window_with_margin(px(8.)).child(el).into_any_element();
    spot.child(canvas(move |bounds: Bounds<Pixels>, window, _| mark.set(window.content_mask().bounds.contains(&bounds.origin)), |_, _, _, _| {}).absolute().size_0())
        .child(
            deferred(canvas(
                move |bounds: Bounds<Pixels>, window, cx| {
                    let mut el = Some(el).filter(|_| seen.get())?;
                    el.prepaint_as_root(bounds.origin, AvailableSpace::min_size(), window, cx);
                    Some(el)
                },
                |_, el: Option<AnyElement>, window, cx| {
                    if let Some(mut el) = el {
                        el.paint(window, cx);
                    }
                },
            ))
            .with_priority(priority),
        )
}

/// A right-click menu where the pointer is, over every other pop-up.
pub fn at_pointer(at: Point<Pixels>, el: impl IntoElement) -> AnyElement {
    deferred(anchored().position(at).snap_to_window_with_margin(px(8.)).child(el)).with_priority(2).into_any_element()
}
