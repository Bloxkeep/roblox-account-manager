// The theme pictures (ui-gpui/scenes/*.svg and assets/scenes/*.svg) gzipped into OUT_DIR/scenes under their own names, for theme_table.rs to
// build in: about a ninth of their size, the same pictures (usvg reads a gzipped SVG as it is, by its first two bytes).
fn main() {
    use std::io::Write;
    let to = std::path::Path::new(&std::env::var("OUT_DIR").expect("OUT_DIR")).join("scenes");
    std::fs::create_dir_all(&to).expect("OUT_DIR/scenes");
    for dir in ["../../scenes", "../../assets/scenes"] {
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
