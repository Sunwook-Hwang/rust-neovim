//! Undo digest, filename selection and evaluator tree construction.
use super::{retired, *};
use reovim_base::sha256;

/// Formats a `'.'`-directory undofile name: inserts `'.'` before the basename at `tail_offset`
/// and appends `".un~"`, followed by a NUL terminator.
fn format_dot_undo_filename(path: &[u8], tail_offset: usize) -> Vec<u8> {
    let split = tail_offset.min(path.len());
    let mut out = Vec::with_capacity(path.len() + 6);
    out.extend_from_slice(&path[..split]);
    out.push(b'.');
    out.extend_from_slice(&path[split..]);
    out.extend_from_slice(b".un~\0");
    out
}

/// Strips trailing path separators from a NUL-terminated directory buffer when `len > 1`,
/// preserving Native's bytewise stripping order without raw-pointer underflow.
fn strip_trailing_path_seps(dir: &mut [u8], len: usize, is_sep: impl Fn(u8) -> bool) {
    dir[len] = 0;
    if len > 1 {
        let mut idx = len - 1;
        while is_sep(dir[idx]) {
            dir[idx] = 0;
            if idx == 0 {
                break;
            }
            idx -= 1;
        }
    }
}

/// Replaces path separators in `path` with `'%'`, stepping by UTF-8 character lengths, and appends
/// a NUL terminator.
fn munge_path_seps(
    path: &[u8],
    is_sep: impl Fn(u8) -> bool,
    char_len: impl Fn(&[u8]) -> usize,
) -> Vec<u8> {
    let mut out = Vec::with_capacity(path.len() + 1);
    let mut i = 0;
    while i < path.len() {
        let step = char_len(&path[i..]).max(1).min(path.len() - i);
        if is_sep(path[i]) {
            out.push(b'%');
            out.extend_from_slice(&path[i + 1..i + step]);
        } else {
            out.extend_from_slice(&path[i..i + step]);
        }
        i += step;
    }
    out.push(0);
    out
}

/// # Safety
/// Buffer and output digest are live; host describes pinned Native storage.
pub unsafe extern "C-unwind" fn reovim_undo_hash(b: *mut c_void, hash: *mut u8) {
    // SAFETY: Caller guarantees `b` is a live `buf_T*` and `hash` points to 32 writable bytes.
    unsafe {
        let Some(buf) = LiveBuffer::from_raw(b) else {
            return;
        };
        let mut ctx = sha256::Context {
            total: [0; 2],
            state: [0; 8],
            buffer: [0; 64],
        };
        sha256::reovim_sha256_start(&mut ctx);
        let line_count = buf.line_count();
        let mut n = 1;
        while n <= line_count {
            let p = memline::reovim_ml_get_buf(b, n);
            sha256::reovim_sha256_update(&mut ctx, p, string_len(p) + 1);
            n += 1;
        }
        hash.cast::<[u8; 32]>()
            .write(sha256::reovim_sha256_finish(&mut ctx));
    }
}

