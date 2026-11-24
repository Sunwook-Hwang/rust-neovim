//! Per-editor private temporary directory, name counter, and directory lock.
use super::{
    directory::DirectoryHost,
    operations::{reovim_os_mkdir, reovim_os_mkdtemp, reovim_os_rmdir},
    reovim_os_file_owned, reovim_os_getperm, reovim_os_isdir,
};
use crate::environment::{reovim_expand_env, reovim_os_env_exists, reovim_os_get_username};
use crate::{
    allocation::{AllocationHost, reovim_verbose_try_malloc, reovim_xfree, reovim_xmemdupz},
    paths::NativePathHost,
    text::length,
};
use core::{
    ffi::{CStr, c_void},
    ptr, slice,
};
use std::io::Write;

#[repr(C)]
pub(crate) struct TempHost {
    paths: *const NativePathHost,
    directories: *const DirectoryHost,
    allocation: *const AllocationHost,
    value: *mut *mut u8,
    dir_stream: *mut *mut c_void,
    candidates: *const *const u8,
    count: usize,
    maxpath: usize,
    capacity: usize,
    check_permissions: bool,
    open: Option<unsafe extern "C" fn(*const u8) -> *mut c_void>,
    lock: Option<unsafe extern "C" fn(*mut c_void)>,
    close: Option<unsafe extern "C" fn(*mut c_void) -> i32>,
    mask: unsafe extern "C" fn(u32) -> u32,
    log: unsafe extern "C-unwind" fn(i32, *const u8, *const u8, i32),
}

static mut DISAPPEARED: i32 = 0;
static mut COUNT: u64 = 0;

impl TempHost {
    #[unsafe(export_name = "reovim_fileio_open_tempdir")]
    unsafe extern "C" fn open_dir(&self) {
        unsafe {
            if let (Some(open), Some(lock)) = (self.open, self.lock)
                && (*self.dir_stream).is_null()
            {
                let dir = open(*self.value);
                if !dir.is_null() {
                    *self.dir_stream = dir;
                    lock(dir);
                }
            }
        }
    }
    #[unsafe(export_name = "reovim_fileio_close_tempdir")]
    unsafe extern "C" fn close_dir(&self) {
        unsafe {
            if let Some(close) = self.close
                && !(*self.dir_stream).is_null()
            {
                close(*self.dir_stream);
                *self.dir_stream = ptr::null_mut();
            }
        }
    }
    #[unsafe(export_name = "reovim_fileio_set_tempdir")]
    unsafe extern "C-unwind" fn set(&self, name: *const u8) -> bool {
        unsafe {
            let tmp = reovim_verbose_try_malloc(self.maxpath + 2, self.allocation).cast::<u8>();
            if tmp.is_null() {
                return false;
            }
            let paths = &*self.paths;
            paths.full_into(name, tmp, self.maxpath);
            let mut n = length(tmp);
            if !paths.after_separator(tmp, tmp.add(n)) {
                *tmp.add(n) = paths.native_separator();
                n += 1;
                *tmp.add(n) = 0;
            }
            *self.value = reovim_xmemdupz(tmp.cast(), n, self.allocation).cast();
            self.open_dir();
            reovim_xfree(tmp.cast(), self.allocation);
            true
        }
    }
    #[unsafe(export_name = "reovim_fileio_make_tempdir")]
    unsafe extern "C-unwind" fn make(&self) {
        unsafe {
            let mut username = [0u8; 40];
            reovim_os_get_username(username.as_mut_ptr(), username.len());
            for byte in &mut username {
                if matches!(*byte, b'/' | b'\\') {
                    *byte = b'_';
                }
            }
            let user = CStr::from_ptr(username.as_ptr().cast()).to_bytes();
            let paths = &*self.paths;
            let mask = (self.mask)(0o077);
            let mut tmp = vec![0u8; self.capacity];
            let mut path = vec![0u8; self.capacity];
            let data = tmp.as_mut_ptr();
            let append_sep = |n: &mut usize| {
                if !paths.after_separator(data, data.add(*n)) {
                    *data.add(*n) = paths.native_separator();
                    *n += 1;
                    *data.add(*n) = 0;
                }
            };
            for &dir in slice::from_raw_parts(self.candidates, self.count) {
                let mut n = reovim_expand_env(dir, data, (self.capacity - 64) as i32);
                if !reovim_os_isdir(data) {
                    if CStr::from_ptr(dir.cast()) == c"$TMPDIR" {
                        (self.log)(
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
                let perm = if self.check_permissions {
                    reovim_os_getperm(data)
                } else {
                    0o700
                };
                if is_dir && owned && (perm & 0o777) == 0o700 {
                    append_sep(&mut n);
                } else {
                    if !owned {
                        (self.log)(2, data, username.as_ptr(), 0);
                    } else if !is_dir {
                        (self.log)(3, data, username.as_ptr(), 0);
                    }
                    if (perm & 0o777) != 0o700 {
                        (self.log)(4, data, username.as_ptr(), perm);
                    }
                    n -= user.len();
                }
                tmp[n..n + 7].copy_from_slice(b"XXXXXX\0");
                let result = reovim_os_mkdtemp(data, path.as_mut_ptr(), self.capacity);
                if result != 0 {
                    (self.log)(5, data, username.as_ptr(), result);
                    continue;
                }
                if self.set(path.as_ptr()) {
                    break;
                }
                reovim_os_rmdir(path.as_ptr());
            }
            (self.mask)(mask);
        }
    }
    #[unsafe(export_name = "reovim_fileio_get_tempdir")]
    pub(crate) unsafe extern "C-unwind" fn get(&self) -> *mut u8 {
        unsafe {
            if (*self.value).is_null() || !reovim_os_isdir(*self.value) {
                if !(*self.value).is_null() {
                    DISAPPEARED += 1;
                    (self.log)(
                        if DISAPPEARED == 1 { 6 } else { 7 },
                        *self.value,
                        ptr::null(),
                        DISAPPEARED,
                    );
                    reovim_xfree((*self.value).cast(), self.allocation);
                    *self.value = ptr::null_mut();
                }
                self.make();
            }
            *self.value
        }
    }
    #[unsafe(export_name = "reovim_fileio_delete_tempdir")]
    unsafe extern "C-unwind" fn delete(&self) {
        unsafe {
            let dir = *self.value;
            if dir.is_null() {
                return;
            }
            self.close_dir();
            *(*self.paths).tail(dir).sub(1) = 0;
            (*self.directories).remove(dir);
            reovim_xfree(dir.cast(), self.allocation);
            *self.value = ptr::null_mut();
        }
    }
    #[unsafe(export_name = "reovim_fileio_tempname")]
    pub(crate) unsafe extern "C-unwind" fn tempname(&self) -> *mut u8 {
        unsafe {
            let dir = self.get();
            if dir.is_null() {
                return ptr::null_mut();
            }
            let prefix = CStr::from_ptr(dir.cast()).to_bytes();
            let mut name = Vec::with_capacity(prefix.len() + 20);
            name.extend_from_slice(prefix);
            let counter = COUNT;
            COUNT = counter.wrapping_add(1);
            write!(name, "{counter}").unwrap();
            reovim_xmemdupz(name.as_ptr().cast(), name.len(), self.allocation).cast()
        }
    }
}

#[cfg(unix)]
pub(crate) unsafe fn get() -> *mut u8 {
    unsafe { (*crate::fileio::temp_host()).get() }
}

pub(crate) unsafe fn tempname() -> *mut u8 {
    unsafe { (*crate::fileio::temp_host()).tempname() }
}
