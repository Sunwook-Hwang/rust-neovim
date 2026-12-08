//! Ex command depth accounting and uncredited thin service entry points.
use super::{lines::Getter, ranges::Exarg};
use core::{ffi::c_void, ptr};

#[inline(always)]
pub(crate) fn depth() -> *mut i32 {
    super::ex_docmd_retired::cmdline_call_depth_ptr()
}
#[inline(always)]
pub(crate) fn maximum_depth() -> *const i64 {
    crate::startup::globals_retired::p_mfd
        .get()
        .cast_const()
        .cast::<i64>()
}
pub(crate) use super::ex_docmd_retired::do_cmdline as command;
pub(crate) use crate::upcalls_l5_input::reovim_upcall_l5i_cb_end_batch as end;
#[inline(always)]
pub(crate) fn command_flags() -> i32 {
    11
}
#[inline(always)]
pub(crate) fn error_buffer() -> *mut u8 {
    super::ex_docmd_retired::ex_error_buf_ptr()
}
#[inline(always)]
pub(crate) fn error_capacity() -> usize {
    super::ex_docmd_retired::MSG_BUF_LEN
}
pub(crate) fn format_single_string_into(
    out: &mut [u8],
    format: &[u8],
    arg: Option<&[u8]>,
) -> usize {
    if out.is_empty() {
        return 0;
    }
    let max_len = out.len() - 1;
    let mut written = 0usize;
    let mut i = 0usize;
    let mut inserted = false;
    while i < format.len() && written < max_len {
        if format[i] == b'%' && i + 1 < format.len() {
            match format[i + 1] {
                b'%' => {
                    out[written] = b'%';
                    written += 1;
                    i += 2;
                    continue;
                }
                b's' if !inserted => {
                    inserted = true;
                    i += 2;
                    let replacement = arg.unwrap_or(b"(null)");
                    let copy_len = replacement.len().min(max_len - written);
                    out[written..written + copy_len].copy_from_slice(&replacement[..copy_len]);
                    written += copy_len;
                    continue;
                }
                _ => {}
            }
        }
        out[written] = format[i];
        written += 1;
        i += 1;
    }
    out[written] = 0;
    written
}
pub(super) fn format_single_string(
    out: *mut u8,
    capacity: usize,
    format: *const u8,
    arg: *const u8,
) {
    if capacity == 0 {
        return;
    }
    // SAFETY: Caller provides writable `out[..capacity]`, NUL-terminated `format`, and optional NUL-terminated `arg`.
    unsafe {
        let out_slice = core::slice::from_raw_parts_mut(out, capacity);
        let fmt_bytes = core::ffi::CStr::from_ptr(format.cast()).to_bytes();
        let arg_bytes = if arg.is_null() {
            None
        } else {
            Some(core::ffi::CStr::from_ptr(arg.cast()).to_bytes())
        };
        format_single_string_into(out_slice, fmt_bytes, arg_bytes);
    }
}
/// # Safety
/// Depth and maximum-depth globals retain Native command nesting contracts.
pub fn reovim_do_cmdline_start() -> i32 {
    // SAFETY: Main-thread command depth globals are initialized.
    unsafe {
        assert!(*self::depth() >= 0);
        if *self::depth() >= 200 && i64::from(*self::depth()) >= *self::maximum_depth() {
            return 0;
        }
        *self::depth() += 1;
        super::ex_docmd_retired::start_batch_changes();
        1
    }
}
/// # Safety
/// Matching command start has incremented the depth counter.
pub fn reovim_do_cmdline_end() {
    // SAFETY: Main-thread command depth global is initialized and matched with start.
    unsafe {
        *self::depth() -= 1;
        assert!(*self::depth() >= 0);
        self::end();
    }
}
/// # Safety
/// Command is borrowed and the Native command-line service owns any returned parser state.
pub unsafe extern "C-unwind" fn reovim_do_cmdline_cmd(command: *const u8) -> i32 {
    // SAFETY: `command` is null or a NUL-terminated Ex command string; `do_cmdline` does not mutate it.
    unsafe {
        super::commandline::do_cmdline(
            command.cast_mut(),
            None,
            ptr::null_mut(),
            self::command_flags(),
        )
    }
}
/// # Safety
/// Message/argument are terminated; the returned error buffer is shared Native storage.
pub unsafe extern "C" fn reovim_ex_errmsg(message: *const u8, arg: *const u8) -> *mut u8 {
    format_single_string(self::error_buffer(), self::error_capacity(), message, arg);
    self::error_buffer()
}
pub(crate) extern "C" fn reovim_ex_goto(e: *mut Exarg) {
    // SAFETY: Ex command dispatch passes a live `Exarg*` on the editor main thread.
    unsafe {
        super::ex_docmd_retired::goto_byte((*e).line2);
    }
}
pub(crate) extern "C-unwind" fn reovim_ex_redo(_e: *mut Exarg) {
    // SAFETY: Ex command dispatch passes a live `Exarg*` on the editor main thread.
    unsafe {
        super::ex_docmd_retired::u_redo(1);
    }
}
pub(crate) extern "C-unwind" fn reovim_ex_bang(e: *mut Exarg) {
    // SAFETY: Ex command dispatch passes a live `Exarg*` on the editor main thread.
    unsafe {
        crate::command::ex_docmd_retired::do_bang(
            (*e).addr_count,
            e,
            (*e).forceit != 0,
            true,
            true,
        );
    }
}
pub(crate) extern "C-unwind" fn reovim_ex_fclose(e: *mut Exarg) {
    // SAFETY: Ex command dispatch passes a live `Exarg*` on the editor main thread.
    unsafe {
        super::ex_docmd_retired::win_float_remove((*e).forceit != 0, (*e).line1);
    }
}
pub(crate) extern "C-unwind" fn reovim_ex_popup(e: *mut Exarg) {
    // SAFETY: Ex command dispatch passes a live `Exarg*` on the editor main thread.
    unsafe {
        super::ex_docmd_retired::pum_make_popup((*e).arg, (*e).forceit);
    }
}
pub(crate) extern "C-unwind" fn reovim_ex_preserve(_e: *mut Exarg) {
    // SAFETY: Ex command dispatch passes a live `Exarg*` on the editor main thread.
    unsafe {
        super::ex_docmd_retired::ml_preserve(*super::ranges::buffer(), true, true);
    }
}

pub use reovim_do_cmdline_cmd as do_cmdline_cmd;

#[cfg(test)]
mod tests {
    use super::format_single_string_into;

    #[test]
    fn format_single_string_into_handles_percent_null_and_truncation() {
        let mut buf = [0xAAu8; 32];
        let n = format_single_string_into(&mut buf, b"E1: %s (100%%) %s", Some(b"foo"));
        assert_eq!(&buf[..n], b"E1: foo (100%) %s");
        assert_eq!(buf[n], 0);

        let n_null = format_single_string_into(&mut buf, b"val=%s", None);
        assert_eq!(&buf[..n_null], b"val=(null)");
        assert_eq!(buf[n_null], 0);

        let mut small = [0xAAu8; 6];
        let n_trunc = format_single_string_into(&mut small, b"ab%scd", Some(b"12345"));
        assert_eq!(&small[..n_trunc], b"ab123");
        assert_eq!(small[n_trunc], 0);

        assert_eq!(format_single_string_into(&mut [], b"%s", Some(b"x")), 0);
    }
}
