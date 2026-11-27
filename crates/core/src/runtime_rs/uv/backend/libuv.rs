//! libuv request storage and ABI calls.

use super::super::error::{UvError, UvResult};
use crate::ffi::libuv as ffi;
use crate::filesystem::{Stat, operations::Owner};
use core::{
    ffi::{CStr, c_void},
    mem::MaybeUninit,
    ptr,
};

#[repr(C, align(16))]
struct Request([MaybeUninit<u8>; 1024]);

// SAFETY: the caller must initialize the request via one synchronous uv_fs call and consume
// any borrowed output before returning. Upstream fs.c checks the storage size and alignment.
unsafe fn with_request<T>(call: impl FnOnce(*mut c_void) -> T) -> T {
    let mut storage = MaybeUninit::<Request>::uninit();
    let req = storage.as_mut_ptr().cast();
    let result = call(req);
    // SAFETY: the synchronous call above initialized req, including on a libuv error.
    unsafe { ffi::uv_fs_req_cleanup(req) };
    result
}

pub(crate) fn error_message(error: i32) -> *const u8 {
    // SAFETY: libuv accepts any status code. The returned pointer is owned by libuv.
    unsafe { ffi::uv_strerror(error) }
}

pub(crate) fn translate_sys_error(error: i32) -> i32 {
    // SAFETY: this converts a scalar native error code without reading caller memory.
    unsafe { ffi::uv_translate_sys_error(error) }
}

fn metadata(call: impl FnOnce(*mut c_void) -> i32) -> UvResult<Stat> {
    // SAFETY: call is one of the synchronous stat operations below. On success libuv provides
    // an initialized stat with the editor's checked FileInfo layout.
    unsafe {
        with_request(|req| {
            UvError::from_status(call(req))?;
            Ok(ffi::uv_fs_get_statbuf(req).read())
        })
    }
}

pub(crate) fn stat(path: &CStr) -> UvResult<Stat> {
    // SAFETY: path is NUL-terminated and the request lives through the synchronous call.
    metadata(|req| unsafe { ffi::uv_fs_stat(ptr::null_mut(), req, path.as_ptr().cast(), None) })
}

pub(crate) fn lstat(path: &CStr) -> UvResult<Stat> {
    // SAFETY: path is NUL-terminated and the request lives through the synchronous call.
    metadata(|req| unsafe { ffi::uv_fs_lstat(ptr::null_mut(), req, path.as_ptr().cast(), None) })
}

pub(crate) fn fstat(fd: i32) -> UvResult<Stat> {
    // SAFETY: fd is a scalar checked by libuv and metadata supplies the request.
    metadata(|req| unsafe { ffi::uv_fs_fstat(ptr::null_mut(), req, fd, None) })
}

pub(crate) fn access(path: &CStr, mode: i32) -> UvResult<i32> {
    // SAFETY: Paths are NUL-terminated and libuv initializes req synchronously.
    UvError::from_status(unsafe {
        with_request(|req| {
            ffi::uv_fs_access(ptr::null_mut(), req, path.as_ptr().cast(), mode, None)
        })
    })
}

pub(crate) fn chmod(path: &CStr, mode: i32) -> UvResult<i32> {
    // SAFETY: Paths are NUL-terminated and libuv initializes req synchronously.
    UvError::from_status(unsafe {
        with_request(|req| ffi::uv_fs_chmod(ptr::null_mut(), req, path.as_ptr().cast(), mode, None))
    })
}

pub(crate) fn chown(path: &CStr, uid: Owner, gid: Owner) -> UvResult<i32> {
    // SAFETY: Paths are NUL-terminated and libuv initializes req synchronously.
    UvError::from_status(unsafe {
        with_request(|req| {
            ffi::uv_fs_chown(ptr::null_mut(), req, path.as_ptr().cast(), uid, gid, None)
        })
    })
}

pub(crate) fn close(fd: i32) -> UvResult<i32> {
    // SAFETY: libuv validates the scalar arguments and initializes req synchronously.
    UvError::from_status(unsafe {
        with_request(|req| ffi::uv_fs_close(ptr::null_mut(), req, fd, None))
    })
}

pub(crate) fn copyfile(from: &CStr, to: &CStr, flags: i32) -> UvResult<i32> {
    // SAFETY: Paths are NUL-terminated and libuv initializes req synchronously.
    UvError::from_status(unsafe {
        with_request(|req| {
            ffi::uv_fs_copyfile(
                ptr::null_mut(),
                req,
                from.as_ptr().cast(),
                to.as_ptr().cast(),
                flags,
                None,
            )
        })
    })
}

pub(crate) fn fchown(fd: i32, uid: Owner, gid: Owner) -> UvResult<i32> {
    // SAFETY: libuv validates the scalar arguments and initializes req synchronously.
    UvError::from_status(unsafe {
        with_request(|req| ffi::uv_fs_fchown(ptr::null_mut(), req, fd, uid, gid, None))
    })
}

pub(crate) fn fsync(fd: i32) -> UvResult<i32> {
    // SAFETY: libuv validates the scalar arguments and initializes req synchronously.
    UvError::from_status(unsafe {
        with_request(|req| ffi::uv_fs_fsync(ptr::null_mut(), req, fd, None))
    })
}

pub(crate) fn mkdir(path: &CStr, mode: i32) -> UvResult<i32> {
    // SAFETY: Paths are NUL-terminated and libuv initializes req synchronously.
    UvError::from_status(unsafe {
        with_request(|req| ffi::uv_fs_mkdir(ptr::null_mut(), req, path.as_ptr().cast(), mode, None))
    })
}

