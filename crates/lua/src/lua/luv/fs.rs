//! Lua filesystem requests and directory userdata, following luv 1.52.1-0.

use super::native::{self, Req};
use super::req::ReqData;
use super::{LuvStack, NOREF, REGISTRY, ReqKind, SafeMethod, context, req, stat, stream};
use crate::{
    filesystem::operations::Owner,
    runtime_rs::uv::{error::UvError, fs::open_flags, luv_fs as uv, luv_stream::Buffer},
};
use core::{
    ffi::{CStr, c_void},
    ptr::{self, NonNull},
};
use std::rc::Rc;

const DIRECTORY: &CStr = c"uv_dir";
const SCANDIR: &CStr = c"uv_fs_scandir";

struct Directory {
    handle: *mut c_void,
    entries_ref: i32,
    reading: bool,
    close_on_read: bool,
}

mod sealed {
    use super::super::req::ReqData;
    use std::rc::Rc;

    /// Linear (non-`Copy`) handle to an initialized `uv_fs_t` request with live `ReqData`.
    /// Consumed by `release_request` to prevent double cleanup and use-after-`uv_fs_req_cleanup`.
    pub(super) struct FsReq(Rc<ReqData>);

    impl FsReq {
        /// # Safety
        /// The request was given to a libuv filesystem call.
        #[inline]
        pub(super) unsafe fn new(data: Rc<ReqData>) -> Self {
            Self(data)
        }

        #[inline]
        pub(super) fn raw(&self) -> *mut core::ffi::c_void {
            self.0.native().as_ptr()
        }

        pub(super) fn data(&self) -> &ReqData {
            &self.0
        }
    }
}
use sealed::FsReq;

#[inline(never)]
fn allocate(s: LuvStack, callback: i32) -> Rc<ReqData> {
    req::alloc(s, ReqKind::Fs, req::continuation(s, callback))
}

unsafe fn submit(
    s: LuvStack,
    data: Rc<ReqData>,
    operation: impl FnOnce(*mut c_void, *mut c_void, native::OnFs) -> i32,
) -> i32 {
    // SAFETY: raw is rooted in this VM. The operation initializes a uv_fs_t and consumes or
    // copies the borrowed arguments before returning. Long-lived payloads are rooted in raw.
    unsafe {
        let callback = completion_hook(&data);
        let loop_ = data.ctx().open_loop(s).as_ptr();
        let status = operation(loop_, data.native().as_ptr(), callback);
        finish_submission(s, data, callback.is_some(), status)
    }
}

fn completion_hook(data: &req::ReqData) -> native::OnFs {
    if data.callback_ref.get() == NOREF {
        None
    } else {
        Some(complete)
    }
}

#[inline(never)]
unsafe fn finish_submission(
    s: LuvStack,
    data: Rc<ReqData>,
    asynchronous: bool,
    status: i32,
) -> i32 {
    // SAFETY: `raw` is an initialized `uv_fs_t` whose metadata remains rooted. For an
    // accepted asynchronous request the callback owns cleanup; otherwise libuv is done with `raw`.
    unsafe {
        let mut req = FsReq::new(data);
        let kind = uv::kind(req.raw());
        if kind != uv::kind::ACCESS && status < 0 {
            s.push_nil();
            let err_name = {
                let path = request_path(&req);
                push_error(s, uv::result(req.raw()) as i32, path, req.data(), kind)
            };
            s.push_bytes(err_name.as_bytes());
            if kind != uv::kind::SCANDIR
                && let Some(owned) = release_request(s, req)
            {
                owned.cleanup(s);
            }
            return 3;
        }
        if asynchronous {
            s.raw_geti(REGISTRY, req.data().req_ref);
            return 1;
        }
        let count = push_result(s, &mut req);
        if kind != uv::kind::SCANDIR
            && let Some(owned) = release_request(s, req)
        {
            owned.cleanup(s);
        }
        count
    }
}

#[inline(never)]
fn release_request(s: LuvStack, req: FsReq) -> Option<Rc<ReqData>> {
    // SAFETY: libuv has finished with `req`. A readdir request roots its directory until the
    // native entry names are released. Only then may another read or a close start.
    unsafe {
        let kind = uv::kind(req.raw());
        uv::cleanup(req.raw());
        let data = ReqData::of(req.data().native())?;
        data.detach();
        if kind == uv::kind::READDIR {
            s.raw_geti(REGISTRY, data.single_ref());
            let close_handle = s
                .inner()
                .with_boxed_mut::<Directory, _>(-1, DIRECTORY, |dir| {
                    dir.reading = false;
                    if dir.close_on_read {
                        Some(take_directory(s, dir))
                    } else {
                        None
                    }
                })
                .flatten();
            if let Some(handle) = close_handle {
                uv::close_directory(data.ctx().open_loop(s).as_ptr(), handle);
                drop(s.inner().take_boxed::<Directory>(-1, DIRECTORY));
            }
            s.pop(1);
            data.unref_payload(s);
        }
        Some(data)
    }
}

