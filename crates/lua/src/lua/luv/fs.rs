//! Lua filesystem requests and directory userdata, following luv 1.52.1-0.

use super::{LuvStack, Method, NOREF, REGISTRY, RawReq, ReqKind, context, req, stat, stream};
use crate::{
    ffi::{libc_ext as mem, luajit as lua},
    filesystem::operations::Owner,
    lua::converter::State,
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
unsafe fn allocate(l: *mut State, callback: i32) -> RawReq {
    // SAFETY: the VM is live, callback is an optional argument, and the request metatable is set up.
    unsafe {
        req::alloc(
            l,
            context(l),
            ReqKind::Fs,
            req::continuation(LuvStack::from_raw(l), callback),
        )
    }
}

unsafe fn submit(
    l: *mut State,
    raw: RawReq,
    operation: impl FnOnce(*mut c_void, RawReq, uv::Callback) -> i32,
) -> i32 {
    // SAFETY: raw is rooted in this VM. The operation initializes a uv_fs_t and consumes or
    // copies the borrowed arguments before returning. Long-lived payloads are rooted in raw.
    unsafe {
        let data = req::data(raw);
        let callback = completion_hook(data);
        let status = operation((*(*data).ctx).loop_, raw, callback);
        finish_submission(l, raw, data, callback.is_some(), status)
    }
}

unsafe fn completion_hook(data: *mut req::ReqData) -> uv::Callback {
    // SAFETY: data is live metadata for a filesystem submission.
    if unsafe { (*data).callback_ref } == NOREF {
        None
    } else {
        Some(complete)
    }
}

#[inline(never)]
unsafe fn finish_submission(
    l: *mut State,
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
            lua::lua_pushnil(l);
            let error = push_error(l, raw, data, kind);
            lua::lua_pushstring(l, error.name_ptr());
            if kind != uv::kind::SCANDIR {
                release_request(l, raw, data, kind);
                req::cleanup(l, data);
            }
            return 3;
        }
        if asynchronous {
            lua::lua_rawgeti(l, REGISTRY, (*data).req_ref);
            return 1;
        }
        let count = push_result(l, raw, data, kind);
        if kind != uv::kind::SCANDIR {
            release_request(l, raw, data, kind);
            req::cleanup(l, data);
        }
        count
    }
}

