// The few places where a plain module here calls something that lives in the core (bk-core) or in the interface
// (bloxkeep-ui): each is a function the other crate sets once as Bloxkeep starts (main), called where the direct call
// was, with the same arguments and the same result.
use std::sync::OnceLock;

static NOTE: OnceLock<fn(&str)> = OnceLock::new();
static NOTE_FILE: OnceLock<fn(&str)> = OnceLock::new();
static ONLINE_ID: OnceLock<fn() -> Option<String>> = OnceLock::new();
static IS_PICTURE: OnceLock<fn(&[u8]) -> bool> = OnceLock::new();
static COUNT_ONLINE: OnceLock<fn() -> bool> = OnceLock::new();

/// What the core sets besides: whether Settings › Bloxkeep › Privacy › Add me to the online count is on.
pub fn set_count_online(on: fn() -> bool) {
    let _ = COUNT_ONLINE.set(on);
}

/// Whether this PC may tell Bloxkeep's bot anything unasked (the online count's switch); no until the core has said.
pub fn count_online() -> bool {
    COUNT_ONLINE.get().is_some_and(|f| f())
}
static TRANSLATE: OnceLock<fn(&str) -> String> = OnceLock::new();

/// What the core sets: error.log's `note` and `note_file` (core/log.rs) and the online count's id for this PC.
pub fn set_from_core(note: fn(&str), note_file: fn(&str), online_id: fn() -> Option<String>) {
    let _ = NOTE.set(note);
    let _ = NOTE_FILE.set(note_file);
    let _ = ONLINE_ID.set(online_id);
}

/// What the core sets besides: its words in the person'"'"'s language (core/l.rs `t`).
pub fn set_translate(translate: fn(&str) -> String) {
    let _ = TRANSLATE.set(translate);
}

/// core::l::t: a sentence in the person'"'"'s language; as it is (English) until the core has set it.
pub fn translate(english: &str) -> String {
    match TRANSLATE.get() {
        Some(f) => f(english),
        None => english.to_string(),
    }
}

/// What the interface sets: whether bytes are a picture it reads (images.rs).
pub fn set_from_interface(is_picture: fn(&[u8]) -> bool) {
    let _ = IS_PICTURE.set(is_picture);
}

/// core::log::note.
pub fn note(text: &str) {
    if let Some(f) = NOTE.get() {
        f(text);
    }
}

/// core::log::note_file.
pub fn note_file(text: &str) {
    if let Some(f) = NOTE_FILE.get() {
        f(text);
    }
}

/// core::app::online::online_id_for_this_pc.
pub fn online_id_for_this_pc() -> Option<String> {
    ONLINE_ID.get().and_then(|f| f())
}

/// images::is_picture.
pub fn is_picture(b: &[u8]) -> bool {
    (IS_PICTURE.get().expect("the interface sets images::is_picture as Bloxkeep starts"))(b)
}
