//! libuv request storage and ABI calls.

use super::super::error::{UvError, UvResult};
use crate::ffi::libuv as ffi;
use crate::filesystem::{Stat, operations::Owner};
use core::{
    ffi::{CStr, c_void},
    mem::MaybeUninit,
    ptr,
};
use std::path::Path;

fn cstr_to_path(path: &CStr) -> UvResult<&Path> {
    #[cfg(unix)]
    {
        use std::ffi::OsStr;
        use std::os::unix::ffi::OsStrExt;
        Ok(Path::new(OsStr::from_bytes(path.to_bytes())))
    }
    #[cfg(not(unix))]
    {
        path.to_str().map(Path::new).map_err(|_| UvError::INVALID)
    }
}

fn io_to_uv_error(err: std::io::Error) -> UvError {
    match err.raw_os_error() {
        Some(code) if code > 0 => UvError::from_sys_error(code),
        _ => UvError::INVALID,
    }
}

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

pub fn error_message(error: i32) -> &'static CStr {
    // SAFETY: libuv answers with a NUL-terminated text that is never freed.
    unsafe { CStr::from_ptr(ffi::uv_strerror(error).cast()) }
}

pub fn translate_sys_error(error: i32) -> i32 {
    ffi::uv_translate_sys_error(error)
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

pub fn stat(path: &CStr) -> UvResult<Stat> {
    // SAFETY: path is NUL-terminated and the request lives through the synchronous call.
    metadata(|req| unsafe { ffi::uv_fs_stat(ptr::null_mut(), req, path.as_ptr().cast(), None) })
}

pub fn lstat(path: &CStr) -> UvResult<Stat> {
    // SAFETY: path is NUL-terminated and the request lives through the synchronous call.
    metadata(|req| unsafe { ffi::uv_fs_lstat(ptr::null_mut(), req, path.as_ptr().cast(), None) })
}

pub fn fstat(fd: i32) -> UvResult<Stat> {
    // SAFETY: fd is a scalar checked by libuv and metadata supplies the request.
    metadata(|req| unsafe { ffi::uv_fs_fstat(ptr::null_mut(), req, fd, None) })
}

pub fn access(path: &CStr, mode: i32) -> UvResult<i32> {
    // SAFETY: Paths are NUL-terminated and libuv initializes req synchronously.
    UvError::from_status(unsafe {
        with_request(|req| {
            ffi::uv_fs_access(ptr::null_mut(), req, path.as_ptr().cast(), mode, None)
        })
    })
}

pub fn chmod(path: &CStr, mode: i32) -> UvResult<i32> {
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(
            cstr_to_path(path)?,
            std::fs::Permissions::from_mode(mode as u32),
        )
        .map(|()| 0)
        .map_err(io_to_uv_error)
    }
    #[cfg(not(unix))]
    {
        let path = cstr_to_path(path)?;
        let mut perms = std::fs::metadata(path)
            .map_err(io_to_uv_error)?
            .permissions();
        perms.set_readonly((mode & 0o200) == 0);
        std::fs::set_permissions(path, perms)
            .map(|()| 0)
            .map_err(io_to_uv_error)
    }
}

pub fn chown(path: &CStr, uid: Owner, gid: Owner) -> UvResult<i32> {
    #[cfg(unix)]
    {
        let uid = (uid != u32::MAX).then_some(uid);
        let gid = (gid != u32::MAX).then_some(gid);
        std::os::unix::fs::chown(cstr_to_path(path)?, uid, gid)
            .map(|()| 0)
            .map_err(io_to_uv_error)
    }
    #[cfg(not(unix))]
    {
        let _ = (path, uid, gid);
        Ok(0)
    }
}

pub fn close(fd: i32) -> UvResult<i32> {
    // SAFETY: libuv validates the scalar arguments and initializes req synchronously.
    UvError::from_status(unsafe {
        with_request(|req| ffi::uv_fs_close(ptr::null_mut(), req, fd, None))
    })
}

