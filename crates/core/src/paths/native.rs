//! Path operations using the running editor's platform, options and allocator.
use super::compare::reovim_path_with_extension;
use super::directory::reovim_path_add_separator;
use super::generate::reovim_path_generate;
use super::retired::{
    MAXPATHL, PATHSEP_BYTE, PATHSEP_CHAR, PATHSEP_STR, PLATFORM, isalpha, os_dirname,
    utf8proc_grapheme_break_stateful,
};
use super::wildcard::reovim_path_free_wild;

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

pub unsafe fn directory_exists(path: *mut u8) -> bool {
    // SAFETY: Caller passes a valid NUL-terminated path buffer.
    unsafe {
        super::directory::reovim_path_directory_exists(
            path,
            PLATFORM,
            isalpha,
            crate::filesystem::reovim_os_isdir,
        )
    }
}

pub unsafe fn native_separator() -> u8 {
    PATHSEP_BYTE
}

pub unsafe fn full_into(name: *const u8, dst: *mut u8, capacity: usize) -> i32 {
    // SAFETY: Caller passes a NUL-terminated `name` and writable `dst` of `capacity` bytes.
    unsafe { super::resolve::reovim_path_full_name(name, dst, capacity, false, PLATFORM) }
}

pub unsafe fn after_separator(base: *const u8, end: *const u8) -> bool {
    // SAFETY: Caller guarantees `base` and `end` point within the same path buffer.
    unsafe { super::reovim_path_after_separator(base, end, PLATFORM) != 0 }
}

pub unsafe fn cwd(buf: *mut u8, len: usize) -> i32 {
    // SAFETY: Caller provides a writable `buf` of `len` bytes.
    unsafe { os_dirname(buf, len) }
}

pub unsafe fn is_absolute(name: *const u8) -> bool {
    // SAFETY: Caller passes a valid NUL-terminated path string.
    unsafe { super::absolute(name, PLATFORM) }
}

pub unsafe fn is_abs_name(name: *const u8) -> bool {
    // SAFETY: Caller passes a valid NUL-terminated path string.
    unsafe { super::reovim_path_abs_name(name, PLATFORM) }
}

pub unsafe fn next_component(name: *const u8) -> *const u8 {
    // SAFETY: Caller passes a valid NUL-terminated path string.
    unsafe { super::reovim_path_next(name, PLATFORM) }
}

pub unsafe fn shorten_dir(path: *mut u8, trim: i32) {
    // SAFETY: Caller passes a writable NUL-terminated path buffer on the main thread.
    unsafe {
        super::reovim_path_shorten_dir(
            path,
            trim,
            PLATFORM,
            isalpha,
            utf8proc_grapheme_break_stateful,
            crate::value::mbyte::arabic_shaping(),
        );
    }
}

pub unsafe fn adjust_slashes(_path: *mut u8) {}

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
    unsafe { super::resolve::reovim_path_fix_name(name, PLATFORM) }
}

pub unsafe fn expand_wildcards(
    count: i32,
    patterns: *mut *mut u8,
    num: *mut i32,
    files: *mut *mut *mut u8,
    flags: i32,
) -> i32 {
    // SAFETY: Caller provides `count` valid pattern pointers and writable `num`/`files` out-pointers.
    unsafe {
        super::expand::reovim_path_expand_wildcards(count, patterns, num, files, flags, PLATFORM)
    }
}

pub unsafe fn full_name(name: *const u8, force: bool) -> *mut u8 {
    // SAFETY: Caller passes a valid NUL-terminated path string.
    unsafe { super::resolve::reovim_path_save_full_name(name, force, PLATFORM) }
}

pub unsafe fn fnamecmp(first: *const u8, second: *const u8) -> i32 {
    // SAFETY: Caller passes valid NUL-terminated path strings.
    unsafe { super::compare::reovim_path_fnamecmp(first, second, PLATFORM) }
}

// Output storage and names follow gen_expand_wildcards/FreeWild ownership.
pub unsafe fn gen_expand_wildcards(
    count: i32,
    patterns: *mut *mut u8,
    num: *mut i32,
    files: *mut *mut *mut u8,
    flags: i32,
) -> i32 {
    // SAFETY: Caller provides `count` valid pattern pointers and writable `num`/`files` out-pointers.
    unsafe { reovim_path_generate(count, patterns, num, files, flags, PLATFORM) }
}

pub unsafe fn free_wild(count: i32, files: *mut *mut u8) {
    // SAFETY: `files` holds `count` heap-allocated strings from `gen_expand_wildcards`.
    unsafe { reovim_path_free_wild(count, files) }
}

pub unsafe fn path_with_extension(path: *const u8, extension: *const u8) -> bool {
    // SAFETY: Caller passes valid NUL-terminated `path` and `extension` strings.
    unsafe { reovim_path_with_extension(path, extension) }
}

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
        crate::grapheme::reovim_cluster_len(
            path,
            0,
            false,
            utf8proc_grapheme_break_stateful,
            crate::value::mbyte::arabic_shaping(),
        ) as usize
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
