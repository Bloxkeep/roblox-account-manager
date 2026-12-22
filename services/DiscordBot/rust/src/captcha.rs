// The /verify captcha: five characters drawn into a PNG, each tilted, moved and coloured on its own, crossed by wavy lines
// and dots so a script can't simply read it. No library: a 5×7 font as joined round strokes, a PNG written by hand.
use crate::js;
use wasm_bindgen::JsCast;

// Letters and numbers that can't be mistaken for one another (no 0/O, 1/I/L, 2/Z, 5/S, 6/G, 8/B).
const ALPHABET: &[u8] = b"ACDEFHJKMNPRTUVWXY3479";
fn glyph(ch: char) -> Option<&'static str> {
    Some(match ch {
        'A' => ".###.|#...#|#...#|#####|#...#|#...#|#...#",
        'C' => ".###.|#...#|#....|#....|#....|#...#|.###.",
        'D' => "####.|#...#|#...#|#...#|#...#|#...#|####.",
        'E' => "#####|#....|#....|####.|#....|#....|#####",
        'F' => "#####|#....|#....|####.|#....|#....|#....",
        'H' => "#...#|#...#|#...#|#####|#...#|#...#|#...#",
        'J' => "..###|...#.|...#.|...#.|...#.|#..#.|.##..",
        'K' => "#...#|#..#.|#.#..|##...|#.#..|#..#.|#...#",
        'M' => "#...#|##.##|#.#.#|#.#.#|#...#|#...#|#...#",
        'N' => "#...#|#...#|##..#|#.#.#|#..##|#...#|#...#",
        'P' => "####.|#...#|#...#|####.|#....|#....|#....",
        'R' => "####.|#...#|#...#|####.|#.#..|#..#.|#...#",
        'T' => "#####|..#..|..#..|..#..|..#..|..#..|..#..",
        'U' => "#...#|#...#|#...#|#...#|#...#|#...#|.###.",
        'V' => "#...#|#...#|#...#|#...#|#...#|.#.#.|..#..",
        'W' => "#...#|#...#|#...#|#.#.#|#.#.#|##.##|#...#",
        'X' => "#...#|#...#|.#.#.|..#..|.#.#.|#...#|#...#",
        'Y' => "#...#|#...#|.#.#.|..#..|..#..|..#..|..#..",
        '3' => "####.|....#|....#|.###.|....#|....#|####.",
        '4' => "...#.|..##.|.#.#.|#..#.|#####|...#.|...#.",
        '7' => "#####|....#|...#.|..#..|.#...|.#...|.#...",
        '9' => ".###.|#...#|#...#|.####|....#|...#.|.##..",
        _ => return None,
    })
}
pub const CODE_LENGTH: usize = 5;
const WIDTH: usize = 300;
const HEIGHT: usize = 100;

fn between(a: f64, b: f64) -> f64 {
    a + js::random() * (b - a)
}

/** Math.round (halves go up, -2.5 is -2). */
fn round(x: f64) -> f64 {
    (x + 0.5).floor()
}

struct Canvas {
    rgb: Vec<u8>,
}

impl Canvas {
    fn dot(&mut self, x: f64, y: f64, color: [u8; 3], r: f64) {
        let mut dy = -r.ceil();
        while dy <= r {
            let mut dx = -r.ceil();
            while dx <= r {
                let (px, py) = (round(x + dx), round(y + dy));
                if dx * dx + dy * dy <= r * r && px >= 0.0 && py >= 0.0 && px < WIDTH as f64 && py < HEIGHT as f64 {
                    let at = (py as usize * WIDTH + px as usize) * 3;
                    self.rgb[at..at + 3].copy_from_slice(&color);
                }
                dx += 1.0;
            }
            dy += 1.0;
        }
    }
    fn stroke(&mut self, (x1, y1): (f64, f64), (x2, y2): (f64, f64), color: [u8; 3], r: f64) {
        let steps = f64::max(1.0, (x2 - x1).hypot(y2 - y1).ceil());
        let mut s = 0.0;
        while s <= steps {
            self.dot(x1 + (x2 - x1) * s / steps, y1 + (y2 - y1) * s / steps, color, r);
            s += 1.0;
        }
    }
    fn wave(&mut self, color: [u8; 3], r: f64) {
        let y0 = between(30.0, HEIGHT as f64 - 30.0);
        let amp = between(8.0, 18.0);
        let freq = between(0.02, 0.045);
        let phase = between(0.0, 6.3);
        for x in 0..WIDTH {
            let x = x as f64;
            self.dot(x, y0 + amp * (x * freq + phase).sin(), color, r);
        }
    }
}

