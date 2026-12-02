//! L2 `reovim-value`: value helpers that lower layers do not call (`value::{buffer, decode}`).
#![allow(clippy::missing_safety_doc, dead_code, unused_imports)]
pub(crate) use reovim_state::*;

/// Host-table accessors for the moved modules on top of the ones in `reovim-state`.
pub mod host_tables {
    pub use reovim_state::host_tables::*;
    pub unsafe fn decode() -> *const crate::value::decode::DecodeHost {
        &raw const crate::value::decode::json::retired::reovim_decode_host
    }
}
pub mod value;
