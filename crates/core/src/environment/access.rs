//! libuv environment access and Vim's environment-change side effects.
use crate::allocation::{reovim_xmemcpyz, xfree, xmalloc, xmemdupz};
pub(super) use crate::text::striequal;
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

unsafe extern "C" {
    fn uv_os_getenv(name: *const u8, buf: *mut u8, size: *mut usize) -> i32;
    fn uv_os_setenv(name: *const u8, value: *const u8) -> i32;
    fn uv_os_unsetenv(name: *const u8) -> i32;
    fn uv_err_name(status: i32) -> *const u8;
    #[cfg(windows)]
    fn _putenv_s(name: *const u8, value: *const u8) -> i32;
}

unsafe fn log_failure(caller: &CStr, operation: &CStr, name: *const u8, status: i32, line: u32) {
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
                crate::logging::cstr_lossy(uv_err_name(status)),
            ),
        );
    }
}

unsafe fn check_read_status(caller: &CStr, name: *const u8, status: i32, line: u32) {
    unsafe {
        if status != 0 && status != UV_ENOENT && status != UV_UNKNOWN {
            log_failure(caller, c"uv_os_getenv", name, status, line);
        }
    }
}

// After UV_ENOBUFS libuv reports the required allocation including the NUL.
// The second call updates size again and can fail if the environment changed.
unsafe fn retry_read(name: *const u8, size: &mut usize) -> (*mut u8, i32) {
    unsafe {
        let value = xmalloc(*size).cast();
        let status = uv_os_getenv(name, value, size);
        (value, status)
    }
}

#[unsafe(export_name = "os_getenv")]
pub(crate) unsafe extern "C" fn reovim_os_getenv(name: *const u8) -> *mut u8 {
    unsafe {
        if *name == 0 {
            return ptr::null_mut();
        }
        let mut buf = [0; 64];
        let mut size = buf.len();
        let status = uv_os_getenv(name, buf.as_mut_ptr(), &mut size);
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

#[unsafe(export_name = "os_getenv_buf")]
unsafe extern "C" fn reovim_os_getenv_buf(
    name: *const u8,
    buf: *mut u8,
    bufsize: usize,
) -> *mut u8 {
    unsafe {
        if *name == 0 {
            return ptr::null_mut();
        }
        let mut size = bufsize;
        let mut status = uv_os_getenv(name, buf, &mut size);
        if status == UV_ENOBUFS {
            let (value, retry_status) = retry_read(name, &mut size);
            status = retry_status;
            if status == 0 && size > 0 && *value != 0 && bufsize != 0 {
                reovim_xmemcpyz(
                    buf.cast(),
                    value.cast(),
                    bufsize.min(size) - 1,
                    crate::allocation::host(),
                );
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

#[unsafe(export_name = "os_getenv_noalloc")]
pub(crate) unsafe extern "C" fn reovim_os_getenv_noalloc(name: *const u8) -> *mut u8 {
    unsafe {
        reovim_os_getenv_buf(
            name,
            (&raw mut crate::startup::globals_retired::NameBuff).cast(),
            MAXPATHL,
        )
    }
}

#[unsafe(export_name = "os_env_exists")]
pub(crate) unsafe extern "C" fn reovim_os_env_exists(name: *const u8, nonempty: bool) -> bool {
    unsafe {
        if *name == 0 {
            return false;
        }
        let mut buf = [0; 2];
        let mut size = buf.len();
        let status = uv_os_getenv(name, buf.as_mut_ptr(), &mut size);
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

#[unsafe(export_name = "env_init")]
pub(crate) unsafe extern "C" fn reovim_env_init() {
    unsafe {
        *(&raw mut crate::startup::globals_retired::nvim_testing).cast::<bool>() =
            reovim_os_env_exists(c"NVIM_TEST".as_ptr().cast(), false)
    };
}

#[unsafe(export_name = "os_unsetenv")]
pub(crate) unsafe extern "C" fn reovim_os_unsetenv(name: *const u8) -> i32 {
    unsafe {
        if *name == 0 {
            return -1;
        }
        let status = uv_os_unsetenv(name);
        if status != 0 {
            log_failure(c"os_unsetenv", c"uv_os_unsetenv", name, status, line!());
            return -1;
        }
        0
    }
}

#[unsafe(export_name = "os_setenv")]
pub(crate) unsafe extern "C" fn reovim_os_setenv(
    name: *const u8,
    value: *const u8,
    overwrite: i32,
) -> i32 {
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
        let status = uv_os_setenv(name, value);
        debug_assert_ne!(status, UV_EINVAL);
        if status != 0 {
            log_failure(c"os_setenv", c"uv_os_setenv", name, status, line!());
            return -1;
        }
        0
    }
}

#[unsafe(export_name = "vim_unsetenv_ext")]
unsafe extern "C" fn reovim_vim_unsetenv_ext(name: *const u8) {
    unsafe {
        reovim_os_unsetenv(name);
        if striequal(name, c"VIM".as_ptr().cast()) {
            *(&raw mut crate::startup::globals_retired::didset_vim).cast::<bool>() = false;
        } else if striequal(name, c"VIMRUNTIME".as_ptr().cast()) {
            *(&raw mut crate::startup::globals_retired::didset_vimruntime).cast::<bool>() = false;
        }
    }
}

#[unsafe(export_name = "vim_setenv_ext")]
unsafe extern "C" fn reovim_vim_setenv_ext(name: *const u8, value: *const u8) {
    unsafe {
        reovim_os_setenv(name, value, 1);
        if striequal(name, c"HOME".as_ptr().cast()) {
            super::home::reovim_init_homedir();
        } else if *(&raw const crate::startup::globals_retired::didset_vim).cast::<bool>()
            && striequal(name, c"VIM".as_ptr().cast())
        {
            *(&raw mut crate::startup::globals_retired::didset_vim).cast::<bool>() = false;
        } else if *(&raw const crate::startup::globals_retired::didset_vimruntime).cast::<bool>()
            && striequal(name, c"VIMRUNTIME".as_ptr().cast())
        {
            *(&raw mut crate::startup::globals_retired::didset_vimruntime).cast::<bool>() = false;
        }
    }
}

#[cfg(windows)]
#[unsafe(export_name = "restore_env_var")]
pub(crate) unsafe extern "C" fn reovim_restore_env_var(
    name: *const u8,
    old_value: *mut u8,
    must_free: bool,
) {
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
    unsafe { reovim_os_getenv(name) }
}

pub(crate) unsafe fn os_getenv_noalloc(name: *const u8) -> *mut u8 {
    unsafe { reovim_os_getenv_noalloc(name) }
}

pub(crate) unsafe fn os_unsetenv(name: *const u8) -> i32 {
    unsafe { reovim_os_unsetenv(name) }
}