fn dark() -> [u8; 3] {
    let (a, b, c) = (between(10.0, 110.0), between(10.0, 110.0), between(20.0, 130.0));
    [a.floor() as u8, b.floor() as u8, c.floor() as u8]
}
fn pale() -> [u8; 3] {
    let (a, b, c) = (between(120.0, 180.0), between(120.0, 180.0), between(130.0, 190.0));
    [a.floor() as u8, b.floor() as u8, c.floor() as u8]
}

/** A new code, and its picture as PNG bytes. `fixed` (tests only) is the code to draw instead of a random one. */
pub async fn captcha(fixed: Option<&str>) -> (String, Vec<u8>) {
    let code = match fixed.filter(|f| !f.is_empty()) {
        Some(f) => f.to_string(),
        None => (0..CODE_LENGTH).map(|_| ALPHABET[(js::random() * ALPHABET.len() as f64).floor() as usize] as char).collect(),
    };
    let mut c = Canvas { rgb: vec![0; WIDTH * HEIGHT * 3] };
    for i in 0..WIDTH * HEIGHT {
        let shade = 236.0 + (js::random() * 16.0).floor();
        let g = shade - (js::random() * 6.0).floor();
        let b = shade - (js::random() * 10.0).floor();
        c.rgb[i * 3..i * 3 + 3].copy_from_slice(&[shade as u8, g as u8, b as u8]);
    }
    let p = pale();
    c.wave(p, 1.4);
    let p = pale();
    c.wave(p, 1.4);
    // The letters: the cells of the 5×7 font joined into strokes (sideways, down, and across a corner when nothing else
    // joins them), each letter tilted, moved and coloured on its own.
    let chars: Vec<char> = code.chars().collect();
    let step = WIDTH as f64 / (chars.len() as f64 + 1.0);
    for (k, ch) in chars.iter().enumerate() {
        let rows: Vec<Vec<char>> = glyph(*ch).map(|g| g.split('|').map(|r| r.chars().collect()).collect()).unwrap_or_default();
        let on = |gx: i32, gy: i32| -> bool {
            gx >= 0 && gy >= 0 && rows.get(gy as usize).and_then(|r| r.get(gx as usize)) == Some(&'#')
        };
        let color = dark();
        let angle = between(-0.3, 0.3);
        let cx = step * (k as f64 + 1.0) + between(-4.0, 4.0);
        let cy = HEIGHT as f64 / 2.0 + between(-6.0, 6.0);
        let sx = between(6.2, 7.2);
        let sy = between(7.6, 8.6);
        let (cos, sin) = (angle.cos(), angle.sin());
        let at = |gx: i32, gy: i32| -> (f64, f64) {
            let (lx, ly) = ((gx as f64 - 2.0) * sx, (gy as f64 - 3.0) * sy);
            (cx + lx * cos - ly * sin, cy + lx * sin + ly * cos)
        };
        for (gy, row) in rows.iter().enumerate() {
            for gx in 0..row.len() {
                let (gx, gy) = (gx as i32, gy as i32);
                if !on(gx, gy) {
                    continue;
                }
                let (x, y) = at(gx, gy);
                c.dot(x, y, color, 2.6);
                let mut links = vec![(1, 0), (0, 1)];
                if !on(gx + 1, gy) && !on(gx, gy + 1) {
                    links.push((1, 1));
                }
                if !on(gx - 1, gy) && !on(gx, gy + 1) {
                    links.push((-1, 1));
                }
                for (dx, dy) in links {
                    if on(gx + dx, gy + dy) {
                        c.stroke(at(gx, gy), at(gx + dx, gy + dy), color, 2.6);
                    }
                }
            }
        }
    }
    // A thin line in front of the letters, and dots everywhere.
    let d = dark();
    c.wave(d, 0.9);
    for _ in 0..600 {
        let x = js::random() * WIDTH as f64;
        let y = js::random() * HEIGHT as f64;
        let color = if js::random() < 0.5 { dark() } else { pale() };
        let r = if js::random() < 0.8 { 0.5 } else { 1.2 };
        c.dot(x, y, color, r);
    }
    let png = png(WIDTH, HEIGHT, &c.rgb).await;
    (code, png)
}

