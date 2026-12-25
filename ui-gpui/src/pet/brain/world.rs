//! Where the pets can be in the whole window: the ground at its foot, and the shelves over it, the tops of the cards,
//! bars and pictures the page shows. `find` makes them out of what the frame has painted (no page tells of its own);
//! the world keeps which is which while the page scrolls or changes, so a pet goes along with its card and falls when
//! that is gone; and a pet gets from one to another in leaps it could make.
use std::collections::VecDeque;

use super::{BALL, Cat, Ground, HALF, Hold, Pose, Step, TALL};

/// What a pet stands on: a shelf by its number, or the ground.
pub type Place = Option<u32>;

/// How near its end a pet stands on a shelf at most.
const END: f32 = 30.;
/// How high and how far one leaps, how far down, and how high where there is nothing lower to begin with.
const RISE: f32 = 300.;
const HIGH: f32 = 480.;
const REACHES: f32 = 260.;
const DROP: f32 = 640.;
/// How long a shelf has been there before one goes to it (not to what only shows while the mouse is on it).
const KNOWN: f32 = 0.7;

/// A shelf as a frame shows it. `print`: what is written under its edge, to know it again by.
#[derive(Clone, Debug, PartialEq)]
pub struct Found {
    pub x0: f32,
    pub x1: f32,
    pub y: f32,
    pub rests: Vec<(f32, f32)>,
    pub print: u64,
}

#[derive(Clone, Debug)]
struct Shelf {
    key: u32,
    is: Found,
    age: f32,
}

#[derive(Clone, Debug, Default)]
pub struct World {
    pub base: Ground,
    /// Where on the ground no button is behind one (`free`).
    pub free: Vec<(f32, f32)>,
    shelves: Vec<Shelf>,
    last: u32,
}

impl World {
    /// The ground alone.
    #[cfg(test)]
    pub fn flat(base: &Ground) -> Self {
        Self { base: base.clone(), ..Self::default() }
    }

    fn shelf(&self, key: u32) -> Option<&Shelf> {
        self.shelves.iter().find(|s| s.key == key)
    }

    /// The ground a pet on `place` walks on.
    pub fn level(&self, place: Place) -> Ground {
        match place.and_then(|k| self.shelf(k)) {
            Some(s) => Ground { x0: s.is.x0 + END - HALF, x1: s.is.x1 - END + HALF, foot: s.is.y, pills: Vec::new(), rests: s.is.rests.clone() },
            None => Ground { rests: self.free.clone(), ..self.base.clone() },
        }
    }

    /// The first thing under a point.
    pub fn under(&self, x: f32, y: f32) -> Place {
        self.shelves.iter().filter(|s| s.is.y >= y - 2. && x >= s.is.x0 + END && x <= s.is.x1 - END).min_by(|a, b| a.is.y.total_cmp(&b.is.y)).map(|s| s.key)
    }

    /// What lies under something in the air over `place`: as wide as the window.
    fn below(&self, place: Place) -> Ground {
        match place.and_then(|k| self.shelf(k)) {
            Some(s) => Ground { foot: s.is.y, pills: Vec::new(), rests: Vec::new(), ..self.base },
            None => self.base.clone(),
        }
    }

