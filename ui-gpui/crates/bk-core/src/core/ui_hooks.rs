// The few places where the core calls something that draws (the interface, bloxkeep-ui): each is a function the
// interface sets once as Bloxkeep starts (main), called where the direct call was, with the same arguments and the
// same result. The core's own functions the plain crate (bk-base) calls (error.log, the online count's id) are set
// the same way, from here.
use std::sync::OnceLock;

use super::tests::Checks;
use crate::game_stats::{Account, Kind};

pub struct Hooks {
    /// wallpaper_engine::stop_live.
    pub stop_wallpaper_live: fn(),
    /// pages::farm::as_kind, signed and total_now.
    pub as_kind: fn(f64, Kind, f64) -> String,
    pub signed: fn(f64) -> String,
    pub total_now: fn(&[(i64, &Account)], &str, Kind) -> Option<f64>,
    /// pages::tabs::can_open_account and pages::games::rule_of.
    pub can_open_account: fn(&bk_base::state::AccountDto) -> bool,
    pub rule_of: fn(&str) -> &'static str,
    /// The blocks of tests/roblox_words.rs that read the interface's themes and pages (src/core_checks.rs).
    pub theme_page_checks: fn(&mut Checks),
    pub theme_solid_checks: fn(&mut Checks),
    pub theme_code_checks: fn(&mut Checks),
    /// link::check_pending: the interface's calls still waiting for the core, said by the window watcher.
    pub check_pending: fn(),
}

static HOOKS: OnceLock<Hooks> = OnceLock::new();

/// Set by the interface as Bloxkeep starts; also gives the plain crate the core's error.log and online id.
pub fn set(hooks: Hooks) {
    let _ = HOOKS.set(hooks);
    bk_base::hooks::set_from_core(super::log::note, super::log::note_file, super::app::online::online_id_for_this_pc);
    bk_base::hooks::set_log(super::log::from_base);
    bk_base::hooks::set_translate(super::l::t);
    bk_base::hooks::set_count_online(|| super::prefs::lock().count_online);
}

fn hooks() -> &'static Hooks {
    HOOKS.get().expect("the interface sets core::ui_hooks as Bloxkeep starts")
}

/// Nothing until the interface has set its hooks (the core's own checks run without it).
pub fn check_pending() {
    if let Some(h) = HOOKS.get() {
        (h.check_pending)()
    }
}

pub fn stop_wallpaper_live() {
    (hooks().stop_wallpaper_live)()
}

pub fn as_kind(v: f64, kind: Kind, max: f64) -> String {
    (hooks().as_kind)(v, kind, max)
}

pub fn signed(v: f64) -> String {
    (hooks().signed)(v)
}

pub fn total_now(rows: &[(i64, &Account)], name: &str, kind: Kind) -> Option<f64> {
    (hooks().total_now)(rows, name, kind)
}

pub fn can_open_account(a: &bk_base::state::AccountDto) -> bool {
    (hooks().can_open_account)(a)
}

pub fn rule_of(key: &str) -> &'static str {
    (hooks().rule_of)(key)
}

pub fn theme_page_checks(c: &mut Checks) {
    (hooks().theme_page_checks)(c)
}

pub fn theme_solid_checks(c: &mut Checks) {
    (hooks().theme_solid_checks)(c)
}

pub fn theme_code_checks(c: &mut Checks) {
    (hooks().theme_code_checks)(c)
}
