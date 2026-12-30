//! A remembered search pattern (`spats[]`, `mr_pattern`) as owned data.
//!
//! The text and the ShaDa keys are shared by count: saving the patterns around a function or an
//! autocommand, and compiling a remembered pattern, take a count instead of a copy, and a slot
//! that gets another pattern meanwhile leaves the saved one whole.
use crate::value::abi_types::SearchOffset;
use core::{ffi::CStr, iter::once};
use reovim_base::change_list::ExtraFields;
use std::rc::Rc;

/// The text of a pattern with a NUL after it. The text itself may hold a NUL: a pattern from a
/// ShaDa file may.
#[derive(Clone)]
pub struct SharedText(Rc<[u8]>);

impl SharedText {
    pub fn new(text: &[u8]) -> Self {
        Self(text.iter().copied().chain(once(0)).collect())
    }

    /// The whole text, without the NUL after it.
    pub fn bytes(&self) -> &[u8] {
        &self.0[..self.0.len() - 1]
    }

    /// The text as C reads it: up to its first NUL.
    pub fn as_cstr(&self) -> &CStr {
        CStr::from_bytes_until_nul(&self.0).unwrap_or_default()
    }

    /// The address the C entry points hand out. It is valid until the pattern is replaced, and
    /// only to be read.
    pub(crate) fn as_c_ptr(&self) -> *mut u8 {
        self.0.as_ptr().cast_mut()
    }
}

/// One of the two remembered patterns (`spats[RE_SEARCH]`, `spats[RE_SUBST]`).
#[derive(Clone)]
pub struct Pattern {
    /// `None` when nothing was searched for yet, or the pattern was cleared.
    pub text: Option<SharedText>,
    pub magic: bool,
    pub no_scs: bool,
    /// Came after a `;` and without a closing delimiter ("/foo/;/bar"): nvim counts its NUL as
    /// part of it, so a message that shows the pattern ends there.
    pub(super) unclosed: bool,
    pub timestamp: u64,
    pub offset: SearchOffset,
    pub extra: Option<ExtraFields>,
}

impl Pattern {
    /// No pattern, as the editor starts.
    pub(super) const EMPTY: Self = Self {
        text: None,
        magic: true,
        no_scs: false,
        unclosed: false,
        timestamp: 0,
        offset: SearchOffset::FORWARD,
        extra: None,
    };

    /// A pattern read from a ShaDa file.
    pub fn restored(
        text: Option<SharedText>,
        magic: bool,
        no_scs: bool,
        timestamp: u64,
        offset: SearchOffset,
        extra: Option<ExtraFields>,
    ) -> Self {
        Self {
            text,
            magic,
            no_scs,
            unclosed: false,
            timestamp,
            offset,
            extra,
        }
    }

    /// The whole text; empty when there is none.
    pub(super) fn bytes(&self) -> &[u8] {
        self.text.as_ref().map_or(&[], SharedText::bytes)
    }

    /// The text as C reads it; empty when there is none.
    pub(super) fn as_cstr(&self) -> &CStr {
        self.text.as_ref().map_or(c"", SharedText::as_cstr)
    }
}

#[cfg(test)]
mod tests {
    use super::{Pattern, SharedText};
    use std::rc::Rc;

    #[test]
    fn text_keeps_a_nul_inside_and_ends_in_one() {
        let text = SharedText::new(b"ab\0cd");
        assert_eq!(text.bytes(), b"ab\0cd");
        assert_eq!(text.as_cstr(), c"ab");
        assert_eq!(SharedText::new(b"").bytes(), b"");
        assert_eq!(SharedText::new(b"").as_cstr(), c"");
    }

    #[test]
    fn a_saved_pattern_outlives_the_slot_it_came_from() {
        let mut slot = Pattern {
            text: Some(SharedText::new(b"needle")),
            ..Pattern::EMPTY
        };
        let saved = slot.clone();
        slot.text = Some(SharedText::new(b"other"));
        assert_eq!(saved.bytes(), b"needle");
        assert_eq!(slot.as_cstr(), c"other");
        assert_eq!(Rc::strong_count(&saved.text.as_ref().unwrap().0), 1);
    }
}
