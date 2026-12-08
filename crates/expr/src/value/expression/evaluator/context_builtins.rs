//! Context builtin type selection and transactional context replacement.
use self::context_builtins_funcs_retired::{did_emsg, kCtxAll};
use super::*;
use crate::allocation::{self, Arena};
use crate::decoration::{ApiArray, ApiData, ApiError, ApiObject, ApiString};
pub use crate::value::context::Context;
use crate::value::expression::safe_tv;
use reovim_features::safe_facade::{TypvalKind, TypvalRef};

const DICTIONARY_KIND: i32 = 6;
const NO_ERROR: i32 = -1;
const DID_EMSG: *mut i32 = did_emsg.get().cast();

/// Pure Safe Rust mapping from `ctxpush()` type name to Neovim context flag bit.
#[inline]
pub(crate) fn parse_ctx_flag(name: &[u8]) -> Option<i32> {
    match name {
        b"regs" => Some(1),
        b"jumps" => Some(2),
        b"bufs" => Some(4),
        b"gvars" => Some(8),
        b"sfuncs" => Some(16),
        b"funcs" => Some(32),
        _ => None,
    }
}

pub(crate) fn reovim_f_ctxget(args: &mut [Value], ret: &mut Value) {
    let index = match args.first() {
        Some(arg0) => match TypvalRef::from_ref(arg0).as_number() {
            Some(n) => n as usize,
            None => {
                safe_tv::emit_string_error(
                    c"E475: Invalid argument: %s",
                    c"expected nothing or a Number as an argument",
                );
                return;
            }
        },
        None => 0,
    };
    let ctx = funcs_retired::native::ctx_get(index);
    if ctx.is_null() {
        context_builtins_funcs_retired::context_invalid_index();
        return;
    }
    let mut arena = Arena {
        block: ptr::null_mut(),
        position: 0,
        size: 0,
    };
    let mut error = ApiError {
        kind: NO_ERROR,
        message: ptr::null_mut(),
    };
    // SAFETY: `ctx` is a valid `Context*` from `ctx_get`; `arena`, `ret`, and `error` are live on the main thread.
    unsafe {
        let dict = funcs_retired::native::ctx_to_dict(ctx, &mut arena);
        funcs_retired::native::reovim_api_object_to_vim_native(
            ApiObject {
                kind: DICTIONARY_KIND,
                data: ApiData { dict },
            },
            ret,
            &mut error,
        );
        let memory = allocation::reovim_arena_finish(&mut arena);
        allocation::reovim_arena_mem_free(memory);
        funcs_retired::native::reovim_api_api_clear_error_native(&mut error);
    }
}

pub(crate) fn reovim_f_ctxpop(_args: *mut Value, _ret: *mut Value) {
    if !crate::value::context::ctx_pop(kCtxAll) {
        safe_tv::emit_error(c"Context stack is empty");
    }
}

pub(crate) fn reovim_f_ctxpush(args: &mut [Value], _ret: &mut Value) {
    let flags = match args.first() {
        Some(arg0) if TypvalRef::from_ref(arg0).kind() == TypvalKind::List => {
            let mut mask = 0;
            for item in safe_tv::ListIter::from_val(arg0) {
                if let Some(name) = TypvalRef::from_ref(item).as_nonnull_str_bytes()
                    && let Some(flag) = parse_ctx_flag(name)
                {
                    mask |= flag;
                }
            }
            mask
        }
        Some(_) => {
            safe_tv::emit_string_error(
                c"E475: Invalid argument: %s",
                c"expected nothing or a List as an argument",
            );
            return;
        }
        None => kCtxAll,
    };
    crate::value::context::ctx_push(flags);
}

pub(crate) fn reovim_f_ctxset(args: &mut [Value], _ret: &mut Value) {
    if TypvalRef::from_ref(&args[0]).kind() != TypvalKind::Dict {
        safe_tv::emit_string_error(
            c"E475: Invalid argument: %s",
            c"expected dictionary as first argument",
        );
        return;
    }
    let index = match args.get(1) {
        Some(arg1) => match TypvalRef::from_ref(arg1).as_number() {
            Some(n) => n as usize,
            None => {
                safe_tv::emit_string_error(
                    c"E475: Invalid argument: %s",
                    c"expected nothing or a Number as second argument",
                );
                return;
            }
        },
        None => 0,
    };
    let ctx = funcs_retired::native::ctx_get(index);
    if ctx.is_null() {
        context_builtins_funcs_retired::context_invalid_index();
        return;
    }
    let mut arena = Arena {
        block: ptr::null_mut(),
        position: 0,
        size: 0,
    };
    let empty_str = ApiString {
        data: ptr::null_mut(),
        size: 0,
    };
    let mut temporary = Context {
        regs: empty_str,
        jumps: empty_str,
        bufs: empty_str,
        gvars: empty_str,
        funcs: ApiArray {
            items: ptr::null_mut(),
            size: 0,
            capacity: 0,
        },
    };
    let mut error = ApiError {
        kind: NO_ERROR,
        message: ptr::null_mut(),
    };
    // SAFETY: `ctx` is a valid `Context*` from `ctx_get`; `args[0]` is a `DICT` and `DID_EMSG` is main-thread global.
    unsafe {
        let saved = *DID_EMSG;
        *DID_EMSG = 0;
        let dict =
            funcs_retired::native::reovim_api_vim_to_object_native(&mut args[0], &mut arena, true)
                .data
                .dict;
        funcs_retired::native::ctx_from_dict(dict, &mut temporary, &mut error);
        if error.kind != NO_ERROR {
            (crate::value::typval_retired::reovim_value_string_error)(
                c"%s".as_ptr().cast(),
                error.message,
            );
            funcs_retired::native::ctx_free(&mut temporary);
        } else {
            funcs_retired::native::ctx_free(ctx);
            ptr::copy_nonoverlapping(&temporary, ctx, 1);
        }
        let memory = allocation::reovim_arena_finish(&mut arena);
        allocation::reovim_arena_mem_free(memory);
        funcs_retired::native::reovim_api_api_clear_error_native(&mut error);
        *DID_EMSG = saved;
    }
}

pub(crate) fn reovim_f_ctxsize(ret: &mut Value) {
    safe_tv::set_number(ret, funcs_retired::native::ctx_size() as i64);
}

#[path = "context_builtins_funcs_retired.rs"]
pub(crate) mod context_builtins_funcs_retired;

#[cfg(test)]
mod tests {
    use super::parse_ctx_flag;

    #[test]
    fn parse_ctx_flag_maps_known_context_names() {
        assert_eq!(parse_ctx_flag(b"regs"), Some(1));
        assert_eq!(parse_ctx_flag(b"jumps"), Some(2));
        assert_eq!(parse_ctx_flag(b"bufs"), Some(4));
        assert_eq!(parse_ctx_flag(b"gvars"), Some(8));
        assert_eq!(parse_ctx_flag(b"sfuncs"), Some(16));
        assert_eq!(parse_ctx_flag(b"funcs"), Some(32));
        assert_eq!(parse_ctx_flag(b"unknown"), None);
    }
}
