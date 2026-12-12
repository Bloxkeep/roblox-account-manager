//! What moves over the painted theme pictures (other artists' paintings, assets/scenes/CREDITS.md): drawn from the
//! time alone, in the picture's 1600 × 1000 space scaled by `k`, over the theme's scene-*.jpg. Only small things that
//! the painting already has (snow, smoke, lamps, birds, mist), placed on its own lamps and skies.
use crate::pages::deco::{Pen, art::h};

/// The paintings that move.
pub(super) const IDS: [&str; 11] = [
    "skyisland",
    "snowcottage",
    "duskisland",
    "sunsetisle",
    "nightvillage",
    "floatcastle",
    "witchhouse",
    "moontemple",
    "volcanoport",
    "spirecity",
    "lighthouse",
];

pub(super) fn of(id: &str) -> Option<super::scenes::Move> {
    Some(match id {
        "skyisland" => skyisland,
        "snowcottage" => snowcottage,
        "duskisland" => duskisland,
        "sunsetisle" => sunsetisle,
        "nightvillage" => nightvillage,
        "floatcastle" => floatcastle,
        "witchhouse" => witchhouse,
        "moontemple" => moontemple,
        "volcanoport" => volcanoport,
        "spirecity" => spirecity,
        "lighthouse" => lighthouse,
        _ => return None,
    })
}

/// A lamp's light now, 0–1: two beats that never line up, so it wavers instead of pulsing.
fn flicker(t: f32, i: u32) -> f32 {
    let f = i as f32;
    (0.55 + 0.25 * (t * (5.3 + f * 0.7) + f * 2.1).sin() + 0.2 * (t * (8.9 + f * 0.4) + f).sin())
        .clamp(0., 1.)
}

/// Lamps in the painting (x, y, size) wavering: a warm spot over each.
fn lamps(p: &mut Pen, t: f32, k: f32, at: &[(f32, f32, f32)], hex: u32, a: f32) {
    for (i, &(x, y, r)) in at.iter().enumerate() {
        let f = flicker(t, i as u32);
        p.dot(x * k, y * k, r * k, hex, a * f);
    }
}

/// Stars blinking in a part of the sky (x0, y0, x1, y1).
fn stars(p: &mut Pen, t: f32, k: f32, sky: (f32, f32, f32, f32), n: u32, seed: u32, hex: u32) {
    let (x0, y0, x1, y1) = sky;
    for i in 0..n {
        let x = x0 + (x1 - x0) * h(seed + i);
        let y = y0 + (y1 - y0) * h(seed + i + 500);
        let a = ((t * (0.6 + 1.1 * h(seed + i + 900)) + i as f32 * 2.3).sin() * 0.5 + 0.5).powi(3);
        p.dot(
            x * k,
            y * k,
            (1.2 + 1.3 * h(seed + i + 700)) * k,
            hex,
            0.9 * a,
        );
    }
}

/// Far birds crossing a band of sky (y, its height), wings beating, each round again past the right edge.
fn flock(
    p: &mut Pen,
    t: f32,
    k: f32,
    y: f32,
    band: f32,
    n: u32,
    size: f32,
    speed: f32,
    hex: u32,
    a: f32,
    seed: u32,
) {
    for i in 0..n {
        let fi = i as f32;
        let sp = speed * (0.8 + 0.4 * h(seed + i + 40));
        let x = (h(seed + i) * 1900. + t * sp).rem_euclid(1900.) - 150.;
        let by = y + band * h(seed + i + 60) + (t * 0.8 + fi).sin() * size * 0.5;
        let s = size * (0.7 + 0.6 * h(seed + i + 80));
        let f = (t * 5.5 + fi * 1.7).sin() * 0.5 * s;
        p.line(
            &[
                ((x - s) * k, (by - f) * k),
                (x * k, by * k),
                ((x + s) * k, (by - f) * k),
            ],
            s * 0.18 * k,
            hex,
            a,
        );
    }
}

/// Smoke from a chimney or a crater at (x, y): puffs that rise, swell, lean with the wind and fade.
fn smoke(
    p: &mut Pen,
    t: f32,
    k: f32,
    (x, y): (f32, f32),
    n: u32,
    rise: f32,
    lean: f32,
    size: f32,
    hex: u32,
    a: f32,
    seed: u32,
) {
    for i in 0..n {
        let life = (t / (5. + 2. * h(seed + i)) + i as f32 / n as f32).fract();
        let px = x + lean * life * life + (t * 0.7 + i as f32).sin() * size * 0.15;
        let py = y - rise * life;
        let r = size * (0.25 + 1.2 * life);
        p.dot(
            px * k,
            py * k,
            r * k,
            hex,
            a * (life * 6.).min(1.) * (1. - life),
        );
    }
}

