// Bloxkeep's own icons from the exe, other pictures from the assets folder beside it, then GPUI Kit's built-in icons.
use std::{borrow::Cow, path::PathBuf};

use gpui_kit::{AssetSource, SharedString};

pub struct FsAssets(pub PathBuf);

/// Every icon under assets/icons, by its path under assets/, sorted (build.rs › pack_icons).
static ICONS: &[(&str, &[u8])] = include!(concat!(env!("OUT_DIR"), "/icons.rs"));

fn icon(path: &str) -> Option<&'static [u8]> {
    ICONS.binary_search_by(|(name, _)| (*name).cmp(path)).ok().map(|i| ICONS[i].1)
}

impl AssetSource for FsAssets {
    fn load(&self, path: &str) -> anyhow::Result<Option<Cow<'static, [u8]>>> {
        // An icon is asked for while a frame is drawn: never from the disk (one that isn't Bloxkeep's is the kit's).
        if path.starts_with("icons/") {
            return match icon(path) {
                Some(b) => Ok(Some(Cow::Borrowed(b))),
                None => gpui_kit::assets::Assets.load(path),
            };
        }
        match std::fs::read(self.0.join(path)) {
            Ok(b) => Ok(Some(Cow::Owned(b))),
            Err(_) => gpui_kit::assets::Assets.load(path),
        }
    }
    fn list(&self, path: &str) -> anyhow::Result<Vec<SharedString>> {
        gpui_kit::assets::Assets.list(path)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn icons_come_from_the_exe() {
        // A folder that isn't there: nothing can come from the disk.
        let a = FsAssets(PathBuf::from("Z:/nowhere"));
        for path in ["icons/activity.svg", "icons/roblox-word.svg", "icons/alert.svg"] {
            let b = a.load(path).unwrap().expect(path);
            assert!(matches!(b, Cow::Borrowed(_)), "{path}");
            assert_eq!(*b, *std::fs::read(format!("{}/assets/{path}", env!("CARGO_MANIFEST_DIR"))).unwrap());
        }
        assert!(ICONS.is_sorted_by(|a, b| a.0 < b.0));
        assert!(ICONS.len() > 300);
    }
}