    /// The shelves as the page shows them now: which is which of those there were, and with it the pets on them.
    pub fn see(&mut self, found: Vec<Found>, cats: &mut [Cat]) {
        let mut new: Vec<Option<Found>> = found.into_iter().map(Some).collect();
        let mut now: Vec<Option<Found>> = vec![None; self.shelves.len()];
        // (By what is written on it, wherever it has gone; then by where it is; then the nearest just as wide.)
        for by in 0..3 {
            for (s, now) in self.shelves.iter().zip(&mut now) {
                if now.is_some() {
                    continue;
                }
                let wide = |f: &Found| ((f.x1 - f.x0) - (s.is.x1 - s.is.x0)).abs() < 1.5;
                let far = |f: &Found| (f.y - s.is.y).abs() + (f.x0 - s.is.x0).abs();
                let same = |f: &Found| match by {
                    0 => s.is.print != 0 && f.print == s.is.print && wide(f),
                    1 => far(f) < 1. && (f.x1 - s.is.x1).abs() < 40.,
                    _ => wide(f) && far(f) < 24.,
                };
                let best = new.iter().enumerate().filter_map(|(i, f)| f.as_ref().filter(|f| same(f)).map(|f| (i, far(f)))).min_by(|a, b| a.1.total_cmp(&b.1));
                if let Some((i, _)) = best {
                    *now = new[i].take();
                }
            }
        }
        for c in cats.iter_mut() {
            c.carried(&self.shelves, &now);
        }
        self.shelves = std::mem::take(&mut self.shelves).into_iter().zip(now).filter_map(|(s, now)| now.map(|is| Shelf { is, ..s })).collect();
        for is in new.into_iter().flatten() {
            self.last += 1;
            self.shelves.push(Shelf { key: self.last, is, age: 0. });
        }
    }

    /// Whether anything of the page can be stood on.
    pub fn bare(&self) -> bool {
        self.shelves.is_empty()
    }

    pub fn grow(&mut self, dt: f32) {
        self.shelves.iter_mut().for_each(|s| s.age += dt);
    }

    /// The leap from `from` to `to`, down near `x`: where it ends and where it starts. `high`: how high it may go;
    /// `stay`: it comes down where one can stay.
    fn leap(&self, from: Place, to: Place, x: f32, high: f32, stay: bool) -> Option<(f32, f32)> {
        let (a, b) = (self.level(from), self.level(to));
        let to = |x: f32| if stay { b.stay(x) } else { b.keep(x) };
        let mut end = to(x);
        let mut start = a.keep(end);
        // (Off the one towards the other where they lie beside each other; else from a little to the side.)
        if (start - end).abs() < 40. {
            start = [a.keep(end - 70.), a.keep(end + 70.)].into_iter().max_by(|p, q| (p - end).abs().min(70.).total_cmp(&(q - end).abs().min(70.)))?;
        }
        if (start - end).abs() > REACHES {
            end = to(start);
        }
        let rise = a.at(start) - b.at(end);
        ((start - end).abs() <= REACHES && rise <= high && rise >= -DROP).then_some((end, start))
    }

    fn places(&self) -> impl Iterator<Item = Place> {
        std::iter::once(None).chain(self.shelves.iter().filter(|s| s.age > KNOWN).map(|s| Some(s.key)))
    }

    /// Where one on `from` could leap to, `x` telling whereabouts for each.
    fn ways(&self, from: Place, mut x: impl FnMut() -> f32) -> Vec<(Place, f32, f32)> {
        let ways = |high: f32, x: &mut dyn FnMut() -> f32| -> Vec<_> {
            self.places().filter(|p| *p != from).filter_map(|p| self.leap(from, p, x(), high, true).map(|(end, start)| (p, end, start))).collect()
        };
        let near = ways(RISE, &mut x);
        if !near.is_empty() || from.is_some() {
            return near;
        }
        // (All of it high up: the lowest one within a great leap.)
        let mut far = ways(HIGH, &mut x);
        far.sort_by(|a, b| self.level(b.0).foot.total_cmp(&self.level(a.0).foot));
        far.truncate(1);
        far
    }

    /// The first leap on the way from `from` to `x` on `to`.
    fn route(&self, from: Place, to: Place, x: f32) -> Option<(Place, f32, f32)> {
        let mut seen = vec![from];
        let mut next: VecDeque<(Place, Option<(Place, f32, f32)>)> = VecDeque::from([(from, None)]);
        while let Some((at, first)) = next.pop_front() {
            for p in self.places().chain([to]) {
                if seen.contains(&p) {
                    continue;
                }
                let Some((end, start)) = self.leap(at, p, x, if at.is_none() { HIGH } else { RISE }, false) else { continue };
                let first = first.or(Some((p, end, start)));
                if p == to {
                    return first;
                }
                seen.push(p);
                next.push_back((p, first));
            }
        }
        None
    }
}

