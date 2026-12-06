//! Per-editor private temporary directory, name counter, and directory lock.
use super::{
    operations::{reovim_os_mkdir, reovim_os_mkdtemp, reovim_os_rmdir},
    reovim_os_file_owned, reovim_os_getperm, reovim_os_isdir,
};
use crate::environment::{reovim_expand_env, reovim_os_env_exists, reovim_os_get_username};
use crate::{
    allocation::{reovim_verbose_try_malloc, reovim_xfree, reovim_xmemdupz},
    text::length,
};
use core::{ffi::CStr, ptr};
use reovim_base::SyncCell;
use std::io::Write;

use crate::fileio::retired::{
    MAXPATHL, TEMP_CANDIDATES, TEMP_FILE_PATH_MAXLEN, VIM_TEMPDIR, temp_log as log, temp_mask,
    vim_tempdir_dp,
};

static DISAPPEARED: SyncCell<i32> = SyncCell::new(0);
static COUNT: SyncCell<u64> = SyncCell::new(0);

#[cfg(unix)]
unsafe fn open_dir() {
    unsafe {
        if (*vim_tempdir_dp.get()).is_null() {
            let dir = crate::ffi::libc_ext::opendir(*VIM_TEMPDIR.get());
            if !dir.is_null() {
                *vim_tempdir_dp.get() = dir;
                crate::fileio::retired::temp_lock(dir);
            }
        }
    }
}

#[cfg(not(unix))]
unsafe fn open_dir() {}

unsafe fn set(name: *const u8) -> bool {
    unsafe {
        let tmp = reovim_verbose_try_malloc(MAXPATHL + 2).cast::<u8>();
        if tmp.is_null() {
            return false;
        }
        crate::paths::native::full_into(name, tmp, MAXPATHL);
        let mut n = length(tmp);
        if !crate::paths::native::after_separator(tmp, tmp.add(n)) {
            *tmp.add(n) = crate::paths::native::native_separator();
            n += 1;
            *tmp.add(n) = 0;
        }
        *VIM_TEMPDIR.get() = reovim_xmemdupz(tmp.cast(), n).cast();
        open_dir();
        reovim_xfree(tmp.cast());
        true
    }
}

unsafe fn make() {
    unsafe {
        let mut username = [0u8; 40];
        reovim_os_get_username(username.as_mut_ptr(), username.len());
        for byte in &mut username {
            if matches!(*byte, b'/' | b'\\') {
                *byte = b'_';
            }
        }
        let user = CStr::from_ptr(username.as_ptr().cast()).to_bytes();
        let capacity = TEMP_FILE_PATH_MAXLEN;
        let mask = temp_mask(0o077);
        let mut tmp = vec![0u8; capacity];
        let mut path = vec![0u8; capacity];
        let data = tmp.as_mut_ptr();
        let append_sep = |n: &mut usize| {
            if !crate::paths::native::after_separator(data, data.add(*n)) {
                *data.add(*n) = crate::paths::native::native_separator();
                *n += 1;
                *data.add(*n) = 0;
            }
        };
        for &dir in &TEMP_CANDIDATES {
            let mut n = reovim_expand_env(dir, data, (capacity - 64) as i32);
            if !reovim_os_isdir(data) {
                if CStr::from_ptr(dir.cast()) == c"$TMPDIR" {
                    log(
                        i32::from(reovim_os_env_exists(c"TMPDIR".as_ptr().cast(), true)),
                        data,
                        username.as_ptr(),
                        0,
                    );
                }
                continue;
            }
            append_sep(&mut n);
            {
                let mut rest = &mut tmp[n..];
                rest.write_all(b"nvim.").unwrap();
                rest.write_all(user).unwrap();
                rest.write_all(&[0]).unwrap();
            }
            n += 5 + user.len();
            reovim_os_mkdir(data, 0o700);
            let owned = reovim_os_file_owned(data);
            let is_dir = reovim_os_isdir(data);
            let perm = if cfg!(unix) {
                reovim_os_getperm(data)
            } else {
                0o700
            };
            if is_dir && owned && (perm & 0o777) == 0o700 {
                append_sep(&mut n);
            } else {
                if !owned {
                    log(2, data, username.as_ptr(), 0);
                } else if !is_dir {
                    log(3, data, username.as_ptr(), 0);
                }
                if (perm & 0o777) != 0o700 {
                    log(4, data, username.as_ptr(), perm);
                }
                n -= user.len();
            }
            tmp[n..n + 7].copy_from_slice(b"XXXXXX\0");
            let result = reovim_os_mkdtemp(data, path.as_mut_ptr(), capacity);
            if result != 0 {
                log(5, data, username.as_ptr(), result);
                continue;
            }
            if set(path.as_ptr()) {
                break;
            }
            reovim_os_rmdir(path.as_ptr());
        }
        temp_mask(mask);
    }
}

/// `vim_gettempdir()`: the private temp directory, created on first use.
pub unsafe fn get() -> *mut u8 {
    unsafe {
        if (*VIM_TEMPDIR.get()).is_null() || !reovim_os_isdir(*VIM_TEMPDIR.get()) {
            if !(*VIM_TEMPDIR.get()).is_null() {
                *DISAPPEARED.get() += 1;
                log(
                    if *DISAPPEARED.get() == 1 { 6 } else { 7 },
                    *VIM_TEMPDIR.get(),
                    ptr::null(),
                    *DISAPPEARED.get(),
                );
                reovim_xfree((*VIM_TEMPDIR.get()).cast());
                *VIM_TEMPDIR.get() = ptr::null_mut();
            }
            make();
        }
        *VIM_TEMPDIR.get()
    }
}

/// `vim_tempname()`: a fresh name inside the private temp directory.
pub unsafe fn tempname() -> *mut u8 {
    unsafe {
        let dir = get();
        if dir.is_null() {
            return ptr::null_mut();
        }
        let prefix = CStr::from_ptr(dir.cast()).to_bytes();
        let mut name = Vec::with_capacity(prefix.len() + 20);
        name.extend_from_slice(prefix);
        let counter = *COUNT.get();
        *COUNT.get() = counter.wrapping_add(1);
        write!(name, "{counter}").unwrap();
        reovim_xmemdupz(name.as_ptr().cast(), name.len()).cast()
    }
}
