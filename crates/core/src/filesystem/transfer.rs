//! Filesystem-preserving rename, including same-inode and cross-device moves.
use super::{
    Query,
    attributes::{reovim_os_free_acl, reovim_os_get_acl, reovim_os_set_acl},
    metadata,
    operations::{reovim_os_copy, reovim_os_remove, reovim_os_rename},
};
use crate::{paths::NativePathHost, text::length};
use core::{ffi::CStr, ptr};
use std::io::Write;

#[repr(C)]
pub(crate) struct TransferHost {
    paths: *const NativePathHost,
    maxpath: usize,
    copy_exclusive: i32,
    mode_type: u64,
    mode_link: u64,
    read_link: Option<unsafe extern "C" fn(*const u8, *mut u8, usize) -> isize>,
    make_link: Option<unsafe extern "C" fn(*const u8, *const u8) -> i32>,
    ignore_case: *const i32,
}

impl TransferHost {
    #[unsafe(export_name = "reovim_fileio_rename_tmp")]
    unsafe extern "C" fn rename_tmp(&self, from: *const u8, to: *const u8) -> i32 {
        unsafe {
            let n = length(from);
            if n >= self.maxpath - 5 {
                return -1;
            }
            let mut tmp = vec![0u8; self.maxpath + 1];
            let start = tmp.as_mut_ptr();
            ptr::copy_nonoverlapping(from, start, n + 1);
            for number in 123..99999 {
                let tail = (*self.paths).tail(start).offset_from(start) as usize;
                let mut end = &mut tmp[tail..];
                write!(end, "{number}\0").expect("source length leaves room for temporary suffix");
                if metadata(Query::Path(start)).is_ok() {
                    continue;
                }
                if reovim_os_rename(from, start) == 0 {
                    return -1;
                }
                if reovim_os_rename(start, to) != 0 {
                    return 0;
                }
                reovim_os_rename(start, from);
                return -1;
            }
            -1
        }
    }

    #[unsafe(export_name = "reovim_fileio_rename")]
    unsafe extern "C" fn rename(&self, from: *const u8, to: *const u8) -> i32 {
        unsafe {
            let paths = &*self.paths;
            let mut use_tmp = false;
            if paths.fnamecmp(from, to) == 0 {
                if *self.ignore_case == 0
                    || CStr::from_ptr(paths.tail(from).cast())
                        == CStr::from_ptr(paths.tail(to).cast())
                {
                    return 0;
                }
                use_tmp = true;
            }
            let Ok(src) = metadata(Query::Path(from)) else {
                return -1;
            };
            if metadata(Query::Path(to)).is_ok_and(|dst| dst.id() == src.id()) {
                use_tmp = true;
            }
            if use_tmp {
                return self.rename_tmp(from, to);
            }
            reovim_os_remove(to);
            if reovim_os_rename(from, to) != 0 {
                return 0;
            }
            if self.copy(from, to) == 0 {
                return -1;
            }
            if metadata(Query::Path(from)).is_ok() {
                reovim_os_remove(from);
            }
            0
        }
    }

    #[unsafe(export_name = "reovim_fileio_copy")]
    unsafe extern "C" fn copy(&self, from: *const u8, to: *const u8) -> i32 {
        unsafe {
            if let (Some(read_link), Some(make_link)) = (self.read_link, self.make_link)
                && metadata(Query::Link(from))
                    .is_ok_and(|stat| stat.mode & self.mode_type == self.mode_link)
            {
                let mut link = vec![0u8; self.maxpath + 1];
                let n = read_link(from, link.as_mut_ptr(), self.maxpath);
                if n <= 0 {
                    return 0;
                }
                link[n as usize] = 0;
                return i32::from(make_link(link.as_ptr(), to) == 0);
            }
            let acl = reovim_os_get_acl(from);
            let copied = reovim_os_copy(from, to, self.copy_exclusive) == 0;
            if copied {
                reovim_os_set_acl(to, acl);
            }
            reovim_os_free_acl(acl);
            i32::from(copied)
        }
    }
}
