//! How each drawn ring moves: every piece about its own joint (the points are on the drawings' page), at its own pace, so
//! nothing beats together; and now and then something happens (a yawn, a hop, a puff of steam).
use std::f32::consts::{PI, TAU};

use super::super::art;
use super::{Hold, MID, STILL, Stage, moved, round, stretched, turned};

/// Back and forth by so many degrees, once in `every` seconds.
fn sway(t: f32, every: f32, deg: f32, late: f32) -> f32 {
    (TAU * t / every + late).sin() * deg.to_radians()
}

/// Something that takes `long` seconds, once in `every`: how far along it is, while it lasts.
fn now_and_then(t: f32, every: f32, long: f32, late: f32) -> Option<f32> {
    let at = (t + late).rem_euclid(every) / long;
    (at < 1.).then_some(at)
}

/// Up and back down.
fn bump(u: f32) -> f32 {
    (PI * u).sin()
}

/// Up, held, and down again.
fn hold(u: f32) -> f32 {
    ease((u.min(1. - u) * 4.).min(1.))
}

fn ease(u: f32) -> f32 {
    u * u * (3. - 2. * u)
}

/// In quickly, out slowly: how solid a loose bit is on its way.
fn seen(u: f32) -> f32 {
    (u * 6.).min((1. - u) * 1.6).clamp(0., 1.)
}

pub(super) fn ring(id: &str, s: &mut Stage, front: bool) {
    match id {
        "dragon" => dragon(s, front),
        "sloth" => sloth(s, front),
        "duck" => duck(s, front),
        "koi" if front => koi(s),
        "train" if front => train(s),
        "pirate" if front => pirate(s),
        "wizard" if front => wizard(s),
        "royal" => royal(s, front),
        "mushroom" if front => mushroom(s),
        "gears" => gears(s, front),
        _ => {}
    }
}

fn dragon(s: &mut Stage, front: bool) {
    let t = s.t;
    let breath = (TAU * t / 4.4).sin();
    if !front {
        s.put("wing-piece", &[turned((800., 350.), sway(t, 4.4, 3.5, 0.4))], 1.);
        return;
    }
    let body = stretched((MID, MID), 1. + 0.005 * breath, 1. + 0.005 * breath);
    s.put("body", &[body], 1.);
    let flick = now_and_then(t, 7.3, 0.9, 2.).map_or(0., |u| (TAU * 2. * u).sin() * bump(u) * 0.12);
    s.put("tail", &[turned((420., 300.), sway(t, 3.7, 4., 0.) + flick), body], 1.);
    // It yawns, and its eyes fall shut with that.
    let yawn = now_and_then(t, 19., 2.8, 6.).map_or(0., hold);
    let head = turned((445., 310.), sway(t, 5.3, 1.8, 1.) + 0.05 * yawn);
    s.put("jaw", &[turned((442., 341.), -0.244 * yawn), head, body], 1.);
    s.put("head", &[head, body], 1.);
    let doze = (t + 2.5).rem_euclid(9.5);
    let eyes = if yawn > 0.6 || (6.4..7.9).contains(&doze) || (2.1..2.22).contains(&doze) {
        "eyes-shut"
    } else if yawn > 0.1 || (5.4..8.1).contains(&doze) || (2.04..2.28).contains(&doze) {
        "eyes-half"
    } else {
        "eyes-open"
    };
    s.put(eyes, &[head, body], 1.);
    for (i, (name, x, y)) in [("puff-1", 240., 429.), ("puff-2", 214., 440.)].into_iter().enumerate() {
        if let Some(u) = now_and_then(t, 4.4, 2.3, 1.1 - 0.35 * i as f32) {
            let up = 1. - (1. - u) * (1. - u);
            s.loose(name, (x - 46. * up - 10. * i as f32, y - 26. * up - 60. * u * u), -0.2 * u, 0.22 + 0.6 * up, seen(u) * 0.9);
        }
    }
}

