//! Exception allocation, caught stack and diagnostics on Native-owned storage.
use super::retired::{exc, life};
use super::{Message, reovim_free_msglist};
use crate::allocation::{reovim_xmalloc, reovim_xstrdup};
use core::{
    ffi::{CStr, c_void},
    ptr,
};
#[repr(C)]
pub struct Exception {
    pub kind: i32,
    pub value: *mut u8,
    pub messages: *mut Message,
    pub throw_name: *mut u8,
    pub throw_line: i32,
    pub stacktrace: *mut c_void,
    pub caught: *mut Exception,
}

/// Pure Safe Rust check for Vim's reserved `"Vim"`, `"Vim:..."`, `"Vim(...)"` exception prefixes.
#[inline]
pub(crate) fn is_reserved_vim_exception(bytes: &[u8]) -> bool {
    bytes.starts_with(b"Vim") && matches!(bytes.get(3), None | Some(b':' | b'('))
}

/// Pure Safe Rust formatter for Vim error exceptions (`reovim_get_exception_string`).
/// Formats `"Vim:"` or `"Vim(<cmd>):"` followed by the message, moving a leading
/// `"\"<file>\" E<1..3 digits>:"` filename into the trailing `" (<file>)"` form (capped to
/// 4 bytes matching Native `snprintf(..., 5, " (%s)", ...)`).
pub(crate) fn format_exception_string_bytes(message: &[u8], command: Option<&[u8]>) -> Vec<u8> {
    let cmd = command.filter(|c| !c.is_empty());
    let mut out = Vec::with_capacity(4 + message.len() + cmd.map_or(0, |c| c.len() + 2));
    if let Some(c) = cmd {
        out.extend_from_slice(b"Vim(");
        out.extend_from_slice(c);
        out.extend_from_slice(b"):");
    } else {
        out.extend_from_slice(b"Vim:");
    }
    let mut i = 0usize;
    while i < message.len() {
        let rest = &message[i..];
        let is_error = rest.first() == Some(&b'E')
            && rest.get(1).is_some_and(u8::is_ascii_digit)
            && (rest.get(2) == Some(&b':')
                || (rest.get(2).is_some_and(u8::is_ascii_digit)
                    && (rest.get(3) == Some(&b':')
                        || (rest.get(3).is_some_and(u8::is_ascii_digit)
                            && rest.get(4) == Some(&b':')))));
        if is_error {
            if i == 0 {
                out.extend_from_slice(message);
                return out;
            }
            if message.first() == Some(&b'"')
                && i >= 3
                && message[i - 2] == b'"'
                && message[i - 1] == b' '
            {
                out.extend_from_slice(rest);
                // Native snprintf uses size 5, intentionally retaining at most
                // four output bytes even for a multibyte filename.
                out.extend_from_slice(b" (");
                let file = &message[1..i - 2];
                let copied = file.len().min(2);
                out.extend_from_slice(&file[..copied]);
                if 2 + copied < 4 {
                    out.push(b')');
                }
                return out;
            }
        }
        i += 1;
    }
    out.extend_from_slice(message);
    out
}

