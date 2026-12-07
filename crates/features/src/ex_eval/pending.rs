//! Deferred error collection and finally-clause diagnostics.
use super::retired::{exc, life, pend};
use super::{
    Message,
    lifecycle::{Exception, reovim_discard_current_exception},
};
use crate::allocation::{reovim_xmalloc, reovim_xrealloc, reovim_xstrdup};
use core::{
    ffi::{CStr, c_void},
    ptr,
};
unsafe fn length(s: *const u8) -> usize {
    unsafe { CStr::from_ptr(s.cast()).to_bytes().len() }
}
/// # Safety
/// Native globals, mutable messages and ignore pointer obey cause_errthrow's contract.
pub unsafe extern "C-unwind" fn reovim_cause_errthrow(
    message: *const u8,
    multiline: bool,
    concat: bool,
    severe: bool,
    ignore: *mut bool,
) -> bool {
    unsafe {
        if *life::suppress() {
            return false;
        }
        if *exc::errors() == 0 {
            *exc::cause_abort() = *exc::force_abort();
            *exc::force_abort() = false;
        }
        if ((*exc::try_level() == 0 && !*exc::cause_abort()) || *exc::silent() != 0)
            && !*exc::thrown()
        {
            return false;
        }
        if message == (pend::interrupt_message())() {
            *ignore = true;
            return true;
        }
        *exc::cause_abort() = true;
        if *exc::thrown() {
            if (*(*exc::current()).cast::<Exception>()).kind == 2 {
                *exc::interrupted().cast_mut() = false;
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
                let vim_prefix = *text == b'V'
                    && *text.add(1) == b'i'
                    && *text.add(2) == b'm'
                    && *text.add(3) == b' '
                    && *text.add(4) == b'E';
                (***exc::messages()).throw_message = if vim_prefix
                    && (*text.add(5)).is_ascii_digit()
                    && (*text.add(6)).is_ascii_digit()
                    && (*text.add(7)).is_ascii_digit()
                    && *text.add(8) == b':'
                    && *text.add(9) == b' '
                {
                    text.add(4)
                } else {
                    text
                };
            }
            (*entry).source = (life::source_name())();
            (*entry).source_line = (life::source_line())();
        }
        true
    }
}
/// # Safety
/// Pending throw values are nonnull exceptions; return values and diagnostics follow Native contracts.
pub unsafe extern "C-unwind" fn reovim_report_pending(
    action: i32,
    pending: i32,
    value: *mut c_void,
) {
    unsafe {
        assert!(!value.is_null() || pending & 4 == 0);
        let mut message = (life::text())(match action {
            0 => 8,
            1 => 9,
            _ => 10,
        });
        let text = match pending {
            0 => return,
            16 => c":continue".as_ptr().cast(),
            8 => c":break".as_ptr().cast(),
            32 => c":finish".as_ptr().cast(),
            24 => (pend::return_command())(value).cast_const(),
            _ => {
                if pending & 4 != 0 {
                    (pend::format())(life::io(), life::io_size(), message, (life::text())(11));
                    let n = length(life::io());
                    message = reovim_xmalloc(n + 5).cast();
                    ptr::copy_nonoverlapping(life::io(), message.cast_mut(), n);
                    ptr::copy_nonoverlapping(
                        c": %s".as_ptr().cast::<u8>(),
                        message.cast_mut().add(n),
                        5,
                    );
                    (*value.cast::<Exception>()).value.cast_const()
                } else {
                    (life::text())(if pending & 3 == 3 {
                        12
                    } else if pending & 1 != 0 {
                        13
                    } else {
                        14
                    })
                }
            }
        };
        let saved = reovim_base::editor_globals::msg_silent();
        if reovim_base::editor_globals::debug_break_level() > 0 {
            reovim_base::editor_globals::set_msg_silent(0);
        }
        *life::no_wait() += 1;
        reovim_base::editor_globals::set_msg_scroll(1);
        (life::emit())(message, text);
        (life::puts())(c"\n".as_ptr().cast());
        *life::command_row() = *life::message_row();
        *life::no_wait() -= 1;
        if reovim_base::editor_globals::debug_break_level() > 0 {
            reovim_base::editor_globals::set_msg_silent(saved);
        }
        if pending == 24 {
            reovim_base::allocation::ops::free(text.cast_mut().cast());
        } else if pending & 4 != 0 {
            reovim_base::allocation::ops::free(message.cast_mut().cast());
        }
    }
}
unsafe fn report_action(action: i32, pending: i32, value: *mut c_void) {
    unsafe {
        if *life::verbose() >= 14 || reovim_base::editor_globals::debug_break_level() > 0 {
            if reovim_base::editor_globals::debug_break_level() <= 0 {
                (life::verbose_enter())();
            }
            reovim_report_pending(action, pending, value);
            if reovim_base::editor_globals::debug_break_level() <= 0 {
                (life::verbose_leave())();
            }
        }
    }
}
macro_rules! report_export {
    ($name:ident,$action:expr) => {
        /// # Safety
        /// Pending value and Native diagnostics services follow the original report contract.
        pub unsafe extern "C-unwind" fn $name(pending: i32, value: *mut c_void) {
            unsafe {
                report_action($action, pending, value);
            }
        }
    };
}
report_export!(reovim_report_make_pending, 0);
report_export!(reovim_report_resume_pending, 1);
report_export!(reovim_report_discard_pending, 2);
