//! Shared ABI for the bundled xdiff engine and the editor buffer adapter.
use crate::linematch::File;
use core::ffi::{c_long, c_ulong, c_void};
#[repr(C)]
pub struct Parameters {
    pub(crate) flags: c_ulong,
    pub(crate) anchors: *mut *mut u8,
    pub(crate) anchor_count: usize,
}
#[repr(C)]
pub struct Configuration {
    pub(crate) context: c_long,
    pub(crate) interhunk: c_long,
    pub(crate) flags: c_ulong,
    pub(crate) find: *mut c_void,
    pub(crate) find_private: *mut c_void,
    pub(crate) hunk: Option<unsafe extern "C-unwind" fn(i32, i32, i32, i32, *mut c_void) -> i32>,
}
#[repr(C)]
pub(crate) struct Emit {
    pub(crate) private: *mut c_void,
    pub(crate) out_hunk: *mut c_void,
    pub(crate) out_line: Option<unsafe extern "C-unwind" fn(*mut c_void, *mut File, i32) -> i32>,
}
pub(crate) unsafe fn xdl_diff(
    a: *mut File,
    b: *mut File,
    parameters: *const Parameters,
    configuration: *const Configuration,
    emit: *mut Emit,
) -> i32 {
    unsafe {
        let slice_a = if (*a).size <= 0 || (*a).data.is_null() {
            &[][..]
        } else {
            core::slice::from_raw_parts((*a).data, (*a).size as usize)
        };
        let slice_b = if (*b).size <= 0 || (*b).data.is_null() {
            &[][..]
        } else {
            core::slice::from_raw_parts((*b).data, (*b).size as usize)
        };

        let mut anchor_slices: Vec<&[u8]> = Vec::new();
        if !(*parameters).anchors.is_null() && (*parameters).anchor_count > 0 {
            anchor_slices.reserve((*parameters).anchor_count);
            for i in 0..(*parameters).anchor_count {
                let p = *(*parameters).anchors.add(i);
                if !p.is_null() {
                    anchor_slices.push(CStr::from_ptr(p.cast()).to_bytes());
                }
            }
        }
        #[allow(clippy::unnecessary_cast)]
        let params = xdiff::Params {
            flags: (*parameters).flags as u64,
            anchors: &anchor_slices,
        };
        #[allow(clippy::unnecessary_cast)]
        let cfg = xdiff::EmitConfig {
            ctxlen: (*configuration).context as isize,
            interhunkctxlen: (*configuration).interhunk as isize,
            flags: (*configuration).flags as u64,
        };
        let priv_ptr = (*emit).private;

        if let Some(hunk_cb) = (*configuration).hunk {
            match xdiff::diff_hunks(slice_a, slice_b, &params, &cfg, |sa, ca, sb, cb| {
                hunk_cb(sa, ca, sb, cb, priv_ptr)
            }) {
                Ok(()) => 0,
                Err(_) => -1,
            }
        } else if let Some(line_cb) = (*emit).out_line {
            match xdiff::diff_unified(slice_a, slice_b, &params, &cfg, |segs| {
                let mut files = [
                    File {
                        data: ptr::null_mut(),
                        size: 0,
                    },
                    File {
                        data: ptr::null_mut(),
                        size: 0,
                    },
                    File {
                        data: ptr::null_mut(),
                        size: 0,
                    },
                ];
                let count = segs.len().min(files.len());
                for i in 0..count {
                    files[i] = File {
                        data: segs[i].as_ptr().cast_mut(),
                        size: segs[i].len() as i32,
                    };
                }
                line_cb(priv_ptr, files.as_mut_ptr(), count as i32)
            }) {
                Ok(()) => 0,
                Err(_) => -1,
            }
        } else {
            0
        }
    }
}

use crate::allocation::reovim_xmalloc;
use crate::garray::GArray;
use crate::options::field;
use crate::storage::memline::{
    self, native::REOVIM_MEMLINE_HOST, reovim_ml_get_buf, reovim_ml_get_length,
};
use crate::text_unicode::reovim_text_charlen;
use core::{ffi::CStr, ptr};

