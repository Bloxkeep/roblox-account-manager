// The parts of core/tests/roblox_words.rs that need the interface's themes and pages: moved here as they were and
// set in core::ui_hooks as Bloxkeep starts, called from the suite where the blocks were.
use crate::core::tests::Checks;

pub fn theme_page_checks(c: &mut Checks) {
        use crate::theme::{GROUND, MUTED, PANEL, RAISED, TEXT, contrast, lightness, over, palette_of};
        let mut unreadable: Vec<String> = Vec::new();
        let mut flat: Vec<String> = Vec::new();
        let mut seen = 0;
        for id in crate::theme::every_id().into_iter().filter(|id| !matches!(*id, "system" | "custom")) {
            seen += 1;
            let p = palette_of(id);
            let solid = |h: gpui_kit::Hsla| gpui_kit::Hsla { a: 1., ..h };
            let page = solid(over(p.get(PANEL), solid(p.get(GROUND))));
            if contrast(p.get(TEXT), page) < 4.5 || contrast(p.get(MUTED), page) < 3. {
                unreadable.push(format!("{id} {:.1}/{:.1}", contrast(p.get(TEXT), page), contrast(p.get(MUTED), page)));
            }
            let step = (lightness(solid(p.get(RAISED))) - lightness(page)).abs();
            if step < 2.9 {
                flat.push(format!("{id} {step:.1}"));
            }
        }
        c.check("every theme's words read on its page", seen > 90 && unreadable.is_empty(), &unreadable);
        c.check("…and its blocks stand apart from the page", flat.is_empty(), &flat);
}

pub fn theme_solid_checks(c: &mut Checks) {
        use crate::theme::{FACE, INK, MUTED, RAISED, TEXT, TEXT_2, contrast, over, palette_of};
        let mut unreadable: Vec<String> = Vec::new();
        for id in crate::theme::every_id().into_iter().filter(|id| !matches!(*id, "system" | "custom")) {
            let p = palette_of(id);
            let solid = |h: gpui_kit::Hsla| gpui_kit::Hsla { a: 1., ..h };
            let card = solid(over(gpui_kit::Hsla { a: 0.05, ..p.tint() }, solid(p.get(RAISED))));
            let (text, text_2, muted, ink) = (contrast(p.get(TEXT), card), contrast(p.get(TEXT_2), card), contrast(p.get(MUTED), card), contrast(p.get(INK), solid(p.get(FACE))));
            if text < 4.5 || text_2 < 4.5 || muted < 3. || ink < 4.5 {
                unreadable.push(format!("{id} {text:.1}/{text_2:.1}/{muted:.1}, ink {ink:.1}"));
            }
        }
        c.check("every theme's words read on a solid block and its cards", unreadable.is_empty(), &unreadable);
}

pub fn theme_code_checks(c: &mut Checks) {
        use crate::pages::settings::theme_code::{code_of, look_of};
        let look = bk_base::state::LookDto { background: "#1B2A3A".into(), accent: "#f59e0b".into(), fade: 60, blur: 12, picture: Some("user/x.png".into()), video: false };
        let code = code_of(&look);
        let back = look_of(&code);
        c.check(
            "a theme's code holds its two colours, fade and blur, and gives them back",
            code == "bloxkeep:1b2a3a-f59e0b-60-12" && back == Some(bk_base::state::LookDto { background: "#1b2a3a".into(), accent: "#f59e0b".into(), fade: 60, blur: 12, picture: None, video: false }),
            (&code, &back),
        );
        let odd = ["", "hello", "bloxkeep:", "bloxkeep:12345-f59e0b", "bloxkeep:zzzzzz-f59e0b-1-1", "other:1b2a3a-f59e0b-60-12"];
        c.check("…words that aren't a code are refused", odd.iter().all(|t| look_of(t).is_none()), odd.iter().filter(|t| look_of(t).is_some()).collect::<Vec<_>>());
        let wild = look_of("bloxkeep:1b2a3a-f59e0b-900-77");
        c.check("…and a fade or blur out of range is brought into it", wild == Some(bk_base::state::LookDto { background: "#1b2a3a".into(), accent: "#f59e0b".into(), fade: 90, blur: 30, picture: None, video: false }), &wild);
}
