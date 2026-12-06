//! Undo digest, filename selection and evaluator tree construction.
use super::{retired, *};
use core::mem::MaybeUninit;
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
        let mut ctx = MaybeUninit::<sha256::Context>::uninit();
        sha256::reovim_sha256_start(ctx.as_mut_ptr());
        let mut n = 1;
        while n <= (*state(b)).count {
            let p = memline::reovim_ml_get_buf(b, n);
            sha256::reovim_sha256_update(ctx.as_mut_ptr(), p, string_len(p) + 1);
            n += 1;
        }
        sha256::reovim_sha256_finish(ctx.as_mut_ptr(), hash);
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
        let name_bytes = core::slice::from_raw_parts(name, string_len(name));
        let mut parts = *super::retired::global_ptr::<*mut u8>(5);
        while *parts != 0 {
            let len = retired::copy_option_part(
                &mut parts,
                directory.as_mut_ptr(),
                cap,
                c",".as_ptr().cast_mut().cast(),
            );
            if len == 1 && directory[0] == b'.' {
                let tail = crate::upcalls::reovim_upcall_l2_pat_tail(name.cast_mut());
                let tail_offset = tail.offset_from(name).max(0) as usize;
                let formatted = format_dot_undo_filename(name_bytes, tail_offset);
                result = allocation::reovim_xmalloc(formatted.len()).cast::<u8>();
                ptr::copy_nonoverlapping(formatted.as_ptr(), result, formatted.len());
            } else {
                strip_trailing_path_seps(&mut directory, len, |b| {
                    crate::upcalls::reovim_upcall_l2_undo_vim_ispathsep(i32::from(b))
                });
                let mut exists = retired::os_isdir(directory.as_ptr());
                if !exists && *parts == 0 && !reading {
                    exists = retired::reovim_undo_native_make_directory(directory.as_ptr());
                }
                if exists {
                    let munged_buf = munged.get_or_insert_with(|| {
                        munge_path_seps(
                            name_bytes,
                            |b| crate::upcalls::reovim_upcall_l2_undo_vim_ispathsep(i32::from(b)),
                            |rest| reovim_base::utf8::reovim_utf_ptr2len(rest.as_ptr()) as usize,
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
                && (!reading || crate::upcalls::reovim_upcall_l2_path_os_path_exists(result))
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
