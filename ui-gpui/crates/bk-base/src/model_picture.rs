//! A game's 3D view (a ViewportFrame: a pet turning in its card, the model beside a stat) as a picture. The stats
//! reader describes the model it saw (`ModelPicture` in the reader: the camera, and each part's place, size, colour,
//! mesh and pictures), and the number it gave it (below 0, never a Roblox asset's). Here the meshes and pictures are
//! fetched from Roblox signed in with the game's place (the game's private assets are asked for the way its own
//! client asks), Roblox's mesh files read (every version, the newest compressed with Draco), and the model drawn the
//! way the game's camera looks at it, framed to fill a square, into a PNG kept on disk by its number.
use crate::threads::Hold;
use serde_json::Value;
use std::collections::{BTreeMap, HashMap, HashSet};
use std::path::PathBuf;
use std::sync::{LazyLock, Mutex};
use std::time::{Duration, Instant};

type V3 = [f32; 3];

/// The picture's side, in dots, and how many times finer it is drawn first (then averaged: smooth edges).
const SIDE: usize = 192;
const FINE: usize = 2;

fn folder() -> PathBuf {
    crate::images::kept_dir("models")
}

fn picture_file(key: i64) -> PathBuf {
    folder().join(format!("{}.png", key.unsigned_abs()))
}

fn description_file(key: i64) -> PathBuf {
    folder().join(format!("{}.json", key.unsigned_abs()))
}

/// Models being drawn now, and those that couldn't be (asked again after a while: a network that dropped).
static DRAWING: LazyLock<Mutex<HashSet<i64>>> = LazyLock::new(Default::default);
static FAILED: LazyLock<Mutex<HashMap<i64, Instant>>> = LazyLock::new(Default::default);
const AGAIN_AFTER: Duration = Duration::from_secs(600);

/// Keeps a model the reader described (`model`), seen in the game at `place`, for drawing when its picture is
/// wanted. One kept already is left as it is: the same number is the same parts.
pub fn keep(key: i64, place: i64, model: &Value) {
    if key >= 0 || !model.is_object() {
        return;
    }
    let file = description_file(key);
    if file.exists() || picture_file(key).exists() {
        return;
    }
    let _ = std::fs::create_dir_all(folder());
    let text = serde_json::json!({ "place": place, "model": model }).to_string();
    let temporary = file.with_extension("tmp");
    if std::fs::write(&temporary, text).is_ok() {
        let _ = std::fs::rename(&temporary, &file);
    }
}

/// The picture of model `key` (a file address the picture loader reads), when it is drawn. Not drawn yet: the
/// drawing starts (signed in as `cookie`, which the game's private meshes need), and `done` is called when it ends.
pub fn url(key: i64, cookie: Option<&str>, done: fn()) -> Option<String> {
    let file = picture_file(key);
    if file.exists() {
        return Some(format!("file:///{}", file.display()));
    }
    let cookie = cookie?.to_string();
    if FAILED.hold().get(&key).is_some_and(|at| at.elapsed() < AGAIN_AFTER) || !description_file(key).exists() {
        return None;
    }
    if !DRAWING.hold().insert(key) {
        return None;
    }
    crate::threads::run(move || {
        let started = Instant::now();
        let result = draw_kept(key, &cookie);
        DRAWING.hold().remove(&key);
        match result {
            Ok(parts) => {
                crate::hooks::note(&format!("Game stats pictures: a 3D model drawn ({parts} parts) in {} ms.", started.elapsed().as_millis()));
                done();
            }
            Err(why) => {
                FAILED.hold().insert(key, Instant::now());
                crate::hooks::note(&format!("Game stats pictures: a 3D model not drawn ({why})."));
            }
        }
    });
    None
}

fn draw_kept(key: i64, cookie: &str) -> Result<usize, String> {
    let text = std::fs::read_to_string(description_file(key)).map_err(|e| e.to_string())?;
    let kept: Value = serde_json::from_str(&text).map_err(|e| e.to_string())?;
    let place = kept.get("place").and_then(Value::as_i64).unwrap_or(0);
    let model = kept.get("model").ok_or("no model")?;
    let parts = parts_of(model);
    if parts.is_empty() {
        return Err("no parts".into());
    }
    let meshes: Vec<i64> = parts.iter().filter_map(|p| p.mesh).collect();
    let pictures: Vec<i64> = parts.iter().flat_map(|p| p.texture.into_iter().chain(p.decals.iter().map(|d| d.texture))).collect();
    let mesh_bytes = assets(cookie, place, &meshes, "Mesh");
    let picture_bytes = assets(cookie, place, &pictures, "Image");
    let mut scene = Scene::default();
    let mut drawn = 0;
    for part in &parts {
        let shape = match part.mesh {
            Some(id) => match mesh_bytes.get(&id).and_then(|b| read_mesh(b)) {
                Some(m) => m,
                // (A mesh Roblox didn't give, or one this can't read: the part is left out rather than drawn wrong.)
                None => continue,
            },
            None => primitive(part.shape),
        };
        let texture = part.texture.and_then(|t| picture_bytes.get(&t)).and_then(|b| decode(b));
        let decals = part.decals.iter().filter_map(|d| Some((d, decode(picture_bytes.get(&d.texture)?)?))).collect();
        scene.add(part, &shape, texture, decals);
        drawn += 1;
    }
    if drawn == 0 {
        return Err(format!("none of {} parts' meshes came", parts.len()));
    }
    let camera = model.get("cam").and_then(Value::as_array).filter(|c| c.len() == 12).map(|c| {
        let mut out = [0f32; 12];
        for (o, v) in out.iter_mut().zip(c) {
            *o = v.as_f64().unwrap_or(0.) as f32;
        }
        out
    });
    let png = scene.render(camera).ok_or("nothing to see")?;
    let file = picture_file(key);
    let temporary = file.with_extension("tmp");
    std::fs::write(&temporary, png).map_err(|e| e.to_string())?;
    std::fs::rename(&temporary, &file).map_err(|e| e.to_string())?;
    let _ = std::fs::remove_file(description_file(key));
    Ok(drawn)
}

