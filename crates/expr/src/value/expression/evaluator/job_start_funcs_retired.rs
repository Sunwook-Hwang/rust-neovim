//! Retired `eval/funcs.c` (REOVIM_RUST_CORE): `reovim_job_start_host`, its static callbacks,
//! and `f_jobstart()`.
#![allow(non_upper_case_globals)]
pub(super) use super::*;

pub(super) use crate::value::expression::evaluator::funcs_retired::native::*;

/// `sizeof(NameBuff)` (MAXPATHL), `sizeof(IObuff)` (IOSIZE).
pub(super) const NAME_SIZE: usize = 4096;
pub(super) const IO_SIZE: usize = 1025;

/// `apply_autocmds(event, NULL.cast(), NULL.cast(), false, buf.cast())`.
pub(super) unsafe fn reovim_job_autocmd(event: i32, buf: *mut u8) {
    // SAFETY: `buf` is a valid `buf_T*` and `event` is a valid autocmd event id.
    unsafe {
        apply_autocmds(event, ptr::null_mut(), ptr::null_mut(), false, buf.cast());
    }
}
/// `home_replace(NULL.cast(), name, dest, size, true)`.
pub(super) fn reovim_job_home(name: &core::ffi::CStr, dest: &mut [u8]) -> usize {
    // SAFETY: `name` is a valid C string and `dest` is writable for `dest.len()` bytes.
    unsafe {
        home_replace(
            ptr::null(),
            name.as_ptr().cast(),
            dest.as_mut_ptr(),
            dest.len(),
            true,
        )
    }
}
/// Reports an invalid `jobstart()` request.
pub(super) fn reovim_job_diagnostic(kind: i32, text: Option<&core::ffi::CStr>, number: i32) {
    use crate::value::expression::safe_tv;
    match kind {
        0 => safe_tv::emit_string_error(c"E475: Invalid argument: %s", text.unwrap_or(c"[NULL]")),
        1 => safe_tv::emit_string_error(
            c"E475: Invalid value for argument stdin: %s",
            text.unwrap_or(c"[NULL]"),
        ),
        2 => safe_tv::emit_error(c"jobstart(...,{term=true}) requires unmodified buffer"),
        _ => safe_tv::emit_number_error(
            c"Terminal already connected to buffer %d",
            i64::from(number),
        ),
    }
}

funcs_retired::builtin_wrappers!(@typed; f_jobstart => super::reovim_job_start);
