//! A redrawn picture's parts that move on their own (marked in its SVG by dev/scenes/layers.py). Drawn whole and
//! sharp behind the window, the picture comes with, cut once here:
//! - its water, which the moving layer (live/water.rs) cuts into rows and slides each its own way, so the reflections
//!   break up as on real water, more toward us;
//! - what stands in front of the water over that strip (the near hills, their trees, a beach), laid back over the rows.
//!
//! A picture with grass standing before its water (Sunset) comes without it, and with it:
//! - the grass and flowers, laid over the water as they are drawn;
//! - the near ground hiding their roots, laid over them last.

use std::sync::Arc;

use gpui_kit::RenderImage;
use resvg::{
    tiny_skia::{Pixmap, Transform},
    usvg::{Node, Tree},
};

/// A box of the picture, in its own 1600 × 1000 space: x, y, width, height.
pub type Rect = [f32; 4];

/// How a picture's water is seen, which sets how it ripples (live/water.rs).
#[derive(Clone, Copy)]
pub enum Look {
    /// Across, from its shore: waves come toward us, small and many far off, long near.
    Shore,
    /// From above, a pond's surface wavering over what is under it; `slant` 0 straight down, 1 looking down at a slant
    /// (the waves longer and higher toward us).
    Above { slant: f32 },
}

/// A picture drawn split: its file, and its water.
struct Water {
    file: &'static str,
    /// The stretch that ripples: from the far shore down past the nearest water, wider than the lake (what lies beside
    /// it is under what is laid back over it).
    at: Rect,
    /// The water's own deep colour (0–255), and how much of it shows through where the water is nearest; without one,
    /// the colour of its nearest rows.
    deep: Option<([f32; 3], f32)>,
    /// How high its waves are, 1 for a lake seen from its shore: less for water far off or sheltered.
    swell: f32,
    look: Look,
}

/// A lake whose deep colour is that of its nearest rows.
const fn lake(file: &'static str, at: Rect, swell: f32) -> Water {
    Water { file, at, deep: None, swell, look: Look::Shore }
}

/// A pond seen from above: the whole picture is its water, none of it deeper looking than the rest.
const fn pond(file: &'static str, swell: f32, slant: f32) -> Water {
    Water { file, at: [0., 0., 1600., 1000.], deep: Some(([0., 0., 0.], 0.)), swell, look: Look::Above { slant } }
}

const WATER: [Water; 16] = [
    Water { file: "scene-sunset.svg", at: [440., 730., 820., 232.], deep: Some(([42., 28., 82.], 0.34)), swell: 1., look: Look::Shore },
    lake("scene-aurora.svg", [0., 620., 1600., 380.], 0.8),
    lake("scene-city.svg", [0., 800., 1600., 200.], 0.6),
    lake("scene-dalat.svg", [0., 635., 1600., 365.], 0.8),
    lake("scene-fuji.svg", [0., 600., 1600., 400.], 0.8),
    lake("scene-halong.svg", [0., 600., 1600., 400.], 1.),
    lake("scene-hoian.svg", [0., 620., 1600., 380.], 0.7),
    lake("scene-jungle.svg", [320., 680., 1056., 320.], 1.),
    lake("scene-newyear.svg", [0., 700., 1600., 210.], 0.6),
    lake("scene-nightbeach.svg", [0., 620., 1600., 240.], 1.),
    lake("scene-phongnha.svg", [0., 640., 1600., 360.], 0.7),
    lake("scene-skylanterns.svg", [0., 660., 1600., 340.], 0.8),
    lake("scene-summer.svg", [0., 550., 1600., 200.], 0.8),
    lake("scene-valentine.svg", [0., 620., 1600., 380.], 0.9),
    pond("scene-koipond.svg", 1.1, 0.),
    pond("scene-waterlilies.svg", 1.3, 1.),
];

/// One part: its picture and where it lies on the whole one.
pub struct Part {
    pub pic: Arc<RenderImage>,
    pub at: Rect,
}

pub struct Layers {
    pub water: Part,
    /// How high its waves are, and how it is seen (`Water`).
    pub swell: f32,
    pub look: Look,
    pub front: Part,
    pub sway: Option<Part>,
    pub ground: Option<Part>,
}

impl Layers {
    pub fn images(&self) -> impl Iterator<Item = &Arc<RenderImage>> {
        [&self.water, &self.front].into_iter().chain(&self.sway).chain(&self.ground).map(|p| &p.pic)
    }
}

