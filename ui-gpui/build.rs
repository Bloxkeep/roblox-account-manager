
fn main() {
    one_thread_maker();
    one_web_door();
    one_entity_reader();
    no_dead_locks();
    pack_scenes();
    pack_effects();
    pack_isp_index();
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

/// The theme pictures (scenes/*.svg and assets/scenes/*.svg) and the profile's rooms (scenes/room-*.svg) gzipped into OUT_DIR/scenes under their own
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
            if !((name.starts_with("scene-") || name.starts_with("room-")) && name.ends_with(".svg")) {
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

/// The profile effects (scenes/effects/<id>/) for effect.rs, as OUT_DIR/effects.rs: `EFFECTS`, each id with the files
/// built in (effect.json and thumb.png) and its sprite strips' pack. The strips are not built in: each effect's are
/// laid end to end in name order (dev/r2_packs.mjs makes the same pack and puts it on img.letanlex.id.vn as
/// fx/<sha256>.bin), and the program keeps the pack's sha256 and where each strip lies in it. A preview is left out.
fn pack_effects() {
    use sha2::Digest;
    let root = std::path::Path::new("scenes/effects");
    println!("cargo:rerun-if-changed=scenes/effects");
    let mut out = String::from("pub const EFFECTS: &[(&str, &[(&str, &[u8])], &str, &[(&str, u32, u32)])] = &[\n");
    let mut dirs: Vec<_> = std::fs::read_dir(root).map(|l| l.flatten().filter(|e| e.path().is_dir()).collect()).unwrap_or_default();
    dirs.sort_by_key(|e| e.file_name());
    for dir in dirs {
        let id = dir.file_name().to_string_lossy().into_owned();
        println!("cargo:rerun-if-changed=scenes/effects/{id}");
        let mut files: Vec<_> = std::fs::read_dir(dir.path()).expect("effect folder").flatten().collect();
        files.sort_by_key(|e| e.file_name().to_string_lossy().into_owned());
        let (mut built_in, mut strips, mut pack) = (String::new(), String::new(), sha2::Sha256::new());
        let mut at: u64 = 0;
        for file in files {
            let name = file.file_name().to_string_lossy().into_owned();
            if !(name == "effect.json" || name.ends_with(".png")) || name.starts_with("preview") {
                continue;
            }
            println!("cargo:rerun-if-changed=scenes/effects/{id}/{name}");
            if name == "effect.json" || name == "thumb.png" {
                let full = std::fs::canonicalize(file.path()).expect("effect file");
                built_in += &format!("        ({name:?}, include_bytes!({:?})),\n", full.to_string_lossy().trim_start_matches(r"\\?\"));
                continue;
            }
            let bytes = std::fs::read(file.path()).expect("effect strip");
            pack.update(&bytes);
            strips += &format!("({name:?}, {at}, {}), ", bytes.len());
            at += bytes.len() as u64;
        }
        let sha: String = pack.finalize().iter().map(|b| format!("{b:02x}")).collect();
        out += &format!("    ({id:?}, &[\n{built_in}    ], {sha:?}, &[{strips}]),\n");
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