fn sloth(s: &mut Stage, front: bool) {
    let t = s.t;
    if !front {
        s.put("leaf-1", &[turned((704., 314.), sway(t, 5.1, 3., 0.))], 1.);
        s.put("leaf-2", &[turned((455., 872.), sway(t, 4.7, 3., 1.3))], 1.);
        s.put("leaf-3", &[turned((682., 282.), sway(t, 5.8, 2.5, 0.8))], 1.);
        return;
    }
    s.put("vine", &[], 1.);
    s.put("leaf-4", &[turned((517., 899.), sway(t, 5.4, 2.5, 2.))], 1.);
    s.put("bloom", &[turned((602., 284.), sway(t, 4.9, 2., 0.5))], 1.);
    s.put("sloth-legs", &[], 1.);
    let swing = turned((330., 425.), sway(t, 4.8, 3., 0.));
    let head = turned((232., 600.), sway(t, 6.6, 4.5, 0.9));
    s.put("sloth-body", &[swing], 1.);
    s.put("sloth-head", &[head, swing], 1.);
    let shut = (t + 1.).rem_euclid(8.);
    let eyes = if (4.6..7.2).contains(&shut) || (2.2..2.34).contains(&shut) { "sloth-eyes-shut" } else { "sloth-eyes-open" };
    s.put(eyes, &[head, swing], 1.);
    s.put("sloth-claws", &[], 1.);
    if let Some(u) = now_and_then(t, 9., 4.2, 3.) {
        s.loose("petal", (806. + 130. * u + (u * 11.).sin() * 18., 262. + 230. * u), 3.4 * u, 0.8, seen(u));
    }
    if let Some(u) = now_and_then(t, 11., 3.6, 8.) {
        s.loose("leaf-bit", (392. - 40. * u + (u * 10.).sin() * 16., 880. + 170. * u), -2.6 * u, 0.7, seen(u));
    }
}

fn duck(s: &mut Stage, front: bool) {
    let t = s.t;
    if !front {
        s.put("water-back", &[moved(-(TAU * t / 5.2).sin() * 9., 0.)], 1.);
        return;
    }
    let rock = round(sway(t, 5.2, 3., 0.));
    s.put("float-ring", &[rock], 1.);
    // The duckling hops, twice at a time, and gives a little as it lands.
    let hop = now_and_then(t, 5.6, 0.95, 2.2).map_or(0., |u| bump((u * 2.).fract()));
    let give = now_and_then(t, 5.6, 1.15, 2.2).map_or(0., |u| ((u * 2.42).fract() - 0.8).max(0.) * 0.5);
    let feet = (803., 343.);
    let small = [Hold { about: feet, turn: sway(t, 2.9, 4., 0.6), stretch: (1. + give, 1. - give), shift: (0., -20. * hop) }, rock];
    s.put("duckling", &small, 1.);
    if now_and_then(t, 3.4, 0.13, 0.9).is_some() {
        s.put("duckling-blink", &small, 1.);
    }
    let big = [turned((310., 880.), sway(t, 3.3, 4., 1.)), moved((TAU * t / 6.6).sin() * 5., (TAU * t / 3.3).sin() * 6.)];
    s.put("duck-body", &big, 1.);
    let flap = now_and_then(t, 6.2, 1.1, 4.4);
    let wing = turned((285., 812.), -0.26 * flap.map_or(0., |u| (TAU * 2. * u).sin().abs()));
    s.put("duck-wing", &[wing, big[0], big[1]], 1.);
    if now_and_then(t, 4.3, 0.14, 0.).is_some() {
        s.put("duck-blink", &big, 1.);
    }
    // Splashes as it flaps.
    if let Some(u) = now_and_then(t, 6.2, 1.1, 4.3) {
        for (i, (vx, vy)) in [(-70., 210.), (-34., 270.), (150., 190.)].into_iter().enumerate() {
            let v = (u * 1.15 - 0.07 * i as f32).clamp(0., 1.);
            s.loose("drop", (230. + 60. * i as f32 + vx * v, 880. - vy * v * (1. - v) * 2.), (vx / 200.) * (1. - 2. * v), 0.4 + 0.12 * i as f32, seen(v));
        }
    }
    s.put("water-front", &[moved((TAU * t / 4.1).sin() * 10., (TAU * t / 3.3 + 0.7).sin() * 3.)], 1.);
    for i in 0..3 {
        let u = (t / 3.6 + i as f32 / 3.).fract();
        s.loose("bubble", (700. + 74. * i as f32 + (u * 9.).sin() * 7., 930. - 84. * u), 0., 0.18 + 0.12 * u, seen(u));
    }
}

