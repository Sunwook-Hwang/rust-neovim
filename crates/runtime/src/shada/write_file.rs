//! Publish ShaDa using a protected temporary file when merging into an existing file.
use super::*;
use crate::fileio::{c_modname as modname, c_vim_rename as vim_rename};
#[cfg(unix)]
use crate::filesystem::operations::os_fchown;
use crate::filesystem::{
    operations::{is_dir_bytes, mkdir_recurse, os_remove, tail_sep_offset},
    os_getperm,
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
        report_semsg(message(err), &[FormatArg::Str(temp), FormatArg::Str(file)]);
        return false;
    }
    let Some(info) = retired::file_info(file) else {
        report_semsg(message(Error::NotWritable), &[FormatArg::Str(file)]);
        return false;
    };
    #[cfg(unix)]
    {
        // SAFETY: `getuid`/`getgid` are POSIX queries with no pointer preconditions.
        let (uid, gid) = unsafe { (u64::from(getuid()), u64::from(getgid())) };
        if !info.is_writable_by_unix(uid, gid) {
            report_semsg(message(Error::NotWritable), &[FormatArg::Str(file)]);
            return false;
        }
        if uid == 0 && (info.uid != 0 || info.gid != gid) {
            let err = os_fchown(writer.fd, info.uid as u32, info.gid as u32);
            if err != 0 {
                report_semsg(
                    message(Error::Chown),
                    &[FormatArg::Str(temp), FormatArg::Str(uv_err_cstr(err))],
                );
                return false;
            }
        }
    }
    #[cfg(not(unix))]
    {
        let _ = writer;
        if info.directory {
            report_semsg(message(Error::NotWritable), &[FormatArg::Str(file)]);
            return false;
        }
    }
    // SAFETY: `temp` and `file` are valid NUL-terminated paths on the main thread.
    let renamed = unsafe {
        if vim_rename(temp.as_ptr().cast(), file.as_ptr().cast()) == -1 {
            false
        } else {
            os_remove(temp);
            true
        }
    };
    if !renamed {
        report_semsg(
            message(Error::Rename),
            &[FormatArg::Str(temp), FormatArg::Str(file)],
        );
        return false;
    }
    true
}
fn create_direct(file: &CStr) -> Option<ShadaFile> {
    let path = file.to_bytes();
    let parent = &path[..tail_sep_offset(path)];
    if !parent.is_empty()
        && !is_dir_bytes(parent)
        && let Err(error) =
            mkdir_recurse(&std::ffi::CString::new(parent).unwrap_or_default(), 0o700)
    {
        report_semsg(
            message(Error::MakeDir),
            &[
                FormatArg::Str(&error.failed),
                FormatArg::Str(uv_err_cstr(error.status)),
            ],
        );
        return None;
    }
    match ShadaFile::open(file, 2 | 32, 0o600) {
        Ok(fp) => Some(fp),
        Err(err) => {
            report_semsg(
                message(Error::Open),
                &[FormatArg::Str(file), FormatArg::Str(uv_err_cstr(err))],
            );
            None
        }
    }
}
fn create_temp(temp: &mut [u8], file: &CStr) -> Option<ShadaFile> {
    let mode = os_getperm(file);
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
                        &[FormatArg::Str(temp_cstr), FormatArg::Str(uv_err_cstr(err))],
                    );
                    return None;
                }
                let suffix = &mut temp[len - 1];
                if *suffix == b'z' {
                    report_semsg(message(Error::Exhausted), &[FormatArg::Str(file)]);
                    return None;
                }
                *suffix += 1;
            }
        }
    }
}
pub(super) fn reovim_shada_write_file(name: Option<&CStr>, force: bool, part: &mut [u8]) -> i32 {
    let Some(file) = reovim_shada_filename(name) else {
        return 0;
    };
    let mut reader: Option<ShadaFile> = None;
    let mut temp: Option<Vec<u8>> = None;
    if !force {
        match ShadaFile::open(file.as_c_str(), 1, 0) {
            Ok(fp) => {
                reader = Some(fp);
                // SAFETY: `file` is a valid NUL-terminated path on the main thread; `modname` returns
                // null or an `xmalloc`-allocated NUL-terminated path which we copy and free.
                temp = unsafe {
                    let raw = modname(file.as_ptr().cast(), c".tmp.a".as_ptr().cast(), false);
                    if raw.is_null() {
                        None
                    } else {
                        let bytes = CStr::from_ptr(raw.cast()).to_bytes_with_nul().to_vec();
                        xfree(raw.cast());
                        Some(bytes)
                    }
                };
            }
            Err(err) if err != retired::io().missing => {
                report_semsg(
                    message(Error::Read),
                    &[
                        FormatArg::Str(file.as_c_str()),
                        FormatArg::Str(uv_err_cstr(err)),
                    ],
                );
            }
            Err(_) => {}
        }
    }
    let writer = match temp.as_deref_mut() {
        Some(temp_path) => create_temp(temp_path, file.as_c_str()),
        None => create_direct(file.as_c_str()),
    };
    let Some(mut writer) = writer else {
        return 0;
    };
    report_verbose(message(Error::Writing), &[FormatArg::Str(file.as_c_str())]);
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
        if !publish(writer.as_ref(), temp_cstr, file.as_c_str(), status) {
            report_semsg(
                message(Error::Retained),
                &[FormatArg::Str(temp_cstr), FormatArg::Str(file.as_c_str())],
            );
        }
    }
    1
}
