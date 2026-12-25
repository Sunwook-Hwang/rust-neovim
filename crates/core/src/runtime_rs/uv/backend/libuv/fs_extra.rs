//! Owned filesystem results and asynchronous filesystem requests.

use super::{
    Dirent, UV_EOF, UV_FS, ffi,
    handles::{Request, can_dispatch, fast_callback_boundary, with_loop},
    with_request,
};
use crate::{
    filesystem::{Stat, operations::Owner},
    runtime_rs::uv::error::{UvError, UvResult},
};
use core::{
    ffi::{CStr, c_void},
    marker::PhantomData,
    mem::MaybeUninit,
    ptr,
};
use std::{cell::Cell, ffi::CString, rc::Rc};

#[repr(C)]
struct Buffer {
    #[cfg(windows)]
    len: u32,
    base: *mut u8,
    #[cfg(unix)]
    len: usize,
}

impl Buffer {
    fn new(base: *mut u8, len: usize) -> UvResult<Self> {
        #[cfg(windows)]
        let len = u32::try_from(len).map_err(|_| super::handles::INVALID)?;
        Ok(Self { base, len })
    }

    fn native(&self) -> *const c_void {
        (self as *const Self).cast()
    }
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct DirEntry {
    pub name: CString,
    pub kind: i32,
}

struct AnyReq;
struct StatReq;
struct LinkReq;
struct PathReq;
struct ScandirReq;

/// Borrowed handle to a completed, not-yet-cleaned-up `uv_fs_t` of request kind `K`.
struct CompletedReq<'a, K = AnyReq> {
    ptr: *mut c_void,
    _marker: PhantomData<(&'a mut c_void, K)>,
}

impl<'a, K> CompletedReq<'a, K> {
    /// # Safety
    /// `ptr` must point to a completed, not-yet-cleaned-up `uv_fs_t` whose operation matches `K`,
    /// remaining valid for `'a`.
    unsafe fn from_raw(ptr: *mut c_void) -> Self {
        Self {
            ptr,
            _marker: PhantomData,
        }
    }

    fn result(&self) -> UvResult<usize> {
        // SAFETY: `CompletedReq` guarantees `self.ptr` is a completed `uv_fs_t`.
        let status = unsafe { ffi::uv_fs_get_result(self.ptr) };
        usize::try_from(status).map_err(|_| UvError(status as i32))
    }

