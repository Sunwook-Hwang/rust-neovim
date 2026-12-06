//! Link-time upcall targets exported by `L8 reovim-runtime` (`R1b`).

#![allow(improper_ctypes_definitions)]

/// # Safety
/// Returns the integer ShaDa parameter for `kind`.
#[unsafe(export_name = "reovim_upcall_l2_get_shada_parameter")]
pub unsafe extern "C-unwind" fn reovim_upcall_l2_get_shada_parameter(kind: i32) -> i32 {
    // SAFETY: invoked on the main thread to query a `'shada'` parameter.
    unsafe { crate::shada::reovim_get_shada_parameter(kind) }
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
    unsafe { crate::shada::reovim_shada_read_everything(path, force, missing_ok) }
}

/// # Safety
/// Encodes the ShaDa buffer list into an `ApiString`.
#[unsafe(export_name = "reovim_upcall_l8_shada_encode_buflist")]
pub unsafe extern "C-unwind" fn reovim_upcall_l8_shada_encode_buflist()
-> crate::script::api_object::ApiString {
    // SAFETY: invoked on the main thread during context serialization.
    unsafe { crate::shada::pack::reovim_shada_encode_buflist() }
}

/// # Safety
/// Encodes ShaDa global variables into an `ApiString`.
#[unsafe(export_name = "reovim_upcall_l8_shada_encode_gvars")]
pub unsafe extern "C-unwind" fn reovim_upcall_l8_shada_encode_gvars()
-> crate::script::api_object::ApiString {
    // SAFETY: invoked on the main thread during context serialization.
    unsafe { crate::shada::pack::reovim_shada_encode_gvars() }
}

/// # Safety
/// Encodes ShaDa jump list into an `ApiString`.
#[unsafe(export_name = "reovim_upcall_l8_shada_encode_jumps")]
pub unsafe extern "C-unwind" fn reovim_upcall_l8_shada_encode_jumps()
-> crate::script::api_object::ApiString {
    // SAFETY: invoked on the main thread during context serialization.
    unsafe { crate::shada::pack::reovim_shada_encode_jumps() }
}

/// # Safety
/// Encodes ShaDa registers into an `ApiString`.
#[unsafe(export_name = "reovim_upcall_l8_shada_encode_regs")]
pub unsafe extern "C-unwind" fn reovim_upcall_l8_shada_encode_regs()
-> crate::script::api_object::ApiString {
    // SAFETY: invoked on the main thread during context serialization.
    unsafe { crate::shada::pack::reovim_shada_encode_regs() }
}

/// # Safety
/// Reads ShaDa entries from `data`.
#[unsafe(export_name = "reovim_upcall_l8_shada_read_string")]
pub unsafe extern "C-unwind" fn reovim_upcall_l8_shada_read_string(
    data: crate::script::api_object::ApiString,
    flags: i32,
) {
    // SAFETY: caller guarantees `data` is a valid `ApiString`.
    unsafe { crate::shada::reovim_shada_read_string(data, flags) }
}
