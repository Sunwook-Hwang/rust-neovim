//! Filename results own their copies; tag lines remain borrowed.
use super::Pointers;
use core::{
    ffi::{CStr, c_void},
    ptr,
};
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
use reovim_base::expand::{self, Expand};
/// The path of a tag's file, allocated: `wild` expands its wildcards, and a relative name counts
/// from the directory of the tags file when 'tagrelative' says so.
pub(super) fn expand(filename: &CStr, tag_file: &CStr, wild: bool) -> *mut u8 {
    let start = filename.as_ptr().cast::<u8>().cast_mut();
    // SAFETY: both names are borrowed for the whole call; the expansion only reads the pattern and
    // returns an allocated string or null, and the path buffer has room for `MAX_PATH` bytes.
    unsafe {
        let mut expanded = ptr::null_mut::<u8>();
        if wild
            && crate::paths::reovim_path_wild(start, PATH_FLAGS, 0)
            && !filename.to_bytes().contains(&b'`')
        {
            let mut xp = Expand {
                context: expand::FILES,
                ..Expand::initial()
            };
            let state = ptr::from_mut(&mut xp).cast();
            expanded = crate::completion::reovim_ExpandOne(state, start, ptr::null_mut(), 65, 2);
        }
        let name = if expanded.is_null() {
            filename.to_bytes()
        } else {
            CStr::from_ptr(expanded.cast()).to_bytes()
        };
        let from_tags_file = reovim_base::option_values::TAGRELATIVE.get()
            || *(*super::retired::curbuf_ptr())
                .cast::<u8>()
                .add(BUFFER_HELP)
                .cast::<bool>();
        let directory = if from_tags_file && !crate::paths::is_abs_name_bytes(name, PATH_FLAGS) {
            let tag_file = tag_file.to_bytes();
            &tag_file[..tag_file.len() - crate::paths::native::path_tail_slice(tag_file).len()]
        } else {
            &[]
        };
        let result;
        if directory.is_empty() {
            result = crate::allocation::xmemdupz(name.as_ptr().cast(), name.len()).cast::<u8>();
        } else {
            let mut path = [directory, name].concat();
            path.truncate(MAX_PATH - 1);
            result = crate::regex::alloc(MAX_PATH).cast::<u8>();
            ptr::copy_nonoverlapping(path.as_ptr(), result, path.len());
            *result.add(path.len()) = 0;
            super::retired::simplify_filename(result);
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
) -> i32 {
    // SAFETY: `filename..=end`, `tag_file` and `buffer_file` are valid main-thread pointers.
    unsafe {
        if buffer_file.is_null() {
            return 0;
        }
        let saved = *end;
        *end = 0;
        let fullname = expand(
            CStr::from_ptr(filename.cast()),
            CStr::from_ptr(tag_file.cast()),
            true,
        );
        let result = super::retired::path_full_compare(fullname, buffer_file, true, true) & 1;
        crate::regex::free(fullname.cast());
        *end = saved;
        result
    }
}
pub(crate) fn reovim_tag_full_filename(tag: *mut Pointers) -> *mut u8 {
    // SAFETY: `tag` is a valid main-thread tag.
    unsafe {
        let saved = *(*tag).filename_end;
        *(*tag).filename_end = 0;
        let result = expand(
            CStr::from_ptr((*tag).filename.cast()),
            CStr::from_ptr((*tag).tag_filename.cast()),
            false,
        );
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
