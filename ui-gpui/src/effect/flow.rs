//! Which way each bit of a drawing goes between two of its frames: a branch swaying, a kite turning, a flag. Known, the
//! moment between the two is made by carrying each bit along its way, where mixing alone shows both frames at once.

/// A frame to be compared: how strongly each pixel is drawn, 0 to 255.
pub struct Plane {
    pub w: usize,
    pub h: usize,
    pub px: Vec<u8>,
}

/// The ways at the corners of a net laid over the frame, `cols` × `rows` of them, in the frame's pixels.
#[derive(Clone, Debug, PartialEq)]
pub struct Flow {
    pub cols: usize,
    pub rows: usize,
    pub ways: std::sync::Arc<[[f32; 2]]>,
}

/// The most corners the net has either way.
const MOST: usize = 24;
/// The ways are worth following when they leave at most this much of what sets the two frames apart.
const WORTH: f32 = 0.85;

impl Plane {
    fn at(&self, x: i32, y: i32) -> i32 {
        if x < 0 || y < 0 || x >= self.w as i32 || y >= self.h as i32 { 0 } else { self.px[y as usize * self.w + x as usize] as i32 }
    }

    fn between(&self, x: f32, y: f32) -> f32 {
        let (x0, y0) = (x.floor(), y.floor());
        let (u, v, x0, y0) = (x - x0, y - y0, x0 as i32, y0 as i32);
        let p = |i, j| self.at(x0 + i, y0 + j) as f32;
        (p(0, 0) * (1. - u) + p(1, 0) * u) * (1. - v) + (p(0, 1) * (1. - u) + p(1, 1) * u) * v
    }

    fn half(&self) -> Plane {
        let (w, h) = (self.w.div_ceil(2), self.h.div_ceil(2));
        let mut px = Vec::with_capacity(w * h);
        for y in 0..h as i32 {
            for x in 0..w as i32 {
                px.push(((self.at(2 * x, 2 * y) + self.at(2 * x + 1, 2 * y) + self.at(2 * x, 2 * y + 1) + self.at(2 * x + 1, 2 * y + 1)) / 4) as u8);
            }
        }
        Plane { w, h, px }
    }
}

/// The ways from `a` to `b`, two frames of one size; None when following them is no better than mixing.
pub fn between(a: &Plane, b: &Plane) -> Option<Flow> {
    if a.w < 8 || a.h < 8 {
        return None;
    }
    let far = |n: usize| (n as f32 / 12.).ceil().clamp(2., (MOST - 1) as f32) as usize + 1;
    let (cols, rows) = (far(a.w), far(a.h));
    let mut sizes = vec![(a.half(), b.half())];
    for _ in 1..if a.w.max(a.h) > 90 { 3 } else { 2 } {
        let last = &sizes[sizes.len() - 1];
        sizes.push((last.0.half(), last.1.half()));
    }
    let mut ways = vec![[0f32; 2]; cols * rows];
    // From the smallest on: the long ways first, then what is left of them.
    for (i, (p, q)) in sizes.iter().enumerate().rev() {
        let reach = if i + 1 == sizes.len() { 5 } else { 2 };
        look(p, q, &mut ways, cols, rows, reach, 4, 1);
        for w in &mut ways {
            *w = [w[0] * 2., w[1] * 2.];
        }
    }
    look(a, b, &mut ways, cols, rows, 1, 6, 2);
    let flow = Flow { cols, rows, ways: ways.into() };
    let (mut plain, mut left) = (0f32, 0f32);
    for y in (0..a.h).step_by(3) {
        for x in (0..a.w).step_by(3) {
            let (fx, fy) = (x as f32, y as f32);
            let w = flow.at(fx / (a.w - 1) as f32, fy / (a.h - 1) as f32);
            plain += (a.at(x as i32, y as i32) - b.at(x as i32, y as i32)).abs() as f32;
            left += (a.between(fx - w[0] / 2., fy - w[1] / 2.) - b.between(fx + w[0] / 2., fy + w[1] / 2.)).abs();
        }
    }
    (left < plain * WORTH).then_some(flow)
}

impl Flow {
    /// The way at a place of the frame, 0 to 1 across and down.
    fn at(&self, u: f32, v: f32) -> [f32; 2] {
        let (x, y) = (u.clamp(0., 1.) * (self.cols - 1) as f32, v.clamp(0., 1.) * (self.rows - 1) as f32);
        let (i, j) = ((x as usize).min(self.cols - 2), (y as usize).min(self.rows - 2));
        let (s, t) = (x - i as f32, y - j as f32);
        let p = |a: usize, b: usize| self.ways[(j + b) * self.cols + i + a];
        [0, 1].map(|k| (p(0, 0)[k] * (1. - s) + p(1, 0)[k] * s) * (1. - t) + (p(0, 1)[k] * (1. - s) + p(1, 1)[k] * s) * t)
    }
}