fn report(ex: *mut Exception, kind: i32, preserve_io: bool) {
    // SAFETY: `ex` is a live `except_T*` and main-thread verbose/IO globals are valid.
    unsafe {
        if *life::verbose() < 13 && reovim_base::editor_globals::debug_break_level() <= 0 {
            return;
        }
        let silent = reovim_base::editor_globals::msg_silent();
        let saved = if preserve_io {
            reovim_xstrdup(life::io())
        } else {
            ptr::null_mut()
        };
        if reovim_base::editor_globals::debug_break_level() > 0 {
            reovim_base::editor_globals::set_msg_silent(0);
        } else {
            (life::verbose_enter())();
        }
        *life::no_wait() += 1;
        if reovim_base::editor_globals::debug_break_level() > 0 || **life::verbose_file() == 0 {
            reovim_base::editor_globals::set_msg_scroll(1);
        }
        (life::emit())((life::text())(kind), (*ex).value);
        (life::puts())(c"\n".as_ptr().cast());
        if reovim_base::editor_globals::debug_break_level() > 0 || **life::verbose_file() == 0 {
            *life::command_row() = *life::message_row();
        }
        *life::no_wait() -= 1;
        if reovim_base::editor_globals::debug_break_level() > 0 {
            reovim_base::editor_globals::set_msg_silent(silent);
        } else {
            (life::verbose_leave())();
        }
        if preserve_io {
            let saved_bytes = CStr::from_ptr(saved.cast()).to_bytes();
            let n = saved_bytes.len().min(life::io_size() - 1);
            ptr::copy_nonoverlapping(saved, life::io(), n);
            *life::io().add(n) = 0;
            reovim_base::allocation::ops::free(saved.cast());
        }
    }
}
/// # Safety
/// Inputs and message mutation permissions follow get_exception_string's Native contract.
pub unsafe extern "C-unwind" fn reovim_get_exception_string(
    value: *mut c_void,
    kind: i32,
    command: *const u8,
    should_free: *mut bool,
) -> *mut u8 {
    // SAFETY: `value` is a live `Message*` when `kind == 1`, `command` is NULL or NUL-terminated,
    // and `should_free` is writable.
    unsafe {
        if kind != 1 {
            *should_free = false;
            return value.cast();
        }
        *should_free = true;
        let message = (*value.cast::<Message>()).throw_message;
        let msg_bytes = CStr::from_ptr(message.cast()).to_bytes();
        let cmd_bytes = if command.is_null() {
            None
        } else {
            Some(CStr::from_ptr(command.cast()).to_bytes())
        };
        let formatted = format_exception_string_bytes(msg_bytes, cmd_bytes);
        let result = reovim_xmalloc(formatted.len() + 1).cast::<u8>();
        ptr::copy_nonoverlapping(formatted.as_ptr(), result, formatted.len());
        *result.add(formatted.len()) = 0;
        result
    }
}
/// # Safety
/// Exception storage and services follow the original throw_exception contract.
pub unsafe extern "C-unwind" fn reovim_throw_exception(
    value: *mut c_void,
    kind: i32,
    command: *const u8,
) -> i32 {
    // SAFETY: `value` is a valid NUL-terminated string when `kind == 0`, or a `Message*` when `kind == 1`.
    unsafe {
        if kind == 0 && is_reserved_vim_exception(CStr::from_ptr(value.cast()).to_bytes()) {
            (life::error())((life::text())(5));
            *exc::current() = ptr::null_mut();
            return 0;
        }
        let ex = reovim_xmalloc(size_of::<Exception>()).cast::<Exception>();
        if kind == 1 {
            (*ex).messages = value.cast();
        }
        let mut owned = false;
        (*ex).value = reovim_get_exception_string(value, kind, command, &mut owned);
        if (*ex).value.is_null() && owned {
            reovim_base::allocation::ops::free(ex.cast());
            *life::suppress() = true;
            (life::error())((life::text())(6));
            *exc::current() = ptr::null_mut();
            return 0;
        }
        (*ex).kind = kind;
        if kind == 1 && !(*value.cast::<Message>()).source.is_null() {
            let entry = value.cast::<Message>();
            (*ex).throw_name = (*entry).source;
            (*entry).source = ptr::null_mut();
            (*ex).throw_line = (*entry).source_line;
        } else {
            (*ex).throw_name = (life::source_name())();
            if (*ex).throw_name.is_null() {
                (*ex).throw_name = reovim_xstrdup(c"".as_ptr().cast());
            }
            (*ex).throw_line = (life::source_line())();
        }
        (*ex).stacktrace = (life::stacktrace())();
        (life::list_ref())((*ex).stacktrace);
        report(ex, 0, false);
        *exc::current() = ex.cast();
        1
    }
}
/// # Safety
/// Exception and owned fields are valid until the original discard points.
pub unsafe extern "C-unwind" fn reovim_discard_exception(ex: *mut Exception, finished: bool) {
    unsafe {
        if *exc::current() == ex.cast() {
            *exc::current() = ptr::null_mut();
        }
        if ex.is_null() {
            (life::internal_error())(c"discard_exception()".as_ptr().cast());
            return;
        }
        report(ex, if finished { 1 } else { 2 }, true);
        if (*ex).kind != 2 {
            reovim_base::allocation::ops::free((*ex).value.cast());
        }
        if (*ex).kind == 1 {
            reovim_free_msglist((*ex).messages);
        }
        reovim_base::allocation::ops::free((*ex).throw_name.cast());
        (life::list_unref())((*ex).stacktrace);
        reovim_base::allocation::ops::free(ex.cast());
    }
}
/// Discards the currently active exception, if any, and clears throw flags.
pub extern "C-unwind" fn reovim_discard_current_exception() {
    // SAFETY: Editor-thread exception globals are valid for the lifetime of the editor.
    unsafe {
        if !(*exc::current()).is_null() {
            reovim_discard_exception((*exc::current()).cast(), false);
        }
        *exc::thrown() = false;
        reovim_base::editor_globals::set_need_rethrow(false);
    }
}
fn throwpoint(ex: *mut Exception) {
    // SAFETY: `ex` is a live `except_T*` with a NUL-terminated `throw_name`.
    unsafe {
        if *(*ex).throw_name != 0 {
            let n = (life::format_point())(
                life::io(),
                life::io_size(),
                (life::text())(if (*ex).throw_line != 0 { 3 } else { 4 }),
                (*ex).throw_name,
                i64::from((*ex).throw_line),
            );
            (life::set_string())(1, life::io(), n as isize);
        } else {
            (life::set_string())(1, ptr::null(), -1);
        }
    }
}
/// # Safety
/// Exception/caught stack and Native variable setters obey the original contract.
pub unsafe extern "C-unwind" fn reovim_catch_exception(ex: *mut Exception) {
    unsafe {
        (*ex).caught = *life::caught();
        *life::caught() = ex;
        (life::set_string())(0, (*ex).value, -1);
        (life::set_list())((*ex).stacktrace);
        throwpoint(ex);
        report(ex, 7, false);
    }
}
/// # Safety
/// Caught stack is nonempty and exception ownership follows finish_exception.
pub unsafe extern "C-unwind" fn reovim_finish_exception(ex: *mut Exception) {
    unsafe {
        if ex != *life::caught() {
            (life::internal_error())(c"finish_exception()".as_ptr().cast());
        }
        *life::caught() = (**life::caught()).caught;
        if !(*life::caught()).is_null() {
            (life::set_string())(0, (**life::caught()).value, -1);
            (life::set_list())((**life::caught()).stacktrace);
            throwpoint(*life::caught());
        } else {
            (life::set_string())(0, ptr::null(), -1);
            (life::set_string())(1, ptr::null(), -1);
            (life::set_list())(ptr::null_mut());
        }
        reovim_discard_exception(ex, true);
    }
}
/// # Safety
/// Native pending messages and conditional stack follow do_errthrow.
pub unsafe extern "C-unwind" fn reovim_do_errthrow(stack: *mut c_void, command: *const u8) {
    unsafe {
        if exc::get_cause_abort() {
            exc::set_cause_abort(false);
            *exc::force_abort() = true;
        }
        if (*exc::messages()).is_null() || (**exc::messages()).is_null() {
            return;
        }
        if reovim_throw_exception((**exc::messages()).cast(), 1, command) == 0 {
            reovim_free_msglist(**exc::messages());
        } else if !stack.is_null() {
            (life::do_throw())(stack);
        } else {
            reovim_base::editor_globals::set_need_rethrow(true);
        }
        **exc::messages() = ptr::null_mut();
    }
}
/// # Safety
/// Native interrupt/exception/conditional state follows do_intthrow.
pub unsafe extern "C-unwind" fn reovim_do_intthrow(stack: *mut c_void) -> bool {
    unsafe {
        if !*exc::interrupted() || (*exc::try_level() == 0 && !*exc::thrown()) {
            return false;
        }
        if !(life::interrupt_throws())() {
            if *exc::thrown() {
                reovim_discard_current_exception();
            }
            return true;
        }
        if *exc::thrown() {
            if (*(*exc::current()).cast::<Exception>()).kind == 2 {
                return false;
            }
            reovim_discard_current_exception();
        }
        if reovim_throw_exception(c"Vim:Interrupt".as_ptr().cast_mut().cast(), 2, ptr::null()) != 0
        {
            (life::do_throw())(stack);
        }
        true
    }
}

#[cfg(test)]
mod exception_safe_tests {
    use super::{format_exception_string_bytes, is_reserved_vim_exception};

    #[test]
    fn reserved_vim_exception_matches_exact_prefixes() {
        assert!(is_reserved_vim_exception(b"Vim"));
        assert!(is_reserved_vim_exception(b"Vim:E123"));
        assert!(is_reserved_vim_exception(b"Vim(edit):E1"));
        assert!(!is_reserved_vim_exception(b"Vimmer"));
        assert!(!is_reserved_vim_exception(b"Vi"));
    }

    #[test]
    fn format_exception_string_handles_plain_command_and_quoted_file() {
        assert_eq!(
            format_exception_string_bytes(b"E492: Not an editor command", None),
            b"Vim:E492: Not an editor command"
        );
        assert_eq!(
            format_exception_string_bytes(b"E484: Can't open file", Some(b"source")),
            b"Vim(source):E484: Can't open file"
        );
        assert_eq!(
            format_exception_string_bytes(b"\"a\" E12: bad", Some(b"edit")),
            b"Vim(edit):E12: bad (a)"
        );
        assert_eq!(
            format_exception_string_bytes(b"\"foo.txt\" E123: bad", None),
            b"Vim:E123: bad (fo"
        );
    }
}
