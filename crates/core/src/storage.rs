//! Buffer text storage and mutation controllers on Native-owned memory.
pub mod buffer;
pub(crate) mod buffer_retired;
pub mod change;
pub use reovim_storage::memfile;
pub mod memline;
pub mod undo;
pub(crate) mod upcall_exports;
pub mod updates;