    fn scalar(self) -> UvResult<i32> {
        self.result().map(|value| value as i32)
    }
}

fn scalar(req: CompletedReq<'_, AnyReq>) -> UvResult<i32> {
    req.scalar()
}

fn metadata(req: CompletedReq<'_, StatReq>) -> UvResult<Stat> {
    req.result()?;
    // SAFETY: `StatReq` guarantees a succeeded stat request with an initialized `uv_stat_t`.
    Ok(unsafe { ffi::uv_fs_get_statbuf(req.ptr).read() })
}

fn link_target(req: CompletedReq<'_, LinkReq>) -> UvResult<CString> {
    req.result()?;
    // SAFETY: `LinkReq` guarantees a succeeded readlink/realpath with a NUL-terminated ptr.
    Ok(unsafe { CStr::from_ptr(ffi::uv_fs_get_ptr(req.ptr).cast()).to_owned() })
}

fn created_path(req: CompletedReq<'_, PathReq>) -> UvResult<CString> {
    req.result()?;
    // SAFETY: `PathReq` guarantees a succeeded mkdtemp with a NUL-terminated generated path.
    Ok(unsafe { CStr::from_ptr(ffi::uv_fs_get_path(req.ptr).cast()).to_owned() })
}

fn entries(req: &CompletedReq<'_, ScandirReq>) -> UvResult<Vec<DirEntry>> {
    let mut found = Vec::new();
    loop {
        let mut out = MaybeUninit::<Dirent>::uninit();
        // SAFETY: `ScandirReq` guarantees a succeeded scandir and `out` has `uv_dirent_t` layout.
        let status = unsafe { ffi::uv_fs_scandir_next(req.ptr, out.as_mut_ptr().cast()) };
        if status == UV_EOF {
            return Ok(found);
        }
        UvError::from_status(status)?;
        // SAFETY: on success the initialized entry and its name stay live until the next call.
        let (name, kind) = unsafe {
            let out = out.assume_init();
            (CStr::from_ptr(out.name.cast()).to_owned(), out.kind)
        };
        found.push(DirEntry { name, kind });
    }
}

/// Decode a completed scan, including the error result before attempting to iterate.
fn scan_result(req: CompletedReq<'_, ScandirReq>) -> UvResult<Vec<DirEntry>> {
    req.result()?;
    entries(&req)
}

pub fn mkdtemp_owned(template: &CStr) -> UvResult<CString> {
    // SAFETY: the path is copied before the completed request is cleaned up.
    unsafe {
        with_request(|req| {
            ffi::uv_fs_mkdtemp(ptr::null_mut(), req, template.as_ptr().cast(), None);
            created_path(CompletedReq::from_raw(req))
        })
    }
}

fn sync_status(submit: impl FnOnce(*mut c_void) -> i32) -> UvResult<i32> {
    // SAFETY: each caller invokes a synchronous filesystem operation that initializes req.
    UvError::from_status(unsafe { with_request(submit) })
}

fn read_buffer(len: usize) -> UvResult<Vec<u8>> {
    #[cfg(windows)]
    if u32::try_from(len).is_err() {
        return Err(super::handles::INVALID);
    }
    #[cfg(unix)]
    const ENOMEM: UvError = UvError(-12);
    #[cfg(windows)]
    const ENOMEM: UvError = UvError(-4057);
    let mut bytes = Vec::new();
    reovim_base::allocation::fallible(|| bytes.try_reserve_exact(len)).map_err(|_| ENOMEM)?;
    bytes.resize(len, 0);
    Ok(bytes)
}

pub fn read(fd: i32, len: usize, offset: i64) -> UvResult<Vec<u8>> {
    let mut bytes = read_buffer(len)?;
    let buf = Buffer::new(bytes.as_mut_ptr(), len)?;
    // SAFETY: buf points to writable bytes that stay live through the synchronous operation.
    let actual = unsafe {
        with_request(|req| {
            ffi::uv_fs_read(
                ptr::null_mut(),
                req,
                fd,
                buf.native(),
                1,
                offset,
                ptr::null(),
            );
            let completed: CompletedReq<'_, AnyReq> = CompletedReq::from_raw(req);
            completed.result()
        })
    }?;
    bytes.truncate(actual);
    Ok(bytes)
}

pub fn write(fd: i32, bytes: &[u8], offset: i64) -> UvResult<usize> {
    let buf = Buffer::new(bytes.as_ptr().cast_mut(), bytes.len())?;
    // SAFETY: uv_fs_write reads but does not modify bytes during this synchronous operation.
    unsafe {
        with_request(|req| {
            ffi::uv_fs_write(
                ptr::null_mut(),
                req,
                fd,
                buf.native(),
                1,
                offset,
                ptr::null(),
            );
            let completed: CompletedReq<'_, AnyReq> = CompletedReq::from_raw(req);
            completed.result()
        })
    }
}

pub fn link(from: &CStr, to: &CStr) -> UvResult<i32> {
    // SAFETY: both paths remain live for the synchronous operation.
    sync_status(|req| unsafe {
        ffi::uv_fs_link(
            ptr::null_mut(),
            req,
            from.as_ptr().cast(),
            to.as_ptr().cast(),
            None,
        )
    })
}

pub fn symlink(from: &CStr, to: &CStr, flags: i32) -> UvResult<i32> {
    // SAFETY: both paths remain live for the synchronous operation.
    sync_status(|req| unsafe {
        ffi::uv_fs_symlink(
            ptr::null_mut(),
            req,
            from.as_ptr().cast(),
            to.as_ptr().cast(),
            flags,
            None,
        )
    })
}

pub fn readlink(path: &CStr) -> UvResult<CString> {
    // SAFETY: path is NUL-terminated and the result is copied before request cleanup.
    unsafe {
        with_request(|req| {
            ffi::uv_fs_readlink(ptr::null_mut(), req, path.as_ptr().cast(), None);
            link_target(CompletedReq::from_raw(req))
        })
    }
}

pub fn fchmod(fd: i32, mode: i32) -> UvResult<i32> {
    // SAFETY: fd and mode are validated by libuv.
    sync_status(|req| unsafe { ffi::uv_fs_fchmod(ptr::null_mut(), req, fd, mode, None) })
}

pub fn scan(path: &CStr) -> UvResult<Vec<DirEntry>> {
    // SAFETY: path is NUL-terminated. Entries are copied before request cleanup.
    unsafe {
        with_request(|req| {
            UvError::from_status(ffi::uv_fs_scandir(
                ptr::null_mut(),
                req,
                path.as_ptr().cast(),
                0,
                None,
            ))?;
            entries(&CompletedReq::from_raw(req))
        })
    }
}

struct Cleanup(*mut c_void);

impl Cleanup {
    fn as_any(&self) -> CompletedReq<'_, AnyReq> {
        // SAFETY: `Cleanup` owns a completed `uv_fs_t` until `Drop::drop` cleans it up.
        unsafe { CompletedReq::from_raw(self.0) }
    }
}

