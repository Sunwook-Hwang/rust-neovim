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
fn message(e: Error) -> &'static CStr {
    retired::write_message(e as i32)
}
fn publish(writer: &File, temp: &CStr, file: &CStr, status: i32) -> bool {
    if status != 0 {
        let err = if status == 1 {
            Error::NotShada
        } else {
            Error::Write
        };
        report_semsg(message(err), &[MsgArg::Str(temp), MsgArg::Str(file)]);
        return false;
    }
    let Some(info) = retired::file_info(file) else {
        report_semsg(message(Error::NotWritable), &[MsgArg::Str(file)]);
        return false;
    };
    #[cfg(unix)]
    {
        // SAFETY: `getuid`/`getgid` are POSIX queries with no pointer preconditions.
        let (uid, gid) = unsafe { (u64::from(getuid()), u64::from(getgid())) };
        if !info.is_writable_by_unix(uid, gid) {
            report_semsg(message(Error::NotWritable), &[MsgArg::Str(file)]);
            return false;
        }
        if uid == 0 && (info.uid != 0 || info.gid != gid) {
            // SAFETY: `writer.fd` is an open file descriptor.
            let err = unsafe { os_fchown(writer.fd, info.uid as u32, info.gid as u32) };
            if err != 0 {
                report_semsg(
                    message(Error::Chown),
                    &[MsgArg::Str(temp), MsgArg::Str(uv_err_cstr(err))],
                );
                return false;
            }
        }
    }
    #[cfg(not(unix))]
    {
        let _ = writer;
        if info.directory {
            report_semsg(message(Error::NotWritable), &[MsgArg::Str(file)]);
            return false;
        }
    }
    // SAFETY: `temp` and `file` are valid NUL-terminated paths on the main thread.
    let renamed = unsafe {
        if vim_rename(temp.as_ptr().cast(), file.as_ptr().cast()) == -1 {
            false
        } else {
            os_remove(temp.as_ptr().cast());
            true
        }
    };
    if !renamed {
        report_semsg(
            message(Error::Rename),
            &[MsgArg::Str(temp), MsgArg::Str(file)],
        );
        return false;
    }
    true
}
fn create_direct(file: &mut OwnedCPath) -> Option<ShadaFile> {
    // SAFETY: `file` is a valid mutable NUL-terminated path buffer on the main thread.
    let mkdir_err: Option<(OwnedCPath, i32)> = unsafe {
        let file_ptr = file.as_mut_ptr();
        let tail = path_tail_with_sep(file_ptr);
        let mut out = None;
        if tail != file_ptr {
            let saved = *tail;
            *tail = 0;
            if !os_isdir(file_ptr) {
                let mut failed = ptr::null_mut();
                let err = os_mkdir_recurse(file_ptr, 0o700, &raw mut failed, ptr::null_mut());
                if err != 0 {
                    out = OwnedCPath::new(failed.cast()).map(|p| (p, err));
                }
            }
            *tail = saved;
        }
        out
    };
    if let Some((failed, err)) = mkdir_err {
        report_semsg(
            message(Error::MakeDir),
            &[MsgArg::Str(failed.as_cstr()), MsgArg::Str(uv_err_cstr(err))],
        );
        return None;
    }
    match ShadaFile::open(file.as_cstr(), 2 | 32, 0o600) {
        Ok(fp) => Some(fp),
        Err(err) => {
            report_semsg(
                message(Error::Open),
                &[MsgArg::Str(file.as_cstr()), MsgArg::Str(uv_err_cstr(err))],
            );
            None
        }
    }
}
fn create_temp(temp: &mut [u8], file: &CStr) -> Option<ShadaFile> {
    // SAFETY: `file` is a valid NUL-terminated path buffer.
    let mode = unsafe { os_getperm(file.as_ptr().cast()) };
    let mode = if mode < 0 {
        0o600
    } else {
        (mode & 0o777) | 0o600
    };
    let len = temp.len().saturating_sub(1);
    debug_assert!(len > 0);
    loop {
        let temp_cstr = CStr::from_bytes_with_nul(temp).expect("temp path stays NUL-terminated");
        match ShadaFile::open(temp_cstr, 16 | 8, mode) {
            Ok(fp) => return Some(fp),
            Err(err) => {
                if err != retired::UV_EEXIST && err != retired::UV_ELOOP {
                    report_semsg(
                        message(Error::TempOpen),
                        &[MsgArg::Str(temp_cstr), MsgArg::Str(uv_err_cstr(err))],
                    );
                    return None;
                }
                let suffix = &mut temp[len - 1];
                if *suffix == b'z' {
                    report_semsg(message(Error::Exhausted), &[MsgArg::Str(file)]);
                    return None;
                }
                *suffix += 1;
            }
        }
    }
}
pub(super) fn reovim_shada_write_file(name: Option<&CStr>, force: bool, part: &mut [u8]) -> i32 {
    let Some(mut file) = reovim_shada_filename(name) else {
        return 0;
    };
    let mut reader: Option<ShadaFile> = None;
    let mut temp: Option<Vec<u8>> = None;
    if !force {
        match ShadaFile::open(file.as_cstr(), 1, 0) {
            Ok(fp) => {
                reader = Some(fp);
                // SAFETY: `file` is a valid NUL-terminated path on the main thread.
                let owned_temp = OwnedCPath::new(unsafe {
                    modname(file.as_ptr(), c".tmp.a".as_ptr().cast(), false)
                });
                temp = owned_temp.map(|p| p.as_cstr().to_bytes_with_nul().to_vec());
            }
            Err(err) if err != retired::io().missing => {
                report_semsg(
                    message(Error::Read),
                    &[MsgArg::Str(file.as_cstr()), MsgArg::Str(uv_err_cstr(err))],
                );
            }
            Err(_) => {}
        }
    }
    let writer = match temp.as_deref_mut() {
        Some(temp_path) => create_temp(temp_path, file.as_cstr()),
        None => create_direct(&mut file),
    };
    let Some(mut writer) = writer else {
        return 0;
    };
    report_verbose(message(Error::Writing), &[MsgArg::Str(file.as_cstr())]);
    let reader_ref = if temp.is_some() {
        reader.as_mut().map(ShadaFile::as_mut)
    } else {
        None
    };
    let status = super::emit::reovim_shada_write(writer.as_mut(), reader_ref, part);
    drop(reader);
    if let Some(ref temp_bytes) = temp {
        let temp_cstr =
            CStr::from_bytes_with_nul(temp_bytes).expect("temp path stays NUL-terminated");
        if !publish(writer.as_ref(), temp_cstr, file.as_cstr(), status) {
            report_semsg(
                message(Error::Retained),
                &[MsgArg::Str(temp_cstr), MsgArg::Str(file.as_cstr())],
            );
        }
    }
    1
}
