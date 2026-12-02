//! Thin facade re-exporting L2 `reovim_storage::memline` and keeping core-side submodules.
use crate::{
    allocation::reovim_xfree,
    garray::string_len,
    storage::memfile::{self, Block, Host as MemfileHost},
};
use core::{ffi::c_void, mem, ptr};
pub use reovim_storage::memline::*;

pub mod discovery;
pub mod lifecycle;
pub mod native;
pub mod recovery;
pub mod report;
pub mod selection;

pub unsafe fn ml_append_buf(b: *mut c_void, n: i32, text: *mut u8, len: i32, newfile: bool) -> i32 {
    // SAFETY: Caller upholds `ml_append_buf` buffer and line pointer contracts.
    unsafe { reovim_ml_append_buffer(b, n, text, len, newfile, crate::host_tables::memline()) }
}

pub unsafe fn ml_delete_buf(b: *mut c_void, n: i32, message: bool) -> i32 {
    // SAFETY: Caller upholds `ml_delete_buf` buffer contract.
    unsafe { reovim_ml_delete_buffer(b, n, message, crate::host_tables::memline()) }
}

pub unsafe fn ml_replace_buf(
    b: *mut c_void,
    n: i32,
    text: *mut u8,
    copy: bool,
    noalloc: bool,
) -> i32 {
    // SAFETY: Caller upholds `ml_replace_buf` buffer and line pointer contracts.
    unsafe { reovim_ml_replace_buf(b, n, text, copy, noalloc, crate::host_tables::memline()) }
}