unsafe extern "C-unwind" fn complete(raw: *mut c_void) {
    // SAFETY: libuv provides the initialized request on its owning loop. Detached scandir
    // metadata can be observed when a finalizer precedes loop shutdown.
    unsafe {
        let Some(data) = NonNull::new(raw).and_then(|raw| ReqData::of(Req::from_raw(raw))) else {
            return;
        };
        let mut req = FsReq::new(Rc::clone(&data));
        let s = data.stack();
        let kind = uv::kind(req.raw());
        if kind == uv::kind::SCANDIR {
            if data.callback_ref.get() == NOREF {
                // The wrapper finalized during shutdown while libuv still owned the request.
                uv::cleanup(req.raw());
                data.detach();
                data.cleanup(s);
                return;
            }
            // Keep the wrapper alive through the protected call even on error, where it is
            // absent from the arguments. Its GC owns both the native cleanup and metadata.
            s.raw_geti(REGISTRY, data.single_ref());
            data.unref_payload(s);
            let result = uv::result(req.raw());
            let args = if result < 0 {
                let path = request_path(&req);
                push_error(s, result as i32, path, &data, kind);
                1
            } else {
                s.push_nil();
                s.push_value(-2);
                2
            };
            data.fulfill(args);
            s.pop(1);
            return;
        }

        let result = uv::result(req.raw());
        let args = if kind != uv::kind::ACCESS && result < 0 {
            let path = request_path(&req);
            push_error(s, result as i32, path, &data, kind);
            1
        } else {
            s.push_nil();
            1 + push_result(s, &mut req)
        };
        // The request must be invalid inside the callback. In particular a readdir
        // callback may close the directory as soon as its result has been copied.
        if let Some(owned) = release_request(s, req) {
            owned.fulfill(args);
            owned.cleanup(s);
        }
    }
}

/// The path stored in the request (for mkdtemp and mkstemp the generated one).
fn request_path(req: &FsReq) -> Option<&[u8]> {
    // SAFETY: libuv stores null or a NUL-terminated path that remains valid while `req` is live.
    unsafe {
        let path = uv::path(req.raw());
        (!path.is_null()).then(|| CStr::from_ptr(path.cast()).to_bytes())
    }
}

fn format_fs_error(name: &[u8], msg: &[u8], path: Option<&[u8]>, dest: Option<&[u8]>) -> Vec<u8> {
    if let Some(dest) = dest {
        let src = path.unwrap_or(b"(null)"); // as lua_pushfstring() writes it
        [name, b": ", msg, b": ", src, b" -> ", dest].concat()
    } else if let Some(src) = path {
        [name, b": ", msg, b": ", src].concat()
    } else {
        [name, b": ", msg].concat()
    }
}

#[inline(never)]
fn push_error(
    s: LuvStack,
    err_code: i32,
    path_bytes: Option<&[u8]>,
    data: &req::ReqData,
    kind: i32,
) -> std::borrow::Cow<'static, str> {
    use uv::kind::{COPYFILE, LINK, RENAME, SYMLINK};
    let (name, msg) = super::constants::uv_error_name_and_desc(err_code);
    let dest = if matches!(kind, COPYFILE | LINK | RENAME | SYMLINK) {
        s.raw_geti(REGISTRY, data.single_ref());
        let dest = s.c_bytes_at(-1).to_vec();
        s.pop(1);
        Some(dest)
    } else {
        None
    };
    let formatted = format_fs_error(name.as_bytes(), msg.as_bytes(), path_bytes, dest.as_deref());
    s.push_bytes(&formatted);
    name
}