// ───────── The description ─────────

struct Decal {
    face: u32,
    texture: i64,
    alpha: f32,
    tint: V3,
}

struct Part {
    /// Rotation rows, then position.
    cf: [f32; 12],
    size: V3,
    color: V3,
    alpha: f32,
    /// Ball 0, block 1, cylinder 2, wedge 3, corner wedge 4.
    shape: u8,
    mesh: Option<i64>,
    texture: Option<i64>,
    /// A SpecialMesh's mesh: placed by its own scale and offset, not fitted to the part.
    file: bool,
    scale: V3,
    offset: V3,
    decals: Vec<Decal>,
}

fn floats<const N: usize>(v: Option<&Value>) -> Option<[f32; N]> {
    let a = v?.as_array()?;
    (a.len() == N).then_some(())?;
    let mut out = [0f32; N];
    for (o, x) in out.iter_mut().zip(a) {
        *o = x.as_f64()? as f32;
    }
    Some(out)
}

fn parts_of(model: &Value) -> Vec<Part> {
    let id = |v: Option<&Value>| v.and_then(Value::as_i64).filter(|n| *n > 0);
    model
        .get("parts")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .filter_map(|p| {
            let rgb = floats::<3>(p.get("color")).unwrap_or([163., 162., 165.]);
            Some(Part {
                cf: floats::<12>(p.get("cf"))?,
                size: floats::<3>(p.get("size"))?,
                color: [rgb[0] / 255., rgb[1] / 255., rgb[2] / 255.],
                alpha: p.get("alpha").and_then(Value::as_f64).unwrap_or(0.) as f32,
                shape: p.get("shape").and_then(Value::as_u64).unwrap_or(1) as u8,
                mesh: id(p.get("mesh")),
                texture: id(p.get("tex")),
                file: p.get("file").and_then(Value::as_bool).unwrap_or(false),
                scale: floats::<3>(p.get("scale")).unwrap_or([1., 1., 1.]),
                offset: floats::<3>(p.get("offset")).unwrap_or([0., 0., 0.]),
                decals: p
                    .get("decals")
                    .and_then(Value::as_array)
                    .into_iter()
                    .flatten()
                    .filter_map(|d| {
                        Some(Decal {
                            face: d.get("face")?.as_u64()? as u32,
                            texture: id(d.get("tex"))?,
                            alpha: d.get("alpha").and_then(Value::as_f64).unwrap_or(0.) as f32,
                            tint: floats::<3>(d.get("color")).unwrap_or([1., 1., 1.]),
                        })
                    })
                    .collect(),
            })
        })
        .collect()
}

// ───────── Fetching ─────────

/// The assets' files, by id: kept on disk once fetched (a pet's meshes are the same each time), the rest asked for
/// from Roblox signed in with the game's place, then fetched from where it says they are.
fn assets(cookie: &str, place: i64, ids: &[i64], kind: &str) -> HashMap<i64, Vec<u8>> {
    let dir = folder().join(kind.to_ascii_lowercase());
    let mut out = HashMap::new();
    let mut ask: Vec<i64> = Vec::new();
    for id in ids {
        if out.contains_key(id) || ask.contains(id) {
            continue;
        }
        match std::fs::read(dir.join(id.to_string())) {
            Ok(b) if !b.is_empty() => {
                out.insert(*id, b);
            }
            _ => ask.push(*id),
        }
    }
    if ask.is_empty() {
        return out;
    }
    let places = crate::roblox::private_assets(cookie, place, &ask, kind).unwrap_or_default();
    let agent = crate::net::builder().timeout(Duration::from_secs(30)).build();
    let _ = std::fs::create_dir_all(&dir);
    for (id, at) in places {
        let Ok(r) = agent.get(&at).call() else { continue };
        let mut bytes = Vec::new();
        if std::io::Read::read_to_end(&mut r.into_reader().take(32 << 20), &mut bytes).is_ok() && !bytes.is_empty() {
            let _ = std::fs::write(dir.join(id.to_string()), &bytes);
            out.insert(id, bytes);
        }
    }
    out
}

use std::io::Read as _;

fn decode(bytes: &[u8]) -> Option<Texture> {
    let img = image::load_from_memory(bytes).ok()?.to_rgba8();
    let (w, h) = img.dimensions();
    (w > 0 && h > 0).then(|| Texture { w: w as usize, h: h as usize, rgba: img.into_raw() })
}

struct Texture {
    w: usize,
    h: usize,
    rgba: Vec<u8>,
}

impl Texture {
    /// The colour at (u, v) (v downward, as Roblox's meshes keep it; the picture repeats past 0..1), and its alpha.
    fn at(&self, u: f32, v: f32) -> [f32; 4] {
        let x = ((u - u.floor()) * self.w as f32) as usize % self.w;
        let y = ((v - v.floor()) * self.h as f32) as usize % self.h;
        let i = (y * self.w + x) * 4;
        let p = &self.rgba[i..i + 4];
        [p[0] as f32 / 255., p[1] as f32 / 255., p[2] as f32 / 255., p[3] as f32 / 255.]
    }
}

// ───────── Roblox's mesh files ─────────

