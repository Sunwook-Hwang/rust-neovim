//! ShaDa file selection, reads and MessagePack entry framing.
mod emit;
mod history;
mod merge;
pub(crate) mod pack;
mod parse;
mod restore;
pub mod retired;
mod snapshots;
mod write_file;

pub(crate) unsafe fn write_file(path: *const c_char, nomerge: bool) -> i32 {
    // SAFETY: Caller passes null or a NUL-terminated path on the main thread.
    unsafe {
        let mut part = vec![0u8; retired::io().maxpath + 1];
        write_file::reovim_shada_write_file(path.cast(), nomerge, part.as_mut_ptr())
    }
}
use crate::value::mbyte::retired::mb_strnicmp;
use crate::{
    allocation::{xfree, xmemdupz, xstrdup},
    decoration::ApiString,
    environment::{
        expand::expand_env,
        home::{home_replace, home_replace_save},
        stdpaths::stdpaths_user_state_subpath,
    },
    event::loop_state::{read, write},
    filesystem::buffered::{file_open, file_open_buffer},
    options::copy_option_part,
};
use core::{
    ffi::{CStr, c_char, c_void},
    ptr,
};

type Native = *mut c_void;
#[repr(C)]
struct File {
    fd: i32,
    buffer: *mut u8,
    read_pos: *mut u8,
    write_pos: *mut u8,
    writing: bool,
    eof: bool,
    nonblocking: bool,
    bytes_read: u64,
}

impl Default for File {
    fn default() -> Self {
        Self {
            fd: -1,
            buffer: ptr::null_mut(),
            read_pos: ptr::null_mut(),
            write_pos: ptr::null_mut(),
            writing: false,
            eof: false,
            nonblocking: false,
            bytes_read: 0,
        }
    }
}

/// Unwind-safe RAII owner for an opened buffered ShaDa `File` (calls `reovim_shada_close_file` on drop).
struct ShadaFile(File);

impl ShadaFile {
    unsafe fn open(path: *const u8, flags: i32, mode: i32) -> Result<Self, i32> {
        let mut file = File::default();
        // SAFETY: `path` is a valid NUL-terminated C string and `file` is a valid `File` slot.
        let err = unsafe { file_open((&raw mut file).cast(), path, flags, mode) };
        if err == 0 { Ok(Self(file)) } else { Err(err) }
    }

    unsafe fn open_buffer(data: *mut u8, size: usize) -> Self {
        let mut file = File::default();
        // SAFETY: `data` is readable for `size` bytes for the lifetime of this `ShadaFile`.
        unsafe {
            file_open_buffer((&raw mut file).cast(), data, size);
        }
        Self(file)
    }

    fn as_mut_ptr(&mut self) -> *mut File {
        &raw mut self.0
    }
}

impl Drop for ShadaFile {
    fn drop(&mut self) {
        // SAFETY: `self.0` was successfully opened via `file_open` or `file_open_buffer`.
        unsafe {
            reovim_shada_close_file(&raw mut self.0);
        }
    }
}

/// Unwind-safe RAII owner for an `xmalloc`-allocated NUL-terminated path buffer.
struct OwnedCPath(*mut u8);

impl OwnedCPath {
    fn new(ptr: *mut u8) -> Option<Self> {
        if ptr.is_null() { None } else { Some(Self(ptr)) }
    }

    fn as_ptr(&self) -> *const u8 {
        self.0
    }

    fn as_mut_ptr(&mut self) -> *mut u8 {
        self.0
    }
}

impl Drop for OwnedCPath {
    fn drop(&mut self) {
        // SAFETY: `self.0` was allocated via Vim's `xmalloc` family and is owned by this guard.
        unsafe {
            xfree(self.0.cast());
        }
    }
}

pub(super) const fn empty_value() -> crate::value::Value {
    crate::value::Value::from_scalar(crate::value::ScalarSnapshot::Unknown, 0)
}

pub(super) const fn empty_editor_mark() -> crate::value::abi_types::Mark {
    crate::value::abi_types::Mark {
        position: crate::value::mbyte::Position {
            line: 0,
            col: 0,
            extra: 0,
        },
        number: 0,
        timestamp: 0,
        view: reovim_base::MarkView {
            top_offset: 0,
            skipcol: 0,
        },
        additional: ptr::null_mut(),
    }
}

