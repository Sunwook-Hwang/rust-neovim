//! Thin facade over `reovim_text::regex_engine`, retaining `upcall_exports`.
pub mod upcall_exports;

pub use reovim_text::regex_engine::*;
