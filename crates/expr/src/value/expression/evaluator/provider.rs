//! Provider dispatch preserves caller scope across reentrant Vimscript calls.
use super::*;
pub use crate::value::expr_types::StackEntry;
use crate::value::expression::safe_tv;
use crate::value::{ListMut, ScalarSnapshot};
use core::cell::RefCell;
use core::ffi::CStr;
use reovim_base::editor_globals::SharedCStr;
use reovim_features::safe_facade::TypvalRef;

/// Context of the latest provider call, restored while an RPC request the
/// provider makes runs Vimscript (`provider_caller_scope`).
#[derive(Clone)]
pub struct CallerScope {
    pub(super) script: parser::ScriptContext,
    pub(super) entry: StackEntry,
    pub(super) filename: Option<SharedCStr>,
    pub(super) pattern: Option<SharedCStr>,
    pub(super) full: bool,
    pub(super) buffer: i32,
    pub(super) call: *mut c_void,
}

thread_local! {
    pub(super) static CALLER_SCOPE: RefCell<CallerScope> = const {
        RefCell::new(CallerScope {
            script: empty_script_context(),
            entry: StackEntry {
                line: 0,
                name: ptr::null_mut(),
                kind: 0,
                info: ptr::null_mut(),
            },
            filename: None,
            pattern: None,
            full: false,
            buffer: 0,
            call: ptr::null_mut(),
        })
    };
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

fn provider_has(feature: &[u8], throw_fast: bool) -> bool {
    let Some(norm_slice) = normalize_provider_feature(feature) else {
        return false;
    };
    let mut normalized = [0u8; 32];
    format_provider_name(&mut normalized, b"", norm_slice, b"");
    let mut buffer = [0u8; 256];
    let mut tv = Value::unknown();
    // SAFETY: `norm_slice` is an ASCII provider name and evaluator/autoload globals are live on the main thread.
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
/// `feature` must be a valid NUL-terminated C string on the main thread.
pub unsafe extern "C" fn reovim_provider_has(
    _host: *const ProviderHost,
    feature: *const u8,
    throw_fast: bool,
) -> bool {
    if feature.is_null() {
        return false;
    }
    // SAFETY: Caller supplies a non-null NUL-terminated `feature` string on the main thread.
    let bytes = unsafe { CStr::from_ptr(feature.cast()).to_bytes() };
    provider_has(bytes, throw_fast)
}

fn provider_call(
    key: &CStr,
    method: Option<&CStr>,
    mut arguments: Option<ListMut<'_>>,
    discard: bool,
) -> Value {
    use super::retired::hosts;
    if !provider_has(key.to_bytes(), false) {
        // SAFETY: `key` is a valid NUL-terminated `CStr` for diagnostic code 3.
        unsafe {
            hosts::reovim_provider_diagnostic(3, key.as_ptr().cast(), ptr::null());
        }
        return Value::from_scalar(ScalarSnapshot::Number(0), 0);
    }
    let mut buffer = [0u8; 256];
    let len = format_provider_name(&mut buffer, b"provider#", key.to_bytes(), b"#Call");
    let arg_ptr = arguments.as_mut().map_or(ptr::null_mut(), ListMut::as_ptr);
    let mut args = [
        match method {
            Some(m) => Value {
                kind: STRING,
                lock: 0,
                data: Payload {
                    string: m.as_ptr().cast_mut().cast(),
                },
            },
            None => Value::from_scalar(ScalarSnapshot::NullContainer(STRING), 0),
        },
        if arg_ptr.is_null() {
            Value::from_scalar(ScalarSnapshot::NullContainer(LIST), 0)
        } else {
            Value {
                kind: LIST,
                lock: 0,
                data: Payload { list: arg_ptr },
            }
        },
        Value::unknown(),
    ];
    let line = crate::value::expression::evaluator::eval_host::cursor_line();
    let mut execution = FuncExec {
        firstline: line,
        lastline: line,
        ..FuncExec::evaluated()
    };
    let mut entry = empty_saved_call();
    let autocmd_full = reovim_base::editor_globals::autocmd_fname_full() != 0;
    let autocmd_buf = reovim_base::editor_globals::autocmd_bufnr();
    let current_funccal = userfunc::reovim_user_get_current_funccal().cast();
    let mut ret = Value::unknown();

    // SAFETY: Main-thread provider dispatch; `hosts::*` globals, `exestack`, `arg_ptr`, and `args` are live.
    unsafe {
        let script = hosts::current_sctx
            .get()
            .cast_const()
            .cast::<parser::ScriptContext>();
        let stack = &*hosts::exestack.get().cast_const().cast::<GArray>();
        let stack_len = usize::try_from(stack.len).unwrap_or(0);
        let stack_entries = if stack.data.is_null() || stack_len == 0 {
            &[]
        } else {
            std::slice::from_raw_parts(stack.data.cast::<StackEntry>(), stack_len)
        };
        let top_entry = stack_entries.last().copied().unwrap_or(StackEntry {
            line: 0,
            name: ptr::null_mut(),
            kind: 0,
            info: ptr::null_mut(),
        });
        let saved = CALLER_SCOPE.replace(CallerScope {
            script: *script,
            entry: top_entry,
            filename: reovim_base::editor_globals::AUTOCMD_FNAME.get(),
            pattern: reovim_base::editor_globals::AUTOCMD_MATCH.get(),
            full: autocmd_full,
            buffer: autocmd_buf,
            call: current_funccal,
        });
        userfunc::reovim_user_save_funccal(&mut entry);
        reovim_base::editor_globals::set_provider_call_nesting(
            reovim_base::editor_globals::provider_call_nesting() + 1,
        );
        if let Some(list) = arg_ptr.as_mut() {
            list.refs += 1;
        }
        userfunc::reovim_user_call_func(
            buffer.as_ptr(),
            len,
            &mut ret,
            2,
            args.as_mut_ptr(),
            &mut execution,
        );
        crate::value::reovim_tv_list_unref(arg_ptr);
        userfunc::reovim_user_restore_funccal();
        CALLER_SCOPE.set(saved);
    }
    reovim_base::editor_globals::set_provider_call_nesting(
        reovim_base::editor_globals::provider_call_nesting() - 1,
    );
    assert!(reovim_base::editor_globals::provider_call_nesting() >= 0);
    if discard {
        safe_tv::clear_val(&mut ret);
    }
    ret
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
    if key.is_null() {
        return Value::from_scalar(ScalarSnapshot::Number(0), 0);
    }
    // SAFETY: Caller supplies valid NUL-terminated `key`/`method` and optional live `arguments` list.
    let (key_cstr, method_cstr, args) = unsafe {
        (
            CStr::from_ptr(key.cast()),
            (!method.is_null()).then(|| CStr::from_ptr(method.cast())),
            ListMut::from_raw(arguments),
        )
    };
    provider_call(key_cstr, method_cstr, args, discard)
}

pub(crate) fn script_host_eval(key: &CStr, arg0: &Value, ret: &mut Value) {
    if safe_tv::is_secure() {
        return;
    }
    let Some(bytes) = TypvalRef::from_ref(arg0).as_str_bytes() else {
        safe_tv::emit_error(c"E474: Invalid argument");
        return;
    };
    let mut arg_list = Value::unknown();
    let Some(mut list) = arg_list.alloc_list(1) else {
        return;
    };
    list.append_bytes(bytes);
    *ret = provider_call(key, Some(c"eval"), Some(list), false);
    safe_tv::clear_val(&mut arg_list);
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
