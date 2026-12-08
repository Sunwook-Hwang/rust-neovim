//! Ex conditional commands compose existing evaluation/iteration and cleanup kernels.
use super::retired::{exc, life};
use super::{
    cleanup::{ConditionalStack, SilentState, reovim_cleanup_conditionals, reovim_do_throw},
    lifecycle::{reovim_do_intthrow, reovim_throw_exception},
    pending::reovim_report_make_pending,
    reovim_rewind_conditionals, retired,
};
use crate::{
    allocation::reovim_xmalloc,
    upcalls_l4_eval as l4e,
    value::{Value, expr_types::EvalArg},
};
use core::{ffi::c_void, mem::MaybeUninit, ptr};

pub unsafe fn field<T>(command: *mut c_void, index: usize) -> *mut T {
    // SAFETY: `index` is within `reovim_ex_command_offsets` and `command` is a valid `exarg_T*`.
    unsafe {
        command
            .cast::<u8>()
            .add(
                *(&raw const retired::reovim_ex_command_offsets)
                    .cast::<usize>()
                    .add(index),
            )
            .cast()
    }
}
pub(super) unsafe fn stack(command: *mut c_void) -> *mut ConditionalStack {
    // SAFETY: `command` is a valid `exarg_T*`.
    unsafe { *field(command, 4) }
}
unsafe fn arg(command: *mut c_void) -> *mut u8 {
    // SAFETY: `command` is a valid `exarg_T*`.
    unsafe { *field(command, 0) }
}
unsafe fn id(command: *mut c_void) -> i32 {
    // SAFETY: `command` is a valid `exarg_T*`.
    unsafe { *field(command, 1) }
}
pub(super) unsafe fn error(command: *mut c_void, kind: i32) {
    // SAFETY: `command` is a valid `exarg_T*` and `kind` is a valid error index.
    unsafe {
        *field::<*const u8>(command, 3) = retired::reovim_ex_command_text(kind);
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
        /// # Safety
        /// Command fields, Native state and kernel services follow the original Ex command contract.
        pub unsafe extern "C-unwind" fn $name($e: *mut c_void) {
            unsafe { $body }
        }
    };
}
command!(reovim_ex_eval, e, {
    let mut value = MaybeUninit::<Value>::uninit();
    let mut context = MaybeUninit::<EvalArg>::uninit();
    l4e::reovim_upcall_l4e_x_fill_evalarg_from_eap(
        ptr::null(),
        context.as_mut_ptr(),
        e,
        *field::<i32>(e, 2) != 0,
    );
    if l4e::reovim_upcall_l4e_x_eval0(
        ptr::null(),
        arg(e),
        value.as_mut_ptr(),
        e,
        context.as_mut_ptr(),
    ) == 1
    {
        let _ = crate::value::control::clear::reovim_value_clear_full(value.as_mut_ptr());
    }
    l4e::reovim_upcall_l4e_x_clear_evalarg(ptr::null(), context.as_mut_ptr(), e);
});
command!(reovim_ex_if, e, {
    let s = stack(e);
    if (*s).index == 49 {
        error(e, 0);
    } else {
        (*s).index += 1;
        (*s).flags[(*s).index as usize] = 0;
        let skipped = should_skip_cond(&*s, *exc::errors(), *exc::interrupted(), *exc::thrown());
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
    let mut skipped = should_skip_cond(&*s, *exc::errors(), *exc::interrupted(), *exc::thrown());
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
        if (*field::<*const u8>(e, 3)).is_null() {
            (*s).flags[(*s).index as usize] = 1;
        }
        skipped = true;
    } else {
        (*s).flags[(*s).index as usize] = 2;
    }
    if !skipped && retired::reovim_ex_command_debug(e) && *exc::interrupted() {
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
        } else if (*field::<*const u8>(e, 3)).is_null() {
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
        let skipped = should_skip_cond(&*s, *exc::errors(), *exc::interrupted(), *exc::thrown());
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
            let mut context = MaybeUninit::<EvalArg>::uninit();
            l4e::reovim_upcall_l4e_x_fill_evalarg_from_eap(
                ptr::null(),
                context.as_mut_ptr(),
                e,
                skipped,
            );
            let info = if (*s).loop_flags & 1 != 0 {
                failed = false;
                (*s).for_info[(*s).index as usize]
            } else {
                let info = l4e::reovim_upcall_l4e_x_iteration_eval(
                    ptr::null(),
                    arg(e),
                    &mut failed,
                    e,
                    context.as_mut_ptr(),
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
            l4e::reovim_upcall_l4e_x_clear_evalarg(ptr::null(), context.as_mut_ptr(), e);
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
        let index = reovim_cleanup_conditionals(s, 8 | 16, 0);
        assert!(index >= 0);
        if (*s).flags[index as usize] & (8 | 16) != 0 {
            reovim_rewind_conditionals(s.cast(), index, 256, ptr::addr_of_mut!((*s).try_level));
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
        let index = reovim_cleanup_conditionals(s, 8 | 16, 1);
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
            reovim_cleanup_conditionals(s, 8 | 16, 0);
            reovim_rewind_conditionals(s.cast(), index, 256, ptr::addr_of_mut!((*s).try_level));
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
            *field::<i32>(e, 2) != 0,
        )
    } else {
        (life::error())(retired::reovim_ex_command_text(15));
        ptr::null_mut()
    };
    if *field::<i32>(e, 2) == 0 && !value.is_null() {
        if reovim_throw_exception(value.cast(), 0, ptr::null()) == 0 {
            reovim_base::allocation::ops::free(value.cast());
        } else {
            reovim_do_throw(stack(e));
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
        if !should_skip_cond(&*s, *exc::errors(), *exc::interrupted(), *exc::thrown()) {
            (*s).flags[(*s).index as usize] |= 3;
            if *exc::silent() != 0 {
                let element = reovim_xmalloc(size_of::<SilentState>()).cast::<SilentState>();
                (*element).saved = *exc::silent();
                (*element).next = (*s).silent_states;
                (*s).silent_states = element;
                (*s).flags[(*s).index as usize] |= 16384;
                *exc::silent().cast_mut() = 0;
            }
        }
    }
});
command!(reovim_ex_endfunction, e, {
    let _ = e;
    retired::reovim_ex_command_endfunction();
});
