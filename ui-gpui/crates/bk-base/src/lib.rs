// bk-base: the plain parts of Bloxkeep (no window, no GPUI) that both the core (bk-core) and the interface
// (bloxkeep-ui) use: threads, the web door, the Roblox calls, words and times.
#![recursion_limit = "512"]
// A build without the core (the shot harness, a UI-only check) leaves the parts only the core calls unused by design:
// their warnings would hide the real ones, so only the core build (what ships) warns about unused code.
#![cfg_attr(not(feature = "core"), allow(dead_code, unused_variables, unused_imports))]

pub mod base;
pub mod clean_ram;
pub mod cmd;
pub mod countries;
pub mod data_folder;
pub mod durable_file;
pub mod events;
pub mod game_stats;
pub mod history;
pub mod hooks;
pub mod i18n;
pub mod images;
pub mod lang;
pub mod macro_doc;
pub mod mesh;
pub mod model_picture;
pub mod modstore;
pub mod net;
pub mod packs;
pub mod page_msg;
pub mod reply;
pub mod rbxm;
pub mod recap_shape;
pub mod replay;
pub mod roblox;
pub mod roblox_web;
pub mod roblox_codes;
pub mod state;
pub mod target;
pub mod theme_table;
pub mod threads;
pub mod time;
pub mod val;
