//! Lua filesystem requests and directory userdata, following luv 1.52.1-0.

use super::{LuvStack, NOREF, REGISTRY, RawReq, ReqKind, SafeMethod, context, req, stat, stream};
use crate::{
    ffi::luajit as lua,
    filesystem::operations::Owner,
    runtime_rs::uv::{error::UvError, fs::open_flags, luv_fs as uv, luv_stream::Buffer},
};
use core::{
    ffi::{CStr, c_void},
    ptr,
};

const DIRECTORY: &CStr = c"uv_dir";
const SCANDIR: &CStr = c"uv_fs_scandir";

#[repr(C)]
struct Directory {
    handle: *mut c_void,
    entries_ref: i32,
    reading: bool,
    close_on_read: bool,
}

#[inline(never)]
unsafe fn allocate(s: LuvStack, callback: i32) -> RawReq {
    // SAFETY: the VM is live, callback is an optional argument, and the request metatable is set up.
    unsafe {
        req::alloc(
            s,
            context(s.raw()),
            ReqKind::Fs,
            req::continuation(s, callback),
        )
    }
}

unsafe fn submit(
    s: LuvStack,
    raw: RawReq,
    operation: impl FnOnce(*mut c_void, RawReq, uv::Callback) -> i32,
) -> i32 {
    // SAFETY: raw is rooted in this VM. The operation initializes a uv_fs_t and consumes or
    // copies the borrowed arguments before returning. Long-lived payloads are rooted in raw.
    unsafe {
        let data = req::data(raw);
        let callback = completion_hook(&*data);
        let status = operation((*(*data).ctx).loop_, raw, callback);
        finish_submission(s, raw, data, callback.is_some(), status)
    }
}

fn completion_hook(data: &req::ReqData) -> uv::Callback {
    if data.callback_ref == NOREF {
        None
    } else {
        Some(complete)
    }
}

#[inline(never)]
unsafe fn finish_submission(
    s: LuvStack,
    raw: RawReq,
    data: *mut req::ReqData,
    asynchronous: bool,
    status: i32,
) -> i32 {
    // SAFETY: the native submission initialized raw and its metadata remains rooted. For an
    // accepted asynchronous request the callback owns cleanup; otherwise it belongs here.
    unsafe {
        let kind = uv::kind(raw);
        if kind != uv::kind::ACCESS && status < 0 {
            s.push_nil();
            let error = push_error(s, raw, &*data, kind);
            s.push_cstr(CStr::from_ptr(error.name_ptr().cast()));
            if kind != uv::kind::SCANDIR {
                release_request(s, raw, &mut *data, kind);
                req::cleanup(s, data);
            }
            return 3;
        }
        if asynchronous {
            s.raw_geti(REGISTRY, (*data).req_ref);
            return 1;
        }
        let count = push_result(s, raw, &mut *data, kind);
        if kind != uv::kind::SCANDIR {
            release_request(s, raw, &mut *data, kind);
            req::cleanup(s, data);
        }
        count
    }
}

#[inline(never)]
unsafe fn release_request(s: LuvStack, raw: RawReq, data: &mut req::ReqData, kind: i32) {
    // SAFETY: libuv has finished with raw. A readdir request roots its directory until the
    // native entry names are released. Only then may another read or a close start.
    unsafe {
        uv::cleanup(raw);
        req::detach(raw);
        if kind == uv::kind::READDIR {
            s.raw_geti(REGISTRY, data.single_ref());
            let dir = &mut *s.inner().to_userdata(-1).cast::<Directory>();
            dir.reading = false;
            if dir.close_on_read {
                uv::close_directory((*data.ctx).loop_, take_directory(s, dir));
            }
            s.pop(1);
            data.unref_payload(s);
        }
    }
}

