// The core owns the feed. A UI-only build uses the same types and inert fixture implementation.
#[cfg(feature = "core")]
pub use bk_core::friends_live::*;
#[cfg(not(feature = "core"))]
#[path = "../crates/bk-core/src/friends_live.rs"]
mod fixture;
#[cfg(not(feature = "core"))]
pub use fixture::*;
