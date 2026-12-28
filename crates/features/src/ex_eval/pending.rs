//! Deferred error collection and finally-clause diagnostics.
use super::retired::{exc, source_place};
use super::{
    current_exception,
    lifecycle::{Exception, ExceptionKind, reovim_discard_current_exception},
    messages,
};
use crate::upcalls_l4_eval::reovim_upcall_l4e_x_get_return_cmd as get_return_cmd;
use crate::value::Value;
use core::ffi::CStr;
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

/// Whether the error `message` becomes an exception, or is dropped when `ignore` is set after it.
/// `E_INTERR` is known by its address.
pub(crate) fn reovim_cause_errthrow(
    message: &CStr,
    multiline: bool,
    concat: bool,
    severe: bool,
    ignore: &mut bool,
) -> bool {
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
    if message.as_ptr() == reovim_base::errors::E_INTERR.as_ptr() {
        *ignore = true;
        return true;
    }
    exc::set_cause_abort(true);
    if reovim_base::editor_globals::did_throw() {
        if current_exception().is_some_and(|thrown| thrown.kind() == ExceptionKind::Interrupt) {
            reovim_base::editor_globals::set_got_int(false);
        }
        reovim_discard_current_exception();
    }
    messages::collect(message, multiline, concat, severe, source_place);
    true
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
    let thrown;
    let text = match held {
        Held::Nothing => None,
        Held::Break => Some(c":break"),
        Held::Continue => Some(c":continue"),
        Held::Finish => Some(c":finish"),
        Held::Return(value) => {
            owned = CString::new(get_return_cmd(value)).unwrap_or_default();
            Some(&*owned)
        }
        Held::Exception => {
            thrown = current_exception();
            thrown.as_deref().map(Exception::text)
        }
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