/// Whether `file` is drawn split: a picture listed here whose SVG has its parts marked.
pub(super) fn splits(file: &str, tree: &Tree) -> bool {
    let has = |id: &str| tree.root().children().iter().any(|n| n.id() == id);
    WATER.iter().any(|w| w.file == file) && has("front")
}

/// The part the picture behind the window is drawn without.
pub(super) fn moves_alone(node: &Node) -> bool {
    node.id() == "sway"
}

/// Pixels (tiny-skia's: premultiplied) of a box of the whole picture's pixels: x0, y0, x1, y1.
struct Cut {
    px: Pixmap,
    at: (i32, i32, i32, i32),
}

/// The parts as tiny-skia drew them, before the window's colours.
pub(super) struct Raw {
    water: Cut,
    front: Cut,
    sway: Option<Cut>,
    ground: Option<Cut>,
    /// Its deep colour, swell and look (`Water`).
    deep: Option<([f32; 3], f32)>,
    swell: f32,
    look: Look,
    /// The whole picture's scale and where its corner lies (pixels).
    s: f32,
    dx: f32,
    dy: f32,
}

/// The parts of `tree`, drawn at the whole picture's scale `s` with its corner at (`dx`, `dy`) in its `w` × `h` pixels,
/// each pixel on the whole picture's own.
pub(super) fn paint(tree: &Tree, file: &str, s: f32, dx: f32, dy: f32, w: u32, h: u32) -> Option<Raw> {
    let kids = tree.root().children();
    let at = |id: &str| kids.iter().position(|n| n.id() == id);
    let (front, sway, ground) = (at("front")?, at("sway"), at("ground"));
    let water = WATER.iter().find(|w| w.file == file)?;
    let pixels = |r: Rect| {
        let x0 = ((r[0] * s + dx).floor() as i32).clamp(0, w as i32);
        let y0 = ((r[1] * s + dy).floor() as i32).clamp(0, h as i32);
        let x1 = (((r[0] + r[2]) * s + dx).ceil() as i32).clamp(x0, w as i32);
        let y1 = (((r[1] + r[3]) * s + dy).ceil() as i32).clamp(y0, h as i32);
        (x0, y0, x1, y1)
    };
    let of = |i: usize| kids[i].abs_layer_bounding_box().map(|b| [b.x(), b.y(), b.width(), b.height()]);
    let cut = |at: (i32, i32, i32, i32), keep: &dyn Fn(usize, &Node) -> bool| {
        let mut px = Pixmap::new((at.2 - at.0).max(1) as u32, (at.3 - at.1).max(1) as u32)?;
        let t = Transform::from_row(s, 0., 0., s, dx - at.0 as f32, dy - at.1 as f32);
        for (i, n) in kids.iter().enumerate() {
            if keep(i, n) {
                super::paint_node(n, t, &mut px);
            }
        }
        Some(Cut { px, at })
    };
    let lake = pixels(water.at);
    Some(Raw {
        // (The grain over the water too, as over the whole picture.)
        water: cut(lake, &|i, n| i < front || n.id() == "grain")?,
        front: cut(lake, &|i, _| i == front)?,
        sway: sway.and_then(|w| cut(pixels(of(w)?), &|i, _| i == w)),
        ground: ground.and_then(|g| cut(pixels(of(g)?), &|i, _| i == g)),
        deep: water.deep,
        swell: water.swell,
        look: water.look,
        s,
        dx,
        dy,
    })
}

/// The parts in the window's colours (blue, green, red, alpha, as GPUI keeps them), with what the moving layer needs.
pub(super) struct Px {
    water: (image::RgbaImage, Rect),
    swell: f32,
    look: Look,
    front: (image::RgbaImage, Rect),
    sway: Option<(image::RgbaImage, Rect, (i32, i32))>,
    ground: Option<(image::RgbaImage, Rect)>,
}

impl Raw {
    /// The box of the picture a cut covers.
    fn rect(&self, c: &Cut) -> Rect {
        let (x0, y0, x1, y1) = c.at;
        [(x0 as f32 - self.dx) / self.s, (y0 as f32 - self.dy) / self.s, (x1 - x0) as f32 / self.s, (y1 - y0) as f32 / self.s]
    }