/// # Safety
/// Filename is nullable or terminated; returned allocation belongs to Native.
pub unsafe fn file_name(filename: *const u8, reading: bool) -> *mut u8 {
    if filename.is_null() {
        return ptr::null_mut();
    }
    // Native's path limit is platform-dependent; allocation avoids assuming MAXPATHL.
    let cap = 4096usize;
    let mut resolved = vec![0u8; cap];
    let mut directory = vec![0u8; cap + 1];
    let mut munged: Option<Vec<u8>> = None;
    let mut result = ptr::null_mut();
    // SAFETY: `filename` is NUL-terminated; `resolved` and `directory` are owned Rust buffers of
    // sizes `cap` and `cap + 1`; all returned pointers are Native-allocated and freed on mismatch.
    unsafe {
        let name = if retired::reovim_undo_native_resolve(filename, resolved.as_mut_ptr()) == 1 {
            resolved.as_ptr()
        } else {
            filename
        };
        let name_bytes = CStr::from_ptr(name.cast()).to_bytes();
        let undodir = reovim_base::option_values::UNDODIR.read();
        let mut rest = undodir.to_bytes();
        while !rest.is_empty() {
            let (len, consumed) =
                reovim_base::text::copy_option_part_bytes(rest, b",", &mut directory[..cap]);
            let skip = reovim_base::text::skip_to_option_part_offset(&rest[consumed..]);
            rest = &rest[consumed + skip..];
            if len == 1 && directory[0] == b'.' {
                let tail = reovim_base::paths::tail_bytes(
                    name_bytes,
                    reovim_base::paths::HOST_PATH_FLAGS,
                    |b| b.is_ascii_alphabetic(),
                );
                let tail_offset = name_bytes.len() - tail.len();
                let formatted = format_dot_undo_filename(name_bytes, tail_offset);
                result = allocation::reovim_xmalloc(formatted.len()).cast::<u8>();
                ptr::copy_nonoverlapping(formatted.as_ptr(), result, formatted.len());
            } else {
                strip_trailing_path_seps(&mut directory, len, |b| {
                    reovim_base::paths::is_pathsep(i32::from(b))
                });
                let mut exists =
                    CStr::from_bytes_until_nul(&directory).is_ok_and(retired::os_isdir);
                if !exists && rest.is_empty() && !reading {
                    exists = CStr::from_bytes_until_nul(&directory)
                        .is_ok_and(retired::reovim_undo_native_make_directory);
                }
                if exists {
                    let munged_buf = munged.get_or_insert_with(|| {
                        munge_path_seps(
                            name_bytes,
                            |b| reovim_base::paths::is_pathsep(i32::from(b)),
                            reovim_base::utf8::byte_length_slice,
                        )
                    });
                    result = crate::upcalls::reovim_upcall_l2_undo_concat_fnames(
                        directory.as_ptr(),
                        munged_buf.as_ptr(),
                        true,
                    );
                }
            }
            if !result.is_null()
                && (!reading
                    || crate::upcalls::reovim_upcall_l3_os_path_exists(CStr::from_ptr(
                        result.cast(),
                    )))
            {
                break;
            }
            allocation::reovim_xfree(result.cast());
            result = ptr::null_mut();
        }
    }
    result
}

/// Returns whether a readable undofile already exists on disk for `filename`.
///
/// # Safety
/// `filename` is nullable or NUL-terminated.
pub unsafe fn has_undofile(filename: *const u8) -> bool {
    // SAFETY: Caller guarantees `filename` is null or NUL-terminated; `file_name` returns a
    // Native-owned allocation which we free immediately via `reovim_xfree`.
    unsafe {
        let path = file_name(filename, true);
        if path.is_null() {
            false
        } else {
            allocation::reovim_xfree(path.cast());
            true
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn format_dot_undo_filename_inserts_dot_and_suffix() {
        assert_eq!(
            format_dot_undo_filename(b"/tmp/foo.txt", 5),
            b"/tmp/.foo.txt.un~\0"
        );
        assert_eq!(format_dot_undo_filename(b"foo.txt", 0), b".foo.txt.un~\0");
    }

    #[test]
    fn strip_trailing_path_seps_handles_normal_and_root() {
        let mut buf = *b"/tmp/undo///\0\0";
        strip_trailing_path_seps(&mut buf, 12, |b| b == b'/');
        assert_eq!(&buf[..10], b"/tmp/undo\0");

        let mut root = *b"/\0";
        strip_trailing_path_seps(&mut root, 1, |b| b == b'/');
        assert_eq!(&root, b"/\0");
    }

    #[test]
    fn munge_path_seps_replaces_slashes() {
        let out = munge_path_seps(b"/a/b/c.rs", |b| b == b'/', |_| 1);
        assert_eq!(out, b"%a%b%c.rs\0");
    }
}
