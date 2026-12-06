//! libuv environment access and Vim's environment-change side effects.
use crate::allocation::{reovim_xmemcpyz, xfree, xmalloc, xmemdupz};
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

unsafe fn log_failure(caller: &CStr, operation: &CStr, name: *const u8, status: i32, line: u32) {
    // SAFETY: Caller passes a valid NUL-terminated `name`; `UvError::name_ptr` returns a static C string.
    unsafe {
        crate::logging::log_fmt(
            LOGLVL_ERR,
            ptr::null(),
            caller,
            line,
            true,
            format_args!(
                "{}({}) failed: {} {}",
                operation.to_string_lossy(),
                crate::logging::cstr_lossy(name),
                status,
                crate::logging::cstr_lossy(UvError(status).name_ptr()),
            ),
        );
    }
}

fn is_loggable_getenv_error(status: i32) -> bool {
    status != 0 && status != UV_ENOENT && status != UV_UNKNOWN
}

fn clamped_copy_len(bufsize: usize, size: usize) -> usize {
    bufsize.min(size).saturating_sub(1)
}

unsafe fn check_read_status(caller: &CStr, name: *const u8, status: i32, line: u32) {
    if is_loggable_getenv_error(status) {
        // SAFETY: Caller passes a valid NUL-terminated env var name.
        unsafe {
            log_failure(caller, c"uv_os_getenv", name, status, line);
        }
    }
}

// After UV_ENOBUFS libuv reports the required allocation including the NUL.
// The second call updates size again and can fail if the environment changed.
unsafe fn retry_read(name: *const u8, size: &mut usize) -> (*mut u8, i32) {
    // SAFETY: Caller passes a valid NUL-terminated `name` and `*size` holds the required byte length.
    unsafe {
        let value = xmalloc(*size).cast();
        let status = os::getenv_into(name, value, size);
        (value, status)
    }
}

pub unsafe extern "C" fn reovim_os_getenv(name: *const u8) -> *mut u8 {
    // SAFETY: Caller passes a valid NUL-terminated `name` pointer.
    unsafe {
        if *name == 0 {
            return ptr::null_mut();
        }
        let mut buf = [0; 64];
        let mut size = buf.len();
        let status = os::getenv_into(name, buf.as_mut_ptr(), &mut size);
        if status == UV_ENOBUFS {
            let (value, status) = retry_read(name, &mut size);
            if status == 0 && size > 0 && *value != 0 {
                return value;
            }
            xfree(value.cast());
            check_read_status(c"os_getenv", name, status, line!());
        } else if status == 0 && size > 0 && buf[0] != 0 {
            return xmemdupz(buf.as_ptr().cast(), size).cast();
        } else {
            check_read_status(c"os_getenv", name, status, line!());
        }
        ptr::null_mut()
    }
}

