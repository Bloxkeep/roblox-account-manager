//! Logos of internet providers and other networks, by network number (AS): each network's own site icon, else its
//! logo on Wikidata, else Google's copy of its site icon, gathered once and packed small (webp). Networks of one
//! company share its logo. None for a network without one: the page draws a globe.
//!
//! The pack (packs/isp_logos.bin): "ISPL", networks u32, files u32; per network (number u32, file u32) in number
//! order; per file (offset u32, length u32); then the files. Only its index is in the program; the pack is on the web
//! (fetched.rs), and the one logo a page shows is fetched from it (that part of it) and kept. Until then, and while a
//! failed fetch waits to be tried again, the page draws the globe.

use gpui_kit::{App, RenderImage};
use std::{cell::RefCell, collections::HashMap, sync::Arc};

include!(concat!(env!("OUT_DIR"), "/isp_pack.rs"));
static INDEX: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/isp_index.bin"));

enum Made {
    Asked(crate::images::Askers),
    Got(Option<Arc<RenderImage>>),
}

thread_local! {
    static MADE: RefCell<HashMap<(u32, u32), Made>> = RefCell::new(HashMap::new());
    static TRIES: RefCell<HashMap<u32, crate::fetched::Tries>> = RefCell::new(HashMap::new());
}

fn u32_at(b: &[u8], at: usize) -> Option<u32> {
    Some(u32::from_le_bytes(b.get(at..at + 4)?.try_into().ok()?))
}

/// Network `asn`'s file in the pack: its number, and where it lies in the pack (from, length).
fn file_of(asn: u32) -> Option<(usize, u64, u64)> {
    if INDEX.get(..4)? != b"ISPL" {
        return None;
    }
    let (n, files) = (u32_at(INDEX, 4)? as usize, u32_at(INDEX, 8)? as usize);
    let (index, table) = (12, 12 + n * 8);
    let (mut lo, mut hi) = (0, n);
    while lo < hi {
        let mid = (lo + hi) / 2;
        let at = u32_at(INDEX, index + mid * 8)?;
        if at == asn {
            let file = u32_at(INDEX, index + mid * 8 + 4)? as usize;
            if file >= files {
                return None;
            }
            let (off, len) = (u32_at(INDEX, table + file * 8)? as u64, u32_at(INDEX, table + file * 8 + 4)? as u64);
            return Some((file, (table + files * 8) as u64 + off, len));
        }
        if at < asn { lo = mid + 1 } else { hi = mid }
    }
    None
}

/// Network `asn`'s logo, `side` dots across: kept, else fetched once in the background (the views that asked drawn again when it
/// comes). None while it is fetched, for a network without a logo, and while a failed fetch waits.
pub fn logo(asn: u32, side: u32, cx: &mut App) -> Option<Arc<RenderImage>> {
    if asn == 0 {
        return None;
    }
    if let Some(made) = MADE.with(|m| m.borrow().get(&(asn, side)).map(|m| match m {
        Made::Got(p) => p.clone(),
        Made::Asked(askers) => {
            askers.note();
            None
        }
    })) {
        return made;
    }
    let (file, from, len) = file_of(asn)?;
    if !TRIES.with(|t| t.borrow().get(&asn).is_none_or(|t| t.due())) {
        return None;
    }
    let askers = crate::images::Askers::default();
    askers.note();
    MADE.with(|m| m.borrow_mut().insert((asn, side), Made::Asked(askers.clone())));
    let task = cx.background_executor().spawn(async move {
        let good = |b: &[u8]| b.len() as u64 == len && image::load_from_memory(b).is_ok();
        let b = crate::fetched::bytes("logos", &format!("{}-{file}.webp", &PACK_SHA[..16]), &format!("isp/{PACK_SHA}.bin"), Some((from, from + len - 1)), good)?;
        crate::images::shrink(&b, side, side, 0.).map(Arc::new)
    });
    cx.spawn(async move |cx| {
        let got = task.await;
        let _ = cx.update(|cx| {
            if got.is_some() {
                TRIES.with(|t| t.borrow_mut().remove(&asn));
                MADE.with(|m| m.borrow_mut().insert((asn, side), Made::Got(got)));
            } else {
                TRIES.with(|t| t.borrow_mut().entry(asn).or_default().failed());
                MADE.with(|m| m.borrow_mut().remove(&(asn, side)));
            }
            askers.tell(cx);
        });
    })
    .detach();
    None
}

#[cfg(test)]
mod tests {
    #[test]
    fn the_index_reads() {
        assert_eq!(super::INDEX.get(..4), Some(&b"ISPL"[..]));
        assert!(super::file_of(0xffff_fff0).is_none());
    }

    #[test]
    fn big_providers_have_a_logo_that_decodes() {
        // The pack as it is put on the web, read where the index says.
        let pack = std::fs::read(concat!(env!("CARGO_MANIFEST_DIR"), "/packs/isp_logos.bin")).expect("packs/isp_logos.bin");
        assert_eq!(crate::fetched::sha256(&pack), super::PACK_SHA);
        // Viettel, VNPT, FPT, MobiFone, Jio, Comcast, Deutsche Telekom, Cloudflare, NTT.
        for asn in [7552, 45899, 18403, 131429, 55836, 7922, 3320, 13335, 2914] {
            let (_, from, len) = super::file_of(asn).unwrap_or_else(|| panic!("AS{asn} has no logo"));
            let file = &pack[from as usize..(from + len) as usize];
            assert!(image::load_from_memory(file).is_ok_and(|p| p.width() == 48), "AS{asn}'s logo doesn't decode");
        }
    }
}
