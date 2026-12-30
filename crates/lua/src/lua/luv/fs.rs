//! Lua filesystem requests and directory userdata, following luv 1.52.1-0.

use super::native::{self, Done, Text};
use super::req::{ReqData, ReqPayload, Slot};
use super::request::{Dirent, FsResult, Hook, OpenDirectory, Ready, Submitted};
use super::{LuvStack, NOREF, REGISTRY, ReqKind, SafeMethod, context, req, stat, stream};
use crate::{
    filesystem::operations::Owner,
    runtime_rs::uv::{error::UvError, fs::open_flags, luv_fs::kind},
};
use core::ffi::CStr;
use std::rc::Rc;

const DIRECTORY: &CStr = c"uv_dir";
const SCANDIR: &CStr = c"uv_fs_scandir";

/// The directory of a `uv_dir_t`.
enum Directory {
    Open(OpenDirectory),
    /// A readdir has it. `close` when the userdata is collected meanwhile.
    Reading {
        close: bool,
    },
    Closed,
}

/// The request of an operation. Lua sees the one that has a callback; its userdata is then on the
/// top of the stack.
#[inline(never)]
fn allocate(s: LuvStack, callback: i32) -> Rc<ReqData> {
    match req::continuation(s, callback) {
        NOREF => ReqData::new(context(s), ReqKind::Fs, NOREF, NOREF),
        callback => req::alloc(s, ReqKind::Fs, callback),
    }
}

fn hook_of(data: &ReqData) -> Option<native::OnFs> {
    (data.callback_ref.get() != NOREF).then_some(complete)
}

fn submit(
    s: LuvStack,
    callback: i32,
    payload: ReqPayload,
    operation: impl for<'r> FnOnce(native::Loop, Ready<'r>, Hook<'r, native::OnFs>) -> Submitted<'r>,
) -> i32 {
    let data = allocate(s, callback);
    data.set_payload(payload);
    let loop_ = data.ctx().open_loop(s);
    let status = (data.request).run(hook_of(&data), |r, hook| operation(loop_, r, hook));
    finish_submission(s, &data, status)
}

/// Push the result of the call that gave `data` to libuv, or the request when a callback comes.
#[inline(never)]
fn finish_submission(s: LuvStack, data: &Rc<ReqData>, status: i32) -> i32 {
    let refused = status < 0;
    let Some(result) = FsResult::open(&data.request) else {
        s.raw_geti(REGISTRY, data.req_ref);
        return 1;
    };
    if refused && result.kind() != kind::ACCESS {
        s.push_nil();
        let name = push_error(s, data, &result);
        s.push_bytes(name.as_bytes());
        release_request(s, None, data, result);
        data.cleanup(s);
        return 3;
    }
    if hook_of(data).is_some() {
        s.raw_geti(REGISTRY, data.req_ref);
        return 1;
    }
    if result.kind() == kind::OPENDIR {
        let count = data.entry_count();
        return push_directory(s, result, count);
    }
    let count = push_result(s, &result);
    release_request(s, None, data, result);
    data.cleanup(s);
    count
}

/// Free what libuv has for `result` and detach the request. A directory that it read can be read
/// or closed again from here on.
#[inline(never)]
fn release_request(
    s: LuvStack,
    ctx: Option<super::LuvCtx<'static>>,
    data: &ReqData,
    result: FsResult<'_>,
) {
    let is_readdir = result.kind() == kind::READDIR;
    let dir = result.cleanup();
    data.detach();
    if !is_readdir {
        return;
    }
    s.raw_geti(REGISTRY, data.single_ref());
    let dir = dir.map_or(Directory::Closed, Directory::Open);
    let closing = s
        .inner()
        .with_boxed_mut::<Directory, _>(-1, DIRECTORY, |place| {
            if matches!(place, Directory::Reading { close: true }) {
                *place = Directory::Closed;
                Some(dir)
            } else {
                *place = dir;
                None
            }
        })
        .flatten();
    if let Some(Directory::Open(dir)) = closing {
        dir.close(ctx.unwrap_or_else(|| data.ctx()).open_loop(s));
        drop(s.inner().take_boxed::<Directory>(-1, DIRECTORY));
    }
    s.pop(1);
    data.unref_payload(s);
}

