//! Path operations using the running editor's platform, options and allocator.
use super::retired::{PATHSEP_BYTE, PATHSEP_CHAR, PLATFORM};

use core::ffi::CStr;
use reovim_base::found_names::FoundNames;
use std::ffi::CString;

pub use tail as path_tail;

pub fn is_pathsep(c: i32) -> bool {
    super::separator(c, PLATFORM, false)
}

pub fn is_pathsep_nocolon(c: i32) -> bool {
    super::separator(c, PLATFORM, true)
}

/// Adds a separator to the NUL-terminated path in `path` when it has none; `false` when it has no room.
pub fn add_pathsep(path: &mut [u8]) -> bool {
    super::directory::add_separator(path, PLATFORM, PATHSEP_BYTE)
}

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

/// Shortens every directory of the NUL-terminated path in `path` to `trim` characters, in place.
pub fn shorten_dir(path: &mut [u8], trim: i32) {
    super::shorten_dir_text(path, trim, PLATFORM, crate::value::mbyte::arabic_shaping());
}

/// Shortens every directory of `path` to `trim` characters, in place, and gives the new length.
pub fn shorten_dir_name(path: &mut [u8], trim: i32) -> usize {
    super::shorten_dir_name(path, trim, PLATFORM, crate::value::mbyte::arabic_shaping())
}

/// The part of `full` after the directory `dir`; null when `full` is null or not in it.
///
/// # Safety
/// `full` is null or NUL-terminated.
pub unsafe fn name_in_directory(full: *mut u8, dir: &CStr) -> *mut u8 {
    if full.is_null() {
        return full;
    }
    // SAFETY: `full` is NUL-terminated, and the offset is one of its text.
    unsafe {
        super::search::offset_in_directory(CStr::from_ptr(full.cast()), dir, PLATFORM)
            .map_or(core::ptr::null_mut(), |start| full.add(start))
    }
}

/// The part of `full` after the directory `dir`, when it is in it.
pub fn text_in_directory<'a>(full: &'a CStr, dir: &CStr) -> Option<&'a CStr> {
    let start = super::search::offset_in_directory(full, dir, PLATFORM)?;
    full.to_bytes_with_nul()
        .get(start..)
        .and_then(|rest| CStr::from_bytes_with_nul(rest).ok())
}

pub fn adjust_slashes(_path: *mut u8) {}

pub fn backslash_filenames() -> bool {
    PLATFORM & super::BACKSLASH != 0
}

pub unsafe fn tail(path: *const u8) -> *mut u8 {
    // SAFETY: Caller passes null or a valid NUL-terminated path string.
    unsafe { super::retired::entry_path_tail(path) }
}

pub fn separator_byte() -> u8 {
    PATHSEP_BYTE
}

/// Appends `tail` to the NUL-terminated path in `path`, with a separator between the two; `false`
/// when it has no room.
pub fn append(path: &mut [u8], tail: &[u8]) -> bool {
    let used = super::text_len(path);
    super::append_bytes(path, used, tail, PLATFORM, &[PATHSEP_BYTE]) != 0
}

pub unsafe fn fix_name(name: *const u8) -> *mut u8 {
    // SAFETY: Caller passes a valid NUL-terminated path string.
    let name = unsafe { CStr::from_ptr(name.cast()) };
    crate::value::duplicate_bytes(fix_name_text(name).to_bytes())
}

/// The name of the program in the command line `invocation`, without its directory and arguments.
pub fn invocation_tail(invocation: &[u8]) -> &[u8] {
    &invocation[super::retired::invocation_range(invocation)]
}

/// The full name of `name`, or `name` when it cannot be made; `force` also resolves a full name again.
pub fn full_name_text(name: &CStr, force: bool) -> CString {
    CString::from_vec_with_nul(super::resolve::save_full_name_bytes(name, force, PLATFORM))
        .expect("one NUL ends the name")
}

/// Writes the full name of `name` to `buf`, with its NUL, or `name` when it cannot be made.
pub fn write_full_name(name: &CStr, buf: &mut [u8]) {
    super::resolve::full_name_into(name, buf, false, PLATFORM);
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

/// How two file names compare, with the rules of this system for case and separators.
pub fn compare_names(first: &[u8], second: &[u8]) -> i32 {
    super::compare::fnamecmp(first, second, PLATFORM)
}

/// Whether two file names are equal, with the rules of this system for case and separators.
pub fn same_name(first: &CStr, second: &CStr) -> bool {
    compare_names(first.to_bytes(), second.to_bytes()) == 0
}

/// Whether two paths are equal; the kind of separator and one at the end do not count.
pub fn same_path(first: &CStr, second: &CStr) -> bool {
    super::compare::path_compare(first, second, -1, PLATFORM) == 0
}

/// The names that `patterns` expand to, whatever `'wildignore'` and `'suffixes'` say.
pub fn gen_expand_wildcards(patterns: &[&CStr], flags: i32) -> Option<FoundNames> {
    super::generate::generate(patterns, flags, PLATFORM)
}

/// Whether the file `name` ends with one of the suffixes that `option` (`'suffixes'`) lists.
pub fn has_listed_suffix(name: &[u8], option: &[u8]) -> bool {
    super::compare::has_listed_suffix(name, option, PLATFORM)
}

pub fn is_separator(byte: u8) -> bool {
    is_pathsep(i32::from(byte))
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

/// Compares at most `len` bytes of two file names, with the rules of this system.
pub fn fnamencmp(a: &CStr, b: &CStr, len: usize) -> i32 {
    super::compare::fnamencmp(a.to_bytes(), b.to_bytes(), len, PLATFORM)
}

/// Whether two parts of file names, of the same length, are the same name.
pub fn same_name_part(first: &[u8], second: &[u8]) -> bool {
    super::compare::fnamencmp(first, second, second.len(), PLATFORM) == 0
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