#[inline(never)]
fn push_result(s: LuvStack, req: &mut FsReq) -> i32 {
    // SAFETY: `req` is a completed `uv_fs_t` whose `kind` and `result` were written by libuv.
    unsafe {
        use uv::kind::*;
        let kind = uv::kind(req.raw());
        let result = uv::result(req.raw());
        if kind != ACCESS && result < 0 {
            return 0;
        }
        match kind {
            ACCESS => s.push_bool(result >= 0),
            OPEN | SENDFILE | WRITE => s.push_integer(result),
            STAT | FSTAT | LSTAT => stat::push_stat(s, &*uv::statbuf(req.raw())),
            STATFS => push_statfs(s, uv::statfs_fields(req.raw())),
            MKDTEMP => {
                s.push_bytes(request_path(req).unwrap_or_default());
            }
            MKSTEMP => {
                s.push_integer(result);
                s.push_bytes(request_path(req).unwrap_or_default());
                return 2;
            }
            READLINK | REALPATH => {
                let p = uv::output(req.raw());
                let bytes = if p.is_null() {
                    &[]
                } else {
                    CStr::from_ptr(p.cast()).to_bytes()
                };
                s.push_bytes(bytes);
            }
            READ => {
                let data = req.data();
                s.push_bytes(&data.read_buf_slice(result.max(0) as usize));
            }
            OPENDIR => push_directory(s, req),
            READDIR => {
                if result == 0 {
                    s.push_nil();
                } else {
                    let dir = uv::output(req.raw());
                    s.create_table(0, 0);
                    for index in 0..result as usize {
                        let entry = uv::directory_entry(dir, index);
                        let name = CStr::from_ptr(entry.name.cast()).to_bytes();
                        push_dirent(s, name, entry.kind, true);
                        s.raw_seti(-2, index as i32 + 1);
                    }
                }
            }
            CLOSE | FTRUNCATE | UTIME | FUTIME | CHMOD | FCHMOD | FSYNC | FDATASYNC | UNLINK
            | RMDIR | MKDIR | RENAME | LINK | SYMLINK | CHOWN | FCHOWN | COPYFILE | LCHOWN
            | CLOSEDIR | LUTIME => s.push_bool(true),
            _ => {
                s.push_nil();
                s.push_bytes(format!("UNKNOWN FS TYPE {kind}\n").as_bytes());
                return 2;
            }
        }
        1
    }
}

fn push_statfs(s: LuvStack, fields: [u64; 8]) {
    const FIELDS: [&CStr; 8] = [
        c"type", c"bsize", c"blocks", c"bfree", c"bavail", c"files", c"ffree", c"frsize",
    ];
    s.create_table(0, FIELDS.len() as i32);
    for (name, value) in FIELDS.into_iter().zip(fields) {
        s.set_int_field(name, value as isize);
    }
}

fn push_directory(s: LuvStack, req: &FsReq) {
    // SAFETY: `req` is a completed `uv_fs_t` with live `ReqData`.
    let raw_handle = unsafe {
        let raw = req.raw();
        if uv::kind(raw) != uv::kind::OPENDIR || uv::result(raw) < 0 {
            return;
        }
        let raw_handle = uv::output(raw);
        if raw_handle.is_null() {
            return;
        }
        raw_handle
    };
    let data = req.data();
    s.raw_geti(REGISTRY, data.single_ref());
    let count = s.to_integer(-1) as usize;
    s.pop(1);
    data.unref_payload(s);
    // C passes the size_t product to Lua after opening the directory. Lua reports
    // userdata length overflow for an out-of-range count on a successful open.
    let entries = s.inner().new_userdata(uv::DIRENT_SIZE.wrapping_mul(count));
    let entries_ref = s.ref_registry();
    // SAFETY: a successful opendir transfers the non-null native directory to this Lua userdata.
    let handle = unsafe {
        uv::directory_entries(raw_handle, entries, count);
        raw_handle
    };
    s.inner().push_boxed(
        Directory {
            handle,
            entries_ref,
            reading: false,
            close_on_read: false,
        },
        DIRECTORY,
    );
}

/// Pure Safe Rust mapping from libuv dirent type integer to `luv` entry type name.
pub(crate) fn dirent_kind_name(kind: i32) -> Option<&'static CStr> {
    match kind {
        0 => None,
        1 => Some(c"file"),
        2 => Some(c"directory"),
        3 => Some(c"link"),
        4 => Some(c"fifo"),
        5 => Some(c"socket"),
        6 => Some(c"char"),
        7 => Some(c"block"),
        _ => Some(c"unknown"),
    }
}

fn push_dirent(s: LuvStack, name: &[u8], kind: i32, table: bool) -> i32 {
    let kind_name = dirent_kind_name(kind);
    if table {
        s.create_table(0, 0);
    }
    s.push_bytes(name);
    if table {
        s.set_field(-2, c"name");
    }
    if let Some(kind_name) = kind_name {
        s.push_cstr(kind_name);
        if table {
            s.set_field(-2, c"type");
        } else {
            return 2;
        }
    }
    1
}

fn path(s: LuvStack, index: i32) -> *const u8 {
    s.check_cstr_ptr(index)
}

fn optional_integer(s: LuvStack, index: i32, default: isize) -> isize {
    if s.type_at(index) <= 0 {
        default
    } else {
        s.check_integer(index)
    }
}

fn callable(s: LuvStack, index: i32) -> bool {
    if s.get_metafield(index, c"__call") {
        let is_function = s.type_at(-1) == 6;
        s.pop(1);
        is_function
    } else {
        s.type_at(index) == 6
    }
}

