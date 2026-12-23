//! The interface's own small choices kept between runs (the web page kept them in localStorage: rm.statsTab,
//! rm.statsDays…): a little JSON file in this PC's Bloxkeep folder, never in the vault. A file that can't be read or
//! written just means the defaults.

use crate::threads::Hold;
use std::path::PathBuf;
use std::sync::{LazyLock, Mutex};

use serde_json::{Map, Value};

static FILE: LazyLock<PathBuf> = LazyLock::new(|| bk_base::data_folder::kept_or_data().join("ui-prefs.json"));

static ALL: LazyLock<Mutex<Map<String, Value>>> =
    LazyLock::new(|| Mutex::new(crate::net::saved("Interface choices", &FILE).unwrap_or_else(|| {
        // (There but unreadable: put aside, as the next choice would write over it.)
        if FILE.is_file() {
            let _ = std::fs::rename(&*FILE, FILE.with_extension("damaged.json"));
        }
        Map::new()
    })));

pub fn get(key: &str) -> Option<Value> {
    ALL.hold().get(key).cloned()
}

/// Every value kept under a key that starts with `with`.
pub fn starting(with: &str) -> Vec<Value> {
    ALL.hold().iter().filter(|(k, _)| k.starts_with(with)).map(|(_, v)| v.clone()).collect()
}

/// Keeps it, written at once (these change only on a click).
pub fn set(key: &str, v: Value) {
    let mut all = ALL.hold();
    if all.get(key) == Some(&v) {
        return;
    }
    all.insert(key.to_string(), v);
    if let Ok(text) = serde_json::to_string_pretty(&*all) {
        if let Some(dir) = FILE.parent() {
            let _ = std::fs::create_dir_all(dir);
        }
        crate::net::wrote("Interface choices", &FILE, bk_base::durable_file::write(&*FILE, text.as_bytes()));
    }
}
