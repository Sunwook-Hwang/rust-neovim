//! Child environment assembly shares Rust dictionary and process-environment logic.
use self::job_environment_funcs_retired::{PTY_IGNORED_ENV_VARS, REQUIRED_ENV_VARS, job_server};
use super::*;
use core::ffi::CStr;
use reovim_features::safe_facade::{DictMut as FacadeDictMut, DictRef as FacadeDictRef};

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
            let mut temporary = crate::value::expression::empty_value();
            environment::reovim_f_environ(&mut temporary);
            if let Some(temp_dict) = TypvalRef::from_ref(&temporary).as_dict_ptr() {
                crate::value::reovim_tv_dict_extend(env, temp_dict, c"force".as_ptr().cast());
                crate::value::reovim_tv_dict_free(temp_dict);
            }
            if pty {
                for key in PTY_IGNORED_ENV_VARS {
                    let item = crate::value::reovim_tv_dict_find(env, key.as_ptr().cast(), -1);
                    if !item.is_null() {
                        crate::value::reovim_tv_dict_item_remove(env, item);
                    }
                }
                if *TRUECOLOR != 0
                    && let Some(mut env_mut) = FacadeDictMut::from_mut_ptr(env)
                {
                    env_mut.add_cstr_ptr("COLORTERM", c"truecolor".as_ptr().cast());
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
        if !custom.is_null()
            && let Some(custom_dict) = TypvalRef::from_ref(&(*custom).value).as_dict_ptr()
        {
            if MICROSOFT {
                crate::value::each_dict(custom_dict, |_, item| {
                    let key = crate::value::expression::evaluator::environment::environment_funcs_retired::environment_uppercase(
                        CStr::from_ptr(crate::value::dict_key(item).cast()),
                    );
                    let len = crate::garray::string_len(key);
                    let old = crate::value::reovim_tv_dict_find(env, key, len as isize);
                    if !old.is_null() {
                        crate::value::reovim_tv_dict_item_remove(env, old);
                    }
                    let text = safe_tv::get_string(&(*item).value).as_ptr().cast();
                    crate::value::reovim_tv_dict_add_str_len(env, key, len, text, -1);
                    crate::allocation::xfree(key.cast());
                    true
                });
            } else {
                crate::value::reovim_tv_dict_extend(env, custom_dict, c"force".as_ptr().cast());
            }
        }
        if pty && let Some(env_ref) = FacadeDictRef::from_ptr(env) {
            for key in REQUIRED_ENV_VARS {
                let missing = match key.to_str() {
                    Ok(k) => !env_ref.contains(k),
                    Err(_) => crate::value::reovim_tv_dict_find(
                        env,
                        key.as_ptr().cast(),
                        key.to_bytes().len() as isize,
                    )
                    .is_null(),
                };
                if missing {
                    let key_ptr: *const u8 = key.as_ptr().cast();
                    let text = funcs_retired::native::os_getenv(key_ptr);
                    if !text.is_null() {
                        crate::value::reovim_tv_dict_add_allocated_str(
                            env,
                            key_ptr,
                            key.to_bytes().len(),
                            text,
                        );
                    }
                }
            }
        }
        env
    }
}

#[path = "job_environment_funcs_retired.rs"]
pub mod job_environment_funcs_retired;
