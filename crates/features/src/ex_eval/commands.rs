//! Ex conditional commands compose existing evaluation/iteration and cleanup kernels.
use super::retired::{exc, life};
use super::{
    RewindTarget,
    cleanup::{ConditionalStack, SilentState, reovim_cleanup_conditionals, reovim_do_throw},
    lifecycle::{reovim_do_intthrow, reovim_throw_exception},
    pending::reovim_report_make_pending,
    retired, rewind_conditionals,
};
use crate::{
    allocation::reovim_xmalloc,
    upcalls_l4_eval as l4e,
    value::{Payload, Value, abi_types::Exarg, expr_types::EvalArg},
};
use core::{ffi::c_void, ptr};

pub(super) fn stack(command: *mut c_void) -> *mut ConditionalStack {
    // SAFETY: `command` is a valid `exarg_T*`.
    unsafe { (*command.cast::<Exarg>()).cstack.cast() }
}
fn arg(command: *mut c_void) -> *mut u8 {
    // SAFETY: `command` is a valid `exarg_T*`.
    unsafe { (*command.cast::<Exarg>()).arg }
}
fn id(command: *mut c_void) -> i32 {
    // SAFETY: `command` is a valid `exarg_T*`.
    unsafe { (*command.cast::<Exarg>()).cmdidx }
}
pub(super) fn error(command: *mut c_void, kind: i32) {
    // SAFETY: `command` is a valid `exarg_T*` and `kind` is a valid error index.
    unsafe {
        (*command.cast::<Exarg>()).errmsg = retired::reovim_ex_command_text(kind).cast_mut();
    }
}
fn should_skip_cond(
    stack: &ConditionalStack,
    errors: i32,
    interrupted: bool,
    thrown: bool,
) -> bool {
    errors != 0
        || interrupted
        || thrown
        || (stack.index > 0 && stack.flags[stack.index as usize - 1] & 2 == 0)
}
macro_rules! command {
    ($name:ident,$e:ident,$body:block) => {
        pub(super) fn $name($e: *mut c_void) {
            // SAFETY: Command fields, Native state, and kernel services follow the Ex command contract.
            unsafe { $body }
        }
    };
}
command!(reovim_ex_eval, e, {
    let mut value = Value {
        kind: 0,
        lock: 0,
        data: Payload { number: 0 },
    };
    let mut context = EvalArg::parsing();
    l4e::reovim_upcall_l4e_x_fill_evalarg_from_eap(
        ptr::null(),
        &mut context,
        e,
        (*e.cast::<Exarg>()).skip != 0,
    );
    if l4e::reovim_upcall_l4e_x_eval0(ptr::null(), arg(e), &mut value, e, &mut context) == 1 {
        let _ = crate::value::control::clear::reovim_value_clear_full(&mut value);
    }
    l4e::reovim_upcall_l4e_x_clear_evalarg(ptr::null(), &mut context, e);
});
command!(reovim_ex_if, e, {
    let s = stack(e);
    if (*s).index == 49 {
        error(e, 0);
    } else {
        (*s).index += 1;
        (*s).flags[(*s).index as usize] = 0;
        let skipped = should_skip_cond(
            &*s,
            reovim_base::editor_globals::did_emsg(),
            reovim_base::editor_globals::got_int(),
            reovim_base::editor_globals::did_throw(),
        );
        let mut failed = false;
        let result = l4e::reovim_upcall_l4e_x_eval_to_bool(
            ptr::null(),
            arg(e),
            &mut failed,
            e,
            skipped,
            false,
        );
        if !skipped && !failed {
            if result {
                (*s).flags[(*s).index as usize] = 3;
            }
        } else {
            (*s).flags[(*s).index as usize] = 1;
        }
    }
});
command!(reovim_ex_endif, e, {
    reovim_base::editor_globals::set_did_endif(true);
    let s = stack(e);
    if (*s).index < 0 || (*s).flags[(*s).index as usize] & (8 | 16 | 256) != 0 {
        error(e, 1);
    } else {
        if (*s).flags[(*s).index as usize] & 1 == 0 && retired::reovim_ex_command_debug(e) {
            reovim_do_intthrow(stack(e).cast());
        }
        (*stack(e)).index -= 1;
    }
});
command!(reovim_ex_else, e, {
    let s = stack(e);
    let mut skipped = should_skip_cond(
        &*s,
        reovim_base::editor_globals::did_emsg(),
        reovim_base::editor_globals::got_int(),
        reovim_base::editor_globals::did_throw(),
    );
    if (*s).index < 0 || (*s).flags[(*s).index as usize] & (8 | 16 | 256) != 0 {
        if id(e) == retired::reovim_ex_command_ids[0] {
            error(e, 2);
            return;
        }
        error(e, 3);
        skipped = true;
    } else if (*s).flags[(*s).index as usize] & 4 != 0 {
        if id(e) == retired::reovim_ex_command_ids[0] {
            error(e, 4);
            return;
        }
        error(e, 5);
        skipped = true;
    }
    if skipped || (*s).flags[(*s).index as usize] & 1 != 0 {
        if (*e.cast::<Exarg>()).errmsg.is_null() {
            (*s).flags[(*s).index as usize] = 1;
        }
        skipped = true;
    } else {
        (*s).flags[(*s).index as usize] = 2;
    }
    if !skipped && retired::reovim_ex_command_debug(e) && reovim_base::editor_globals::got_int() {
        reovim_do_intthrow(s.cast());
        skipped = true;
    }
    if id(e) == retired::reovim_ex_command_ids[1] {
        let mut result = false;
        let mut failed = false;
        if skipped
            && *arg(e) != b'"'
            && crate::completion::user::reovim_ends_excmd(i32::from(*arg(e) as i8)) != 0
        {
            retired::reovim_ex_command_expression_error(arg(e));
        } else {
            result = l4e::reovim_upcall_l4e_x_eval_to_bool(
                ptr::null(),
                arg(e),
                &mut failed,
                e,
                skipped,
                false,
            );
        }
        if !skipped && !failed {
            (*s).flags[(*s).index as usize] = if result { 3 } else { 0 };
        } else if (*e.cast::<Exarg>()).errmsg.is_null() {
            (*s).flags[(*s).index as usize] = 1;
        }
    } else {
        (*s).flags[(*s).index as usize] |= 4;
    }
});
command!(reovim_ex_while, e, {
    let s = stack(e);
    if (*s).index == 49 {
        error(e, 6);
    } else {
        if (*s).loop_flags & 1 == 0 {
            (*s).index += 1;
            (*s).loop_level += 1;
            (*s).lines[(*s).index as usize] = -1;
        }
        (*s).flags[(*s).index as usize] = if id(e) == retired::reovim_ex_command_ids[2] {
            8
        } else {
            16
        };
        let skipped = should_skip_cond(
            &*s,
            reovim_base::editor_globals::did_emsg(),
            reovim_base::editor_globals::got_int(),
            reovim_base::editor_globals::did_throw(),
        );
        let mut failed = false;
        let result;
        if id(e) == retired::reovim_ex_command_ids[2] {
            result = l4e::reovim_upcall_l4e_x_eval_to_bool(
                ptr::null(),
                arg(e),
                &mut failed,
                e,
                skipped,
                false,
            );
        } else {
            let mut context = EvalArg::parsing();
            l4e::reovim_upcall_l4e_x_fill_evalarg_from_eap(ptr::null(), &mut context, e, skipped);
            let info = if (*s).loop_flags & 1 != 0 {
                failed = false;
                (*s).for_info[(*s).index as usize]
            } else {
                let info = l4e::reovim_upcall_l4e_x_iteration_eval(
                    ptr::null(),
                    arg(e),
                    &mut failed,
                    e,
                    &mut context,
                );
                (*s).for_info[(*s).index as usize] = info;
                info
            };
            result = !failed
                && !info.is_null()
                && !skipped
                && l4e::reovim_upcall_l4e_x_iteration_next(ptr::null(), info, arg(e));
            if !result {
                l4e::reovim_upcall_l4e_x_iteration_free(ptr::null(), info);
                (*s).for_info[(*s).index as usize] = ptr::null_mut();
            }
            l4e::reovim_upcall_l4e_x_clear_evalarg(ptr::null(), &mut context, e);
        }
        if !skipped && !failed && result {
            (*s).flags[(*s).index as usize] |= 3;
            (*s).loop_flags ^= 1;
        } else {
            (*s).loop_flags &= !1;
            if !skipped && !failed {
                (*s).flags[(*s).index as usize] |= 1;
            }
        }
    }
});
command!(reovim_ex_continue, e, {
    let s = stack(e);
    if (*s).loop_level <= 0 || (*s).index < 0 {
        error(e, 7);
    } else {
        let index = reovim_cleanup_conditionals(&mut *s, 8 | 16, 0);
        assert!(index >= 0);
        if (*s).flags[index as usize] & (8 | 16) != 0 {
            rewind_conditionals(&mut *s, index, RewindTarget::Try);
            (*s).loop_flags |= 4;
        } else {
            (*s).pending[index as usize] = 16;
            reovim_report_make_pending(16, ptr::null_mut());
        }
    }
});
command!(reovim_ex_break, e, {
    let s = stack(e);
    if (*s).loop_level <= 0 || (*s).index < 0 {
        error(e, 8);
    } else {
        let index = reovim_cleanup_conditionals(&mut *s, 8 | 16, 1);
        if index >= 0 && (*s).flags[index as usize] & (8 | 16) == 0 {
            (*s).pending[index as usize] = 8;
            reovim_report_make_pending(8, ptr::null_mut());
        }
    }
});
command!(reovim_ex_endwhile, e, {
    let s = stack(e);
    let (missing, kind) = if id(e) == retired::reovim_ex_command_ids[3] {
        (9, 8)
    } else {
        (10, 16)
    };
    if (*s).loop_level <= 0 || (*s).index < 0 {
        error(e, missing);
    } else {
        let mut flags = (*s).flags[(*s).index as usize];
        if flags & kind == 0 {
            if flags & 8 != 0 {
                error(e, 11);
            } else if flags & 16 != 0 {
                error(e, 12);
            }
        }
        if flags & (8 | 16) == 0 {
            if flags & 256 == 0 {
                error(e, 13);
            } else if flags & 512 != 0 {
                error(e, 14);
            }
            let mut index = (*s).index;
            while index > 0 {
                flags = (*s).flags[index as usize];
                if flags & 256 != 0 && flags & 512 == 0 {
                    error(e, missing);
                    return;
                }
                if flags & kind != 0 {
                    break;
                }
                index -= 1;
            }
            reovim_cleanup_conditionals(&mut *s, 8 | 16, 0);
            rewind_conditionals(&mut *s, index, RewindTarget::Try);
        } else if (*s).flags[(*s).index as usize] & 1 != 0
            && (*s).flags[(*s).index as usize] & 2 == 0
            && retired::reovim_ex_command_debug(e)
        {
            reovim_do_intthrow(s.cast());
        }
        (*s).loop_flags |= 2;
    }
});
command!(reovim_ex_throw, e, {
    let source = arg(e);
    let value = if !matches!(*source, 0 | b'|' | b'\n') {
        l4e::reovim_upcall_l4e_x_eval_to_string_skip(
            ptr::null(),
            source,
            e,
            (*e.cast::<Exarg>()).skip != 0,
        )
    } else {
        (life::error())(retired::reovim_ex_command_text(15));
        ptr::null_mut()
    };
    if (*e.cast::<Exarg>()).skip == 0 && !value.is_null() {
        if reovim_throw_exception(value.cast(), 0, ptr::null()) == 0 {
            reovim_base::allocation::ops::free(value.cast());
        } else {
            reovim_do_throw(&mut *stack(e));
        }
    }
});
command!(reovim_ex_try, e, {
    let s = stack(e);
    if (*s).index == 49 {
        error(e, 16);
    } else {
        (*s).index += 1;
        (*s).try_level += 1;
        (*s).flags[(*s).index as usize] = 256;
        (*s).pending[(*s).index as usize] = 0;
        if !should_skip_cond(
            &*s,
            reovim_base::editor_globals::did_emsg(),
            reovim_base::editor_globals::got_int(),
            reovim_base::editor_globals::did_throw(),
        ) {
            (*s).flags[(*s).index as usize] |= 3;
            if reovim_base::editor_globals::emsg_silent() != 0 {
                let element = reovim_xmalloc(size_of::<SilentState>()).cast::<SilentState>();
                (*element).saved = reovim_base::editor_globals::emsg_silent();
                (*element).next = (*s).silent_states;
                (*s).silent_states = element;
                (*s).flags[(*s).index as usize] |= 16384;
                reovim_base::editor_globals::set_emsg_silent(0);
            }
        }
    }
});
pub extern "C-unwind" fn reovim_ex_endfunction(_e: *mut c_void) {
    retired::reovim_ex_command_endfunction();
}