/// A mesh: its points (with normals and picture places when the file has them) and its triangles (the finest level of
/// detail only: the coarser ones a file also holds would be drawn over it).
#[derive(Default, Debug)]
pub struct Mesh {
    pub points: Vec<V3>,
    pub normals: Vec<V3>,
    pub uvs: Vec<[f32; 2]>,
    pub faces: Vec<[u32; 3]>,
}

fn u16_at(b: &[u8], at: usize) -> Option<u16> {
    Some(u16::from_le_bytes(b.get(at..at + 2)?.try_into().ok()?))
}
fn u32_at(b: &[u8], at: usize) -> Option<u32> {
    Some(u32::from_le_bytes(b.get(at..at + 4)?.try_into().ok()?))
}
fn f32_at(b: &[u8], at: usize) -> Option<f32> {
    Some(f32::from_le_bytes(b.get(at..at + 4)?.try_into().ok()?))
}

/// Reads a Roblox mesh file, versions 1.00 to 7.00.
pub fn read_mesh(b: &[u8]) -> Option<Mesh> {
    let line_end = b.iter().take(32).position(|c| *c == b'\n')?;
    let head = std::str::from_utf8(&b[..line_end]).ok()?.trim();
    let version = head.strip_prefix("version ")?;
    let body = line_end + 1;
    let mesh = match version {
        "1.00" | "1.01" => text_mesh(std::str::from_utf8(&b[body..]).ok()?, version == "1.00"),
        "2.00" | "3.00" | "3.01" => old_mesh(b, body, version.starts_with('3')),
        "4.00" | "4.01" | "5.00" => skinned_mesh(b, body, version == "5.00"),
        v if v.starts_with("6.") || v.starts_with("7.") => chunked_mesh(b, body),
        _ => None,
    }?;
    let n = mesh.points.len() as u32;
    (!mesh.faces.is_empty() && mesh.faces.iter().all(|f| f.iter().all(|i| *i < n))).then_some(mesh)
}

/// Version 1: text, a face being three points of [position][normal][uv] each (1.00's positions at half size).
fn text_mesh(text: &str, halved: bool) -> Option<Mesh> {
    let mut numbers = Vec::new();
    for group in text.split('[').skip(1) {
        let inner = group.split(']').next()?;
        let v: Vec<f32> = inner.split(',').filter_map(|x| x.trim().parse().ok()).collect();
        numbers.push(v);
    }
    let mut m = Mesh::default();
    for face in numbers.chunks_exact(9) {
        let mut idx = [0u32; 3];
        for (k, point) in face.chunks_exact(3).enumerate() {
            let (p, n, t) = (&point[0], &point[1], &point[2]);
            if p.len() < 3 || n.len() < 3 || t.len() < 2 {
                return None;
            }
            let s = if halved { 0.5 } else { 1. };
            idx[k] = m.points.len() as u32;
            m.points.push([p[0] * s, p[1] * s, p[2] * s]);
            m.normals.push([n[0], n[1], n[2]]);
            m.uvs.push([t[0], 1. - t[1]]);
        }
        m.faces.push(idx);
    }
    Some(m)
}

/// Points of `size` bytes each: position, normal, uv.
fn points_at(b: &[u8], at: usize, count: usize, size: usize, m: &mut Mesh) -> Option<()> {
    if size < 32 || b.len() < at + count * size {
        return None;
    }
    for i in 0..count {
        let o = at + i * size;
        m.points.push([f32_at(b, o)?, f32_at(b, o + 4)?, f32_at(b, o + 8)?]);
        m.normals.push([f32_at(b, o + 12)?, f32_at(b, o + 16)?, f32_at(b, o + 20)?]);
        m.uvs.push([f32_at(b, o + 24)?, f32_at(b, o + 28)?]);
    }
    Some(())
}

fn faces_at(b: &[u8], at: usize, from: usize, to: usize) -> Option<Vec<[u32; 3]>> {
    (from..to).map(|i| Some([u32_at(b, at + i * 12)?, u32_at(b, at + i * 12 + 4)?, u32_at(b, at + i * 12 + 8)?])).collect()
}

/// The finest level's faces from a file's level offsets (in faces), else all of them.
fn first_level(levels: &[u32], all: usize) -> (usize, usize) {
    match levels {
        [a, b, ..] if (*a as usize) < (*b as usize) && (*b as usize) <= all => (*a as usize, *b as usize),
        _ => (0, all),
    }
}

/// Versions 2 and 3: a header, points, faces, and (3) the levels of detail.
fn old_mesh(b: &[u8], at: usize, levels: bool) -> Option<Mesh> {
    let header = u16_at(b, at)? as usize;
    let vsize = *b.get(at + 2)? as usize;
    let (count_at, lod_count) = if levels { (at + 8, u16_at(b, at + 6)? as usize) } else { (at + 4, 0) };
    let (nv, nf) = (u32_at(b, count_at)? as usize, u32_at(b, count_at + 4)? as usize);
    let mut m = Mesh::default();
    let points = at + header;
    points_at(b, points, nv, vsize, &mut m)?;
    let faces = points + nv * vsize;
    let lods: Vec<u32> = (0..lod_count).filter_map(|i| u32_at(b, faces + nf * 12 + i * 4)).collect();
    let (from, to) = first_level(&lods, nf);
    m.faces = faces_at(b, faces, from, to)?;
    Some(m)
}

