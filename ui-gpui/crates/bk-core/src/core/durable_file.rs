//! bk-base's durable_file, with this crate's own error.
use std::path::Path;

use super::base::Res;

/// Writes a temp file beside it, has it flushed to the disk, then puts it in place of the old one.
pub fn write(path: impl AsRef<Path>, bytes: &[u8]) -> Res<()> {
    Ok(bk_base::durable_file::write(path, bytes)?)
}

/// The same for text, as UTF-8 without a byte order mark (as File.WriteAllText writes it).
pub fn write_text(path: impl AsRef<Path>, text: &str) -> Res<()> {
    write(path, text.as_bytes())
}
