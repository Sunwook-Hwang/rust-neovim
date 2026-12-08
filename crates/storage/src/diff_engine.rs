//! Shared ABI for the bundled xdiff engine and the editor buffer adapter.
use crate::linematch::File;
use core::ffi::{c_long, c_ulong, c_void};
#[repr(C)]
pub struct Parameters {
    pub flags: c_ulong,
    pub anchors: *mut *mut u8,
    pub anchor_count: usize,
}
#[repr(C)]
pub struct Configuration {
    pub context: c_long,
    pub interhunk: c_long,
    pub flags: c_ulong,
    pub find: *mut c_void,
    pub find_private: *mut c_void,
    pub hunk: Option<unsafe extern "C-unwind" fn(i32, i32, i32, i32, *mut c_void) -> i32>,
}
#[repr(C)]
pub struct Emit {
    pub private: *mut c_void,
    pub out_hunk: *mut c_void,
    pub out_line: Option<unsafe extern "C-unwind" fn(*mut c_void, *mut File, i32) -> i32>,
}
pub unsafe fn xdl_diff(
    a: *mut File,
    b: *mut File,
    parameters: *const Parameters,
    configuration: *const Configuration,
    emit: *mut Emit,
) -> i32 {
    // SAFETY: Caller guarantees `a`, `b`, `parameters`, `configuration`, and `emit`
    // point to valid initialized ABI structs and readable byte slices for this call.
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

use crate::allocation::xmalloc;
use core::{ffi::CStr, ptr};
use reovim_base::text_unicode::reovim_text_charlen;

const MAX_DIFF_FILE_SIZE: i32 = 1024 * 1024 * 1023;

#[inline]
fn fold_ascii_byte(byte: u8) -> u8 {
    if byte == b'\n' {
        0
    } else {
        byte.to_ascii_lowercase()
    }
}

fn copy_escaped_line(source: &[u8], destination: &mut [u8]) {
    for (to, &from) in destination.iter_mut().zip(source) {
        *to = if from == b'\n' { 0 } else { from };
    }
}

fn map_diff_flags(algorithm: i32, flags: i32) -> c_ulong {
    let mut xdiff_flags = algorithm as c_ulong;
    for (diff, xdiff) in [
        (0x008, 1 << 2),
        (0x010, 1 << 1),
        (0x020, 1 << 3),
        (0x002, 1 << 7),
    ] {
        if flags & diff != 0 {
            xdiff_flags |= xdiff;
        }
    }
    xdiff_flags
}

fn validate_file_sizes(a_size: i32, b_size: i32) -> bool {
    a_size <= MAX_DIFF_FILE_SIZE && b_size <= MAX_DIFF_FILE_SIZE
}

fn folded_line(source: &CStr, destination: &mut [u8]) {
    let source = source.to_bytes();
    let mut i = 0;
    while i < source.len() {
        let byte = source[i];
        if byte.is_ascii() && source.get(i + 1).is_none_or(u8::is_ascii) {
            destination[i] = fold_ascii_byte(byte);
            i += 1;
            continue;
        }
        // SAFETY: `source` comes from a `&CStr` (NUL-terminated editor line), so
        // `source.as_ptr().add(i)` is valid for UTF-8 cluster and case-fold inspection.
        unsafe {
            let p = source.as_ptr().add(i);
            let cluster = crate::upcalls::reovim_upcall_l2_diff_cluster(p) as usize;
            let code = if byte == b'\n' {
                0
            } else {
                reovim_base::utf8::reovim_utf_ptr2char(p)
            };
            let mut bytes = [0u8; 8];
            let len = reovim_base::unicode::reovim_utf_char2bytes(
                crate::upcalls::reovim_upcall_l2_diff_fold(code),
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

pub unsafe extern "C" fn reovim_diff_write_buffer(
    buffer: *mut c_void,
    out: *mut File,
    start: i32,
    end: i32,
    ignore_case: bool,
) -> bool {
    // SAFETY: Caller guarantees `buffer` is a live editor buffer and `out` is writable.
    unsafe {
        let mut line_count = 0i32;
        let mut line_flags = 0i32;
        crate::upcalls::reovim_upcall_l2_diff_ml_lines_info(
            buffer,
            &mut line_count,
            &mut line_flags,
        );
        let end = if end < 0 { line_count } else { end };
        out.write(File {
            data: ptr::null_mut(),
            size: 0,
        });
        if line_flags & 1 != 0 || end < start {
            return true;
        }
        let mut size = 0i32;
        for n in start..=end {
            let len = crate::memline::reovim_ml_get_length(buffer, n);
            let Some(next) = size.checked_add(len).and_then(|s| s.checked_add(1)) else {
                return false;
            };
            size = next;
        }
        let data = xmalloc(size as usize).cast::<u8>();
        let mut dest = core::slice::from_raw_parts_mut(data, size as usize);
        for n in start..=end {
            let src_cstr =
                CStr::from_ptr(crate::upcalls::reovim_upcall_l2s_ml_get_buf(buffer, n).cast());
            let src = src_cstr.to_bytes();
            let (line, rest) = dest.split_at_mut(src.len());
            if ignore_case {
                folded_line(src_cstr, line);
            } else {
                copy_escaped_line(src, line);
            }
            rest[0] = b'\n';
            dest = &mut rest[1..];
        }
        out.write(File { data, size });
        true
    }
}

pub unsafe extern "C" fn reovim_diff_file_internal(
    a: *mut File,
    b: *mut File,
    result: *mut c_void,
    algorithm: i32,
    flags: i32,
) -> bool {
    let params = Parameters {
        flags: map_diff_flags(algorithm, flags),
        anchors: ptr::null_mut(),
        anchor_count: 0,
    };
    let config = Configuration {
        context: 0,
        interhunk: 0,
        flags: 0,
        find: ptr::null_mut(),
        find_private: ptr::null_mut(),
        hunk: Some(crate::upcalls::reovim_upcall_l2_diff_xdiff_out),
    };
    let mut emit = Emit {
        private: result.cast(),
        out_hunk: ptr::null_mut(),
        out_line: None,
    };
    // SAFETY: Caller guarantees `a`, `b`, and `result` point to valid initialized structs.
    unsafe {
        if !validate_file_sizes((*a).size, (*b).size) {
            return false;
        }
        xdl_diff(a, b, &params, &config, &mut emit) >= 0
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn diff_flags_and_size_validation() {
        assert_eq!(map_diff_flags(0, 0), 0);
        assert_eq!(
            map_diff_flags(1, 0x008 | 0x010 | 0x020 | 0x002),
            1 | (1 << 2) | (1 << 1) | (1 << 3) | (1 << 7)
        );
        assert!(validate_file_sizes(0, MAX_DIFF_FILE_SIZE));
        assert!(!validate_file_sizes(MAX_DIFF_FILE_SIZE + 1, 0));
        assert!(!validate_file_sizes(0, MAX_DIFF_FILE_SIZE + 1));
    }

    #[test]
    fn escape_and_ascii_fold_helpers() {
        assert_eq!(fold_ascii_byte(b'A'), b'a');
        assert_eq!(fold_ascii_byte(b'\n'), 0);
        assert_eq!(fold_ascii_byte(b'z'), b'z');

        let mut dst = [0u8; 5];
        copy_escaped_line(b"a\nb\nc", &mut dst);
        assert_eq!(&dst, b"a\0b\0c");
    }
}