fn koi(s: &mut Stage) {
    let t = s.t;
    let on = |turn: f32| (MID + turn.sin() * 322., MID - turn.cos() * 322.);
    s.put("band", &[], 1.);
    for i in 0..3 {
        let at = t / 3.4 + i as f32 / 3.;
        let (u, n) = (at.fract(), at.floor() as u32 * 3 + i);
        s.loose("ripple", on(art::h(n) * TAU), 0., 0.12 + 0.4 * u, (1. - u) * 0.75);
    }
    s.loose("petal", on(-t / 21.), t / 5., 0.7, 1.);
    let fish = |s: &mut Stage, [tail, hind, inner, outer, body]: [&str; 5], at: f32, late: f32| {
        // (Each stroke of the tail pushes it on a little.)
        let beat = TAU * t * 0.95 + late;
        let go = round(at + 0.018 * (2. * beat).sin());
        let yaw = turned((MID, 280.), -0.035 * beat.sin());
        s.put(tail, &[turned((530., 288.), 0.24 * (beat - 0.7).sin()), yaw, go], 1.);
        s.put(hind, &[turned((575., 285.), 0.06 * (beat - 0.4).sin()), yaw, go], 1.);
        s.put(inner, &[turned((640., 305.), -0.13 - 0.13 * (beat * 0.5).sin()), yaw, go], 1.);
        s.put(outer, &[turned((648., 262.), 0.13 * (beat * 0.5).sin()), yaw, go], 1.);
        s.put(body, &[yaw, go], 1.);
    };
    fish(s, ["koi-a-tail", "koi-a-fins-hind", "koi-a-fin-in", "koi-a-fin-out", "koi-a-body"], t * TAU / 27., 0.);
    fish(s, ["koi-b-tail", "koi-b-fins-hind", "koi-b-fin-in", "koi-b-fin-out", "koi-b-body"], t * TAU / 27. + 2.9 + 0.3 * (t * 0.11).sin(), 1.9);
    s.put("lily-small", &[turned((371., 831.), sway(t, 6.1, 4., 1.))], 1.);
    s.put("lily-big", &[turned((838., 362.), sway(t, 7.3, 3., 0.))], 1.);
}

