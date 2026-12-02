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

/// # Safety
/// Returns the integer ShaDa parameter for `kind`.
#[unsafe(export_name = "reovim_upcall_l2_get_shada_parameter")]
pub unsafe extern "C-unwind" fn reovim_upcall_l2_get_shada_parameter(kind: i32) -> i32 {
    // SAFETY: forwards to `crate::shada::retired::c_get_shada_parameter`.
    unsafe { crate::shada::retired::c_get_shada_parameter(kind) }
}

/// # Safety
/// Writes the ShaDa file at `path`.
#[unsafe(export_name = "reovim_upcall_l2_shada_write_file")]
pub unsafe extern "C-unwind" fn reovim_upcall_l2_shada_write_file(
    path: *const core::ffi::c_char,
    nomerge: bool,
) -> i32 {
    // SAFETY: caller guarantees `path` is null or a NUL-terminated C string.
    unsafe { crate::shada::write_file(path, nomerge) }
}

/// # Safety
/// Ensures ShaDa file marks have been read.
#[unsafe(export_name = "reovim_upcall_l8_shada_check_marks_read")]
pub unsafe extern "C-unwind" fn reovim_upcall_l8_shada_check_marks_read() {
    // SAFETY: invoked on the main thread during fileio.
    unsafe { crate::shada::reovim_check_marks_read() }
}

/// # Safety
/// Reads ShaDa entries from `path`.
#[unsafe(export_name = "reovim_upcall_l8_shada_read_everything")]
pub unsafe extern "C-unwind" fn reovim_upcall_l8_shada_read_everything(
    path: *const u8,
    force: bool,
    missing_ok: bool,
) -> i32 {
    // SAFETY: caller guarantees `path` is null or a NUL-terminated C string.
    unsafe { crate::shada::shada_read_everything(path, force, missing_ok) }
}

/// # Safety
/// Encodes the ShaDa buffer list into an `ApiString`.
#[unsafe(export_name = "reovim_upcall_l8_shada_encode_buflist")]
pub unsafe extern "C-unwind" fn reovim_upcall_l8_shada_encode_buflist()
-> crate::script::api_object::ApiString {
    // SAFETY: invoked on the main thread during context serialization.
    unsafe { crate::shada::retired::c_shada_encode_buflist() }
}

/// # Safety
/// Encodes ShaDa global variables into an `ApiString`.
#[unsafe(export_name = "reovim_upcall_l8_shada_encode_gvars")]
pub unsafe extern "C-unwind" fn reovim_upcall_l8_shada_encode_gvars()
-> crate::script::api_object::ApiString {
    // SAFETY: invoked on the main thread during context serialization.
    unsafe { crate::shada::retired::c_shada_encode_gvars() }
}

/// # Safety
/// Encodes ShaDa jump list into an `ApiString`.
#[unsafe(export_name = "reovim_upcall_l8_shada_encode_jumps")]
pub unsafe extern "C-unwind" fn reovim_upcall_l8_shada_encode_jumps()
-> crate::script::api_object::ApiString {
    // SAFETY: invoked on the main thread during context serialization.
    unsafe { crate::shada::retired::c_shada_encode_jumps() }
}

/// # Safety
/// Encodes ShaDa registers into an `ApiString`.
#[unsafe(export_name = "reovim_upcall_l8_shada_encode_regs")]
pub unsafe extern "C-unwind" fn reovim_upcall_l8_shada_encode_regs()
-> crate::script::api_object::ApiString {
    // SAFETY: invoked on the main thread during context serialization.
    unsafe { crate::shada::retired::c_shada_encode_regs() }
}

/// # Safety
/// Reads ShaDa entries from `data`.
#[unsafe(export_name = "reovim_upcall_l8_shada_read_string")]
pub unsafe extern "C-unwind" fn reovim_upcall_l8_shada_read_string(
    data: crate::script::api_object::ApiString,
    flags: i32,
) {
    // SAFETY: caller guarantees `data` is a valid `ApiString`.
    unsafe { crate::shada::retired::c_shada_read_string(data, flags) }
}
