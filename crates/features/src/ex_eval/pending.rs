//! Deferred error collection and finally-clause diagnostics.
use super::retired::{exc, life, pend};
use super::{
    Message,
    lifecycle::{Exception, reovim_discard_current_exception},
};
use crate::allocation::{reovim_xmalloc, reovim_xrealloc, reovim_xstrdup};
use crate::garray::string_len as length;
use crate::upcalls_l4_eval::reovim_upcall_l4e_x_get_return_cmd as get_return_cmd;
use crate::value::Value;
use core::{ffi::CStr, ptr};
use std::ffi::CString;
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
/// What a `:finally` clause holds back until it ends.
#[derive(Clone, Copy)]
pub enum Held<'a> {
    Nothing,
    Break,
    Continue,
    Finish,
    /// A `:return` and its value.
    Return(Option<&'a Value>),
    /// An exception and its value.
    Exception(&'a CStr),
    Error,
    Interrupt,
    ErrorAndInterrupt,
}
impl Held<'_> {
    /// The `CSTP_` flags of a conditional that holds no value.
    ///
    /// # Panics
    /// When `pending` names an exception.
    pub fn without_value(pending: i32) -> Self {
        assert!(pending & 4 == 0, "an exception has a value");
        match pending {
            0 => Self::Nothing,
            8 => Self::Break,
            16 => Self::Continue,
            24 => Self::Return(None),
            32 => Self::Finish,
            _ if pending & 3 == 3 => Self::ErrorAndInterrupt,
            _ if pending & 1 != 0 => Self::Error,
            _ => Self::Interrupt,
        }
    }
}
/// Says under 'verbose' or in the debugger what happens to `held`.
#[inline]
fn report(action: &'static CStr, held: Held<'_>) {
    let debugging = reovim_base::editor_globals::debug_break_level() > 0;
    if debugging || reovim_base::option_values::VERBOSE.get() >= 14 {
        say(action, held, debugging);
    }
}
/// As `report`, for the flags of a conditional whose exception, if it holds one, is the current one.
#[cold]
fn report_flags(action: &'static CStr, pending: i32) {
    if pending & 4 == 0 {
        return report(action, Held::without_value(pending));
    }
    // SAFETY: the current exception is null or live, and so is its NUL-terminated value; reporting it
    // does not end it.
    let value = unsafe {
        (*exc::current())
            .cast::<Exception>()
            .as_ref()
            .map(|exception| CStr::from_ptr(exception.value.cast()))
    };
    report(
        action,
        Held::Exception(value.expect("a pending exception is the current one")),
    );
}
#[cold]
fn say(action: &'static CStr, held: Held<'_>, debugging: bool) {
    use crate::message::{FormatArg, smsg_fmt};
    if !debugging {
        crate::message::reovim_verbose_enter();
    }
    let returned;
    let text = match held {
        Held::Nothing => None,
        Held::Break => Some(c":break"),
        Held::Continue => Some(c":continue"),
        Held::Finish => Some(c":finish"),
        Held::Return(value) => {
            returned = CString::new(get_return_cmd(value)).unwrap_or_default();
            Some(&*returned)
        }
        Held::Exception(value) => Some(value),
        Held::Error => Some(c"Error"),
        Held::Interrupt => Some(c"Interrupt"),
        Held::ErrorAndInterrupt => Some(c"Error and interrupt"),
    };
    if let Some(text) = text {
        let saved = reovim_base::editor_globals::msg_silent();
        if debugging {
            reovim_base::editor_globals::set_msg_silent(0);
        }
        reovim_base::editor_globals::adjust_no_wait_return(1);
        reovim_base::editor_globals::set_msg_scroll(1);
        let (text, action) = (FormatArg::Str(text), FormatArg::Str(action));
        if matches!(held, Held::Exception(_)) {
            smsg_fmt(0, c"Exception %s: %s", &[action, text]);
        } else {
            smsg_fmt(0, c"%s %s", &[text, action]);
        }
        crate::message::msg_puts_bytes(b"\n");
        reovim_base::editor_globals::set_cmdline_row(reovim_base::editor_globals::msg_row());
        reovim_base::editor_globals::adjust_no_wait_return(-1);
        if debugging {
            reovim_base::editor_globals::set_msg_silent(saved);
        }
    }
    if !debugging {
        crate::message::reovim_verbose_leave();
    }
}
pub fn reovim_report_make_pending(held: Held<'_>) {
    report(c"made pending", held);
}
pub fn report_make_pending_flags(pending: i32) {
    report_flags(c"made pending", pending);
}
pub(crate) fn report_resume_pending_flags(pending: i32) {
    report_flags(c"resumed", pending);
}
pub(crate) fn reovim_report_resume_pending(held: Held<'_>) {
    report(c"resumed", held);
}
pub(crate) fn reovim_report_discard_pending(held: Held<'_>) {
    report(c"discarded", held);
}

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
