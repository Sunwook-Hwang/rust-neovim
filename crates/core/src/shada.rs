//! ShaDa file selection, reads and MessagePack entry framing.
mod emit;
mod history;
mod merge;
mod pack;
mod parse;
mod restore;
mod snapshots;
mod write_file;

pub(crate) unsafe fn write_file(path: *const c_char, nomerge: bool) -> i32 {
    unsafe {
        let mut part = vec![0u8; reovim_shada_io.maxpath + 1];
        write_file::reovim_shada_write_file(path.cast(), nomerge, part.as_mut_ptr())
    }
}
use crate::{
    allocation::{xfree, xmemdupz, xstrdup},
    decoration::ApiString,
    event::loop_state::{read, write},
};
use core::{
    ffi::{CStr, c_char, c_void},
    mem::MaybeUninit,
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
#[repr(C)]
struct Host {
    maxpath: usize,
    marks_read: usize,
    fullname: usize,
    missing: i32,
    message: unsafe extern "C" fn(i32) -> *const c_char,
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

unsafe extern "C" {
    static reovim_shada_io: Host;
    static mut p_shada: *mut u8;
    static mut p_shadafile: *mut u8;
    static mut p_verbose: i64;
    static mut p_fs: i32;
    static mut curbuf: Native;
    static mut NameBuff: u8;
    fn atoi(p: *const u8) -> i32;
    fn stdpaths_user_state_subpath(name: *const c_char, seps: usize, escape: bool) -> *mut c_char;
    fn concat_fnames_realloc(left: *mut u8, right: *const u8, sep: bool) -> *mut u8;
    fn expand_env(src: *const c_char, dst: *mut c_char, size: i32) -> usize;
    fn copy_option_part(option: *mut *mut u8, buf: *mut u8, size: usize, seps: *const u8) -> usize;
    fn home_replace_save(buf: Native, name: *const u8) -> *mut u8;
    fn home_replace(buf: Native, name: *const u8, dst: *mut u8, size: usize, one: bool) -> usize;
    fn mb_strnicmp(s1: *const u8, s2: *const u8, n: usize) -> i32;
    fn file_open(file: *mut File, path: *const u8, flags: i32, mode: i32) -> i32;
    fn file_open_buffer(file: *mut File, data: *mut u8, len: usize);
    fn file_close(file: *mut File, fsync: bool) -> i32;
    fn file_read(file: *mut File, buf: *mut u8, n: usize) -> isize;
    fn file_skip(file: *mut File, n: usize) -> isize;
    fn uv_strerror(err: i32) -> *const u8;
    fn verbose_enter();
    fn verbose_leave();
}
use crate::message::{FormatArg, semsg_fmt, smsg_fmt};
unsafe fn msg(id: Message) -> *const c_char {
    unsafe { (reovim_shada_io.message)(id as i32) }
}
unsafe fn eof(fp: *mut File) -> bool {
    unsafe { (*fp).eof && (*fp).read_pos == (*fp).write_pos }
}
#[unsafe(no_mangle)]
unsafe extern "C" fn reovim_find_shada_parameter(kind: i32) -> *mut u8 {
    unsafe {
        let mut p = p_shada;
        while *p != 0 {
            if i32::from(*p) == kind {
                return p.add(1);
            }
            if *p == b'n' {
                break;
            }
            while *p != 0 && *p != b',' {
                p = p.add(1);
            }
            if *p == 0 {
                break;
            }
            p = p.add(1);
        }
        ptr::null_mut()
    }
}
#[unsafe(no_mangle)]
unsafe extern "C" fn reovim_get_shada_parameter(kind: i32) -> i32 {
    unsafe {
        let p = reovim_find_shada_parameter(kind);
        if !p.is_null() && (*p).is_ascii_digit() {
            atoi(p)
        } else {
            -1
        }
    }
}
static mut DEFAULT_FILE: *mut u8 = ptr::null_mut();
#[unsafe(no_mangle)]
unsafe extern "C" fn reovim_shada_get_default_file() -> *const u8 {
    unsafe {
        if DEFAULT_FILE.is_null() {
            let dir = stdpaths_user_state_subpath(c"shada".as_ptr(), 0, false);
            DEFAULT_FILE = concat_fnames_realloc(dir.cast(), c"main.shada".as_ptr().cast(), true);
        }
        DEFAULT_FILE
    }
}
#[unsafe(no_mangle)]
unsafe extern "C" fn reovim_shada_filename(mut name: *const u8) -> *mut u8 {
    unsafe {
        if name.is_null() || *name == 0 {
            if !p_shadafile.is_null() && *p_shadafile != 0 {
                if CStr::from_ptr(p_shadafile.cast()) == c"NONE" {
                    return ptr::null_mut();
                }
                name = p_shadafile;
            } else {
                name = reovim_find_shada_parameter(i32::from(b'n'));
                if name.is_null() || *name == 0 {
                    name = reovim_shada_get_default_file();
                }
                let tmp = &raw mut NameBuff;
                let len = expand_env(name.cast(), tmp.cast(), reovim_shada_io.maxpath as i32);
                return xmemdupz(tmp.cast(), len).cast();
            }
        }
        xstrdup(name)
    }
}
#[unsafe(no_mangle)]
unsafe extern "C" fn reovim_shada_removable(name: *const u8, part: *mut u8) -> bool {
    unsafe {
        let max = reovim_shada_io.maxpath;
        let expanded = home_replace_save(ptr::null_mut(), name);
        let mut p = p_shada;
        let mut found = false;
        while *p != 0 {
            copy_option_part(&raw mut p, part, max + 1, c", ".as_ptr().cast());
            if *part == b'r' {
                let tmp = &raw mut NameBuff;
                home_replace(ptr::null_mut(), part.add(1), tmp, max, true);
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
#[unsafe(no_mangle)]
unsafe extern "C" fn reovim_shada_sd_reader_skip(fp: *mut File, n: usize) -> Status {
    unsafe {
        let count = file_skip(fp, n);
        if count < 0 {
            semsg_fmt(
                msg(Message::SkipError).cast(),
                &[FormatArg::Str(uv_strerror(count as i32))],
            );
            return Status::ReadError;
        }
        if count as usize != n {
            if eof(fp) {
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
#[unsafe(no_mangle)]
unsafe extern "C" fn reovim_shada_close_file(fp: *mut File) {
    unsafe {
        let error = file_close(fp, p_fs != 0);
        if error != 0 {
            semsg_fmt(
                msg(Message::CloseError).cast(),
                &[FormatArg::Str(uv_strerror(error))],
            );
        }
    }
}
#[unsafe(no_mangle)]
unsafe extern "C" fn reovim_shada_read_file(name: *const u8, flags: i32) -> i32 {
    unsafe {
        let path = reovim_shada_filename(name);
        if path.is_null() {
            return 0;
        }
        let mut file = MaybeUninit::uninit();
        let fp = file.as_mut_ptr();
        let err = file_open(fp, path, 1, 0);
        if p_verbose > 1 {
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
                    FormatArg::Str(path),
                    FormatArg::Str(suffix(flags & 1 != 0, Message::Info)),
                    FormatArg::Str(suffix(flags & 2 != 0, Message::Marks)),
                    FormatArg::Str(suffix(flags & 8 != 0, Message::Oldfiles)),
                    FormatArg::Str(suffix(err != 0, Message::Failed)),
                ],
            );
            verbose_leave();
        }
        if err != 0 && (err != reovim_shada_io.missing || flags & 16 != 0) {
            semsg_fmt(
                msg(Message::OpenError).cast(),
                &[FormatArg::Str(path), FormatArg::Str(uv_strerror(err))],
            );
        }
        xfree(path.cast());
        if err != 0 {
            return 0;
        }
        restore::reovim_shada_read(fp, flags);
        reovim_shada_close_file(fp);
        1
    }
}
#[unsafe(no_mangle)]
unsafe extern "C" fn reovim_shada_read_marks() -> i32 {
    unsafe { reovim_shada_read_file(ptr::null(), 2) }
}
#[unsafe(no_mangle)]
unsafe extern "C" fn reovim_shada_read_everything(
    path: *const u8,
    force: bool,
    missing_ok: bool,
) -> i32 {
    unsafe {
        reovim_shada_read_file(
            path,
            1 | 2 | 8 | if force { 4 } else { 0 } | if missing_ok { 0 } else { 16 },
        )
    }
}
#[unsafe(no_mangle)]
pub(crate) unsafe extern "C" fn reovim_check_marks_read() {
    unsafe {
        let h = &reovim_shada_io;
        if !read::<bool>(curbuf, h.marks_read)
            && reovim_get_shada_parameter(i32::from(b'\'')) > 0
            && !read::<Native>(curbuf, h.fullname).is_null()
        {
            reovim_shada_read_marks();
        }
        write(curbuf, h.marks_read, true);
    }
}
#[unsafe(no_mangle)]
unsafe extern "C" fn reovim_shada_read_string(data: ApiString, flags: i32) {
    unsafe {
        if data.size != 0 {
            let mut file = MaybeUninit::uninit();
            let fp = file.as_mut_ptr();
            file_open_buffer(fp, data.data, data.size);
            restore::reovim_shada_read(fp, flags);
            reovim_shada_close_file(fp);
        }
    }
}
#[unsafe(no_mangle)]
extern "C" fn reovim_shada_vim_be64toh(input: u64) -> u64 {
    u64::from_be(input)
}
#[unsafe(no_mangle)]
unsafe extern "C" fn reovim_shada_fread_len(fp: *mut File, buf: *mut u8, n: usize) -> Status {
    unsafe {
        let count = file_read(fp, buf, n);
        if count < 0 {
            semsg_fmt(
                msg(Message::ReadError).cast(),
                &[FormatArg::Str(uv_strerror(count as i32))],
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
#[unsafe(no_mangle)]
unsafe extern "C" fn reovim_shada_msgpack_read_uint64(
    fp: *mut File,
    allow_eof: bool,
    out: *mut u64,
) -> Status {
    unsafe {
        let pos = (*fp).bytes_read;
        let mut lead = 0u8;
        let count = file_read(fp, &raw mut lead, 1);
        if count < 0 {
            semsg_fmt(
                msg(Message::IntegerError).cast(),
                &[FormatArg::Str(uv_strerror(count as i32))],
            );
            return Status::ReadError;
        }
        if count == 0 {
            if allow_eof && eof(fp) {
                return Status::Finished;
            }
            semsg_fmt(
                msg(Message::MissingInteger).cast(),
                &[FormatArg::Unsigned(pos)],
            );
            return Status::NotShaDa;
        }
        match lead {
            0..=127 => *out = u64::from(lead),
            0xcc..=0xcf => {
                let n = 1usize << (lead - 0xcc);
                let mut bytes = [0u8; 8];
                let result = reovim_shada_fread_len(fp, bytes.as_mut_ptr().add(8 - n), n);
                if result != Status::Success {
                    return result;
                }
                *out = reovim_shada_vim_be64toh(u64::from_ne_bytes(bytes));
            }
            _ => {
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
