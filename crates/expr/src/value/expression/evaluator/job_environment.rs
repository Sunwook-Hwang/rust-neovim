//! Child environment assembly shares Rust dictionary and process-environment logic.
use self::job_environment_funcs_retired::{PTY_IGNORED_ENV_VARS, REQUIRED_ENV_VARS, job_server};
use super::*;
use core::ffi::CStr;

const MICROSOFT: bool = cfg!(windows);

/// Gives `key` the value `text`.
fn replace(dict: &mut Dict, key: &CStr, text: &CStr) {
    remove(dict, key);
    dict.add_allocated_string(
        key.to_bytes(),
        crate::value::duplicate_bytes(text.to_bytes()),
    );
}

fn remove(dict: &mut Dict, key: &CStr) {
    if let Some(mut old) = dict.remove(key.to_bytes()) {
        old.clear();
    }
}

/// # Safety
/// Caller supplies a valid optional `term` C string on the editor main thread.
pub unsafe fn reovim_job_environment(
    custom: Option<&Value>,
    clear: bool,
    pty: bool,
    address: bool,
    term: *const u8,
) -> *mut Dict {
    // SAFETY: Caller supplies a valid optional `term` C string on main thread.
    unsafe {
        let env = Dict::alloc_new(0);
        if !clear {
            let mut temporary = crate::value::expression::empty_value();
            environment::reovim_f_environ(&mut temporary);
            if let Some(temp_dict) = TypvalRef::from_ref(&temporary).as_dict_ptr() {
                add_all(env, temp_dict);
                crate::value::reovim_tv_dict_free(temp_dict);
            }
            if pty {
                for key in PTY_IGNORED_ENV_VARS {
                    remove(env, key);
                }
                if reovim_base::option_values::TERMGUICOLORS.get() {
                    env.add_text(b"COLORTERM", Some(c"truecolor"));
                }
            }
        }
        if pty && !term.is_null() {
            replace(env, c"TERM", CStr::from_ptr(term.cast()));
        }
        if address {
            let name = job_server();
            if *name != 0 {
                replace(env, c"NVIM", CStr::from_ptr(name.cast()));
            }
        }
        if let Some(custom_dict) =
            custom.and_then(|custom| TypvalRef::from_ref(custom).as_dict_ptr())
        {
            if MICROSOFT {
                crate::value::each_dict(custom_dict, |_, item| {
                    let key = crate::value::expression::evaluator::environment::environment_funcs_retired::environment_uppercase(
                        CStr::from_ptr(crate::value::dict_key(item).cast()),
                    );
                    let text = safe_tv::get_string(&(*item).value);
                    replace(env, CStr::from_ptr(key.cast()), text);
                    crate::allocation::xfree(key.cast());
                    true
                });
            } else {
                add_all(env, custom_dict);
            }
        }
        if pty {
            for key in REQUIRED_ENV_VARS {
                if env.find_item(key.to_bytes()).is_none() {
                    let key_ptr: *const u8 = key.as_ptr().cast();
                    let text = funcs_retired::native::os_getenv(key_ptr);
                    if !text.is_null() {
                        env.add_allocated_string(key.to_bytes(), text);
                    }
                }
            }
        }
        env
    }
}

#[path = "job_environment_funcs_retired.rs"]
pub mod job_environment_funcs_retired;

/// Copies the items of `from` into `env`.
fn add_all(env: *mut Dict, from: *mut Dict) {
    let dict = |dict| crate::value::Value::new(crate::value::TypedPayload::Dict(dict));
    crate::value::dict_walk::extend_dict(
        &dict(env),
        &dict(from),
        crate::value::dict_walk::ExtendAction::Force,
    );
}