unsafe extern "C-unwind" fn complete(raw: RawReq) {
    // SAFETY: libuv provides the initialized request on its owning loop. Detached scandir
    // metadata can be observed when a finalizer precedes loop shutdown.
    unsafe {
        let data = req::data(raw);
        if data.is_null() {
            return;
        }
        let s = LuvStack::from_raw((*(*data).ctx).state);
        let kind = uv::kind(raw);
        if kind == uv::kind::SCANDIR {
            if (*data).callback_ref == NOREF {
                // The wrapper finalized during shutdown while libuv still owned the request.
                uv::cleanup(raw);
                req::detach(raw);
                req::cleanup(s, data);
                return;
            }
            // Keep the wrapper alive through the protected call even on error, where it is
            // absent from the arguments. Its GC owns both the native cleanup and metadata.
            s.raw_geti(REGISTRY, (*data).single_ref());
            (*data).unref_payload(s);
            let args = if uv::result(raw) < 0 {
                push_error(s, raw, &*data, kind);
                1
            } else {
                s.push_nil();
                s.push_value(-2);
                2
            };
            req::fulfill(s, &*data, args);
            s.pop(1);
            return;
        }

        let args = if kind != uv::kind::ACCESS && uv::result(raw) < 0 {
            push_error(s, raw, &*data, kind);
            1
        } else {
            s.push_nil();
            1 + push_result(s, raw, &mut *data, kind)
        };
        // The request must be invalid inside the callback. In particular a readdir
        // callback may close the directory as soon as its result has been copied.
        release_request(s, raw, &mut *data, kind);
        req::fulfill(s, &*data, args);
        req::cleanup(s, data);
    }
}

#[inline(never)]
unsafe fn push_error(s: LuvStack, raw: RawReq, data: &req::ReqData, kind: i32) -> UvError {
    // SAFETY: the completed request owns its path and the metadata roots any destination string.
    unsafe {
        use uv::kind::{COPYFILE, LINK, RENAME, SYMLINK};
        let error = UvError(uv::result(raw) as i32);
        let name = CStr::from_ptr(error.name_ptr().cast()).to_string_lossy();
        let message = CStr::from_ptr(error.message_ptr().cast()).to_string_lossy();
        let path = uv::path(raw);
        let path_str = if path.is_null() {
            None
        } else {
            Some(CStr::from_ptr(path.cast()).to_string_lossy())
        };
        let formatted = if matches!(kind, COPYFILE | LINK | RENAME | SYMLINK) {
            s.raw_geti(REGISTRY, data.single_ref());
            let dest = String::from_utf8_lossy(s.bytes_at(-1)).into_owned();
            s.pop(1);
            let src = path_str.as_deref().unwrap_or("");
            format!("{name}: {message}: {src} -> {dest}")
        } else if let Some(src) = path_str {
            format!("{name}: {message}: {src}")
        } else {
            format!("{name}: {message}")
        };
        s.push_bytes(formatted.as_bytes());
        error
    }
}

