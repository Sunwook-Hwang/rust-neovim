//! Filesystem changes, recursive directory creation, enumeration and canonicalization.
use super::{Callback, reovim_os_isdir, uv_fs_req_cleanup, with_request};
use crate::allocation::{xfree, xmalloc, xmemdupz};
use crate::paths::{full_name_save, is_pathsep, native_paths, path_tail_with_sep};
use crate::text::{length, reovim_text_strlcpy};
use core::{ffi::c_void, ptr};

#[cfg(unix)]
pub(crate) type Owner = u32;
#[cfg(windows)]
pub(crate) type Owner = u8;

#[repr(C)]
pub(super) struct Dirent {
    name: *const u8,
    kind: i32,
}

const UV_FS: i32 = 6;
const UV_EOF: i32 = -4095;
#[cfg(windows)]
const PATHSEP: u8 = b'\\';
#[cfg(not(windows))]
const PATHSEP: u8 = b'/';

unsafe extern "C" {
    fn uv_req_size(kind: i32) -> usize;
    fn uv_cwd(buf: *mut u8, size: *mut usize) -> i32;
    fn uv_exepath(buf: *mut u8, size: *mut usize) -> i32;
    fn uv_strerror(status: i32) -> *const u8;
    fn uv_fs_copyfile(
        l: *mut c_void,
        req: *mut c_void,
        from: *const u8,
        to: *const u8,
        flags: i32,
        cb: Callback,
    ) -> i32;
    fn uv_fs_fsync(l: *mut c_void, req: *mut c_void, fd: i32, cb: Callback) -> i32;
    fn uv_fs_chmod(
        l: *mut c_void,
        req: *mut c_void,
        path: *const u8,
        mode: i32,
        cb: Callback,
    ) -> i32;
    fn uv_fs_chown(
        l: *mut c_void,
        req: *mut c_void,
        path: *const u8,
        uid: Owner,
        gid: Owner,
        cb: Callback,
    ) -> i32;
    fn uv_fs_fchown(
        l: *mut c_void,
        req: *mut c_void,
        fd: i32,
        uid: Owner,
        gid: Owner,
        cb: Callback,
    ) -> i32;
    fn uv_fs_utime(
        l: *mut c_void,
        req: *mut c_void,
        path: *const u8,
        atime: f64,
        mtime: f64,
        cb: Callback,
    ) -> i32;
    fn uv_fs_rename(
        l: *mut c_void,
        req: *mut c_void,
        from: *const u8,
        to: *const u8,
        cb: Callback,
    ) -> i32;
    fn uv_fs_mkdir(
        l: *mut c_void,
        req: *mut c_void,
        path: *const u8,
        mode: i32,
        cb: Callback,
    ) -> i32;
    fn uv_fs_mkdtemp(l: *mut c_void, req: *mut c_void, template: *const u8, cb: Callback) -> i32;
    fn uv_fs_rmdir(l: *mut c_void, req: *mut c_void, path: *const u8, cb: Callback) -> i32;
    fn uv_fs_scandir(
        l: *mut c_void,
        req: *mut c_void,
        path: *const u8,
        flags: i32,
        cb: Callback,
    ) -> i32;
    fn uv_fs_scandir_next(req: *mut c_void, ent: *mut Dirent) -> i32;
    fn uv_fs_unlink(l: *mut c_void, req: *mut c_void, path: *const u8, cb: Callback) -> i32;
    fn uv_fs_realpath(l: *mut c_void, req: *mut c_void, path: *const u8, cb: Callback) -> i32;
    fn uv_fs_get_ptr(req: *const c_void) -> *mut c_void;
    fn uv_fs_get_path(req: *const c_void) -> *const u8;
}