/// Long thin wisps of mist drifting along `y` (± `band`).
fn mist(p: &mut Pen, t: f32, k: f32, y: f32, band: f32, n: u32, hex: u32, a: f32, seed: u32) {
    for i in 0..n {
        let len = 380. + 420. * h(seed + i);
        let x =
            (h(seed + i + 20) * 2400. + t * (6. + 6. * h(seed + i + 30))).rem_euclid(2400.) - 600.;
        let my = y + band * (h(seed + i + 50) - 0.5) * 2.;
        let breathe = 0.6 + 0.4 * (t * 0.3 + i as f32 * 1.9).sin();
        p.pill(
            (x + len / 2.) * k,
            my * k,
            len * k,
            (26. + 30. * h(seed + i + 70)) * k,
            hex,
            a * breathe,
        );
    }
}

/// Snow falling over the whole picture.
fn snow(p: &mut Pen, t: f32, k: f32, n: u32, hex: u32, a: f32, seed: u32) {
    for i in 0..n {
        let sp = 28. + 34. * h(seed + i);
        let y = (h(seed + i + 100) * 1100. + t * sp).rem_euclid(1100.) - 50.;
        let x = (h(seed + i + 200) * 1700. + (t * 0.6 + i as f32).sin() * 22. + t * 6.)
            .rem_euclid(1700.)
            - 50.;
        let r = 1.6 + 2.6 * h(seed + i + 300);
        p.dot(
            x * k,
            y * k,
            r * k,
            hex,
            a * (0.5 + 0.5 * h(seed + i + 400)),
        );
    }
}

/// Glints on water: short strokes that swell and fade, in an area (x0, y0, x1, y1).
fn glints(
    p: &mut Pen,
    t: f32,
    k: f32,
    area: (f32, f32, f32, f32),
    n: u32,
    hex: u32,
    a: f32,
    seed: u32,
) {
    let (x0, y0, x1, y1) = area;
    for i in 0..n {
        let period = 2.2 + 2.5 * h(seed + i);
        let u = (t + i as f32 * 0.61) / period;
        let round = u.floor() as u32;
        let life = u.fract();
        let x = x0 + (x1 - x0) * h(seed + i * 7 + round * 131);
        let y = y0 + (y1 - y0) * h(seed + i * 7 + round * 131 + 1);
        let len = (10. + 26. * h(seed + i + 3)) * (0.6 + 0.4 * (y - y0) / (y1 - y0).max(1.));
        p.pill(
            x * k,
            y * k,
            len * k,
            3. * k,
            hex,
            a * (life * std::f32::consts::PI).sin(),
        );
    }
}

/// Fireflies wandering over an area.
fn fireflies(p: &mut Pen, t: f32, k: f32, area: (f32, f32, f32, f32), n: u32, hex: u32, seed: u32) {
    let (x0, y0, x1, y1) = area;
    for i in 0..n {
        let fi = i as f32;
        let x = x0
            + (x1 - x0)
                * (0.5
                    + 0.5
                        * (t * (0.05 + 0.04 * h(seed + i)) + fi * 2.7).sin()
                        * (0.6 + 0.4 * h(seed + i + 10)));
        let y =
            y0 + (y1 - y0) * (0.5 + 0.5 * (t * (0.07 + 0.05 * h(seed + i + 20)) + fi * 1.3).cos());
        let a = ((t * (0.8 + 0.8 * h(seed + i + 30)) + fi * 1.9).sin() * 0.5 + 0.5).powi(2);
        p.dot(x * k, y * k, 5. * k, hex, 0.25 * a);
        p.dot(x * k, y * k, 2.2 * k, hex, 0.95 * a);
    }
}

// ───────────────────────── The paintings ─────────────────────────

/// Only Komona: the island over a sea of clouds; mist drifting low, gulls far off.
fn skyisland(p: &mut Pen, t: f32, _w: f32, _hgt: f32, k: f32) {
    mist(p, t, k, 905., 50., 6, 0xffffff, 0.35, 10);
    flock(p, t, k, 140., 120., 4, 9., 22., 0x4a7a88, 0.6, 20);
}

/// Episode 24: the snowed cottage at night; snow falling, its windows and the penguin's lantern wavering.
fn snowcottage(p: &mut Pen, t: f32, _w: f32, _hgt: f32, k: f32) {
    lamps(
        p,
        t,
        k,
        &[
            (905., 750., 34.),
            (645., 752., 22.),
            (762., 492., 14.),
            (1418., 885., 16.),
        ],
        0xffc95a,
        0.22,
    );
    snow(p, t, k, 90, 0xf2f6ff, 0.8, 30);
}

