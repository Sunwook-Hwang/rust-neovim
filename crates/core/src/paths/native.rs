//! Path operations using the running editor's platform, options and allocator.
use super::directory::reovim_path_add_separator;
use super::retired::{MAXPATHL, PATHSEP_BYTE, PATHSEP_CHAR, PATHSEP_STR, PLATFORM, isalpha};

use core::ffi::CStr;
use reovim_base::found_names::FoundNames;
use std::ffi::CString;

pub use tail as path_tail;

pub unsafe fn path_tail_with_sep(path: *mut u8) -> *mut u8 {
    // SAFETY: Caller guarantees `path` is NULL or a valid NUL-terminated path buffer.
    unsafe { super::reovim_path_tail_sep(path, PLATFORM, isalpha) }
}

pub fn is_pathsep(c: i32) -> bool {
    super::separator(c, PLATFORM, false)
}

pub fn is_pathsep_nocolon(c: i32) -> bool {
    super::separator(c, PLATFORM, true)
}

pub unsafe fn add_pathsep(path: *mut u8) -> bool {
    // SAFETY: Caller guarantees `path` is a writable NUL-terminated buffer of capacity `MAXPATHL`.
    unsafe { reovim_path_add_separator(path, MAXPATHL, PLATFORM, PATHSEP_CHAR) }
}

pub use after_separator as after_pathsep;

pub use full_name as full_name_save;

/// Whether the directory of the file `path` exists; true for a name without one.
pub fn directory_exists(path: &CStr) -> bool {
    use crate::filesystem::operations::{is_dir_bytes, tail_sep_offset};
    let path = path.to_bytes();
    let end = tail_sep_offset(path);
    end == 0 || is_dir_bytes(&path[..end])
}

/// `name` in the directory `dir`, with a separator between the two where `dir` has none.
pub fn join(dir: &CStr, name: &CStr) -> CString {
    let path = super::directory::concat(
        dir.to_bytes(),
        name.to_bytes(),
        true,
        PLATFORM,
        PATHSEP_BYTE,
    );
    CString::new(path).expect("C strings hold no NUL")
}

pub fn native_separator() -> u8 {
    PATHSEP_BYTE
}

pub unsafe fn after_separator(base: *const u8, end: *const u8) -> bool {
    // SAFETY: Caller guarantees `base` and `end` point within the same path buffer.
    unsafe { super::reovim_path_after_separator(base, end, PLATFORM) != 0 }
}

pub unsafe fn is_absolute(name: *const u8) -> bool {
    // SAFETY: Caller passes a valid NUL-terminated path string.
    unsafe { super::absolute(name, PLATFORM) }
}

pub unsafe fn is_abs_name(name: *const u8) -> bool {
    // SAFETY: Caller passes a valid NUL-terminated path string.
    unsafe { super::reovim_path_abs_name(name, PLATFORM) }
}

pub unsafe fn shorten_dir(path: *mut u8, trim: i32) {
    // SAFETY: Caller passes a writable NUL-terminated path buffer on the main thread.
    unsafe {
        super::reovim_path_shorten_dir(
            path,
            trim,
            PLATFORM,
            isalpha,
            crate::value::mbyte::arabic_shaping(),
        );
    }
}

pub fn adjust_slashes(_path: *mut u8) {}

pub unsafe fn shorten(full: *mut u8, dir: *mut u8) -> *mut u8 {
    // SAFETY: Caller passes valid NUL-terminated `full` and `dir` path buffers.
    unsafe {
        super::shorten(full, dir, PLATFORM, isalpha, |a, b, n| {
            super::compare::reovim_path_fnamencmp(a, b, n, PLATFORM)
        })
    }
}

pub fn backslash_filenames() -> bool {
    PLATFORM & super::BACKSLASH != 0
}

pub unsafe fn tail(path: *const u8) -> *mut u8 {
    // SAFETY: Caller passes null or a valid NUL-terminated path string.
    unsafe { super::reovim_path_tail(path, PLATFORM, isalpha) }
}

pub fn separator_byte() -> u8 {
    PATHSEP_BYTE
}

pub unsafe fn append(name: *mut u8, tail: *const u8, max: usize) -> i32 {
    // SAFETY: Caller passes a writable NUL-terminated `name` of capacity `max` and NUL-terminated `tail`.
    unsafe { super::reovim_path_append(name, tail, max, PLATFORM, PATHSEP_STR) }
}

pub unsafe fn fix_name(name: *const u8) -> *mut u8 {
    // SAFETY: Caller passes a valid NUL-terminated path string.
    let name = unsafe { CStr::from_ptr(name.cast()) };
    crate::value::duplicate_bytes(fix_name_text(name).to_bytes())
}

/// The full name of `name`, or `name` when it cannot be made; `force` also resolves a full name again.
pub fn full_name_text(name: &CStr, force: bool) -> CString {
    CString::from_vec_with_nul(super::resolve::save_full_name_bytes(name, force, PLATFORM))
        .expect("one NUL ends the name")
}

/// The name by which a buffer knows the file `name`.
pub fn fix_name_text(name: &CStr) -> CString {
    super::resolve::fix_name(name, PLATFORM)
}