pub fn copyfile(from: &CStr, to: &CStr, flags: i32) -> UvResult<i32> {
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

pub fn fchown(fd: i32, uid: Owner, gid: Owner) -> UvResult<i32> {
    // SAFETY: libuv validates the scalar arguments and initializes req synchronously.
    UvError::from_status(unsafe {
        with_request(|req| ffi::uv_fs_fchown(ptr::null_mut(), req, fd, uid, gid, None))
    })
}

pub fn fsync(fd: i32) -> UvResult<i32> {
    // SAFETY: libuv validates the scalar arguments and initializes req synchronously.
    UvError::from_status(unsafe {
        with_request(|req| ffi::uv_fs_fsync(ptr::null_mut(), req, fd, None))
    })
}

pub fn mkdir(path: &CStr, mode: i32) -> UvResult<i32> {
    let mut builder = std::fs::DirBuilder::new();
    #[cfg(unix)]
    {
        use std::os::unix::fs::DirBuilderExt;
        builder.mode(mode as u32);
    }
    #[cfg(not(unix))]
    let _ = mode;
    builder
        .create(cstr_to_path(path)?)
        .map(|()| 0)
        .map_err(io_to_uv_error)
}

pub fn open(path: &CStr, flags: i32, mode: i32) -> UvResult<i32> {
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

pub fn rename(from: &CStr, to: &CStr) -> UvResult<i32> {
    std::fs::rename(cstr_to_path(from)?, cstr_to_path(to)?)
        .map(|()| 0)
        .map_err(io_to_uv_error)
}

pub fn rmdir(path: &CStr) -> UvResult<i32> {
    std::fs::remove_dir(cstr_to_path(path)?)
        .map(|()| 0)
        .map_err(io_to_uv_error)
}

pub fn unlink(path: &CStr) -> UvResult<i32> {
    std::fs::remove_file(cstr_to_path(path)?)
        .map(|()| 0)
        .map_err(io_to_uv_error)
}

pub fn utime(path: &CStr, atime: f64, mtime: f64) -> UvResult<i32> {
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

pub fn mkdtemp(template: &CStr, copy_path: impl FnOnce(&CStr)) -> UvResult<i32> {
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

pub fn realpath<T>(path: &CStr, copy_path: impl FnOnce(&CStr) -> T) -> UvResult<T> {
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

/// Hands the name of each entry of the directory `path` to `each` until that answers false. An error
/// when `path` cannot be read.
pub fn each_entry(path: &CStr, mut each: impl FnMut(&CStr) -> bool) -> UvResult<()> {
    // SAFETY: `path` is NUL-terminated. A successful scan fills `entry`, and its name lives until the
    // next step of the scan.
    unsafe {
        with_request(|req| {
            let path = path.as_ptr().cast();
            UvError::from_status(ffi::uv_fs_scandir(ptr::null_mut(), req, path, 0, None))?;
            let mut entry = MaybeUninit::<Dirent>::uninit();
            while ffi::uv_fs_scandir_next(req, entry.as_mut_ptr().cast()) == 0
                && each(CStr::from_ptr((*entry.as_ptr()).name.cast()))
            {}
            Ok(())
        })
    }
}

pub(in crate::runtime_rs::uv) mod dispatch;
pub(in crate::runtime_rs::uv) mod fs_extra;
pub mod handles;
pub mod legacy;
pub mod luv_fs;
pub mod luv_handle;
pub mod luv_loop;
pub mod luv_pipe_tty;
pub mod luv_process;
pub mod luv_req;
pub mod luv_stream;
pub mod luv_watch;
pub(in crate::runtime_rs::uv) mod os;
pub(in crate::runtime_rs::uv) mod process;

pub fn raw_main_loop() -> *mut c_void {
    crate::startup::globals_retired::main_loop.get().cast()
}
