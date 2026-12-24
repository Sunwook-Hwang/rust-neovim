//! Deferred error collection and finally-clause diagnostics.
use super::retired::{exc, life, pend};
use super::{
    Message,
    lifecycle::{Exception, reovim_discard_current_exception},
};
use crate::allocation::{reovim_xmalloc, reovim_xrealloc, reovim_xstrdup};
use crate::garray::string_len as length;
use core::{
    ffi::{CStr, c_void},
    ptr,
};
/// Pure Safe Rust prefix check for `"Vim E###: "` error messages: returns byte offset `4`
/// to strip the leading `"Vim "` prefix, or `0` otherwise.
pub(crate) fn strip_vim_error_prefix_offset(bytes: &[u8]) -> usize {
    if bytes.len() >= 10
        && bytes.starts_with(b"Vim E")
        && bytes[5..8].iter().all(u8::is_ascii_digit)
        && &bytes[8..10] == b": "
    {
        4
    } else {
        0
    }
}

/// # Safety
/// Native globals, mutable messages and ignore pointer obey cause_errthrow's contract.
pub(crate) extern "C-unwind" fn reovim_cause_errthrow(
    message: *const u8,
    multiline: bool,
    concat: bool,
    severe: bool,
    ignore: *mut bool,
) -> bool {
    // SAFETY: Caller passes valid `message` and `ignore` pointers on the editor main thread.
    unsafe {
        if reovim_base::editor_globals::suppress_errthrow() {
            return false;
        }
        if reovim_base::editor_globals::did_emsg() == 0 {
            exc::set_cause_abort(reovim_base::editor_globals::force_abort());
            reovim_base::editor_globals::set_force_abort(false);
        }
        if ((reovim_base::editor_globals::trylevel() == 0 && !exc::get_cause_abort())
            || reovim_base::editor_globals::emsg_silent() != 0)
            && !reovim_base::editor_globals::did_throw()
        {
            return false;
        }
        if message == (pend::interrupt_message())() {
            *ignore = true;
            return true;
        }
        exc::set_cause_abort(true);
        if reovim_base::editor_globals::did_throw() {
            if (*(*exc::current()).cast::<Exception>()).kind == 2 {
                reovim_base::editor_globals::set_got_int(false);
            }
            reovim_discard_current_exception();
        }
        if !(pend::errors_throw())() {
            return false;
        }
        if !(*exc::messages()).is_null() {
            let mut list = *exc::messages();
            while !(*list).is_null() {
                if (**list).next.is_null() && concat {
                    let old_length = length((**list).message);
                    let added = length(message);
                    (**list).message =
                        reovim_xrealloc((**list).message.cast(), old_length + added + 1).cast();
                    ptr::copy_nonoverlapping(message, (**list).message.add(old_length), added + 1);
                    (**list).throw_message = (**list).message;
                    return true;
                }
                list = ptr::addr_of_mut!((**list).next);
            }
            let entry = reovim_xmalloc(size_of::<Message>()).cast::<Message>();
            (*entry).message = reovim_xstrdup(message);
            (*entry).multiline = multiline;
            (*entry).next = ptr::null_mut();
            (*entry).throw_message = ptr::null_mut();
            *list = entry;
            if list == *exc::messages() || severe {
                let text = (*entry).message;
                let text_bytes = CStr::from_ptr(text.cast()).to_bytes();
                let off = strip_vim_error_prefix_offset(text_bytes);
                (***exc::messages()).throw_message = text.add(off);
            }
            (*entry).source = (life::source_name())();
            (*entry).source_line = (life::source_line())();
        }
        true
    }
}
fn report_pending(action: i32, pending: i32, value: *mut c_void) {
    use super::retired::exception_text;
    use crate::message::{FormatArg, format_to_buf_safelen};
    // SAFETY: `value` is valid for `pending` flags on the editor main thread.
    unsafe {
        assert!(!value.is_null() || pending & 4 == 0);
        let message = exception_text(match action {
            0 => 8,
            1 => 9,
            _ => 10,
        });
        let mut exception_message = Vec::new();
        let mut message = message;
        let mut returned: *mut u8 = ptr::null_mut();
        let text = match pending {
            0 => return,
            16 => FormatArg::Str(c":continue"),
            8 => FormatArg::Str(c":break"),
            32 => FormatArg::Str(c":finish"),
            24 => {
                returned = (pend::return_command())(value);
                FormatArg::from_ptr(returned)
            }
            _ => {
                if pending & 4 != 0 {
                    let mut head = [0u8; 64];
                    let len = format_to_buf_safelen(
                        &mut head,
                        message,
                        &[FormatArg::Str(exception_text(11))],
                    );
                    exception_message.extend_from_slice(&head[..len]);
                    exception_message.extend_from_slice(b": %s\0");
                    message = CStr::from_bytes_until_nul(&exception_message).unwrap_or(c"");
                    FormatArg::from_ptr((*value.cast::<Exception>()).value)
                } else {
                    FormatArg::Str(exception_text(if pending & 3 == 3 {
                        12
                    } else if pending & 1 != 0 {
                        13
                    } else {
                        14
                    }))
                }
            }
        };
        let saved = reovim_base::editor_globals::msg_silent();
        if reovim_base::editor_globals::debug_break_level() > 0 {
            reovim_base::editor_globals::set_msg_silent(0);
        }
        reovim_base::editor_globals::adjust_no_wait_return(1);
        reovim_base::editor_globals::set_msg_scroll(1);
        crate::message::smsg_fmt(0, message, &[text]);
        (life::puts())(c"\n".as_ptr().cast());
        reovim_base::editor_globals::set_cmdline_row(reovim_base::editor_globals::msg_row());
        reovim_base::editor_globals::adjust_no_wait_return(-1);
        if reovim_base::editor_globals::debug_break_level() > 0 {
            reovim_base::editor_globals::set_msg_silent(saved);
        }
        if pending == 24 {
            reovim_base::allocation::ops::free(returned.cast());
        }
    }
}
fn report_action(action: i32, pending: i32, value: *mut c_void) {
    // SAFETY: `value` and main-thread diagnostics/verbose globals are valid.
    unsafe {
        if reovim_base::option_values::VERBOSE.get() >= 14
            || reovim_base::editor_globals::debug_break_level() > 0
        {
            if reovim_base::editor_globals::debug_break_level() <= 0 {
                (life::verbose_enter())();
            }
            report_pending(action, pending, value);
            if reovim_base::editor_globals::debug_break_level() <= 0 {
                (life::verbose_leave())();
            }
        }
    }
}
macro_rules! report_export {
    ($name:ident,$action:expr) => {
        pub extern "C-unwind" fn $name(pending: i32, value: *mut c_void) {
            report_action($action, pending, value);
        }
    };
}
report_export!(reovim_report_make_pending, 0);
report_export!(reovim_report_resume_pending, 1);
report_export!(reovim_report_discard_pending, 2);

#[cfg(test)]
mod tests {
    use super::strip_vim_error_prefix_offset;

    #[test]
    fn strip_vim_error_prefix_offset_validates_full_prefix_safely() {
        assert_eq!(strip_vim_error_prefix_offset(b"Vim E123: boom"), 4);
        assert_eq!(strip_vim_error_prefix_offset(b"Vim E000: "), 4);
        assert_eq!(strip_vim_error_prefix_offset(b"Vim E12: short"), 0);
        assert_eq!(strip_vim_error_prefix_offset(b"Vim E123:"), 0);
        assert_eq!(strip_vim_error_prefix_offset(b"Vim E1"), 0);
        assert_eq!(strip_vim_error_prefix_offset(b""), 0);
        assert_eq!(strip_vim_error_prefix_offset(b"E123: already"), 0);
    }
}