fn offset_and_callback(s: LuvStack) -> (i64, i32) {
    if callable(s, 3) && s.type_at(4) <= 0 {
        (-1, 3)
    } else {
        (optional_integer(s, 3, -1) as i64, 4)
    }
}

fn checked_open_flags(s: LuvStack) -> i32 {
    if s.is_number(2) {
        return s.to_integer(2) as i32;
    }
    if !s.is_string(2) {
        s.arg_error(2, c"Expected string or integer for file open mode");
    }
    let bytes = s.c_bytes_at(2);
    if let Ok(flags) = core::str::from_utf8(bytes)
        && !(cfg!(windows) && matches!(flags, "rs" | "sr" | "rs+" | "sr+"))
        && let Some(value) = open_flags(flags)
    {
        return value;
    }
    s.raise_error([b"Unknown file open flag '", bytes, b"'"].concat())
}

fn access_mode(s: LuvStack, index: i32) -> i32 {
    if s.is_number(index) {
        return s.to_integer(index) as i32;
    }
    if !s.is_string(index) {
        s.arg_error(
            index,
            c"Expected string or integer for file access mode check",
        );
    }
    parse_access_mode(s.c_bytes_at(index))
        .unwrap_or_else(|| s.arg_error(index, c"Unknown character in access mode string"))
}

/// Pure Safe Rust parser for `uv.fs_access` mode strings (`r`/`w`/`x`, case-insensitive).
pub fn parse_access_mode(bytes: &[u8]) -> Option<i32> {
    let mut mode = 0;
    for &byte in bytes {
        mode |= match byte {
            b'r' | b'R' => 4,
            b'w' | b'W' => 2,
            b'x' | b'X' => 1,
            _ => return None,
        };
    }
    Some(mode)
}

/// Pure Safe Rust parser for `uv.fs_utime` symbolic time strings (`"now"` or `"omit"`).
pub(crate) fn parse_modification_time_str(bytes: &[u8]) -> Option<f64> {
    match bytes {
        b"now" => Some(f64::INFINITY),
        b"omit" => Some(f64::NAN),
        _ => None,
    }
}

fn modification_time(s: LuvStack, index: i32) -> f64 {
    if s.type_at(index) <= 0 {
        return f64::NAN;
    }
    if s.is_number(index) {
        return s.to_number(index);
    }
    let name = s.check_c_bytes(index);
    parse_modification_time_str(name)
        .unwrap_or_else(|| s.arg_error_bytes(index, &[b"invalid option '", name, b"'"]))
}

fn destination_flags(s: LuvStack, fields: &[(&CStr, i32)]) -> (i32, i32) {
    if callable(s, 3) && s.type_at(4) < 0 {
        return (0, 3);
    }
    let kind = s.type_at(3);
    let mut flags = 0;
    match kind {
        ..=0 => {}
        3 => flags = s.to_integer(3) as i32,
        5 => {
            for &(name, value) in fields {
                s.get_field(3, name);
                if s.to_bool(-1) {
                    flags |= value;
                }
                s.pop(1);
            }
        }
        _ => s.arg_type_error(3, "table, integer, or nil expected"),
    }
    (flags, 4)
}

/// The libuv calls under the names that they have in Lua.
mod calls {
    pub(super) use super::super::native::{
        uv_fs_access as access, uv_fs_chmod as chmod, uv_fs_chown as chown, uv_fs_close as close,
        uv_fs_copyfile as copyfile, uv_fs_fchmod as fchmod, uv_fs_fchown as fchown,
        uv_fs_fdatasync as fdatasync, uv_fs_fstat as fstat, uv_fs_fsync as fsync,
        uv_fs_ftruncate as ftruncate, uv_fs_futime as futime, uv_fs_lchown as lchown,
        uv_fs_link as link, uv_fs_lstat as lstat, uv_fs_lutime as lutime, uv_fs_mkdir as mkdir,
        uv_fs_mkdtemp as mkdtemp, uv_fs_mkstemp as mkstemp, uv_fs_open as open,
        uv_fs_opendir as opendir, uv_fs_readlink as readlink, uv_fs_realpath as realpath,
        uv_fs_rename as rename, uv_fs_rmdir as rmdir, uv_fs_sendfile as sendfile,
        uv_fs_stat as stat, uv_fs_statfs as statfs, uv_fs_symlink as symlink,
        uv_fs_unlink as unlink, uv_fs_utime as utime,
    };
}

