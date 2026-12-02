//! Buffer file input, filesystem utilities and binary stream formats.
mod encoding {
    use crate::{
        allocation::{AllocationHost, reovim_xfree},
        text::length,
        value::mbyte::reovim_enc_canonize,
    };
    use core::ptr;
    pub use reovim_storage::fileio_encoding::*;

    pub(crate) unsafe extern "C" fn reovim_fileio_prep_exarg(
        e: *mut crate::value::abi_types::Exarg,
        enc: *const u8,
        format: u8,
        bad: i32,
        binary: bool,
        alloc: *const AllocationHost,
    ) {
        unsafe {
            let n = length(enc);
            let cmd = crate::allocation::reovim_xmalloc(n + 15, alloc).cast::<u8>();
            (*e).cmd = cmd;
            ptr::copy_nonoverlapping(b"e ++enc=".as_ptr(), cmd, 8);
            ptr::copy_nonoverlapping(enc, cmd.add(8), n + 1);
            (*e).force_enc = 8;
            (*e).bad_char = bad;
            (*e).force_ff = i32::from(format);
            (*e).force_bin = if binary { 1 } else { 2 };
            (*e).read_edit = 0;
            (*e).forceit = 0;
        }
    }

    pub(super) unsafe extern "C-unwind" fn reovim_fileio_set_options(
        set: bool,
        e: *mut crate::value::abi_types::Exarg,
        h: &crate::options::OptionHost,
    ) {
        use crate::options::{
            field, reovim_default_fileformat, reovim_get_fileformat_force, reovim_set_fileformat,
            reovim_set_options_bin,
        };
        // SAFETY: Caller passes valid `OptionHost` and nullable `Exarg` pointer.
        unsafe {
            let w = &*h.windows();
            if set {
                if !e.is_null() && (*e).force_ff != 0 {
                    reovim_set_fileformat(
                        reovim_get_fileformat_force(*w.current_buf(), e.cast(), h),
                        2,
                        h,
                    );
                } else if **h.fileformats() != 0 {
                    reovim_set_fileformat(reovim_default_fileformat(h), 2, h);
                }
            }
            if !e.is_null() && (*e).force_bin != 0 {
                let option = field::<i32>(*w.current_buf(), crate::options::BUFFER_BINARY);
                let old = *option;
                *option = i32::from((*e).force_bin == 1);
                reovim_set_options_bin(old, *option, 2, h);
            }
        }
    }

    pub(super) unsafe extern "C-unwind" fn reovim_fileio_set_encoding(
        e: *mut crate::value::abi_types::Exarg,
        id: i32,
        h: &crate::options::OptionHost,
        alloc: *const AllocationHost,
    ) {
        use crate::options::{OptionData, OptionString, OptionValue, reovim_set_option_direct};
        unsafe {
            if (*e).force_enc == 0 {
                return;
            }
            let name = reovim_enc_canonize((*e).cmd.add((*e).force_enc as usize), h.mbyte());
            let val = OptionValue {
                kind: 2,
                data: OptionData {
                    string: OptionString {
                        data: name,
                        size: length(name),
                    },
                },
            };
            reovim_set_option_direct(id, val, 2, 0, h);
            reovim_xfree(name.cast(), alloc);
        }
    }
}
mod messages;
mod names;
#[cfg(windows)]
pub(crate) use names::reovim_fileio_forward_slash;
pub use reovim_storage::fileio_patterns as patterns;
pub mod read;
mod read_finish;
use reovim_storage::fileio_read_lines as read_lines;
mod read_report;
use reovim_storage::fileio_read_stream as read_stream;
pub(crate) mod read_support;
mod reload;
pub mod retired;
pub use reovim_storage::fileio_stdio as stdio;
pub use retired::{c_modname, c_vim_rename};
mod timestamps;
pub(crate) mod upcall_exports;

pub(crate) use read::lifecycle_host;
pub use stdio::vim_fgets;

extern "C" fn reovim_fileio_time_differs(
    sec: i64,
    ns: i64,
    mtime: i64,
    mtime_ns: i64,
    slop: u64,
) -> bool {
    ns != mtime_ns || sec.abs_diff(mtime) > slop
}

unsafe extern "C" fn reovim_fileio_store_metadata(
    sec: *mut i64,
    ns: *mut i64,
    size: *mut u64,
    mode: *mut i32,
    time: i64,
    nsec: i64,
    length: u64,
    permissions: u64,
) {
    unsafe {
        *sec = time;
        *ns = nsec;
        *size = length;
        *mode = permissions as i32;
    }
}

unsafe extern "C" fn reovim_fileio_adjust_write_line(line: *mut i32, offset: i32) {
    unsafe {
        if *line != 0 {
            *line += offset;
        }
    }
}
