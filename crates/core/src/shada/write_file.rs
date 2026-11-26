//! Publish ShaDa using a protected temporary file when merging into an existing file.
use super::*;
use crate::fileio::{c_modname as modname, c_vim_rename as vim_rename};
#[cfg(unix)]
use crate::filesystem::operations::os_fchown;
use crate::{
    filesystem::{
        operations::{os_mkdir_recurse, os_remove},
        os_getperm, os_isdir,
    },
    paths::path_tail_with_sep,
};
#[repr(C)]
pub(super) struct Info {
    pub(super) mode: u64,
    pub(super) uid: u64,
    pub(super) gid: u64,
    pub(super) directory: bool,
}
#[repr(i32)]
enum Error {
    Read,
    Exhausted,
    TempOpen,
    MakeDir,
    Open,
    Writing,
    NotWritable,
    Chown,
    Rename,
    NotShada,
    Write,
    Retained,
}
#[cfg(unix)]
use crate::ffi::libc_ext::{getgid, getuid};
fn message(e: Error) -> *const c_char {
    unsafe { retired::write_message(e as i32) }
}
unsafe fn publish(writer: *mut File, temp: *const u8, file: *const u8, status: i32) -> bool {
    unsafe {
        if status != 0 {
            semsg_fmt(
                message(if status == 1 {
                    Error::NotShada
                } else {
                    Error::Write
                })
                .cast(),
                &[FormatArg::Str(temp), FormatArg::Str(file)],
            );
            return false;
        }
        let mut info = MaybeUninit::uninit();
        if !retired::file_info(file, info.as_mut_ptr()) {
            semsg_fmt(message(Error::NotWritable).cast(), &[FormatArg::Str(file)]);
            return false;
        }
        let info = info.assume_init();
        if info.directory {
            semsg_fmt(message(Error::NotWritable).cast(), &[FormatArg::Str(file)]);
            return false;
        }
        #[cfg(unix)]
        {
            let uid = u64::from(getuid());
            let gid = u64::from(getgid());
            if uid != 0 {
                let perm = if info.uid == uid {
                    0o200
                } else if info.gid == gid {
                    0o020
                } else {
                    0o002
                };
                if info.mode & perm == 0 {
                    semsg_fmt(message(Error::NotWritable).cast(), &[FormatArg::Str(file)]);
                    return false;
                }
            } else if info.uid != 0 || info.gid != gid {
                let err = os_fchown((*writer).fd, info.uid as u32, info.gid as u32);
                if err != 0 {
                    semsg_fmt(
                        message(Error::Chown).cast(),
                        &[
                            FormatArg::Str(temp),
                            FormatArg::Str(UvError(err).message_ptr()),
                        ],
                    );
                    return false;
                }
            }
        }
        #[cfg(not(unix))]
        let _ = writer;
        if vim_rename(temp, file) == -1 {
            semsg_fmt(
                message(Error::Rename).cast(),
                &[FormatArg::Str(temp), FormatArg::Str(file)],
            );
            return false;
        }
        os_remove(temp);
        true
    }
}
unsafe fn create_direct(fp: *mut File, file: *mut u8) -> bool {
    unsafe {
        let tail = path_tail_with_sep(file);
        if tail != file {
            let saved = *tail;
            *tail = 0;
            if !os_isdir(file) {
                let mut failed = ptr::null_mut();
                let err = os_mkdir_recurse(file, 0o700, &raw mut failed, ptr::null_mut());
                if err != 0 {
                    semsg_fmt(
                        message(Error::MakeDir).cast(),
                        &[
                            FormatArg::Str(failed.cast()),
                            FormatArg::Str(UvError(err).message_ptr()),
                        ],
                    );
                    xfree(failed.cast());
                    *tail = saved;
                    return false;
                }
            }
            *tail = saved;
        }
        let err = file_open(fp.cast(), file, 2 | 32, 0o600);
        if err != 0 {
            semsg_fmt(
                message(Error::Open).cast(),
                &[
                    FormatArg::Str(file),
                    FormatArg::Str(UvError(err).message_ptr()),
                ],
            );
        }
        err == 0
    }
}
unsafe fn create_temp(fp: *mut File, temp: *mut u8, file: *const u8) -> bool {
    unsafe {
        let mode = os_getperm(file);
        let mode = if mode < 0 {
            0o600
        } else {
            (mode & 0o777) | 0o600
        };
        let suffix = temp.add(CStr::from_ptr(temp.cast()).count_bytes() - 1);
        loop {
            let err = file_open(fp.cast(), temp, 16 | 8, mode);
            if err == 0 {
                return true;
            }
            if err != retired::UV_EEXIST && err != retired::UV_ELOOP {
                semsg_fmt(
                    message(Error::TempOpen).cast(),
                    &[
                        FormatArg::Str(temp),
                        FormatArg::Str(UvError(err).message_ptr()),
                    ],
                );
                return false;
            }
            if *suffix == b'z' {
                semsg_fmt(message(Error::Exhausted).cast(), &[FormatArg::Str(file)]);
                return false;
            }
            *suffix += 1;
        }
    }
}
pub(super) unsafe extern "C" fn reovim_shada_write_file(
    name: *const u8,
    force: bool,
    part: *mut u8,
) -> i32 {
    unsafe {
        let file = reovim_shada_filename(name);
        if file.is_null() {
            return 0;
        }
        let mut reader = MaybeUninit::<File>::uninit();
        let mut writer = MaybeUninit::<File>::uninit();
        let mut temp = ptr::null_mut();
        let mut reader_open = false;
        if !force {
            let err = file_open(reader.as_mut_ptr().cast(), file, 1, 0);
            if err == 0 {
                reader_open = true;
                temp = modname(file, c".tmp.a".as_ptr().cast(), false);
            } else if err != retired::io().missing {
                semsg_fmt(
                    message(Error::Read).cast(),
                    &[
                        FormatArg::Str(file),
                        FormatArg::Str(UvError(err).message_ptr()),
                    ],
                );
            }
        }
        let opened = if temp.is_null() {
            create_direct(writer.as_mut_ptr(), file)
        } else {
            create_temp(writer.as_mut_ptr(), temp, file)
        };
        if opened {
            if *P_VERBOSE > 1 {
                verbose_enter();
                smsg_fmt(0, message(Error::Writing).cast(), &[FormatArg::Str(file)]);
                verbose_leave();
            }
            let merging = !temp.is_null();
            let status = super::emit::reovim_shada_write(
                writer.as_mut_ptr(),
                if merging {
                    reader.as_mut_ptr()
                } else {
                    ptr::null_mut()
                },
                part,
            );
            if reader_open {
                reovim_shada_close_file(reader.as_mut_ptr());
            }
            if merging && !publish(writer.as_mut_ptr(), temp, file, status) {
                semsg_fmt(
                    message(Error::Retained).cast(),
                    &[FormatArg::Str(temp), FormatArg::Str(file)],
                );
            }
            reovim_shada_close_file(writer.as_mut_ptr());
        } else if reader_open {
            reovim_shada_close_file(reader.as_mut_ptr());
        }
        xfree(temp.cast());
        xfree(file.cast());
        i32::from(opened)
    }
}
