// The plain part of images.rs (the folders pictures are kept in): the core and the web calls read it too. The pictures
// themselves (decoding, drawing) stay in the interface's own images.rs.
use std::{path::PathBuf, sync::LazyLock};

/// Where pictures from the web are kept on this PC: Bloxkeep's cache folder (BLOXKEEP_KEPT or BLOXKEEP_DATA: a hidden
/// shot's or a check's own).
pub static DISK: LazyLock<PathBuf> = LazyLock::new(|| {
    crate::data_folder::kept_or_data().join("cache").join("pictures")
});

/// Another folder of that cache (`videos`: the games' clips).
pub fn kept_dir(sub: &str) -> PathBuf {
    DISK.parent().map(|p| p.join(sub)).unwrap_or_else(|| DISK.join(sub))
}


static USER: std::sync::OnceLock<Option<std::path::PathBuf>> = std::sync::OnceLock::new();

/// The app's folder of pictures the user chose (--pictures).
pub fn keep_user(dir: Option<std::path::PathBuf>) {
    let _ = USER.set(dir);
}

/// One of those pictures as the app names it in its state ("user/<file>"), when the file is there.
pub fn user(name: &str) -> Option<std::path::PathBuf> {
    let dir = USER.get()?.as_ref()?;
    let file = name.strip_prefix("user/").unwrap_or(name);
    if file.is_empty() || file.contains(['/', '\\']) || file.contains("..") {
        return None;
    }
    let path = dir.join(file);
    path.is_file().then_some(path)
}