macro_rules! operations {
    ($($operation:ident, $callback:expr $(, @root($root_prep:expr, $root_idx:literal))?, $($arg:ident = $value:expr),+;)*) => {
        $(
            fn $operation(s: LuvStack) -> i32 {
                $(let $arg = ($value)(s);)+
                let callback: i32 = ($callback)(s);
                // SAFETY: Lua supplies a live stack. Each argument is validated before rooting
                // the request, and submit keeps native storage live for the chosen operation.
                unsafe {
                    let raw = allocate(s, callback);
                    $(
                        ($root_prep)(s);
                        req::root_data(s, &raw, $root_idx);
                    )?
                    submit(s, raw, |loop_, raw, cb| calls::$operation(loop_, raw, $($arg,)+ cb))
                }
            }
        )*
    };
}

operations! {
    access, |_| 3, name = |s| path(s, 1), mode = |s| access_mode(s, 2);
    chmod, |_| 3, name = |s| path(s, 1), mode = |s: LuvStack| s.check_integer(2) as i32;
    chown, |_| 4, name = |s| path(s, 1), uid = |s: LuvStack| s.check_integer(2) as Owner,
        gid = |s: LuvStack| s.check_integer(3) as Owner;
    close, |_| 2, fd = |s: LuvStack| s.check_integer(1) as i32;
    copyfile, |s| destination_flags(s, &[(c"excl", 1), (c"ficlone", 2), (c"ficlone_force", 4)]).1,
        @root(|_| {}, 2),
        from = |s| path(s, 1), to = |s| path(s, 2),
        flags = |s| destination_flags(s, &[(c"excl", 1), (c"ficlone", 2), (c"ficlone_force", 4)]).0;
    fchmod, |_| 3, fd = |s: LuvStack| s.check_integer(1) as i32,
        mode = |s: LuvStack| s.check_integer(2) as i32;
    fchown, |_| 4, fd = |s: LuvStack| s.check_integer(1) as i32,
        uid = |s: LuvStack| s.check_integer(2) as Owner, gid = |s: LuvStack| s.check_integer(3) as Owner;
    fdatasync, |_| 2, fd = |s: LuvStack| s.check_integer(1) as i32;
    fstat, |_| 2, fd = |s: LuvStack| s.check_integer(1) as i32;
    fsync, |_| 2, fd = |s: LuvStack| s.check_integer(1) as i32;
    ftruncate, |_| 3, fd = |s: LuvStack| s.check_integer(1) as i32,
        offset = |s: LuvStack| s.check_integer(2) as i64;
    futime, |_| 4, fd = |s: LuvStack| s.check_integer(1) as i32,
        atime = |s| modification_time(s, 2), mtime = |s| modification_time(s, 3);
    lchown, |_| 4, name = |s| path(s, 1), uid = |s: LuvStack| s.check_integer(2) as Owner,
        gid = |s: LuvStack| s.check_integer(3) as Owner;
    link, |_| 3, @root(|_| {}, 2), from = |s| path(s, 1), to = |s| path(s, 2);
    lstat, |_| 2, name = |s| path(s, 1);
    lutime, |_| 4, name = |s| path(s, 1), atime = |s| modification_time(s, 2),
        mtime = |s| modification_time(s, 3);
    mkdir, |_| 3, name = |s| path(s, 1), mode = |s: LuvStack| s.check_integer(2) as i32;
    mkdtemp, |_| 2, name = |s| path(s, 1);
    mkstemp, |_| 2, name = |s| path(s, 1);
    open, |_| 4, name = |s| path(s, 1), flags = checked_open_flags,
        mode = |s: LuvStack| s.check_integer(3) as i32;
    opendir, |s| { validate_callback(s, 2); let _ = optional_integer(s, 3, 1); 2 },
        // The request is on top of the stack here. With two arguments it is number 3.
        @root(|s: LuvStack| {
            let count = if s.get_top() > 3 { optional_integer(s, 3, 1) as i32 as isize } else { 1 };
            s.push_integer(count);
        }, -1),
        name = |s| path(s, 1);
    readlink, |_| 2, name = |s| path(s, 1);
    realpath, |_| 2, name = |s| path(s, 1);
    rename, |_| 3, @root(|_| {}, 2), from = |s| path(s, 1), to = |s| path(s, 2);
    rmdir, |_| 2, name = |s| path(s, 1);
    sendfile, |_| 5, out = |s: LuvStack| s.check_integer(1) as i32,
        input = |s: LuvStack| s.check_integer(2) as i32, offset = |s: LuvStack| s.check_integer(3) as i64,
        length = |s: LuvStack| s.check_integer(4) as usize;
    stat, |_| 2, name = |s| path(s, 1);
    statfs, |_| 2, name = |s| path(s, 1);
    symlink, |s| destination_flags(s, &[(c"dir", 1), (c"junction", 2)]).1,
        @root(|_| {}, 2),
        from = |s| path(s, 1), to = |s| path(s, 2),
        flags = |s| destination_flags(s, &[(c"dir", 1), (c"junction", 2)]).0;
    unlink, |_| 2, name = |s| path(s, 1);
    utime, |_| 4, name = |s| path(s, 1), atime = |s| modification_time(s, 2),
        mtime = |s| modification_time(s, 3);
}

