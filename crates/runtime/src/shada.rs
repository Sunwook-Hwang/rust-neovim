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
    let name = (!path.is_null()).then(|| unsafe { CStr::from_ptr(path) });
    let mut part = vec![0u8; retired::io().maxpath + 1];
    write_file::reovim_shada_write_file(name, nomerge, &mut part)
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

impl File {
    fn read_into(&mut self, buf: &mut [u8]) -> isize {
        // SAFETY: `self` is an open `File` and `buf` is writable for `buf.len()` bytes.
        unsafe {
            crate::filesystem::buffered::entry_file_read(
                (&raw mut *self).cast(),
                buf.as_mut_ptr(),
                buf.len(),
            )
        }
    }
}

/// Unwind-safe RAII owner for an opened buffered ShaDa `File` (calls `reovim_shada_close_file` on drop).
struct ShadaFile(File);

impl ShadaFile {
    fn open(path: &CStr, flags: i32, mode: i32) -> Result<Self, i32> {
        let mut file = File::default();
        // SAFETY: `path` is a valid NUL-terminated C string and `file` is a valid `File` slot.
        let err = unsafe { file_open((&raw mut file).cast(), path.as_ptr().cast(), flags, mode) };
        if err == 0 { Ok(Self(file)) } else { Err(err) }
    }

    fn open_buffer(bytes: &[u8]) -> Self {
        let mut file = File::default();
        // SAFETY: `bytes` is readable for `bytes.len()` bytes for the lifetime of this `ShadaFile`.
        unsafe {
            file_open_buffer(
                (&raw mut file).cast(),
                bytes.as_ptr().cast_mut(),
                bytes.len(),
            );
        }
        Self(file)
    }

    fn as_ref(&self) -> &File {
        &self.0
    }

    fn as_mut(&mut self) -> &mut File {
        &mut self.0
    }
}

impl Drop for ShadaFile {
    fn drop(&mut self) {
        reovim_shada_close_file(&mut self.0);
    }
}

/// Unwind-safe RAII owner for an `xmalloc`-allocated NUL-terminated path buffer.
struct OwnedCPath(*mut u8);

impl OwnedCPath {
    fn new(ptr: *mut u8) -> Option<Self> {
        if ptr.is_null() { None } else { Some(Self(ptr)) }
    }

