// bk-core: the core of Bloxkeep, the C# app moved to Rust (the `core` module: see core/mod.rs). It has no window: the
// interface (bloxkeep-ui) drives it. The plain modules both share live in bk-base and are named here at the root, as
// the app's single crate had them, so the core's `crate::threads`, `crate::net` and the rest read as they always did.
#![recursion_limit = "512"]

pub mod core;

pub use bk_base::{clean_ram, countries, game_stats, history, i18n, images, lang, mesh, modstore, net, rbxm, recap_shape, roblox, roblox_codes, target, theme_table, threads, time, val};

pub mod catalog;
pub mod requests;
pub mod friends_live;