fn validate_callback(s: LuvStack, index: i32) {
    if s.type_at(index) > 0 {
        s.check_callable(index);
    }
}

fn read(s: LuvStack) -> i32 {
    let fd = s.check_integer(1) as i32;
    let count = s.check_integer(2);
    let (offset, callback) = offset_and_callback(s);
    validate_callback(s, callback);
    if count < 0 {
        s.raise_error("Length must be non-negative");
    }
    let mut buf = Vec::new();
    if reovim_base::allocation::fallible(|| buf.try_reserve_exact(count as usize)).is_err() {
        s.raise_error("Failure to allocate buffer");
    }
    buf.resize(count as usize, 0);
    // SAFETY: the request owns the `Vec<u8>` read buffer until it copies bytes to the Lua string.
    unsafe {
        let raw = allocate(s, callback);
        let bytes = raw.set_read_buf(buf);
        // The length argument to libuv's uv_buf_init is unsigned int on every target.
        let buffer = Buffer::new(bytes, count as u32 as usize);
        submit(s, raw, |loop_, raw, cb| {
            native::uv_fs_read(loop_, raw, fd, ptr::from_ref(&buffer).cast(), 1, offset, cb)
        })
    }
}

fn write(s: LuvStack) -> i32 {
    let fd = s.check_integer(1) as i32;
    let (offset, callback) = offset_and_callback(s);
    validate_callback(s, callback);
    let has_callback = s.type_at(callback) > 0;
    // SAFETY: stream::buffers anchors its descriptors through submission. The request
    // independently roots each source string until libuv stops reading its bytes.
    unsafe {
        let buffers = stream::buffers(s, 2, true);
        // The buffer conversion added values to the stack. An absent callback must still
        // be recognized as absent rather than interpreting one of those values at index 4.
        let raw = if has_callback {
            allocate(s, callback)
        } else {
            req::alloc(s, ReqKind::Fs, NOREF)
        };
        buffers.retain(s, &raw);
        submit(s, raw, |loop_, raw, cb| {
            native::uv_fs_write(
                loop_,
                raw,
                fd,
                buffers.as_ptr().cast(),
                buffers.count(),
                offset,
                cb,
            )
        })
    }
}

fn scandir(s: LuvStack) -> i32 {
    let path = path(s, 1);
    // SAFETY: raw is rooted by its metadata. The separate wrapper implements __gc and
    // keeps it live for as long as Lua can advance the native iterator.
    unsafe {
        let raw = allocate(s, 2);
        s.inner().push_copy_userdata(raw.native().as_ptr());
        s.get_registry_field(SCANDIR);
        s.set_metatable(-2);
        let cb = completion_hook(&raw);
        let loop_ = raw.ctx().open_loop(s).as_ptr();
        let status = native::uv_fs_scandir(loop_, raw.native().as_ptr(), path, 0, cb);
        if status < 0 {
            return finish_submission(s, raw, cb.is_some(), status);
        }
        if cb.is_some() {
            req::root_data(s, &raw, -1);
        }
        1
    }
}

fn scandir_next(s: LuvStack) -> i32 {
    let is_scandir = if s.type_at(1) == 7 && s.inner().get_metatable(1) {
        s.get_registry_field(SCANDIR);
        let eq = s.inner().raw_equal(-1, -2);
        s.pop(2);
        eq
    } else {
        false
    };
    let raw = if is_scandir {
        s.inner().read_copy_userdata::<*mut c_void>(1)
    } else {
        let raw = s.inner().check_udata(1, c"uv_req");
        (s.obj_len(1) >= native_request_size()).then_some(raw)
    };
    let Some(raw) = raw else {
        s.arg_error(1, c"Expected uv_fs_t");
    };
    let Some(raw) = NonNull::new(raw) else {
        return s.push_error(UvError::INVALID.0);
    };
    // SAFETY: `raw` was validated against the `uv_fs_scandir` or `uv_req` metatable, and the value
    // on the stack roots it.
    let req = unsafe { Req::from_raw(raw) };
    let data = ReqData::of(req);
    if !is_scandir && (native::uv_req_get_type(req) != ReqKind::Fs as i32 || data.is_none()) {
        s.arg_error(1, c"Expected uv_fs_t");
    }
    // SAFETY: a libuv filesystem request.
    if unsafe { uv::kind(req.as_ptr()) } != uv::kind::SCANDIR {
        return s.push_error(UvError::INVALID.0);
    }
    if data.is_some_and(|data| data.has_payload_ref()) {
        return 0;
    }
    // SAFETY: a scandir request that libuv has completed.
    match unsafe { uv::scandir_next(req.as_ptr()) } {
        Ok(Some(entry)) => {
            // SAFETY: the request owns the NUL-terminated name.
            let name = unsafe { CStr::from_ptr(entry.name.cast()) };
            push_dirent(s, name.to_bytes(), entry.kind, false)
        }
        Ok(None) => 0,
        Err(status) => s.push_error(status),
    }
}