    /// In the window's colours: over the picture's own colour `under`, under its `veil` (0–255, and its strength), as
    /// scene.rs `draw` does the whole picture, `pic` (already so).
    pub(super) fn finish(self, pic: &image::RgbaImage, under: (f32, f32, f32), veil: Option<(f32, f32, f32, f32)>) -> Px {
        let veiled = |c: [f32; 3]| match veil {
            Some((vr, vg, vb, va)) => [c[0] * (1. - va) + vr * va, c[1] * (1. - va) + vg * va, c[2] * (1. - va) + vb * va],
            None => c,
        };
        let bgra = |c: [f32; 3], a: u8| image::Rgba([c[2].round() as u8, c[1].round() as u8, c[0].round() as u8, a]);
        let (w, h) = (|c: &Cut| c.px.width(), |c: &Cut| c.px.height());
        // The water: opaque, over the picture's colour. Looked down into nearer us, it gives back less of the sky and
        // the hills and shows more of its own deep colour (the far water, seen at a slant, is a mirror).
        let rows = h(&self.water).max(1) as f32;
        let seen = |x: u32, y: u32| {
            let p = self.water.px.pixel(x, y).unwrap_or_else(|| resvg::tiny_skia::ColorU8::from_rgba(0, 0, 0, 0).premultiply());
            let left = 1. - p.alpha() as f32 / 255.;
            [p.red() as f32 + under.0 * left, p.green() as f32 + under.1 * left, p.blue() as f32 + under.2 * left]
        };
        // (Without its own: the colour of the nearest twentieth of the water, a little darker.)
        let (deep, most) = self.deep.unwrap_or_else(|| {
            let (ww, hh) = (w(&self.water), h(&self.water));
            let from = hh - (hh / 20).max(1);
            let mut sum = [0f64; 3];
            for y in from..hh {
                for x in (0..ww).step_by(4) {
                    let c = seen(x, y);
                    for i in 0..3 {
                        sum[i] += c[i] as f64;
                    }
                }
            }
            let n = ((hh - from) as f64 * ww.div_ceil(4) as f64).max(1.);
            ([0, 1, 2].map(|i| (sum[i] / n) as f32 * 0.85), 0.3)
        });
        let water = image::RgbaImage::from_fn(w(&self.water), h(&self.water), |x, y| {
            let mut c = seen(x, y);
            let k = most * (y as f32 / rows).powf(1.4);
            for i in 0..3 {
                c[i] += (deep[i] - c[i]) * k;
            }
            bgra(veiled(c), 255)
        });
        // What lies over it: the whole picture's own pixels (its grain with them) in the part's shape.
        let lifted = |c: &Cut| {
            image::RgbaImage::from_fn(w(c), h(c), |x, y| {
                let a = c.px.pixel(x, y).map_or(0, |p| p.alpha());
                let (px, py) = ((c.at.0 + x as i32) as u32, (c.at.1 + y as i32) as u32);
                let q = pic.get_pixel_checked(px, py).copied().unwrap_or(image::Rgba([0, 0, 0, 0]));
                image::Rgba([q[0], q[1], q[2], a])
            })
        };
        let sway = self.sway.as_ref().map(|g| (Self::grass(g, &veiled), self.rect(g), (g.at.0, g.at.1)));
        Px {
            water: (water, self.rect(&self.water)),
            swell: self.swell,
            look: self.look,
            front: (lifted(&self.front), self.rect(&self.front)),
            sway,
            ground: self.ground.as_ref().map(|g| (lifted(g), self.rect(g))),
        }
    }
    /// The grass `g` in the window's colours: its own, straight, veiled.
    fn grass(g: &Cut, veiled: &dyn Fn([f32; 3]) -> [f32; 3]) -> image::RgbaImage {
        let bgra = |c: [f32; 3], a: u8| image::Rgba([c[2].round() as u8, c[1].round() as u8, c[0].round() as u8, a]);
        image::RgbaImage::from_fn(g.px.width(), g.px.height(), |x, y| {
            let p = g.px.pixel(x, y).map(|p| p.demultiply()).unwrap_or(resvg::tiny_skia::ColorU8::from_rgba(0, 0, 0, 0));
            bgra(veiled([p.red() as f32, p.green() as f32, p.blue() as f32]), p.alpha())
        })
    }
}

impl Px {
    /// The whole picture `pic` (drawn without the grass) with its grass, still: for the frosted copy.
    pub(super) fn whole(&self, pic: &image::RgbaImage) -> image::RgbaImage {
        let mut out = pic.clone();
        let Some((img, _, (ox, oy))) = &self.sway else { return out };
        for (x, y, p) in img.enumerate_pixels() {
            let a = p[3] as u32;
            if a == 0 {
                continue;
            }
            let Some(q) = out.get_pixel_mut_checked((ox + x as i32) as u32, (oy + y as i32) as u32) else { continue };
            for c in 0..3 {
                q[c] = ((p[c] as u32 * a + q[c] as u32 * (255 - a) + 127) / 255) as u8;
            }
        }
        out
    }