impl Cat {
    /// Its shelf went somewhere (`now`, by the shelves there were): it and its things go along; or away: it falls.
    fn carried(&mut self, were: &[Shelf], now: &[Option<Found>]) {
        let gone = |place: Place| place.is_some_and(|k| were.iter().zip(now).all(|(s, now)| s.key != k || now.is_none()));
        if let Some(b) = self.ball.as_mut().filter(|b| b.how == Hold::Free)
            && let Some((s, Some(to))) = were.iter().zip(now).find(|(s, _)| (b.y + BALL - s.is.y).abs() < 2. && b.x > s.is.x0 && b.x < s.is.x1)
        {
            (b.x, b.y) = (b.x + to.x0 - s.is.x0, b.y + to.y - s.is.y);
        }
        if self.aim.is_some_and(gone) {
            self.aim = None;
        }
        if gone(self.on) {
            self.on = None;
            if !self.air && self.held.is_none() {
                self.drop_plans();
                (self.bowl, self.cushion, self.purr, self.pose) = (None, None, 0., Pose::Up);
                (self.air, self.vx, self.vy, self.t, self.aim) = (true, 0., 0., 0., None);
            }
            return;
        }
        if let Some((s, Some(to))) = were.iter().zip(now).find(|(s, _)| Some(s.key) == self.on) {
            let (dx, dy) = (to.x0 - s.is.x0, to.y - s.is.y);
            if dx == 0. && dy == 0. {
                return;
            }
            (self.x, self.y) = (self.x + dx, self.y + dy);
            for p in &mut self.puffs {
                (p.x, p.y) = (p.x + dx, p.y + dy);
            }
            if let Some(b) = self.bowl.as_mut() {
                (b.x, b.y) = (b.x + dx, b.y + dy);
            }
            if let Some(c) = self.cushion.as_mut() {
                (c.0, c.1) = (c.0 + dx, c.1 + dy);
            }
            for s in &mut self.steps {
                if let Step::Go(x, _) | Step::Face(x) = s {
                    *x += dx;
                }
            }
            self.ways.clear();
            self.look_in = 0.;
        }
    }

    /// Nothing moves for now (the window is behind, or motion is off): one in the air is put on what lies under it.
    pub fn set_down(&mut self, world: &World) {
        if !self.air || self.held.is_some() {
            return;
        }
        self.on = world.under(self.x, self.y);
        self.y = world.level(self.on).at(self.x);
        (self.air, self.aim, self.vx, self.vy, self.pose) = (false, None, 0., 0., Pose::Sitting);
        self.drop_plans();
        self.show("sit", false);
    }

    /// Time goes on for it, wherever it is.
    pub fn live(&mut self, dt: f32, world: &World) {
        if self.held.is_some() {
            (self.on, self.aim) = (None, None);
        }
        let flew = self.air;
        let floor = self.ball.map_or_else(Ground::default, |b| world.below(world.under(b.x, b.y)));
        let (ground, down) = if self.air {
            // (Meant for a place, it goes by the others; past that, it falls on whatever comes.)
            if let Some(place @ Some(_)) = self.aim
                && self.vy > 0.
                && self.y > world.level(place).foot + 3.
            {
                self.aim = None;
            }
            let down = match self.aim {
                Some(place @ Some(_)) => place.filter(|k| world.shelf(*k).is_some_and(|s| self.x >= s.is.x0 && self.x <= s.is.x1)),
                Some(None) => None,
                None => world.under(self.x, self.y),
            };
            (world.below(down), down)
        } else {
            self.look_in -= dt;
            if self.look_in <= 0. && self.held.is_none() {
                self.look_in = 1.;
                let (x0, x1) = (world.base.x0, world.base.x1);
                let mut ways = std::mem::take(&mut self.ways);
                if !world.shelves.is_empty() {
                    ways = world.ways(self.on, || x0 + (x1 - x0) * self.rnd());
                } else {
                    ways.clear();
                }
                self.ways = ways;
            }
            self.follow(world);
            self.off(world);
            if self.air { (world.below(None), None) } else { (world.level(self.on), self.on) }
        };
        self.tick(dt, &ground, &floor);
        if flew && !self.air {
            (self.on, self.aim, self.look_in) = (down, None, 0.);
        }
    }