fn native_request_size() -> usize {
    crate::ffi::libuv::uv_req_size(ReqKind::Fs as i32)
}

pub(super) fn scandir_gc(s: LuvStack) -> i32 {
    let wrap = s.inner().check_udata(1, SCANDIR).cast::<*mut c_void>();
    if s.obj_len(1) != size_of::<*mut c_void>() {
        s.arg_error(1, c"Expected uv_fs_t");
    }
    // SAFETY: a scandir wrapper holds the raw request alive through its registry root.
    // Clear the wrapper first so an explicit __gc call cannot release the same request twice.
    unsafe {
        let raw = wrap.replace(ptr::null_mut());
        if !raw.is_null() {
            let Some(data) = NonNull::new(raw).and_then(|raw| ReqData::of(Req::from_raw(raw)))
            else {
                uv::cleanup(raw);
                return 0;
            };
            if data.has_payload_ref() {
                // A worker owns raw until completion. Its callback will release both roots.
                s.inner()
                    .unref_registry(REGISTRY, data.callback_ref.replace(NOREF));
            } else {
                data.detach();
                uv::cleanup(raw);
                data.cleanup(s);
            }
        }
    }
    0
}

fn with_directory_mut<R>(s: LuvStack, f: impl FnOnce(&mut Directory) -> R) -> R {
    s.inner()
        .with_boxed_mut::<Directory, R>(1, DIRECTORY, f)
        .unwrap_or_else(|| s.arg_error(1, c"Expected uv_dir_t"))
}

fn submit_dir_op(
    s: LuvStack,
    handle: *mut c_void,
    root_dir: bool,
    op: unsafe extern "C-unwind" fn(*mut c_void, *mut c_void, *mut c_void, native::OnFs) -> i32,
) -> i32 {
    // SAFETY: Caller validated `uv_dir_t`, callback at index 2, and non-overlapping read state;
    // `root_dir` anchors the directory userdata for pending `readdir` completion.
    unsafe {
        let raw = allocate(s, 2);
        if root_dir {
            req::root_data(s, &raw, 1);
        }
        submit(s, raw, |loop_, raw, cb| op(loop_, raw, handle, cb))
    }
}

fn readdir(s: LuvStack) -> i32 {
    let handle = with_directory_mut(s, |dir| if dir.reading { None } else { Some(dir.handle) });
    validate_callback(s, 2);
    let Some(handle) = handle else {
        return s.push_error(UvError::BUSY.0);
    };
    with_directory_mut(s, |dir| dir.reading = true);
    submit_dir_op(s, handle, true, native::uv_fs_readdir)
}

fn closedir(s: LuvStack) -> i32 {
    let _ = s.inner().check_udata(1, DIRECTORY);
    validate_callback(s, 2);
    let handle = with_directory_mut(s, |dir| {
        if dir.reading {
            None
        } else {
            Some(take_directory(s, dir))
        }
    });
    let Some(handle) = handle else {
        return s.push_error(UvError::BUSY.0);
    };
    submit_dir_op(s, handle, false, native::uv_fs_closedir)
}

fn take_directory(s: LuvStack, dir: &mut Directory) -> *mut c_void {
    let handle = dir.handle;
    dir.handle = ptr::null_mut();
    s.inner().unref_registry(REGISTRY, dir.entries_ref);
    dir.entries_ref = NOREF;
    handle
}

fn directory_tostring(s: LuvStack) -> i32 {
    let dir = s.inner().check_udata(1, DIRECTORY);
    let formatted = format!("uv_dir_t: {dir:p}");
    s.push_bytes(formatted.as_bytes());
    1
}

fn directory_gc(s: LuvStack) -> i32 {
    let close_handle = s
        .inner()
        .with_boxed_mut::<Directory, _>(1, DIRECTORY, |dir| {
            if dir.reading {
                dir.close_on_read = true;
                None
            } else if !dir.handle.is_null() {
                Some(take_directory(s, dir))
            } else {
                None
            }
        })
        .flatten();
    if let Some(handle) = close_handle {
        // SAFETY: no pending read uses `handle`, and `take_directory` prevents double-close.
        unsafe { uv::close_directory(context(s).get().open_loop(s).as_ptr(), handle) };
    }
    let reading = s
        .inner()
        .with_boxed_ref::<Directory, _>(1, DIRECTORY, |dir| dir.reading)
        .unwrap_or(false);
    if !reading {
        drop(s.inner().take_boxed::<Directory>(1, DIRECTORY));
    }
    0
}

