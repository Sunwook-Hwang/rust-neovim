//! Ex conditional commands compose existing evaluation/iteration and cleanup kernels.
use super::{
    cleanup::{
        CleanupHost, ConditionalStack, SilentState, reovim_cleanup_conditionals, reovim_do_throw,
    },
    lifecycle::{reovim_do_intthrow, reovim_throw_exception},
    pending::reovim_report_make_pending,
    reovim_rewind_conditionals,
};
use crate::{
    allocation::reovim_xmalloc,
    value::{
        Value,
        control::ControlHost,
        expression::evaluator::{EvalArg, EvaluatorHost, iteration::IterationHost},
    },
};
use core::{ffi::c_void, mem::MaybeUninit, ptr};
#[repr(C)]
pub struct CommandHost {
    pub cleanup: *const CleanupHost,
    pub evaluator: *const EvaluatorHost,
    pub iteration: *const IterationHost,
    pub values: *const ControlHost,
    pub bool_eval: unsafe extern "C" fn(
        *const EvaluatorHost,
        *mut u8,
        *mut bool,
        *mut c_void,
        bool,
        bool,
    ) -> bool,
    pub fill: unsafe extern "C" fn(*const EvaluatorHost, *mut EvalArg, *mut c_void, bool),
    pub clear: unsafe extern "C" fn(*const EvaluatorHost, *mut EvalArg, *mut c_void),
    pub eval: unsafe extern "C" fn(
        *const EvaluatorHost,
        *mut u8,
        *mut Value,
        *mut c_void,
        *mut EvalArg,
    ) -> i32,
    pub string: unsafe extern "C" fn(*const EvaluatorHost, *mut u8, *mut c_void, bool) -> *mut u8,
    pub for_eval: unsafe extern "C" fn(
        *const IterationHost,
        *const u8,
        *mut bool,
        *mut c_void,
        *mut EvalArg,
    ) -> *mut c_void,
    pub for_next: unsafe extern "C" fn(*const IterationHost, *mut c_void, *mut u8) -> bool,
    pub for_free: unsafe extern "C" fn(*const IterationHost, *mut c_void),
    pub value_clear: unsafe extern "C" fn(*const ControlHost, *mut Value) -> i32,
    pub offsets: *const usize,
    pub ids: *const i32,
    pub did_endif: *mut bool,
    pub debug: unsafe extern "C-unwind" fn(*mut c_void) -> bool,
    pub text: unsafe extern "C" fn(i32) -> *const u8,
    pub ends: unsafe extern "C" fn(i32) -> i32,
    pub expression_error: unsafe extern "C-unwind" fn(*const u8),
    pub endfunction_error: unsafe extern "C-unwind" fn(),
}
pub(super) unsafe fn field<T>(command: *mut c_void, index: usize, h: &CommandHost) -> *mut T {
    unsafe { command.cast::<u8>().add(*h.offsets.add(index)).cast() }
}
pub(super) unsafe fn stack(command: *mut c_void, h: &CommandHost) -> *mut ConditionalStack {
    unsafe { *field(command, 4, h) }
}
unsafe fn arg(command: *mut c_void, h: &CommandHost) -> *mut u8 {
    unsafe { *field(command, 0, h) }
}
unsafe fn id(command: *mut c_void, h: &CommandHost) -> i32 {
    unsafe { *field(command, 1, h) }
}
pub(super) unsafe fn error(command: *mut c_void, kind: i32, h: &CommandHost) {
    unsafe {
        *field::<*const u8>(command, 3, h) = (h.text)(kind);
    }
}
unsafe fn skip(stack: *const ConditionalStack, h: &CommandHost) -> bool {
    unsafe {
        let p = &*(*(*(*h.cleanup).pending).lifecycle).primitive;
        *p.errors != 0
            || *p.interrupted
            || *p.thrown
            || ((*stack).index > 0 && (*stack).flags[(*stack).index as usize - 1] & 2 == 0)
    }
}
macro_rules! command {
    ($name:ident,$e:ident,$h:ident,$body:block) => {
        /// # Safety
        /// Command fields, Native state and kernel services follow the original Ex command contract.
        #[unsafe(no_mangle)]
        pub unsafe extern "C-unwind" fn $name($e: *mut c_void, host: *const CommandHost) {
            unsafe {
                let $h = &*host;
                $body
            }
        }
    };
}
command!(reovim_ex_eval, e, h, {
    let mut value = MaybeUninit::<Value>::uninit();
    let mut context = MaybeUninit::<EvalArg>::uninit();
    (h.fill)(
        h.evaluator,
        context.as_mut_ptr(),
        e,
        *field::<i32>(e, 2, h) != 0,
    );
    if (h.eval)(
        h.evaluator,
        arg(e, h),
        value.as_mut_ptr(),
        e,
        context.as_mut_ptr(),
    ) == 1
    {
        let _ = (h.value_clear)(h.values, value.as_mut_ptr());
    }
    (h.clear)(h.evaluator, context.as_mut_ptr(), e);
});
command!(reovim_ex_if, e, h, {
    let s = stack(e, h);
    if (*s).index == 49 {
        error(e, 0, h);
    } else {
        (*s).index += 1;
        (*s).flags[(*s).index as usize] = 0;
        let skipped = skip(s, h);
        let mut failed = false;
        let result = (h.bool_eval)(h.evaluator, arg(e, h), &mut failed, e, skipped, false);
        if !skipped && !failed {
            if result {
                (*s).flags[(*s).index as usize] = 3;
            }
        } else {
            (*s).flags[(*s).index as usize] = 1;
        }
    }
});
command!(reovim_ex_endif, e, h, {
    *h.did_endif = true;
    let s = stack(e, h);
    if (*s).index < 0 || (*s).flags[(*s).index as usize] & (8 | 16 | 256) != 0 {
        error(e, 1, h);
    } else {
        if (*s).flags[(*s).index as usize] & 1 == 0 && (h.debug)(e) {
            reovim_do_intthrow(stack(e, h).cast(), (*(*h.cleanup).pending).lifecycle);
        }
        (*stack(e, h)).index -= 1;
    }
});
command!(reovim_ex_else, e, h, {
    let s = stack(e, h);
    let mut skipped = skip(s, h);
    if (*s).index < 0 || (*s).flags[(*s).index as usize] & (8 | 16 | 256) != 0 {
        if id(e, h) == *h.ids {
            error(e, 2, h);
            return;
        }
        error(e, 3, h);
        skipped = true;
    } else if (*s).flags[(*s).index as usize] & 4 != 0 {
        if id(e, h) == *h.ids {
            error(e, 4, h);
            return;
        }
        error(e, 5, h);
        skipped = true;
    }
    if skipped || (*s).flags[(*s).index as usize] & 1 != 0 {
        if (*field::<*const u8>(e, 3, h)).is_null() {
            (*s).flags[(*s).index as usize] = 1;
        }
        skipped = true;
    } else {
        (*s).flags[(*s).index as usize] = 2;
    }
    let life = &*(*(*h.cleanup).pending).lifecycle;
    let p = &*life.primitive;
    if !skipped && (h.debug)(e) && *p.interrupted {
        reovim_do_intthrow(s.cast(), life);
        skipped = true;
    }
    if id(e, h) == *h.ids.add(1) {
        let mut result = false;
        let mut failed = false;
        if skipped && *arg(e, h) != b'"' && (h.ends)(i32::from(*arg(e, h) as i8)) != 0 {
            (h.expression_error)(arg(e, h));
        } else {
            result = (h.bool_eval)(h.evaluator, arg(e, h), &mut failed, e, skipped, false);
        }
        if !skipped && !failed {
            (*s).flags[(*s).index as usize] = if result { 3 } else { 0 };
        } else if (*field::<*const u8>(e, 3, h)).is_null() {
            (*s).flags[(*s).index as usize] = 1;
        }
    } else {
        (*s).flags[(*s).index as usize] |= 4;
    }
});
command!(reovim_ex_while, e, h, {
    let s = stack(e, h);
    if (*s).index == 49 {
        error(e, 6, h);
    } else {
        if (*s).loop_flags & 1 == 0 {
            (*s).index += 1;
            (*s).loop_level += 1;
            (*s).lines[(*s).index as usize] = -1;
        }
        (*s).flags[(*s).index as usize] = if id(e, h) == *h.ids.add(2) { 8 } else { 16 };
        let skipped = skip(s, h);
        let mut failed = false;
        let result;
        if id(e, h) == *h.ids.add(2) {
            result = (h.bool_eval)(h.evaluator, arg(e, h), &mut failed, e, skipped, false);
        } else {
            let mut context = MaybeUninit::<EvalArg>::uninit();
            (h.fill)(h.evaluator, context.as_mut_ptr(), e, skipped);
            let info = if (*s).loop_flags & 1 != 0 {
                failed = false;
                (*s).for_info[(*s).index as usize]
            } else {
                let info =
                    (h.for_eval)(h.iteration, arg(e, h), &mut failed, e, context.as_mut_ptr());
                (*s).for_info[(*s).index as usize] = info;
                info
            };
            result = !failed
                && !info.is_null()
                && !skipped
                && (h.for_next)(h.iteration, info, arg(e, h));
            if !result {
                (h.for_free)(h.iteration, info);
                (*s).for_info[(*s).index as usize] = ptr::null_mut();
            }
            (h.clear)(h.evaluator, context.as_mut_ptr(), e);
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
command!(reovim_ex_continue, e, h, {
    let s = stack(e, h);
    if (*s).loop_level <= 0 || (*s).index < 0 {
        error(e, 7, h);
    } else {
        let index = reovim_cleanup_conditionals(s, 8 | 16, 0, h.cleanup);
        assert!(index >= 0);
        if (*s).flags[index as usize] & (8 | 16) != 0 {
            reovim_rewind_conditionals(
                s.cast(),
                index,
                256,
                ptr::addr_of_mut!((*s).try_level),
                (*(*(*h.cleanup).pending).lifecycle).primitive,
            );
            (*s).loop_flags |= 4;
        } else {
            (*s).pending[index as usize] = 16;
            reovim_report_make_pending(16, ptr::null_mut(), (*h.cleanup).pending);
        }
    }
});
command!(reovim_ex_break, e, h, {
    let s = stack(e, h);
    if (*s).loop_level <= 0 || (*s).index < 0 {
        error(e, 8, h);
    } else {
        let index = reovim_cleanup_conditionals(s, 8 | 16, 1, h.cleanup);
        if index >= 0 && (*s).flags[index as usize] & (8 | 16) == 0 {
            (*s).pending[index as usize] = 8;
            reovim_report_make_pending(8, ptr::null_mut(), (*h.cleanup).pending);
        }
    }
});
command!(reovim_ex_endwhile, e, h, {
    let s = stack(e, h);
    let (missing, kind) = if id(e, h) == *h.ids.add(3) {
        (9, 8)
    } else {
        (10, 16)
    };
    if (*s).loop_level <= 0 || (*s).index < 0 {
        error(e, missing, h);
    } else {
        let mut flags = (*s).flags[(*s).index as usize];
        if flags & kind == 0 {
            if flags & 8 != 0 {
                error(e, 11, h);
            } else if flags & 16 != 0 {
                error(e, 12, h);
            }
        }
        if flags & (8 | 16) == 0 {
            if flags & 256 == 0 {
                error(e, 13, h);
            } else if flags & 512 != 0 {
                error(e, 14, h);
            }
            let mut index = (*s).index;
            while index > 0 {
                flags = (*s).flags[index as usize];
                if flags & 256 != 0 && flags & 512 == 0 {
                    error(e, missing, h);
                    return;
                }
                if flags & kind != 0 {
                    break;
                }
                index -= 1;
            }
            reovim_cleanup_conditionals(s, 8 | 16, 0, h.cleanup);
            reovim_rewind_conditionals(
                s.cast(),
                index,
                256,
                ptr::addr_of_mut!((*s).try_level),
                (*(*(*h.cleanup).pending).lifecycle).primitive,
            );
        } else if (*s).flags[(*s).index as usize] & 1 != 0
            && (*s).flags[(*s).index as usize] & 2 == 0
            && (h.debug)(e)
        {
            reovim_do_intthrow(s.cast(), (*(*h.cleanup).pending).lifecycle);
        }
        (*s).loop_flags |= 2;
    }
});
command!(reovim_ex_throw, e, h, {
    let source = arg(e, h);
    let life = &*(*(*h.cleanup).pending).lifecycle;
    let p = &*life.primitive;
    let value = if !matches!(*source, 0 | b'|' | b'\n') {
        (h.string)(h.evaluator, source, e, *field::<i32>(e, 2, h) != 0)
    } else {
        (life.error)((h.text)(15));
        ptr::null_mut()
    };
    if *field::<i32>(e, 2, h) == 0 && !value.is_null() {
        if reovim_throw_exception(value.cast(), 0, ptr::null(), life) == 0 {
            ((*p.allocation).free)(value.cast());
        } else {
            reovim_do_throw(stack(e, h), h.cleanup);
        }
    }
});
command!(reovim_ex_try, e, h, {
    let s = stack(e, h);
    if (*s).index == 49 {
        error(e, 16, h);
    } else {
        (*s).index += 1;
        (*s).try_level += 1;
        (*s).flags[(*s).index as usize] = 256;
        (*s).pending[(*s).index as usize] = 0;
        if !skip(s, h) {
            (*s).flags[(*s).index as usize] |= 3;
            let p = &*(*(*(*h.cleanup).pending).lifecycle).primitive;
            if *p.silent != 0 {
                let element =
                    reovim_xmalloc(size_of::<SilentState>(), p.allocation).cast::<SilentState>();
                (*element).saved = *p.silent;
                (*element).next = (*s).silent_states;
                (*s).silent_states = element;
                (*s).flags[(*s).index as usize] |= 16384;
                *p.silent.cast_mut() = 0;
            }
        }
    }
});
command!(reovim_ex_endfunction, e, h, {
    let _ = e;
    (h.endfunction_error)();
});
crate::foundations::layout!(
    reovim_ex_command_host_layout,
    CommandHost {
        cleanup,
        evaluator,
        iteration,
        values,
        bool_eval,
        fill,
        clear,
        eval,
        string,
        for_eval,
        for_next,
        for_free,
        value_clear,
        offsets,
        ids,
        did_endif,
        debug,
        text,
        ends,
        expression_error,
        endfunction_error
    }
);
