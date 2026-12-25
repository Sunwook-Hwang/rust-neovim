//! The tags that a `:help` subject matches.
use core::ffi::{CStr, c_char};
use reovim_base::help_subject::{escape_subject, lengths_without_languages, non_english_language};
use std::ffi::CString;

/// `TAG_HELP | TAG_NAMES | TAG_REGEXP | TAG_VERBOSE | TAG_NO_TAGFUNC`.
const FLAGS: i32 = 1 | 2 | 4 | 32 | 256;
/// `TAG_KEEP_LANG`: the language of the current help file goes first.
const KEEP_LANGUAGE: i32 = 128;
/// The longest pattern.
const PATTERN_MAX: usize = 1024;

/// The names of the tags, with their languages, best match first.
pub struct HelpTags(Vec<CString>);

impl HelpTags {
    pub fn find(subject: &[u8], keep_language: bool) -> Self {
        let mut pattern = escape_subject(subject);
        pattern.truncate(PATTERN_MAX);
        pattern.push(0);
        let flags = FLAGS | if keep_language { KEEP_LANGUAGE } else { 0 };
        let (mut count, mut names) = (0, core::ptr::null_mut());
        super::search::reovim_tag_find(
            pattern.as_mut_ptr(),
            &mut count,
            &mut names,
            flags,
            i32::MAX,
            core::ptr::null_mut(),
        );
        // SAFETY: the search hands over null or an array of `count` records, each a name and, as a
        // second string, its rank. They are copied before the array is freed.
        let mut tags: Vec<(CString, CString)> = unsafe {
            let records = if names.is_null() {
                &[]
            } else {
                core::slice::from_raw_parts(names, count as usize)
            };
            let copy = |&record: &*mut u8| {
                let name = CStr::from_ptr(record.cast::<c_char>());
                let rank = CStr::from_ptr(record.add(name.count_bytes() + 1).cast::<c_char>());
                (rank.to_owned(), name.to_owned())
            };
            let tags = records.iter().map(copy).collect();
            crate::paths::retired::entry_free_wild(count, names);
            tags
        };
        tags.sort();
        tags.truncate(super::search::MANY as usize);
        Self(tags.into_iter().map(|(_, name)| name).collect())
    }

    pub fn names(&self) -> impl ExactSizeIterator<Item = &CStr> {
        self.0.iter().map(CString::as_c_str)
    }

    /// The names as a completion shows them: without a language that says nothing.
    pub fn into_completion(self) -> Vec<CString> {
        let first = non_english_language(reovim_base::option_values::HELPLANG.read().to_bytes());
        let names: Vec<&[u8]> = self.0.iter().map(|name| name.to_bytes()).collect();
        let lengths: Vec<usize> = lengths_without_languages(&names, first);
        let shorten = |(name, len): (CString, usize)| {
            let mut name = name.into_bytes();
            name.truncate(len);
            CString::new(name).unwrap_or_default()
        };
        self.0.into_iter().zip(lengths).map(shorten).collect()
    }
}
