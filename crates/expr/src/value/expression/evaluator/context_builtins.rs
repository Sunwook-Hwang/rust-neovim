//! Context builtin type selection and transactional context replacement.
use self::context_builtins_funcs_retired::kCtxAll;
use super::*;
use crate::allocation::Arena;
use crate::script::api_own::OwnedError;
use crate::script::api_value::ApiValue;
use crate::upcalls_l6_api::{
    reovim_upcall_l6a_reovim_api_object_to_vim_native as object_to_vim,
    reovim_upcall_l6a_reovim_api_vim_to_object_native as vim_to_object,
};
use crate::value::context::{Context, ctx_replace, ctx_show, ctx_size};
use crate::value::expression::safe_tv;
use reovim_features::safe_facade::{TypvalKind, TypvalRef};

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

pub fn reovim_f_ctxget(args: &mut [Value], ret: &mut Value) {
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
    let mut arena = Arena::new();
    match ctx_show(index, &mut arena) {
        Some(dict) => object_to_vim(dict.into(), ret),
        None => context_builtins_funcs_retired::context_invalid_index(),
    }
    // `dict` points into it.
    drop(arena);
}

pub(crate) fn reovim_f_ctxpop(_args: *mut Value, _ret: *mut Value) {
    if !crate::value::context::ctx_pop(kCtxAll) {
        safe_tv::emit_error(c"Context stack is empty");
    }
}

pub fn reovim_f_ctxpush(args: &mut [Value], _ret: &mut Value) {
    let flags = match args.first() {
        Some(arg0) if TypvalRef::from_ref(arg0).kind() == TypvalKind::List => {
            let mut mask = 0;
            for item in safe_tv::list_values(arg0) {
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

pub fn reovim_f_ctxset(args: &mut [Value], _ret: &mut Value) {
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
    if index >= ctx_size() {
        context_builtins_funcs_retired::context_invalid_index();
        return;
    }
    let saved = reovim_base::editor_globals::did_emsg();
    reovim_base::editor_globals::set_did_emsg(0);
    let mut arena = Arena::new();
    let mut error = OwnedError::default();
    let object = vim_to_object(&mut args[0], Some(&mut arena), true);
    let context = match ApiValue::decode(&object) {
        Some(ApiValue::Dict(dict)) => Context::from_dict(dict, error.slot()),
        _ => Context::default(),
    };
    // `object` points into it.
    drop(arena);
    match error.message() {
        Some(message) => safe_tv::emit_string_error(c"%s", message),
        // Looked up again: nothing of the entry was held while the value was converted.
        None => ctx_replace(index, context),
    }
    reovim_base::editor_globals::set_did_emsg(saved);
}

pub fn reovim_f_ctxsize(ret: &mut Value) {
    safe_tv::set_number(ret, ctx_size() as i64);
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