impl Drop for Cleanup {
    fn drop(&mut self) {
        // SAFETY: this guard is only created after libuv initializes the request.
        unsafe { ffi::uv_fs_req_cleanup(self.0) };
    }
}

/// Identity of a submitted filesystem request. Copies observe the same completion.
#[derive(Clone)]
pub struct FsRequest(Rc<Cell<bool>>);

impl FsRequest {
    pub fn is_pending(&self) -> bool {
        self.0.get()
    }
}

struct ActiveRequest(Rc<Cell<bool>>);

impl Drop for ActiveRequest {
    fn drop(&mut self) {
        self.0.set(false);
    }
}

type Finish = Box<dyn FnOnce(Cleanup)>;
type Call = unsafe extern "C" fn(*mut c_void);

struct Pending {
    active: ActiveRequest,
    finish: Finish,
}

fn submit(
    call: impl FnOnce(*mut c_void, *mut c_void, Call) -> i32,
    finish: impl FnOnce(Cleanup) + 'static,
) -> UvResult<FsRequest> {
    with_loop(|loop_| {
        let request = FsRequest(Rc::new(Cell::new(true)));
        let pending = Pending {
            active: ActiveRequest(Rc::clone(&request.0)),
            finish: Box::new(finish),
        };
        Request::submit(UV_FS, pending, |req| {
            let status = call(loop_, req, complete);
            if status < 0 {
                // A failed submission never completes, but libuv initialized its request.
                drop(Cleanup(req));
            }
            status
        })?;
        Ok(request)
    })
}

unsafe extern "C" fn complete(req: *mut c_void) {
    fast_callback_boundary(|| {
        // SAFETY: libuv completes a successfully submitted request exactly once.
        let request = unsafe { Request::<Pending>::take(req) };
        let Pending { active, finish } = request.data;
        drop(active);
        finish(Cleanup(req));
    });
}

