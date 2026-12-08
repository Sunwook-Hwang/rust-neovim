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

impl Info {
    /// Pure Safe Rust Unix writability check for an existing ShaDa target file.
    pub(super) fn is_writable_by_unix(&self, uid: u64, gid: u64) -> bool {
        if self.directory {
            return false;
        }
        if uid == 0 {
            return true;
        }
        let perm = if self.uid == uid {
            0o200
        } else if self.gid == gid {
            0o020
        } else {
            0o002
        };
        self.mode & perm != 0
    }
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
    retired::write_message(e as i32)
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
        let Some(info) = retired::file_info(file) else {
            semsg_fmt(message(Error::NotWritable).cast(), &[FormatArg::Str(file)]);
            return false;
        };
        #[cfg(unix)]
        {
            let uid = u64::from(getuid());
            let gid = u64::from(getgid());
            if !info.is_writable_by_unix(uid, gid) {
                semsg_fmt(message(Error::NotWritable).cast(), &[FormatArg::Str(file)]);
                return false;
            }
            if uid == 0 && (info.uid != 0 || info.gid != gid) {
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
        {
            let _ = writer;
            if info.directory {
                semsg_fmt(message(Error::NotWritable).cast(), &[FormatArg::Str(file)]);
                return false;
            }
        }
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
unsafe fn create_direct(file: *mut u8) -> Option<ShadaFile> {
    // SAFETY: `file` is a valid mutable NUL-terminated path buffer on the main thread.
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
                    return None;
                }
            }
            *tail = saved;
        }
        match ShadaFile::open(file, 2 | 32, 0o600) {
            Ok(fp) => Some(fp),
            Err(err) => {
                semsg_fmt(
                    message(Error::Open).cast(),
                    &[
                        FormatArg::Str(file),
                        FormatArg::Str(UvError(err).message_ptr()),
                    ],
                );
                None
            }
        }
    }
}
unsafe fn create_temp(temp: *mut u8, file: *const u8) -> Option<ShadaFile> {
    // SAFETY: `temp` and `file` are valid NUL-terminated path buffers; `temp` ends with `.tmp.a`.
    unsafe {
        let mode = os_getperm(file);
        let mode = if mode < 0 {
            0o600
        } else {
            (mode & 0o777) | 0o600
        };
        let suffix = temp.add(CStr::from_ptr(temp.cast()).count_bytes() - 1);
        loop {
            match ShadaFile::open(temp, 16 | 8, mode) {
                Ok(fp) => return Some(fp),
                Err(err) => {
                    if err != retired::UV_EEXIST && err != retired::UV_ELOOP {
                        semsg_fmt(
                            message(Error::TempOpen).cast(),
                            &[
                                FormatArg::Str(temp),
                                FormatArg::Str(UvError(err).message_ptr()),
                            ],
                        );
                        return None;
                    }
                    if *suffix == b'z' {
                        semsg_fmt(message(Error::Exhausted).cast(), &[FormatArg::Str(file)]);
                        return None;
                    }
                    *suffix += 1;
                }
            }
        }
    }
}
pub(super) unsafe extern "C" fn reovim_shada_write_file(
    name: *const u8,
    force: bool,
    part: *mut u8,
) -> i32 {
    // SAFETY: `name` is null or a NUL-terminated path and `part` is a scratch buffer on the main thread.
    unsafe {
        let Some(mut file) = OwnedCPath::new(reovim_shada_filename(name)) else {
            return 0;
        };
        let mut reader: Option<ShadaFile> = None;
        let mut temp: Option<OwnedCPath> = None;
        if !force {
            match ShadaFile::open(file.as_ptr(), 1, 0) {
                Ok(fp) => {
                    reader = Some(fp);
                    temp =
                        OwnedCPath::new(modname(file.as_ptr(), c".tmp.a".as_ptr().cast(), false));
                }
                Err(err) if err != retired::io().missing => {
                    semsg_fmt(
                        message(Error::Read).cast(),
                        &[
                            FormatArg::Str(file.as_ptr()),
                            FormatArg::Str(UvError(err).message_ptr()),
                        ],
                    );
                }
                Err(_) => {}
            }
        }
        let writer = match temp.as_mut() {
            Some(temp_path) => create_temp(temp_path.as_mut_ptr(), file.as_ptr()),
            None => create_direct(file.as_mut_ptr()),
        };
        let Some(mut writer) = writer else {
            return 0;
        };
        if *P_VERBOSE > 1 {
            verbose_enter();
            smsg_fmt(
                0,
                message(Error::Writing).cast(),
                &[FormatArg::Str(file.as_ptr())],
            );
            verbose_leave();
        }
        let reader_ptr = if temp.is_some() {
            reader
                .as_mut()
                .map_or(ptr::null_mut(), ShadaFile::as_mut_ptr)
        } else {
            ptr::null_mut()
        };
        let status = super::emit::reovim_shada_write(writer.as_mut_ptr(), reader_ptr, part);
        drop(reader);
        if let Some(ref temp_path) = temp
            && !publish(
                writer.as_mut_ptr(),
                temp_path.as_ptr(),
                file.as_ptr(),
                status,
            )
        {
            semsg_fmt(
                message(Error::Retained).cast(),
                &[
                    FormatArg::Str(temp_path.as_ptr()),
                    FormatArg::Str(file.as_ptr()),
                ],
            );
        }
        1
    }
}