pub(super) const fn empty_extended_mark() -> crate::value::abi_types::ExtendedMark {
    crate::value::abi_types::ExtendedMark {
        mark: empty_editor_mark(),
        name: ptr::null_mut(),
    }
}
#[repr(C)]
struct Host {
    maxpath: usize,
    marks_read: usize,
    fullname: usize,
    missing: i32,
    message: fn(i32) -> *const c_char,
}
#[repr(i32)]
enum Message {
    SkipError,
    SkipEof,
    TooFew,
    CloseError,
    ReadFile,
    Info,
    Marks,
    Oldfiles,
    Failed,
    OpenError,
    ReadError,
    EarlyEof,
    IntegerError,
    MissingInteger,
    InvalidInteger,
    FailedVariable,
}
#[repr(i32)]
#[derive(Clone, Copy, PartialEq, Eq)]
enum Status {
    Success,
    Finished,
    ReadError,
    NotShaDa,
    Malformed,
}

pub(crate) use crate::message::retired::msg::{verbose_enter, verbose_leave};
use crate::paths::retired::entry_concat_fnames_realloc as concat_fnames_realloc;
use crate::runtime_rs::uv::error::UvError;
/// `&p_verbose`
const P_VERBOSE: *const i64 = crate::startup::globals_retired::p_verbose
    .get()
    .cast_const()
    .cast();
/// `&curbuf`
const CURBUF: *const Native = crate::startup::globals_retired::curbuf
    .get()
    .cast_const()
    .cast();
use crate::message::{FormatArg, semsg_fmt, smsg_fmt};
#[allow(non_snake_case)]
unsafe extern "C" fn KeyDict__shada_search_pat_get_field(
    str_: *const u8,
    len: usize,
) -> *mut crate::event::unpacker::Field {
    // SAFETY: `reovim_ui::api::dispatch_retired::KeyDict__shada_search_pat_get_field` returns a layout-compatible field descriptor pointer.
    unsafe {
        reovim_ui::api::dispatch_retired::KeyDict__shada_search_pat_get_field(str_, len).cast()
    }
}
#[allow(non_snake_case)]
unsafe extern "C" fn KeyDict__shada_mark_get_field(
    str_: *const u8,
    len: usize,
) -> *mut crate::event::unpacker::Field {
    // SAFETY: `reovim_ui::api::dispatch_retired::KeyDict__shada_mark_get_field` returns a layout-compatible field descriptor pointer.
    unsafe { reovim_ui::api::dispatch_retired::KeyDict__shada_mark_get_field(str_, len).cast() }
}
#[allow(non_snake_case)]
unsafe extern "C" fn KeyDict__shada_register_get_field(
    str_: *const u8,
    len: usize,
) -> *mut crate::event::unpacker::Field {
    // SAFETY: `reovim_ui::api::dispatch_retired::KeyDict__shada_register_get_field` returns a layout-compatible field descriptor pointer.
    unsafe { reovim_ui::api::dispatch_retired::KeyDict__shada_register_get_field(str_, len).cast() }
}
#[allow(non_snake_case)]
unsafe extern "C" fn KeyDict__shada_buflist_item_get_field(
    str_: *const u8,
    len: usize,
) -> *mut crate::event::unpacker::Field {
    // SAFETY: `reovim_ui::api::dispatch_retired::KeyDict__shada_buflist_item_get_field` returns a layout-compatible field descriptor pointer.
    unsafe {
        reovim_ui::api::dispatch_retired::KeyDict__shada_buflist_item_get_field(str_, len).cast()
    }
}
fn msg(id: Message) -> *const c_char {
    (retired::io().message)(id as i32)
}
fn file_is_eof(fp: &File) -> bool {
    fp.eof && fp.read_pos == fp.write_pos
}

/// Find the byte offset immediately following the `kind` option flag in a comma-separated
/// `'shada'` option string, stopping if an `'n'` (filename) flag is encountered first.
fn find_shada_parameter_offset(shada: &[u8], kind: u8) -> Option<usize> {
    let mut i = 0;
    while i < shada.len() {
        if shada[i] == kind {
            return Some(i + 1);
        }
        if shada[i] == b'n' {
            break;
        }
        match shada[i..].iter().position(|&b| b == b',') {
            Some(comma) => i += comma + 1,
            None => break,
        }
    }
    None
}

