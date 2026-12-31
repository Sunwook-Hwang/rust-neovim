//! Buffer text storage and mutation controllers on Native-owned memory.
pub mod buffer;
pub mod buffer_retired;
pub mod change;
pub use reovim_storage::large_file;
pub use reovim_storage::live;
pub use reovim_storage::memfile;
pub mod memline;
pub use reovim_storage::parallel_search;
pub use reovim_storage::text_view;
pub mod undo;
pub(crate) mod upcall_exports;
pub mod updates;
