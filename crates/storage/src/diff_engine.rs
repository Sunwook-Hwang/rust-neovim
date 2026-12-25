//! Shared ABI for the bundled xdiff engine and the editor buffer adapter.
use crate::linematch::File;
use core::ffi::{c_long, c_ulong, c_void};
use reovim_base::typed_refs::LiveBuffer;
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

fn map_diff_flags(algorithm: i32, flags: i32) -> u64 {
    let mut xdiff_flags = algorithm as u64;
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

fn folded_line(source: &[u8], destination: &mut [u8], arabic: bool) {
    let mut i = 0;
    while i < source.len() {
        let byte = source[i];
        if byte.is_ascii() && source.get(i + 1).is_none_or(u8::is_ascii) {
            destination[i] = fold_ascii_byte(byte);
            i += 1;
            continue;
        }
        let code = if byte == b'\n' {
            0
        } else {
            reovim_base::utf8::decode_with_length_slice(&source[i..]).1
        };
        let cluster = reovim_base::diff_text::cluster_slice(&source[i..], arabic);
        let folded = reovim_base::diff_text::fold(code);
        let mut bytes = [0u8; 6];
        let len = reovim_base::unicode::char2bytes_slice(folded, &mut bytes) as i32;
        destination[i..i + cluster].copy_from_slice(&source[i..i + cluster]);
        if len == reovim_text_charlen(code) {
            let n = cluster.min(len as usize);
            destination[i..i + n].copy_from_slice(&bytes[..n]);
        }
        i += cluster;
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
        let Some(live_buf) = LiveBuffer::from_raw(buffer) else {
            return false;
        };
        let end = if end < 0 { live_buf.line_count() } else { end };
        out.write(File {
            data: ptr::null_mut(),
            size: 0,
        });
        if live_buf.has_no_lines() || end < start {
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
        let arabic = ignore_case && crate::upcalls::arabic_shaping();
        for n in start..=end {
            let src_cstr =
                CStr::from_ptr(crate::upcalls::reovim_upcall_l2s_ml_get_buf(buffer, n).cast());
            let src = src_cstr.to_bytes();
            let (line, rest) = dest.split_at_mut(src.len());
            if ignore_case {
                folded_line(src, line, arabic);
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
    let params = xdiff::Params {
        flags: map_diff_flags(algorithm, flags),
        anchors: &[],
    };
    let cfg = xdiff::EmitConfig {
        ctxlen: 0,
        interhunkctxlen: 0,
        flags: 0,
    };
    // SAFETY: Caller guarantees `a`, `b`, and `result` point to valid initialized structs
    // and readable byte slices for this call.
    unsafe {
        if !validate_file_sizes((*a).size, (*b).size) {
            return false;
        }
        let slice_of = |f: &File| {
            if f.size <= 0 || f.data.is_null() {
                &[][..]
            } else {
                core::slice::from_raw_parts(f.data, f.size as usize)
            }
        };
        xdiff::diff_hunks(
            slice_of(&*a),
            slice_of(&*b),
            &params,
            &cfg,
            |sa, ca, sb, cb| {
                crate::upcalls::reovim_upcall_l2_diff_xdiff_out(sa, ca, sb, cb, result)
            },
        )
        .is_ok()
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

    #[test]
    fn folded_line_handles_ascii_newlines_unicode_and_combining() {
        let src = "Ab\nÉe\u{0301}Z".as_bytes();
        let mut dst = vec![0u8; src.len()];
        folded_line(src, &mut dst, false);
        assert_eq!(dst, "ab\0ée\u{0301}z".as_bytes());
    }
}
