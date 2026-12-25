//! What hangs in a painting and moves in the wind: a tree's boughs and the sprigs on them, a flower on its stalk, a tuft
//! of grass. Each is a drawing of its own that turns about the point it grows from and keeps its shape; nothing of the
//! painting is bent. All of them lie on one sheet (theme.json › hung), drawn in one go over the still: first what is
//! behind them, where they stand in it, then they, then what stands before them.
use super::*;

pub(super) struct Hung {
    sheet: Arc<RenderImage>,
    /// In the order they are drawn.
    pieces: Vec<Piece>,
    /// How many of the painting's living parts go under them.
    pub(super) after: usize,
}

struct Piece {
    /// Where it lies on the sheet (left, top, width, height), and its top left corner in the painting.
    cut: [f32; 4],
    at: [f32; 2],
    /// None: it stands (what is behind the others, or before them).
    joint: Option<Joint>,
}

#[derive(Clone, Copy)]
struct Joint {
    /// The point it turns about, in the painting.
    hinge: [f32; 2],
    /// The piece it grows on, which takes it along.
    on: Option<usize>,
    /// How far a full gust holds it over, how far it swings about that (radians), how fast (radians a second), and where
    /// in its swing it is when the clock starts.
    lean: f32,
    swing: f32,
    pace: f32,
    phase: f32,
}

/// How a piece lies now: how far it is turned, and where its hinge is.
type Lies = (f32, [f32; 2]);

fn hash(i: f32) -> f32 {
    let v = (i * 12.9898).sin() * 43758.547;
    v - v.floor()
}

/// A slow line through values between 0 and 1, one at every whole number.
fn drift(x: f32) -> f32 {
    let f = x - x.floor();
    let f = f * f * f * (f * (f * 6. - 15.) + 10.);
    hash(x.floor()) * (1. - f) + hash(x.floor() + 1.) * f
}

/// How strong the wind is at `x` of the painting (0 to 1): gusts cross it from the left, with calm between them.
fn gust(x: f32, t: f32) -> f32 {
    let ease = |v: f32| {
        let v = ((v - 0.25) / 0.5).clamp(0., 1.);
        v * v * (3. - 2. * v)
    };
    ease(drift(40. + t * 0.26 - x / 900.)) * (0.5 + 0.5 * ease(drift(t * 0.05 + 7.)))
}

impl Joint {
    /// How far the wind has turned it at `t`.
    fn turn(&self, t: f32) -> f32 {
        let wind = gust(self.hinge[0], t);
        let a = t * self.pace + self.phase;
        // (Two swings that never fall into step: no two are alike.)
        self.lean * wind + self.swing * (0.3 + 0.7 * wind) * (0.75 * a.sin() + 0.25 * (a * 1.618 + 1.).sin())
    }
}

impl Hung {
    /// `place`: which of the parts kept is next at a place among those the file names (past them all: their number).
    pub(super) fn read(json: &Value, place: impl Fn(usize) -> usize, file: impl Fn(&str) -> Option<Vec<u8>>) -> Option<Hung> {
        let v = json.get("hung")?;
        let mut sheet = image::load_from_memory(&file(v.get("file")?.as_str()?)?).ok()?.to_rgba8();
        for p in sheet.pixels_mut() {
            p.0.swap(0, 2);
        }
        fn list<const N: usize>(v: &Value, k: &str) -> Option<[f32; N]> {
            let a = v.get(k)?.as_array()?;
            (a.len() == N).then(|| std::array::from_fn(|i| a[i].as_f64().unwrap_or(0.) as f32))
        }
        let mut pieces: Vec<Piece> = Vec::new();
        for (i, p) in v.get("pieces")?.as_array()?.iter().enumerate() {
            let num = |k: &str| p.get(k).and_then(|x| x.as_f64()).unwrap_or(0.) as f32;
            pieces.push(Piece {
                cut: list(p, "cut")?,
                at: list(p, "at")?,
                joint: list(p, "hinge").map(|hinge| Joint {
                    hinge,
                    // (Only one before it: what it grows on is known by then.)
                    on: p.get("on").and_then(|x| x.as_u64()).map(|x| x as usize).filter(|on| *on < i),
                    lean: num("lean").to_radians(),
                    swing: num("swing").to_radians(),
                    pace: num("pace"),
                    phase: num("phase"),
                }),
            });
        }
        let sheet = RenderImage::new(vec![image::Frame::new(sheet)]).discard_after_upload();
        gpui_kit::label_picture(sheet.id, "painting's boughs");
        Some(Hung { sheet: Arc::new(sheet), pieces, after: place(v.get("after").and_then(|a| a.as_u64()).map_or(usize::MAX, |a| a as usize)) })
    }