// ── PNG ──

fn crc32(bytes: &[u8]) -> u32 {
    let mut table = [0u32; 256];
    for (n, t) in table.iter_mut().enumerate() {
        let mut c = n as u32;
        for _ in 0..8 {
            c = if c & 1 != 0 { 0xedb88320 ^ (c >> 1) } else { c >> 1 };
        }
        *t = c;
    }
    let mut c = 0xffffffffu32;
    for b in bytes {
        c = table[((c ^ *b as u32) & 0xff) as usize] ^ (c >> 8);
    }
    c ^ 0xffffffff
}

fn chunk(kind: &str, data: &[u8]) -> Vec<u8> {
    let mut out = Vec::with_capacity(12 + data.len());
    out.extend_from_slice(&(data.len() as u32).to_be_bytes());
    out.extend_from_slice(kind.as_bytes());
    out.extend_from_slice(data);
    let crc = crc32(&out[4..]);
    out.extend_from_slice(&crc.to_be_bytes());
    out
}

/** The platform's CompressionStream('deflate'), as the JavaScript bot used it. */
async fn deflate(raw: &[u8]) -> Vec<u8> {
    let run = async {
        let parts = js_sys::Array::of1(&js_sys::Uint8Array::from(raw));
        let blob = web_sys::Blob::new_with_u8_array_sequence(&parts)?;
        // new CompressionStream('deflate')
        let class: js_sys::Function = js_sys::Reflect::get(&js_sys::global(), &"CompressionStream".into())?.dyn_into()?;
        let cs = js_sys::Reflect::construct(&class, &js_sys::Array::of1(&"deflate".into()))?;
        let readable: web_sys::ReadableStream = js_sys::Reflect::get(&cs, &"readable".into())?.dyn_into()?;
        let writable: web_sys::WritableStream = js_sys::Reflect::get(&cs, &"writable".into())?.dyn_into()?;
        let pair = web_sys::ReadableWritablePair::new(&readable, &writable);
        let piped = blob.stream().pipe_through(&pair);
        let res = web_sys::Response::new_with_opt_readable_stream(Some(&piped))?;
        let buf = wasm_bindgen_futures::JsFuture::from(res.array_buffer()?).await?;
        Ok::<Vec<u8>, wasm_bindgen::JsValue>(js_sys::Uint8Array::new(&buf.unchecked_into()).to_vec())
    };
    run.await.unwrap_or_default()
}

/** RGB pixels (8 bits each) as a PNG file. */
async fn png(width: usize, height: usize, rgb: &[u8]) -> Vec<u8> {
    let mut raw = vec![0u8; (width * 3 + 1) * height]; // each row: filter 0 ("none"), then its pixels
    for y in 0..height {
        let at = y * (width * 3 + 1) + 1;
        raw[at..at + width * 3].copy_from_slice(&rgb[y * width * 3..(y + 1) * width * 3]);
    }
    let zlib = deflate(&raw).await;
    let mut header = Vec::with_capacity(13);
    header.extend_from_slice(&(width as u32).to_be_bytes());
    header.extend_from_slice(&(height as u32).to_be_bytes());
    header.extend_from_slice(&[8, 2, 0, 0, 0]); // 8 bits, RGB, deflate, no filter method, not interlaced
    let mut out = vec![137, 80, 78, 71, 13, 10, 26, 10];
    out.extend(chunk("IHDR", &header));
    out.extend(chunk("IDAT", &zlib));
    out.extend(chunk("IEND", &[]));
    out
}
