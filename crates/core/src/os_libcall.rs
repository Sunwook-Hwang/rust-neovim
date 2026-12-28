//! Thin facade forwarding `os_libcall` to `reovim-features`.
#![allow(clippy::missing_safety_doc, dead_code)]
pub use crate::upcalls_features::reovim_upcall_feat_os_get_total_mem_kib as entry_os_get_total_mem_kib;
pub use crate::upcalls_features::reovim_upcall_feat_os_libcall as entry_os_libcall;

/// Result returned by `libcall()` / `libcallnr()`.
pub enum LibcallValue {
    Number(i32),
    String(Option<reovim_base::heap_text::HeapText>),
}
