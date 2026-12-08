//! Buffer file input, filesystem utilities and binary stream formats.
mod encoding {
    use crate::{allocation::reovim_xfree, text::length, value::mbyte::reovim_enc_canonize};
    use core::ptr;
    pub use reovim_storage::fileio_encoding::*;

    fn build_enc_cmd_nul(enc: &[u8]) -> Vec<u8> {
        let mut cmd = Vec::with_capacity(8 + enc.len() + 1);
        cmd.extend_from_slice(b"e ++enc=");
        cmd.extend_from_slice(enc);
        cmd.push(0);
        cmd
    }

    pub(crate) unsafe extern "C" fn reovim_fileio_prep_exarg(
        e: *mut crate::value::abi_types::Exarg,
        enc: *const u8,
        format: u8,
        bad: i32,
        binary: bool,
    ) {
        // SAFETY: Caller passes valid `Exarg` pointer and NUL-terminated `enc` string.
        unsafe {
            let enc_bytes = core::ffi::CStr::from_ptr(enc.cast()).to_bytes();
            let built = build_enc_cmd_nul(enc_bytes);
            let cmd = crate::allocation::reovim_xmalloc(enc_bytes.len() + 15).cast::<u8>();
            (*e).cmd = cmd;
            ptr::copy_nonoverlapping(built.as_ptr(), cmd, built.len());
            (*e).force_enc = 8;
            (*e).bad_char = bad;
            (*e).force_ff = i32::from(format);
            (*e).force_bin = if binary { 1 } else { 2 };
            (*e).read_edit = 0;
            (*e).forceit = 0;
        }
    }

    pub unsafe extern "C-unwind" fn reovim_fileio_set_options(
        set: bool,
        e: *mut crate::value::abi_types::Exarg,
    ) {
        use crate::options::{
            reovim_default_fileformat, reovim_get_fileformat_force, reovim_set_fileformat,
            reovim_set_options_bin,
        };
        // SAFETY: Caller passes valid `OptionHost` and nullable `Exarg` pointer.
        unsafe {
            if set {
                if !e.is_null() && (*e).force_ff != 0 {
                    reovim_set_fileformat(
                        reovim_get_fileformat_force(
                            *crate::value::window::host::current_buf(),
                            e.cast(),
                        ),
                        2,
                    );
                } else if **crate::options::host::fileformats() != 0 {
                    reovim_set_fileformat(reovim_default_fileformat(), 2);
                }
            }
            if !e.is_null()
                && (*e).force_bin != 0
                && let Some(mut cur) = reovim_base::typed_refs::LiveBufferMut::from_raw(
                    *crate::value::window::host::current_buf(),
                )
            {
                let old = cur.read(reovim_base::typed_refs::buf::BINARY);
                let new = i32::from((*e).force_bin == 1);
                cur.write(reovim_base::typed_refs::buf::BINARY, new);
                reovim_set_options_bin(old, new, 2);
            }
        }
    }

    pub(super) unsafe extern "C-unwind" fn reovim_fileio_set_encoding(
        e: *mut crate::value::abi_types::Exarg,
        id: i32,
    ) {
        use crate::options::{OptionData, OptionString, OptionValue, reovim_set_option_direct};
        // SAFETY: Caller passes a valid `Exarg` pointer with an in-bounds `force_enc` offset into `cmd`.
        unsafe {
            if (*e).force_enc == 0 {
                return;
            }
            let name = reovim_enc_canonize((*e).cmd.add((*e).force_enc as usize));
            let val = OptionValue {
                kind: 2,
                data: OptionData {
                    string: OptionString {
                        data: name,
                        size: length(name),
                    },
                },
            };
            reovim_set_option_direct(id, val, 2, 0);
            reovim_xfree(name.cast());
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
    // SAFETY: Caller provides valid writable out-pointers for `sec`, `ns`, `size`, and `mode`.
    unsafe {
        *sec = time;
        *ns = nsec;
        *size = length;
        *mode = permissions as i32;
    }
}

unsafe extern "C" fn reovim_fileio_adjust_write_line(line: *mut i32, offset: i32) {
    // SAFETY: Caller provides a valid writable `line` pointer.
    unsafe {
        if *line != 0 {
            *line += offset;
        }
    }
}
