//! Tag file enumeration snapshots options while retaining file-search callback ownership.
use crate::paths::HOST_PATH_FLAGS;
use crate::paths::file_search::{Context, OptionParts, Start, split_stopdir_in_place};
use crate::value::window::host::curbuf_live;
use core::{
    ffi::{CStr, c_void},
    ptr,
};
use reovim_base::option_values::{HELPFILE, TAGS};
use reovim_base::text::strlcpy_bytes;
use reovim_state::typed_refs::buf;
use std::ffi::CString;
const RUNTIME_FLAGS: i32 = 1;
unsafe extern "C" fn found_cb(
    count: i32,
    names: *mut *mut u8,
    all: bool,
    _cookie: *mut c_void,
) -> bool {
    // SAFETY: Caller passes `count` valid NUL-terminated strings in `names`.
    unsafe {
        for i in 0..count {
            let src = CStr::from_ptr((*names.add(i as usize)).cast()).to_bytes();
            let mut copy = Vec::with_capacity(src.len() + 1);
            copy.extend_from_slice(src);
            if crate::paths::native::backslash_filenames() {
                super::files::adjust_slashes(&mut copy);
            }
            copy.push(0);
            crate::paths::identity::simplify(&mut copy, HOST_PATH_FLAGS);
            copy.truncate(CStr::from_bytes_until_nul(&copy).map_or(0, CStr::count_bytes) + 1);
            super::retired::push_tag_fname(copy);
            if !all {
                break;
            }
        }
        count > 0
    }
}
/// Goes through the tags files: those of 'tags', or for a help buffer those in the runtime path.
#[derive(Default)]
pub struct TagFiles {
    /// The parts of 'tags' that are not searched yet; `None` before the first file.
    parts: Option<OptionParts>,
    /// The search through the last part. It remembers the files that were found.
    search: Option<Context>,
    /// Whether `search` can have more files.
    walking: bool,
    help_index: usize,
}

impl Iterator for TagFiles {
    type Item = CString;

    /// The name of the next tags file.
    fn next(&mut self) -> Option<CString> {
        let started = self.parts.is_some();
        let parts = self.parts.get_or_insert_with(|| {
            let local = curbuf_live().map_or(&b""[..], |b| b.read_cstr_bytes(buf::TAGS));
            if local.is_empty() {
                OptionParts::new(TAGS.read().to_bytes())
            } else {
                OptionParts::new(local)
            }
        });
        if curbuf_live().is_some_and(|b| b.read(buf::HELP)) {
            if !started {
                find_help_tags();
            }
            return self.next_help();
        }
        loop {
            if self.walking {
                let found = self
                    .search
                    .as_mut()
                    .and_then(|search| search.next(HOST_PATH_FLAGS));
                if found.is_some() {
                    return found;
                }
                self.walking = false;
            }
            let Some(mut part) = parts.take(super::files::MAX_PATH - 1) else {
                self.search = None;
                return None;
            };
            let stops = split_stopdir_in_place(&mut part);
            let text = |from: usize| CStr::from_bytes_until_nul(&part[from..]).unwrap_or_default();
            let file = text(0).to_bytes();
            let tail = crate::paths::native::path_tail_slice(file).len();
            let (path, name) = file.split_at(file.len() - tail);
            let owned = |text: &[u8]| CString::new(text).expect("an option holds no NUL");
            let start = Start {
                path: &owned(path),
                name: &owned(name),
                stops: stops.map(text),
                level: 100,
                what: 0,
                tag: true,
                related: curbuf_live().and_then(|b| b.read_cstr(buf::FULL_NAME)),
            };
            self.search = Context::restarted(self.search.take(), start, HOST_PATH_FLAGS);
            self.walking = self.search.is_some();
        }
    }
}

impl TagFiles {
    /// The next tags file of the help: those of the runtime path, then the one of 'helpfile'.
    fn next_help(&mut self) -> Option<CString> {
        let count = super::retired::tag_fnames_len();
        if self.help_index > count {
            return None;
        }
        self.help_index += 1;
        let mut name = vec![0u8; super::files::MAX_PATH];
        if let Some(found) = super::retired::tag_fname_copy(self.help_index - 1) {
            strlcpy_bytes(&mut name, found.strip_suffix(&[0]).unwrap_or(&found));
        } else {
            let help = HELPFILE.read();
            let help = help.to_bytes();
            if help.is_empty() {
                self.help_index -= 1;
                return None;
            }
            let help = &help[..help.len().min(super::files::MAX_PATH - 5)];
            let tail = crate::paths::native::path_tail_slice(help).len();
            let mut path = [&help[..help.len() - tail], b"tags"].concat();
            if crate::paths::native::backslash_filenames() {
                super::files::adjust_slashes(&mut path);
            }
            strlcpy_bytes(&mut name, &path);
            let len = crate::paths::identity::simplify(&mut name, HOST_PATH_FLAGS);
            if super::retired::tag_fnames_contains(&name[..len]) {
                return None;
            }
        }
        Some(
            CStr::from_bytes_until_nul(&name)
                .unwrap_or_default()
                .to_owned(),
        )
    }
}

/// Looks for the tags files of the help in the runtime path.
fn find_help_tags() {
    super::retired::clear_tag_fnames();
    // SAFETY: the pattern is a constant, and `found_cb` gets the names it takes and no cookie.
    unsafe {
        crate::upcalls_l4_eval::reovim_upcall_l4e_do_in_runtimepath(
            c"doc/tags doc/tags-??".as_ptr().cast_mut().cast(),
            RUNTIME_FLAGS,
            found_cb,
            ptr::null_mut(),
        );
    }
}