    /// What it is after lies on another place: it goes there.
    fn follow(&mut self, world: &World) {
        if self.steps.front() != Some(&Step::Chase) || self.pose != Pose::Up || self.held.is_some() || world.shelves.is_empty() {
            return;
        }
        let (x, y, light) = match (self.light, self.ball) {
            (Some((x, y, _)), _) => (x, y - 4., true),
            (_, Some(b)) if b.how == Hold::Free && b.vy == 0. && world.below(world.under(b.x, b.y)).at(b.x) - BALL - b.y < 2. => (b.x, b.y, false),
            _ => return,
        };
        let place = world.under(x, y);
        if place == self.on {
            return;
        }
        match world.route(self.on, place, x) {
            Some((place, to, from)) => {
                self.steps.push_front(Step::Leap(place, to));
                self.steps.push_front(Step::Go(from, true));
                self.next();
            }
            // (No way there: the light it plays with from where it is, the ball it looks after.)
            None if !light => {
                self.steps.clear();
                self.plan([Step::Face(x), Step::Play("lookup", 3., false)]);
                self.next();
            }
            None => {}
        }
    }

    /// Gathered for its leap: off.
    fn off(&mut self, world: &World) {
        let Some(&Step::Leap(place, x)) = self.steps.front() else { return };
        if self.held.is_some() || self.strip != "crouch" || self.into < 0.28 || self.purr > 0. {
            return;
        }
        self.steps.pop_front();
        self.next();
        let to = world.level(place);
        let gone = place.is_some_and(|k| world.shelf(k).is_none());
        let x = to.keep(x);
        if gone || (x - self.x).abs() > REACHES + 60. || self.y - to.at(x) > HIGH + 20. {
            return self.drop_plans();
        }
        self.jump(x, &to);
        self.aim = Some(place);
    }
}

/// Something the frame shows, in the window's own pixels, each seen only as far as its clip lets it.
#[derive(Clone, Copy, Debug)]
pub enum Seen {
    /// A box one could stand on; `whole`: nothing under it shows through.
    Box { x0: f32, y0: f32, x1: f32, y1: f32, whole: bool },
    /// Something not to stand in front of: a letter, a sign, a small picture.
    Mark { x0: f32, y0: f32, x1: f32, y1: f32, id: u64 },
}