unsafe fn folded_line(source: &[u8], destination: &mut [u8]) {
    let mut i = 0;
    while i < source.len() {
        let byte = source[i];
        if byte.is_ascii() && source.get(i + 1).is_none_or(u8::is_ascii) {
            destination[i] = if byte == b'\n' {
                0
            } else {
                byte.to_ascii_lowercase()
            };
            i += 1;
            continue;
        }
        unsafe {
            // source is an editor string with a readable NUL immediately after the slice.
            let p = source.as_ptr().add(i);
            let cluster = super::compare::cluster(p) as usize;
            let code = if byte == b'\n' {
                0
            } else {
                crate::utf8::reovim_utf_ptr2char(p)
            };
            let mut bytes = [0u8; 8];
            let len = crate::unicode::reovim_utf_char2bytes(
                super::compare::fold(code),
                bytes.as_mut_ptr(),
            );
            destination[i..i + cluster].copy_from_slice(&source[i..i + cluster]);
            if len == reovim_text_charlen(code) {
                let n = cluster.min(len as usize);
                destination[i..i + n].copy_from_slice(&bytes[..n]);
            }
            i += cluster;
        }
    }
}

pub(super) unsafe extern "C" fn reovim_diff_write_buffer(
    buffer: *mut c_void,
    out: *mut File,
    start: i32,
    end: i32,
    ignore_case: bool,
) -> bool {
    unsafe {
        let host = &REOVIM_MEMLINE_HOST.0;
        let lines = field::<memline::Lines>(buffer, memline::LINES_OFFSET);
        let end = if end < 0 { (*lines).count } else { end };
        out.write(File {
            data: ptr::null_mut(),
            size: 0,
        });
        if (*lines).flags & 1 != 0 || end < start {
            return true;
        }
        let mut size = 0i32;
        for n in start..=end {
            let len = reovim_ml_get_length(buffer, n, host);
            let Some(next) = size.checked_add(len).and_then(|s| s.checked_add(1)) else {
                return false;
            };
            size = next;
        }
        let data = reovim_xmalloc(size as usize, host.allocation()).cast::<u8>();
        let mut dest = core::slice::from_raw_parts_mut(data, size as usize);
        for n in start..=end {
            let src = CStr::from_ptr(reovim_ml_get_buf(buffer, n, host).cast()).to_bytes();
            let (line, rest) = dest.split_at_mut(src.len());
            if ignore_case {
                folded_line(src, line);
            } else {
                for (to, &from) in line.iter_mut().zip(src) {
                    *to = if from == b'\n' { 0 } else { from };
                }
            }
            rest[0] = b'\n';
            dest = &mut rest[1..];
        }
        out.write(File { data, size });
        true
    }
}

pub(super) unsafe extern "C" fn reovim_diff_file_internal(
    a: *mut File,
    b: *mut File,
    result: *mut GArray,
    algorithm: i32,
    flags: i32,
) -> bool {
    const MAX_SIZE: i32 = 1024 * 1024 * 1023;
    unsafe {
        if (*a).size > MAX_SIZE || (*b).size > MAX_SIZE {
            return false;
        }
        let mut params: Parameters = core::mem::zeroed();
        params.flags = algorithm as c_ulong;
        for (diff, xdiff) in [
            (0x008, 1 << 2),
            (0x010, 1 << 1),
            (0x020, 1 << 3),
            (0x002, 1 << 7),
        ] {
            if flags & diff != 0 {
                params.flags |= xdiff;
            }
        }
        let mut config: Configuration = core::mem::zeroed();
        config.hunk = Some(super::hunk::reovim_xdiff_out);
        let mut emit: Emit = core::mem::zeroed();
        emit.private = result.cast();
        xdl_diff(a, b, &params, &config, &mut emit) >= 0
    }
}