pub(crate) fn open(path: &CStr, flags: i32, mode: i32) -> UvResult<i32> {
    // SAFETY: Paths are NUL-terminated and libuv initializes req synchronously.
    UvError::from_status(unsafe {
        with_request(|req| {
            ffi::uv_fs_open(
                ptr::null_mut(),
                req,
                path.as_ptr().cast(),
                flags,
                mode,
                None,
            )
        })
    })
}

pub(crate) fn rename(from: &CStr, to: &CStr) -> UvResult<i32> {
    // SAFETY: Paths are NUL-terminated and libuv initializes req synchronously.
    UvError::from_status(unsafe {
        with_request(|req| {
            ffi::uv_fs_rename(
                ptr::null_mut(),
                req,
                from.as_ptr().cast(),
                to.as_ptr().cast(),
                None,
            )
        })
    })
}

pub(crate) fn rmdir(path: &CStr) -> UvResult<i32> {
    // SAFETY: Paths are NUL-terminated and libuv initializes req synchronously.
    UvError::from_status(unsafe {
        with_request(|req| ffi::uv_fs_rmdir(ptr::null_mut(), req, path.as_ptr().cast(), None))
    })
}

pub(crate) fn unlink(path: &CStr) -> UvResult<i32> {
    // SAFETY: Paths are NUL-terminated and libuv initializes req synchronously.
    UvError::from_status(unsafe {
        with_request(|req| ffi::uv_fs_unlink(ptr::null_mut(), req, path.as_ptr().cast(), None))
    })
}

pub(crate) fn utime(path: &CStr, atime: f64, mtime: f64) -> UvResult<i32> {
    // SAFETY: Paths are NUL-terminated and libuv initializes req synchronously.
    UvError::from_status(unsafe {
        with_request(|req| {
            ffi::uv_fs_utime(
                ptr::null_mut(),
                req,
                path.as_ptr().cast(),
                atime,
                mtime,
                None,
            )
        })
    })
}

pub(crate) fn mkdtemp(template: &CStr, copy_path: impl FnOnce(&CStr)) -> UvResult<i32> {
    // SAFETY: template is NUL-terminated. On success the returned path belongs to the live req.
    unsafe {
        with_request(|req| {
            let status = ffi::uv_fs_mkdtemp(ptr::null_mut(), req, template.as_ptr().cast(), None);
            if status == 0 {
                copy_path(CStr::from_ptr(ffi::uv_fs_get_path(req).cast()));
            }
            UvError::from_status(status)
        })
    }
}

pub(crate) fn realpath<T>(path: &CStr, copy_path: impl FnOnce(&CStr) -> T) -> UvResult<T> {
    // SAFETY: path is NUL-terminated. On success the result is consumed before req cleanup.
    unsafe {
        with_request(|req| {
            let status = ffi::uv_fs_realpath(ptr::null_mut(), req, path.as_ptr().cast(), None);
            UvError::from_status(status)?;
            Ok(copy_path(CStr::from_ptr(ffi::uv_fs_get_ptr(req).cast())))
        })
    }
}

#[repr(C)]
struct Dirent {
    name: *const u8,
    kind: i32,
}

const UV_FS: i32 = 6;
const UV_EOF: i32 = -4095;

// These three adapters borrow the editor ABI's inline Directory storage.
/// # Safety
/// dir must point to uninitialized, aligned Directory storage.
pub(crate) unsafe fn scandir(dir: *mut c_void, path: &CStr) -> bool {
    // SAFETY: Directory starts with uv_fs_t and the synchronous call initializes it.
    let status = unsafe { ffi::uv_fs_scandir(ptr::null_mut(), dir, path.as_ptr().cast(), 0, None) };
    if status < 0 {
        // SAFETY: libuv initialized the request even on failure.
        unsafe { closedir(dir) };
    }
    status >= 0
}

/// # Safety
/// dir must point to a successfully opened Directory. The returned name is owned by the scan.
pub(crate) unsafe fn scandir_next(dir: *mut c_void) -> *const u8 {
    // SAFETY: Directory has a uv_dirent_t immediately after its uv_fs_t.
    unsafe {
        let entry = dir
            .cast::<u8>()
            .add(ffi::uv_req_size(UV_FS))
            .cast::<Dirent>();
        if ffi::uv_fs_scandir_next(dir, entry.cast()) == UV_EOF {
            ptr::null()
        } else {
            (*entry).name
        }
    }
}

/// # Safety
/// dir must point to an initialized request that has not been cleaned up.
pub(crate) unsafe fn closedir(dir: *mut c_void) {
    // SAFETY: the caller transfers cleanup responsibility for this initialized request.
    unsafe { ffi::uv_fs_req_cleanup(dir) };
}

pub(in crate::runtime_rs::uv) mod dispatch;
pub(in crate::runtime_rs::uv) mod fs_extra;
pub(in crate::runtime_rs::uv) mod handles;
pub(crate) mod legacy;
pub(crate) mod luv_fs;
pub(crate) mod luv_handle;
pub(crate) mod luv_loop;
pub(crate) mod luv_pipe_tty;
pub(crate) mod luv_process;
pub(crate) mod luv_req;
pub(crate) mod luv_stream;
pub(crate) mod luv_watch;
pub(in crate::runtime_rs::uv) mod os;
pub(in crate::runtime_rs::uv) mod process;

pub(in crate::runtime_rs::uv) fn raw_main_loop() -> *mut c_void {
    (&raw mut crate::startup::globals_retired::main_loop).cast()
}