/// The shelves among what is seen (from the back to the front), over `base`.
pub fn find(seen: &[Seen], base: &Ground) -> Vec<Found> {
    // (Clear of the window's top, and of the bar at its foot.)
    let foot = base.pills.iter().map(|p| p.y).fold(base.foot, f32::min) - 26.;
    let mut all: Vec<Found> = Vec::new();
    for (i, s) in seen.iter().enumerate() {
        let &Seen::Box { x0, y0, x1, .. } = s else { continue };
        let (x0, x1) = (x0.max(base.x0), x1.min(base.x1));
        if x1 - x0 < 110. || y0 < TALL + 40. || y0 > foot {
            continue;
        }
        let mid = (x0 + x1) / 2.;
        // (Under something that lies over its edge.)
        let hidden = seen[i + 1..].iter().any(|o| matches!(*o, Seen::Box { x0: a, y0: t, x1: b, y1: u, whole: true } if t < y0 - 4. && u > y0 + 8. && a <= mid - 30. && b >= mid + 30.));
        if !hidden {
            all.push(Found { x0, x1, y: y0, rests: Vec::new(), print: 0 });
        }
    }
    all.sort_by(|a, b| a.y.total_cmp(&b.y).then(a.x0.total_cmp(&b.x0)));
    // (Side by side, as the tiles of a row are, or one box drawn of several: one shelf.)
    let mut joined: Vec<Found> = Vec::new();
    for f in all {
        // (A box just within another's top edge is that edge.)
        let within = |j: &Found| f.y - j.y < 15. && f.x0 >= j.x0 - 2. && f.x1 <= j.x1 + 2.;
        match joined.iter().position(|j| (j.y - f.y).abs() <= 3. && f.x0 - j.x1 <= 26. && j.x0 - f.x1 <= 26.) {
            Some(i) => (joined[i].x0, joined[i].x1) = (joined[i].x0.min(f.x0), joined[i].x1.max(f.x1)),
            None if joined.iter().any(within) => {}
            None => joined.push(f),
        }
    }
    for f in &mut joined {
        let mut taken: Vec<(f32, f32)> = Vec::new();
        for s in seen {
            let (x0, y0, x1, y1, id) = match *s {
                Seen::Mark { x0, y0, x1, y1, id } => (x0, y0, x1, y1, id),
                // (A button, a row of tabs: as much in the way as the words on it.)
                Seen::Box { x0, y0, x1, y1, .. } if y1 - y0 < 60. && x1 - x0 < 460. && y0 < f.y - 2. => (x0, y0, x1, y1, 0),
                _ => continue,
            };
            if x1 < f.x0 || x0 > f.x1 {
                continue;
            }
            if y1 > f.y - TALL + 6. && y0 < f.y - 2. {
                taken.push((x0 - HALF - 8., x1 + HALF + 8.));
            } else if y0 >= f.y && y0 < f.y + 44. {
                f.print = f.print.wrapping_add((id | 1).wrapping_mul(0x9e37_79b9_7f4a_7c15).rotate_left(17) | 1);
            }
        }
        f.rests = gaps(f.x0 + END, f.x1 - END, taken);
    }
    joined.retain(|f| !f.rests.is_empty());
    joined.truncate(48);
    joined
}

/// Where on the ground a pet hides no button of the page (with none to hide, or no room beside them: nowhere told).
pub fn free(seen: &[Seen], base: &Ground) -> Vec<(f32, f32)> {
    let taken: Vec<_> = seen
        .iter()
        .filter_map(|s| match *s {
            Seen::Box { x0, y0, x1, y1, .. } if y1 - y0 < 60. && x1 - x0 < 460. && x1 > base.x0 && x0 < base.x1 => {
                let foot = base.at((x0 + x1) / 2.);
                (y1 > foot - TALL + 6. && y0 < foot - 4.).then_some((x0 - HALF - 8., x1 + HALF + 8.))
            }
            _ => None,
        })
        .collect();
    if taken.is_empty() { Vec::new() } else { gaps(base.x0 + HALF, base.x1 - HALF, taken) }
}

/// What is left between `from` and `end` with `taken` gone.
fn gaps(mut from: f32, end: f32, mut taken: Vec<(f32, f32)>) -> Vec<(f32, f32)> {
    let mut left = Vec::new();
    taken.sort_by(|a, b| a.0.total_cmp(&b.0));
    for (a, b) in taken {
        if a > from && from < end {
            left.push((from, a.min(end)));
        }
        from = from.max(b);
    }
    if from < end {
        left.push((from, end));
    }
    left
}

#[cfg(test)]
mod tests {
    use super::{
        super::{Ledge, tests::lasts},
        *,
    };

    fn base() -> Ground {
        Ground { x0: 80., x1: 1268., foot: 794., pills: vec![Ledge { x0: 90., x1: 440., y: 752. }], rests: Vec::new() }
    }