#[unsafe(export_name = "os_dirname")]
pub(crate) unsafe extern "C" fn reovim_os_dirname(buf: *mut u8, capacity: usize) -> i32 {
    unsafe {
        let mut size = capacity;
        let status = uv_cwd(buf, &mut size);
        if status == 0 {
            return 1;
        }
        reovim_text_strlcpy(buf, uv_strerror(status), size.min(capacity));
        0
    }
}
#[unsafe(export_name = "os_exepath")]
pub(crate) unsafe extern "C" fn reovim_os_exepath(buf: *mut u8, size: *mut usize) -> i32 {
    unsafe { uv_exepath(buf, size) }
}
#[unsafe(export_name = "os_copy")]
pub(crate) unsafe extern "C" fn reovim_os_copy(from: *const u8, to: *const u8, flags: i32) -> i32 {
    unsafe { with_request(|r| uv_fs_copyfile(ptr::null_mut(), r, from, to, flags, None)) }
}
pub(crate) unsafe fn reovim_os_fsync(fd: i32, calls: *mut i64) -> i32 {
    unsafe {
        let status = with_request(|r| uv_fs_fsync(ptr::null_mut(), r, fd, None));
        *calls += 1;
        status
    }
}
#[unsafe(export_name = "os_fsync")]
pub unsafe extern "C" fn os_fsync(fd: i32) -> i32 {
    unsafe {
        reovim_os_fsync(
            fd,
            (&raw mut crate::startup::globals_retired::g_stats).cast(),
        )
    }
}
#[unsafe(export_name = "os_setperm")]
pub(crate) unsafe extern "C" fn reovim_os_setperm(path: *const u8, mode: i32) -> i32 {
    unsafe { i32::from(with_request(|r| uv_fs_chmod(ptr::null_mut(), r, path, mode, None)) == 0) }
}
#[unsafe(export_name = "os_chown")]
pub(crate) unsafe extern "C" fn reovim_os_chown(path: *const u8, uid: Owner, gid: Owner) -> i32 {
    unsafe { with_request(|r| uv_fs_chown(ptr::null_mut(), r, path, uid, gid, None)) }
}
#[unsafe(export_name = "os_fchown")]
pub(crate) unsafe extern "C" fn reovim_os_fchown(fd: i32, uid: Owner, gid: Owner) -> i32 {
    unsafe { with_request(|r| uv_fs_fchown(ptr::null_mut(), r, fd, uid, gid, None)) }
}
#[unsafe(export_name = "os_file_settime")]
pub(crate) unsafe extern "C" fn reovim_os_file_settime(
    path: *const u8,
    atime: f64,
    mtime: f64,
) -> i32 {
    unsafe { with_request(|r| uv_fs_utime(ptr::null_mut(), r, path, atime, mtime, None)) }
}
#[unsafe(export_name = "os_rename")]
pub(super) unsafe extern "C" fn reovim_os_rename(from: *const u8, to: *const u8) -> i32 {
    unsafe { i32::from(with_request(|r| uv_fs_rename(ptr::null_mut(), r, from, to, None)) == 0) }
}
#[unsafe(export_name = "os_mkdir")]
pub(super) unsafe extern "C" fn reovim_os_mkdir(path: *const u8, mode: i32) -> i32 {
    unsafe { with_request(|r| uv_fs_mkdir(ptr::null_mut(), r, path, mode, None)) }
}

pub(crate) unsafe fn reovim_os_mkdir_recurse(
    path: *const u8,
    mode: i32,
    failed: *mut *mut u8,
    created: *mut *mut u8,
    sep: u8,
) -> i32 {
    unsafe {
        let len = length(path);
        let dir: *mut u8 = xmemdupz(path.cast(), len).cast();
        let head = native_paths().past_head(dir);
        let saved = *head;
        let end = dir.add(len);
        let mut cursor = end;
        while !reovim_os_isdir(dir) {
            cursor = path_tail_with_sep(dir);
            if cursor <= head {
                *head = 0;
                break;
            }
            *cursor = 0;
        }
        while cursor != end {
            if cursor > head {
                *cursor = sep;
            } else {
                *head = saved;
            }
            let component = core::ffi::CStr::from_ptr(cursor.cast()).to_bytes();
            cursor = cursor.add(component.len());
            if cursor == end && component.iter().all(|&b| b == sep) {
                break;
            }
            let status = reovim_os_mkdir(dir, mode);
            if status != 0 {
                failed.write(dir);
                return status;
            }
            if !created.is_null() && (*created).is_null() {
                created.write(full_name_save(dir, false));
            }
        }
        xfree(dir.cast());
        0
    }
}

#[unsafe(export_name = "os_mkdir_recurse")]
pub unsafe extern "C" fn os_mkdir_recurse_c(
    path: *const u8,
    mode: i32,
    failed: *mut *mut u8,
    created: *mut *mut u8,
) -> i32 {
    unsafe { reovim_os_mkdir_recurse(path, mode, failed, created, PATHSEP) }
}

unsafe fn reovim_os_file_mkdir(
    path: *mut u8,
    mode: i32,
    sep: u8,
    no_name: *const u8,
    mkdir_error: *const u8,
) -> i32 {
    unsafe {
        if native_paths().directory_exists(path) {
            return 0;
        }
        let tail = path_tail_with_sep(path);
        let end = tail.add(length(tail));
        if end > path && is_pathsep(i32::from(*end.sub(1))) {
            crate::message::emsg(no_name);
            return -1;
        }
        let saved = *tail;
        *tail = 0;
        let mut failed = ptr::null_mut();
        let status = reovim_os_mkdir_recurse(path, mode, &mut failed, ptr::null_mut(), sep);
        if status < 0 {
            crate::message::semsg_fmt(
                mkdir_error,
                &[
                    crate::message::FormatArg::Str(failed),
                    crate::message::FormatArg::Str(uv_strerror(status)),
                ],
            );
            xfree(failed.cast());
        }
        *tail = saved;
        status
    }
}

