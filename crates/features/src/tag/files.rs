//! Filename results own their copies; tag lines and Native expansion frames remain borrowed.
use super::Pointers;
use core::{ffi::c_void, ptr};
#[repr(C)]
pub struct NameState {
    pub tags: *mut u8,
    pub next: *mut u8,
    pub initialized: i32,
    pub help_index: i32,
    pub context: *mut c_void,
}
impl Default for NameState {
    fn default() -> Self {
        Self {
            tags: ptr::null_mut(),
            next: ptr::null_mut(),
            initialized: 0,
            help_index: 0,
            context: ptr::null_mut(),
        }
    }
}
const PATH_FLAGS: u32 = crate::paths::HOST_PATH_FLAGS;
pub(super) const BUFFER_HELP: usize = 11170;
pub(super) const MAX_PATH: usize = 4096;
fn adjust_slashes_bytes(path: &mut [u8], normal: u8) {
    if path.len() > 2 && path[0] == b'`' && path[path.len() - 1] == b'`' {
        return;
    }
    let opposite = if normal == b'/' { b'\\' } else { b'/' };
    for b in path {
        if *b == opposite {
            *b = normal;
        }
    }
}
pub(super) fn adjust_slashes(path: *mut u8) {
    // SAFETY: `path` is a valid mutable NUL-terminated path string on the editor main thread.
    unsafe {
        if crate::paths::reovim_path_with_url(path) != 0 {
            return;
        }
        let len = crate::text::length(path);
        let slice = core::slice::from_raw_parts_mut(path, len);
        adjust_slashes_bytes(slice, crate::paths::native::separator_byte());
    }
}
use crate::allocation::reovim_xstrdup as duplicate;
pub(super) fn expand(
    mut filename: *mut u8,
    tag_file: *mut u8,
    expand: bool,
    frame: *mut c_void,
) -> *mut u8 {
    // SAFETY: `filename`, `tag_file`, and `frame` are valid main-thread tag/expand pointers.
    unsafe {
        let mut expanded = ptr::null_mut();
        if expand
            && crate::paths::reovim_path_wild(filename, PATH_FLAGS, 0)
            && crate::text_unicode::entry_vim_strchr(filename, b'`' as i32).is_null()
        {
            crate::completion::boundary::reovim_ExpandInit(frame);
            *frame
                .cast::<u8>()
                .add(crate::options::EXPAND_CONTEXT)
                .cast::<i32>() = 2;
            expanded = crate::completion::reovim_ExpandOne(frame, filename, ptr::null_mut(), 65, 2);
            if !expanded.is_null() {
                filename = expanded;
            }
        }
        let result;
        if (reovim_base::option_values::TAGRELATIVE.get()
            || *(*super::retired::curbuf_ptr())
                .cast::<u8>()
                .add(BUFFER_HELP)
                .cast::<bool>())
            && !crate::paths::reovim_path_abs_name(filename, PATH_FLAGS)
        {
            let tail = crate::paths::path_tail(tag_file);
            if tail != tag_file {
                result = crate::regex::alloc(MAX_PATH).cast::<u8>();
                let offset = tail.offset_from(tag_file) as usize;
                ptr::copy_nonoverlapping(tag_file, result, offset);
                crate::text::reovim_text_strlcpy(result.add(offset), filename, MAX_PATH - offset);
                super::retired::simplify_filename(result);
            } else {
                result = duplicate(filename);
            }
        } else {
            result = duplicate(filename);
        }
        crate::regex::free(expanded.cast());
        result
    }
}
pub(crate) fn reovim_tag_current_file(
    filename: *mut u8,
    end: *mut u8,
    tag_file: *mut u8,
    buffer_file: *mut u8,
    frame: *mut c_void,
) -> i32 {
    // SAFETY: `filename..=end`, `tag_file`, `buffer_file`, and `frame` are valid main-thread pointers.
    unsafe {
        if buffer_file.is_null() {
            return 0;
        }
        let saved = *end;
        *end = 0;
        let fullname = expand(filename, tag_file, true, frame);
        let result = super::retired::path_full_compare(fullname, buffer_file, true, true) & 1;
        crate::regex::free(fullname.cast());
        *end = saved;
        result
    }
}
pub(crate) fn reovim_tag_full_filename(tag: *mut Pointers, frame: *mut c_void) -> *mut u8 {
    // SAFETY: `tag` and `frame` are valid main-thread tag/expand pointers.
    unsafe {
        let saved = *(*tag).filename_end;
        *(*tag).filename_end = 0;
        let result = expand((*tag).filename, (*tag).tag_filename, false, frame);
        *(*tag).filename_end = saved;
        result
    }
}
pub(crate) fn reovim_tag_free_match() {
    super::retired::clear_tag_match_name();
}
pub(crate) fn reovim_tag_free_name(name: *mut NameState) {
    // SAFETY: Caller owns `name` on the editor main thread.
    unsafe {
        crate::regex::free((*name).tags.cast());
        crate::paths::file_search::vim_findfile_cleanup((*name).context.cast());
        (*name).context = ptr::null_mut();
        super::retired::clear_tag_fnames();
    }
}

#[cfg(test)]
mod tests {
    use super::adjust_slashes_bytes;

    #[test]
    fn adjust_slashes_bytes_normalizes_separators_and_preserves_backticks() {
        let mut unix_path = *b"a\\b\\c/d";
        adjust_slashes_bytes(&mut unix_path, b'/');
        assert_eq!(&unix_path, b"a/b/c/d");

        let mut win_path = *b"a/b\\c/d";
        adjust_slashes_bytes(&mut win_path, b'\\');
        assert_eq!(&win_path, b"a\\b\\c\\d");

        let mut backtick = *b"`a\\b`";
        adjust_slashes_bytes(&mut backtick, b'/');
        assert_eq!(&backtick, b"`a\\b`");
    }
}
