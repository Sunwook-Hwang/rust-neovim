//! libuv environment access and Vim's environment-change side effects.
use core::ffi::CStr;

#[cfg(unix)]
const UV_EINVAL: i32 = -22;
#[cfg(windows)]
const UV_EINVAL: i32 = -4071;

const LOGLVL_ERR: i32 = 4;

#[cfg(windows)]
use crate::ffi::libc_ext::_putenv_s;
use crate::runtime_rs::uv::{error::UvError, os};

fn log_failure(caller: &CStr, operation: &CStr, name: &CStr, status: i32, line: u32) {
    let err_name = UvError(status).name();
    crate::logging::log_line(
        LOGLVL_ERR,
        caller,
        line,
        true,
        format_args!(
            "{}({}) failed: {} {}",
            operation.to_string_lossy(),
            name.to_string_lossy(),
            status,
            err_name,
        ),
    );
}

/// Safe Rust environment variable lookup returning owned bytes (without NUL) when set and non-empty.
pub fn getenv_bytes(name: &CStr) -> Option<Vec<u8>> {
    if name.to_bytes().is_empty() {
        return None;
    }
    #[cfg(unix)]
    {
        use std::os::unix::ffi::{OsStrExt, OsStringExt};
        let val = std::env::var_os(std::ffi::OsStr::from_bytes(name.to_bytes()))?;
        (!val.is_empty()).then(|| val.into_vec())
    }
    #[cfg(not(unix))]
    {
        let key = core::str::from_utf8(name.to_bytes()).ok()?;
        let val = std::env::var(key).ok()?;
        (!val.is_empty()).then(|| val.into_bytes())
    }
}

/// Safe Rust environment variable existence check.
pub fn env_exists(name: &CStr, nonempty: bool) -> bool {
    if name.to_bytes().is_empty() {
        return false;
    }
    #[cfg(unix)]
    {
        use std::os::unix::ffi::OsStrExt;
        std::env::var_os(std::ffi::OsStr::from_bytes(name.to_bytes()))
            .is_some_and(|val| !nonempty || !val.is_empty())
    }
    #[cfg(not(unix))]
    {
        let Ok(key) = core::str::from_utf8(name.to_bytes()) else {
            return false;
        };
        std::env::var_os(key).is_some_and(|val| !nonempty || !val.is_empty())
    }
}

pub fn reovim_env_init() {
    let is_testing = env_exists(c"NVIM_TEST", false);
    reovim_base::editor_globals::set_nvim_testing(is_testing);
}

/// Safe Rust environment variable unset helper.
pub fn os_unsetenv(name: &CStr) -> bool {
    if name.to_bytes().is_empty() {
        return false;
    }
    // SAFETY: `name` is a valid NUL-terminated CStr on the main thread.
    let status = unsafe { os::unsetenv(name.as_ptr().cast()) };
    if status != 0 {
        log_failure(c"os_unsetenv", c"uv_os_unsetenv", name, status, line!());
        return false;
    }
    true
}

/// Sets the environment variable `name`, one that is there only with `overwrite`. The log says why when
/// that fails.
pub fn os_setenv(name: &CStr, value: &CStr, overwrite: bool) -> bool {
    if name.is_empty() {
        return false;
    }
    let (name_ptr, value_ptr) = (name.as_ptr().cast(), value.as_ptr().cast());
    // SAFETY: `name` and `value` are NUL-terminated, and the environment is the main thread's.
    unsafe {
        #[cfg(windows)]
        {
            if !overwrite && !env_exists(name, true) {
                return true;
            }
            if value.is_empty() {
                return os_unsetenv(name);
            }
            if ["LC_ALL", "LANGUAGE", "LANG", "LC_MESSAGES"]
                .iter()
                .any(|locale| name.to_bytes().eq_ignore_ascii_case(locale.as_bytes()))
            {
                let status = _putenv_s(name_ptr, value_ptr);
                debug_assert_eq!(status, 0);
            }
        }
        #[cfg(not(windows))]
        if !overwrite && env_exists(name, false) {
            return true;
        }
        let status = os::setenv(name_ptr, value_ptr);
        debug_assert_ne!(status, UV_EINVAL);
        if status != 0 {
            log_failure(c"os_setenv", c"uv_os_setenv", name, status, line!());
        }
        status == 0
    }
}

/// Removes `name` from the environment; `$VIM` and `$VIMRUNTIME` are found anew after that.
pub fn vim_unsetenv(name: &CStr) {
    os_unsetenv(name);
    if name.to_bytes().eq_ignore_ascii_case(b"VIM") {
        reovim_base::editor_globals::set_didset_vim(false);
    } else if name.to_bytes().eq_ignore_ascii_case(b"VIMRUNTIME") {
        reovim_base::editor_globals::set_didset_vimruntime(false);
    }
}

/// Sets `name` and brings what the editor knows of `$HOME`, `$VIM` and `$VIMRUNTIME` up to date.
pub fn vim_setenv(name: &CStr, value: &CStr) {
    os_setenv(name, value, true);
    let name = name.to_bytes();
    if name.eq_ignore_ascii_case(b"HOME") {
        super::home::reovim_init_homedir();
    } else if reovim_base::editor_globals::didset_vim() && name.eq_ignore_ascii_case(b"VIM") {
        reovim_base::editor_globals::set_didset_vim(false);
    } else if reovim_base::editor_globals::didset_vimruntime()
        && name.eq_ignore_ascii_case(b"VIMRUNTIME")
    {
        reovim_base::editor_globals::set_didset_vimruntime(false);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn empty_env_name_returns_none_and_false() {
        assert_eq!(getenv_bytes(c""), None);
        assert!(!env_exists(c"", false));
        assert!(!env_exists(c"", true));
    }
}
