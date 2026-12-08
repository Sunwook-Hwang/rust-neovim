//! Context builtin type selection and transactional context replacement.
use self::context_builtins_funcs_retired::{did_emsg, kCtxAll};
use super::*;
use crate::allocation::{self, Arena};
use crate::decoration::{ApiArray, ApiData, ApiError, ApiObject, ApiString};
pub use crate::value::context::Context;

const ALL: *const i32 = &raw const kCtxAll;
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
    // SAFETY: `args` and `ret` are valid references on the editor main thread.
    unsafe {
        let index = match args.first() {
            Some(arg0) if arg0.kind == NUMBER => arg0.data.number as usize,
            Some(_) => {
                (crate::value::typval_retired::reovim_value_string_error)(
                    c"E475: Invalid argument: %s".as_ptr().cast(),
                    c"expected nothing or a Number as an argument"
                        .as_ptr()
                        .cast(),
                );
                return;
            }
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
        let dict = funcs_retired::native::ctx_to_dict(ctx, &mut arena);
        let mut error = ApiError {
            kind: NO_ERROR,
            message: ptr::null_mut(),
        };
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
    // SAFETY: `ctx_restore` accepts null context target and restores from the global context stack.
    unsafe {
        if !funcs_retired::native::ctx_restore(ptr::null_mut(), *ALL) {
            (crate::value::typval_retired::reovim_value_message)(
                c"Context stack is empty".as_ptr().cast(),
            );
        }
    }
}

pub(crate) fn reovim_f_ctxpush(args: &mut [Value], _ret: &mut Value) {
    // SAFETY: `args` is a valid slice on the editor main thread.
    unsafe {
        let mut flags = *ALL;
        match args.first() {
            Some(arg0) if arg0.kind == LIST => {
                flags = 0;
                let list = arg0.data.list;
                let mut item = if list.is_null() {
                    ptr::null_mut()
                } else {
                    (*list).first
                };
                while !item.is_null() {
                    let tv = ptr::addr_of!((*item).value);
                    if (*tv).kind == STRING && !(*tv).data.string.is_null() {
                        let name = std::ffi::CStr::from_ptr((*tv).data.string.cast()).to_bytes();
                        if let Some(flag) = parse_ctx_flag(name) {
                            flags |= flag;
                        }
                    }
                    item = (*item).next;
                }
            }
            Some(_) => {
                (crate::value::typval_retired::reovim_value_string_error)(
                    c"E475: Invalid argument: %s".as_ptr().cast(),
                    c"expected nothing or a List as an argument".as_ptr().cast(),
                );
                return;
            }
            None => {}
        }
        funcs_retired::native::ctx_save(ptr::null_mut(), flags);
    }
}

pub(crate) fn reovim_f_ctxset(args: &mut [Value], _ret: &mut Value) {
    // SAFETY: `args` is a valid slice on the editor main thread.
    unsafe {
        if args[0].kind != DICT {
            (crate::value::typval_retired::reovim_value_string_error)(
                c"E475: Invalid argument: %s".as_ptr().cast(),
                c"expected dictionary as first argument".as_ptr().cast(),
            );
            return;
        }
        let index = match args.get(1) {
            Some(arg1) if arg1.kind == NUMBER => arg1.data.number as usize,
            Some(_) => {
                (crate::value::typval_retired::reovim_value_string_error)(
                    c"E475: Invalid argument: %s".as_ptr().cast(),
                    c"expected nothing or a Number as second argument"
                        .as_ptr()
                        .cast(),
                );
                return;
            }
            None => 0,
        };
        let ctx = funcs_retired::native::ctx_get(index);
        if ctx.is_null() {
            context_builtins_funcs_retired::context_invalid_index();
            return;
        }
        let saved = *DID_EMSG;
        *DID_EMSG = 0;
        let mut arena = Arena {
            block: ptr::null_mut(),
            position: 0,
            size: 0,
        };
        let dict =
            funcs_retired::native::reovim_api_vim_to_object_native(&mut args[0], &mut arena, true)
                .data
                .dict;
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
    ret.kind = NUMBER;
    ret.data.number = funcs_retired::native::ctx_size() as i64;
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