    pub(super) fn holds(&self, lost: &[ImageId]) -> bool {
        lost.contains(&self.sheet.id)
    }

    /// How each lies at `t`.
    fn lie(&self, t: f32) -> Vec<Lies> {
        let mut all: Vec<Lies> = Vec::with_capacity(self.pieces.len());
        for p in &self.pieces {
            let Some(j) = &p.joint else {
                all.push((0., p.at));
                continue;
            };
            let own = j.turn(t);
            all.push(match j.on.map(|on| (all[on], self.pieces[on].joint)) {
                Some(((turn, to), Some(on))) => {
                    let (sin, cos) = turn.sin_cos();
                    let [x, y] = [j.hinge[0] - on.hinge[0], j.hinge[1] - on.hinge[1]];
                    (turn + own, [to[0] + x * cos - y * sin, to[1] + x * sin + y * cos])
                }
                _ => (own, j.hinge),
            });
        }
        all
    }

    /// Draws them as they are at `t`, in a painting whose corner is at `(x0, y0)`, `k` times its size.
    pub(super) fn paint(&self, t: f32, (x0, y0): (f32, f32), k: f32, clip: Bounds<Pixels>, window: &mut Window) {
        let pieces = self.pieces.iter().zip(self.lie(t)).map(|(p, (turn, to))| {
            // (Laid with its hinge where that is now, then turned about it.)
            let from = p.joint.map_or(to, |j| j.hinge);
            let at = [p.at[0] + to[0] - from[0], p.at[1] + to[1] - from[1]];
            MixPiece {
                from_at: [x0 + at[0] * k, y0 + at[1] * k, p.cut[2] * k, p.cut[3] * k],
                from_cut: p.cut,
                turn,
                pivot: [x0 + to[0] * k, y0 + to[1] * k],
                sharp: true,
                ..Default::default()
            }
        });
        let _ = window.paint_mixed(clip, Some(&self.sheet), None, pieces.collect(), 0., None, None);
    }
}

#[cfg(test)]
mod tests {
    use super::{Hung, Joint, Piece};
    use gpui_kit::RenderImage;
    use std::sync::Arc;

    fn bough() -> Joint {
        Joint { hinge: [500., 700.], on: None, lean: 0.02, swing: 0.02, pace: 1.3, phase: 0.4 }
    }

    #[test]
    fn a_bough_moves_smoothly_and_no_further_than_it_may() {
        let j = bough();
        let mut most = 0f32;
        for i in 0..36_000 {
            let t = i as f32 / 60.;
            let (a, b) = (j.turn(t), j.turn(t + 1. / 60.));
            most = most.max(a.abs());
            // (A tip 300 pixels out goes less than a pixel between two pictures.)
            assert!((b - a).abs() * 300. < 0.6, "at {t}: {a} {b}");
        }
        assert!(most > 0.015 && most <= 0.0401, "{most}");
    }

    #[test]
    fn a_sprig_stays_on_its_bough() {
        let bough = bough();
        let sprig = Joint { hinge: [650., 600.], on: Some(0), pace: 3., ..bough };
        let piece = |joint| Piece { cut: [0.; 4], at: [0.; 2], joint: Some(joint) };
        let hung = Hung { sheet: Arc::new(RenderImage::new(vec![image::Frame::new(image::RgbaImage::new(1, 1))])), pieces: vec![piece(bough), piece(sprig)], after: 0 };
        for t in [0., 3.3, 17., 41.] {
            let l = hung.lie(t);
            let [x, y] = [l[1].1[0] - l[0].1[0], l[1].1[1] - l[0].1[1]];
            assert!((x.hypot(y) - 150f32.hypot(100.)).abs() < 0.01);
            assert!((l[1].0 - l[0].0 - sprig.turn(t)).abs() < 1e-5);
        }
    }
}