    fn as_cstr(&self) -> &CStr {
        // SAFETY: `self.0` is non-null and NUL-terminated for the lifetime of this `OwnedCPath`.
        unsafe { CStr::from_ptr(self.0.cast()) }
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
struct Host {
    maxpath: usize,
    marks_read: usize,
    fullname: usize,
    missing: i32,
    message: fn(i32) -> &'static CStr,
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
fn msg(id: Message) -> &'static CStr {
    (retired::io().message)(id as i32)
}

enum MsgArg<'a> {
    Str(&'a CStr),
    Unsigned(u64),
}

fn uv_err_cstr(err: i32) -> &'static CStr {
    // SAFETY: `UvError::message_ptr` returns a static NUL-terminated error message.
    unsafe { CStr::from_ptr(UvError(err).message_ptr().cast()) }
}

fn pack_msg_args(args: &[MsgArg<'_>]) -> ([FormatArg; 5], usize) {
    let mut raw = [const { FormatArg::Unsigned(0) }; 5];
    let n = args.len().min(raw.len());
    for (dst, src) in raw[..n].iter_mut().zip(args[..n].iter()) {
        *dst = match src {
            MsgArg::Str(c) => FormatArg::Str(c.as_ptr().cast()),
            MsgArg::Unsigned(v) => FormatArg::Unsigned(*v),
        };
    }
    (raw, n)
}

fn report_semsg(fmt: &CStr, args: &[MsgArg<'_>]) {
    let (raw, n) = pack_msg_args(args);
    // SAFETY: `fmt` and every `MsgArg::Str` are valid NUL-terminated C strings for the duration of this call.
    unsafe { semsg_fmt(fmt.as_ptr().cast(), &raw[..n]) };
}

fn report_verbose(fmt: &CStr, args: &[MsgArg<'_>]) {
    let (raw, n) = pack_msg_args(args);
    // SAFETY: Main-thread read of `p_verbose` and formatting of NUL-terminated `fmt`/`args`.
    unsafe {
        if *P_VERBOSE > 1 {
            verbose_enter();
            smsg_fmt(0, fmt.as_ptr().cast(), &raw[..n]);
            verbose_leave();
        }
    }
}

fn now_timestamp() -> u64 {
    // SAFETY: Main-thread wall-clock timestamp query.
    unsafe { crate::os_time::reovim_os_time() }
}

fn p_hi_limit() -> i64 {
    // SAFETY: Main-thread read of `'history'` option global `p_hi`.
    unsafe { *crate::startup::globals_retired::p_hi.get().cast::<i64>() }
}

fn file_try_read_slice(fp: &mut File, len: usize) -> Option<&[u8]> {
    // SAFETY: `fp` is an open `File`; if non-null, the returned pointer is valid for `len` bytes while `fp` is borrowed.
    unsafe {
        let ptr = crate::filesystem::buffered::file_try_read_buffered((&raw mut *fp).cast(), len);
        (!ptr.is_null()).then(|| core::slice::from_raw_parts(ptr, len))
    }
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

fn reovim_find_shada_parameter(kind: i32) -> *mut u8 {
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
pub(crate) fn reovim_get_shada_parameter(kind: i32) -> i32 {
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
fn reovim_shada_get_default_file() -> &'static CStr {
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
        .as_c_str()
}
fn reovim_shada_filename(name: Option<&CStr>) -> Option<OwnedCPath> {
    let mut raw: *const u8 = match name {
        Some(c) if !c.to_bytes().is_empty() => c.as_ptr().cast(),
        _ => ptr::null(),
    };
    // SAFETY: Main-thread read of `'shadafile'`/`'shada'` globals and `NameBuff` expansion.
    unsafe {
        if raw.is_null() {
            let shadafile = *crate::startup::globals_retired::p_shadafile
                .get()
                .cast::<*mut u8>();
            if !shadafile.is_null() && *shadafile != 0 {
                if CStr::from_ptr(shadafile.cast()) == c"NONE" {
                    return None;
                }
                raw = shadafile;
            } else {
                raw = reovim_find_shada_parameter(i32::from(b'n'));
                if raw.is_null() || *raw == 0 {
                    raw = reovim_shada_get_default_file().as_ptr().cast();
                }
                let tmp = crate::startup::globals_retired::NameBuff.get().cast::<u8>();
                let len = expand_env(raw, tmp, retired::io().maxpath as i32);
                return OwnedCPath::new(xmemdupz(tmp.cast(), len).cast());
            }
        }
        OwnedCPath::new(xstrdup(raw))
    }
}
fn reovim_shada_removable(name: &CStr, part: &mut [u8]) -> bool {
    let max = retired::io().maxpath;
    let part_len = part.len().min(max + 1);
    let part_ptr = part.as_mut_ptr();
    // SAFETY: `name` is NUL-terminated, `part_ptr` has `part_len` writable bytes, and globals are main-thread.
    unsafe {
        let expanded = home_replace_save(false, name.as_ptr().cast());
        let mut p = *crate::startup::globals_retired::p_shada
            .get()
            .cast::<*mut u8>();
        let mut found = false;
        while *p != 0 {
            copy_option_part(
                &raw mut p,
                part_ptr,
                part_len,
                c", ".as_ptr().cast_mut().cast(),
            );
            if *part_ptr == b'r' {
                let tmp = crate::startup::globals_retired::NameBuff.get().cast::<u8>();
                home_replace(false, part_ptr.add(1), tmp, max, true);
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
fn reovim_shada_sd_reader_skip(fp: &mut File, n: usize) -> Status {
    // SAFETY: `fp` is a live open `File` reader.
    let count = unsafe { crate::filesystem::buffered::entry_file_skip((&raw mut *fp).cast(), n) };
    if count < 0 {
        report_semsg(
            msg(Message::SkipError),
            &[MsgArg::Str(uv_err_cstr(count as i32))],
        );
        return Status::ReadError;
    }
    if count as usize != n {
        if file_is_eof(fp) {
            report_semsg(msg(Message::SkipEof), &[MsgArg::Unsigned(n as u64)]);
        } else {
            report_semsg(
                msg(Message::SkipError),
                &[MsgArg::Str(msg(Message::TooFew))],
            );
        }
        return Status::NotShaDa;
    }
    Status::Success
}
fn reovim_shada_close_file(fp: &mut File) {
    // SAFETY: `fp` is a live open `File` on the main thread.
    let error = unsafe {
        crate::filesystem::buffered::entry_file_close(
            (&raw mut *fp).cast(),
            *crate::startup::globals_retired::p_fs.get().cast::<i32>() != 0,
        )
    };
    if error != 0 {
        report_semsg(msg(Message::CloseError), &[MsgArg::Str(uv_err_cstr(error))]);
    }
}
fn reovim_shada_read_file(name: Option<&CStr>, flags: i32) -> i32 {
    let Some(path) = reovim_shada_filename(name) else {
        return 0;
    };
    let opened = ShadaFile::open(path.as_cstr(), 1, 0);
    let err = opened.as_ref().err().copied().unwrap_or(0);
    let suffix = |show, id| if show { msg(id) } else { c"" };
    report_verbose(
        msg(Message::ReadFile),
        &[
            MsgArg::Str(path.as_cstr()),
            MsgArg::Str(suffix(flags & 1 != 0, Message::Info)),
            MsgArg::Str(suffix(flags & 2 != 0, Message::Marks)),
            MsgArg::Str(suffix(flags & 8 != 0, Message::Oldfiles)),
            MsgArg::Str(suffix(err != 0, Message::Failed)),
        ],
    );
    if err != 0 && (err != retired::io().missing || flags & 16 != 0) {
        report_semsg(
            msg(Message::OpenError),
            &[MsgArg::Str(path.as_cstr()), MsgArg::Str(uv_err_cstr(err))],
        );
    }
    drop(path);
    let Ok(mut file) = opened else {
        return 0;
    };
    restore::reovim_shada_read(file.as_mut(), flags);
    1
}
pub(crate) unsafe fn reovim_shada_read_everything(
    path: *const u8,
    force: bool,
    missing_ok: bool,
) -> i32 {
    // SAFETY: `path` is null or a NUL-terminated C string on the main thread.
    let name = (!path.is_null()).then(|| unsafe { CStr::from_ptr(path.cast()) });
    reovim_shada_read_file(
        name,
        1 | 2 | 8 | if force { 4 } else { 0 } | if missing_ok { 0 } else { 16 },
    )
}
pub(crate) fn reovim_check_marks_read() {
    let h = retired::io();
    // SAFETY: Main-thread read/write of `curbuf` marks-read flag.
    unsafe {
        if !read::<bool>(*CURBUF, h.marks_read)
            && reovim_get_shada_parameter(i32::from(b'\'')) > 0
            && !read::<Native>(*CURBUF, h.fullname).is_null()
        {
            reovim_shada_read_file(None, 2);
        }
        write(*CURBUF, h.marks_read, true);
    }
}
pub(crate) unsafe fn reovim_shada_read_string(data: ApiString, flags: i32) {
    if data.size != 0 && !data.data.is_null() {
        // SAFETY: `data` is a valid non-empty `ApiString` on the main thread.
        let bytes = unsafe { core::slice::from_raw_parts(data.data, data.size) };
        let mut file = ShadaFile::open_buffer(bytes);
        restore::reovim_shada_read(file.as_mut(), flags);
    }
}
fn reovim_shada_fread_len(fp: &mut File, buf: &mut [u8]) -> Status {
    let n = buf.len();
    let count = fp.read_into(buf);
    if count < 0 {
        report_semsg(
            msg(Message::ReadError),
            &[MsgArg::Str(uv_err_cstr(count as i32))],
        );
        Status::ReadError
    } else if count as usize != n {
        report_semsg(msg(Message::EarlyEof), &[MsgArg::Unsigned(n as u64)]);
        Status::NotShaDa
    } else {
        Status::Success
    }
}
fn reovim_shada_msgpack_read_uint64(fp: &mut File, allow_eof: bool) -> Result<u64, Status> {
    let pos = fp.bytes_read;
    let mut lead = [0u8; 1];
    let count = fp.read_into(&mut lead);
    if count < 0 {
        report_semsg(
            msg(Message::IntegerError),
            &[MsgArg::Str(uv_err_cstr(count as i32))],
        );
        return Err(Status::ReadError);
    }
    if count == 0 {
        if allow_eof && file_is_eof(fp) {
            return Err(Status::Finished);
        }
        report_semsg(msg(Message::MissingInteger), &[MsgArg::Unsigned(pos)]);
        return Err(Status::NotShaDa);
    }
    match decode_msgpack_uint_lead(lead[0]) {
        MsgpackUintLead::Inline(value) => Ok(value),
        MsgpackUintLead::ReadBytes(n) => {
            let mut bytes = [0u8; 8];
            let result = reovim_shada_fread_len(fp, &mut bytes[..n]);
            if result != Status::Success {
                return Err(result);
            }
            Ok(decode_msgpack_be_uint(&bytes[..n]))
        }
        MsgpackUintLead::Invalid => {
            report_semsg(msg(Message::InvalidInteger), &[MsgArg::Unsigned(pos)]);
            Err(Status::NotShaDa)
        }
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

    #[test]
    fn pack_msg_args_and_static_cstr_messages_are_safe() {
        let (_, n0) = pack_msg_args(&[]);
        assert_eq!(n0, 0);

        let args = [
            MsgArg::Str(c"main.shada"),
            MsgArg::Unsigned(42),
            MsgArg::Str(c"info"),
            MsgArg::Unsigned(7),
            MsgArg::Str(c"tail"),
            MsgArg::Unsigned(99),
        ];
        let (_, n) = pack_msg_args(&args);
        assert_eq!(n, 5);

        assert!(!msg(Message::ReadFile).to_bytes().is_empty());
        assert!(!retired::write_message(0).to_bytes().is_empty());
        assert!(!retired::parser_message(0).to_bytes().is_empty());
    }
}
