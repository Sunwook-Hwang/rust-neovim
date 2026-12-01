//! Buffer file input, filesystem utilities and binary stream formats.
mod encoding;
mod messages;
mod names;
#[cfg(windows)]
pub(crate) use names::reovim_fileio_forward_slash;
pub(crate) mod patterns;
pub(crate) mod read;
use reovim_storage::fileio_read_block as read_block;
use reovim_storage::fileio_read_decode as read_decode;
mod read_finish;
use reovim_storage::fileio_read_lines as read_lines;
mod read_report;
mod read_stream;
pub(crate) mod read_support;
mod reload;
pub(crate) mod retired;
pub(crate) use reovim_storage::fileio_stdio as stdio;
pub(crate) use retired::{c_modname, c_vim_rename};
mod timestamps;
pub(crate) mod upcall_exports;

pub(crate) use read::lifecycle_host;
pub(crate) use stdio::vim_fgets;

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
