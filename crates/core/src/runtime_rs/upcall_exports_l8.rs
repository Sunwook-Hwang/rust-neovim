//! Link-time upcall targets exported by `L8 reovim-runtime` (`R1b`).

#![allow(improper_ctypes_definitions)]

#[cfg(feature = "steel")]
use crate::value::Value;

/// # Safety
/// Link-time upcall target invoked from `crate::upcalls_l8_l9`.
#[unsafe(export_name = "reovim_upcall_l8_flush_deferred_insert_shows")]
pub(crate) unsafe extern "C-unwind" fn reovim_upcall_l8_flush_deferred_insert_shows() {
    crate::runtime_rs::diagnostic::flush_deferred_insert_shows();
}

/// # Safety
/// `mods_ptr`/`arg_ptr` must be valid UTF-8 byte slices for `mods_len`/`arg_len`.
#[unsafe(export_name = "reovim_upcall_l8_run_checkhealth")]
pub(crate) unsafe extern "C-unwind" fn reovim_upcall_l8_run_checkhealth(
    mods_ptr: *const u8,
    mods_len: usize,
    arg_ptr: *const u8,
    arg_len: usize,
) {
    // SAFETY: Caller passes valid UTF-8 slices from `&str` across the link-time boundary.
    let (mods, arg) = unsafe {
        let m = core::str::from_utf8_unchecked(core::slice::from_raw_parts(mods_ptr, mods_len));
        let a = core::str::from_utf8_unchecked(core::slice::from_raw_parts(arg_ptr, arg_len));
        (m, a)
    };
    crate::runtime_rs::health::run_checkhealth(mods, arg);
}

/// # Safety
/// `out` must point to a valid, writable `Vec<String>`.
#[unsafe(export_name = "reovim_upcall_l8_health_complete_names")]
pub(crate) unsafe extern "C-unwind" fn reovim_upcall_l8_health_complete_names(
    out: *mut Vec<String>,
) {
    // SAFETY: Caller owns the `Vec<String>` slot at `out`.
    unsafe {
        *out = crate::runtime_rs::health::complete_names();
    }
}

/// # Safety
/// `name_ptr` must point to `name_len` readable bytes; `args`/`result` follow `try_call_native_man_fn`.
#[cfg(feature = "steel")]
#[unsafe(export_name = "reovim_upcall_l8_try_call_native_man_fn")]
pub(crate) unsafe extern "C-unwind" fn reovim_upcall_l8_try_call_native_man_fn(
    name_ptr: *const u8,
    name_len: usize,
    args: *mut Value,
    count: i32,
    result: *mut Value,
) -> bool {
    // SAFETY: Caller passes a valid byte slice and valid `Value` pointers.
    unsafe {
        let name = core::slice::from_raw_parts(name_ptr, name_len);
        crate::runtime_rs::man::try_call_native_man_fn(name, args, count, result)
    }
}

/// # Safety
/// Link-time upcall target invoked from `crate::upcalls_l8_l9`.
#[cfg(feature = "steel")]
#[unsafe(export_name = "reovim_upcall_l8_dump_filetype_stats")]
pub(crate) unsafe extern "C-unwind" fn reovim_upcall_l8_dump_filetype_stats() {
    crate::runtime_rs::filetype::dump_filetype_stats();
}

/// # Safety
/// Link-time upcall target invoked from `crate::upcalls_l8_l9`.
#[unsafe(export_name = "reovim_upcall_l8_matchparen_load_native")]
pub(crate) unsafe extern "C-unwind" fn reovim_upcall_l8_matchparen_load_native() {
    crate::runtime_rs::plugins::matchparen::load_native();
}

/// # Safety
/// Link-time upcall target invoked from `crate::upcalls_l8_l9`.
#[unsafe(export_name = "reovim_upcall_l8_discard_processes")]
pub(crate) unsafe extern "C-unwind" fn reovim_upcall_l8_discard_processes() {
    crate::runtime_rs::process::discard_processes();
}
