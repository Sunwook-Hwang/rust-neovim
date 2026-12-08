//! Provider dispatch preserves caller scope across reentrant Vimscript calls.
use super::*;
use crate::value::ListMut;
pub use crate::value::expr_types::StackEntry;
use crate::value::expression::safe_tv;
use reovim_features::safe_facade::TypvalRef;

#[repr(C)]
#[derive(Clone, Copy)]
pub struct CallerScope {
    pub(super) script: parser::ScriptContext,
    pub(super) entry: StackEntry,
    pub(super) filename: *mut u8,
    pub(super) pattern: *mut u8,
    pub(super) full: bool,
    pub(super) buffer: i32,
    pub(super) call: *mut c_void,
}

pub type ProviderHost = u8;

/// Pure Safe Rust check and prefix normalization for known Neovim provider features
/// (e.g. `"python3_compiled"` -> `Some(b"python3")`).
#[inline]
pub(crate) fn normalize_provider_feature(bytes: &[u8]) -> Option<&[u8]> {
    if !matches!(
        bytes,
        b"clipboard"
            | b"python3"
            | b"python3_compiled"
            | b"python3_dynamic"
            | b"perl"
            | b"ruby"
            | b"node"
    ) {
        return None;
    }
    let end = bytes.iter().position(|&b| b == b'_').unwrap_or(bytes.len());
    Some(&bytes[..end])
}

fn format_provider_name(buffer: &mut [u8], prefix: &[u8], middle: &[u8], suffix: &[u8]) -> i32 {
    let mut count = 0usize;
    for part in [prefix, middle, suffix] {
        for &byte in part {
            if count + 1 < buffer.len() {
                buffer[count] = byte;
            }
            count += 1;
        }
    }
    if !buffer.is_empty() {
        buffer[count.min(buffer.len() - 1)] = 0;
    }
    count as i32
}

/// # Safety
/// `feature` must be a valid NUL-terminated C string on the main thread.
pub unsafe extern "C" fn reovim_provider_has(
    _host: *const ProviderHost,
    feature: *const u8,
    throw_fast: bool,
) -> bool {
    // SAFETY: Caller supplies a valid NUL-terminated `feature` string on the main thread.
    let bytes = unsafe { std::ffi::CStr::from_ptr(feature.cast()).to_bytes() };
    let Some(norm_slice) = normalize_provider_feature(bytes) else {
        return false;
    };
    let mut normalized = [0u8; 32];
    format_provider_name(&mut normalized, b"", norm_slice, b"");
    let mut buffer = [0u8; 256];
    let mut tv = userfunc::empty_value();
    // SAFETY: `norm_slice` is ASCII provider identifier; evaluator/autoload globals are live on the main thread.
    unsafe {
        if throw_fast && !super::retired::hosts::nlua_is_deferred_safe() {
            super::retired::hosts::reovim_provider_diagnostic(0, ptr::null(), ptr::null());
            return false;
        }
        let mut len = format_provider_name(&mut buffer, b"g:loaded_", norm_slice, b"_provider");
        if reovim_eval_variable(buffer.as_ptr(), len, &mut tv, ptr::null_mut(), false, true) == 0 {
            let native = false;
            if !native {
                len = format_provider_name(&mut buffer, b"provider#", norm_slice, b"#bogus");
                crate::runtime::retired::c_script_autoload(buffer.as_ptr(), len as usize, false);
            }
            len = format_provider_name(&mut buffer, b"g:loaded_", norm_slice, b"_provider");
            if reovim_eval_variable(buffer.as_ptr(), len, &mut tv, ptr::null_mut(), false, true)
                == 0
            {
                format_provider_name(&mut buffer, b"provider#", norm_slice, b"#Call");
                if !userfunc::reovim_user_find_func(buffer.as_ptr()).is_null()
                    && *crate::startup::globals_retired::p_lpl
                        .get()
                        .cast_const()
                        .cast::<i32>()
                        != 0
                {
                    super::retired::hosts::reovim_provider_diagnostic(
                        1,
                        normalized.as_ptr(),
                        ptr::null(),
                    );
                }
                return false;
            }
        }
        let mut ok = TypvalRef::from_ref(&tv).as_number() == Some(2);
        if ok {
            format_provider_name(&mut buffer, b"provider#", norm_slice, b"#Call");
            if userfunc::reovim_user_find_func(buffer.as_ptr()).is_null() {
                super::retired::hosts::reovim_provider_diagnostic(
                    2,
                    normalized.as_ptr(),
                    buffer.as_ptr(),
                );
                ok = false;
            }
        }
        ok
    }
}

