//! Directory components and construction of editor-owned pathnames.
use super::{ends_with_separator, separator};
use crate::allocation::{reovim_xmalloc, reovim_xrealloc};
use crate::grapheme::{Break, reovim_cluster_len};
use crate::text::length;
use std::ffi::c_char;

#[inline]
fn write_concat_suffix(
    dest: &mut [u8],
    len1: usize,
    suffix: &[u8],
    sep: bool,
    flags: u32,
    pathsep: u8,
) {
    let mut end = len1;
    if sep && len1 != 0 && !ends_with_separator(&dest[..len1], flags) {
        dest[end] = pathsep;
        end += 1;
    }
    dest[end..end + suffix.len()].copy_from_slice(suffix);
    dest[end + suffix.len()] = 0;
}

#[inline]
fn add_separator_bytes(buf: &mut [u8], len: usize, flags: u32, pathsep: u8) -> bool {
    if len != 0 && !ends_with_separator(&buf[..len], flags) {
        if len + 2 > buf.len() {
            return false;
        }
        buf[len] = pathsep;
        buf[len + 1] = 0;
    }
    true
}

#[inline]
fn directory_end_offset(
    bytes: &[u8],
    flags: u32,
    mut cluster_len_at: impl FnMut(usize) -> usize,
) -> usize {
    let mut end = 0usize;
    let mut sep_start = None;
    let mut idx = 0usize;
    while idx < bytes.len() {
        if separator(i32::from(bytes[idx]), flags, false) {
            sep_start.get_or_insert(idx);
        } else if let Some(start) = sep_start.take() {
            end = start;
        }
        idx += cluster_len_at(idx);
    }
    end
}

/// `second` after `first`, with a separator between the two when `sep` is on and `first` ends in none.
pub fn concat(first: &[u8], second: &[u8], sep: bool, flags: u32, pathsep: u8) -> Vec<u8> {
    let add_sep = sep && !first.is_empty() && !ends_with_separator(first, flags);
    // Room for the NUL and no more: `CString::new` then keeps this allocation.
    let mut path = Vec::with_capacity(first.len() + usize::from(add_sep) + second.len() + 1);
    path.extend_from_slice(first);
    if add_sep {
        path.push(pathsep);
    }
    path.extend_from_slice(second);
    path
}

/// # Safety
/// Both inputs are NUL-terminated. The caller owns the returned host allocation.
pub unsafe fn reovim_path_concat(
    first: *const u8,
    second: *const u8,
    sep: bool,
    flags: u32,
    pathsep: c_char,
) -> *mut u8 {
    // SAFETY: `first` and `second` are NUL-terminated; `dest` is freshly allocated for `len1 + len2 + 3` bytes.
    unsafe {
        let (len1, len2) = (length(first), length(second));
        let cap = len1 + len2 + 3;
        let dest = reovim_xmalloc(cap).cast::<u8>();
        let dst = core::slice::from_raw_parts_mut(dest, cap);
        dst[..len1].copy_from_slice(core::slice::from_raw_parts(first, len1));
        write_concat_suffix(
            dst,
            len1,
            core::slice::from_raw_parts(second, len2),
            sep,
            flags,
            pathsep as u8,
        );
        dest
    }
}

/// # Safety
/// first is an owned, terminated host allocation. second is terminated and
/// lives outside that allocation. The returned pointer replaces first.
pub unsafe fn reovim_path_concat_realloc(
    first: *mut u8,
    second: *const u8,
    sep: bool,
    flags: u32,
    pathsep: c_char,
) -> *mut u8 {
    // SAFETY: `first` is an owned host allocation, `second` is disjoint and NUL-terminated; `dest` holds `len1 + len2 + 3` bytes.
    unsafe {
        let (len1, len2) = (length(first), length(second));
        let cap = len1 + len2 + 3;
        let dest = reovim_xrealloc(first.cast(), cap).cast::<u8>();
        let dst = core::slice::from_raw_parts_mut(dest, cap);
        write_concat_suffix(
            dst,
            len1,
            core::slice::from_raw_parts(second, len2),
            sep,
            flags,
            pathsep as u8,
        );
        dest
    }
}

/// # Safety
/// path is writable through the additional separator and NUL when they fit max.
pub unsafe fn reovim_path_add_separator(
    path: *mut u8,
    max: usize,
    flags: u32,
    pathsep: c_char,
) -> bool {
    // SAFETY: `path` is NUL-terminated with capacity `max`.
    unsafe {
        let len = length(path);
        let buf = core::slice::from_raw_parts_mut(path, max);
        add_separator_bytes(buf, len, flags, pathsep as u8)
    }
}

/// # Safety
/// path is NUL-terminated. breaks is the host Unicode grapheme predicate.
pub unsafe fn reovim_path_directory_end(
    path: *const u8,
    flags: u32,
    breaks: Break,
    arabic: bool,
) -> *const u8 {
    // SAFETY: `path` is NUL-terminated; `reovim_cluster_len` advances within `0..=bytes.len()`.
    unsafe {
        let bytes = core::slice::from_raw_parts(path, length(path));
        let end = directory_end_offset(bytes, flags, |idx| {
            reovim_cluster_len(path.add(idx), 0, false, breaks, arabic) as usize
        });
        path.add(end)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::paths::UNIX;

    #[test]
    fn concat_add_sep_and_directory_end_helpers() {
        assert_eq!(concat(b"/tmp", b"a", true, UNIX, b'/'), b"/tmp/a");
        assert_eq!(concat(b"/tmp/", b"a", true, UNIX, b'/'), b"/tmp/a");
        assert_eq!(concat(b"", b"a", true, UNIX, b'/'), b"a");
        assert_eq!(concat(b"/tmp", b"a", false, UNIX, b'/'), b"/tmpa");

        let mut buf = [0u8; 32];
        buf[..4].copy_from_slice(b"/tmp");
        write_concat_suffix(&mut buf, 4, b"file.txt", true, UNIX, b'/');
        assert_eq!(&buf[..14], b"/tmp/file.txt\0");

        let mut buf2 = [0u8; 32];
        buf2[..5].copy_from_slice(b"/tmp/");
        write_concat_suffix(&mut buf2, 5, b"file.txt", true, UNIX, b'/');
        assert_eq!(&buf2[..14], b"/tmp/file.txt\0");

        let mut sep_buf = *b"/dir\0\0";
        assert!(add_separator_bytes(&mut sep_buf, 4, UNIX, b'/'));
        assert_eq!(&sep_buf, b"/dir/\0");
        assert!(!add_separator_bytes(&mut [b'a', b'b', 0], 2, UNIX, b'/'));

        assert_eq!(directory_end_offset(b"/a/b///file", UNIX, |_| 1), 4);
        assert_eq!(directory_end_offset(b"file", UNIX, |_| 1), 0);
    }
}