/// Versions 4 and 5: points of 40 bytes, their bones' weights when it has bones, faces, levels of detail.
fn skinned_mesh(b: &[u8], at: usize, _facs: bool) -> Option<Mesh> {
    let header = u16_at(b, at)? as usize;
    let (nv, nf) = (u32_at(b, at + 4)? as usize, u32_at(b, at + 8)? as usize);
    let (nlods, nbones) = (u16_at(b, at + 12)? as usize, u16_at(b, at + 14)? as usize);
    let mut m = Mesh::default();
    let points = at + header;
    points_at(b, points, nv, 40, &mut m)?;
    let faces = points + nv * 40 + if nbones > 0 { nv * 8 } else { 0 };
    let lods: Vec<u32> = (0..nlods).filter_map(|i| u32_at(b, faces + nf * 12 + i * 4)).collect();
    let (from, to) = first_level(&lods, nf);
    m.faces = faces_at(b, faces, from, to)?;
    Some(m)
}

/// Versions 6 and 7: chunks; COREMESH holds the points and faces (version 2 of it compressed with Draco), LODS the
/// levels of detail.
fn chunked_mesh(b: &[u8], mut at: usize) -> Option<Mesh> {
    let mut mesh = None;
    let mut lods = Vec::new();
    while at + 16 <= b.len() {
        let name = &b[at..at + 8];
        let version = u32_at(b, at + 8)?;
        let size = u32_at(b, at + 12)? as usize;
        let data = b.get(at + 16..at + 16 + size)?;
        match (name, version) {
            (b"COREMESH", 1) => {
                let nv = u32_at(data, 0)? as usize;
                let mut m = Mesh::default();
                points_at(data, 4, nv, 40, &mut m)?;
                let fa = 4 + nv * 40;
                let nf = u32_at(data, fa)? as usize;
                m.faces = faces_at(data, fa + 4, 0, nf)?;
                mesh = Some(m);
            }
            (b"COREMESH", 2) => {
                let len = u32_at(data, 0)? as usize;
                mesh = Some(draco_mesh(data.get(4..4 + len)?)?);
            }
            (b"LODS\0\0\0\0", 1) => {
                let n = u32_at(data, 3)? as usize;
                lods = (0..n).filter_map(|i| u32_at(data, 7 + i * 4)).collect();
            }
            _ => {}
        }
        at += 16 + size;
    }
    let mut m = mesh?;
    let (from, to) = first_level(&lods, m.faces.len());
    m.faces = m.faces[from..to].to_vec();
    Some(m)
}

fn draco_mesh(data: &[u8]) -> Option<Mesh> {
    use draco_core::{decoder_buffer::DecoderBuffer, mesh_decoder::MeshDecoder, DataType, GeometryAttributeType, PointIndex};
    let mut buffer = DecoderBuffer::new(data);
    let mut dm = draco_core::Mesh::new();
    if MeshDecoder::new().decode(&mut buffer, &mut dm).is_err() {
        return None;
    }
    let n = dm.num_points();
    let read = |att: &draco_core::PointAttribute, comps: usize| -> Option<Vec<f32>> {
        if att.data_type() != DataType::Float32 || (att.num_components() as usize) < comps {
            return None;
        }
        let stride = att.num_components() as usize * 4;
        let data = att.buffer().data();
        let mut out = Vec::with_capacity(n * comps);
        for p in 0..n {
            let i = att.mapped_index(PointIndex(p as u32)).0 as usize;
            for k in 0..comps {
                out.push(f32_at(data, i * stride + k * 4)?);
            }
        }
        Some(out)
    };
    let positions = read(dm.named_attribute(GeometryAttributeType::Position)?, 3)?;
    let mut m = Mesh { points: positions.chunks_exact(3).map(|c| [c[0], c[1], c[2]]).collect(), ..Default::default() };
    if let Some(uv) = dm.named_attribute(GeometryAttributeType::TexCoord).and_then(|a| read(a, 2)) {
        m.uvs = uv.chunks_exact(2).map(|c| [c[0], c[1]]).collect();
    }
    // (Roblox keeps the normals as the first float triple after the positions, a generic attribute.)
    let generic = (0..dm.num_attributes()).map(|i| dm.attribute(i)).find(|a| a.attribute_type() == GeometryAttributeType::Generic && a.data_type() == DataType::Float32 && a.num_components() == 3);
    if let Some(normals) = generic.and_then(|a| read(a, 3)) {
        m.normals = normals.chunks_exact(3).map(|c| [c[0], c[1], c[2]]).collect();
    }
    m.faces = dm.faces().iter().map(|f| [f[0].0, f[1].0, f[2].0]).collect();
    Some(m)
}

// ───────── Shapes of plain parts ─────────