    fn card(x0: f32, x1: f32, y: f32, print: u64) -> Found {
        Found { x0, x1, y, rests: vec![(x0 + HALF, x1 - HALF)], print }
    }

    fn page() -> Vec<Found> {
        vec![card(110., 700., 620., 1), card(740., 1240., 560., 2), card(110., 1240., 380., 3), card(110., 500., 200., 4)]
    }

    fn world(cats: &mut [Cat]) -> World {
        let mut w = World::flat(&base());
        w.see(page(), cats);
        w.grow(5.);
        w
    }

    #[test]
    fn it_gets_about_the_whole_page() {
        let mut been = std::collections::HashSet::new();
        for seed in 1..6 {
            let mut c = Cat::new(600., &base(), seed * 7919, lasts);
            let w = world(&mut []);
            for _ in 0..60 * 1200 {
                c.live(1. / 60., &w);
                assert!(c.x >= w.base.x0 && c.x <= w.base.x1 && c.y <= w.base.foot + 0.1);
                if !c.air {
                    let g = w.level(c.on);
                    assert!((c.y - g.at(c.x)).abs() < 1.6, "at {} {} on {:?}", c.x, c.y, c.on);
                    if c.strip == "sit" && c.on.is_some() {
                        assert!((g.stay(c.x) - c.x).abs() < 6., "sits before words at {}", c.x);
                    }
                    been.insert(c.on);
                }
            }
        }
        assert_eq!(been.len(), 5, "{been:?}");
    }

    #[test]
    fn it_goes_along_with_its_card_and_falls_when_that_is_gone() {
        let mut cats = [Cat::new(300., &base(), 5, lasts)];
        let mut w = world(&mut cats);
        cats[0].let_go_at(300., 330.);
        for _ in 0..120 {
            cats[0].live(1. / 60., &w);
        }
        assert_eq!((cats[0].on, cats[0].y), (Some(3), 380.));
        // (Rows alike but for what is written on them, gone up by nearly the height of one.)
        for step in 1..6 {
            let up = step as f32 * 37.;
            w.see(page().into_iter().map(|f| Found { y: f.y - up, ..f }).collect(), &mut cats);
            cats[0].live(1. / 60., &w);
            assert_eq!((cats[0].on, cats[0].y), (Some(3), 380. - up));
        }
        w.see(vec![card(110., 700., 620., 1)], &mut cats);
        assert!(cats[0].air);
        for _ in 0..240 {
            cats[0].live(1. / 60., &w);
        }
        let on = w.shelves.iter().find(|s| Some(s.key) == cats[0].on);
        assert!(!cats[0].air && on.is_some_and(|s| s.is.y == 620.), "{:?} at {}", cats[0].on, cats[0].y);
        w.see(Vec::new(), &mut cats);
        for _ in 0..240 {
            cats[0].live(1. / 60., &w);
        }
        let c = &cats[0];
        assert!(c.on.is_none() && c.y > 700. && (c.air || (c.y - w.base.at(c.x)).abs() < 1.6), "{:?} at {} {}", c.on, c.x, c.y);
    }

    #[test]
    fn it_goes_after_the_light_up_and_down() {
        let w = world(&mut []);
        let mut c = Cat::new(1000., &base(), 5, lasts);
        for (x, y, on) in [(300., 190., Some(4)), (1100., 370., Some(3)), (1000., 780., None), (900., 540., Some(2))] {
            c.shine((x, y));
            for _ in 0..60 * 14 {
                c.live(1. / 60., &w);
            }
            assert!(c.on == on && (c.x - x).abs() < 45., "light at {x} {y}: at {} on {:?}", c.x, c.on);
        }
    }

    #[test]
    fn it_fetches_a_ball_that_fell_off_its_card() {
        let w = world(&mut []);
        for x in [760., 1000., 1200.] {
            let mut c = Cat::new(600., &base(), 9, lasts);
            c.let_go_at(x, 500.);
            for _ in 0..90 {
                c.live(1. / 60., &w);
            }
            c.give_ball((x, 500.));
            c.throw((-900., -100.));
            let mut had = false;
            for _ in 0..60 * 40 {
                c.live(1. / 60., &w);
                had |= c.ball.is_some_and(|b| b.how == Hold::Mouth);
            }
            assert!(had, "from {x}");
        }
    }