#[inline(never)]
unsafe fn push_result(s: LuvStack, raw: RawReq, data: &mut req::ReqData, kind: i32) -> i32 {
    // SAFETY: libuv initialized the selected result. Any output pointers remain valid until
    // request cleanup, and Lua copies the contents before that happens.
    unsafe {
        use uv::kind::*;
        let result = uv::result(raw);
        match kind {
            ACCESS => s.push_bool(result >= 0),
            OPEN | SENDFILE | WRITE => s.push_integer(result),
            STAT | FSTAT | LSTAT => stat::push_stat(s, &*uv::statbuf(raw)),
            STATFS => push_statfs(s, uv::statfs_fields(raw)),
            MKDTEMP => {
                let p = uv::path(raw);
                let bytes = if p.is_null() {
                    &[]
                } else {
                    CStr::from_ptr(p.cast()).to_bytes()
                };
                s.push_bytes(bytes);
            }
            MKSTEMP => {
                s.push_integer(result);
                let p = uv::path(raw);
                let bytes = if p.is_null() {
                    &[]
                } else {
                    CStr::from_ptr(p.cast()).to_bytes()
                };
                s.push_bytes(bytes);
                return 2;
            }
            READLINK | REALPATH => {
                let p = uv::output(raw);
                let bytes = if p.is_null() {
                    &[]
                } else {
                    CStr::from_ptr(p.cast()).to_bytes()
                };
                s.push_bytes(bytes);
            }
            READ => s.push_bytes(data.read_buf_slice(result.max(0) as usize)),
            OPENDIR => push_directory(s, raw, data),
            READDIR => {
                if result == 0 {
                    s.push_nil();
                } else {
                    let dir = uv::output(raw);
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

unsafe fn push_directory(s: LuvStack, raw: RawReq, data: &mut req::ReqData) {
    s.raw_geti(REGISTRY, data.single_ref());
    let count = s.to_integer(-1) as usize;
    s.pop(1);
    data.unref_payload(s);
    let dir = s
        .inner()
        .new_userdata(size_of::<Directory>())
        .cast::<Directory>();
    s.get_registry_field(DIRECTORY);
    s.set_metatable(-2);
    // C passes the size_t product to Lua after opening the directory. Lua reports
    // userdata length overflow for an out-of-range count on a successful open.
    let entries = s.inner().new_userdata(uv::DIRENT_SIZE.wrapping_mul(count));
    let entries_ref = s.ref_registry();
    // SAFETY: a successful opendir transfers the native directory to this Lua userdata.
    // The count is the argument previously validated in opendir.
    unsafe {
        let handle = uv::output(raw);
        dir.write(Directory {
            handle,
            entries_ref,
            reading: false,
            close_on_read: false,
        });
        uv::directory_entries(handle, entries, count);
    }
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
    let ty = s.type_at(2);
    if ty == 3 {
        return s.to_integer(2) as i32;
    }
    if ty != 4 {
        s.arg_error(2, c"Expected string or integer for file open mode");
    }
    let bytes = s.bytes_at(2);
    if let Ok(flags) = core::str::from_utf8(bytes) {
        if !(cfg!(windows) && matches!(flags, "rs" | "sr" | "rs+" | "sr+"))
            && let Some(value) = open_flags(flags)
        {
            return value;
        }
        if let Ok(num) = flags.trim().parse::<i32>() {
            return num;
        }
    }
    let display = String::from_utf8_lossy(bytes);
    s.raise_error(&format!("Unknown file open flag '{display}'"))
}

fn access_mode(s: LuvStack, index: i32) -> i32 {
    let ty = s.type_at(index);
    if ty == 3 {
        return s.to_integer(index) as i32;
    }
    if ty != 4 {
        s.arg_error(
            index,
            c"Expected string or integer for file access mode check",
        );
    }
    let bytes = s.bytes_at(index);
    if let Some(mode) = parse_access_mode(bytes) {
        return mode;
    }
    if let Ok(text) = core::str::from_utf8(bytes)
        && let Ok(num) = text.trim().parse::<i32>()
    {
        return num;
    }
    s.arg_error(index, c"Unknown character in access mode string")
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
    let ty = s.type_at(index);
    if ty <= 0 {
        return f64::NAN;
    }
    if ty == 3 {
        return s.to_number(index);
    }
    if ty == 4 {
        let bytes = s.bytes_at(index);
        if let Some(val) = parse_modification_time_str(bytes) {
            return val;
        }
        if let Ok(text) = core::str::from_utf8(bytes)
            && let Ok(num) = text.trim().parse::<f64>()
        {
            return num;
        }
    }
    s.arg_error(index, c"invalid option (expected 'now', 'omit', or number)")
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
        _ => s.arg_error(3, c"table, integer, or nil expected"),
    }
    (flags, 4)
}

macro_rules! operations {
    ($($operation:ident, $callback:literal, $($arg:ident = $value:expr),+;)*) => {
        $(
            fn $operation(s: LuvStack) -> i32 {
                $(let $arg = ($value)(s);)+
                // SAFETY: Lua supplies a live stack. Each argument is validated before rooting
                // the request, and submit keeps native storage live for the chosen operation.
                unsafe {
                    let raw = allocate(s, $callback);
                    submit(s, raw, |loop_, raw, cb| uv::$operation(loop_, raw, $($arg,)+ cb))
                }
            }
        )*
    };
}

operations! {
    access, 3, name = |s| path(s, 1), mode = |s| access_mode(s, 2);
    chmod, 3, name = |s| path(s, 1), mode = |s: LuvStack| s.check_integer(2) as i32;
    chown, 4, name = |s| path(s, 1), uid = |s: LuvStack| s.check_integer(2) as Owner,
        gid = |s: LuvStack| s.check_integer(3) as Owner;
    close, 2, fd = |s: LuvStack| s.check_integer(1) as i32;
    fchmod, 3, fd = |s: LuvStack| s.check_integer(1) as i32,
        mode = |s: LuvStack| s.check_integer(2) as i32;
    fchown, 4, fd = |s: LuvStack| s.check_integer(1) as i32,
        uid = |s: LuvStack| s.check_integer(2) as Owner, gid = |s: LuvStack| s.check_integer(3) as Owner;
    fdatasync, 2, fd = |s: LuvStack| s.check_integer(1) as i32;
    fstat, 2, fd = |s: LuvStack| s.check_integer(1) as i32;
    fsync, 2, fd = |s: LuvStack| s.check_integer(1) as i32;
    ftruncate, 3, fd = |s: LuvStack| s.check_integer(1) as i32,
        offset = |s: LuvStack| s.check_integer(2) as i64;
    futime, 4, fd = |s: LuvStack| s.check_integer(1) as i32,
        atime = |s| modification_time(s, 2), mtime = |s| modification_time(s, 3);
    lchown, 4, name = |s| path(s, 1), uid = |s: LuvStack| s.check_integer(2) as Owner,
        gid = |s: LuvStack| s.check_integer(3) as Owner;
    lstat, 2, name = |s| path(s, 1);
    lutime, 4, name = |s| path(s, 1), atime = |s| modification_time(s, 2),
        mtime = |s| modification_time(s, 3);
    mkdir, 3, name = |s| path(s, 1), mode = |s: LuvStack| s.check_integer(2) as i32;
    mkdtemp, 2, name = |s| path(s, 1);
    mkstemp, 2, name = |s| path(s, 1);
    open, 4, name = |s| path(s, 1), flags = checked_open_flags,
        mode = |s: LuvStack| s.check_integer(3) as i32;
    readlink, 2, name = |s| path(s, 1);
    realpath, 2, name = |s| path(s, 1);
    rmdir, 2, name = |s| path(s, 1);
    sendfile, 5, out = |s: LuvStack| s.check_integer(1) as i32,
        input = |s: LuvStack| s.check_integer(2) as i32, offset = |s: LuvStack| s.check_integer(3) as i64,
        length = |s: LuvStack| s.check_integer(4) as usize;
    stat, 2, name = |s| path(s, 1);
    statfs, 2, name = |s| path(s, 1);
    unlink, 2, name = |s| path(s, 1);
    utime, 4, name = |s| path(s, 1), atime = |s| modification_time(s, 2),
        mtime = |s| modification_time(s, 3);
}

macro_rules! destination_operations {
    ($($operation:ident $(, $fields:expr)?;)*) => {
        $(
            fn $operation(s: LuvStack) -> i32 {
                let from = path(s, 1);
                let to = path(s, 2);
                let (_flags, callback) = destination_callback!(s $(, $fields)?);
                // SAFETY: Lua validates both paths. The destination is rooted for asynchronous
                // error rendering, and the request is rooted until native cleanup.
                unsafe {
                    let raw = allocate(s, callback);
                    req::root_data(s, &mut *req::data(raw), 2);
                    submit(s, raw, |loop_, raw, cb| {
                        uv::$operation(loop_, raw, from, to, $(flags_by_fields!($fields, _flags),)? cb)
                    })
                }
            }
        )*
    };
}

macro_rules! destination_callback {
    ($s:ident) => {
        (0, 3)
    };
    ($s:ident, $fields:expr) => {
        destination_flags($s, $fields)
    };
}

// Make the optional native argument follow the same macro repetition as the flag fields.
macro_rules! flags_by_fields {
    ($fields:expr, $flags:ident) => {
        $flags
    };
}

destination_operations! {
    rename;
    link;
    symlink, &[(c"dir", 1), (c"junction", 2)];
    copyfile, &[(c"excl", 1), (c"ficlone", 2), (c"ficlone_force", 4)];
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
    if buf.try_reserve_exact(count as usize).is_err() {
        s.raise_error("Failure to allocate buffer");
    }
    buf.resize(count as usize, 0);
    // SAFETY: the request owns the `Vec<u8>` read buffer until it copies bytes to the Lua string.
    unsafe {
        let raw = allocate(s, callback);
        let bytes = (*req::data(raw)).set_read_buf(buf);
        // The length argument to libuv's uv_buf_init is unsigned int on every target.
        let buffer = Buffer::new(bytes, count as u32 as usize);
        submit(s, raw, |loop_, raw, cb| {
            uv::read(loop_, raw, fd, ptr::from_ref(&buffer).cast(), 1, offset, cb)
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
        let buffers = stream::buffers(s, 2);
        // The buffer conversion added values to the stack. An absent callback must still
        // be recognized as absent rather than interpreting one of those values at index 4.
        let raw = if has_callback {
            allocate(s, callback)
        } else {
            req::alloc(s, context(s.raw()), ReqKind::Fs, NOREF)
        };
        buffers.retain(s, &mut *req::data(raw));
        submit(s, raw, |loop_, raw, cb| {
            uv::write(
                loop_,
                raw,
                fd,
                buffers.descriptors.cast(),
                buffers.count,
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
        s.inner()
            .new_userdata(size_of::<RawReq>())
            .cast::<RawReq>()
            .write(raw);
        s.get_registry_field(SCANDIR);
        s.set_metatable(-2);
        let data = req::data(raw);
        let cb = completion_hook(&*data);
        let status = uv::scandir((*(*data).ctx).loop_, raw, path, 0, cb);
        if status < 0 {
            return finish_submission(s, raw, data, cb.is_some(), status);
        }
        if cb.is_some() {
            req::root_data(s, &mut *data, -1);
        }
        1
    }
}

fn scandir_next(s: LuvStack) -> i32 {
    let l = s.raw();
    // SAFETY: both Lua metatables and the userdata size are checked before dereferencing.
    // libuv can interpret its result as dirents only for a scandir request.
    unsafe {
        let wrap = lua::luaL_testudata(l, 1, SCANDIR.as_ptr().cast()).cast::<RawReq>();
        let raw = if wrap.is_null() {
            let raw = s.inner().check_udata(1, c"uv_req");
            if s.obj_len(1) < native_request_size()
                || uv::req_kind(raw) != ReqKind::Fs as i32
                || req::data(raw).is_null()
            {
                s.arg_error(1, c"Expected uv_fs_t");
            }
            raw
        } else {
            if s.obj_len(1) != size_of::<RawReq>() {
                s.arg_error(1, c"Expected uv_fs_t");
            }
            wrap.read()
        };
        if raw.is_null() || uv::kind(raw) != uv::kind::SCANDIR {
            return s.push_error(UvError::INVALID.0);
        }
        if (*req::data(raw)).has_payload_ref() {
            return 0;
        }
        match uv::scandir_next(raw) {
            Ok(Some(entry)) => {
                let name = CStr::from_ptr(entry.name.cast()).to_bytes();
                push_dirent(s, name, entry.kind, false)
            }
            Ok(None) => 0,
            Err(status) => s.push_error(status),
        }
    }
}

fn native_request_size() -> usize {
    crate::runtime_rs::uv::luv_req::size(ReqKind::Fs as i32)
}

pub(super) fn scandir_gc(s: LuvStack) -> i32 {
    let wrap = s.inner().check_udata(1, SCANDIR).cast::<RawReq>();
    if s.obj_len(1) != size_of::<RawReq>() {
        s.arg_error(1, c"Expected uv_fs_t");
    }
    // SAFETY: a scandir wrapper holds the raw request alive through its registry root.
    // Clear the wrapper first so an explicit __gc call cannot release the same request twice.
    unsafe {
        let raw = wrap.replace(ptr::null_mut());
        if !raw.is_null() {
            let data = req::data(raw);
            if (*data).has_payload_ref() {
                // A worker owns raw until completion. Its callback will release both roots.
                s.inner().unref_registry(REGISTRY, (*data).callback_ref);
                (*data).callback_ref = NOREF;
            } else {
                req::detach(raw);
                uv::cleanup(raw);
                req::cleanup(s, data);
            }
        }
    }
    0
}

fn directory(s: LuvStack) -> *mut Directory {
    let dir = s.inner().check_udata(1, DIRECTORY).cast::<Directory>();
    if s.obj_len(1) != size_of::<Directory>() {
        s.arg_error(1, c"Expected uv_dir_t");
    }
    dir
}

fn opendir(s: LuvStack) -> i32 {
    let name = path(s, 1);
    validate_callback(s, 2);
    let count = optional_integer(s, 3, 1) as i32 as isize;
    // SAFETY: validate the Lua arguments and root the count as payload. On success libuv
    // transfers ownership of the directory to the Lua userdata produced in push_directory.
    unsafe {
        let raw = allocate(s, 2);
        s.push_integer(count);
        req::root_data(s, &mut *req::data(raw), -1);
        submit(s, raw, |loop_, raw, cb| uv::opendir(loop_, raw, name, cb))
    }
}

fn readdir(s: LuvStack) -> i32 {
    let dir = directory(s);
    validate_callback(s, 2);
    // SAFETY: the request roots the open directory through native cleanup. Another read or
    // close cannot race with libuv's use of the dirent storage.
    unsafe {
        if (*dir).reading {
            return s.push_error(UvError::BUSY.0);
        }
        let raw = allocate(s, 2);
        req::root_data(s, &mut *req::data(raw), 1);
        (*dir).reading = true;
        submit(s, raw, |loop_, raw, cb| {
            uv::readdir(loop_, raw, (*dir).handle, cb)
        })
    }
}

fn closedir(s: LuvStack) -> i32 {
    let dir = directory(s);
    validate_callback(s, 2);
    // SAFETY: the initialized directory owns the open native handle. libuv takes ownership
    // after submission and no pending readdir can still use its entry storage.
    unsafe {
        if (*dir).reading {
            return s.push_error(UvError::BUSY.0);
        }
        let raw = allocate(s, 2);
        let handle = take_directory(s, &mut *dir);
        submit(s, raw, |loop_, raw, cb| {
            uv::closedir(loop_, raw, handle, cb)
        })
    }
}

fn take_directory(s: LuvStack, dir: &mut Directory) -> *mut c_void {
    let handle = dir.handle;
    dir.handle = ptr::null_mut();
    s.inner().unref_registry(REGISTRY, dir.entries_ref);
    dir.entries_ref = NOREF;
    handle
}

fn directory_tostring(s: LuvStack) -> i32 {
    let dir = directory(s);
    let formatted = format!("uv_dir_t: {dir:p}");
    s.push_bytes(formatted.as_bytes());
    1
}

fn directory_gc(s: LuvStack) -> i32 {
    let dir = directory(s);
    // SAFETY: a pending read retains the directory. A previously closed directory no
    // longer owns native state, and explicit repeated calls to __gc do nothing.
    unsafe {
        if (*dir).reading {
            (*dir).close_on_read = true;
        } else if !(*dir).handle.is_null() {
            uv::close_directory((*context(s.raw())).loop_, take_directory(s, &mut *dir));
        }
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
    use super::{dirent_kind_name, open_flags, parse_access_mode, parse_modification_time_str};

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
}