/// The train drives from the lower left over the top to the right, stops, and backs up again: the lower right is where
/// a profile's name stands.
fn train(s: &mut Stage) {
    const FROM: f32 = -118.;
    const TO: f32 = 80.;
    const DRIVE: f32 = 11.;
    const STOP: f32 = 1.6;
    let t = s.t;
    let trip = t.rem_euclid(2. * (DRIVE + STOP));
    let back = trip >= DRIVE + STOP;
    let u = ease(((trip - if back { DRIVE + STOP } else { 0. }) / DRIVE).min(1.));
    let at = FROM + (TO - FROM) * if back { 1. - u } else { u };
    s.put("scenery", &[], 1.);
    s.put("track", &[], 1.);
    // (The wheels turn as far as the rail runs under them.)
    let roll = |r: f32| (at * 350. / r).to_radians();
    let mut car = |name: &str, behind: f32, wheels: &[(f32, f32, bool)]| {
        let go = round((at - behind).to_radians());
        let bob = moved(0., (at * 0.9 + behind).sin() * 1.3);
        s.put(name, &[bob, go], 1.);
        for &(x, y, big) in wheels {
            let (name, own, r) = if big { ("wheel-big", (1080., 120.), 27.) } else { ("wheel-small", (1080., 200.), 17.) };
            s.put(name, &[Hold { about: own, turn: roll(r), stretch: (1., 1.), shift: (x - own.0, y - own.1) }, go], 1.);
        }
    };
    car("wagon-b", 49., &[(554., 235.9, false), (646., 235.9, false)]);
    car("wagon-a", 24.5, &[(554., 235.9, false), (646., 235.9, false)]);
    car("engine", 0., &[(552., 226.1, true), (612., 233.2, false), (652., 236.7, false)]);
    // Smoke, left where the funnel was as it came out, and up from there.
    let moving = 4. * u * (1. - u);
    for (i, name) in ["puff-3", "puff-2", "puff-1", "puff-2"].into_iter().enumerate() {
        let v = (t / 1.8 + i as f32 / 4.).fract();
        let far = if back { 1. } else { -1. };
        let a = (at + far * v * 14. * moving).to_radians();
        let (x, y) = (640. - MID, 127. - MID);
        let (x, y) = (MID + x * a.cos() - y * a.sin(), MID + x * a.sin() + y * a.cos());
        s.loose(name, (x, y - 46. * v), 0.3 * v, 0.2 + 0.4 * v, seen(v) * (0.35 + 0.65 * moving));
    }
}

fn pirate(s: &mut Stage) {
    let t = s.t;
    let helm = sway(t, 9.4, 4., 0.) + sway(t, 5.3, 1.5, 1.);
    let wheel = round(helm);
    s.put("wheel", &[wheel], 1.);
    // (What hangs from the rim or sits on it goes with it, and stays upright.)
    s.put("anchor", &[turned((398., 850.), sway(t, 3.1, 6., 0.) - helm), wheel], 1.);
    let stand = Hold { about: (533., 270.), turn: -helm * 0.85, stretch: (1., 1. + 0.012 * (TAU * t / 2.4).sin()), shift: (0., 0.) };
    s.put("parrot-tail", &[turned((600., 240.), sway(t, 2.7, 5., 0.)), stand, wheel], 1.);
    s.put("parrot-body", &[stand, wheel], 1.);
    let flutter = now_and_then(t, 6.8, 1.2, 3.).map_or(0., |u| (TAU * 2. * u).sin().abs() * bump(u).sqrt());
    s.put("parrot-wing", &[turned((545., 196.), -0.49 * flutter), stand, wheel], 1.);
    // A bird's head: still, then quickly another way.
    let look = |n: f32| (art::h(n as i32 as u32) * 2. - 1.) * 0.17;
    let (n, u) = ((t / 1.6).floor(), (t / 1.6).fract());
    let head = turned((535., 222.), look(n) + (look(n + 1.) - look(n)) * ease(((u - 0.88) / 0.12).max(0.)));
    s.put("parrot-head", &[head, stand, wheel], 1.);
    if now_and_then(t, 3.7, 0.13, 1.).is_some() {
        s.put("parrot-blink", &[head, stand, wheel], 1.);
    }
    if let Some(u) = now_and_then(t, 13.6, 4., 2.4) {
        s.loose("feather", (690. + 200. * u, 190. + 120. * u + 40. * u * u), 0.6 + (u * 13.).sin() * 0.45, 0.62, seen(u));
    }
}

