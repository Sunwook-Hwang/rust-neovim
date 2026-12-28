//! Child environment assembly shares Rust dictionary and process-environment logic.
use self::job_environment_funcs_retired::{PTY_IGNORED_ENV_VARS, REQUIRED_ENV_VARS, job_server};
use super::*;
use crate::value::owned::OwnedDict;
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

/// The environment of a new job: the one of the editor, unless `clear`, with the variables of `custom`.
pub fn reovim_job_environment(
    custom: Option<&Value>,
    clear: bool,
    pty: bool,
    address: bool,
    term: Option<&CStr>,
) -> OwnedDict {
    let mut env = OwnedDict::new();
    if !clear {
        let mut temporary = crate::value::expression::empty_value();
        environment::reovim_f_environ(&mut temporary);
        add_all(&env, &temporary);
        temporary.clear();
        if pty {
            for key in PTY_IGNORED_ENV_VARS {
                remove(&mut env, key);
            }
            if reovim_base::option_values::TERMGUICOLORS.get() {
                env.add_text(b"COLORTERM", Some(c"truecolor"));
            }
        }
    }
    if let Some(term) = term.filter(|_| pty) {
        replace(&mut env, c"TERM", term);
    }
    if address {
        let name = job_server();
        if !name.is_empty() {
            replace(&mut env, c"NVIM", &name);
        }
    }
    if let Some((custom, custom_dict)) = custom.and_then(|custom| Some((custom, custom.as_dict()?)))
    {
        if MICROSOFT {
            for (item, _) in custom_dict.items() {
                let key = item.name().to_bytes();
                let key = crate::value::expression::text::strcase_bytes(key, true);
                let text = safe_tv::get_string(&item.value);
                let key = std::ffi::CString::new(key).unwrap_or_default();
                replace(&mut env, &key, text);
            }
        } else {
            add_all(&env, custom);
        }
    }
    if pty {
        for key in REQUIRED_ENV_VARS {
            if env.find_item(key.to_bytes()).is_none() {
                if let Some(text) = crate::environment::access::getenv_bytes(key) {
                    env.add_bytes(key.to_bytes(), &text);
                }
            }
        }
    }
    env
}

#[path = "job_environment_funcs_retired.rs"]
pub mod job_environment_funcs_retired;

/// Copies the items of `from` into `env`.
fn add_all(env: &OwnedDict, from: &Value) {
    crate::value::dict_walk::extend_dict(
        &env.as_value(),
        from,
        crate::value::dict_walk::ExtendAction::Force,
    );
}