extern "C-unwind" fn complete(done: Done<'_>) {
    let Some(data) = ReqData::finished(&done) else {
        return;
    };
    let Some(result) = FsResult::open(&data.request) else {
        return;
    };
    let ctx = data.ctx();
    let s = ctx.state;
    let failed = result.result() < 0;
    if result.kind() == kind::SCANDIR {
        if data.callback_ref.get() == NOREF {
            // The wrapper finalized during shutdown while libuv still owned the request.
            result.cleanup();
            data.detach();
            data.cleanup(s);
            return;
        }
        // Keep the wrapper alive through the protected call even on error, where it is
        // absent from the arguments. Its GC owns both the native cleanup and metadata.
        s.raw_geti(REGISTRY, data.single_ref());
        data.unref_payload(s);
        let args = if failed {
            push_error(s, &data, &result);
            1
        } else {
            s.push_nil();
            s.push_value(-2);
            2
        };
        // The callback reads the entries.
        drop(result);
        data.fulfill_with(ctx, args);
        s.pop(1);
        return;
    }

    // The request must be invalid inside the callback. In particular a readdir
    // callback may close the directory as soon as its result has been copied.
    let args = if failed && result.kind() != kind::ACCESS {
        push_error(s, &data, &result);
        release_request(s, Some(ctx), &data, result);
        1
    } else {
        s.push_nil();
        if result.kind() == kind::OPENDIR {
            let count = data.entry_count();
            data.detach();
            1 + push_directory(s, result, count)
        } else {
            let count = push_result(s, &result);
            release_request(s, Some(ctx), &data, result);
            1 + count
        }
    };
    data.fulfill_with(ctx, args);
    data.cleanup(s);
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

/// Push the message of a failed request and return the name of the error.
#[inline(never)]
fn push_error(
    s: LuvStack,
    data: &ReqData,
    result: &FsResult<'_>,
) -> std::borrow::Cow<'static, str> {
    use kind::{
        CLOSE, CLOSEDIR, FCHMOD, FCHOWN, FDATASYNC, FSTAT, FSYNC, FTRUNCATE, FUTIME, READ, READDIR,
        SENDFILE, WRITE,
    };
    let (name, msg) = super::constants::uv_error_name_and_desc(result.result() as i32);
    let dest = data.destination();
    let has_path = !matches!(
        result.kind(),
        CLOSE
            | CLOSEDIR
            | FCHMOD
            | FCHOWN
            | FDATASYNC
            | FSTAT
            | FSYNC
            | FTRUNCATE
            | FUTIME
            | READ
            | READDIR
            | SENDFILE
            | WRITE
    );
    // Without a callback libuv has no copy of the path, which is the first argument still.
    // It refuses the flags of a copy before it looks at the path; the request has no error then.
    let refused = result.kind() == kind::COPYFILE && result.result() == 0;
    let argument =
        (has_path && !refused && data.callback_ref.get() == NOREF).then(|| s.c_bytes_at(1));
    let path = result.path().or(argument);
    let formatted = format_fs_error(name.as_bytes(), msg.as_bytes(), path, dest.as_deref());
    s.push_bytes(&formatted);
    name
}

