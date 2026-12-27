//! Link-time upcall targets exported by `L8 reovim-runtime` (`R1b`).

#![allow(improper_ctypes_definitions)]

#[unsafe(export_name = "reovim_upcall_l2_get_shada_parameter")]
pub extern "C-unwind" fn reovim_upcall_l2_get_shada_parameter(kind: i32) -> i32 {
    crate::shada::reovim_get_shada_parameter(kind)
}

/// # Safety
/// Writes the ShaDa file at `path`.
#[unsafe(export_name = "reovim_upcall_l2_shada_write_file")]
pub unsafe extern "C-unwind" fn reovim_upcall_l2_shada_write_file(
    path: *const core::ffi::c_char,
    nomerge: bool,
) -> i32 {
    crate::shada::write_file(path, nomerge)
}

#[unsafe(export_name = "reovim_upcall_l8_shada_check_marks_read")]
pub extern "C-unwind" fn reovim_upcall_l8_shada_check_marks_read() {
    crate::shada::reovim_check_marks_read()
}

/// # Safety
/// Reads ShaDa entries from `path`.
#[unsafe(export_name = "reovim_upcall_l8_shada_read_everything")]
pub unsafe extern "C-unwind" fn reovim_upcall_l8_shada_read_everything(
    path: *const u8,
    force: bool,
    missing_ok: bool,
) -> i32 {
    crate::shada::reovim_shada_read_everything(path, force, missing_ok)
}

#[unsafe(export_name = "reovim_upcall_l8_shada_encode_buflist")]
pub fn reovim_upcall_l8_shada_encode_buflist() -> Vec<u8> {
    crate::shada::pack::reovim_shada_encode_buflist()
}

#[unsafe(export_name = "reovim_upcall_l8_shada_encode_gvars")]
pub fn reovim_upcall_l8_shada_encode_gvars() -> Vec<u8> {
    crate::shada::pack::reovim_shada_encode_gvars()
}

#[unsafe(export_name = "reovim_upcall_l8_shada_encode_jumps")]
pub fn reovim_upcall_l8_shada_encode_jumps() -> Vec<u8> {
    crate::shada::pack::reovim_shada_encode_jumps()
}

#[unsafe(export_name = "reovim_upcall_l8_shada_encode_regs")]
pub fn reovim_upcall_l8_shada_encode_regs() -> Vec<u8> {
    crate::shada::pack::reovim_shada_encode_regs()
}

/// Reads ShaDa entries from `data`.
#[unsafe(export_name = "reovim_upcall_l8_shada_read_string")]
pub fn reovim_upcall_l8_shada_read_string(data: &[u8], flags: i32) {
    crate::shada::reovim_shada_read_string(data, flags)
}