/// Parse the leading ASCII decimal integer following the `kind` flag in a `'shada'` option
/// string, returning `-1` if the flag is absent or not followed by an ASCII digit.
fn parse_shada_parameter_int(shada: &[u8], kind: u8) -> i32 {
    let Some(offset) = find_shada_parameter_offset(shada, kind) else {
        return -1;
    };
    let rest = &shada[offset..];
    if !rest.first().is_some_and(u8::is_ascii_digit) {
        return -1;
    }
    let mut acc: i32 = 0;
    for &b in rest {
        if !b.is_ascii_digit() {
            break;
        }
        acc = acc.wrapping_mul(10).wrapping_add(i32::from(b - b'0'));
    }
    acc
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum MsgpackUintLead {
    Inline(u64),
    ReadBytes(usize),
    Invalid,
}

fn decode_msgpack_uint_lead(lead: u8) -> MsgpackUintLead {
    match lead {
        0..=127 => MsgpackUintLead::Inline(u64::from(lead)),
        0xcc..=0xcf => MsgpackUintLead::ReadBytes(1usize << (lead - 0xcc)),
        _ => MsgpackUintLead::Invalid,
    }
}

fn decode_msgpack_be_uint(bytes: &[u8]) -> u64 {
    let mut buf = [0u8; 8];
    buf[8 - bytes.len()..].copy_from_slice(bytes);
    u64::from_be_bytes(buf)
}

unsafe fn reovim_find_shada_parameter(kind: i32) -> *mut u8 {
    let Ok(kind) = u8::try_from(kind) else {
        return ptr::null_mut();
    };
    // SAFETY: Main-thread read of global NUL-terminated `p_shada`.
    unsafe {
        let p = *crate::startup::globals_retired::p_shada
            .get()
            .cast::<*mut u8>();
        let bytes = CStr::from_ptr(p.cast()).to_bytes();
        find_shada_parameter_offset(bytes, kind).map_or(ptr::null_mut(), |offset| p.add(offset))
    }
}
pub(crate) unsafe fn reovim_get_shada_parameter(kind: i32) -> i32 {
    let Ok(kind) = u8::try_from(kind) else {
        return -1;
    };
    // SAFETY: Main-thread read of global NUL-terminated `p_shada`.
    unsafe {
        let p = *crate::startup::globals_retired::p_shada
            .get()
            .cast::<*mut u8>();
        let bytes = CStr::from_ptr(p.cast()).to_bytes();
        parse_shada_parameter_int(bytes, kind)
    }
}
static DEFAULT_FILE: std::sync::OnceLock<std::ffi::CString> = std::sync::OnceLock::new();
unsafe fn reovim_shada_get_default_file() -> *const u8 {
    DEFAULT_FILE
        .get_or_init(|| {
            // SAFETY: Main-thread lookup of user state subpath; `concat_fnames_realloc` returns an owned NUL-terminated path.
            unsafe {
                let dir = stdpaths_user_state_subpath(c"shada".as_ptr().cast(), 0, false);
                let raw = concat_fnames_realloc(dir, c"main.shada".as_ptr().cast(), true);
                let owned = CStr::from_ptr(raw.cast()).to_owned();
                xfree(raw.cast());
                owned
            }
        })
        .as_ptr()
        .cast()
}
unsafe fn reovim_shada_filename(mut name: *const u8) -> *mut u8 {
    // SAFETY: `name` is null or a NUL-terminated C string; globals are read on the main thread.
    unsafe {
        if name.is_null() || *name == 0 {
            if !(*crate::startup::globals_retired::p_shadafile
                .get()
                .cast::<*mut u8>())
            .is_null()
                && **crate::startup::globals_retired::p_shadafile
                    .get()
                    .cast::<*mut u8>()
                    != 0
            {
                if CStr::from_ptr(
                    (*crate::startup::globals_retired::p_shadafile
                        .get()
                        .cast::<*mut u8>())
                    .cast(),
                ) == c"NONE"
                {
                    return ptr::null_mut();
                }
                name = *crate::startup::globals_retired::p_shadafile
                    .get()
                    .cast::<*mut u8>();
            } else {
                name = reovim_find_shada_parameter(i32::from(b'n'));
                if name.is_null() || *name == 0 {
                    name = reovim_shada_get_default_file();
                }
                let tmp = crate::startup::globals_retired::NameBuff.get().cast::<u8>();
                let len = expand_env(name, tmp, retired::io().maxpath as i32);
                return xmemdupz(tmp.cast(), len).cast();
            }
        }
        xstrdup(name)
    }
}
unsafe fn reovim_shada_removable(name: *const u8, part: *mut u8) -> bool {
    // SAFETY: `name` is a NUL-terminated C string and `part` has `maxpath + 1` bytes.
    unsafe {
        let max = retired::io().maxpath;
        let expanded = home_replace_save(false, name);
        let mut p = *crate::startup::globals_retired::p_shada
            .get()
            .cast::<*mut u8>();
        let mut found = false;
        while *p != 0 {
            copy_option_part(&raw mut p, part, max + 1, c", ".as_ptr().cast_mut().cast());
            if *part == b'r' {
                let tmp = crate::startup::globals_retired::NameBuff.get().cast::<u8>();
                home_replace(false, part.add(1), tmp, max, true);
                if mb_strnicmp(tmp, expanded, CStr::from_ptr(tmp.cast()).count_bytes()) == 0 {
                    found = true;
                    break;
                }
            }
        }
        xfree(expanded.cast());
        found
    }
}
unsafe fn reovim_shada_sd_reader_skip(fp: *mut File, n: usize) -> Status {
    // SAFETY: `fp` points to an open `File` reader.
    unsafe {
        let count = crate::filesystem::buffered::entry_file_skip(fp.cast(), n);
        if count < 0 {
            semsg_fmt(
                msg(Message::SkipError).cast(),
                &[FormatArg::Str(UvError(count as i32).message_ptr())],
            );
            return Status::ReadError;
        }
        if count as usize != n {
            if file_is_eof(&*fp) {
                semsg_fmt(
                    msg(Message::SkipEof).cast(),
                    &[FormatArg::Unsigned(n as u64)],
                );
            } else {
                semsg_fmt(
                    msg(Message::SkipError).cast(),
                    &[FormatArg::Str(msg(Message::TooFew).cast())],
                );
            }
            return Status::NotShaDa;
        }
        Status::Success
    }
}
unsafe fn reovim_shada_close_file(fp: *mut File) {
    // SAFETY: `fp` points to an open `File`.
    unsafe {
        let error = crate::filesystem::buffered::entry_file_close(
            fp.cast(),
            *crate::startup::globals_retired::p_fs.get().cast::<i32>() != 0,
        );
        if error != 0 {
            semsg_fmt(
                msg(Message::CloseError).cast(),
                &[FormatArg::Str(UvError(error).message_ptr())],
            );
        }
    }
}
unsafe fn reovim_shada_read_file(name: *const u8, flags: i32) -> i32 {
    // SAFETY: `name` is null or a NUL-terminated C string on the main thread.
    unsafe {
        let Some(path) = OwnedCPath::new(reovim_shada_filename(name)) else {
            return 0;
        };
        let opened = ShadaFile::open(path.as_ptr(), 1, 0);
        let err = opened.as_ref().err().copied().unwrap_or(0);
        if *P_VERBOSE > 1 {
            let suffix = |show, id| {
                if show {
                    msg(id).cast()
                } else {
                    c"".as_ptr().cast()
                }
            };
            verbose_enter();
            smsg_fmt(
                0,
                msg(Message::ReadFile).cast(),
                &[
                    FormatArg::Str(path.as_ptr()),
                    FormatArg::Str(suffix(flags & 1 != 0, Message::Info)),
                    FormatArg::Str(suffix(flags & 2 != 0, Message::Marks)),
                    FormatArg::Str(suffix(flags & 8 != 0, Message::Oldfiles)),
                    FormatArg::Str(suffix(err != 0, Message::Failed)),
                ],
            );
            verbose_leave();
        }
        if err != 0 && (err != retired::io().missing || flags & 16 != 0) {
            semsg_fmt(
                msg(Message::OpenError).cast(),
                &[
                    FormatArg::Str(path.as_ptr()),
                    FormatArg::Str(UvError(err).message_ptr()),
                ],
            );
        }
        drop(path);
        let Ok(mut file) = opened else {
            return 0;
        };
        restore::reovim_shada_read(file.as_mut_ptr(), flags);
        1
    }
}
pub(crate) unsafe fn reovim_shada_read_everything(
    path: *const u8,
    force: bool,
    missing_ok: bool,
) -> i32 {
    // SAFETY: `path` is null or a NUL-terminated C string on the main thread.
    unsafe {
        reovim_shada_read_file(
            path,
            1 | 2 | 8 | if force { 4 } else { 0 } | if missing_ok { 0 } else { 16 },
        )
    }
}
pub(crate) unsafe fn reovim_check_marks_read() {
    // SAFETY: Main-thread read/write of `curbuf` marks-read flag.
    unsafe {
        let h = retired::io();
        if !read::<bool>(*CURBUF, h.marks_read)
            && reovim_get_shada_parameter(i32::from(b'\'')) > 0
            && !read::<Native>(*CURBUF, h.fullname).is_null()
        {
            reovim_shada_read_file(ptr::null(), 2);
        }
        write(*CURBUF, h.marks_read, true);
    }
}
pub(crate) unsafe fn reovim_shada_read_string(data: ApiString, flags: i32) {
    // SAFETY: `data` is a valid `ApiString` on the main thread.
    unsafe {
        if data.size != 0 {
            let mut file = ShadaFile::open_buffer(data.data, data.size);
            restore::reovim_shada_read(file.as_mut_ptr(), flags);
        }
    }
}
unsafe fn reovim_shada_fread_len(fp: *mut File, buf: *mut u8, n: usize) -> Status {
    // SAFETY: `fp` is an open `File` and `buf` is writable for `n` bytes.
    unsafe {
        let count = crate::filesystem::buffered::entry_file_read(fp.cast(), buf, n);
        if count < 0 {
            semsg_fmt(
                msg(Message::ReadError).cast(),
                &[FormatArg::Str(UvError(count as i32).message_ptr())],
            );
            Status::ReadError
        } else if count as usize != n {
            semsg_fmt(
                msg(Message::EarlyEof).cast(),
                &[FormatArg::Unsigned(n as u64)],
            );
            Status::NotShaDa
        } else {
            Status::Success
        }
    }
}
unsafe fn reovim_shada_msgpack_read_uint64(
    fp: *mut File,
    allow_eof: bool,
    out: *mut u64,
) -> Status {
    // SAFETY: `fp` is an open `File` and `out` is a valid output pointer.
    unsafe {
        let pos = (*fp).bytes_read;
        let mut lead = 0u8;
        let count = crate::filesystem::buffered::entry_file_read(fp.cast(), &raw mut lead, 1);
        if count < 0 {
            semsg_fmt(
                msg(Message::IntegerError).cast(),
                &[FormatArg::Str(UvError(count as i32).message_ptr())],
            );
            return Status::ReadError;
        }
        if count == 0 {
            if allow_eof && file_is_eof(&*fp) {
                return Status::Finished;
            }
            semsg_fmt(
                msg(Message::MissingInteger).cast(),
                &[FormatArg::Unsigned(pos)],
            );
            return Status::NotShaDa;
        }
        match decode_msgpack_uint_lead(lead) {
            MsgpackUintLead::Inline(value) => *out = value,
            MsgpackUintLead::ReadBytes(n) => {
                let mut bytes = [0u8; 8];
                let result = reovim_shada_fread_len(fp, bytes[..n].as_mut_ptr(), n);
                if result != Status::Success {
                    return result;
                }
                *out = decode_msgpack_be_uint(&bytes[..n]);
            }
            MsgpackUintLead::Invalid => {
                semsg_fmt(
                    msg(Message::InvalidInteger).cast(),
                    &[FormatArg::Unsigned(pos)],
                );
                return Status::NotShaDa;
            }
        }
        Status::Success
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn find_shada_parameter_handles_flags_and_n_terminator() {
        let opt = b"!,'100,<50,s10,h,n/tmp/a,b,'999";
        assert_eq!(find_shada_parameter_offset(opt, b'!'), Some(1));
        assert_eq!(find_shada_parameter_offset(opt, b'\''), Some(3));
        assert_eq!(find_shada_parameter_offset(opt, b'<'), Some(8));
        assert_eq!(find_shada_parameter_offset(opt, b's'), Some(12));
        assert_eq!(find_shada_parameter_offset(opt, b'h'), Some(16));
        assert_eq!(find_shada_parameter_offset(opt, b'n'), Some(18));
        // Flags appearing after `n` (part of filename) must not be matched.
        assert_eq!(find_shada_parameter_offset(opt, b'b'), None);
        assert_eq!(find_shada_parameter_offset(b"n/tmp/foo,'10", b'\''), None);
        assert_eq!(find_shada_parameter_offset(b"", b'\''), None);
        assert_eq!(find_shada_parameter_offset(b",h", b'h'), Some(2));
    }

    #[test]
    fn parse_shada_parameter_int_parses_digits_and_rejects_non_digits() {
        let opt = b"!,'100,<0,s10,h,:500";
        assert_eq!(parse_shada_parameter_int(opt, b'\''), 100);
        assert_eq!(parse_shada_parameter_int(opt, b'<'), 0);
        assert_eq!(parse_shada_parameter_int(opt, b's'), 10);
        assert_eq!(parse_shada_parameter_int(opt, b':'), 500);
        assert_eq!(parse_shada_parameter_int(opt, b'!'), -1);
        assert_eq!(parse_shada_parameter_int(opt, b'h'), -1);
        assert_eq!(parse_shada_parameter_int(opt, b'%'), -1);
        assert_eq!(parse_shada_parameter_int(b"s12abc", b's'), 12);
    }

    #[test]
    fn decode_msgpack_uint_lead_and_be_values() {
        assert_eq!(decode_msgpack_uint_lead(0), MsgpackUintLead::Inline(0));
        assert_eq!(decode_msgpack_uint_lead(127), MsgpackUintLead::Inline(127));
        assert_eq!(
            decode_msgpack_uint_lead(0xcc),
            MsgpackUintLead::ReadBytes(1)
        );
        assert_eq!(
            decode_msgpack_uint_lead(0xcd),
            MsgpackUintLead::ReadBytes(2)
        );
        assert_eq!(
            decode_msgpack_uint_lead(0xce),
            MsgpackUintLead::ReadBytes(4)
        );
        assert_eq!(
            decode_msgpack_uint_lead(0xcf),
            MsgpackUintLead::ReadBytes(8)
        );
        assert_eq!(decode_msgpack_uint_lead(0x80), MsgpackUintLead::Invalid);
        assert_eq!(decode_msgpack_uint_lead(0xd0), MsgpackUintLead::Invalid);

        assert_eq!(decode_msgpack_be_uint(&[0xfe]), 0xfe);
        assert_eq!(decode_msgpack_be_uint(&[0x12, 0x34]), 0x1234);
        assert_eq!(
            decode_msgpack_be_uint(&[0x01, 0x02, 0x03, 0x04]),
            0x0102_0304
        );
        assert_eq!(
            decode_msgpack_be_uint(&[0x01, 0x23, 0x45, 0x67, 0x89, 0xab, 0xcd, 0xef]),
            0x0123_4567_89ab_cdef
        );
    }

    #[test]
    fn shada_typed_defaults_and_unix_writability_are_safe() {
        let f = File::default();
        assert_eq!(f.fd, -1);
        assert!(f.buffer.is_null());
        assert!(!f.writing && !f.eof && !f.nonblocking);

        let val = empty_value();
        assert_eq!(val.kind, 0);
        let mark = empty_editor_mark();
        assert_eq!(mark.position.line, 0);
        assert!(mark.additional.is_null());
        let ext = empty_extended_mark();
        assert!(ext.name.is_null());

        let pat = snapshots::Pattern::default();
        assert!(pat.text.is_null());
        let repl = emit::Replacement::default();
        assert!(repl.text.is_null());

        let dir_info = write_file::Info {
            mode: 0o777,
            uid: 1000,
            gid: 1000,
            directory: true,
        };
        assert!(!dir_info.is_writable_by_unix(1000, 1000));
        assert!(!dir_info.is_writable_by_unix(0, 0));

        let owner_rw = write_file::Info {
            mode: 0o640,
            uid: 1000,
            gid: 2000,
            directory: false,
        };
        assert!(owner_rw.is_writable_by_unix(1000, 9999));
        assert!(!owner_rw.is_writable_by_unix(1001, 2000));
        assert!(!owner_rw.is_writable_by_unix(1001, 9999));
        assert!(owner_rw.is_writable_by_unix(0, 0));

        let group_rw = write_file::Info {
            mode: 0o660,
            uid: 1000,
            gid: 2000,
            directory: false,
        };
        assert!(group_rw.is_writable_by_unix(1001, 2000));
        assert!(!group_rw.is_writable_by_unix(1001, 9999));
    }
}
