//! Ex command depth accounting and uncredited thin service entry points.
use super::{lines::Getter, ranges::Exarg};
use core::{ffi::c_void, ptr};

#[inline(always)]
pub(crate) fn depth() -> *mut i32 {
    super::ex_docmd_retired::cmdline_call_depth.get()
}
#[inline(always)]
pub(crate) fn maximum_depth() -> *const i64 {
    crate::startup::globals_retired::p_mfd
        .get()
        .cast_const()
        .cast::<i64>()
}
#[inline(always)]
pub(crate) unsafe fn end() {
    unsafe { crate::upcalls_l5_input::reovim_upcall_l5i_cb_end_batch() }
}
#[inline(always)]
pub(crate) unsafe fn command(
    cmdline: *mut u8,
    fgetline: Option<Getter>,
    cookie: *mut c_void,
    flags: i32,
) -> i32 {
    unsafe { super::ex_docmd_retired::do_cmdline(cmdline, fgetline, cookie, flags) }
}
#[inline(always)]
pub(crate) fn command_flags() -> i32 {
    11
}
#[inline(always)]
pub(crate) fn error_buffer() -> *mut u8 {
    super::ex_docmd_retired::ex_error_buf.get().cast()
}
#[inline(always)]
pub(crate) fn error_capacity() -> usize {
    super::ex_docmd_retired::MSG_BUF_LEN
}
pub(super) unsafe fn format_single_string(
    out: *mut u8,
    capacity: usize,
    format: *const u8,
    arg: *const u8,
) {
    unsafe {
        if capacity == 0 {
            return;
        }
        let max_len = capacity - 1;
        let mut written = 0usize;
        let mut fmt = format;
        let mut inserted = false;
        while *fmt != 0 && written < max_len {
            if *fmt == b'%' {
                let next = *fmt.add(1);
                if next == b'%' {
                    *out.add(written) = b'%';
                    written += 1;
                    fmt = fmt.add(2);
                    continue;
                }
                if next == b's' && !inserted {
                    inserted = true;
                    fmt = fmt.add(2);
                    let mut s = if arg.is_null() {
                        c"(null)".as_ptr().cast::<u8>()
                    } else {
                        arg
                    };
                    while *s != 0 && written < max_len {
                        *out.add(written) = *s;
                        written += 1;
                        s = s.add(1);
                    }
                    continue;
                }
            }
            *out.add(written) = *fmt;
            written += 1;
            fmt = fmt.add(1);
        }
        *out.add(written) = 0;
    }
}
/// # Safety
/// Depth and maximum-depth globals retain Native command nesting contracts.
pub unsafe extern "C" fn reovim_do_cmdline_start() -> i32 {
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
pub unsafe extern "C" fn reovim_do_cmdline_end() {
    unsafe {
        *self::depth() -= 1;
        assert!(*self::depth() >= 0);
        self::end();
    }
}
/// # Safety
/// Command is borrowed and the Native command-line service owns any returned parser state.
pub unsafe extern "C-unwind" fn reovim_do_cmdline_cmd(command: *const u8) -> i32 {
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
    unsafe {
        format_single_string(self::error_buffer(), self::error_capacity(), message, arg);
        self::error_buffer()
    }
}
/// # Safety
/// Exarg follows Native byte-navigation contracts.
pub unsafe extern "C" fn reovim_ex_goto(e: *mut Exarg) {
    unsafe {
        super::ex_docmd_retired::goto_byte((*e).line2);
    }
}
/// # Safety
/// Native redo service owns undo state.
pub unsafe extern "C-unwind" fn reovim_ex_redo(_e: *mut Exarg) {
    unsafe {
        super::ex_docmd_retired::u_redo(1);
    }
}
/// # Safety
/// Exarg remains borrowed across the Native bang service.
pub unsafe extern "C-unwind" fn reovim_ex_bang(e: *mut Exarg) {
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
/// # Safety
/// Exarg follows Native floating-window removal contracts.
pub unsafe extern "C-unwind" fn reovim_ex_fclose(e: *mut Exarg) {
    unsafe {
        super::ex_docmd_retired::win_float_remove((*e).forceit != 0, (*e).line1);
    }
}
/// # Safety
/// Popup pathname remains borrowed through the Native service.
pub unsafe extern "C-unwind" fn reovim_ex_popup(e: *mut Exarg) {
    unsafe {
        super::ex_docmd_retired::pum_make_popup((*e).arg, (*e).forceit);
    }
}
/// # Safety
/// Current buffer and preserve service remain valid.
pub unsafe extern "C-unwind" fn reovim_ex_preserve(_e: *mut Exarg) {
    unsafe {
        super::ex_docmd_retired::ml_preserve(*super::ranges::buffer(), true, true);
    }
}

pub unsafe fn do_cmdline_cmd(command: *const u8) -> i32 {
    unsafe { reovim_do_cmdline_cmd(command) }
}