pub(super) fn register_dir_metatable(s: LuvStack) {
    const METAMETHODS: &[SafeMethod] =
        &[(c"__tostring", directory_tostring), (c"__gc", directory_gc)];
    const METHODS: &[SafeMethod] = &[(c"readdir", readdir), (c"closedir", closedir)];
    s.new_metatable(DIRECTORY);
    s.register_safe_functions(METAMETHODS);
    s.create_table(0, METHODS.len() as i32);
    s.register_safe_functions(METHODS);
    s.set_field(-2, c"__index");
    s.pop(1);
}

pub(super) const FUNCTIONS: &[SafeMethod] = &[
    (c"fs_close", close),
    (c"fs_open", open),
    (c"fs_read", read),
    (c"fs_unlink", unlink),
    (c"fs_write", write),
    (c"fs_mkdir", mkdir),
    (c"fs_mkdtemp", mkdtemp),
    (c"fs_mkstemp", mkstemp),
    (c"fs_rmdir", rmdir),
    (c"fs_scandir", scandir),
    (c"fs_scandir_next", scandir_next),
    (c"fs_stat", stat),
    (c"fs_fstat", fstat),
    (c"fs_lstat", lstat),
    (c"fs_rename", rename),
    (c"fs_fsync", fsync),
    (c"fs_fdatasync", fdatasync),
    (c"fs_ftruncate", ftruncate),
    (c"fs_sendfile", sendfile),
    (c"fs_access", access),
    (c"fs_chmod", chmod),
    (c"fs_fchmod", fchmod),
    (c"fs_utime", utime),
    (c"fs_futime", futime),
    (c"fs_lutime", lutime),
    (c"fs_link", link),
    (c"fs_symlink", symlink),
    (c"fs_readlink", readlink),
    (c"fs_realpath", realpath),
    (c"fs_chown", chown),
    (c"fs_fchown", fchown),
    (c"fs_lchown", lchown),
    (c"fs_copyfile", copyfile),
    (c"fs_opendir", opendir),
    (c"fs_readdir", readdir),
    (c"fs_closedir", closedir),
    (c"fs_statfs", statfs),
];

#[cfg(test)]
mod fs_safe_tests {
    use super::{
        dirent_kind_name, format_fs_error, open_flags, parse_access_mode,
        parse_modification_time_str,
    };

    #[test]
    fn parse_access_mode_and_open_flags_validate_inputs() {
        assert_eq!(parse_access_mode(b""), Some(0));
        assert_eq!(parse_access_mode(b"r"), Some(4));
        assert_eq!(parse_access_mode(b"W"), Some(2));
        assert_eq!(parse_access_mode(b"x"), Some(1));
        assert_eq!(parse_access_mode(b"rWx"), Some(7));
        assert_eq!(parse_access_mode(b"rz"), None);

        assert!(open_flags("r").is_some());
        assert!(open_flags("w+").is_some());
        assert!(open_flags("invalid_mode").is_none());
    }

    #[test]
    fn dirent_kind_name_maps_all_known_kinds() {
        assert_eq!(dirent_kind_name(0), None);
        assert_eq!(dirent_kind_name(1), Some(c"file"));
        assert_eq!(dirent_kind_name(2), Some(c"directory"));
        assert_eq!(dirent_kind_name(3), Some(c"link"));
        assert_eq!(dirent_kind_name(7), Some(c"block"));
        assert_eq!(dirent_kind_name(99), Some(c"unknown"));
    }

    #[test]
    fn parse_modification_time_str_handles_now_and_omit() {
        assert_eq!(parse_modification_time_str(b"now"), Some(f64::INFINITY));
        assert!(parse_modification_time_str(b"omit").unwrap().is_nan());
        assert_eq!(parse_modification_time_str(b"later"), None);
    }

    #[test]
    fn format_fs_error_handles_path_and_destination_variants() {
        assert_eq!(
            format_fs_error(b"ENOENT", b"no such file", None, None),
            b"ENOENT: no such file"
        );
        assert_eq!(
            format_fs_error(b"ENOENT", b"no such file", Some(b"/tmp/a"), None),
            b"ENOENT: no such file: /tmp/a"
        );
        assert_eq!(
            format_fs_error(b"EEXIST", b"file exists", Some(b"/tmp/a"), Some(b"/tmp/b")),
            b"EEXIST: file exists: /tmp/a -> /tmp/b"
        );
        assert_eq!(
            format_fs_error(b"EINVAL", b"invalid", None, Some(b"/tmp/b")),
            b"EINVAL: invalid: (null) -> /tmp/b"
        );
    }
}
