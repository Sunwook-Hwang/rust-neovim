//! Deferred error collection and finally-clause diagnostics.
use super::retired::{exc, life, pend};
use super::{Message, lifecycle::reovim_discard_current_exception, with_current_exception};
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
pub(crate) fn reovim_cause_errthrow(
    message: &CStr,
    multiline: bool,
    concat: bool,
    severe: bool,
    ignore: &mut bool,
) -> bool {
    let message: *const u8 = message.as_ptr().cast();
    // SAFETY: `message` is NUL-terminated, and the list of messages is the main thread's own.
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
            if with_current_exception(|thrown| thrown.is_some_and(|thrown| thrown.kind == 2)) {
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
            ((*entry).source, (*entry).source_line) = super::retired::source_place();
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
    /// The current exception.
    Exception,
    Error,
    Interrupt,
    ErrorAndInterrupt,
}
impl Held<'_> {
    /// What the `CSTP_` flags of a conditional name, a `:return` without its value.
    pub fn from_flags(pending: i32) -> Self {
        match pending {
            _ if pending != 24 && pending & 4 != 0 => Self::Exception,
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
/// Where a `:return` comes from.
pub enum Return {
    /// The command itself, with its value when it has one.
    Command(Option<Value>),
    /// The `:finally` clause that it waited for.
    Resumed(Option<Value>),
    /// The function had returned when an error or an exception undid that.
    Again,
}
/// Says under 'verbose' or in the debugger what happens to `held`.
#[inline]
fn report(action: &'static CStr, held: Held<'_>) {
    let debugging = reovim_base::editor_globals::debug_break_level() > 0;
    if debugging || reovim_base::option_values::VERBOSE.get() >= 14 {
        say(action, held, debugging);
    }
}
#[cold]
fn say(action: &'static CStr, held: Held<'_>, debugging: bool) {
    use crate::message::{FormatArg, smsg_fmt};
    if !debugging {
        crate::message::reovim_verbose_enter();
    }
    let owned;
    let text = match held {
        Held::Nothing => None,
        Held::Break => Some(c":break"),
        Held::Continue => Some(c":continue"),
        Held::Finish => Some(c":finish"),
        Held::Return(value) => {
            owned = CString::new(get_return_cmd(value)).unwrap_or_default();
            Some(&*owned)
        }
        Held::Exception => match with_current_exception(|thrown| Some(thrown?.text().to_owned())) {
            Some(value) => {
                owned = value;
                Some(&*owned)
            }
            None => None,
        },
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
        if matches!(held, Held::Exception) {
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
