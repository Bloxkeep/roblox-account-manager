
fn main() {
    one_thread_maker();
    one_web_door();
    one_entity_reader();
    no_dead_locks();
    pack_scenes();
    pack_effects();
    pack_isp_index();
    pack_icons();
    // The window's thread gets 8 MB of stack, not Windows' 1 MB: a deep page is laid out by recursion.
    if std::env::var("CARGO_CFG_TARGET_ENV").as_deref() == Ok("msvc") {
        println!("cargo:rustc-link-arg-bins=/STACK:8388608");
    }
    // The logo in the exe: without it Explorer, the desktop shortcut and the taskbar show a blank file.
    println!("cargo:rerun-if-changed=app.rc");
    println!("cargo:rerun-if-changed=../RobloxManager/app.ico");
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("windows") {
        embed_resource::compile("app.rc", embed_resource::NONE).manifest_optional().expect("app.rc (the exe's icon) didn't compile");
    }
}

/// Lines of src (its test suites aside, and `except`) whose code (before any `//`) holds one of `bad`.
fn lines_with(bad: &[&str], except: &str) -> Vec<String> {
    fn walk(dir: &std::path::Path, bad: &[&str], except: &str, found: &mut Vec<String>) {
        let Ok(list) = std::fs::read_dir(dir) else { return };
        for entry in list.flatten() {
            let path = entry.path();
            let shown = path.to_string_lossy().replace('\\', "/");
            if path.is_dir() {
                if !shown.ends_with("src/core/tests") {
                    walk(&path, bad, except, found);
                }
                continue;
            }
            if !shown.ends_with(".rs") || (!except.is_empty() && shown.ends_with(except)) {
                continue;
            }
            let Ok(text) = std::fs::read_to_string(&path) else { continue };
            for (i, line) in text.lines().enumerate() {
                let code = line.split("//").next().unwrap_or("");
                if bad.iter().any(|b| code.contains(b)) {
                    found.push(format!("{shown}:{}: {}", i + 1, line.trim()));
                }
            }
        }
    }
    let mut found = Vec::new();
    // (The program is three crates: this one, and bk-base and bk-core under crates/.)
    walk(std::path::Path::new("src"), bad, except, &mut found);
    walk(std::path::Path::new("crates"), bad, except, &mut found);
    found
}

/// The icons in the exe (src/assets.rs): a sorted list of each one's path under assets/ and its bytes. The first
/// frame an icon is in draws it, on the window's thread: read from the disk there, a busy disk held the whole window.
fn pack_icons() {
    fn walk(dir: &std::path::Path, found: &mut Vec<std::path::PathBuf>) {
        println!("cargo:rerun-if-changed={}", dir.display());
        for path in std::fs::read_dir(dir).expect("assets/icons").flatten().map(|e| e.path()) {
            if path.is_dir() {
                walk(&path, found);
            } else if path.extension().is_some_and(|x| x == "svg") {
                println!("cargo:rerun-if-changed={}", path.display());
                found.push(path);
            }
        }
    }
    let mut files = Vec::new();
    walk(std::path::Path::new("assets/icons"), &mut files);
    let root = std::env::var("CARGO_MANIFEST_DIR").unwrap().replace('\\', "/");
    let mut rows: Vec<(String, String)> = files
        .iter()
        .map(|p| {
            let p = p.to_string_lossy().replace('\\', "/");
            (p.trim_start_matches("assets/").to_string(), format!("{root}/{p}"))
        })
        .collect();
    rows.sort();
    let list: String = rows.iter().map(|(name, file)| format!("({name:?}, include_bytes!({file:?})),\n")).collect();
    let out = std::path::Path::new(&std::env::var("OUT_DIR").unwrap()).join("icons.rs");
    std::fs::write(out, format!("&[\n{list}]")).unwrap();
}

