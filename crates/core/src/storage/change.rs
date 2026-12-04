//! Thin facade re-exporting L2 `reovim_storage::change` and keeping core-side `retired`.
pub use reovim_storage::change::*;
pub mod retired;