    /// The parts as pictures for the window, each made by `make`, with what the moving layer needs.
    pub(super) fn into_layers(self, make: impl Fn(image::RgbaImage, &'static str) -> Arc<RenderImage>) -> Layers {
        Layers {
            water: Part { pic: make(self.water.0, "theme water"), at: self.water.1 },
            swell: self.swell,
            look: self.look,
            front: Part { pic: make(self.front.0, "theme front"), at: self.front.1 },
            sway: self.sway.map(|(p, at, _)| Part { pic: make(p, "theme grass"), at }),
            ground: self.ground.map(|(p, at)| Part { pic: make(p, "theme ground"), at }),
        }
    }
}

#[cfg(test)]
mod tests {
    /// Each picture with water drawn split as for a 1600 × 1000 window, its parts laid together as the moving layer lays
    /// them at a few moments (water rows slid), saved as PNGs in BLOXKEEP_PARTS_OUT (only the files
    /// named in BLOXKEEP_PARTS_ONLY, comma-separated, when set). Says how long the split drawing took. Run with
    /// --nocapture --ignored.
    #[test]
    #[ignore]
    fn parts_preview() {
        let out = std::path::PathBuf::from(std::env::var("BLOXKEEP_PARTS_OUT").expect("BLOXKEEP_PARTS_OUT"));
        let only = std::env::var("BLOXKEEP_PARTS_ONLY").ok();
        let (w, h) = (1600u32, 1000u32);
        let s = w as f32 / 1600.;
        let under = gpui_kit::Rgba { r: 0.1, g: 0.06, b: 0.15, a: 1. };
        for water in &super::WATER {
            let name = water.file.trim_start_matches("scene-").trim_end_matches(".svg");
            if only.as_ref().is_some_and(|o| !o.split(',').any(|n| n == name)) {
                continue;
            }
            let bytes = std::fs::read(format!("{}/scenes/{}", env!("CARGO_MANIFEST_DIR"), water.file)).unwrap();
            let started = std::time::Instant::now();
            let (pic, split) = super::super::draw(&bytes, water.file, true, w, h, 0, under, None).unwrap();
            let ms = started.elapsed().as_millis();
            let p = split.unwrap_or_else(|| panic!("{name}: not split"));
            println!("{name}: split in {ms} ms, water {:?}", p.water.1);
            let rgba = |i: &image::RgbaImage| image::RgbaImage::from_fn(i.width(), i.height(), |x, y| {
                let q = i.get_pixel(x, y);
                image::Rgba([q[2], q[1], q[0], q[3]])
            });
            let at = |r: &super::Rect| ((r[0] * s).round() as i32, (r[1] * s).round() as i32);
            let blend = |dst: &mut image::RgbaImage, src: &image::RgbaImage, ox: i32, oy: i32| {
                for (x, y, q) in src.enumerate_pixels() {
                    let (dx, dy) = (ox + x as i32, oy + y as i32);
                    let Some(d) = dst.get_pixel_mut_checked(dx as u32, dy as u32) else { continue };
                    let a = q[3] as u32;
                    for c in 0..3 {
                        d[c] = ((q[c] as u32 * a + d[c] as u32 * (255 - a) + 127) / 255) as u8;
                    }
                }
            };
            for (n, t) in [0.0f32, 1.3, 2.9].into_iter().enumerate() {
                let mut f = pic.clone();
                let (wx, wy) = at(&p.water.1);
                for y in 0..p.water.0.height() {
                    let v = ((y as f32 + 1.) / s / p.water.1[3]).clamp(0., 1.);
                    let d = (crate::live::water::slide(p.look, p.water.1[1] + y as f32 / s, v, t, p.water.1[3], p.swell) * s).round() as i32;
                    for x in 0..p.water.0.width() {
                        let sx = x as i32 - d;
                        if sx >= 0 && (sx as u32) < p.water.0.width() {
                            f.put_pixel((wx + x as i32) as u32, (wy + y as i32) as u32, *p.water.0.get_pixel(sx as u32, y));
                        }
                    }
                }
                let (fx, fy) = at(&p.front.1);
                blend(&mut f, &p.front.0, fx, fy);
                if let Some((g, gat, _)) = &p.sway {
                    let (gx, gy) = at(gat);
                    blend(&mut f, g, gx, gy);
                }
                if let Some((g, r)) = &p.ground {
                    let (x, y) = at(r);
                    blend(&mut f, g, x, y);
                }
                rgba(&f).save(out.join(format!("{name}-{n}.png"))).unwrap();
            }
        }
    }
}
