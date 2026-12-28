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
use reovim_base::diff_external::Hunk;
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

#[cfg(test)]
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

/// Serializes lines `start..=end` (or through the last line when `end < 0`) of `buf` for xdiff
/// and linematch. Each line ends at its first NUL (`memline::line_text`).
///
/// Returns `None` on `i32` size overflow, `Some(None)` when `buf` has no lines or `end < start`,
/// and `Some(Some(bytes))` otherwise.
pub fn write_buffer(
    buf: LiveBuffer<'_>,
    start: i32,
    end: i32,
    ignore_case: bool,
) -> Option<Option<Vec<u8>>> {
    let end = if end < 0 { buf.line_count() } else { end };
    if buf.has_no_lines() || end < start {
        return Some(None);
    }
    let mut size = 0i32;
    for n in start..=end {
        let len = crate::memline::with_buf_line(buf, n, |raw| {
            crate::memline::line_text(raw).len() as i32
        });
        size = size.checked_add(len).and_then(|s| s.checked_add(1))?;
    }
    let mut out = Vec::with_capacity(size as usize);
    let arabic = ignore_case && crate::upcalls::arabic_shaping();
    for n in start..=end {
        crate::memline::with_buf_line(buf, n, |raw| {
            let src = crate::memline::line_text(raw);
            if ignore_case {
                let start_len = out.len();
                out.resize(start_len + src.len(), 0);
                folded_line(src, &mut out[start_len..], arabic);
            } else if memchr::memchr(b'\n', src).is_none() {
                out.extend_from_slice(src);
            } else {
                out.extend(src.iter().map(|&b| if b == b'\n' { 0 } else { b }));
            }
            out.push(b'\n');
        });
    }
    Some(Some(out))
}

/// Runs bundled xdiff on `a` and `b`, invoking `found` with each 1-based hunk.
/// Returns `false` if either input exceeds `MAX_DIFF_FILE_SIZE` or xdiff reports an error.
pub fn diff_texts(
    a: &[u8],
    b: &[u8],
    algorithm: i32,
    flags: i32,
    mut found: impl FnMut(Hunk),
) -> bool {
    let Ok(a_size) = i32::try_from(a.len()) else {
        return false;
    };
    let Ok(b_size) = i32::try_from(b.len()) else {
        return false;
    };
    if !validate_file_sizes(a_size, b_size) {
        return false;
    }
    let params = xdiff::Params {
        flags: map_diff_flags(algorithm, flags),
        anchors: &[],
    };
    let cfg = xdiff::EmitConfig {
        ctxlen: 0,
        interhunkctxlen: 0,
        flags: 0,
    };
    xdiff::diff_hunks(a, b, &params, &cfg, |sa, ca, sb, cb| {
        found(Hunk {
            old_line: sa + 1,
            old_count: ca,
            new_line: sb + 1,
            new_count: cb,
        });
        0
    })
    .is_ok()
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