/// A plain part's shape at size 1 (centred, -0.5..0.5 each way): a block, ball, cylinder (along X) or wedge.
fn primitive(shape: u8) -> Mesh {
    let mut m = Mesh::default();
    let quad = |m: &mut Mesh, c: [V3; 4]| {
        let base = m.points.len() as u32;
        m.points.extend(c);
        m.faces.push([base, base + 1, base + 2]);
        m.faces.push([base, base + 2, base + 3]);
    };
    let h = 0.5;
    match shape {
        0 | 2 => {
            let (rings, around) = (12usize, 24usize);
            if shape == 0 {
                for r in 0..=rings {
                    let a = std::f32::consts::PI * r as f32 / rings as f32;
                    for s in 0..=around {
                        let b = std::f32::consts::TAU * s as f32 / around as f32;
                        let p = [a.sin() * b.cos() * h, a.cos() * h, a.sin() * b.sin() * h];
                        m.points.push(p);
                    }
                }
                for r in 0..rings {
                    for s in 0..around {
                        let i = (r * (around + 1) + s) as u32;
                        let j = i + around as u32 + 1;
                        m.faces.push([i, j, i + 1]);
                        m.faces.push([i + 1, j, j + 1]);
                    }
                }
            } else {
                for s in 0..=around {
                    let b = std::f32::consts::TAU * s as f32 / around as f32;
                    m.points.push([-h, b.cos() * h, b.sin() * h]);
                    m.points.push([h, b.cos() * h, b.sin() * h]);
                }
                for s in 0..around as u32 {
                    let i = s * 2;
                    m.faces.push([i, i + 2, i + 1]);
                    m.faces.push([i + 1, i + 2, i + 3]);
                }
                let (left, right) = (m.points.len() as u32, m.points.len() as u32 + 1);
                m.points.push([-h, 0., 0.]);
                m.points.push([h, 0., 0.]);
                for s in 0..around as u32 {
                    m.faces.push([left, s * 2 + 2, s * 2]);
                    m.faces.push([right, s * 2 + 1, s * 2 + 3]);
                }
            }
        }
        3 | 4 => {
            // (High at the back, +Z; the slope comes down to the front's bottom edge.)
            quad(&mut m, [[-h, -h, -h], [h, -h, -h], [h, -h, h], [-h, -h, h]]);
            quad(&mut m, [[-h, -h, h], [h, -h, h], [h, h, h], [-h, h, h]]);
            quad(&mut m, [[-h, -h, -h], [-h, h, h], [h, h, h], [h, -h, -h]]);
            let base = m.points.len() as u32;
            m.points.extend([[-h, -h, -h], [-h, -h, h], [-h, h, h], [h, -h, -h], [h, -h, h], [h, h, h]]);
            m.faces.push([base, base + 1, base + 2]);
            m.faces.push([base + 3, base + 5, base + 4]);
        }
        _ => {
            for axis in 0..3 {
                for sign in [-1f32, 1.] {
                    let (u, v) = ((axis + 1) % 3, (axis + 2) % 3);
                    let corner = |a: f32, b: f32| {
                        let mut p = [0f32; 3];
                        p[axis] = sign * h;
                        p[u] = a * h;
                        p[v] = b * h;
                        p
                    };
                    let mut c = [corner(-1., -1.), corner(1., -1.), corner(1., 1.), corner(-1., 1.)];
                    if sign < 0. {
                        c.reverse();
                    }
                    quad(&mut m, c);
                }
            }
        }
    }
    m
}

// ───────── Drawing ─────────

fn sub(a: V3, b: V3) -> V3 {
    [a[0] - b[0], a[1] - b[1], a[2] - b[2]]
}
fn dot(a: V3, b: V3) -> f32 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}
fn cross(a: V3, b: V3) -> V3 {
    [a[1] * b[2] - a[2] * b[1], a[2] * b[0] - a[0] * b[2], a[0] * b[1] - a[1] * b[0]]
}
fn norm(a: V3) -> V3 {
    let l = dot(a, a).sqrt();
    if l > 1e-9 { [a[0] / l, a[1] / l, a[2] / l] } else { [0., 1., 0.] }
}

/// A part's face as Roblox numbers them (NormalId), its outward axis, and the way up a picture on it stands.
fn face_axes(face: u32) -> (V3, V3) {
    match face {
        0 => ([1., 0., 0.], [0., 1., 0.]),
        1 => ([0., 1., 0.], [0., 0., -1.]),
        2 => ([0., 0., 1.], [0., 1., 0.]),
        3 => ([-1., 0., 0.], [0., 1., 0.]),
        4 => ([0., -1., 0.], [0., 0., 1.]),
        _ => ([0., 0., -1.], [0., 1., 0.]),
    }
}

struct Corner {
    world: V3,
    normal: V3,
    uv: [f32; 2],
    /// Where in the part it is, -0.5..0.5 each way of the part's size: where a decal falls.
    local: V3,
}

struct Tri {
    c: [Corner; 3],
    part: usize,
    /// The triangle's own facing in the part (for which face's decals land on it).
    facing: V3,
}

struct Look {
    color: V3,
    alpha: f32,
    texture: Option<Texture>,
    decals: Vec<(u32, f32, V3, Texture)>,
    has_uv: bool,
}

#[derive(Default)]
struct Scene {
    tris: Vec<Tri>,
    looks: Vec<Look>,
}

impl Scene {
    fn add(&mut self, part: &Part, mesh: &Mesh, texture: Option<Texture>, decals: Vec<(&Decal, Texture)>) {
        let index = self.looks.len();
        self.looks.push(Look {
            color: part.color,
            alpha: part.alpha.clamp(0., 1.),
            texture,
            decals: decals.into_iter().map(|(d, t)| (d.face, d.alpha.clamp(0., 1.), d.tint, t)).collect(),
            has_uv: mesh.uvs.len() == mesh.points.len(),
        });
        // Mesh space to the part's: a MeshPart's mesh fills its size; a SpecialMesh's is scaled and moved by its own.
        let (mut lo, mut hi) = ([f32::MAX; 3], [f32::MIN; 3]);
        for p in &mesh.points {
            for k in 0..3 {
                lo[k] = lo[k].min(p[k]);
                hi[k] = hi[k].max(p[k]);
            }
        }
        let fitted = part.mesh.is_some() && !part.file;
        let mut scale = [1f32; 3];
        let mut centre = [0f32; 3];
        for k in 0..3 {
            if fitted {
                let extent = hi[k] - lo[k];
                centre[k] = (hi[k] + lo[k]) / 2.;
                scale[k] = if extent > 1e-6 { part.size[k] / extent } else { 0. };
            } else if part.mesh.is_some() {
                scale[k] = part.scale[k];
            } else {
                scale[k] = part.size[k];
            }
        }
        let rot = |v: V3| -> V3 {
            let r = &part.cf;
            [r[0] * v[0] + r[1] * v[1] + r[2] * v[2], r[3] * v[0] + r[4] * v[1] + r[5] * v[2], r[6] * v[0] + r[7] * v[1] + r[8] * v[2]]
        };
        let pos = [part.cf[9], part.cf[10], part.cf[11]];
        let half = |k: usize| part.size[k].abs().max(1e-4);
        let to_part = |p: V3| -> V3 {
            let mut l = [0f32; 3];
            for k in 0..3 {
                l[k] = (p[k] - centre[k]) * scale[k] + if part.file { part.offset[k] } else { 0. };
            }
            l
        };
        for f in &mesh.faces {
            let ps: [V3; 3] = [to_part(mesh.points[f[0] as usize]), to_part(mesh.points[f[1] as usize]), to_part(mesh.points[f[2] as usize])];
            let facing = norm(cross(sub(ps[1], ps[0]), sub(ps[2], ps[0])));
            let corner = |k: usize| {
                let i = f[k] as usize;
                let n = mesh.normals.get(i).map(|n| norm([n[0] / scale[0].abs().max(1e-6), n[1] / scale[1].abs().max(1e-6), n[2] / scale[2].abs().max(1e-6)])).unwrap_or(facing);
                let l = ps[k];
                Corner {
                    world: { let w = rot(l); [w[0] + pos[0], w[1] + pos[1], w[2] + pos[2]] },
                    normal: norm(rot(n)),
                    uv: mesh.uvs.get(i).copied().unwrap_or([0., 0.]),
                    local: [l[0] / half(0), l[1] / half(1), l[2] / half(2)],
                }
            };
            self.tris.push(Tri { c: [corner(0), corner(1), corner(2)], part: index, facing });
        }
    }

