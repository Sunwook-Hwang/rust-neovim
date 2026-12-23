//! Thin facade over `reovim_text::regex_engine`, retaining `upcall_exports`
//! and typed `*mut Value` / `*mut List` wrappers.
pub mod upcall_exports;

pub use reovim_text::regex_engine::*;

/// # Safety
/// Typed wrapper forwarding to `reovim_text::regex_engine::reovim_reg_submatch_list_raw`.
pub unsafe extern "C" fn reovim_reg_submatch_list(no: i32) -> *mut crate::value::List {
    // SAFETY: `reovim_reg_submatch_list_raw` returns a `List` allocated via `tv_list_alloc`.
    unsafe { reovim_text::regex_engine::reovim_reg_submatch_list_raw(no).cast() }
}
