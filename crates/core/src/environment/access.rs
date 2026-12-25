//! libuv environment access and Vim's environment-change side effects.
use crate::allocation::xmemdupz;
pub use crate::text::striequal;
use core::{ffi::CStr, ptr};

#[cfg(unix)]
const UV_EINVAL: i32 = -22;
#[cfg(windows)]
const UV_EINVAL: i32 = -4071;

const LOGLVL_ERR: i32 = 4;
const MAXPATHL: usize = 4096;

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
pub(crate) fn getenv_bytes(name: &CStr) -> Option<Vec<u8>> {
    if name.to_bytes().is_empty() {
        return None;
    }
    #[cfg(unix)]
    {
        use std::os::unix::ffi::OsStrExt;
        let val = std::env::var_os(std::ffi::OsStr::from_bytes(name.to_bytes()))?;
        let bytes = val.as_bytes();
        (!bytes.is_empty()).then(|| bytes.to_vec())
    }
    #[cfg(not(unix))]
    {
        let key = core::str::from_utf8(name.to_bytes()).ok()?;
        let val = std::env::var(key).ok()?;
        (!val.is_empty()).then(|| val.into_bytes())
    }
}

pub unsafe extern "C" fn reovim_os_getenv(name: *const u8) -> *mut u8 {
    // SAFETY: Caller passes a valid NUL-terminated `name` pointer.
    unsafe {
        if *name == 0 {
            return ptr::null_mut();
        }
        let Some(value) = getenv_bytes(CStr::from_ptr(name.cast())) else {
            return ptr::null_mut();
        };
        xmemdupz(value.as_ptr().cast(), value.len()).cast()
    }
}

pub unsafe extern "C" fn reovim_os_getenv_noalloc(name: *const u8) -> *mut u8 {
    // SAFETY: Caller passes a valid NUL-terminated `name`; `NameBuff` is `MAXPATHL` bytes on the main thread.
    unsafe {
        let name_cstr = CStr::from_ptr(name.cast());
        let Some(value) = getenv_bytes(name_cstr) else {
            return ptr::null_mut();
        };
        let buf = crate::startup::globals_retired::NameBuff.get().cast::<u8>();
        let copy_len = value.len().min(MAXPATHL - 1);
        ptr::copy_nonoverlapping(value.as_ptr(), buf, copy_len);
        *buf.add(copy_len) = 0;
        buf
    }
}

/// Safe Rust environment variable existence check.
pub(crate) fn env_exists(name: &CStr, nonempty: bool) -> bool {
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

pub unsafe extern "C" fn reovim_os_env_exists(name: *const u8, nonempty: bool) -> bool {
    // SAFETY: Caller passes a valid NUL-terminated `name` pointer.
    let name_cstr = unsafe { CStr::from_ptr(name.cast()) };
    env_exists(name_cstr, nonempty)
}

pub fn reovim_env_init() {
    let is_testing = env_exists(c"NVIM_TEST", false);
    reovim_base::editor_globals::set_nvim_testing(is_testing);
}

/// Safe Rust environment variable unset helper.
pub(crate) fn unsetenv_cstr(name: &CStr) -> bool {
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

pub unsafe extern "C" fn reovim_os_unsetenv(name: *const u8) -> i32 {
    // SAFETY: Caller passes a valid NUL-terminated `name` pointer.
    let name_cstr = unsafe { CStr::from_ptr(name.cast()) };
    if unsetenv_cstr(name_cstr) { 0 } else { -1 }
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
            if !overwrite && !reovim_os_env_exists(name_ptr, true) {
                return true;
            }
            if value.is_empty() {
                return reovim_os_unsetenv(name_ptr) == 0;
            }
            if [c"LC_ALL", c"LANGUAGE", c"LANG", c"LC_MESSAGES"]
                .iter()
                .any(|locale| striequal(name_ptr, locale.as_ptr().cast()))
            {
                let status = _putenv_s(name_ptr, value_ptr);
                debug_assert_eq!(status, 0);
            }
        }
        #[cfg(not(windows))]
        if !overwrite && reovim_os_env_exists(name_ptr, false) {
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

/// # Safety
/// `name` and `value` are NUL-terminated.
pub unsafe extern "C" fn reovim_os_setenv(
    name: *const u8,
    value: *const u8,
    overwrite: i32,
) -> i32 {
    // SAFETY: The caller passes NUL-terminated strings.
    let (name, value) = unsafe { (CStr::from_ptr(name.cast()), CStr::from_ptr(value.cast())) };
    if os_setenv(name, value, overwrite != 0) {
        0
    } else {
        -1
    }
}

pub unsafe extern "C" fn reovim_vim_unsetenv_ext(name: *const u8) {
    // SAFETY: Called on the main thread with a valid NUL-terminated `name` pointer.
    unsafe {
        reovim_os_unsetenv(name);
        if striequal(name, c"VIM".as_ptr().cast()) {
            reovim_base::editor_globals::set_didset_vim(false);
        } else if striequal(name, c"VIMRUNTIME".as_ptr().cast()) {
            reovim_base::editor_globals::set_didset_vimruntime(false);
        }
    }
}

pub unsafe extern "C" fn reovim_vim_setenv_ext(name: *const u8, value: *const u8) {
    // SAFETY: Called on the main thread with valid NUL-terminated `name` and `value` pointers.
    unsafe {
        reovim_os_setenv(name, value, 1);
        if striequal(name, c"HOME".as_ptr().cast()) {
            super::home::reovim_init_homedir();
        } else if reovim_base::editor_globals::didset_vim()
            && striequal(name, c"VIM".as_ptr().cast())
        {
            reovim_base::editor_globals::set_didset_vim(false);
        } else if reovim_base::editor_globals::didset_vimruntime()
            && striequal(name, c"VIMRUNTIME".as_ptr().cast())
        {
            reovim_base::editor_globals::set_didset_vimruntime(false);
        }
    }
}

#[cfg(windows)]
pub(crate) unsafe extern "C" fn reovim_restore_env_var(
    name: *const u8,
    old_value: *mut u8,
    must_free: bool,
) {
    // SAFETY: Caller passes valid NUL-terminated `name` and optional heap-allocated `old_value`.
    unsafe {
        if old_value.is_null() {
            reovim_os_unsetenv(name);
        } else {
            reovim_os_setenv(name, old_value, 1);
            if must_free {
                crate::allocation::xfree(old_value.cast());
            }
        }
    }
}

pub(crate) use reovim_os_getenv as os_getenv;
pub use reovim_os_getenv_noalloc as os_getenv_noalloc;
pub(crate) use reovim_os_unsetenv as os_unsetenv;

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