type Decode<K, T> = fn(CompletedReq<'_, K>) -> UvResult<T>;

/// # Safety
/// `call` submits the request it is given, and the operation it submits matches `K`.
unsafe fn queue<K: 'static, T: 'static>(
    call: impl FnOnce(*mut c_void, *mut c_void, Call) -> i32,
    decode: Decode<K, T>,
    callback: impl FnOnce(UvResult<T>) + 'static,
) -> UvResult<FsRequest> {
    submit(call, move |cleanup| {
        if can_dispatch() {
            // SAFETY: the caller pairs `call` with `K`; `cleanup` keeps the completed request live until dropped below.
            let value = decode(unsafe { CompletedReq::from_raw(cleanup.0) });
            drop(cleanup);
            callback(value);
        }
    })
}

pub fn open_async(
    path: &CStr,
    flags: i32,
    mode: i32,
    callback: impl FnOnce(UvResult<i32>) + 'static,
) -> UvResult<FsRequest> {
    submit(
        // SAFETY: libuv copies the NUL-terminated path for the worker.
        |loop_, req, done| unsafe {
            ffi::uv_fs_open(loop_, req, path.as_ptr().cast(), flags, mode, Some(done))
        },
        move |cleanup| {
            let fd = cleanup.as_any().scalar();
            drop(cleanup);
            if can_dispatch() {
                callback(fd);
            } else if let Ok(fd) = fd {
                // No callback receives ownership when the editor drains its loop.
                let _ = super::close(fd);
            }
        },
    )
}

pub fn read_async(
    fd: i32,
    len: usize,
    offset: i64,
    callback: impl FnOnce(UvResult<Vec<u8>>) + 'static,
) -> UvResult<FsRequest> {
    let mut bytes = read_buffer(len)?;
    let buf = Box::new(Buffer::new(bytes.as_mut_ptr(), len)?);
    let native = buf.native();
    submit(
        // SAFETY: finish owns buf and its backing bytes until libuv completes.
        |loop_, req, done| unsafe {
            ffi::uv_fs_read(loop_, req, fd, native, 1, offset, done as *const c_void)
        },
        move |cleanup| {
            if can_dispatch() {
                let value = cleanup.as_any().result().map(|count| {
                    bytes.truncate(count);
                    bytes
                });
                drop(cleanup);
                drop(buf);
                callback(value);
            }
        },
    )
}

pub fn write_async(
    fd: i32,
    bytes: &[u8],
    offset: i64,
    callback: impl FnOnce(UvResult<usize>) + 'static,
) -> UvResult<FsRequest> {
    let bytes = bytes.to_vec();
    let buf = Box::new(Buffer::new(bytes.as_ptr().cast_mut(), bytes.len())?);
    let native = buf.native();
    submit(
        // SAFETY: finish owns buf and its backing bytes until libuv completes.
        |loop_, req, done| unsafe {
            ffi::uv_fs_write(loop_, req, fd, native, 1, offset, done as *const c_void)
        },
        move |cleanup| {
            if can_dispatch() {
                let value = cleanup.as_any().result();
                drop(cleanup);
                drop(buf);
                drop(bytes);
                callback(value);
            }
        },
    )
}

// These operations use the same callback signature and differ only in their arguments
// and how they decode the completed request. Libuv copies path arguments during submission.
macro_rules! fs_request {
    (
        $name:ident($($arg:ident: $ty:ty),+) -> $result:ty,
        $decode:ident, $native:path, $($value:expr),+
    ) => {
        pub fn $name(
            $($arg: $ty,)+
            callback: impl FnOnce(UvResult<$result>) + 'static,
        ) -> UvResult<FsRequest> {
            let call = |loop_: *mut c_void, req: *mut c_void, done: Call| {
                // SAFETY: the request and supplied C strings remain live through submission.
                unsafe { $native(loop_, req, $($value,)+ Some(done)) }
            };
            // SAFETY: `$decode` takes the kind of request that `$native` completes.
            unsafe { queue(call, $decode, callback) }
        }
    };
}

fs_request!(
    stat_async(path: &CStr) -> Stat,
    metadata,
    ffi::uv_fs_stat,
    path.as_ptr().cast()
);
fs_request!(
    lstat_async(path: &CStr) -> Stat,
    metadata,
    ffi::uv_fs_lstat,
    path.as_ptr().cast()
);
fs_request!(
    access_async(path: &CStr, mode: i32) -> i32,
    scalar,
    ffi::uv_fs_access,
    path.as_ptr().cast(),
    mode
);
fs_request!(
    scandir_async(path: &CStr) -> Vec<DirEntry>,
    scan_result,
    ffi::uv_fs_scandir,
    path.as_ptr().cast(),
    0
);
fs_request!(
    chmod_async(path: &CStr, mode: i32) -> i32,
    scalar,
    ffi::uv_fs_chmod,
    path.as_ptr().cast(),
    mode
);
fs_request!(
    copyfile_async(from: &CStr, to: &CStr, flags: i32) -> i32,
    scalar,
    ffi::uv_fs_copyfile,
    from.as_ptr().cast(),
    to.as_ptr().cast(),
    flags
);
fs_request!(
    readlink_async(path: &CStr) -> CString,
    link_target,
    ffi::uv_fs_readlink,
    path.as_ptr().cast()
);
fs_request!(
    symlink_async(from: &CStr, to: &CStr, flags: i32) -> i32,
    scalar,
    ffi::uv_fs_symlink,
    from.as_ptr().cast(),
    to.as_ptr().cast(),
    flags
);
fs_request!(
    mkdir_async(path: &CStr, mode: i32) -> i32,
    scalar,
    ffi::uv_fs_mkdir,
    path.as_ptr().cast(),
    mode
);
fs_request!(
    rmdir_async(path: &CStr) -> i32,
    scalar,
    ffi::uv_fs_rmdir,
    path.as_ptr().cast()
);
fs_request!(
    unlink_async(path: &CStr) -> i32,
    scalar,
    ffi::uv_fs_unlink,
    path.as_ptr().cast()
);

fs_request!(
    realpath_async(path: &CStr) -> CString,
    link_target,
    ffi::uv_fs_realpath,
    path.as_ptr().cast()
);
fs_request!(
    mkdtemp_async(template: &CStr) -> CString,
    created_path,
    ffi::uv_fs_mkdtemp,
    template.as_ptr().cast()
);
fs_request!(
    link_async(from: &CStr, to: &CStr) -> i32,
    scalar,
    ffi::uv_fs_link,
    from.as_ptr().cast(),
    to.as_ptr().cast()
);
fs_request!(
    rename_async(from: &CStr, to: &CStr) -> i32,
    scalar,
    ffi::uv_fs_rename,
    from.as_ptr().cast(),
    to.as_ptr().cast()
);
fs_request!(close_async(fd: i32) -> i32, scalar, ffi::uv_fs_close, fd);
fs_request!(fstat_async(fd: i32) -> Stat, metadata, ffi::uv_fs_fstat, fd);
fs_request!(
    fchmod_async(fd: i32, mode: i32) -> i32,
    scalar,
    ffi::uv_fs_fchmod,
    fd,
    mode
);
fs_request!(
    fchown_async(fd: i32, uid: Owner, gid: Owner) -> i32,
    scalar,
    ffi::uv_fs_fchown,
    fd,
    uid,
    gid
);
