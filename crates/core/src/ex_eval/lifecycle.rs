//! Exception allocation, caught stack and diagnostics on Native-owned storage.
use super::{ExceptionHost, Message, reovim_free_msglist};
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
#[repr(C)]
pub struct LifecycleHost {
    pub primitive: *const ExceptionHost,
    pub caught: *mut *mut Exception,
    pub verbose: *const i64,
    pub debug: *const i32,
    pub silent: *mut i32,
    pub no_wait: *mut i32,
    pub scroll: *mut i32,
    pub command_row: *mut i32,
    pub message_row: *const i32,
    pub verbose_file: *const *const u8,
    pub io: *mut u8,
    pub io_size: usize,
    pub suppress: *mut bool,
    pub source_name: unsafe extern "C-unwind" fn() -> *mut u8,
    pub source_line: unsafe extern "C" fn() -> i32,
    pub stacktrace: unsafe extern "C-unwind" fn() -> *mut c_void,
    pub list_ref: unsafe extern "C" fn(*mut c_void),
    pub list_unref: unsafe extern "C-unwind" fn(*mut c_void),
    pub set_string: unsafe extern "C-unwind" fn(i32, *const u8, isize),
    pub set_list: unsafe extern "C-unwind" fn(*mut c_void),
    pub format_point: unsafe extern "C" fn(*mut u8, usize, *const u8, *const u8, i64) -> usize,
    pub text: unsafe extern "C" fn(i32) -> *const u8,
    pub emit: unsafe extern "C-unwind" fn(*const u8, *const u8),
    pub puts: unsafe extern "C-unwind" fn(*const u8),
    pub verbose_enter: unsafe extern "C-unwind" fn(),
    pub verbose_leave: unsafe extern "C-unwind" fn(),
    pub internal_error: unsafe extern "C-unwind" fn(*const u8),
    pub error: unsafe extern "C-unwind" fn(*const u8),
    pub do_throw: unsafe extern "C-unwind" fn(*mut c_void),
    pub interrupt_throws: unsafe extern "C" fn() -> bool,
}
unsafe fn length(s: *const u8) -> usize {
    unsafe { CStr::from_ptr(s.cast()).to_bytes().len() }
}
unsafe fn copy_z(source: *const u8, dest: *mut u8) {
    unsafe {
        ptr::copy_nonoverlapping(source, dest, length(source) + 1);
    }
}
unsafe fn report(ex: *mut Exception, kind: i32, preserve_io: bool, h: &LifecycleHost) {
    unsafe {
        if *h.verbose < 13 && *h.debug <= 0 {
            return;
        }
        let silent = *h.silent;
        let allocation = (*h.primitive).allocation;
        let saved = if preserve_io {
            reovim_xstrdup(h.io, allocation)
        } else {
            ptr::null_mut()
        };
        if *h.debug > 0 {
            *h.silent = 0;
        } else {
            (h.verbose_enter)();
        }
        *h.no_wait += 1;
        if *h.debug > 0 || **h.verbose_file == 0 {
            *h.scroll = 1;
        }
        (h.emit)((h.text)(kind), (*ex).value);
        (h.puts)(c"\n".as_ptr().cast());
        if *h.debug > 0 || **h.verbose_file == 0 {
            *h.command_row = *h.message_row;
        }
        *h.no_wait -= 1;
        if *h.debug > 0 {
            *h.silent = silent;
        } else {
            (h.verbose_leave)();
        }
        if preserve_io {
            let n = length(saved).min(h.io_size - 1);
            ptr::copy_nonoverlapping(saved, h.io, n);
            *h.io.add(n) = 0;
            ((*allocation).free)(saved.cast());
        }
    }
}
/// # Safety
/// Inputs and message mutation permissions follow get_exception_string's Native contract.
#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn reovim_get_exception_string(
    value: *mut c_void,
    kind: i32,
    command: *const u8,
    should_free: *mut bool,
    host: *const LifecycleHost,
) -> *mut u8 {
    unsafe {
        let h = &*host;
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
            (*h.primitive).allocation,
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
#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn reovim_throw_exception(
    value: *mut c_void,
    kind: i32,
    command: *const u8,
    host: *const LifecycleHost,
) -> i32 {
    unsafe {
        let h = &*host;
        let p = &*h.primitive;
        let s = value.cast::<u8>();
        if kind == 0
            && *s == b'V'
            && *s.add(1) == b'i'
            && *s.add(2) == b'm'
            && matches!(*s.add(3), 0 | b':' | b'(')
        {
            (h.error)((h.text)(5));
            *p.current = ptr::null_mut();
            return 0;
        }
        let ex = reovim_xmalloc(size_of::<Exception>(), p.allocation).cast::<Exception>();
        if kind == 1 {
            (*ex).messages = value.cast();
        }
        let mut owned = false;
        (*ex).value = reovim_get_exception_string(value, kind, command, &mut owned, h);
        if (*ex).value.is_null() && owned {
            ((*p.allocation).free)(ex.cast());
            *h.suppress = true;
            (h.error)((h.text)(6));
            *p.current = ptr::null_mut();
            return 0;
        }
        (*ex).kind = kind;
        if kind == 1 && !(*value.cast::<Message>()).source.is_null() {
            let entry = value.cast::<Message>();
            (*ex).throw_name = (*entry).source;
            (*entry).source = ptr::null_mut();
            (*ex).throw_line = (*entry).source_line;
        } else {
            (*ex).throw_name = (h.source_name)();
            if (*ex).throw_name.is_null() {
                (*ex).throw_name = reovim_xstrdup(c"".as_ptr().cast(), p.allocation);
            }
            (*ex).throw_line = (h.source_line)();
        }
        (*ex).stacktrace = (h.stacktrace)();
        (h.list_ref)((*ex).stacktrace);
        report(ex, 0, false, h);
        *p.current = ex.cast();
        1
    }
}
/// # Safety
/// Exception and owned fields are valid until the original discard points.
#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn reovim_discard_exception(
    ex: *mut Exception,
    finished: bool,
    host: *const LifecycleHost,
) {
    unsafe {
        let h = &*host;
        let p = &*h.primitive;
        if *p.current == ex.cast() {
            *p.current = ptr::null_mut();
        }
        if ex.is_null() {
            (h.internal_error)(c"discard_exception()".as_ptr().cast());
            return;
        }
        report(ex, if finished { 1 } else { 2 }, true, h);
        if (*ex).kind != 2 {
            ((*p.allocation).free)((*ex).value.cast());
        }
        if (*ex).kind == 1 {
            reovim_free_msglist((*ex).messages, p);
        }
        ((*p.allocation).free)((*ex).throw_name.cast());
        (h.list_unref)((*ex).stacktrace);
        ((*p.allocation).free)(ex.cast());
    }
}
/// # Safety
/// Native current exception and global slots obey the original contract.
#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn reovim_discard_current_exception(host: *const LifecycleHost) {
    unsafe {
        let h = &*host;
        let p = &*h.primitive;
        if !(*p.current).is_null() {
            reovim_discard_exception((*p.current).cast(), false, h);
        }
        *p.thrown = false;
        *p.rethrow = false;
    }
}
unsafe fn throwpoint(ex: *mut Exception, h: &LifecycleHost) {
    unsafe {
        if *(*ex).throw_name != 0 {
            let n = (h.format_point)(
                h.io,
                h.io_size,
                (h.text)(if (*ex).throw_line != 0 { 3 } else { 4 }),
                (*ex).throw_name,
                i64::from((*ex).throw_line),
            );
            (h.set_string)(1, h.io, n as isize);
        } else {
            (h.set_string)(1, ptr::null(), -1);
        }
    }
}
/// # Safety
/// Exception/caught stack and Native variable setters obey the original contract.
#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn reovim_catch_exception(
    ex: *mut Exception,
    host: *const LifecycleHost,
) {
    unsafe {
        let h = &*host;
        (*ex).caught = *h.caught;
        *h.caught = ex;
        (h.set_string)(0, (*ex).value, -1);
        (h.set_list)((*ex).stacktrace);
        throwpoint(ex, h);
        report(ex, 7, false, h);
    }
}
/// # Safety
/// Caught stack is nonempty and exception ownership follows finish_exception.
#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn reovim_finish_exception(
    ex: *mut Exception,
    host: *const LifecycleHost,
) {
    unsafe {
        let h = &*host;
        if ex != *h.caught {
            (h.internal_error)(c"finish_exception()".as_ptr().cast());
        }
        *h.caught = (**h.caught).caught;
        if !(*h.caught).is_null() {
            (h.set_string)(0, (**h.caught).value, -1);
            (h.set_list)((**h.caught).stacktrace);
            throwpoint(*h.caught, h);
        } else {
            (h.set_string)(0, ptr::null(), -1);
            (h.set_string)(1, ptr::null(), -1);
            (h.set_list)(ptr::null_mut());
        }
        reovim_discard_exception(ex, true, h);
    }
}
/// # Safety
/// Native pending messages and conditional stack follow do_errthrow.
#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn reovim_do_errthrow(
    stack: *mut c_void,
    command: *const u8,
    host: *const LifecycleHost,
) {
    unsafe {
        let h = &*host;
        let p = &*h.primitive;
        if *p.cause_abort {
            *p.cause_abort = false;
            *p.force_abort = true;
        }
        if (*p.messages).is_null() || (**p.messages).is_null() {
            return;
        }
        if reovim_throw_exception((**p.messages).cast(), 1, command, h) == 0 {
            reovim_free_msglist(**p.messages, p);
        } else if !stack.is_null() {
            (h.do_throw)(stack);
        } else {
            *p.rethrow = true;
        }
        **p.messages = ptr::null_mut();
    }
}
/// # Safety
/// Native interrupt/exception/conditional state follows do_intthrow.
#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn reovim_do_intthrow(
    stack: *mut c_void,
    host: *const LifecycleHost,
) -> bool {
    unsafe {
        let h = &*host;
        let p = &*h.primitive;
        if !*p.interrupted || (*p.try_level == 0 && !*p.thrown) {
            return false;
        }
        if !(h.interrupt_throws)() {
            if *p.thrown {
                reovim_discard_current_exception(h);
            }
            return true;
        }
        if *p.thrown {
            if (*(*p.current).cast::<Exception>()).kind == 2 {
                return false;
            }
            reovim_discard_current_exception(h);
        }
        if reovim_throw_exception(
            c"Vim:Interrupt".as_ptr().cast_mut().cast(),
            2,
            ptr::null(),
            h,
        ) != 0
        {
            (h.do_throw)(stack);
        }
        true
    }
}
crate::foundations::layout!(
    reovim_ex_lifecycle_host_layout,
    LifecycleHost {
        primitive,
        caught,
        verbose,
        debug,
        silent,
        no_wait,
        scroll,
        command_row,
        message_row,
        verbose_file,
        io,
        io_size,
        suppress,
        source_name,
        source_line,
        stacktrace,
        list_ref,
        list_unref,
        set_string,
        set_list,
        format_point,
        text,
        emit,
        puts,
        verbose_enter,
        verbose_leave,
        internal_error,
        error,
        do_throw,
        interrupt_throws
    }
);
crate::foundations::layout!(
    reovim_ex_exception_layout,
    Exception {
        kind,
        value,
        messages,
        throw_name,
        throw_line,
        stacktrace,
        caught
    }
);
