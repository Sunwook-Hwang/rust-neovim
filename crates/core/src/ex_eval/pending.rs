//! Deferred error collection and finally-clause diagnostics.
use super::{
    Message,
    lifecycle::{Exception, LifecycleHost, reovim_discard_current_exception},
};
use crate::allocation::{reovim_xmalloc, reovim_xrealloc, reovim_xstrdup};
use core::{
    ffi::{CStr, c_void},
    ptr,
};
#[repr(C)]
pub struct PendingHost {
    pub lifecycle: *const LifecycleHost,
    pub interrupt_message: unsafe extern "C" fn() -> *const u8,
    pub errors_throw: unsafe extern "C" fn() -> bool,
    pub return_command: unsafe extern "C-unwind" fn(*mut c_void) -> *mut u8,
    pub format: unsafe extern "C" fn(*mut u8, usize, *const u8, *const u8),
}
unsafe fn length(s: *const u8) -> usize {
    unsafe { CStr::from_ptr(s.cast()).to_bytes().len() }
}
/// # Safety
/// Native globals, mutable messages and ignore pointer obey cause_errthrow's contract.
#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn reovim_cause_errthrow(
    message: *const u8,
    multiline: bool,
    concat: bool,
    severe: bool,
    ignore: *mut bool,
    host: *const PendingHost,
) -> bool {
    unsafe {
        let h = &*host;
        let life = &*h.lifecycle;
        let p = &*life.primitive;
        if *life.suppress {
            return false;
        }
        if *p.errors == 0 {
            *p.cause_abort = *p.force_abort;
            *p.force_abort = false;
        }
        if ((*p.try_level == 0 && !*p.cause_abort) || *p.silent != 0) && !*p.thrown {
            return false;
        }
        if message == (h.interrupt_message)() {
            *ignore = true;
            return true;
        }
        *p.cause_abort = true;
        if *p.thrown {
            if (*(*p.current).cast::<Exception>()).kind == 2 {
                *p.interrupted.cast_mut() = false;
            }
            reovim_discard_current_exception(life);
        }
        if !(h.errors_throw)() {
            return false;
        }
        if !(*p.messages).is_null() {
            let mut list = *p.messages;
            while !(*list).is_null() {
                if (**list).next.is_null() && concat {
                    let old_length = length((**list).message);
                    let added = length(message);
                    (**list).message = reovim_xrealloc(
                        (**list).message.cast(),
                        old_length + added + 1,
                        p.allocation,
                    )
                    .cast();
                    ptr::copy_nonoverlapping(message, (**list).message.add(old_length), added + 1);
                    (**list).throw_message = (**list).message;
                    return true;
                }
                list = ptr::addr_of_mut!((**list).next);
            }
            let entry = reovim_xmalloc(size_of::<Message>(), p.allocation).cast::<Message>();
            (*entry).message = reovim_xstrdup(message, p.allocation);
            (*entry).multiline = multiline;
            (*entry).next = ptr::null_mut();
            (*entry).throw_message = ptr::null_mut();
            *list = entry;
            if list == *p.messages || severe {
                let text = (*entry).message;
                let vim_prefix = *text == b'V'
                    && *text.add(1) == b'i'
                    && *text.add(2) == b'm'
                    && *text.add(3) == b' '
                    && *text.add(4) == b'E';
                (***p.messages).throw_message = if vim_prefix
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
            (*entry).source = (life.source_name)();
            (*entry).source_line = (life.source_line)();
        }
        true
    }
}
/// # Safety
/// Pending throw values are nonnull exceptions; return values and diagnostics follow Native contracts.
#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn reovim_report_pending(
    action: i32,
    pending: i32,
    value: *mut c_void,
    host: *const PendingHost,
) {
    unsafe {
        let h = &*host;
        let life = &*h.lifecycle;
        let p = &*life.primitive;
        assert!(!value.is_null() || pending & 4 == 0);
        let mut message = (life.text)(match action {
            0 => 8,
            1 => 9,
            _ => 10,
        });
        let text = match pending {
            0 => return,
            16 => c":continue".as_ptr().cast(),
            8 => c":break".as_ptr().cast(),
            32 => c":finish".as_ptr().cast(),
            24 => (h.return_command)(value).cast_const(),
            _ => {
                if pending & 4 != 0 {
                    (h.format)(life.io, life.io_size, message, (life.text)(11));
                    let n = length(life.io);
                    message = reovim_xmalloc(n + 5, p.allocation).cast();
                    ptr::copy_nonoverlapping(life.io, message.cast_mut(), n);
                    ptr::copy_nonoverlapping(
                        c": %s".as_ptr().cast::<u8>(),
                        message.cast_mut().add(n),
                        5,
                    );
                    (*value.cast::<Exception>()).value.cast_const()
                } else {
                    (life.text)(if pending & 3 == 3 {
                        12
                    } else if pending & 1 != 0 {
                        13
                    } else {
                        14
                    })
                }
            }
        };
        let saved = *life.silent;
        if *life.debug > 0 {
            *life.silent = 0;
        }
        *life.no_wait += 1;
        *life.scroll = 1;
        (life.emit)(message, text);
        (life.puts)(c"\n".as_ptr().cast());
        *life.command_row = *life.message_row;
        *life.no_wait -= 1;
        if *life.debug > 0 {
            *life.silent = saved;
        }
        if pending == 24 {
            ((*p.allocation).free)(text.cast_mut().cast());
        } else if pending & 4 != 0 {
            ((*p.allocation).free)(message.cast_mut().cast());
        }
    }
}
unsafe fn report_action(action: i32, pending: i32, value: *mut c_void, host: *const PendingHost) {
    unsafe {
        let h = &*host;
        let life = &*h.lifecycle;
        if *life.verbose >= 14 || *life.debug > 0 {
            if *life.debug <= 0 {
                (life.verbose_enter)();
            }
            reovim_report_pending(action, pending, value, h);
            if *life.debug <= 0 {
                (life.verbose_leave)();
            }
        }
    }
}
macro_rules! report_export {
    ($name:ident,$action:expr) => {
        /// # Safety
        /// Pending value and Native diagnostics services follow the original report contract.
        #[unsafe(no_mangle)]
        pub unsafe extern "C-unwind" fn $name(
            pending: i32,
            value: *mut c_void,
            host: *const PendingHost,
        ) {
            unsafe {
                report_action($action, pending, value, host);
            }
        }
    };
}
report_export!(reovim_report_make_pending, 0);
report_export!(reovim_report_resume_pending, 1);
report_export!(reovim_report_discard_pending, 2);
crate::foundations::layout!(
    reovim_ex_pending_host_layout,
    PendingHost {
        lifecycle,
        interrupt_message,
        errors_throw,
        return_command,
        format
    }
);