/// nvim's `path_full_compare()`, see [`super::identity::full_compare`].
pub fn full_compare(a: &CStr, b: &CStr, check_name: bool, expand: bool) -> i32 {
    super::identity::full_compare(a, b, check_name, expand, PLATFORM)
}

/// The names that `patterns` expand to, with `'wildignore'` and `'suffixes'`.
pub fn expand_wildcards(patterns: &[&CStr], flags: i32) -> Option<FoundNames> {
    super::expand::expand_wildcards(patterns, flags, PLATFORM)
}

/// As [`expand_wildcards`] for one pattern that may start with `%`, `#` or `<cword>` and the like.
pub fn expand_wildcards_eval(pattern: &CStr, flags: i32) -> Option<FoundNames> {
    super::expand::expand_eval(pattern, flags, PLATFORM)
}

pub unsafe fn full_name(name: *const u8, force: bool) -> *mut u8 {
    // SAFETY: Caller passes a valid NUL-terminated path string.
    unsafe { super::resolve::reovim_path_save_full_name(name, force, PLATFORM) }
}

/// Whether two file names are equal, with the rules of this system for case and separators.
pub fn same_name(first: &CStr, second: &CStr) -> bool {
    super::compare::fnamecmp_cstr(first, second, PLATFORM) == 0
}

/// Whether two paths are equal; the kind of separator and one at the end do not count.
pub fn same_path(first: &CStr, second: &CStr) -> bool {
    super::compare::path_compare(first, second, -1, PLATFORM) == 0
}

pub unsafe fn fnamecmp(first: *const u8, second: *const u8) -> i32 {
    // SAFETY: Caller passes valid NUL-terminated path strings.
    unsafe { super::compare::reovim_path_fnamecmp(first, second, PLATFORM) }
}

/// The names that `patterns` expand to, whatever `'wildignore'` and `'suffixes'` say.
pub fn gen_expand_wildcards(patterns: &[&CStr], flags: i32) -> Option<FoundNames> {
    super::generate::generate(patterns, flags, PLATFORM)
}

/// Whether the file `name` ends with one of the suffixes that `option` (`'suffixes'`) lists.
pub fn has_listed_suffix(name: &[u8], option: &[u8]) -> bool {
    super::compare::has_listed_suffix(name, option, PLATFORM)
}

pub use super::wildcard::reovim_path_free_wild as free_wild;

pub use super::compare::reovim_path_with_extension as path_with_extension;

pub fn is_separator(byte: u8) -> bool {
    is_pathsep(i32::from(byte))
}

pub unsafe fn past_head(path: *const u8) -> *mut u8 {
    // SAFETY: Caller passes a valid NUL-terminated path string.
    unsafe { super::reovim_path_past_head(path, PLATFORM, isalpha) }
}

pub fn is_separator_no_colon(byte: u8) -> bool {
    is_pathsep_nocolon(i32::from(byte))
}

pub unsafe fn character_len(path: *const u8) -> usize {
    // SAFETY: Caller passes a valid NUL-terminated UTF-8 path string on the main thread.
    unsafe {
        crate::grapheme::reovim_cluster_len(path, 0, false, crate::value::mbyte::arabic_shaping())
            as usize
    }
}

pub unsafe fn fnamencmp(a: *const u8, b: *const u8, n: usize) -> i32 {
    // SAFETY: Caller passes valid NUL-terminated path strings.
    unsafe { super::compare::reovim_path_fnamencmp(a, b, n, PLATFORM) }
}

pub unsafe fn concat_fnames(a: *const u8, b: *const u8) -> *mut u8 {
    // SAFETY: Caller guarantees `a` and `b` are valid NUL-terminated path strings.
    unsafe { super::directory::reovim_path_concat(a, b, true, PLATFORM, PATHSEP_CHAR) }
}

/// Returns the byte slice after the last path separator in `path` (matching POSIX/platform rules).
pub fn path_tail_slice(path: &[u8]) -> &[u8] {
    match path.iter().rposition(|&b| is_separator(b)) {
        Some(idx) => &path[idx + 1..],
        None => path,
    }
}

/// Returns true when `offset` is immediately preceded by a path separator in `path`.
pub fn is_after_pathsep_slice(path: &[u8], offset: usize) -> bool {
    offset > 0 && offset <= path.len() && is_separator(path[offset - 1])
}

#[cfg(test)]
mod tests {
    use super::{is_after_pathsep_slice, is_separator, path_tail_slice};

    #[test]
    fn path_tail_and_after_pathsep_handle_empty_root_and_nested_paths() {
        assert_eq!(path_tail_slice(b""), b"");
        assert_eq!(path_tail_slice(b"file.rs"), b"file.rs");
        assert_eq!(path_tail_slice(b"/usr/local/bin/rvi"), b"rvi");
        assert_eq!(path_tail_slice(b"/usr/local/"), b"");
        assert_eq!(path_tail_slice(b"/"), b"");

        assert!(!is_after_pathsep_slice(b"", 0));
        assert!(!is_after_pathsep_slice(b"/abc", 0));
        assert!(is_after_pathsep_slice(b"/abc", 1));
        assert!(!is_after_pathsep_slice(b"/abc", 2));
        assert!(is_after_pathsep_slice(b"dir/", 4));
        assert!(!is_after_pathsep_slice(b"dir/", 5));
        assert!(is_separator(b'/'));
    }
}
