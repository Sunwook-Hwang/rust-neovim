//! Conditional unwinding and error state around cleanup autocommands.
use super::retired::{clean, exc, life, pend};
use super::{
    lifecycle::{Exception, reovim_discard_exception, reovim_finish_exception},
    pending::{
        Held, reovim_report_discard_pending, reovim_report_make_pending,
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

impl Default for ConditionalStack {
    fn default() -> Self {
        Self {
            flags: [0; 50],
            pending: [0; 50],
            values: [ptr::null_mut(); 50],
            for_info: [ptr::null_mut(); 50],
            lines: [0; 50],
            index: -1,
            loop_level: 0,
            try_level: 0,
            silent_states: ptr::null_mut(),
            loop_flags: 0,
        }
    }
}

#[repr(C)]
pub struct Cleanup {
    pub pending: i32,
    pub exception: *mut Exception,
}

impl Default for Cleanup {
    fn default() -> Self {
        Self {
            pending: 0,
            exception: ptr::null_mut(),
        }
    }
}
pub fn reovim_cleanup_conditionals(
    stack: &mut ConditionalStack,
    searched: i32,
    inclusive: i32,
) -> i32 {
    // SAFETY: Exception globals and pending/silent pointers obey editor-thread invariants.
    unsafe {
        let mut index = stack.index;
        let mut stop = false;
        while index >= 0 {
            let slot = index as usize;
            if stack.flags[slot] & 256 != 0 {
                if reovim_base::editor_globals::did_emsg() != 0
                    || reovim_base::editor_globals::got_int()
                    || stack.flags[slot] & 512 != 0
                {
                    match stack.pending[slot] as i32 {
                        0 => {}
                        16 | 8 | 32 => {
                            reovim_report_discard_pending(Held::without_value(
                                stack.pending[slot] as i32,
                            ));
                            stack.pending[slot] = 0;
                        }
                        24 => {
                            reovim_report_discard_pending(Held::Return(
                                stack.values[slot].cast::<crate::value::Value>().as_ref(),
                            ));
                            reovim_discard_pending_return(stack.values[slot].cast());
                            stack.pending[slot] = 0;
                        }
                        _ => {
                            if stack.flags[slot] & 512 != 0 {
                                if stack.pending[slot] & 4 != 0 && !stack.values[slot].is_null() {
                                    reovim_discard_exception(stack.values[slot].cast(), false);
                                } else {
                                    reovim_report_discard_pending(Held::without_value(
                                        stack.pending[slot] as i32,
                                    ));
                                }
                                stack.pending[slot] = 0;
                            }
                        }
                    }
                }
                if stack.flags[slot] & 512 == 0 {
                    let catch_flags = stack.flags[slot];
                    if catch_flags & (2 | 4096 | 8192) == (2 | 4096) {
                        reovim_finish_exception(stack.values[slot].cast());
                        stack.flags[slot] |= 8192;
                    }
                    if stack.flags[slot] & 1 != 0 {
                        if searched == 0 && inclusive == 0 {
                            break;
                        }
                        stop = true;
                    }
                }
            }
            if stack.flags[slot] & searched != 0 {
                if inclusive == 0 {
                    break;
                }
                stop = true;
            }
            stack.flags[slot] &= !2;
            if stop && searched != (256 | 16384) {
                break;
            }
            if stack.flags[slot] & 256 != 0 && stack.flags[slot] & 16384 != 0 {
                let element = stack.silent_states;
                stack.silent_states = (*element).next;
                reovim_base::editor_globals::set_emsg_silent((*element).saved);
                reovim_base::allocation::ops::free(element.cast());
                stack.flags[slot] &= !16384;
            }
            if stop {
                break;
            }
            index -= 1;
        }
        index
    }
}
pub fn reovim_enter_cleanup(cleanup: &mut Cleanup) {
    // SAFETY: Exception globals are valid on the editor main thread.
    unsafe {
        if reovim_base::editor_globals::did_emsg() != 0
            || reovim_base::editor_globals::got_int()
            || reovim_base::editor_globals::did_throw()
            || reovim_base::editor_globals::need_rethrow()
        {
            cleanup.pending = i32::from(reovim_base::editor_globals::did_emsg() != 0)
                | (i32::from(reovim_base::editor_globals::got_int()) << 1)
                | (i32::from(
                    reovim_base::editor_globals::did_throw()
                        | reovim_base::editor_globals::need_rethrow(),
                ) << 2);
            if reovim_base::editor_globals::did_throw()
                || reovim_base::editor_globals::need_rethrow()
            {
                cleanup.exception = (*exc::current()).cast();
                *exc::current() = ptr::null_mut();
            } else {
                cleanup.exception = ptr::null_mut();
                if reovim_base::editor_globals::did_emsg() != 0 {
                    reovim_base::editor_globals::set_force_abort(
                        reovim_base::editor_globals::force_abort() | exc::get_cause_abort(),
                    );
                    exc::set_cause_abort(false);
                }
            }
            reovim_base::editor_globals::set_need_rethrow(false);
            reovim_base::editor_globals::set_did_throw(false);
            reovim_base::editor_globals::set_got_int(false);
            reovim_base::editor_globals::set_did_emsg(0);
            // Native intentionally reports the local CSTP_NONE, not cleanup.pending.
            reovim_report_make_pending(Held::Nothing);
        } else {
            cleanup.pending = 0;
            cleanup.exception = ptr::null_mut();
        }
    }
}
pub fn reovim_leave_cleanup(cleanup: &mut Cleanup) {
    // SAFETY: Exception globals are valid on the editor main thread.
    unsafe {
        let pending = cleanup.pending;
        if pending == 0 {
            return;
        }
        if reovim_aborting() || reovim_base::editor_globals::need_rethrow() {
            if pending & 4 != 0 {
                reovim_discard_exception(cleanup.exception, false);
            } else {
                reovim_report_discard_pending(Held::without_value(pending));
            }
            if !(*exc::messages()).is_null() {
                reovim_free_global_msglist();
            }
        } else {
            if pending & 4 != 0 {
                *exc::current() = cleanup.exception.cast();
            } else if pending & 1 != 0 {
                exc::set_cause_abort(reovim_base::editor_globals::force_abort());
                reovim_base::editor_globals::set_force_abort(false);
            }
            if pending & 1 != 0 {
                reovim_base::editor_globals::set_did_emsg(1);
            }
            if pending & 2 != 0 {
                reovim_base::editor_globals::set_got_int(true);
            }
            if pending & 4 != 0 {
                reovim_base::editor_globals::set_need_rethrow(true);
            }
            reovim_report_resume_pending(if pending & 4 != 0 {
                Held::Exception(core::ffi::CStr::from_ptr(
                    (*(*exc::current()).cast::<Exception>()).value.cast(),
                ))
            } else {
                Held::without_value(pending)
            });
        }
    }
}
pub fn reovim_do_throw(stack: &mut ConditionalStack) {
    // SAFETY: Exception globals are valid on the editor main thread.
    unsafe {
        let mut inactivate = false;
        if clean::policy_checks() & 1 != 0
            && reovim_base::editor_globals::did_emsg() != 0
            && !(pend::errors_throw())()
        {
            inactivate = true;
            reovim_base::editor_globals::set_did_emsg(0);
        }
        if clean::policy_checks() & 2 != 0
            && reovim_base::editor_globals::got_int()
            && !(life::interrupt_throws())()
        {
            inactivate = true;
            reovim_base::editor_globals::set_got_int(false);
        }
        let index = reovim_cleanup_conditionals(stack, 0, i32::from(inactivate));
        if index >= 0 {
            let slot = index as usize;
            if stack.flags[slot] & 4096 == 0 {
                if stack.flags[slot] & 2 != 0 {
                    stack.flags[slot] |= 2048;
                } else {
                    stack.flags[slot] &= !2048;
                }
            }
            stack.flags[slot] &= !2;
            stack.values[slot] = *exc::current();
        }
        reovim_base::editor_globals::set_did_throw(true);
    }
}

#[cfg(test)]
mod tests {
    use super::{Cleanup, ConditionalStack};

    #[test]
    fn conditional_stack_and_cleanup_defaults_are_initialized() {
        let stack = ConditionalStack::default();
        assert_eq!(stack.index, -1);
        assert_eq!(stack.loop_level, 0);
        assert_eq!(stack.try_level, 0);
        assert_eq!(stack.loop_flags, 0);
        assert!(stack.silent_states.is_null());
        assert!(stack.values.iter().all(|p| p.is_null()));
        assert!(stack.for_info.iter().all(|p| p.is_null()));

        let cleanup = Cleanup::default();
        assert_eq!(cleanup.pending, 0);
        assert!(cleanup.exception.is_null());
    }
}
