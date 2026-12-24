//! Undo digest, filename selection and evaluator tree construction.
use super::{retired, *};
use reovim_base::sha256;
use std::ffi::CString;

/// Formats a `'.'`-directory undofile name: inserts `'.'` before the basename at `tail_offset`
/// and appends `".un~"`.
fn format_dot_undo_filename(path: &[u8], tail_offset: usize) -> Vec<u8> {
    let split = tail_offset.min(path.len());
    let mut out = Vec::with_capacity(path.len() + 5);
    out.extend_from_slice(&path[..split]);
    out.push(b'.');
    out.extend_from_slice(&path[split..]);
    out.extend_from_slice(b".un~");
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

/// Replaces path separators in `path` with `'%'`, stepping by UTF-8 character lengths.
fn munge_path_seps(
    path: &[u8],
    is_sep: impl Fn(u8) -> bool,
    char_len: impl Fn(&[u8]) -> usize,
) -> Vec<u8> {
    let mut out = Vec::with_capacity(path.len());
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

/// `name` inside `directory`, with one separator between them.
fn name_in_directory(directory: &[u8], name: &[u8], is_sep: impl Fn(u8) -> bool) -> Vec<u8> {
    let mut out = Vec::with_capacity(directory.len() + 1 + name.len() + 1);
    out.extend_from_slice(directory);
    if directory.last().is_some_and(|&last| !is_sep(last)) {
        out.push(std::path::MAIN_SEPARATOR as u8);
    }
    out.extend_from_slice(name);
    out
}

/// The undo file of the text file `filename`, chosen from 'undodir': when `reading` the first one
/// that exists, otherwise the one to write, whose directory is made when it is the last choice.
pub fn file_name(filename: &CStr, reading: bool) -> Option<CString> {
    const NAME_CAPACITY: usize = 4096;
    let is_sep = |byte| reovim_base::paths::is_pathsep(i32::from(byte));
    let resolved = retired::resolve(filename);
    let name = resolved.as_deref().unwrap_or(filename).to_bytes();
    let undodir = reovim_base::option_values::UNDODIR.read();
    let mut rest = undodir.to_bytes();
    let mut directory = vec![0u8; NAME_CAPACITY + 1];
    let mut munged: Option<Vec<u8>> = None;
    while !rest.is_empty() {
        let (len, consumed) =
            reovim_base::text::copy_option_part_bytes(rest, b",", &mut directory[..NAME_CAPACITY]);
        let skip = reovim_base::text::skip_to_option_part_offset(&rest[consumed..]);
        rest = &rest[consumed + skip..];
        let candidate = if len == 1 && directory[0] == b'.' {
            let tail =
                reovim_base::paths::tail_bytes(name, reovim_base::paths::HOST_PATH_FLAGS, |b| {
                    b.is_ascii_alphabetic()
                });
            format_dot_undo_filename(name, name.len() - tail.len())
        } else {
            strip_trailing_path_seps(&mut directory, len, is_sep);
            let directory = CStr::from_bytes_until_nul(&directory).unwrap_or_default();
            let usable = retired::os_isdir(directory)
                || (rest.is_empty() && !reading && retired::make_directory(directory));
            if !usable {
                continue;
            }
            let munged = munged.get_or_insert_with(|| {
                munge_path_seps(name, is_sep, reovim_base::utf8::byte_length_slice)
            });
            name_in_directory(directory.to_bytes(), munged, is_sep)
        };
        if let Ok(candidate) = CString::new(candidate)
            && (!reading || retired::os_path_exists(&candidate))
        {
            return Some(candidate);
        }
    }
    None
}

/// Whether `filename` has an undo file on disk.
pub fn has_undofile(filename: &CStr) -> bool {
    file_name(filename, true).is_some()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn format_dot_undo_filename_inserts_dot_and_suffix() {
        assert_eq!(
            format_dot_undo_filename(b"/tmp/foo.txt", 5),
            b"/tmp/.foo.txt.un~"
        );
        assert_eq!(format_dot_undo_filename(b"foo.txt", 0), b".foo.txt.un~");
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
        assert_eq!(out, b"%a%b%c.rs");
    }

    #[test]
    fn name_in_directory_adds_one_separator() {
        let is_sep = |b| b == b'/';
        let sep = std::path::MAIN_SEPARATOR as u8;
        assert_eq!(
            name_in_directory(b"/tmp/undo", b"%a", is_sep),
            [b"/tmp/undo".as_slice(), &[sep], b"%a"].concat()
        );
        assert_eq!(name_in_directory(b"/", b"%a", is_sep), b"/%a");
        assert_eq!(name_in_directory(b"", b"%a", is_sep), b"%a");
    }
}
