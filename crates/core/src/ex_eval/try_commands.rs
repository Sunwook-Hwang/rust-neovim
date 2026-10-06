//! Try/catch/finally state transitions compose the existing exception kernels.
use super::{
    cleanup::{reovim_cleanup_conditionals, reovim_do_throw},
    commands::{CommandHost, error, field, reovim_ex_break, reovim_ex_continue, stack},
    lifecycle::{
        Exception, reovim_catch_exception, reovim_discard_current_exception, reovim_do_intthrow,
    },
    pending::{reovim_report_discard_pending, reovim_report_resume_pending},
    reovim_discard_pending_return, reovim_get_end_emsg, reovim_rewind_conditionals,
};
use core::{ffi::c_void, ptr};
#[repr(C)]
pub struct TryHost {
    pub commands: *const CommandHost,
    pub next_offset: usize,
    pub cpoptions: *mut *mut u8,
    pub empty_option: *mut u8,
    pub errors_off: *mut i32,
    pub next_command: unsafe extern "C" fn(*const u8) -> *mut u8,
    pub skip_pattern: unsafe extern "C-unwind" fn(*mut u8, i32, i32) -> *mut u8,
    pub compile: unsafe extern "C-unwind" fn(*mut u8, i32) -> *mut c_void,
    pub matches: unsafe extern "C-unwind" fn(*mut *mut c_void, *mut u8) -> bool,
    pub free_pattern: unsafe extern "C" fn(*mut c_void),
    pub diagnostic: unsafe extern "C-unwind" fn(i32, *mut u8),
    pub return_value: unsafe extern "C-unwind" fn(*mut c_void, *mut c_void),
    pub finish: unsafe extern "C-unwind" fn(*mut c_void),
}
/// # Safety
/// Native Ex arguments, state and regex callbacks must obey ex_catch's contracts.
#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn reovim_ex_catch(e: *mut c_void, host: *const TryHost) {
    unsafe {
        let h = &*host;
        let c = &*h.commands;
        let s = stack(e, c);
        let life = &*(*(*c.cleanup).pending).lifecycle;
        let p = &*life.primitive;
        let mut index = 0;
        let mut give_up = false;
        let mut skipped = false;
        if (*s).try_level <= 0 || (*s).index < 0 {
            error(e, 19, c);
            give_up = true;
        } else {
            if (*s).flags[(*s).index as usize] & 256 == 0 {
                *field::<*const u8>(e, 3, c) = reovim_get_end_emsg(s.cast(), p);
                skipped = true;
            }
            index = (*s).index;
            while index > 0 && (*s).flags[index as usize] & 256 == 0 {
                index -= 1;
            }
            if (*s).flags[index as usize] & 512 != 0 {
                error(e, 20, c);
                give_up = true;
            } else {
                reovim_rewind_conditionals(
                    s.cast(),
                    index,
                    24,
                    ptr::addr_of_mut!((*s).loop_level),
                    p,
                );
            }
        }
        let argument = *field::<*mut u8>(e, 0, c);
        let pattern;
        let end;
        let next = e.cast::<u8>().add(h.next_offset).cast::<*mut u8>();
        if crate::completion::user::reovim_ends_excmd(i32::from(*argument as i8)) != 0 {
            pattern = c".*".as_ptr().cast_mut().cast::<u8>();
            end = ptr::null_mut();
            *next = (h.next_command)(*field(e, 0, c));
        } else {
            pattern = argument.add(1);
            end = (h.skip_pattern)(pattern, i32::from(*argument as i8), 1);
            if end.is_null() {
                give_up = true;
            }
        }
        if !give_up {
            let mut caught = false;
            if !*p.thrown || (*s).flags[index as usize] & 1 == 0 {
                skipped = true;
            }
            if !skipped
                && (*s).flags[index as usize] & 2048 != 0
                && (*s).flags[index as usize] & 4096 == 0
            {
                if !end.is_null() && *end != 0 {
                    let mut after = end.add(1);
                    while matches!(*after, b' ' | b'\t') {
                        after = after.add(1);
                    }
                    if crate::completion::user::reovim_ends_excmd(i32::from(*after as i8)) == 0 {
                        (h.diagnostic)(0, end);
                        return;
                    }
                }
                if !(c.debug)(e) || !reovim_do_intthrow(s.cast(), life) {
                    let mut saved = 0;
                    if !end.is_null() {
                        saved = *end;
                        *end = 0;
                    }
                    let saved_cpo = *h.cpoptions;
                    *h.cpoptions = h.empty_option;
                    *h.errors_off += 1;
                    let mut program = (h.compile)(pattern, 3);
                    *h.errors_off -= 1;
                    if !end.is_null() {
                        *end = saved;
                    }
                    *h.cpoptions = saved_cpo;
                    if program.is_null() {
                        (h.diagnostic)(1, pattern);
                    } else {
                        let interrupted = *p.interrupted;
                        *p.interrupted.cast_mut() = false;
                        caught =
                            (h.matches)(&mut program, (*(*p.current).cast::<Exception>()).value);
                        *p.interrupted.cast_mut() |= interrupted;
                        (h.free_pattern)(program);
                    }
                }
            }
            if caught {
                (*s).flags[index as usize] |= 2 | 4096;
                *p.errors = 0;
                *p.interrupted.cast_mut() = false;
                *p.thrown = false;
                reovim_catch_exception((*s).values[index as usize].cast(), life);
                if (*s).values[(*s).index as usize] != *p.current {
                    (life.internal_error)(c"ex_catch()".as_ptr().cast());
                }
            } else {
                reovim_cleanup_conditionals(s, 256, 1, c.cleanup);
            }
        }
        if !end.is_null() {
            *next = (h.next_command)(end);
        }
    }
}
/// # Safety
/// Command and exception state must obey ex_finally's Native ownership contracts.
#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn reovim_ex_finally(e: *mut c_void, host: *const TryHost) {
    unsafe {
        let h = &*host;
        let c = &*h.commands;
        let s = stack(e, c);
        let pending_host = &*(*c.cleanup).pending;
        let life = &*pending_host.lifecycle;
        let p = &*life.primitive;
        let mut index = (*s).index;
        let mut pending = 0;
        while index >= 0 && (*s).flags[index as usize] & 256 == 0 {
            index -= 1;
        }
        if (*s).try_level <= 0 || index < 0 {
            error(e, 17, c);
            return;
        }
        if (*s).flags[(*s).index as usize] & 256 == 0 {
            *field::<*const u8>(e, 3, c) = reovim_get_end_emsg(s.cast(), p);
            pending = 1;
        }
        if (*s).flags[index as usize] & 512 != 0 {
            error(e, 18, c);
            return;
        }
        reovim_rewind_conditionals(s.cast(), index, 24, ptr::addr_of_mut!((*s).loop_level), p);
        if (*s).flags[(*s).index as usize] & 1 != 0 {
            if (c.debug)(e) {
                reovim_do_intthrow(s.cast(), life);
            }
            reovim_cleanup_conditionals(s, 256, 0, c.cleanup);
            if pending == 1 || *p.errors != 0 || *p.interrupted || *p.thrown {
                if (*s).pending[(*s).index as usize] == 24 {
                    reovim_report_discard_pending(
                        24,
                        (*s).values[(*s).index as usize],
                        pending_host,
                    );
                    reovim_discard_pending_return((*s).values[(*s).index as usize].cast(), p);
                }
                if pending == 1 && *p.errors == 0 {
                    pending |= if (pending_host.errors_throw)() { 4 } else { 0 };
                } else {
                    pending |= if *p.thrown { 4 } else { 0 };
                }
                pending |= if *p.errors != 0 { 1 } else { 0 };
                pending |= if *p.interrupted { 2 } else { 0 };
                (*s).pending[(*s).index as usize] = pending;
                if *p.thrown && (*s).values[(*s).index as usize] != *p.current {
                    (life.internal_error)(c"ex_finally()".as_ptr().cast());
                }
            }
            (*s).loop_flags |= 8;
        }
    }
}
/// # Safety
/// Native Ex arguments and pending values must obey ex_endtry's ownership contracts.
#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn reovim_ex_endtry(e: *mut c_void, host: *const TryHost) {
    unsafe {
        let h = &*host;
        let c = &*h.commands;
        let s = stack(e, c);
        let pending_host = &*(*c.cleanup).pending;
        let life = &*pending_host.lifecycle;
        let p = &*life.primitive;
        let mut index = (*s).index;
        let mut rethrow = false;
        let mut pending = 0;
        let mut value = ptr::null_mut();
        while index >= 0 && (*s).flags[index as usize] & 256 == 0 {
            index -= 1;
        }
        if (*s).try_level <= 0 || index < 0 {
            error(e, 21, c);
            return;
        }
        let mut skipped = *p.errors != 0
            || *p.interrupted
            || *p.thrown
            || (*s).flags[(*s).index as usize] & 1 == 0;
        if (*s).flags[(*s).index as usize] & 256 == 0 {
            *field::<*const u8>(e, 3, c) = reovim_get_end_emsg(s.cast(), p);
            reovim_rewind_conditionals(s.cast(), index, 24, ptr::addr_of_mut!((*s).loop_level), p);
            skipped = true;
            if *p.thrown {
                reovim_discard_current_exception(life);
            }
            *p.errors = 0;
        } else {
            index = (*s).index;
            if *p.thrown
                && (*s).flags[index as usize] & 1 != 0
                && (*s).flags[index as usize] & 512 == 0
            {
                rethrow = true;
            }
        }
        if (rethrow
            || (!skipped
                && (*s).flags[index as usize] & 512 == 0
                && (*s).pending[index as usize] == 0))
            && (c.debug)(e)
            && *p.interrupted
        {
            skipped = true;
            reovim_do_intthrow(s.cast(), life);
            rethrow = *p.thrown && (*s).flags[index as usize] & 512 == 0;
        }
        if !skipped {
            pending = (*s).pending[index as usize];
            (*s).pending[index as usize] = 0;
            if pending == 24 {
                value = (*s).values[index as usize];
            } else if pending & 4 != 0 {
                *p.current = (*s).values[index as usize];
            }
        }
        reovim_cleanup_conditionals(s, 256 | 16384, 1, c.cleanup);
        if (*s).index >= 0 && (*s).flags[(*s).index as usize] & 256 != 0 {
            (*s).index -= 1;
        }
        (*s).try_level -= 1;
        if !skipped {
            reovim_report_resume_pending(
                i32::from(pending),
                if pending == 24 {
                    value
                } else if pending & 4 != 0 {
                    *p.current
                } else {
                    ptr::null_mut()
                },
                pending_host,
            );
            match pending {
                0 => {}
                16 => reovim_ex_continue(e, h.commands),
                8 => reovim_ex_break(e, h.commands),
                24 => (h.return_value)(e, value),
                32 => (h.finish)(e),
                _ => {
                    if pending & 1 != 0 {
                        *p.errors = 1;
                    }
                    if pending & 2 != 0 {
                        *p.interrupted.cast_mut() = true;
                    }
                    if pending & 4 != 0 {
                        rethrow = true;
                    }
                }
            }
        }
        if rethrow {
            reovim_do_throw(s, c.cleanup);
        }
    }
}
crate::foundations::layout!(
    reovim_ex_try_host_layout,
    TryHost {
        commands,
        next_offset,
        cpoptions,
        empty_option,
        errors_off,
        next_command,
        skip_pattern,
        compile,
        matches,
        free_pattern,
        diagnostic,
        return_value,
        finish
    }
);
