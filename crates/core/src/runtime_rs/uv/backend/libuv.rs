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
    const SUFFIX: &[u8] = b"XXXXXX";
    const ALPHABET: &[u8] = b"0123456789ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz";
    const MAX_ATTEMPTS: usize = 64;
    let raw = template.to_bytes();
    let Some(prefix) = raw.strip_suffix(SUFFIX) else {
        return Err(UvError::INVALID);
    };
    let mut candidate = Vec::with_capacity(raw.len() + 1);
    candidate.extend_from_slice(prefix);
    candidate.extend_from_slice(SUFFIX);
    let mut builder = std::fs::DirBuilder::new();
    #[cfg(unix)]
    {
        use std::os::unix::fs::DirBuilderExt;
        builder.mode(0o700);
    }
    let mut last_err = None;
    for attempt in 0..MAX_ATTEMPTS {
        let rand_bytes = os::random(SUFFIX.len()).unwrap_or_else(|_| {
            let mut seed = os::hrtime_ns() ^ ((os::getpid() as u64) << 32) ^ (attempt as u64);
            let mut out = Vec::with_capacity(SUFFIX.len());
            for _ in 0..SUFFIX.len() {
                seed = seed.wrapping_mul(6_364_136_223_846_793_005).wrapping_add(1);
                out.push((seed >> 33) as u8);
            }
            out
        });
        for (dst, &byte) in candidate[prefix.len()..].iter_mut().zip(&rand_bytes) {
            *dst = ALPHABET[usize::from(byte) % ALPHABET.len()];
        }
        let cstr = std::ffi::CString::new(candidate.as_slice()).map_err(|_| UvError::INVALID)?;
        match builder.create(cstr_to_path(cstr.as_c_str())?) {
            Ok(()) => {
                copy_path(cstr.as_c_str());
                return Ok(0);
            }
            Err(err) if err.kind() == std::io::ErrorKind::AlreadyExists => {
                last_err = Some(err);
            }
            Err(err) => return Err(io_to_uv_error(err)),
        }
    }
    Err(last_err.map_or(UvError::INVALID, io_to_uv_error))
}

pub fn realpath<T>(path: &CStr, copy_path: impl FnOnce(&CStr) -> T) -> UvResult<T> {
    let resolved = std::fs::canonicalize(cstr_to_path(path)?).map_err(io_to_uv_error)?;
    #[cfg(windows)]
    let bytes = {
        let s = resolved.to_str().ok_or(UvError::INVALID)?;
        if let Some(unc) = s.strip_prefix(r"\\?\UNC\") {
            format!(r"\\{unc}").into_bytes()
        } else if let Some(local) = s.strip_prefix(r"\\?\") {
            local.as_bytes().to_vec()
        } else {
            s.as_bytes().to_vec()
        }
    };
    #[cfg(not(windows))]
    let bytes = resolved.into_os_string().into_encoded_bytes();
    let cstr = std::ffi::CString::new(bytes).map_err(|_| UvError::INVALID)?;
    Ok(copy_path(cstr.as_c_str()))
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
    let entries = std::fs::read_dir(cstr_to_path(path)?).map_err(io_to_uv_error)?;
    let mut names = Vec::new();
    for item in entries {
        let Ok(entry) = item else {
            continue;
        };
        if let Ok(name) = std::ffi::CString::new(entry.file_name().into_encoded_bytes()) {
            names.push(name);
        }
    }
    names.sort_unstable_by(|a, b| a.as_bytes().cmp(b.as_bytes()));
    for name in &names {
        if !each(name.as_c_str()) {
            break;
        }
    }
    Ok(())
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