#[unsafe(export_name = "os_file_mkdir")]
pub unsafe extern "C" fn os_file_mkdir(path: *mut u8, mode: i32) -> i32 {
    unsafe {
        reovim_os_file_mkdir(
            path,
            mode,
            PATHSEP,
            c"E32: No file name".as_ptr().cast(),
            c"E739: Cannot create directory %s: %s".as_ptr().cast(),
        )
    }
}

#[unsafe(export_name = "os_mkdtemp")]
pub(super) unsafe extern "C" fn reovim_os_mkdtemp(
    template: *const u8,
    path: *mut u8,
    capacity: usize,
) -> i32 {
    unsafe {
        with_request(|r| {
            let status = uv_fs_mkdtemp(ptr::null_mut(), r, template, None);
            if status == 0 {
                reovim_text_strlcpy(path, uv_fs_get_path(r), capacity);
            }
            status
        })
    }
}
#[unsafe(export_name = "os_rmdir")]
pub(super) unsafe extern "C" fn reovim_os_rmdir(path: *const u8) -> i32 {
    unsafe { with_request(|r| uv_fs_rmdir(ptr::null_mut(), r, path, None)) }
}
#[unsafe(export_name = "os_scandir")]
pub(super) unsafe extern "C" fn reovim_os_scandir(req: *mut c_void, path: *const u8) -> bool {
    unsafe {
        let status = uv_fs_scandir(ptr::null_mut(), req, path, 0, None);
        if status < 0 {
            reovim_os_closedir(req);
        }
        status >= 0
    }
}
pub(super) unsafe fn reovim_os_scandir_next(
    req: *mut c_void,
    ent: *mut Dirent,
    eof: i32,
) -> *const u8 {
    unsafe {
        if uv_fs_scandir_next(req, ent) == eof {
            ptr::null()
        } else {
            (*ent).name
        }
    }
}
#[unsafe(export_name = "os_scandir_next")]
pub unsafe extern "C" fn os_scandir_next(dir: *mut c_void) -> *const u8 {
    unsafe {
        let ent = dir.cast::<u8>().add(uv_req_size(UV_FS)).cast::<Dirent>();
        reovim_os_scandir_next(dir, ent, UV_EOF)
    }
}
#[unsafe(export_name = "os_closedir")]
pub(super) unsafe extern "C" fn reovim_os_closedir(req: *mut c_void) {
    unsafe {
        uv_fs_req_cleanup(req);
    }
}
#[unsafe(export_name = "os_remove")]
pub(crate) unsafe extern "C" fn reovim_os_remove(path: *const u8) -> i32 {
    unsafe { with_request(|r| uv_fs_unlink(ptr::null_mut(), r, path, None)) }
}
#[unsafe(export_name = "os_realpath")]
pub(crate) unsafe extern "C" fn reovim_os_realpath(
    name: *const u8,
    buf: *mut u8,
    size: usize,
) -> *mut u8 {
    unsafe {
        with_request(|r| {
            if uv_fs_realpath(ptr::null_mut(), r, name, None) != 0 {
                return ptr::null_mut();
            }
            let out = if buf.is_null() {
                xmalloc(size).cast()
            } else {
                buf
            };
            reovim_text_strlcpy(out, uv_fs_get_ptr(r).cast(), size);
            out
        })
    }
}

pub(crate) unsafe fn os_exepath(buf: *mut u8, size: *mut usize) -> i32 {
    unsafe { reovim_os_exepath(buf, size) }
}

pub(crate) unsafe fn os_fchown(fd: i32, uid: Owner, gid: Owner) -> i32 {
    unsafe { reovim_os_fchown(fd, uid, gid) }
}

pub(crate) unsafe fn os_mkdir_recurse(
    path: *const u8,
    mode: i32,
    failed: *mut *mut u8,
    created: *mut *mut u8,
) -> i32 {
    let sep = if cfg!(windows) { b'\\' } else { b'/' };
    unsafe { reovim_os_mkdir_recurse(path, mode, failed, created, sep) }
}

pub(crate) unsafe fn os_remove(path: *const u8) -> i32 {
    unsafe { reovim_os_remove(path) }
}
