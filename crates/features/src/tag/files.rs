//! Filename results own their copies; tag lines remain borrowed.
use super::TagLine;
use core::{
    ffi::{CStr, c_void},
    ptr,
};
use std::ffi::CString;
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
/// Gives `path` the separators of the system, unless it is a URL.
pub(super) fn adjust_slashes(path: &mut [u8]) {
    if reovim_base::paths::with_url_bytes(path) == 0 {
        adjust_slashes_bytes(path, crate::paths::native::separator_byte());
    }
}
use reovim_base::expand;
/// The path of a tag's file: `wild` expands its wildcards, and a relative name counts from the
/// directory of the tags file when 'tagrelative' says so.
pub(super) fn expand(filename: &[u8], tag_file: &[u8], wild: bool) -> CString {
    let c_string = |path: Vec<u8>| CString::new(path).expect("no part of a tag has a NUL");
    let expanded = if wild
        && reovim_base::paths::wild_bytes(filename, PATH_FLAGS, 0)
        && !filename.contains(&b'`')
    {
        crate::completion::expand_text(expand::FILES, &c_string(filename.to_vec()), 65, 2)
    } else {
        None
    };
    let name = expanded.as_deref().map_or(filename, CStr::to_bytes);
    let from_tags_file = reovim_base::option_values::TAGRELATIVE.get()
        || crate::value::window::host::curbuf_live()
            .is_some_and(|b| b.read(reovim_state::typed_refs::buf::HELP));
    let directory = if from_tags_file && !crate::paths::is_abs_name_bytes(name, PATH_FLAGS) {
        &tag_file[..tag_file.len() - crate::paths::native::path_tail_slice(tag_file).len()]
    } else {
        &[]
    };
    if directory.is_empty() {
        return c_string(name.to_vec());
    }
    let mut path = [directory, name].concat();
    path.truncate(MAX_PATH - 1);
    path.push(0);
    // SAFETY: the path ends with a NUL, and making it simpler never makes it longer.
    unsafe { super::retired::simplify_filename(path.as_mut_ptr()) };
    // The length it returns can be the one of a longer path: the NUL counts.
    path.truncate(memchr::memchr(0, &path).unwrap_or(path.len()));
    c_string(path)
}
/// Whether the tag of `filename` is in `buffer_file`.
pub(super) fn is_current_file(
    filename: &[u8],
    tag_file: &[u8],
    buffer_file: Option<&CStr>,
) -> bool {
    let Some(buffer_file) = buffer_file else {
        return false;
    };
    let fullname = expand(filename, tag_file, true);
    // SAFETY: both names end with a NUL and are only read.
    unsafe {
        super::retired::path_full_compare(
            fullname.as_ptr().cast_mut().cast(),
            buffer_file.as_ptr().cast_mut().cast(),
            true,
            true,
        ) & 1
            != 0
    }
}
/// The path of the file of `tag`, which is a line of `tag_file`.
pub(super) fn full_filename(tag: &TagLine<'_>, tag_file: &CStr) -> CString {
    expand(tag.filename(), tag_file.to_bytes(), false)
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