fn wizard(s: &mut Stage) {
    let t = s.t;
    s.put("hoop", &[], 1.);
    s.put("books", &[], 1.);
    let tilt = turned((312., 803.), sway(t, 4.3, 3., 0.));
    s.put("bottle", &[tilt], 1.);
    s.put("potion", &[turned((312., 755.), sway(t, 4.3, 7., -0.9)), tilt], 1.);
    s.put("bottle-front", &[tilt], 1.);
    let wave = turned((910., 517.), sway(t, 3.4, 6., 0.));
    s.put("wand", &[wave], 1.);
    s.put("loop", &[], 1.);
    let breath = stretched((515., 304.), 1. - 0.008 * (TAU * t / 3.8).sin(), 1. + 0.016 * (TAU * t / 3.8).sin());
    s.put("hat-tip", &[turned((480., 184.), sway(t, 3.8, 8., 0.8)), breath], 1.);
    s.put("hat", &[breath], 1.);
    for i in 0..5 {
        let at = t / 2.6 + i as f32 / 5.;
        let (u, n) = (at.fract(), at.floor() as u32 * 5 + i);
        let way = -PI * (0.12 + 0.62 * art::h(n));
        let far = (1. - (1. - u) * (1. - u)) * (50. + 40. * art::h(n + 77));
        let (name, big) = [("star-2", 0.5), ("spark", 0.55), ("star-1", 0.4)][n as usize % 3];
        s.loose(name, (980. + way.cos() * far * 0.7, 362. + way.sin() * far + 34. * u * u), u * 2. + n as f32, big * (1. - 0.4 * u), seen(u));
    }
    for i in 0..3 {
        let u = (t / 3.1 + i as f32 / 3.).fract();
        s.loose("bubble", (314. - 16. * u + (u * 10. + i as f32).sin() * 9., 664. - 118. * u), 0., 0.3 + 0.32 * u, seen(u));
    }
}

fn royal(s: &mut Stage, front: bool) {
    let t = s.t;
    let crown = turned((505., 312.), sway(t, 4.2, 2., 0.));
    if !front {
        s.put("crown-back", &[crown], 1.);
        s.put("laurel", &[turned((440., 885.), sway(t, 5.6, 1.2, 0.))], 1.);
        return;
    }
    s.put("frame", &[], 1.);
    if let Some(u) = now_and_then(t, 6.4, 2.2, 0.) {
        s.put("shine", &[round((20. + 280. * ease(u)).to_radians())], hold(u) * 0.85);
    }
    s.put("tassel", &[turned((551., 948.), sway(t, 2.9, 7., 0.))], 1.);
    s.put("crown", &[crown], 1.);
    const SPOTS: [(f32, f32); 6] = [(848., 790.), (446., 160.), (894., 474.), (280., 640.), (560., 146.), (346., 235.)];
    let at = t / 1.3;
    let (u, n) = (at.fract(), at.floor() as usize);
    s.loose("glint", SPOTS[n % SPOTS.len()], 0.5 * u, 0.42 * bump(u), 1.);
}

