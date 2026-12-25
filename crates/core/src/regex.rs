//! Thin facade over `reovim_text::regex_engine`, retaining `upcall_exports`
//! and typed `*mut Value` / `*mut List` wrappers.
pub mod upcall_exports;

pub use reovim_text::regex_engine::*;

pub extern "C" fn reovim_reg_submatch_list(no: i32) -> *mut crate::value::List {
    reovim_text::regex_engine::reovim_reg_submatch_list_raw(no).cast()
}
