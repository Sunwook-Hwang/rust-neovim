//! Child environment assembly shares Rust dictionary and process-environment logic.
use self::job_environment_funcs_retired::{PTY_IGNORED_ENV_VARS, REQUIRED_ENV_VARS, job_server};
use super::*;
use core::ffi::CStr;

const TRUECOLOR: *const i32 = funcs_retired::native::p_tgc.get().cast_const().cast();
const MICROSOFT: bool = cfg!(windows);

fn replace(dict: &mut Dict, key: &CStr, text: &CStr) {
    let key_ptr: *const u8 = key.as_ptr().cast();
    let len = key.to_bytes().len();
    // SAFETY: `dict` is a live `Dict` and `text` is a valid NUL-terminated C string.
    unsafe {
        let item = crate::value::reovim_tv_dict_find(dict, key_ptr, len as isize);
        if !item.is_null() {
            crate::value::reovim_tv_dict_item_remove(dict, item);
        }
        crate::value::reovim_tv_dict_add_str_len(dict, key_ptr, len, text.as_ptr().cast(), -1);
    }
}

/// # Safety
/// Caller supplies valid optional `custom` dict item and `term` C string on the editor main thread.
pub unsafe fn reovim_job_environment(
    custom: *const DictItem,
    clear: bool,
    pty: bool,
    address: bool,
    term: *const u8,
) -> *mut Dict {
    // SAFETY: Caller supplies valid optional `custom` dict item and `term` C string on main thread.
    unsafe {
        let env = crate::value::reovim_tv_dict_alloc();
        if !clear {
            let mut temporary = Value {
                kind: UNKNOWN,
                lock: 0,
                data: Payload { number: 0 },
            };
            environment::reovim_f_environ(ptr::null_mut(), &mut temporary);
            crate::value::reovim_tv_dict_extend(env, temporary.data.dict, c"force".as_ptr().cast());
            crate::value::reovim_tv_dict_free(temporary.data.dict);
            if pty {
                for key in PTY_IGNORED_ENV_VARS {
                    let item = crate::value::reovim_tv_dict_find(env, key.as_ptr().cast(), -1);
                    if !item.is_null() {
                        crate::value::reovim_tv_dict_item_remove(env, item);
                    }
                }
                if *TRUECOLOR != 0 {
                    crate::value::reovim_tv_dict_add_str_len(
                        env,
                        c"COLORTERM".as_ptr().cast(),
                        9,
                        c"truecolor".as_ptr().cast(),
                        -1,
                    );
                }
            }
        }
        if pty && !term.is_null() {
            replace(&mut *env, c"TERM", CStr::from_ptr(term.cast()));
        }
        if address {
            let name = job_server();
            if *name != 0 {
                replace(&mut *env, c"NVIM", CStr::from_ptr(name.cast()));
            }
        }
        if !custom.is_null() {
            if MICROSOFT {
                crate::value::each_dict((*custom).value.data.dict, |_, item| {
                    let key = crate::value::expression::evaluator::environment::environment_funcs_retired::environment_uppercase(CStr::from_ptr(crate::value::dict_key(item).cast()));
                    let len = crate::garray::string_len(key);
                    let old = crate::value::reovim_tv_dict_find(env, key, len as isize);
                    if !old.is_null() {
                        crate::value::reovim_tv_dict_item_remove(env, old);
                    }
                    let text = funcs_retired::native::tv_get_string(ptr::addr_of!((*item).value));
                    crate::value::reovim_tv_dict_add_str_len(env, key, len, text, -1);
                    crate::allocation::xfree(key.cast());
                    true
                });
            } else {
                crate::value::reovim_tv_dict_extend(
                    env,
                    (*custom).value.data.dict,
                    c"force".as_ptr().cast(),
                );
            }
        }
        if pty {
            for key in REQUIRED_ENV_VARS {
                let key_ptr: *const u8 = key.as_ptr().cast();
                let len = key.to_bytes().len();
                if crate::value::reovim_tv_dict_find(env, key_ptr, len as isize).is_null() {
                    let text = funcs_retired::native::os_getenv(key_ptr);
                    if !text.is_null() {
                        crate::value::reovim_tv_dict_add_allocated_str(env, key_ptr, len, text);
                    }
                }
            }
        }
        env
    }
}

#[path = "job_environment_funcs_retired.rs"]
pub mod job_environment_funcs_retired;