fn mushroom(s: &mut Stage) {
    let t = s.t;
    s.put("fern", &[turned((768., 880.), sway(t, 5.2, 2., 0.))], 1.);
    s.put("branch", &[], 1.);
    let mut grown = |name: &str, foot: (f32, f32), every: f32, late: f32, much: f32| {
        let u = (TAU * t / every + late).sin() * much;
        s.put(name, &[Hold { about: foot, turn: u * 0.7, stretch: (1. - u * 0.6, 1. + u), shift: (0., 0.) }], 1.);
    };
    grown("mushroom-small-a", (300., 452.), 2.9, 0., 0.03);
    grown("mushroom-small-b", (472., 297.), 2.6, 1.4, 0.03);
    grown("mushroom-big", (376., 364.), 3.9, 2.4, 0.022);
    s.put("moss-front", &[], 1.);
    // The snail crawls to where the branch goes down, turns, and comes back.
    const FROM: f32 = 5.;
    const TO: f32 = 60.;
    const CRAWL: f32 = 34.;
    const TURN: f32 = 1.4;
    let trip = t.rem_euclid(2. * (CRAWL + TURN));
    let (back, u) = (trip >= CRAWL + TURN, trip % (CRAWL + TURN));
    let along = (u / CRAWL).min(1.);
    let turning = ((u - CRAWL) / TURN).max(0.);
    let at = FROM + (TO - FROM) * if back { 1. - along } else { along };
    // (One wave of its foot after another: long, then short, and on by that much.)
    let step = TAU * t / 1.7;
    let long = if turning > 0. { 0. } else { 0.035 * step.sin() };
    let looks = (PI * turning).cos() * if back { -1. } else { 1. };
    let looks = if looks.abs() < 0.04 { 0.04 } else { looks };
    let go = [Hold { about: (MID, 250.), stretch: (looks, 1.), ..STILL }, round((at + if turning > 0. { 0. } else { 0.25 * step.cos() } * if back { 1. } else { -1. }).to_radians())];
    let body = stretched((MID, 250.), 1. + long, 1. - long * 0.6);
    s.put("snail-body", &[body, go[0], go[1]], 1.);
    // Its eyes go in as it turns, and when it blinks.
    let eyes = stretched((681., 184.), 1., 1. - 0.7 * bump(turning.min(1.)) + 0.05 * (TAU * t / 2.3).sin());
    let lids = if now_and_then(t, 4.6, 0.16, 0.).is_some() { "snail-blink" } else { "snail-eyes" };
    s.put(lids, &[eyes, body, go[0], go[1]], 1.);
    s.put("snail-shell", &[turned((590., 243.), 0.045 * (step - 0.8).sin()), go[0], go[1]], 1.);
    for i in 0..4 {
        let at = t / 4.4 + i as f32 / 4.;
        let (u, n) = (at.fract(), at.floor() as u32 * 4 + i);
        let from = [(376., 200.), (270., 380.), (470., 220.), (330., 230.)][i as usize];
        s.loose(if n % 2 == 0 { "spore-1" } else { "spore-2" }, (from.0 - 40. * u + (u * 8. + n as f32).sin() * 14., from.1 - 95. * u), 0., 0.45 + 0.3 * art::h(n), seen(u));
    }
    if let Some(u) = now_and_then(t, 12., 3.8, 5.) {
        s.loose("leaf", (212. - 30. * u + (u * 10.).sin() * 20., 620. + 200. * u), 3. * u, 0.75, seen(u));
    }
}

fn gears(s: &mut Stage, front: bool) {
    let t = s.t;
    // One tick after another, twice a second: on by a step, and still.
    let tick = |t: f32| t.floor() + ease((t.fract() * 3.).min(1.));
    if !front {
        let (a, b) = (tick(t * 2.) * TAU / 48., tick(t * 2. + 0.4) * TAU / 40.);
        for (name, mid, turn) in [
            ("gear-big", (338.4, 364.5), a),
            ("gear-mid", (481.23, 251.7), -1.6 * a),
            ("gear-small", (593.3, 194.11), 2. * a),
            ("gear-c", (939.84, 448.69), b),
            ("gear-d", (950.5, 550.13), -10. / 7. * b),
        ] {
            s.put(name, &[turned(mid, turn % TAU)], 1.);
        }
        return;
    }
    s.put("band", &[], 1.);
    s.put("pins", &[], 1.);
    // The needle climbs until the whistle lets go.
    let round = t.rem_euclid(5.4);
    let blows = (4.4..5.2).contains(&round);
    let shake = if blows { moved((t * 71.).sin() * 1.4, (t * 57.).sin() * 1.1) } else { STILL };
    s.put("pipe", &[shake], 1.);
    let climb = if round < 4.4 { ease(round / 4.4) } else { 1. - ease(((round - 4.4) / 0.8).min(1.)) };
    s.put("needle", &[turned((308.7, 862.), 0.62 * climb + 0.035 * (t * 23.).sin() * (0.4 + climb)), shake], 1.);
    for i in 0..4 {
        let u = (round - 4.4 - 0.17 * i as f32 + if round < 4.4 { 5.4 } else { 0. }) / 1.7;
        if (0. ..1.).contains(&u) {
            let up = 1. - (1. - u) * (1. - u);
            s.loose(if i % 2 == 0 { "puff-1" } else { "puff-2" }, (206. - (30. + 14. * i as f32) * up, 540. - 120. * up), 0.3 * u, 0.2 + 0.5 * up, seen(u) * 0.92);
        }
    }
}
