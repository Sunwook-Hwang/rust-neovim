//! Ex command depth accounting and uncredited thin service entry points.
use super::{lines::Getter, ranges::Exarg};
use core::{
    ffi::{CStr, c_void},
    ptr,
};
use reovim_features::ex_command::ExCommand;

#[inline(always)]
pub(crate) fn depth() -> *mut i32 {
    super::ex_docmd_retired::cmdline_call_depth_ptr()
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
        if reovim_base::main_stack::is_exhausted()
            || *self::depth() >= 200
                && i64::from(*self::depth()) >= reovim_base::option_values::MAXFUNCDEPTH.get()
        {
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
/// Runs the Ex commands in `text`.
pub(crate) fn run_command(text: &CStr) {
    run_command_with(text, self::command_flags());
}
/// Runs the Ex commands in `text` with the `DOCMD_` flags `flags`.
pub(crate) fn run_command_with(text: &CStr, flags: i32) {
    let line = text.as_ptr().cast_mut().cast();
    // SAFETY: `text` is NUL-terminated and not written to; there is no getter to read more lines.
    unsafe { super::commandline::do_cmdline(line, None, ptr::null_mut(), flags) };
}
/// # Safety
/// Message/argument are terminated; the returned error buffer is shared Native storage.
pub unsafe extern "C" fn reovim_ex_errmsg(message: *const u8, arg: *const u8) -> *mut u8 {
    format_single_string(self::error_buffer(), self::error_capacity(), message, arg);
    self::error_buffer()
}
/// Reports `before`, `arg` and `after` as one error message, cut like a formatted one.
pub(crate) fn emsg_with_arg(before: &[u8], arg: &[u8], after: &[u8]) {
    crate::message::emsg_bytes(&[before, arg, after].concat());
}
pub(crate) fn reovim_ex_goto(e: &mut ExCommand<'_>) {
    super::ex_docmd_retired::goto_byte(e.line2);
}
pub(crate) fn reovim_ex_redo(_e: &mut ExCommand<'_>) {
    super::ex_docmd_retired::u_redo(1);
}
pub(crate) fn reovim_ex_bang(e: &mut ExCommand<'_>) {
    super::ex_docmd_retired::do_bang(e.addr_count, e, e.forceit != 0, true, true);
}
pub(crate) fn reovim_ex_fclose(e: &mut ExCommand<'_>) {
    // SAFETY: Closes floats of the live main-thread window list.
    unsafe { super::ex_docmd_retired::win_float_remove(e.forceit != 0, e.line1) };
}
pub(crate) fn reovim_ex_popup(e: &mut ExCommand<'_>) {
    // SAFETY: `arg` is the NUL-terminated argument of the live command.
    unsafe { super::ex_docmd_retired::pum_make_popup(e.arg, e.forceit) };
}
pub(crate) fn reovim_ex_preserve(_e: &mut ExCommand<'_>) {
    // SAFETY: The current buffer is live.
    unsafe { super::ex_docmd_retired::ml_preserve(super::ranges::cur_buffer(), true, true) };
}

pub use reovim_do_cmdline_cmd as do_cmdline_cmd;

/// Shows `prompt`, or without one the prompt for a number, and returns the key or number typed.
pub(super) fn prompt_for_input(prompt: Option<&CStr>, highlight: i32, one_key: bool) -> i32 {
    let text = prompt.map_or(ptr::null_mut(), |prompt| prompt.as_ptr().cast_mut().cast());
    // SAFETY: The text is null or NUL-terminated and only read; there is no slot for the mouse.
    unsafe {
        crate::upcalls_l5_input::reovim_upcall_l5i_prompt_for_input(
            text,
            highlight,
            one_key,
            ptr::null_mut(),
        )
    }
}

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
