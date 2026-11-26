//! Filesystem changes, recursive directory creation, enumeration and canonicalization.
use super::reovim_os_isdir;
use crate::allocation::{xfree, xmalloc, xmemdupz};
use crate::paths::{full_name_save, is_pathsep, native_paths, path_tail_with_sep};
use crate::runtime_rs::uv::{error::UvError, fs, os};
use crate::text::{length, reovim_text_strlcpy};
use core::{
    ffi::{CStr, c_void},
    ptr,
};

#[cfg(unix)]
pub(crate) type Owner = u32;
#[cfg(windows)]
pub(crate) type Owner = u8;

#[cfg(windows)]
const PATHSEP: u8 = b'\\';
#[cfg(not(windows))]
const PATHSEP: u8 = b'/';

pub(crate) unsafe extern "C" fn reovim_os_dirname(buf: *mut u8, capacity: usize) -> i32 {
    unsafe {
        let mut size = capacity;
        let status = os::cwd_into(buf, &mut size);
        if status == 0 {
            return 1;
        }
        reovim_text_strlcpy(buf, UvError(status).message_ptr(), size.min(capacity));
        0
    }
}
pub(crate) unsafe extern "C" fn reovim_os_exepath(buf: *mut u8, size: *mut usize) -> i32 {
    // SAFETY: The ABI supplies writable path storage and its capacity.
    unsafe { os::exepath_into(buf, size) }
}
pub(crate) unsafe extern "C" fn reovim_os_copy(from: *const u8, to: *const u8, flags: i32) -> i32 {
    // SAFETY: the editor passes NUL-terminated paths.
    unsafe {
        UvError::status(fs::copyfile(
            CStr::from_ptr(from.cast()),
            CStr::from_ptr(to.cast()),
            flags,
        ))
    }
}
pub(crate) unsafe fn reovim_os_fsync(fd: i32, calls: *mut i64) -> i32 {
    unsafe {
        let status = UvError::status(fs::fsync(fd));
        *calls += 1;
        status
    }
}
pub unsafe extern "C" fn os_fsync(fd: i32) -> i32 {
    unsafe {
        reovim_os_fsync(
            fd,
            (&raw mut crate::startup::globals_retired::g_stats).cast(),
        )
    }
}
pub(crate) unsafe extern "C" fn reovim_os_setperm(path: *const u8, mode: i32) -> i32 {
    // SAFETY: the editor passes NUL-terminated paths.
    unsafe { i32::from(fs::chmod(CStr::from_ptr(path.cast()), mode).is_ok()) }
}
pub(crate) unsafe extern "C" fn reovim_os_chown(path: *const u8, uid: Owner, gid: Owner) -> i32 {
    // SAFETY: the editor passes NUL-terminated paths.
    unsafe { UvError::status(fs::chown(CStr::from_ptr(path.cast()), uid, gid)) }
}
pub(crate) unsafe extern "C" fn reovim_os_fchown(fd: i32, uid: Owner, gid: Owner) -> i32 {
    UvError::status(fs::fchown(fd, uid, gid))
}
pub(crate) unsafe extern "C" fn reovim_os_file_settime(
    path: *const u8,
    atime: f64,
    mtime: f64,
) -> i32 {
    // SAFETY: the editor passes NUL-terminated paths.
    unsafe { UvError::status(fs::utime(CStr::from_ptr(path.cast()), atime, mtime)) }
}
pub(crate) unsafe extern "C" fn reovim_os_rename(from: *const u8, to: *const u8) -> i32 {
    // SAFETY: the editor passes NUL-terminated paths.
    unsafe { i32::from(fs::rename(CStr::from_ptr(from.cast()), CStr::from_ptr(to.cast())).is_ok()) }
}
pub(crate) unsafe extern "C" fn reovim_os_mkdir(path: *const u8, mode: i32) -> i32 {
    // SAFETY: the editor passes NUL-terminated paths.
    unsafe { UvError::status(fs::mkdir(CStr::from_ptr(path.cast()), mode)) }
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
                    crate::message::FormatArg::Str(UvError(status).message_ptr()),
                ],
            );
            xfree(failed.cast());
        }
        *tail = saved;
        status
    }
}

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

pub(super) unsafe extern "C" fn reovim_os_mkdtemp(
    template: *const u8,
    path: *mut u8,
    capacity: usize,
) -> i32 {
    // SAFETY: template is a C string and path is writable for capacity bytes.
    unsafe {
        UvError::status(fs::mkdtemp(CStr::from_ptr(template.cast()), |created| {
            reovim_text_strlcpy(path, created.as_ptr().cast(), capacity);
        }))
    }
}
pub(crate) unsafe extern "C" fn reovim_os_rmdir(path: *const u8) -> i32 {
    // SAFETY: the editor passes NUL-terminated paths.
    unsafe { UvError::status(fs::rmdir(CStr::from_ptr(path.cast()))) }
}
pub(crate) unsafe extern "C" fn reovim_os_scandir(req: *mut c_void, path: *const u8) -> bool {
    // SAFETY: the editor provides uninitialized Directory storage and a C string.
    unsafe { fs::scandir(req, CStr::from_ptr(path.cast())) }
}

pub unsafe extern "C" fn os_scandir_next(dir: *mut c_void) -> *const u8 {
    // SAFETY: the editor calls this only after successfully opening dir.
    unsafe { fs::scandir_next(dir) }
}

pub(crate) unsafe extern "C" fn reovim_os_closedir(req: *mut c_void) {
    // SAFETY: the editor closes each successfully opened directory once.
    unsafe { fs::closedir(req) }
}
pub(crate) unsafe extern "C" fn reovim_os_remove(path: *const u8) -> i32 {
    // SAFETY: the editor passes NUL-terminated paths.
    unsafe { UvError::status(fs::unlink(CStr::from_ptr(path.cast()))) }
}
pub(crate) unsafe extern "C" fn reovim_os_realpath(
    name: *const u8,
    buf: *mut u8,
    size: usize,
) -> *mut u8 {
    // SAFETY: name is a C string. If non-null, buf is writable for size bytes.
    unsafe {
        fs::realpath(CStr::from_ptr(name.cast()), |resolved| {
            let out = if buf.is_null() {
                xmalloc(size).cast()
            } else {
                buf
            };
            reovim_text_strlcpy(out, resolved.as_ptr().cast(), size);
            out
        })
        .unwrap_or(ptr::null_mut())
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