#[inline(never)]
unsafe fn release_request(l: *mut State, raw: RawReq, data: *mut req::ReqData, kind: i32) {
    // SAFETY: libuv has finished with raw. A readdir request roots its directory until the
    // native entry names are released. Only then may another read or a close start.
    unsafe {
        uv::cleanup(raw);
        req::detach(raw);
        if kind == uv::kind::READDIR {
            lua::lua_rawgeti(l, REGISTRY, (*data).data_ref);
            let dir = lua::lua_touserdata(l, -1).cast::<Directory>();
            (*dir).reading = false;
            if (*dir).close_on_read {
                uv::close_directory((*(*data).ctx).loop_, take_directory(l, dir));
            }
            lua::lua_settop(l, -2);
            unref_data(l, data);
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
        let l = (*(*data).ctx).state;
        let kind = uv::kind(raw);
        if kind == uv::kind::SCANDIR {
            if (*data).callback_ref == NOREF {
                // The wrapper finalized during shutdown while libuv still owned the request.
                uv::cleanup(raw);
                req::detach(raw);
                req::cleanup(l, data);
                return;
            }
            // Keep the wrapper alive through the protected call even on error, where it is
            // absent from the arguments. Its GC owns both the native cleanup and metadata.
            lua::lua_rawgeti(l, REGISTRY, (*data).data_ref);
            unref_data(l, data);
            let args = if uv::result(raw) < 0 {
                push_error(l, raw, data, kind);
                1
            } else {
                lua::lua_pushnil(l);
                lua::lua_pushvalue(l, -2);
                2
            };
            req::fulfill(l, data, args);
            lua::lua_settop(l, -2);
            return;
        }

        let args = if kind != uv::kind::ACCESS && uv::result(raw) < 0 {
            push_error(l, raw, data, kind);
            1
        } else {
            lua::lua_pushnil(l);
            1 + push_result(l, raw, data, kind)
        };
        // The request must be invalid inside the callback. In particular a readdir
        // callback may close the directory as soon as its result has been copied.
        release_request(l, raw, data, kind);
        req::fulfill(l, data, args);
        req::cleanup(l, data);
    }
}

unsafe fn unref_data(l: *mut State, data: *mut req::ReqData) {
    // SAFETY: data has a single registry reference owned by this VM.
    unsafe {
        lua::luaL_unref(l, REGISTRY, (*data).data_ref);
        (*data).data_ref = NOREF;
    }
}

#[inline(never)]
unsafe fn push_error(l: *mut State, raw: RawReq, data: *mut req::ReqData, kind: i32) -> UvError {
    // SAFETY: the completed request owns its path and the metadata roots any destination string.
    unsafe {
        use uv::kind::{COPYFILE, LINK, RENAME, SYMLINK};
        let error = UvError(uv::result(raw) as i32);
        let name = error.name_ptr();
        let message = error.message_ptr();
        let path = uv::path(raw);
        if matches!(kind, COPYFILE | LINK | RENAME | SYMLINK) {
            lua::lua_rawgeti(l, REGISTRY, (*data).data_ref);
            let dest = lua::lua_tolstring(l, -1, ptr::null_mut());
            lua::lua_settop(l, -2);
            lua::lua_pushfstring(
                l,
                c"%s: %s: %s -> %s".as_ptr().cast(),
                name,
                message,
                path,
                dest,
            );
        } else if path.is_null() {
            lua::lua_pushfstring(l, c"%s: %s".as_ptr().cast(), name, message);
        } else {
            lua::lua_pushfstring(l, c"%s: %s: %s".as_ptr().cast(), name, message, path);
        }
        error
    }
}

#[inline(never)]
unsafe fn push_result(l: *mut State, raw: RawReq, data: *mut req::ReqData, kind: i32) -> i32 {
    // SAFETY: libuv initialized the selected result. Any output pointers remain valid until
    // request cleanup, and Lua copies the contents before that happens.
    unsafe {
        use uv::kind::*;
        let result = uv::result(raw);
        match kind {
            ACCESS => lua::lua_pushboolean(l, i32::from(result >= 0)),
            OPEN | SENDFILE | WRITE => lua::lua_pushinteger(l, result),
            STAT | FSTAT | LSTAT => stat::push_stat(LuvStack::from_raw(l), &*uv::statbuf(raw)),
            STATFS => push_statfs(LuvStack::from_raw(l), uv::statfs_fields(raw)),
            MKDTEMP => lua::lua_pushstring(l, uv::path(raw)),
            MKSTEMP => {
                lua::lua_pushinteger(l, result);
                lua::lua_pushstring(l, uv::path(raw));
                return 2;
            }
            READLINK | REALPATH => lua::lua_pushstring(l, uv::output(raw).cast()),
            READ => lua::lua_pushlstring(l, (*data).data.cast(), result as usize),
            OPENDIR => push_directory(l, raw, data),
            READDIR => {
                if result == 0 {
                    lua::lua_pushnil(l);
                } else {
                    let dir = uv::output(raw);
                    lua::lua_createtable(l, 0, 0);
                    for index in 0..result as usize {
                        let entry = uv::directory_entry(dir, index);
                        let name = CStr::from_ptr(entry.name.cast()).to_bytes();
                        push_dirent(LuvStack::from_raw(l), name, entry.kind, true);
                        lua::lua_rawseti(l, -2, index as i32 + 1);
                    }
                }
            }
            CLOSE | FTRUNCATE | UTIME | FUTIME | CHMOD | FCHMOD | FSYNC | FDATASYNC | UNLINK
            | RMDIR | MKDIR | RENAME | LINK | SYMLINK | CHOWN | FCHOWN | COPYFILE | LCHOWN
            | CLOSEDIR | LUTIME => lua::lua_pushboolean(l, 1),
            _ => {
                lua::lua_pushnil(l);
                lua::lua_pushfstring(l, c"UNKNOWN FS TYPE %d\n".as_ptr().cast(), kind);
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

unsafe fn push_directory(l: *mut State, raw: RawReq, data: *mut req::ReqData) {
    // SAFETY: a successful opendir transfers the native directory to this Lua userdata.
    // The count is the argument previously validated in opendir.
    unsafe {
        lua::lua_rawgeti(l, REGISTRY, (*data).data_ref);
        let count = lua::lua_tointeger(l, -1) as usize;
        lua::lua_settop(l, -2);
        unref_data(l, data);
        let handle = uv::output(raw);
        let dir = lua::lua_newuserdata(l, size_of::<Directory>()).cast::<Directory>();
        dir.write(Directory {
            handle,
            entries_ref: NOREF,
            reading: false,
            close_on_read: false,
        });
        lua::lua_getfield(l, REGISTRY, DIRECTORY.as_ptr().cast());
        lua::lua_setmetatable(l, -2);
        // C passes the size_t product to Lua after opening the directory. Lua reports
        // userdata length overflow for an out-of-range count on a successful open.
        let entries = lua::lua_newuserdata(l, uv::DIRENT_SIZE.wrapping_mul(count));
        (*dir).entries_ref = lua::luaL_ref(l, REGISTRY);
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

unsafe fn path(l: *mut State, index: i32) -> *const u8 {
    // SAFETY: Caller supplies a live Lua state.
    unsafe { LuvStack::from_raw(l) }.check_cstr_ptr(index)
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
            unsafe extern "C-unwind" fn $operation(l: *mut State) -> i32 {
                // SAFETY: Lua supplies a live stack. Each argument is validated before rooting
                // the request, and submit keeps native storage live for the chosen operation.
                unsafe {
                    $(let $arg = ($value)(l);)+
                    let raw = allocate(l, $callback);
                    submit(l, raw, |loop_, raw, cb| uv::$operation(loop_, raw, $($arg,)+ cb))
                }
            }
        )*
    };
}

operations! {
    access, 3, name = |l| path(l, 1), mode = |l| access_mode(LuvStack::from_raw(l), 2);
    chmod, 3, name = |l| path(l, 1), mode = |l| lua::luaL_checkinteger(l, 2) as i32;
    chown, 4, name = |l| path(l, 1), uid = |l| lua::luaL_checkinteger(l, 2) as Owner,
        gid = |l| lua::luaL_checkinteger(l, 3) as Owner;
    close, 2, fd = |l| lua::luaL_checkinteger(l, 1) as i32;
    fchmod, 3, fd = |l| lua::luaL_checkinteger(l, 1) as i32,
        mode = |l| lua::luaL_checkinteger(l, 2) as i32;
    fchown, 4, fd = |l| lua::luaL_checkinteger(l, 1) as i32,
        uid = |l| lua::luaL_checkinteger(l, 2) as Owner, gid = |l| lua::luaL_checkinteger(l, 3) as Owner;
    fdatasync, 2, fd = |l| lua::luaL_checkinteger(l, 1) as i32;
    fstat, 2, fd = |l| lua::luaL_checkinteger(l, 1) as i32;
    fsync, 2, fd = |l| lua::luaL_checkinteger(l, 1) as i32;
    ftruncate, 3, fd = |l| lua::luaL_checkinteger(l, 1) as i32,
        offset = |l| lua::luaL_checkinteger(l, 2) as i64;
    futime, 4, fd = |l| lua::luaL_checkinteger(l, 1) as i32,
        atime = |l| modification_time(LuvStack::from_raw(l), 2), mtime = |l| modification_time(LuvStack::from_raw(l), 3);
    lchown, 4, name = |l| path(l, 1), uid = |l| lua::luaL_checkinteger(l, 2) as Owner,
        gid = |l| lua::luaL_checkinteger(l, 3) as Owner;
    lstat, 2, name = |l| path(l, 1);
    lutime, 4, name = |l| path(l, 1), atime = |l| modification_time(LuvStack::from_raw(l), 2),
        mtime = |l| modification_time(LuvStack::from_raw(l), 3);
    mkdir, 3, name = |l| path(l, 1), mode = |l| lua::luaL_checkinteger(l, 2) as i32;
    mkdtemp, 2, name = |l| path(l, 1);
    mkstemp, 2, name = |l| path(l, 1);
    open, 4, name = |l| path(l, 1), flags = |l| checked_open_flags(LuvStack::from_raw(l)),
        mode = |l| lua::luaL_checkinteger(l, 3) as i32;
    readlink, 2, name = |l| path(l, 1);
    realpath, 2, name = |l| path(l, 1);
    rmdir, 2, name = |l| path(l, 1);
    sendfile, 5, out = |l| lua::luaL_checkinteger(l, 1) as i32,
        input = |l| lua::luaL_checkinteger(l, 2) as i32, offset = |l| lua::luaL_checkinteger(l, 3) as i64,
        length = |l| lua::luaL_checkinteger(l, 4) as usize;
    stat, 2, name = |l| path(l, 1);
    statfs, 2, name = |l| path(l, 1);
    unlink, 2, name = |l| path(l, 1);
    utime, 4, name = |l| path(l, 1), atime = |l| modification_time(LuvStack::from_raw(l), 2),
        mtime = |l| modification_time(LuvStack::from_raw(l), 3);
}

macro_rules! destination_operations {
    ($($operation:ident $(, $fields:expr)?;)*) => {
        $(
            unsafe extern "C-unwind" fn $operation(l: *mut State) -> i32 {
                // SAFETY: Lua validates both paths. The destination is rooted for asynchronous
                // error rendering, and the request is rooted until native cleanup.
                unsafe {
                    let from = path(l, 1);
                    let to = path(l, 2);
                    let (_flags, callback) = destination_callback!(l $(, $fields)?);
                    let raw = allocate(l, callback);
                    req::root_data(l, req::data(raw), 2);
                    submit(l, raw, |loop_, raw, cb| {
                        uv::$operation(loop_, raw, from, to, $(flags_by_fields!($fields, _flags),)? cb)
                    })
                }
            }
        )*
    };
}

macro_rules! destination_callback {
    ($l:ident) => {
        (0, 3)
    };
    ($l:ident, $fields:expr) => {
        destination_flags(LuvStack::from_raw($l), $fields)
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

unsafe extern "C-unwind" fn read(l: *mut State) -> i32 {
    // SAFETY: the request owns the read buffer until it copies bytes to the Lua string.
    unsafe {
        let fd = lua::luaL_checkinteger(l, 1) as i32;
        let count = lua::luaL_checkinteger(l, 2);
        let (offset, callback) = offset_and_callback(LuvStack::from_raw(l));
        validate_callback(LuvStack::from_raw(l), callback);
        if count < 0 {
            return lua::luaL_error(l, c"Length must be non-negative".as_ptr().cast());
        }
        let raw = allocate(l, callback);
        let bytes = mem::malloc(count as usize);
        if bytes.is_null() {
            req::cleanup(l, req::detach(raw));
            return lua::luaL_error(l, c"Failure to allocate buffer".as_ptr().cast());
        }
        (*req::data(raw)).data = bytes;
        // The length argument to libuv's uv_buf_init is unsigned int on every target.
        let buffer = Buffer::new(bytes.cast(), count as u32 as usize);
        submit(l, raw, |loop_, raw, cb| {
            uv::read(loop_, raw, fd, ptr::from_ref(&buffer).cast(), 1, offset, cb)
        })
    }
}

unsafe extern "C-unwind" fn write(l: *mut State) -> i32 {
    // SAFETY: stream::buffers anchors its descriptors through submission. The request
    // independently roots each source string until libuv stops reading its bytes.
    unsafe {
        let fd = lua::luaL_checkinteger(l, 1) as i32;
        let (offset, callback) = offset_and_callback(LuvStack::from_raw(l));
        validate_callback(LuvStack::from_raw(l), callback);
        let has_callback = lua::lua_type(l, callback) > 0;
        let buffers = stream::buffers(l, 2);
        // The buffer conversion added values to the stack. An absent callback must still
        // be recognized as absent rather than interpreting one of those values at index 4.
        let raw = if has_callback {
            allocate(l, callback)
        } else {
            req::alloc(l, context(l), ReqKind::Fs, NOREF)
        };
        buffers.retain(l, req::data(raw));
        submit(l, raw, |loop_, raw, cb| {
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

unsafe extern "C-unwind" fn scandir(l: *mut State) -> i32 {
    // SAFETY: raw is rooted by its metadata. The separate wrapper implements __gc and
    // keeps it live for as long as Lua can advance the native iterator.
    unsafe {
        let path = path(l, 1);
        let raw = allocate(l, 2);
        lua::lua_newuserdata(l, size_of::<RawReq>())
            .cast::<RawReq>()
            .write(raw);
        lua::lua_getfield(l, REGISTRY, SCANDIR.as_ptr().cast());
        lua::lua_setmetatable(l, -2);
        let data = req::data(raw);
        let cb = completion_hook(data);
        let status = uv::scandir((*(*data).ctx).loop_, raw, path, 0, cb);
        if status < 0 {
            return finish_submission(l, raw, data, cb.is_some(), status);
        }
        if cb.is_some() {
            req::root_data(l, data, -1);
        }
        1
    }
}

unsafe extern "C-unwind" fn scandir_next(l: *mut State) -> i32 {
    // SAFETY: both Lua metatables and the userdata size are checked before dereferencing.
    // libuv can interpret its result as dirents only for a scandir request.
    unsafe {
        let wrap = lua::luaL_testudata(l, 1, SCANDIR.as_ptr().cast()).cast::<RawReq>();
        let raw = if wrap.is_null() {
            let raw = lua::luaL_checkudata(l, 1, c"uv_req".as_ptr().cast());
            if lua::lua_objlen(l, 1) < native_request_size()
                || uv::req_kind(raw) != ReqKind::Fs as i32
                || req::data(raw).is_null()
            {
                return lua::luaL_argerror(l, 1, c"Expected uv_fs_t".as_ptr().cast());
            }
            raw
        } else {
            if lua::lua_objlen(l, 1) != size_of::<RawReq>() {
                return lua::luaL_argerror(l, 1, c"Expected uv_fs_t".as_ptr().cast());
            }
            wrap.read()
        };
        if raw.is_null() || uv::kind(raw) != uv::kind::SCANDIR {
            return LuvStack::from_raw(l).push_error(UvError::INVALID.0);
        }
        if (*req::data(raw)).data_ref != NOREF {
            return 0;
        }
        match uv::scandir_next(raw) {
            Ok(Some(entry)) => {
                let name = CStr::from_ptr(entry.name.cast()).to_bytes();
                push_dirent(LuvStack::from_raw(l), name, entry.kind, false)
            }
            Ok(None) => 0,
            Err(status) => LuvStack::from_raw(l).push_error(status),
        }
    }
}

fn native_request_size() -> usize {
    crate::runtime_rs::uv::luv_req::size(ReqKind::Fs as i32)
}

pub(super) unsafe extern "C-unwind" fn scandir_gc(l: *mut State) -> i32 {
    // SAFETY: a scandir wrapper holds the raw request alive through its registry root.
    // Clear the wrapper first so an explicit __gc call cannot release the same request twice.
    unsafe {
        let wrap = lua::luaL_checkudata(l, 1, SCANDIR.as_ptr().cast()).cast::<RawReq>();
        if lua::lua_objlen(l, 1) != size_of::<RawReq>() {
            return lua::luaL_argerror(l, 1, c"Expected uv_fs_t".as_ptr().cast());
        }
        let raw = wrap.replace(ptr::null_mut());
        if !raw.is_null() {
            let data = req::data(raw);
            if (*data).data_ref != NOREF {
                // A worker owns raw until completion. Its callback will release both roots.
                lua::luaL_unref(l, REGISTRY, (*data).callback_ref);
                (*data).callback_ref = NOREF;
            } else {
                req::detach(raw);
                uv::cleanup(raw);
                req::cleanup(l, data);
            }
        }
        0
    }
}

unsafe fn directory(l: *mut State) -> *mut Directory {
    // SAFETY: the metatable and exact storage size identify our directory userdata.
    unsafe {
        let dir = lua::luaL_checkudata(l, 1, DIRECTORY.as_ptr().cast()).cast::<Directory>();
        if lua::lua_objlen(l, 1) != size_of::<Directory>() {
            lua::luaL_argerror(l, 1, c"Expected uv_dir_t".as_ptr().cast());
        }
        dir
    }
}

unsafe extern "C-unwind" fn opendir(l: *mut State) -> i32 {
    // SAFETY: validate the Lua arguments and root the count as payload. On success libuv
    // transfers ownership of the directory to the Lua userdata produced in push_directory.
    unsafe {
        let name = path(l, 1);
        validate_callback(LuvStack::from_raw(l), 2);
        let count = optional_integer(LuvStack::from_raw(l), 3, 1) as i32 as isize;
        let raw = allocate(l, 2);
        lua::lua_pushinteger(l, count);
        req::root_data(l, req::data(raw), -1);
        submit(l, raw, |loop_, raw, cb| uv::opendir(loop_, raw, name, cb))
    }
}

unsafe extern "C-unwind" fn readdir(l: *mut State) -> i32 {
    // SAFETY: the request roots the open directory through native cleanup. Another read or
    // close cannot race with libuv's use of the dirent storage.
    unsafe {
        let dir = directory(l);
        validate_callback(LuvStack::from_raw(l), 2);
        if (*dir).reading {
            return LuvStack::from_raw(l).push_error(UvError::BUSY.0);
        }
        let raw = allocate(l, 2);
        req::root_data(l, req::data(raw), 1);
        (*dir).reading = true;
        submit(l, raw, |loop_, raw, cb| {
            uv::readdir(loop_, raw, (*dir).handle, cb)
        })
    }
}

unsafe extern "C-unwind" fn closedir(l: *mut State) -> i32 {
    // SAFETY: the initialized directory owns the open native handle. libuv takes ownership
    // after submission and no pending readdir can still use its entry storage.
    unsafe {
        let dir = directory(l);
        validate_callback(LuvStack::from_raw(l), 2);
        if (*dir).reading {
            return LuvStack::from_raw(l).push_error(UvError::BUSY.0);
        }
        let raw = allocate(l, 2);
        let handle = take_directory(l, dir);
        submit(l, raw, |loop_, raw, cb| {
            uv::closedir(loop_, raw, handle, cb)
        })
    }
}

unsafe fn take_directory(l: *mut State, dir: *mut Directory) -> *mut c_void {
    // SAFETY: caller owns dir and no native read can still access its entry array.
    unsafe {
        let handle = (*dir).handle;
        (*dir).handle = ptr::null_mut();
        lua::luaL_unref(l, REGISTRY, (*dir).entries_ref);
        (*dir).entries_ref = NOREF;
        handle
    }
}

unsafe extern "C-unwind" fn directory_tostring(l: *mut State) -> i32 {
    // SAFETY: Lua validates the directory and renders its stable userdata address.
    unsafe {
        let dir = directory(l);
        lua::lua_pushfstring(l, c"uv_dir_t: %p".as_ptr().cast(), dir.cast::<c_void>());
        1
    }
}

unsafe extern "C-unwind" fn directory_gc(l: *mut State) -> i32 {
    // SAFETY: a pending read retains the directory. A previously closed directory no
    // longer owns native state, and explicit repeated calls to __gc do nothing.
    unsafe {
        let dir = directory(l);
        if (*dir).reading {
            (*dir).close_on_read = true;
        } else if !(*dir).handle.is_null() {
            uv::close_directory((*context(l)).loop_, take_directory(l, dir));
        }
        0
    }
}

pub(super) unsafe fn register_dir_metatable(l: *mut State) {
    const METAMETHODS: &[Method] = &[(c"__tostring", directory_tostring), (c"__gc", directory_gc)];
    const METHODS: &[Method] = &[(c"readdir", readdir), (c"closedir", closedir)];
    // SAFETY: registration adds fresh Lua closures to a metatable and restores the stack.
    unsafe {
        LuvStack::from_raw(l).new_metatable(DIRECTORY);
        super::register_functions(l, METAMETHODS);
        lua::lua_createtable(l, 0, METHODS.len() as i32);
        super::register_functions(l, METHODS);
        lua::lua_setfield(l, -2, c"__index".as_ptr().cast());
        lua::lua_settop(l, -2);
    }
}

pub(super) const FUNCTIONS: &[Method] = &[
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
