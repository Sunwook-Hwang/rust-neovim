//! Exception allocation, caught stack and diagnostics on Native-owned storage.
use super::retired::{exc, life};
use super::{Message, reovim_free_msglist};
use crate::allocation::{reovim_xmalloc, reovim_xstrdup, reovim_xstrnsave};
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
unsafe fn length(s: *const u8) -> usize {
    unsafe { CStr::from_ptr(s.cast()).to_bytes().len() }
}
unsafe fn copy_z(source: *const u8, dest: *mut u8) {
    unsafe {
        ptr::copy_nonoverlapping(source, dest, length(source) + 1);
    }
}
unsafe fn report(ex: *mut Exception, kind: i32, preserve_io: bool) {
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
            let n = length(saved).min(life::io_size() - 1);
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
    unsafe {
        if kind != 1 {
            *should_free = false;
            return value.cast();
        }
        *should_free = true;
        let message = (*value.cast::<Message>()).throw_message;
        let command_length = if command.is_null() {
            0
        } else {
            length(command)
        };
        let message_length = length(message);
        let total = 4
            + message_length
            + if command_length == 0 {
                0
            } else {
                command_length + 2
            };
        let result = reovim_xstrnsave(
            if command_length == 0 {
                c"Vim:"
            } else {
                c"Vim("
            }
            .as_ptr()
            .cast(),
            total,
        );
        let val = if command_length == 0 {
            result.add(4)
        } else {
            copy_z(command, result.add(4));
            copy_z(c"):".as_ptr().cast(), result.add(4 + command_length));
            result.add(6 + command_length)
        };
        let mut p = message;
        loop {
            let is_error = *p == b'E'
                && (*p.add(1)).is_ascii_digit()
                && (*p.add(2) == b':'
                    || ((*p.add(2)).is_ascii_digit()
                        && (*p.add(3) == b':'
                            || ((*p.add(3)).is_ascii_digit() && *p.add(4) == b':'))));
            if *p == 0 || is_error {
                if *p == 0 || p == message {
                    ptr::copy_nonoverlapping(message, val, message_length + 1);
                } else {
                    if *message != b'"'
                        || p.offset_from(message) < 3
                        || *p.sub(2) != b'"'
                        || *p.sub(1) != b' '
                    {
                        p = p.add(1);
                        continue;
                    }
                    let remaining = message_length - p.offset_from(message) as usize;
                    ptr::copy_nonoverlapping(p, val, remaining + 1);
                    *p.sub(2) = 0;
                    // Native snprintf uses size 5, intentionally retaining at most
                    // four output bytes even for a multibyte filename.
                    let tail = val.add(remaining);
                    *tail = b' ';
                    *tail.add(1) = b'(';
                    let file_length = p.offset_from(message) as usize - 3;
                    let copied = file_length.min(2);
                    ptr::copy_nonoverlapping(message.add(1), tail.add(2), copied);
                    let end = 2 + copied;
                    if end < 4 {
                        *tail.add(end) = b')';
                        *tail.add(end + 1) = 0;
                    } else {
                        *tail.add(4) = 0;
                    }
                    *p.sub(2) = b'"';
                }
                break;
            }
            p = p.add(1);
        }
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
    unsafe {
        let s = value.cast::<u8>();
        if kind == 0
            && *s == b'V'
            && *s.add(1) == b'i'
            && *s.add(2) == b'm'
            && matches!(*s.add(3), 0 | b':' | b'(')
        {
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
/// # Safety
/// Native current exception and global slots obey the original contract.
pub unsafe extern "C-unwind" fn reovim_discard_current_exception() {
    unsafe {
        if !(*exc::current()).is_null() {
            reovim_discard_exception((*exc::current()).cast(), false);
        }
        *exc::thrown() = false;
        reovim_base::editor_globals::set_need_rethrow(false);
    }
}
unsafe fn throwpoint(ex: *mut Exception) {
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
        if *exc::cause_abort() {
            *exc::cause_abort() = false;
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