    /// Draws the scene as `camera` (rotation rows, then position) looks at it, or from the front and a little above
    /// when there is none, framed to fill the picture. A PNG, its background clear.
    fn render(&self, camera: Option<[f32; 12]>) -> Option<Vec<u8>> {
        let (lo, hi) = self.tris.iter().flat_map(|t| t.c.iter()).fold(([f32::MAX; 3], [f32::MIN; 3]), |(mut lo, mut hi), c| {
            for k in 0..3 {
                lo[k] = lo[k].min(c.world[k]);
                hi[k] = hi[k].max(c.world[k]);
            }
            (lo, hi)
        });
        if lo[0] > hi[0] {
            return None;
        }
        let centre = [(lo[0] + hi[0]) / 2., (lo[1] + hi[1]) / 2., (lo[2] + hi[2]) / 2.];
        let radius = (dot(sub(hi, lo), sub(hi, lo))).sqrt() / 2.;
        // The camera's axes: right, up, and back (it looks along -back).
        let (eye, right, up, back) = match camera {
            Some(c) => ([c[9], c[10], c[11]], norm([c[0], c[3], c[6]]), norm([c[1], c[4], c[7]]), norm([c[2], c[5], c[8]])),
            None => {
                let back = norm([-0.25, 0.35, -1.]);
                let right = norm(cross([0., 1., 0.], back));
                let up = cross(back, right);
                let eye = [centre[0] + back[0] * radius * 3., centre[1] + back[1] * radius * 3., centre[2] + back[2] * radius * 3.];
                (eye, right, up, back)
            }
        };
        let view = |p: V3| -> V3 {
            let d = sub(p, eye);
            [dot(d, right), dot(d, up), -dot(d, back)]
        };
        // (Perspective as the game's camera has it; a camera inside the model, or behind it, looks flat instead.)
        let near = self.tris.iter().flat_map(|t| t.c.iter()).map(|c| view(c.world)[2]).fold(f32::MAX, f32::min);
        let flat = near <= radius * 0.05;
        let project = |p: V3| -> V3 {
            let v = view(p);
            if flat { [v[0], v[1], -v[2]] } else { [v[0] / v[2], v[1] / v[2], 1. / v[2]] }
        };
        let (mut x0, mut y0, mut x1, mut y1) = (f32::MAX, f32::MAX, f32::MIN, f32::MIN);
        for t in &self.tris {
            if self.looks[t.part].alpha >= 0.99 && self.looks[t.part].decals.is_empty() {
                continue;
            }
            for c in &t.c {
                let p = project(c.world);
                x0 = x0.min(p[0]);
                x1 = x1.max(p[0]);
                y0 = y0.min(p[1]);
                y1 = y1.max(p[1]);
            }
        }
        if x0 > x1 {
            return None;
        }
        let n = SIDE * FINE;
        let span = (x1 - x0).max(y1 - y0).max(1e-6);
        let k = n as f32 * 0.88 / span;
        let (cx, cy) = ((x0 + x1) / 2., (y0 + y1) / 2.);
        let to_screen = |p: V3| -> V3 { [(p[0] - cx) * k + n as f32 / 2., (cy - p[1]) * k + n as f32 / 2., p[2]] };
        let light = norm([right[0] * -0.35 + up[0] * 0.75 + back[0] * 0.55, right[1] * -0.35 + up[1] * 0.75 + back[1] * 0.55, right[2] * -0.35 + up[2] * 0.75 + back[2] * 0.55]);
        let mut color = vec![[0f32; 4]; n * n];
        let mut depth = vec![f32::MIN; n * n];
        // Opaque parts first, writing depth; see-through ones after, blended over them.
        for pass in [false, true] {
            for t in &self.tris {
                let look = &self.looks[t.part];
                if (look.alpha > 0.01) != pass {
                    continue;
                }
                let s = [to_screen(project(t.c[0].world)), to_screen(project(t.c[1].world)), to_screen(project(t.c[2].world))];
                let area = (s[1][0] - s[0][0]) * (s[2][1] - s[0][1]) - (s[2][0] - s[0][0]) * (s[1][1] - s[0][1]);
                if area.abs() < 1e-8 {
                    continue;
                }
                let minx = s.iter().map(|p| p[0]).fold(f32::MAX, f32::min).floor().max(0.) as usize;
                let maxx = (s.iter().map(|p| p[0]).fold(f32::MIN, f32::max).ceil() as isize).min(n as isize - 1);
                let miny = s.iter().map(|p| p[1]).fold(f32::MAX, f32::min).floor().max(0.) as usize;
                let maxy = (s.iter().map(|p| p[1]).fold(f32::MIN, f32::max).ceil() as isize).min(n as isize - 1);
                if maxx < 0 || maxy < 0 {
                    continue;
                }
                // Decals whose face this triangle turns toward.
                let decals: Vec<&(u32, f32, V3, Texture)> = look.decals.iter().filter(|d| dot(t.facing, face_axes(d.0).0) > 0.35).collect();
                for y in miny..=maxy as usize {
                    for x in minx..=maxx as usize {
                        let (px, py) = (x as f32 + 0.5, y as f32 + 0.5);
                        let w0 = ((s[1][0] - px) * (s[2][1] - py) - (s[2][0] - px) * (s[1][1] - py)) / area;
                        let w1 = ((s[2][0] - px) * (s[0][1] - py) - (s[0][0] - px) * (s[2][1] - py)) / area;
                        let w2 = 1. - w0 - w1;
                        if w0 < 0. || w1 < 0. || w2 < 0. {
                            continue;
                        }
                        let z = w0 * s[0][2] + w1 * s[1][2] + w2 * s[2][2];
                        let at = y * n + x;
                        if z <= depth[at] {
                            continue;
                        }
                        let mix3 = |f: &dyn Fn(&Corner) -> V3| -> V3 {
                            let (a, b, c) = (f(&t.c[0]), f(&t.c[1]), f(&t.c[2]));
                            [w0 * a[0] + w1 * b[0] + w2 * c[0], w0 * a[1] + w1 * b[1] + w2 * c[1], w0 * a[2] + w1 * b[2] + w2 * c[2]]
                        };
                        let mut base = look.color;
                        let mut alpha = 1. - look.alpha;
                        if let (Some(tex), true) = (&look.texture, look.has_uv) {
                            let uv = mix3(&|c| [c.uv[0], c.uv[1], 0.]);
                            let p = tex.at(uv[0], uv[1]);
                            base = [base[0] * (1. - p[3]) + p[0] * p[3], base[1] * (1. - p[3]) + p[1] * p[3], base[2] * (1. - p[3]) + p[2] * p[3]];
                        }
                        if !decals.is_empty() {
                            let l = mix3(&|c| c.local);
                            for (face, see, tint, tex) in &decals {
                                let (axis, upv) = face_axes(*face);
                                let side = cross(upv, axis);
                                let u = 0.5 + dot(l, side);
                                let v = 0.5 - dot(l, upv);
                                if !(0. ..=1.).contains(&u) || !(0. ..=1.).contains(&v) {
                                    continue;
                                }
                                let p = tex.at(u.min(0.9999), v.min(0.9999));
                                let a = p[3] * (1. - see);
                                let c = [p[0] * tint[0], p[1] * tint[1], p[2] * tint[2]];
                                // (On a part that can't be seen, only the decal shows.)
                                if alpha < 0.01 {
                                    base = c;
                                    alpha = a;
                                } else {
                                    base = [base[0] * (1. - a) + c[0] * a, base[1] * (1. - a) + c[1] * a, base[2] * (1. - a) + c[2] * a];
                                    alpha = alpha + a * (1. - alpha);
                                }
                            }
                        }
                        if alpha < 0.01 {
                            continue;
                        }
                        let normal = norm(mix3(&|c| c.normal));
                        // (Lit from above the camera's shoulder; the far side a little, never black.)
                        let d = dot(normal, light);
                        let lit = 0.58 + 0.5 * if d >= 0. { d } else { -d * 0.35 };
                        let rgb = [(base[0] * lit).min(1.), (base[1] * lit).min(1.), (base[2] * lit).min(1.)];
                        if pass || alpha < 0.99 {
                            let under = color[at];
                            let out_a = alpha + under[3] * (1. - alpha);
                            let mixed = |k: usize| if out_a > 0. { (rgb[k] * alpha + under[k] * under[3] * (1. - alpha)) / out_a } else { 0. };
                            color[at] = [mixed(0), mixed(1), mixed(2), out_a];
                        } else {
                            color[at] = [rgb[0], rgb[1], rgb[2], 1.];
                            depth[at] = z;
                        }
                    }
                }
            }
        }
        // The fine drawing averaged down to the picture's size.
        let mut out = vec![0u8; SIDE * SIDE * 4];
        let mut any = false;
        for y in 0..SIDE {
            for x in 0..SIDE {
                let mut sum = [0f32; 4];
                for dy in 0..FINE {
                    for dx in 0..FINE {
                        let c = color[(y * FINE + dy) * n + x * FINE + dx];
                        for k in 0..3 {
                            sum[k] += c[k] * c[3];
                        }
                        sum[3] += c[3];
                    }
                }
                let a = sum[3] / (FINE * FINE) as f32;
                let i = (y * SIDE + x) * 4;
                if sum[3] > 0. {
                    for k in 0..3 {
                        out[i + k] = (sum[k] / sum[3] * 255.).round().clamp(0., 255.) as u8;
                    }
                }
                out[i + 3] = (a * 255.).round().clamp(0., 255.) as u8;
                any |= out[i + 3] > 0;
            }
        }
        if !any {
            return None;
        }
        let mut png = Vec::new();
        image::RgbaImage::from_raw(SIDE as u32, SIDE as u32, out)?.write_to(&mut std::io::Cursor::new(&mut png), image::ImageFormat::Png).ok()?;
        Some(png)
    }
}

