//! libuv environment access and Vim's environment-change side effects.
use super::reovim_allocation_host;
use crate::allocation::{reovim_xfree, reovim_xmalloc, reovim_xmemcpyz, reovim_xmemdupz};
use core::{ffi::CStr, ptr};

#[repr(C)]
struct EnvironmentUv {
    no_buffers: i32,
    missing: i32,
    unknown: i32,
    invalid: i32,
    error_level: i32,
    name_buf: *mut u8,
    name_buf_size: usize,
}

unsafe extern "C" {
    static reovim_env_uv: EnvironmentUv;
    pub(super) static mut didset_vim: bool;
    pub(super) static mut didset_vimruntime: bool;
    static mut nvim_testing: bool;
    pub(super) fn striequal(left: *const u8, right: *const u8) -> bool;
    fn uv_os_getenv(name: *const u8, buf: *mut u8, size: *mut usize) -> i32;
    fn uv_os_setenv(name: *const u8, value: *const u8) -> i32;
    fn uv_os_unsetenv(name: *const u8) -> i32;
    fn uv_err_name(status: i32) -> *const u8;
    pub(super) fn logmsg(
        level: i32,
        context: *const u8,
        function: *const u8,
        line: i32,
        eol: bool,
        fmt: *const u8,
        ...
    ) -> bool;
}

unsafe fn log_failure(caller: &CStr, operation: &CStr, name: *const u8, status: i32, line: u32) {
    unsafe {
        logmsg(
            reovim_env_uv.error_level,
            ptr::null(),
            caller.as_ptr().cast(),
            line as i32,
            true,
            c"%s(%s) failed: %d %s".as_ptr().cast(),
            operation.as_ptr(),
            name,
            status,
            uv_err_name(status),
        );
    }
}

unsafe fn check_read_status(caller: &CStr, name: *const u8, status: i32, line: u32) {
    unsafe {
        if status != 0 && status != reovim_env_uv.missing && status != reovim_env_uv.unknown {
            log_failure(caller, c"uv_os_getenv", name, status, line);
        }
    }
}

// After UV_ENOBUFS libuv reports the required allocation including the NUL.
// The second call updates size again and can fail if the environment changed.
unsafe fn retry_read(name: *const u8, size: &mut usize) -> (*mut u8, i32) {
    unsafe {
        let value = reovim_xmalloc(*size, &raw const reovim_allocation_host).cast();
        let status = uv_os_getenv(name, value, size);
        (value, status)
    }
}

#[unsafe(no_mangle)]
pub(crate) unsafe extern "C" fn reovim_os_getenv(name: *const u8) -> *mut u8 {
    unsafe {
        if *name == 0 {
            return ptr::null_mut();
        }
        let mut buf = [0; 64];
        let mut size = buf.len();
        let status = uv_os_getenv(name, buf.as_mut_ptr(), &mut size);
        if status == reovim_env_uv.no_buffers {
            let (value, status) = retry_read(name, &mut size);
            if status == 0 && size > 0 && *value != 0 {
                return value;
            }
            reovim_xfree(value.cast(), &raw const reovim_allocation_host);
            check_read_status(c"os_getenv", name, status, line!());
        } else if status == 0 && size > 0 && buf[0] != 0 {
            return reovim_xmemdupz(buf.as_ptr().cast(), size, &raw const reovim_allocation_host)
                .cast();
        } else {
            check_read_status(c"os_getenv", name, status, line!());
        }
        ptr::null_mut()
    }
}

#[unsafe(no_mangle)]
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
        if status == reovim_env_uv.no_buffers {
            let (value, retry_status) = retry_read(name, &mut size);
            status = retry_status;
            if status == 0 && size > 0 && *value != 0 && bufsize != 0 {
                reovim_xmemcpyz(
                    buf.cast(),
                    value.cast(),
                    bufsize.min(size) - 1,
                    &raw const reovim_allocation_host,
                );
            }
            reovim_xfree(value.cast(), &raw const reovim_allocation_host);
        }
        if status != 0 || size == 0 || bufsize == 0 || *buf == 0 {
            check_read_status(c"os_getenv_buf", name, status, line!());
            return ptr::null_mut();
        }
        buf
    }
}

#[unsafe(no_mangle)]
pub(crate) unsafe extern "C" fn reovim_os_getenv_noalloc(name: *const u8) -> *mut u8 {
    unsafe { reovim_os_getenv_buf(name, reovim_env_uv.name_buf, reovim_env_uv.name_buf_size) }
}

#[unsafe(no_mangle)]
pub(crate) unsafe extern "C" fn reovim_os_env_exists(name: *const u8, nonempty: bool) -> bool {
    unsafe {
        if *name == 0 {
            return false;
        }
        let mut buf = [0; 2];
        let mut size = buf.len();
        let status = uv_os_getenv(name, buf.as_mut_ptr(), &mut size);
        debug_assert_ne!(status, reovim_env_uv.invalid);
        if status == reovim_env_uv.no_buffers {
            return true;
        }
        if status != 0 && status != reovim_env_uv.missing {
            log_failure(c"os_env_exists", c"uv_os_getenv", name, status, line!());
        }
        status == 0 && (!nonempty || size > 0)
    }
}

#[unsafe(no_mangle)]
unsafe extern "C" fn reovim_env_init() {
    unsafe { nvim_testing = reovim_os_env_exists(c"NVIM_TEST".as_ptr().cast(), false) };
}

#[unsafe(no_mangle)]
unsafe extern "C" fn reovim_os_unsetenv(name: *const u8) -> i32 {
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

#[unsafe(no_mangle)]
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
                unsafe extern "C" {
                    fn _putenv_s(name: *const u8, value: *const u8) -> i32;
                }
                let status = _putenv_s(name, value);
                debug_assert_eq!(status, 0);
            }
        }
        #[cfg(not(windows))]
        if overwrite == 0 && reovim_os_env_exists(name, false) {
            return 0;
        }
        let status = uv_os_setenv(name, value);
        debug_assert_ne!(status, reovim_env_uv.invalid);
        if status != 0 {
            log_failure(c"os_setenv", c"uv_os_setenv", name, status, line!());
            return -1;
        }
        0
    }
}

#[unsafe(no_mangle)]
unsafe extern "C" fn reovim_vim_unsetenv_ext(name: *const u8) {
    unsafe {
        reovim_os_unsetenv(name);
        if striequal(name, c"VIM".as_ptr().cast()) {
            didset_vim = false;
        } else if striequal(name, c"VIMRUNTIME".as_ptr().cast()) {
            didset_vimruntime = false;
        }
    }
}

#[unsafe(no_mangle)]
unsafe extern "C" fn reovim_vim_setenv_ext(name: *const u8, value: *const u8) {
    unsafe {
        reovim_os_setenv(name, value, 1);
        if striequal(name, c"HOME".as_ptr().cast()) {
            super::home::reovim_init_homedir();
        } else if didset_vim && striequal(name, c"VIM".as_ptr().cast()) {
            didset_vim = false;
        } else if didset_vimruntime && striequal(name, c"VIMRUNTIME".as_ptr().cast()) {
            didset_vimruntime = false;
        }
    }
}

#[cfg(windows)]
#[unsafe(no_mangle)]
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
                reovim_xfree(old_value.cast(), &raw const reovim_allocation_host);
            }
        }
    }
}