/// Komona at dusk: birds crossing the red sky, thin clouds drifting past the sun.
fn duskisland(p: &mut Pen, t: f32, _w: f32, _hgt: f32, k: f32) {
    mist(p, t, k, 400., 110., 5, 0xffb08a, 0.12, 40);
    flock(p, t, k, 560., 100., 6, 14., 26., 0x3a1410, 0.7, 50);
}

/// Komona at sunset: the same sky, brighter.
fn sunsetisle(p: &mut Pen, t: f32, _w: f32, _hgt: f32, k: f32) {
    mist(p, t, k, 420., 110., 5, 0xfff0c8, 0.16, 60);
    flock(p, t, k, 580., 100., 6, 14., 26., 0x7a3a22, 0.6, 70);
}

/// Episode 30: a village at night; stars over the roofs, smoke from the chimney, the lit window wavering.
fn nightvillage(p: &mut Pen, t: f32, _w: f32, _hgt: f32, k: f32) {
    stars(p, t, k, (560., 40., 1480., 250.), 34, 80, 0xe8f0ff);
    smoke(p, t, k, (652., 322.), 7, 260., 90., 26., 0xb8c4dc, 0.14, 90);
    lamps(p, t, k, &[(882., 768., 30.)], 0xffb860, 0.25);
}

/// Episode 27: the city on its rock in a mint sky; clouds drifting, birds round the towers.
fn floatcastle(p: &mut Pen, t: f32, _w: f32, _hgt: f32, k: f32) {
    mist(p, t, k, 150., 100., 5, 0xffffff, 0.28, 100);
    flock(p, t, k, 120., 140., 5, 8., 18., 0x5a6a66, 0.55, 110);
}

/// Spooky Cute House: fireflies in the blue night, its windows wavering.
fn witchhouse(p: &mut Pen, t: f32, _w: f32, _hgt: f32, k: f32) {
    lamps(
        p,
        t,
        k,
        &[(930., 228., 20.), (838., 582., 34.), (1212., 502., 22.)],
        0xffc070,
        0.22,
    );
    fireflies(p, t, k, (80., 560., 1520., 940.), 14, 0xd8ff9a, 120);
}

/// Episode 36, the temple of Ah: stars over the cliff, mist creeping under the temple, its lamps wavering.
fn moontemple(p: &mut Pen, t: f32, _w: f32, _hgt: f32, k: f32) {
    stars(p, t, k, (320., 30., 1500., 200.), 26, 130, 0xdcecf6);
    mist(p, t, k, 830., 70., 7, 0xa8c4d6, 0.12, 140);
    lamps(
        p,
        t,
        k,
        &[(1062., 490., 12.), (1218., 530., 10.), (1132., 820., 14.)],
        0xffc070,
        0.25,
    );
}

/// Episode 37: the port under the volcano; its smoke rising, gulls over the bay, glints on the water.
fn volcanoport(p: &mut Pen, t: f32, _w: f32, _hgt: f32, k: f32) {
    smoke(
        p,
        t,
        k,
        (985., 260.),
        9,
        220.,
        260.,
        50.,
        0x3c3c40,
        0.18,
        150,
    );
    flock(p, t, k, 110., 200., 6, 11., 16., 0xf4f8fa, 0.8, 160);
    glints(p, t, k, (40., 900., 1560., 990.), 40, 0xffffff, 0.55, 170);
}

/// Episode 38, the healer's town: its lanterns wavering, mist under the bridge.
fn spirecity(p: &mut Pen, t: f32, _w: f32, _hgt: f32, k: f32) {
    lamps(
        p,
        t,
        k,
        &[
            (318., 598., 12.),
            (474., 598., 12.),
            (838., 586., 12.),
            (930., 588., 12.),
            (1104., 600., 12.),
            (1484., 742., 14.),
            (1484., 984., 16.),
        ],
        0xffc060,
        0.3,
    );
    mist(p, t, k, 900., 60., 6, 0xc8dcec, 0.14, 180);
}

/// Raghukamath's sunset: the lighthouse's lamp, the sun's glints along the sea, clouds drifting.
fn lighthouse(p: &mut Pen, t: f32, _w: f32, _hgt: f32, k: f32) {
    let beat = ((t * 0.9).sin() * 0.5 + 0.5).powi(4);
    p.dot(382. * k, 300. * k, 16. * k, 0xfff2c0, 0.5 * beat);
    glints(p, t, k, (1300., 520., 1600., 980.), 36, 0xfff0b0, 0.7, 190);
    glints(p, t, k, (0., 560., 1300., 980.), 26, 0xffffff, 0.35, 200);
}