/// Draws a model description with meshes given by id (for checks: no network).
pub fn draw_with(model: &Value, meshes: &BTreeMap<i64, Vec<u8>>) -> Option<Vec<u8>> {
    let mut scene = Scene::default();
    for part in parts_of(model) {
        let mesh = match part.mesh {
            Some(id) => read_mesh(meshes.get(&id)?)?,
            None => primitive(part.shape),
        };
        scene.add(&part, &mesh, None, Vec::new());
    }
    let camera = floats::<12>(model.get("cam"));
    scene.render(camera)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_plain_block_draws() {
        let model = serde_json::json!({ "parts": [{ "cf": [1,0,0, 0,1,0, 0,0,1, 0,0,0], "size": [2,2,2], "color": [255,0,0], "alpha": 0, "shape": 1 }] });
        let png = draw_with(&model, &BTreeMap::new()).unwrap();
        let img = image::load_from_memory(&png).unwrap().to_rgba8();
        let middle = img.get_pixel(SIDE as u32 / 2, SIDE as u32 / 2);
        assert!(middle[3] == 255 && middle[0] > 100 && middle[1] < 40, "{middle:?}");
        assert_eq!(img.get_pixel(0, 0)[3], 0);
    }

    #[test]
    fn a_text_mesh_reads() {
        let text = "version 1.01\n1\n[0,0,0][0,0,1][0,0,0][1,0,0][0,0,1][1,0,0][0,1,0][0,0,1][0,1,0]";
        let m = read_mesh(text.as_bytes()).unwrap();
        assert_eq!((m.points.len(), m.faces.len()), (3, 1));
        assert_eq!(m.points[1], [1., 0., 0.]);
    }

    /// `BK_MODELS=<models.json from the reader's model probe> BK_MESHES=<folder of Roblox's cached meshes>
    /// BK_DRAWN=<folder> cargo test -p bk-base --lib cached_models_draw -- --ignored`: the models drawn with the
    /// meshes found in Roblox's own cache (each part's mesh is the cached one whose bounds have the part's proportions).
    #[test]
    #[ignore]
    fn cached_models_draw() {
        let models: Vec<Value> = serde_json::from_str(&std::fs::read_to_string(std::env::var("BK_MODELS").unwrap()).unwrap()).unwrap();
        let mut cached: Vec<(V3, Vec<u8>)> = Vec::new();
        for e in std::fs::read_dir(std::env::var("BK_MESHES").unwrap()).unwrap().flatten() {
            let b = std::fs::read(e.path()).unwrap();
            if let Some(m) = read_mesh(&b) {
                let (mut lo, mut hi) = ([f32::MAX; 3], [f32::MIN; 3]);
                for p in &m.points {
                    for k in 0..3 {
                        lo[k] = lo[k].min(p[k]);
                        hi[k] = hi[k].max(p[k]);
                    }
                }
                cached.push(([hi[0] - lo[0], hi[1] - lo[1], hi[2] - lo[2]], b));
            }
        }
        let out = std::env::var("BK_DRAWN").unwrap();
        let mut seen = HashSet::new();
        for m in &models {
            let key = m["key"].as_i64().unwrap();
            if !seen.insert(key) {
                continue;
            }
            let mut meshes = BTreeMap::new();
            let (mut found, mut wanted) = (0, 0);
            for p in m["model"]["parts"].as_array().unwrap() {
                let (Some(id), Some(size)) = (p["mesh"].as_i64(), floats::<3>(p.get("size"))) else { continue };
                wanted += 1;
                let ratio = |s: V3| [s[0] / s[1].max(1e-6), s[2] / s[1].max(1e-6)];
                let want = ratio(size);
                let best = cached.iter().filter(|(b, _)| b[1] > 1e-4).map(|(b, bytes)| {
                    let r = ratio(*b);
                    ((r[0] / want[0] - 1.).abs() + (r[1] / want[1] - 1.).abs(), bytes)
                }).min_by(|a, b| a.0.total_cmp(&b.0));
                if let Some((miss, bytes)) = best.filter(|(miss, _)| *miss < 0.004) {
                    let _ = miss;
                    meshes.insert(id, bytes.clone());
                    found += 1;
                }
            }
            let mut model = m["model"].clone();
            // (Parts whose mesh isn't cached are left out of the check.)
            if let Some(parts) = model["parts"].as_array_mut() {
                parts.retain(|p| p["mesh"].as_i64().is_none_or(|id| meshes.contains_key(&id)));
            }
            let drawn = draw_with(&model, &meshes);
            println!("{} {key}: meshes {found}/{wanted}, drawn {}", m["name"], drawn.is_some());
            if let Some(png) = drawn {
                std::fs::write(format!("{out}/{}.png", key.unsigned_abs()), png).unwrap();
            }
        }
    }

    /// `BK_MESHES=<folder of saved v7 meshes> cargo test -p bk-base --lib model_picture -- --ignored`: every one reads.
    #[test]
    #[ignore]
    fn saved_meshes_read() {
        let dir = std::env::var("BK_MESHES").unwrap();
        let (mut ok, mut bad) = (0, 0);
        for e in std::fs::read_dir(dir).unwrap().flatten() {
            match read_mesh(&std::fs::read(e.path()).unwrap()) {
                Some(_) => ok += 1,
                None => bad += 1,
            }
        }
        println!("read {ok}, not {bad}");
        assert_eq!(bad, 0);
    }
}
