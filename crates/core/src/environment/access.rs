//! libuv environment access and Vim's environment-change side effects.
use crate::allocation::{reovim_xmemcpyz, xmemdupz};
pub use crate::text::striequal;
use core::{ffi::CStr, ptr};

#[cfg(any(
    target_vendor = "apple",
    target_os = "freebsd",
    target_os = "netbsd",
    target_os = "openbsd",
    target_os = "dragonfly"
))]
const UV_ENOBUFS: i32 = -55;
#[cfg(any(target_os = "linux", target_os = "android"))]
const UV_ENOBUFS: i32 = -105;
#[cfg(windows)]
const UV_ENOBUFS: i32 = -4060;

#[cfg(unix)]
const UV_ENOENT: i32 = -2;
#[cfg(windows)]
const UV_ENOENT: i32 = -4058;

const UV_UNKNOWN: i32 = -4094;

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

fn is_loggable_getenv_error(status: i32) -> bool {
    status != 0 && status != UV_ENOENT && status != UV_UNKNOWN
}

fn clamped_copy_len(bufsize: usize, size: usize) -> usize {
    bufsize.min(size).saturating_sub(1)
}

fn check_read_status(caller: &CStr, name: &CStr, status: i32, line: u32) {
    if is_loggable_getenv_error(status) {
        log_failure(caller, c"uv_os_getenv", name, status, line);
    }
}

// After UV_ENOBUFS libuv reports the required allocation including the NUL.
// The second call updates size again and can fail if the environment changed.
fn retry_read(name: &CStr, size: &mut usize) -> (Vec<u8>, i32) {
    let mut value = vec![0u8; *size];
    // SAFETY: `name` is a valid NUL-terminated C string and `value` has `*size` writable bytes.
    let status = unsafe { os::getenv_into(name.as_ptr().cast(), value.as_mut_ptr(), size) };
    (value, status)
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

pub(crate) unsafe extern "C" fn reovim_os_getenv_buf(
    name: *const u8,
    buf: *mut u8,
    bufsize: usize,
) -> *mut u8 {
    // SAFETY: Caller passes a valid NUL-terminated `name` and writable `buf` of `bufsize` bytes.
    unsafe {
        let name_cstr = CStr::from_ptr(name.cast());
        if name_cstr.to_bytes().is_empty() {
            return ptr::null_mut();
        }
        let mut size = bufsize;
        let mut status = os::getenv_into(name, buf, &mut size);
        if status == UV_ENOBUFS {
            let (value, retry_status) = retry_read(name_cstr, &mut size);
            status = retry_status;
            if status == 0 && size > 0 && value[0] != 0 && bufsize != 0 {
                reovim_xmemcpyz(
                    buf.cast(),
                    value.as_ptr().cast(),
                    clamped_copy_len(bufsize, size),
                );
            }
        }
        if status != 0 || size == 0 || bufsize == 0 || *buf == 0 {
            check_read_status(c"os_getenv_buf", name_cstr, status, line!());
            return ptr::null_mut();
        }
        buf
    }
}

pub unsafe extern "C" fn reovim_os_getenv_noalloc(name: *const u8) -> *mut u8 {
    // SAFETY: Caller passes a valid NUL-terminated `name`; `NameBuff` is `MAXPATHL` bytes on the main thread.
    unsafe {
        reovim_os_getenv_buf(
            name,
            crate::startup::globals_retired::NameBuff.get().cast(),
            MAXPATHL,
        )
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

pub unsafe extern "C" fn reovim_os_unsetenv(name: *const u8) -> i32 {
    // SAFETY: Caller passes a valid NUL-terminated `name` pointer.
    unsafe {
        let name_cstr = CStr::from_ptr(name.cast());
        if name_cstr.to_bytes().is_empty() {
            return -1;
        }
        let status = os::unsetenv(name);
        if status != 0 {
            log_failure(
                c"os_unsetenv",
                c"uv_os_unsetenv",
                name_cstr,
                status,
                line!(),
            );
            return -1;
        }
        0
    }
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
    fn getenv_error_logging_filters_expected_statuses() {
        assert!(!is_loggable_getenv_error(0));
        assert!(!is_loggable_getenv_error(UV_ENOENT));
        assert!(!is_loggable_getenv_error(UV_UNKNOWN));
        assert!(is_loggable_getenv_error(UV_EINVAL));
        assert!(is_loggable_getenv_error(UV_ENOBUFS));
    }

    #[test]
    fn clamped_copy_len_reserves_nul_slot() {
        assert_eq!(clamped_copy_len(0, 10), 0);
        assert_eq!(clamped_copy_len(1, 10), 0);
        assert_eq!(clamped_copy_len(8, 10), 7);
        assert_eq!(clamped_copy_len(16, 5), 4);
    }
}