    #[test]
    fn shelves_are_where_nothing_is_written_over_them() {
        let b = |x0: f32, y0: f32, x1: f32, y1: f32| Seen::Box { x0, y0, x1, y1, whole: true };
        let m = |x0: f32, y0: f32, id| Seen::Mark { x0, y0, x1: x0 + 8., y1: y0 + 14., id };
        let seen = [
            b(80., 90., 1268., 740.),
            // (Two tiles of a row, one with a word over its left part.)
            b(110., 300., 400., 420.),
            b(412., 300., 700., 420.),
            m(150., 270., 5),
            m(130., 310., 6),
            // (Under a menu; within the row's own edge; a button; the bar at the foot.)
            b(800., 300., 1200., 420.),
            b(780., 200., 1240., 600.),
            b(116., 308., 390., 400.),
            b(900., 500., 960., 540.),
            b(90., 752., 440., 790.),
        ];
        let f = find(&seen, &base());
        let row = f.iter().find(|f| f.y == 300.).expect("the row");
        assert_eq!((row.x0, row.x1), (110., 700.));
        assert_eq!(row.rests, vec![(196., 670.)]);
        assert!(row.print != 0);
        assert_eq!(f.iter().map(|f| f.y).collect::<Vec<_>>(), [200., 300.]);
    }

    #[test]
    fn nothing_moving_it_is_never_left_in_the_air() {
        let mut cats = vec![Cat::new(600., &base(), 7919, lasts)];
        let mut w = world(&mut cats);
        let high = w.shelves[3].key;
        cats[0].on = Some(high);
        (cats[0].x, cats[0].y) = (300., 200.);
        w.see(vec![card(110., 1240., 380., 3)], &mut cats);
        assert!(cats[0].air);
        cats[0].set_down(&w);
        assert!(!cats[0].air && cats[0].y == 380. && cats[0].on.is_some());
    }

    #[test]
    fn a_little_off_its_place_it_goes_on_living() {
        for off in [4.1f32, 4.5, 5., 7.9, 8.5] {
            let mut w = World::flat(&base());
            w.free = vec![(500., 640.)];
            let mut c = Cat::new(640. + off, &base(), 7919, lasts);
            c.x = 640. + off;
            let mut shown = std::collections::HashSet::new();
            for _ in 0..60 * 60 {
                c.live(1. / 60., &w);
                shown.insert(c.look().strip);
            }
            assert!(shown.len() > 2, "{off}: {shown:?}");
        }
    }

    #[test]
    fn on_the_ground_it_stays_clear_of_buttons() {
        let b = |x0: f32, y0: f32, x1: f32, y1: f32| Seen::Box { x0, y0, x1, y1, whole: true };
        // (The bar at the foot, a card with a button over the ground and one over the bar, one far up.)
        let seen = [b(90., 752., 440., 790.), b(110., 500., 1240., 780.), b(900., 740., 1100., 772.), b(200., 706., 320., 738.), b(500., 520., 700., 552.)];
        let mut w = World::flat(&base());
        w.free = free(&seen, &base());
        let g = w.level(None);
        for x in 80..1268 {
            let to = g.stay(x as f32);
            assert!(!(862.1..1137.9).contains(&to) && !(162.1..357.9).contains(&to), "{x} -> {to}");
            assert_eq!(g.stay(to), to);
        }
        assert!(free(&seen[..2], &base()).is_empty());
    }

    impl Cat {
        fn let_go_at(&mut self, x: f32, y: f32) {
            (self.x, self.y, self.on) = (x, y, None);
            self.lift((x, y));
            self.let_go((0., 0.));
        }
    }
}
