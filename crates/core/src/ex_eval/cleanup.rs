//! Conditional unwinding and error state around cleanup autocommands.
use super::{
    lifecycle::{Exception, reovim_discard_exception, reovim_finish_exception},
    pending::{
        PendingHost, reovim_report_discard_pending, reovim_report_make_pending,
        reovim_report_resume_pending,
    },
    reovim_aborting, reovim_discard_pending_return, reovim_free_global_msglist,
};
use core::{ffi::c_void, ptr};
#[repr(C)]
pub struct SilentState {
    pub saved: i32,
    pub next: *mut SilentState,
}
#[repr(C)]
pub struct ConditionalStack {
    pub flags: [i32; 50],
    pub pending: [i8; 50],
    pub values: [*mut c_void; 50],
    pub for_info: [*mut c_void; 50],
    pub lines: [i32; 50],
    pub index: i32,
    pub loop_level: i32,
    pub try_level: i32,
    pub silent_states: *mut SilentState,
    pub loop_flags: i32,
}
#[repr(C)]
pub struct Cleanup {
    pub pending: i32,
    pub exception: *mut Exception,
}
#[repr(C)]
pub struct CleanupHost {
    pub pending: *const PendingHost,
    pub policy_checks: u8,
}
/// # Safety
/// Native stack, pending ownership and callbacks follow cleanup_conditionals's contract.
#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn reovim_cleanup_conditionals(
    stack: *mut ConditionalStack,
    searched: i32,
    inclusive: i32,
    host: *const CleanupHost,
) -> i32 {
    unsafe {
        let h = &*host;
        let pending = &*h.pending;
        let life = &*pending.lifecycle;
        let p = &*life.primitive;
        let mut index = (*stack).index;
        let mut stop = false;
        while index >= 0 {
            let slot = index as usize;
            if (*stack).flags[slot] & 256 != 0 {
                if *p.errors != 0 || *p.interrupted || (*stack).flags[slot] & 512 != 0 {
                    match (*stack).pending[slot] as i32 {
                        0 => {}
                        16 | 8 | 32 => {
                            reovim_report_discard_pending(
                                (*stack).pending[slot] as i32,
                                ptr::null_mut(),
                                pending,
                            );
                            (*stack).pending[slot] = 0;
                        }
                        24 => {
                            reovim_report_discard_pending(24, (*stack).values[slot], pending);
                            reovim_discard_pending_return((*stack).values[slot].cast(), p);
                            (*stack).pending[slot] = 0;
                        }
                        _ => {
                            if (*stack).flags[slot] & 512 != 0 {
                                if (*stack).pending[slot] & 4 != 0
                                    && !(*stack).values[slot].is_null()
                                {
                                    reovim_discard_exception(
                                        (*stack).values[slot].cast(),
                                        false,
                                        life,
                                    );
                                } else {
                                    reovim_report_discard_pending(
                                        (*stack).pending[slot] as i32,
                                        ptr::null_mut(),
                                        pending,
                                    );
                                }
                                (*stack).pending[slot] = 0;
                            }
                        }
                    }
                }
                if (*stack).flags[slot] & 512 == 0 {
                    let catch_flags = (*stack).flags[slot];
                    if catch_flags & (2 | 4096 | 8192) == (2 | 4096) {
                        reovim_finish_exception((*stack).values[slot].cast(), life);
                        (*stack).flags[slot] |= 8192;
                    }
                    if (*stack).flags[slot] & 1 != 0 {
                        if searched == 0 && inclusive == 0 {
                            break;
                        }
                        stop = true;
                    }
                }
            }
            if (*stack).flags[slot] & searched != 0 {
                if inclusive == 0 {
                    break;
                }
                stop = true;
            }
            (*stack).flags[slot] &= !2;
            if stop && searched != (256 | 16384) {
                break;
            }
            if (*stack).flags[slot] & 256 != 0 && (*stack).flags[slot] & 16384 != 0 {
                let element = (*stack).silent_states;
                (*stack).silent_states = (*element).next;
                *p.silent.cast_mut() = (*element).saved;
                ((*p.allocation).free)(element.cast());
                (*stack).flags[slot] &= !16384;
            }
            if stop {
                break;
            }
            index -= 1;
        }
        index
    }
}
/// # Safety
/// Native globals and cleanup storage obey enter_cleanup; exception ownership transfers to cleanup.
#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn reovim_enter_cleanup(
    cleanup: *mut Cleanup,
    host: *const CleanupHost,
) {
    unsafe {
        let h = &*host;
        let pending = &*h.pending;
        let life = &*pending.lifecycle;
        let p = &*life.primitive;
        if *p.errors != 0 || *p.interrupted || *p.thrown || *p.rethrow {
            (*cleanup).pending = i32::from(*p.errors != 0)
                | (i32::from(*p.interrupted) << 1)
                | (i32::from(*p.thrown | *p.rethrow) << 2);
            if *p.thrown || *p.rethrow {
                (*cleanup).exception = (*p.current).cast();
                *p.current = ptr::null_mut();
            } else {
                (*cleanup).exception = ptr::null_mut();
                if *p.errors != 0 {
                    *p.force_abort |= *p.cause_abort;
                    *p.cause_abort = false;
                }
            }
            *p.rethrow = false;
            *p.thrown = false;
            *p.interrupted.cast_mut() = false;
            *p.errors = 0;
            // Native intentionally reports the local CSTP_NONE, not cleanup.pending.
            reovim_report_make_pending(0, (*cleanup).exception.cast(), pending);
        } else {
            (*cleanup).pending = 0;
            (*cleanup).exception = ptr::null_mut();
        }
    }
}
/// # Safety
/// Cleanup storage came from enter_cleanup and Native services preserve original lifetimes.
#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn reovim_leave_cleanup(
    cleanup: *mut Cleanup,
    host: *const CleanupHost,
) {
    unsafe {
        let h = &*host;
        let report = &*h.pending;
        let life = &*report.lifecycle;
        let p = &*life.primitive;
        let pending = (*cleanup).pending;
        if pending == 0 {
            return;
        }
        if reovim_aborting(p) || *p.rethrow {
            if pending & 4 != 0 {
                reovim_discard_exception((*cleanup).exception, false, life);
            } else {
                reovim_report_discard_pending(pending, ptr::null_mut(), report);
            }
            if !(*p.messages).is_null() {
                reovim_free_global_msglist(p);
            }
        } else {
            if pending & 4 != 0 {
                *p.current = (*cleanup).exception.cast();
            } else if pending & 1 != 0 {
                *p.cause_abort = *p.force_abort;
                *p.force_abort = false;
            }
            if pending & 1 != 0 {
                *p.errors = 1;
            }
            if pending & 2 != 0 {
                *p.interrupted.cast_mut() = true;
            }
            if pending & 4 != 0 {
                *p.rethrow = true;
            }
            reovim_report_resume_pending(
                pending,
                if pending & 4 != 0 {
                    *p.current
                } else {
                    ptr::null_mut()
                },
                report,
            );
        }
    }
}
/// # Safety
/// Native conditional stack and exception state obey the original do_throw contract.
#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn reovim_do_throw(
    stack: *mut ConditionalStack,
    host: *const CleanupHost,
) {
    unsafe {
        let h = &*host;
        let pending = &*h.pending;
        let life = &*pending.lifecycle;
        let p = &*life.primitive;
        let mut inactivate = false;
        if h.policy_checks & 1 != 0 && *p.errors != 0 && !(pending.errors_throw)() {
            inactivate = true;
            *p.errors = 0;
        }
        if h.policy_checks & 2 != 0 && *p.interrupted && !(life.interrupt_throws)() {
            inactivate = true;
            *p.interrupted.cast_mut() = false;
        }
        let index = reovim_cleanup_conditionals(stack, 0, i32::from(inactivate), h);
        if index >= 0 {
            let slot = index as usize;
            if (*stack).flags[slot] & 4096 == 0 {
                if (*stack).flags[slot] & 2 != 0 {
                    (*stack).flags[slot] |= 2048;
                } else {
                    (*stack).flags[slot] &= !2048;
                }
            }
            (*stack).flags[slot] &= !2;
            (*stack).values[slot] = *p.current;
        }
        *p.thrown = true;
    }
}
crate::foundations::layout!(
    reovim_ex_cleanup_host_layout,
    CleanupHost {
        pending,
        policy_checks
    }
);
crate::foundations::layout!(reovim_ex_cleanup_layout, Cleanup { pending, exception });
crate::foundations::layout!(reovim_ex_silent_layout, SilentState { saved, next });
crate::foundations::layout!(
    reovim_ex_conditional_stack_layout,
    ConditionalStack {
        flags,
        pending,
        values,
        for_info,
        lines,
        index,
        loop_level,
        try_level,
        silent_states,
        loop_flags
    }
);
