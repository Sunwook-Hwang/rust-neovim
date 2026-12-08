//! Retired `eval/funcs.c` (REOVIM_RUST_CORE): `reovim_job_start_host`, its static callbacks,
//! and `f_jobstart()`.
#![allow(non_upper_case_globals)]
pub(super) use super::*;
pub(super) use crate::message::FormatArg;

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
pub(super) unsafe fn reovim_job_home(name: *const u8, dest: *mut u8, size: usize) -> usize {
    // SAFETY: `name` is NUL-terminated and `dest` is writable for `size` bytes.
    unsafe { home_replace(ptr::null(), name, dest, size, true) }
}
/// Reports an invalid `jobstart()` request.
pub(super) unsafe fn reovim_job_diagnostic(kind: i32, text: *const u8, number: i32) {
    // SAFETY: `text` is a valid NUL-terminated string when used by `kind == 0 | 1`.
    unsafe {
        match kind {
            0 => {
                crate::message::semsg_fmt((&raw const e_invarg2).cast(), &[FormatArg::Str(text)]);
            }
            1 => {
                let args = [
                    FormatArg::Str(c"stdin".as_ptr().cast()),
                    FormatArg::Str(text),
                ];
                crate::message::semsg_fmt((&raw const e_invargNval).cast(), &args);
            }
            2 => {
                let text = c"jobstart(...,{term=true}) requires unmodified buffer";
                crate::message::emsg(text.as_ptr().cast());
            }
            _ => {
                crate::message::semsg_fmt(
                    c"Terminal already connected to buffer %d".as_ptr().cast(),
                    &[FormatArg::Signed(i64::from(number))],
                );
            }
        }
    }
}

funcs_retired::builtin_wrappers!(@nohost; f_jobstart => super::reovim_job_start);
