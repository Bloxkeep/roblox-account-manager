//! Logos of internet providers and other networks, by network number (AS), bundled with the app: each network's own
//! site icon, else its logo on Wikidata, else Google's copy of its site icon, gathered once and packed small (webp).
//! Networks of one company share its logo. None for a network without one: the page draws a globe.
//!
//! The pack: "ISPL", networks u32, files u32; per network (number u32, file u32) in number order; per file (offset u32,
//! length u32); then the files.

use gpui_kit::RenderImage;
use std::{cell::RefCell, collections::HashMap, sync::Arc};

static PACK: &[u8] = include_bytes!("../assets/isp_logos.bin");

thread_local! {
    static MADE: RefCell<HashMap<(u32, u32), Option<Arc<RenderImage>>>> = RefCell::new(HashMap::new());
}

fn u32_at(b: &[u8], at: usize) -> Option<u32> {
    Some(u32::from_le_bytes(b.get(at..at + 4)?.try_into().ok()?))
}

/// The packed file of network `asn`.
fn file_of(asn: u32) -> Option<&'static [u8]> {
    if PACK.get(..4)? != b"ISPL" {
        return None;
    }
    let (n, files) = (u32_at(PACK, 4)? as usize, u32_at(PACK, 8)? as usize);
    let (index, table) = (12, 12 + n * 8);
    let (mut lo, mut hi) = (0, n);
    while lo < hi {
        let mid = (lo + hi) / 2;
        let at = u32_at(PACK, index + mid * 8)?;
        if at == asn {
            let file = u32_at(PACK, index + mid * 8 + 4)? as usize;
            if file >= files {
                return None;
            }
            let (off, len) = (u32_at(PACK, table + file * 8)? as usize, u32_at(PACK, table + file * 8 + 4)? as usize);
            let start = table + files * 8 + off;
            return PACK.get(start..start + len);
        }
        if at < asn { lo = mid + 1 } else { hi = mid }
    }
    None
}

/// Network `asn`'s logo, `side` dots across, made once and kept.
pub fn logo(asn: u32, side: u32) -> Option<Arc<RenderImage>> {
    if asn == 0 {
        return None;
    }
    if let Some(made) = MADE.with(|m| m.borrow().get(&(asn, side)).cloned()) {
        return made;
    }
    let made = file_of(asn).and_then(|b| crate::images::shrink(b, side, side, 0.)).map(Arc::new);
    MADE.with(|m| m.borrow_mut().insert((asn, side), made.clone()));
    made
}

#[cfg(test)]
mod tests {
    #[test]
    fn the_pack_reads() {
        assert_eq!(super::PACK.get(..4), Some(&b"ISPL"[..]));
        assert!(super::file_of(0xffff_fff0).is_none());
    }

    #[test]
    fn big_providers_have_a_logo_that_decodes() {
        // Viettel, VNPT, FPT, MobiFone, Jio, Comcast, Deutsche Telekom, Cloudflare, NTT.
        for asn in [7552, 45899, 18403, 131429, 55836, 7922, 3320, 13335, 2914] {
            let file = super::file_of(asn).unwrap_or_else(|| panic!("AS{asn} has no logo"));
            assert!(image::load_from_memory(file).is_ok_and(|p| p.width() == 48), "AS{asn}'s logo doesn't decode");
        }
    }
}
