//! The tags that a `:help` subject matches.
use core::ffi::CStr;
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

/// Sorts as the text of `rank` with at least six digits does: Nvim compares the ranks as text.
fn rank_order(rank: i32) -> (u64, u32) {
    let rank = u64::from(rank.unsigned_abs());
    let digits = rank.checked_ilog10().unwrap_or(0).max(5) + 1;
    (rank * 10u64.pow(10 - digits), digits)
}

impl HelpTags {
    pub fn find(subject: &[u8], keep_language: bool) -> Self {
        let mut pattern = escape_subject(subject);
        pattern.truncate(PATTERN_MAX);
        let flags = FLAGS | if keep_language { KEEP_LANGUAGE } else { 0 };
        let pattern = CString::new(pattern).expect("no subject has a NUL");
        let found = super::search::find(&super::search::Search {
            pattern: &pattern,
            flags,
            minimum: i32::MAX,
            filename: None,
        })
        .unwrap_or_default();
        let mut tags: Vec<_> = found
            .help_names()
            .map(|(rank, name)| (rank_order(rank), name))
            .collect();
        tags.sort_unstable();
        tags.truncate(super::search::MANY as usize);
        Self(tags.into_iter().map(|(_, name)| name.to_owned()).collect())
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

#[cfg(test)]
mod tests {
    use super::rank_order;

    #[test]
    fn ranks_sort_as_their_text() {
        let ranks = [
            0,
            7,
            42,
            99_999,
            100_000,
            999_999,
            1_000_000,
            1_000_001,
            9_999_999,
            i32::MAX,
        ];
        for a in ranks {
            for b in ranks {
                let text = format!("{a:06}").cmp(&format!("{b:06}"));
                assert_eq!(rank_order(a).cmp(&rank_order(b)), text, "{a} {b}");
            }
        }
    }
}
