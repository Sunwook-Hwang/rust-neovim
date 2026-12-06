//! Try/catch/finally state transitions compose the existing exception kernels.
use super::retired::{exc, life};
use super::{
    cleanup::{reovim_cleanup_conditionals, reovim_do_throw},
    commands::{error, field, reovim_ex_break, reovim_ex_continue, stack},
    lifecycle::{
        Exception, reovim_catch_exception, reovim_discard_current_exception, reovim_do_intthrow,
    },
    pending::{reovim_report_discard_pending, reovim_report_resume_pending},
    reovim_discard_pending_return, reovim_get_end_emsg, reovim_rewind_conditionals, retired,
};
use core::{ffi::c_void, ptr};

/// # Safety
/// Native Ex arguments, state and regex callbacks must obey ex_catch's contracts.
pub unsafe extern "C-unwind" fn reovim_ex_catch(e: *mut c_void) {
    // SAFETY: Caller obeys `ex_catch` Native Ex argument, state, and regex contracts.
    unsafe {
        let s = stack(e);
        let mut index = 0;
        let mut give_up = false;
        let mut skipped = false;
        if (*s).try_level <= 0 || (*s).index < 0 {
            error(e, 19);
            give_up = true;
        } else {
            if (*s).flags[(*s).index as usize] & 256 == 0 {
                *field::<*const u8>(e, 3) = reovim_get_end_emsg(s.cast());
                skipped = true;
            }
            index = (*s).index;
            while index > 0 && (*s).flags[index as usize] & 256 == 0 {
                index -= 1;
            }
            if (*s).flags[index as usize] & 512 != 0 {
                error(e, 20);
                give_up = true;
            } else {
                reovim_rewind_conditionals(s.cast(), index, 24, ptr::addr_of_mut!((*s).loop_level));
            }
        }
        let argument = *field::<*mut u8>(e, 0);
        let pattern;
        let end;
        let next = e
            .cast::<u8>()
            .add(retired::EXARG_NEXTCMD_OFFSET)
            .cast::<*mut u8>();
        if crate::completion::user::reovim_ends_excmd(i32::from(*argument as i8)) != 0 {
            pattern = c".*".as_ptr().cast_mut().cast::<u8>();
            end = ptr::null_mut();
            *next = retired::find_nextcmd(*field(e, 0));
        } else {
            pattern = argument.add(1);
            end = retired::reovim_ex_try_skip_pattern(pattern, i32::from(*argument as i8), 1);
            if end.is_null() {
                give_up = true;
            }
        }
        if !give_up {
            let mut caught = false;
            if !*exc::thrown() || (*s).flags[index as usize] & 1 == 0 {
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
                        retired::reovim_ex_try_diagnostic(0, end);
                        return;
                    }
                }
                if !retired::reovim_ex_command_debug(e) || !reovim_do_intthrow(s.cast()) {
                    let mut saved = 0;
                    if !end.is_null() {
                        saved = *end;
                        *end = 0;
                    }
                    let cpoptions = crate::startup::globals_retired::p_cpo
                        .get()
                        .cast::<*mut u8>();
                    let errors_off = crate::startup::globals_retired::emsg_off
                        .get()
                        .cast::<i32>();
                    let saved_cpo = *cpoptions;
                    *cpoptions = crate::startup::globals_retired::empty_string_option
                        .get()
                        .cast::<u8>();
                    *errors_off += 1;
                    let mut program = retired::reovim_ex_try_compile(pattern, 3);
                    *errors_off -= 1;
                    if !end.is_null() {
                        *end = saved;
                    }
                    *cpoptions = saved_cpo;
                    if program.is_null() {
                        retired::reovim_ex_try_diagnostic(1, pattern);
                    } else {
                        let interrupted = *exc::interrupted();
                        *exc::interrupted().cast_mut() = false;
                        caught = retired::reovim_ex_try_matches(
                            &mut program,
                            (*(*exc::current()).cast::<Exception>()).value,
                        );
                        *exc::interrupted().cast_mut() |= interrupted;
                        retired::reovim_ex_try_free(program);
                    }
                }
            }
            if caught {
                (*s).flags[index as usize] |= 2 | 4096;
                *exc::errors() = 0;
                *exc::interrupted().cast_mut() = false;
                *exc::thrown() = false;
                reovim_catch_exception((*s).values[index as usize].cast());
                if (*s).values[(*s).index as usize] != *exc::current() {
                    (life::internal_error())(c"ex_catch()".as_ptr().cast());
                }
            } else {
                reovim_cleanup_conditionals(s, 256, 1);
            }
        }
        if !end.is_null() {
            *next = retired::find_nextcmd(end);
        }
    }
}
/// # Safety
/// Command and exception state must obey ex_finally's Native ownership contracts.
pub unsafe extern "C-unwind" fn reovim_ex_finally(e: *mut c_void) {
    // SAFETY: Caller obeys `ex_finally` command and exception state contracts.
    unsafe {
        let s = stack(e);
        let mut index = (*s).index;
        let mut pending = 0;
        while index >= 0 && (*s).flags[index as usize] & 256 == 0 {
            index -= 1;
        }
        if (*s).try_level <= 0 || index < 0 {
            error(e, 17);
            return;
        }
        if (*s).flags[(*s).index as usize] & 256 == 0 {
            *field::<*const u8>(e, 3) = reovim_get_end_emsg(s.cast());
            pending = 1;
        }
        if (*s).flags[index as usize] & 512 != 0 {
            error(e, 18);
            return;
        }
        reovim_rewind_conditionals(s.cast(), index, 24, ptr::addr_of_mut!((*s).loop_level));
        if (*s).flags[(*s).index as usize] & 1 != 0 {
            if retired::reovim_ex_command_debug(e) {
                reovim_do_intthrow(s.cast());
            }
            reovim_cleanup_conditionals(s, 256, 0);
            if pending == 1 || *exc::errors() != 0 || *exc::interrupted() || *exc::thrown() {
                if (*s).pending[(*s).index as usize] == 24 {
                    reovim_report_discard_pending(24, (*s).values[(*s).index as usize]);
                    reovim_discard_pending_return((*s).values[(*s).index as usize].cast());
                }
                if pending == 1 && *exc::errors() == 0 {
                    pending |= if (retired::pend::errors_throw())() {
                        4
                    } else {
                        0
                    };
                } else {
                    pending |= if *exc::thrown() { 4 } else { 0 };
                }
                pending |= if *exc::errors() != 0 { 1 } else { 0 };
                pending |= if *exc::interrupted() { 2 } else { 0 };
                (*s).pending[(*s).index as usize] = pending;
                if *exc::thrown() && (*s).values[(*s).index as usize] != *exc::current() {
                    (life::internal_error())(c"ex_finally()".as_ptr().cast());
                }
            }
            (*s).loop_flags |= 8;
        }
    }
}
/// # Safety
/// Native Ex arguments and pending values must obey ex_endtry's ownership contracts.
pub unsafe extern "C-unwind" fn reovim_ex_endtry(e: *mut c_void) {
    // SAFETY: Caller obeys `ex_endtry` Native Ex argument and pending value contracts.
    unsafe {
        let s = stack(e);
        let mut index = (*s).index;
        let mut rethrow = false;
        let mut pending = 0;
        let mut value = ptr::null_mut();
        while index >= 0 && (*s).flags[index as usize] & 256 == 0 {
            index -= 1;
        }
        if (*s).try_level <= 0 || index < 0 {
            error(e, 21);
            return;
        }
        let mut skipped = *exc::errors() != 0
            || *exc::interrupted()
            || *exc::thrown()
            || (*s).flags[(*s).index as usize] & 1 == 0;
        if (*s).flags[(*s).index as usize] & 256 == 0 {
            *field::<*const u8>(e, 3) = reovim_get_end_emsg(s.cast());
            reovim_rewind_conditionals(s.cast(), index, 24, ptr::addr_of_mut!((*s).loop_level));
            skipped = true;
            if *exc::thrown() {
                reovim_discard_current_exception();
            }
            *exc::errors() = 0;
        } else {
            index = (*s).index;
            if *exc::thrown()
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
            && retired::reovim_ex_command_debug(e)
            && *exc::interrupted()
        {
            skipped = true;
            reovim_do_intthrow(s.cast());
            rethrow = *exc::thrown() && (*s).flags[index as usize] & 512 == 0;
        }
        if !skipped {
            pending = (*s).pending[index as usize];
            (*s).pending[index as usize] = 0;
            if pending == 24 {
                value = (*s).values[index as usize];
            } else if pending & 4 != 0 {
                *exc::current() = (*s).values[index as usize];
            }
        }
        reovim_cleanup_conditionals(s, 256 | 16384, 1);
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
                    *exc::current()
                } else {
                    ptr::null_mut()
                },
            );
            match pending {
                0 => {}
                16 => reovim_ex_continue(e),
                8 => reovim_ex_break(e),
                24 => retired::reovim_ex_try_return(e, value),
                32 => retired::reovim_ex_try_finish(e),
                _ => {
                    if pending & 1 != 0 {
                        *exc::errors() = 1;
                    }
                    if pending & 2 != 0 {
                        *exc::interrupted().cast_mut() = true;
                    }
                    if pending & 4 != 0 {
                        rethrow = true;
                    }
                }
            }
        }
        if rethrow {
            reovim_do_throw(s);
        }
    }
}