#[inline(never)]
fn push_result(s: LuvStack, req: &FsResult<'_>) -> i32 {
    use kind::*;
    let kind = req.kind();
    let result = req.result();
    if kind != ACCESS && result < 0 {
        return 0;
    }
    match kind {
        ACCESS => s.push_bool(result >= 0),
        OPEN | SENDFILE | WRITE => s.push_integer(result),
        STAT | FSTAT | LSTAT => stat::push_stat(s, req.stat()),
        STATFS => push_statfs(s, req.statfs()),
        MKDTEMP => {
            s.push_bytes(req.path().unwrap_or_default());
        }
        MKSTEMP => {
            s.push_integer(result);
            s.push_bytes(req.path().unwrap_or_default());
            return 2;
        }
        READLINK | REALPATH => s.push_bytes(req.target()),
        READ => req.bytes(result as usize, |bytes| s.push_bytes(bytes)),
        READDIR => {
            if result == 0 {
                s.push_nil();
            } else {
                s.create_table(0, 0);
                req.entries(|index, entry| {
                    push_dirent(s, entry, true);
                    s.raw_seti(-2, index as i32 + 1);
                });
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

fn push_statfs(s: LuvStack, fields: [u64; 8]) {
    const FIELDS: [&CStr; 8] = [
        c"type", c"bsize", c"blocks", c"bfree", c"bavail", c"files", c"ffree", c"frsize",
    ];
    s.create_table(0, FIELDS.len() as i32);
    for (name, value) in FIELDS.into_iter().zip(fields) {
        s.set_int_field(name, value as isize);
    }
}

/// Push the directory that opendir opened, for reads of `count` entries.
fn push_directory(s: LuvStack, result: FsResult<'_>, count: usize) -> i32 {
    /// The most bytes that Lua gives to a userdata, where luv has the entries.
    const MAX_USERDATA: usize = 0x7fff_ff00;
    let size = count.checked_mul(size_of::<Dirent<'_>>());
    if size.is_none_or(|size| size > MAX_USERDATA) {
        if let Some(dir) = result.into_directory(0) {
            dir.close(context(s).get().open_loop(s));
        }
        // Lua raises its error for this size, after the directory was opened as in luv.
        s.inner().new_userdata(usize::MAX);
        return 0;
    }
    let Some(dir) = result.into_directory(count) else {
        return 0;
    };
    s.inner().push_boxed(Directory::Open(dir), DIRECTORY);
    1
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

fn push_dirent(s: LuvStack, entry: Dirent<'_>, table: bool) -> i32 {
    let kind_name = dirent_kind_name(entry.kind);
    if table {
        s.create_table(0, 0);
    }
    s.push_bytes(entry.name());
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

fn path<'a>(s: &'a LuvStack<'_>, index: i32) -> Text<'a> {
    s.check_cstr(index).into()
}

/// The second path of an operation, for its error.
fn second_path(s: LuvStack) -> ReqPayload {
    ReqPayload::Destination(s.c_bytes_at(2).to_vec())
}

fn directory_size(s: LuvStack) -> ReqPayload {
    ReqPayload::Entries(optional_integer(s, 3, 1) as i32 as usize)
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
    ($($operation:ident, $callback:expr $(, @keep($payload:expr))?, $($arg:ident = $value:expr),+;)*) => {
        $(
            fn $operation(s: LuvStack) -> i32 {
                $(let $arg = ($value)(&s);)+
                let callback: i32 = ($callback)(s);
                let payload = [$(($payload)(s))?].into_iter().next().unwrap_or(ReqPayload::None);
                submit(s, callback, payload, |loop_, r, hook| {
                    calls::$operation(loop_, r, $($arg,)+ hook)
                })
            }
        )*
    };
}

operations! {
    access, |_| 3, name = |s| path(s, 1), mode = |s: &LuvStack| access_mode(*s, 2);
    chmod, |_| 3, name = |s| path(s, 1), mode = |s: &LuvStack| s.check_integer(2) as i32;
    chown, |_| 4, name = |s| path(s, 1), uid = |s: &LuvStack| s.check_integer(2) as Owner,
        gid = |s: &LuvStack| s.check_integer(3) as Owner;
    close, |_| 2, fd = |s: &LuvStack| s.check_integer(1) as i32;
    copyfile, |s| destination_flags(s, &[(c"excl", 1), (c"ficlone", 2), (c"ficlone_force", 4)]).1,
        @keep(second_path),
        from = |s| path(s, 1), to = |s| path(s, 2),
        flags = |s: &LuvStack| destination_flags(*s, &[(c"excl", 1), (c"ficlone", 2), (c"ficlone_force", 4)]).0;
    fchmod, |_| 3, fd = |s: &LuvStack| s.check_integer(1) as i32,
        mode = |s: &LuvStack| s.check_integer(2) as i32;
    fchown, |_| 4, fd = |s: &LuvStack| s.check_integer(1) as i32,
        uid = |s: &LuvStack| s.check_integer(2) as Owner, gid = |s: &LuvStack| s.check_integer(3) as Owner;
    fdatasync, |_| 2, fd = |s: &LuvStack| s.check_integer(1) as i32;
    fstat, |_| 2, fd = |s: &LuvStack| s.check_integer(1) as i32;
    fsync, |_| 2, fd = |s: &LuvStack| s.check_integer(1) as i32;
    ftruncate, |_| 3, fd = |s: &LuvStack| s.check_integer(1) as i32,
        offset = |s: &LuvStack| s.check_integer(2) as i64;
    futime, |_| 4, fd = |s: &LuvStack| s.check_integer(1) as i32,
        atime = |s: &LuvStack| modification_time(*s, 2), mtime = |s: &LuvStack| modification_time(*s, 3);
    lchown, |_| 4, name = |s| path(s, 1), uid = |s: &LuvStack| s.check_integer(2) as Owner,
        gid = |s: &LuvStack| s.check_integer(3) as Owner;
    link, |_| 3, @keep(second_path), from = |s| path(s, 1), to = |s| path(s, 2);
    lstat, |_| 2, name = |s| path(s, 1);
    lutime, |_| 4, name = |s| path(s, 1), atime = |s: &LuvStack| modification_time(*s, 2),
        mtime = |s: &LuvStack| modification_time(*s, 3);
    mkdir, |_| 3, name = |s| path(s, 1), mode = |s: &LuvStack| s.check_integer(2) as i32;
    mkdtemp, |_| 2, name = |s| path(s, 1);
    mkstemp, |_| 2, name = |s| path(s, 1);
    open, |_| 4, name = |s| path(s, 1), flags = |s: &LuvStack| checked_open_flags(*s),
        mode = |s: &LuvStack| s.check_integer(3) as i32;
    opendir, |s| { validate_callback(s, 2); let _ = optional_integer(s, 3, 1); 2 },
        @keep(directory_size),
        name = |s| path(s, 1);
    readlink, |_| 2, name = |s| path(s, 1);
    realpath, |_| 2, name = |s| path(s, 1);
    rename, |_| 3, @keep(second_path), from = |s| path(s, 1), to = |s| path(s, 2);
    rmdir, |_| 2, name = |s| path(s, 1);
    sendfile, |_| 5, out = |s: &LuvStack| s.check_integer(1) as i32,
        input = |s: &LuvStack| s.check_integer(2) as i32, offset = |s: &LuvStack| s.check_integer(3) as i64,
        length = |s: &LuvStack| s.check_integer(4) as usize;
    stat, |_| 2, name = |s| path(s, 1);
    statfs, |_| 2, name = |s| path(s, 1);
    symlink, |s| destination_flags(s, &[(c"dir", 1), (c"junction", 2)]).1,
        @keep(second_path),
        from = |s| path(s, 1), to = |s| path(s, 2),
        flags = |s: &LuvStack| destination_flags(*s, &[(c"dir", 1), (c"junction", 2)]).0;
    unlink, |_| 2, name = |s| path(s, 1);
    utime, |_| 4, name = |s| path(s, 1), atime = |s: &LuvStack| modification_time(*s, 2),
        mtime = |s: &LuvStack| modification_time(*s, 3);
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
    let data = allocate(s, callback);
    let loop_ = data.ctx().open_loop(s);
    let status = (data.request).read_file(loop_, (fd, offset), buf, hook_of(&data));
    finish_submission(s, &data, status)
}

fn write(s: LuvStack) -> i32 {
    let fd = s.check_integer(1) as i32;
    let (offset, callback) = offset_and_callback(s);
    validate_callback(s, callback);
    let has_callback = s.type_at(callback) > 0;
    let buffers = stream::buffers(s, 2, true);
    // The buffer conversion added values to the stack. An absent callback must still
    // be recognized as absent rather than interpreting one of those values at index 4.
    let data = if has_callback {
        allocate(s, callback)
    } else {
        ReqData::new(context(s), ReqKind::Fs, NOREF, NOREF)
    };
    if has_callback {
        buffers.retain(s, &data);
    }
    let loop_ = data.ctx().open_loop(s);
    let (first, count) = (buffers.as_ptr(), buffers.count());
    // SAFETY: the strings are on the stack for this call, and with a callback the request roots
    // them until it is released. libuv copies the descriptors.
    let status = (data.request).run(hook_of(&data), |r, hook| unsafe {
        native::uv_fs_write(loop_, r, fd, first, count, offset, hook)
    });
    finish_submission(s, &data, status)
}

fn scandir(s: LuvStack) -> i32 {
    let path = path(&s, 1);
    let callback = req::continuation(s, 2);
    let loop_ = context(s).get().open_loop(s);
    // The wrapper implements __gc and keeps the request for as long as Lua can advance the
    // native iterator.
    s.inner().push_copy_userdata(Slot::EMPTY);
    s.get_registry_field(SCANDIR);
    s.set_metatable(-2);
    let data = ReqData::new(context(s), ReqKind::Fs, callback, NOREF);
    s.inner().write_copy_userdata(-1, data.list());
    let hook = hook_of(&data);
    let status = (data.request).run(hook, |r, hook| {
        native::uv_fs_scandir(loop_, r, path, 0, hook)
    });
    if status < 0 {
        // The wrapper releases the request.
        s.push_nil();
        if let Some(result) = FsResult::open(&data.request) {
            let name = push_error(s, &data, &result);
            s.push_bytes(name.as_bytes());
        }
        return 3;
    }
    if hook.is_some() {
        req::root_data(s, &data, -1);
    }
    1
}

fn scandir_next(s: LuvStack) -> i32 {
    let scandir = req::scandir_slot(s, 1);
    let is_scandir = scandir.is_some();
    let Some(slot) = scandir.or_else(|| req::request_slot(s, 1)) else {
        s.arg_error(1, c"Expected uv_fs_t");
    };
    if slot.is_empty() {
        return s.push_error(UvError::INVALID.0);
    }
    let Some(data) = slot.data().filter(|data| data.request.is_fs()) else {
        s.arg_error(1, c"Expected uv_fs_t");
    };
    // Lua sees the requests of a scandir only in their wrapper.
    if !is_scandir {
        return s.push_error(UvError::INVALID.0);
    }
    let Some(mut result) = FsResult::open(&data.request) else {
        return 0;
    };
    match result.next_entry() {
        Ok(Some(entry)) => push_dirent(s, entry, false),
        Ok(None) => 0,
        Err(status) => s.push_error(status),
    }
}

pub(super) fn scandir_gc(s: LuvStack) -> i32 {
    let _ = s.inner().check_udata(1, SCANDIR);
    let Some(slot) = s.inner().read_copy_userdata::<Slot>(1) else {
        s.arg_error(1, c"Expected uv_fs_t");
    };
    // Clear the wrapper first so an explicit __gc call cannot release the same request twice.
    s.inner().write_copy_userdata(1, Slot::EMPTY);
    let Some(data) = slot.data() else {
        return 0;
    };
    if let Some(result) = FsResult::open(&data.request) {
        result.cleanup();
        data.detach();
        data.cleanup(s);
    } else {
        // A worker owns the request until completion. Its callback will release both roots.
        s.inner()
            .unref_registry(REGISTRY, data.callback_ref.replace(NOREF));
    }
    0
}

fn with_directory_mut<R>(s: LuvStack, f: impl FnOnce(&mut Directory) -> R) -> R {
    s.inner()
        .with_boxed_mut::<Directory, R>(1, DIRECTORY, f)
        .unwrap_or_else(|| s.arg_error(1, c"Expected uv_dir_t"))
}

fn readdir(s: LuvStack) -> i32 {
    let is_reading = with_directory_mut(s, |dir| matches!(dir, Directory::Reading { .. }));
    validate_callback(s, 2);
    if is_reading {
        return s.push_error(UvError::BUSY.0);
    }
    let data = allocate(s, 2);
    req::root_data(s, &data, 1);
    let loop_ = data.ctx().open_loop(s);
    let dir = match with_directory_mut(s, |dir| {
        core::mem::replace(dir, Directory::Reading { close: false })
    }) {
        Directory::Open(dir) => Some(dir),
        _ => None,
    };
    let status = (data.request).read_directory(loop_, dir, hook_of(&data));
    finish_submission(s, &data, status)
}

fn closedir(s: LuvStack) -> i32 {
    let _ = s.inner().check_udata(1, DIRECTORY);
    validate_callback(s, 2);
    if with_directory_mut(s, |dir| matches!(dir, Directory::Reading { .. })) {
        return s.push_error(UvError::BUSY.0);
    }
    let dir = match with_directory_mut(s, |dir| core::mem::replace(dir, Directory::Closed)) {
        Directory::Open(dir) => Some(dir.into_closing()),
        _ => None,
    };
    submit(s, 2, ReqPayload::None, |loop_, r, hook| {
        native::uv_fs_closedir(loop_, r, dir, hook)
    })
}

fn directory_tostring(s: LuvStack) -> i32 {
    let dir = s.inner().check_udata(1, DIRECTORY);
    let formatted = format!("uv_dir_t: {dir:p}");
    s.push_bytes(formatted.as_bytes());
    1
}

fn directory_gc(s: LuvStack) -> i32 {
    let is_reading = s
        .inner()
        .with_boxed_mut::<Directory, _>(1, DIRECTORY, |dir| match dir {
            Directory::Reading { close } => {
                *close = true;
                true
            }
            _ => false,
        })
        .unwrap_or(false);
    // The end of the read takes the directory and closes it.
    if !is_reading
        && let Some(dir) = s.inner().take_boxed::<Directory>(1, DIRECTORY)
        && let Directory::Open(dir) = *dir
    {
        dir.close(context(s).get().open_loop(s));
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