pub(crate) unsafe extern "C" fn reovim_os_getenv_buf(
    name: *const u8,
    buf: *mut u8,
    bufsize: usize,
) -> *mut u8 {
    // SAFETY: Caller passes a valid NUL-terminated `name` and writable `buf` of `bufsize` bytes.
    unsafe {
        if *name == 0 {
            return ptr::null_mut();
        }
        let mut size = bufsize;
        let mut status = os::getenv_into(name, buf, &mut size);
        if status == UV_ENOBUFS {
            let (value, retry_status) = retry_read(name, &mut size);
            status = retry_status;
            if status == 0 && size > 0 && *value != 0 && bufsize != 0 {
                reovim_xmemcpyz(buf.cast(), value.cast(), clamped_copy_len(bufsize, size));
            }
            xfree(value.cast());
        }
        if status != 0 || size == 0 || bufsize == 0 || *buf == 0 {
            check_read_status(c"os_getenv_buf", name, status, line!());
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

pub unsafe extern "C" fn reovim_os_env_exists(name: *const u8, nonempty: bool) -> bool {
    // SAFETY: Caller passes a valid NUL-terminated `name` pointer.
    unsafe {
        if *name == 0 {
            return false;
        }
        let mut buf = [0; 2];
        let mut size = buf.len();
        let status = os::getenv_into(name, buf.as_mut_ptr(), &mut size);
        debug_assert_ne!(status, UV_EINVAL);
        if status == UV_ENOBUFS {
            return true;
        }
        if status != 0 && status != UV_ENOENT {
            log_failure(c"os_env_exists", c"uv_os_getenv", name, status, line!());
        }
        status == 0 && (!nonempty || size > 0)
    }
}

pub unsafe extern "C" fn reovim_env_init() {
    // SAFETY: Called once during main-thread initialization to populate `nvim_testing`.
    unsafe {
        *crate::startup::globals_retired::nvim_testing
            .get()
            .cast::<bool>() = reovim_os_env_exists(c"NVIM_TEST".as_ptr().cast(), false)
    };
}

pub unsafe extern "C" fn reovim_os_unsetenv(name: *const u8) -> i32 {
    // SAFETY: Caller passes a valid NUL-terminated `name` pointer.
    unsafe {
        if *name == 0 {
            return -1;
        }
        let status = os::unsetenv(name);
        if status != 0 {
            log_failure(c"os_unsetenv", c"uv_os_unsetenv", name, status, line!());
            return -1;
        }
        0
    }
}

pub unsafe extern "C" fn reovim_os_setenv(
    name: *const u8,
    value: *const u8,
    overwrite: i32,
) -> i32 {
    // SAFETY: Caller passes valid NUL-terminated `name` and `value` pointers.
    unsafe {
        if *name == 0 {
            return -1;
        }
        #[cfg(windows)]
        {
            if overwrite == 0 && !reovim_os_env_exists(name, true) {
                return 0;
            }
            if *value == 0 {
                return reovim_os_unsetenv(name);
            }
            if [c"LC_ALL", c"LANGUAGE", c"LANG", c"LC_MESSAGES"]
                .iter()
                .any(|locale| striequal(name, locale.as_ptr().cast()))
            {
                let status = _putenv_s(name, value);
                debug_assert_eq!(status, 0);
            }
        }
        #[cfg(not(windows))]
        if overwrite == 0 && reovim_os_env_exists(name, false) {
            return 0;
        }
        let status = os::setenv(name, value);
        debug_assert_ne!(status, UV_EINVAL);
        if status != 0 {
            log_failure(c"os_setenv", c"uv_os_setenv", name, status, line!());
            return -1;
        }
        0
    }
}

pub unsafe extern "C" fn reovim_vim_unsetenv_ext(name: *const u8) {
    // SAFETY: Called on the main thread with a valid NUL-terminated `name` pointer.
    unsafe {
        reovim_os_unsetenv(name);
        if striequal(name, c"VIM".as_ptr().cast()) {
            *crate::startup::globals_retired::didset_vim
                .get()
                .cast::<bool>() = false;
        } else if striequal(name, c"VIMRUNTIME".as_ptr().cast()) {
            *crate::startup::globals_retired::didset_vimruntime
                .get()
                .cast::<bool>() = false;
        }
    }
}

pub unsafe extern "C" fn reovim_vim_setenv_ext(name: *const u8, value: *const u8) {
    // SAFETY: Called on the main thread with valid NUL-terminated `name` and `value` pointers.
    unsafe {
        reovim_os_setenv(name, value, 1);
        if striequal(name, c"HOME".as_ptr().cast()) {
            super::home::reovim_init_homedir();
        } else if *crate::startup::globals_retired::didset_vim
            .get()
            .cast_const()
            .cast::<bool>()
            && striequal(name, c"VIM".as_ptr().cast())
        {
            *crate::startup::globals_retired::didset_vim
                .get()
                .cast::<bool>() = false;
        } else if *crate::startup::globals_retired::didset_vimruntime
            .get()
            .cast_const()
            .cast::<bool>()
            && striequal(name, c"VIMRUNTIME".as_ptr().cast())
        {
            *crate::startup::globals_retired::didset_vimruntime
                .get()
                .cast::<bool>() = false;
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
                xfree(old_value.cast());
            }
        }
    }
}

pub(crate) unsafe fn os_getenv(name: *const u8) -> *mut u8 {
    // SAFETY: Caller passes a valid NUL-terminated `name` pointer.
    unsafe { reovim_os_getenv(name) }
}

pub unsafe fn os_getenv_noalloc(name: *const u8) -> *mut u8 {
    // SAFETY: Caller passes a valid NUL-terminated `name` pointer on the main thread.
    unsafe { reovim_os_getenv_noalloc(name) }
}

pub(crate) unsafe fn os_unsetenv(name: *const u8) -> i32 {
    // SAFETY: Caller passes a valid NUL-terminated `name` pointer.
    unsafe { reovim_os_unsetenv(name) }
}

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