/// Betters each corner's way: what lies round it (`round` pixels each side, every `step`th) half the way back in `a` and
/// half on in `b` is to look the same.
#[allow(clippy::too_many_arguments)]
fn look(a: &Plane, b: &Plane, ways: &mut Vec<[f32; 2]>, cols: usize, rows: usize, reach: i32, round: i32, step: usize) {
    let count = ((2 * round) as usize / step + 1).pow(2) as i32;
    let mut sure = vec![0f32; ways.len()];
    for j in 0..rows {
        for i in 0..cols {
            let (x, y) = ((i * (a.w - 1)) as i32 / (cols - 1) as i32, (j * (a.h - 1)) as i32 / (rows - 1) as i32);
            let way = &mut ways[j * cols + i];
            let (wx, wy) = (way[0].round() as i32, way[1].round() as i32);
            let apart = |dx: i32, dy: i32, most: i32| {
                let (bx, by) = (dx.div_euclid(2), dy.div_euclid(2));
                let mut sum = 0;
                for oy in (-round..=round).step_by(step) {
                    for ox in (-round..=round).step_by(step) {
                        sum += (a.at(x + ox - bx, y + oy - by) - b.at(x + ox + dx - bx, y + oy + dy - by)).abs();
                    }
                    if sum > most {
                        break;
                    }
                }
                sum
            };
            // (Of two as good, the one nearer to what is known: a plain ground looks the same everywhere.)
            let dear = |cx: i32, cy: i32| (cx * cx + cy * cy) * count / 6;
            let still = apart(wx, wy, i32::MAX);
            let (mut best, mut at) = (still, (0, 0));
            let mut worst = still;
            for cy in -reach..=reach {
                for cx in -reach..=reach {
                    if (cx, cy) == (0, 0) || still == 0 {
                        continue;
                    }
                    let sum = apart(wx + cx, wy + cy, if cx.abs().max(cy.abs()) == 1 { i32::MAX } else { best }).saturating_add(dear(cx, cy));
                    if cx.abs().max(cy.abs()) == 1 {
                        worst = worst.max(sum);
                    }
                    if sum < best {
                        (best, at) = (sum, (cx, cy));
                    }
                }
            }
            let (dx, dy) = (wx + at.0, wy + at.1);
            // Between whole pixels: the lowest point of the curve through it and its two neighbours.
            let part = |before: i32, after: i32, here: i32| {
                let bend = (before + after - 2 * here) as f32;
                if bend > 0. { ((before - after) as f32 / (2. * bend)).clamp(-0.5, 0.5) } else { 0. }
            };
            if still > 0 {
                let here = apart(dx, dy, i32::MAX);
                *way = [
                    dx as f32 + part(apart(dx - 1, dy, i32::MAX), apart(dx + 1, dy, i32::MAX), here),
                    dy as f32 + part(apart(dx, dy - 1, i32::MAX), apart(dx, dy + 1, i32::MAX), here),
                ];
            }
            sure[j * cols + i] = (worst - best).max(0) as f32 / count as f32 + 0.02;
        }
    }
    // Each goes along with those round it, the more the less there is to tell its way by.
    for _ in 0..2 {
        let was = ways.clone();
        for j in 0..rows {
            for i in 0..cols {
                let (mut sum, mut all) = ([0f32; 2], 0f32);
                for b in j.saturating_sub(1)..(j + 2).min(rows) {
                    for a in i.saturating_sub(1)..(i + 2).min(cols) {
                        let k = b * cols + a;
                        let w = sure[k] * if (a, b) == (i, j) { 3. } else { 1. };
                        sum = [sum[0] + was[k][0] * w, sum[1] + was[k][1] * w];
                        all += w;
                    }
                }
                ways[j * cols + i] = [sum[0] / all, sum[1] / all];
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{Plane, between};

    /// A bar standing from the foot, its top `lean` over, and nothing else.
    fn bar(lean: f32) -> Plane {
        let (w, h) = (96, 96);
        let mut px = vec![0; w * h];
        for y in 0..h {
            let x = 44. + lean * (1. - y as f32 / h as f32);
            for dx in 0..8 {
                px[y * w + (x as usize + dx)] = 60 + dx as u8 * 25;
            }
        }
        Plane { w, h, px }
    }

    #[test]
    fn what_leans_goes_most_at_its_top() {
        let flow = between(&bar(0.), &bar(8.)).expect("worth following");
        let (top, foot) = (flow.at(0.5, 0.05)[0], flow.at(0.5, 0.95)[0]);
        assert!((top - 7.5).abs() < 1.5, "{top}");
        assert!(foot.abs() < 1.5, "{foot}");
    }

    #[test]
    fn what_stands_has_no_way() {
        assert!(between(&bar(3.), &bar(3.)).is_none());
    }
}