/// Every web call starts from src/net.rs (Windows' proxy and certificates): the build stops on an agent made anywhere
/// else. Two that made their own failed behind an office proxy or an antivirus checking HTTPS while the rest of the app
/// worked (found 2026-11-19).
fn one_web_door() {
    let found = lines_with(&["AgentBuilder::new(", "ureq::get(", "ureq::post(", "ureq::put(", "ureq::delete(", "ureq::request(", "ureq::agent("], "src/net.rs");
    if !found.is_empty() {
        panic!("a web agent made outside src/net.rs (start from crate::net::builder, builder_direct or builder_like_roblox_client):
{}", found.join("
"));
    }
}

/// HTML's character references are read by crate::val::entities only: the build stops on a page reading `&amp;` and
/// its kin with replace() calls of its own. Each such list was short, and none read the numbered ones: Roblox's
/// messages showed "&#224;" where "à" was (found 2026-11-20).
fn one_entity_reader() {
    let found = lines_with(&["replace(\"&amp;\"", "replace(\"&#39;\"", "replace(\"&quot;\"", "replace(\"&lt;\""], "src/val.rs");
    if !found.is_empty() {
        panic!("HTML entities read outside src/val.rs (use crate::val::entities):\n{}", found.join("\n"));
    }
}

/// A lock is taken with crate::threads::Hold (`.hold()`) or `.lock().unwrap_or_else(|e| e.into_inner())`: never in a way
/// that, once some work panicked holding it, makes every later use do nothing or panic too (`.lock().ok()`,
/// `if let Ok(..) = m.lock()`, `.lock().unwrap()`, ...). One picture that panicked a decoder stopped all twelve picture
/// loaders that way (found 2026-11-19).
fn no_dead_locks() {
    let mut found = lines_with(
        &[".lock().ok()", ".lock().unwrap()", ".lock().expect(", ".lock().map(", ".lock().is_ok", ".lock().is_err", ".lock().and_then(", ".lock() else", ".read().ok()", ".write().ok()", ".read().unwrap()", ".write().unwrap()"],
        "src/threads.rs",
    );
    found.extend(lines_with(&["let Ok("], "src/threads.rs").into_iter().filter(|l| l.contains(".lock()") || l.contains(".read()") || l.contains(".write()")));
    if !found.is_empty() {
        panic!("a lock taken so that a panic elsewhere silently stops it (use crate::threads::Hold, `.hold()`):
{}", found.join("
"));
    }
}

/// Threads are made in src/threads.rs only (clippy.toml says the same for whoever runs clippy): the build stops on a
/// std::thread spawn, scope or Builder anywhere else in src (the test suites aside). NVIDIA's driver keeps ~184 bytes
/// for every thread the process ever starts, and threads made per frame, poll or web call grew Bloxkeep past 1 GB
/// (2026-11-19).
fn one_thread_maker() {
    fn walk(dir: &std::path::Path, found: &mut Vec<String>) {
        let Ok(list) = std::fs::read_dir(dir) else { return };
        for entry in list.flatten() {
            let path = entry.path();
            let shown = path.to_string_lossy().replace('\\', "/");
            if path.is_dir() {
                if !shown.ends_with("src/core/tests") {
                    walk(&path, found);
                }
                continue;
            }
            if !shown.ends_with(".rs") || shown.ends_with("src/threads.rs") {
                continue;
            }
            let Ok(text) = std::fs::read_to_string(&path) else { continue };
            for (i, line) in text.lines().enumerate() {
                let code = line.split("//").next().unwrap_or("");
                if ["thread::spawn", "thread::scope", "thread::Builder"].iter().any(|bad| code.contains(bad)) {
                    found.push(format!("{shown}:{}: {}", i + 1, line.trim()));
                }
            }
        }
    }
    println!("cargo:rerun-if-changed=src");
    println!("cargo:rerun-if-changed=crates");
    let mut found = Vec::new();
    walk(std::path::Path::new("src"), &mut found);
    walk(std::path::Path::new("crates"), &mut found);
    if !found.is_empty() {
        panic!("a thread made outside src/threads.rs (use crate::threads: run, call, scope, after or own):\n{}", found.join("\n"));
    }
}

/// The theme pictures (scenes/*.svg and assets/scenes/*.svg) gzipped into OUT_DIR/scenes under their own
/// names, for theme_table.rs and theme.rs to build in: about a ninth of their size, the same pictures (usvg reads a
/// gzipped SVG as it is, by its first two bytes).
fn pack_scenes() {
    use std::io::Write;
    let to = std::path::Path::new(&std::env::var("OUT_DIR").expect("OUT_DIR")).join("scenes");
    std::fs::create_dir_all(&to).expect("OUT_DIR/scenes");
    for dir in ["scenes", "assets/scenes"] {
        println!("cargo:rerun-if-changed={dir}");
        let Ok(list) = std::fs::read_dir(dir) else { continue };
        for entry in list.flatten() {
            let name = entry.file_name().to_string_lossy().into_owned();
            if !(name.starts_with("scene-") && name.ends_with(".svg")) {
                continue;
            }
            println!("cargo:rerun-if-changed={dir}/{name}");
            let svg = std::fs::read(entry.path()).unwrap_or_else(|e| panic!("{dir}/{name}: {e}"));
            let mut gz = flate2::write::GzEncoder::new(Vec::new(), flate2::Compression::best());
            gz.write_all(&svg).expect("gzip");
            std::fs::write(to.join(&name), gz.finish().expect("gzip")).unwrap_or_else(|e| panic!("OUT_DIR/scenes/{name}: {e}"));
        }
    }
}

/// The profile effects (scenes/effects.json, written by scripts/pack-effects.mjs) listed for effect.rs, as
/// OUT_DIR/effects.rs: each one's names, its pack's name, size and hash, and its still picture. The packs themselves
/// aren't built in: the app gets one when it is picked.
fn pack_effects() {
    println!("cargo:rerun-if-changed=scenes/effects.json");
    println!("cargo:rerun-if-changed=scenes/effects");
    let text = std::fs::read_to_string("scenes/effects.json").expect("scenes/effects.json");
    let list: serde_json::Value = serde_json::from_str(&text).expect("scenes/effects.json");
    // (An account's pick keeps the id alone: a painted room with another room's id would take its place.)
    println!("cargo:rerun-if-changed=src/pages/deco.rs");
    let deco = std::fs::read_to_string("src/pages/deco.rs").expect("src/pages/deco.rs");
    let part = |start: &str, end: &str| deco.split(start).nth(1).and_then(|t| t.split(end).next()).unwrap_or_else(|| panic!("deco.rs: {start}")).to_owned();
    let rooms = part("pub const ROOMS", ";\n");
    let mut seen = std::collections::HashSet::new();
    let mut out = String::from("pub const FX: &[Fx] = &[\n");
    for e in list.as_array().expect("a list of effects") {
        let word = |k: &str| e[k].as_str().unwrap_or_else(|| panic!("effects.json: {k} of {e}"));
        let (id, sha256, size) = (word("id"), word("sha256"), e["size"].as_u64().expect("size"));
        assert!(sha256.len() == 64, "effects.json: sha256 of {id}");
        assert!(seen.insert(id.to_owned()), "effects.json: {id} twice");
        let is = |k: &str| e[k].as_bool().unwrap_or(false);
        let (room, theme) = (is("room"), is("theme"));
        assert!(!room || !rooms.contains(&format!("\"{id}\"")), "effects.json: {id} is another room's id (deco.rs ROOMS)");
        let still = std::fs::canonicalize(format!("scenes/effects/{id}.webp")).unwrap_or_else(|_| panic!("scenes/effects/{id}.webp"));
        out += &format!(
            "    Fx {{ id: {id:?}, kind: Kind::{}, en: {:?}, vi: {:?}, pack: Want {{ name: {:?}, size: {size}, sha256: {sha256:?} }}, still: include_bytes!({:?}) }},\n",
            if theme { "Theme" } else if room { "Room" } else { "Effect" },
            word("en"),
            word("vi"),
            format!("{id}-{}.bin", &sha256[..16]),
            still.to_string_lossy().trim_start_matches(r"\\?\"),
        );
    }
    out += "];\n";
    let to = std::path::Path::new(&std::env::var("OUT_DIR").expect("OUT_DIR")).join("effects.rs");
    std::fs::write(to, out).expect("OUT_DIR/effects.rs");
}

/// The network logos' pack (packs/isp_logos.bin, put on img.letanlex.id.vn as isp/<sha256>.bin by dev/r2_packs.mjs):
/// only its index is built in (OUT_DIR/isp_index.bin, the pack's start up to its first file), with the pack's sha256
/// (OUT_DIR/isp_pack.rs); isp_logos.rs asks for one logo's bytes of the pack when it is shown.
fn pack_isp_index() {
    use sha2::Digest;
    let path = "packs/isp_logos.bin";
    println!("cargo:rerun-if-changed={path}");
    let pack = std::fs::read(path).expect("packs/isp_logos.bin");
    let u32_at = |at: usize| u32::from_le_bytes(pack[at..at + 4].try_into().unwrap()) as usize;
    assert_eq!(&pack[..4], b"ISPL", "packs/isp_logos.bin isn't a logo pack");
    let (n, files) = (u32_at(4), u32_at(8));
    let head = 12 + n * 8 + files * 8;
    let out = std::path::PathBuf::from(std::env::var("OUT_DIR").expect("OUT_DIR"));
    std::fs::write(out.join("isp_index.bin"), &pack[..head]).expect("OUT_DIR/isp_index.bin");
    let sha: String = sha2::Sha256::digest(&pack).iter().map(|b| format!("{b:02x}")).collect();
    std::fs::write(out.join("isp_pack.rs"), format!("pub const PACK_SHA: &str = {sha:?};\n")).expect("OUT_DIR/isp_pack.rs");
}
