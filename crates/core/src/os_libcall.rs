//! Thin facade forwarding `os_libcall` to `reovim-features`.
#![allow(clippy::missing_safety_doc, dead_code)]
use crate::upcalls_features::{
    reovim_upcall_feat_os_get_total_mem_kib, reovim_upcall_feat_os_libcall,
};

pub unsafe extern "C" fn entry_os_get_total_mem_kib() -> u64 {
    unsafe { reovim_upcall_feat_os_get_total_mem_kib() }
}

pub unsafe extern "C" fn entry_os_libcall(
    libname: *const u8,
    funcname: *const u8,
    argv: *const u8,
    argi: i32,
    str_out: *mut *mut u8,
    int_out: *mut i32,
) -> bool {
    unsafe { reovim_upcall_feat_os_libcall(libname, funcname, argv, argi, str_out, int_out) }
}