/// # Safety
/// `key`, `method`, and `arguments` must obey main-thread provider dispatch contracts.
pub unsafe extern "C" fn reovim_provider_call(
    _host: *const ProviderHost,
    key: *mut u8,
    method: *mut u8,
    arguments: *mut List,
    discard: bool,
) -> Value {
    use super::retired::hosts;
    // SAFETY: Caller supplies valid NUL-terminated `key`/`method` and optional `arguments` list.
    let mut ret = unsafe {
        if !reovim_provider_has(ptr::null(), key, false) {
            hosts::reovim_provider_diagnostic(3, key, ptr::null());
            return Value {
                kind: NUMBER,
                lock: 0,
                data: Payload { number: 0 },
            };
        }
        let scope = hosts::provider_caller_scope.get().cast::<CallerScope>();
        let script = hosts::current_sctx
            .get()
            .cast_const()
            .cast::<parser::ScriptContext>();
        let stack = hosts::exestack.get().cast_const().cast::<GArray>();
        let key_bytes = std::ffi::CStr::from_ptr(key.cast()).to_bytes();
        let mut buffer = [0u8; 256];
        let len = format_provider_name(&mut buffer, b"provider#", key_bytes, b"#Call");
        let saved = *scope;
        *scope = CallerScope {
            script: *script,
            entry: *(*stack)
                .data
                .cast::<StackEntry>()
                .add(((*stack).len - 1) as usize),
            filename: *hosts::autocmd_fname_ptr(),
            pattern: *hosts::autocmd_match_ptr(),
            full: reovim_base::editor_globals::autocmd_fname_full() != 0,
            buffer: reovim_base::editor_globals::autocmd_bufnr(),
            call: userfunc::reovim_user_get_current_funccal().cast(),
        };
        let mut entry = empty_saved_call();
        userfunc::reovim_user_save_funccal(&mut entry);
        reovim_base::editor_globals::set_provider_call_nesting(
            reovim_base::editor_globals::provider_call_nesting() + 1,
        );
        let mut args = [
            Value {
                kind: STRING,
                lock: 0,
                data: Payload { string: method },
            },
            Value {
                kind: LIST,
                lock: 0,
                data: Payload { list: arguments },
            },
            userfunc::empty_value(),
        ];
        let mut ret = userfunc::empty_value();
        if !arguments.is_null() {
            (*arguments).refs += 1;
        }
        let line = crate::value::expression::evaluator::eval_host::cursor_line();
        let mut execution = FuncExec {
            firstline: line,
            lastline: line,
            ..FuncExec::evaluated()
        };
        userfunc::reovim_user_call_func(
            buffer.as_ptr(),
            len,
            &mut ret,
            2,
            args.as_mut_ptr(),
            &mut execution,
        );
        crate::value::reovim_tv_list_unref(arguments);
        userfunc::reovim_user_restore_funccal();
        *scope = saved;
        reovim_base::editor_globals::set_provider_call_nesting(
            reovim_base::editor_globals::provider_call_nesting() - 1,
        );
        assert!(reovim_base::editor_globals::provider_call_nesting() >= 0);
        ret
    };
    if discard {
        safe_tv::clear_val(&mut ret);
    }
    ret
}

pub(crate) fn script_host_eval(key: &core::ffi::CStr, arg0: &Value, ret: &mut Value) {
    if safe_tv::is_secure() {
        return;
    }
    let Some(bytes) = TypvalRef::from_ref(arg0).as_str_bytes() else {
        safe_tv::emit_error(c"E474: Invalid argument");
        return;
    };
    // SAFETY: `reovim_tv_list_alloc(1)` returns a fresh live `List` on the editor main thread.
    let list_ptr = unsafe { crate::value::reovim_tv_list_alloc(1) };
    // SAFETY: `list_ptr` was just returned by `reovim_tv_list_alloc(1)` and is live for this call.
    let Some(mut list) = (unsafe { ListMut::from_raw(list_ptr) }) else {
        return;
    };
    list.append_bytes(bytes);
    // SAFETY: `key` is a valid NUL-terminated `CStr`, `eval` is static, and `list` is a live `List`.
    *ret = unsafe {
        reovim_provider_call(
            ptr::null(),
            key.as_ptr().cast_mut().cast(),
            c"eval".as_ptr().cast_mut().cast(),
            list.as_ptr(),
            false,
        )
    };
}

pub(crate) fn reovim_f_py3eval(args: &mut [Value], ret: &mut Value) {
    script_host_eval(c"python3", &args[0], ret);
}

pub(crate) fn reovim_f_perleval(args: &mut [Value], ret: &mut Value) {
    script_host_eval(c"perl", &args[0], ret);
}

pub(crate) fn reovim_f_rubyeval(args: &mut [Value], ret: &mut Value) {
    script_host_eval(c"ruby", &args[0], ret);
}

pub mod direct {
    use super::{List, Value, reovim_provider_call, reovim_provider_has};

    pub unsafe fn eval_call_provider(
        key: *mut u8,
        method: *mut u8,
        arguments: *mut List,
        discard: bool,
    ) -> Value {
        // SAFETY: Caller satisfies `reovim_provider_call` main-thread contract.
        unsafe {
            reovim_provider_call(
                crate::host_tables::provider(),
                key,
                method,
                arguments,
                discard,
            )
        }
    }

    pub unsafe fn eval_has_provider(feature: *const u8, throw_fast: bool) -> bool {
        // SAFETY: Caller satisfies `reovim_provider_has` main-thread contract.
        unsafe { reovim_provider_has(crate::host_tables::provider(), feature, throw_fast) }
    }
}

#[cfg(test)]
mod provider_name_tests {
    use super::{format_provider_name, normalize_provider_feature};

    #[test]
    fn format_provider_name_concatenates_and_truncates_with_nul() {
        let mut buf = [0xffu8; 32];
        let n = format_provider_name(&mut buf, b"provider#", b"python3", b"#Call");
        assert_eq!(n, 21);
        assert_eq!(&buf[..22], b"provider#python3#Call\0");

        let mut small = [0xffu8; 8];
        let n = format_provider_name(&mut small, b"g:loaded_", b"node", b"_provider");
        assert_eq!(n, 22);
        assert_eq!(&small, b"g:loade\0");
    }

    #[test]
    fn normalize_provider_feature_filters_and_strips_suffix() {
        assert_eq!(
            normalize_provider_feature(b"python3_compiled"),
            Some(&b"python3"[..])
        );
        assert_eq!(
            normalize_provider_feature(b"python3_dynamic"),
            Some(&b"python3"[..])
        );
        assert_eq!(normalize_provider_feature(b"node"), Some(&b"node"[..]));
        assert_eq!(normalize_provider_feature(b"unknown"), None);
    }
}
