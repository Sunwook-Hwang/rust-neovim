//! Editor event loop and watcher metadata.
pub type Host = u8;

pub const RUN_DEFAULT: i32 = 0;

pub mod runtime_hf {}

/// The Native descriptor is immutable and static; callbacks do not cache mutable state.
pub fn native_host() -> &'static Host {
    &0
}
