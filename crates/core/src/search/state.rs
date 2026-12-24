//! The remembered patterns, the character searches and the incremental highlight, for callers.
use super::{Offset, Pattern, SearchPattern, SharedText, retired::PatternSlot};
use core::{
    ffi::{CStr, c_void},
    ptr,
    sync::atomic::Ordering,
};
/// `LSIZE`.
pub(crate) const LINE_CAPACITY: usize = 512;

/// Copies at most `dst.len() - 1` bytes from `src` into `dst`, stopping at any NUL byte,
/// and NUL-terminates `dst`. Returns the number of bytes copied.
pub(crate) fn copy_cstr_bounded(src: &[u8], dst: &mut [u8]) -> usize {
    if dst.is_empty() {
        return 0;
    }
    let limit = dst.len() - 1;
    let len = src
        .iter()
        .take(limit)
        .position(|&b| b == 0)
        .unwrap_or_else(|| src.len().min(limit));
    dst[..len].copy_from_slice(&src[..len]);
    dst[len] = 0;
    len
}

/// Returns `true` if `line` contains only ASCII spaces and tabs.
pub(crate) fn is_line_white(line: &[u8]) -> bool {
    line.iter().all(|&b| matches!(b, b' ' | b'\t'))
}

macro_rules! export {
    ($name:ident,($($arg:ident:$ty:ty),*)->$ret:ty,$body:block) => {
        /// # Safety
        /// Host addresses and inputs obey the canonical Native slot and ownership contracts.
        pub unsafe fn $name($($arg:$ty),*) -> $ret {
            // SAFETY: Caller guarantees canonical editor search state and pointer contracts.
            unsafe { $body }
        }
    };
}

/// The address of a text that a slot holds, for C: valid until the pattern is replaced.
fn lent(text: Option<&SharedText>) -> *mut u8 {
    text.map_or(ptr::null_mut(), SharedText::as_c_ptr)
}
pub fn reovim_search_get_compiled() -> *mut u8 {
    lent(super::retired::compiled().as_ref())
}
pub fn reovim_search_free_patterns() {
    super::retired::clear_patterns();
}
pub fn reovim_search_save_incremental() {
    super::retired::save_incremental_match();
}
pub fn reovim_search_restore_incremental() {
    super::retired::restore_incremental_match();
}
pub fn reovim_search_last_pattern() -> *mut u8 {
    super::retired::read_slot(PatternSlot::Search, |pat| lent(pat.text.as_ref()))
}
pub fn reovim_search_last_pattern_len() -> usize {
    super::retired::read_slot(PatternSlot::Search, |pat| pat.bytes().len())
}
export!(reovim_search_ignorecase, (pat: *mut u8) -> i32, {
    super::reovim_ignorecase_opt(pat, i32::from(reovim_base::option_values::IGNORECASE.get()), i32::from(reovim_base::option_values::SMARTCASE.get()))
});
pub fn reovim_search_last_character() -> *const u8 {
    super::retired::char_bytes()
}
pub fn reovim_search_character_forward() -> i32 {
    i32::from(super::retired::last_direction().load(Ordering::Relaxed) == 1)
}
pub fn reovim_search_character_until() -> i32 {
    i32::from(super::retired::last_until().load(Ordering::Relaxed))
}
pub fn reovim_search_set_character_direction(direction: i32) {
    super::retired::last_direction().store(direction, Ordering::Relaxed);
}
pub fn reovim_search_set_character_until(until: i32) {
    super::retired::last_until().store(until != 0, Ordering::Relaxed);
}
/// The pattern used last, for searching or for ":s".
pub fn last_used_pattern() -> Option<SharedText> {
    let slot = PatternSlot::from_index(super::retired::last_index().load(Ordering::Relaxed));
    super::retired::read_slot(slot, |pat| pat.text.clone())
}
pub fn reovim_search_last_used_pattern() -> *mut u8 {
    lent(last_used_pattern().as_ref())
}
pub fn reovim_search_reset_direction() {
    reovim_search_set_direction(i32::from(b'/'));
    reovim_search_set_forward();
}
pub fn reovim_search_set_direction(direction: i32) {
    super::retired::update_slot(PatternSlot::Search, |pat| pat.offset.dir = direction as u8);
}
pub fn reovim_search_set_forward() {
    let dir = super::retired::read_slot(PatternSlot::Search, |pat| pat.offset.dir == b'/');
    // SAFETY: `VV_SEARCHFORWARD` is a valid numeric vim variable index on the main thread.
    unsafe {
        crate::upcalls_l4_eval::reovim_upcall_l4e_v_set_nr(
            super::retired::VV_SEARCHFORWARD,
            dir.into(),
        );
    }
}
export!(reovim_search_find_match_default, (oap: *mut c_void, initial: i32) -> *mut crate::value::mbyte::Position, {
    super::reovim_findmatchlimit(oap, initial, 0, 0)
});
pub fn reovim_search_line_white(line: i32) -> bool {
    let buf = crate::value::window::host::curbuf_live().map_or(ptr::null_mut(), |b| b.as_ptr());
    // SAFETY: Reads NUL-terminated line `line` from the live current buffer on the main thread.
    unsafe {
        let p = crate::storage::memline::native::ml_get_buf(buf, line);
        is_line_white(CStr::from_ptr(p.cast()).to_bytes())
    }
}
export!(reovim_search_copy_line, (line: i32, buffer: *mut u8) -> *mut u8, {
    let buf = crate::value::window::host::curbuf_live().map_or(ptr::null_mut(), |b| b.as_ptr());
    let source = crate::storage::memline::native::ml_get_buf(buf, line);
    let src = CStr::from_ptr(source.cast()).to_bytes();
    let dst = core::slice::from_raw_parts_mut(buffer, LINE_CAPACITY);
    copy_cstr_bounded(src, dst);
    buffer
});
/// The remembered pattern. The one of ":s" has no offset.
pub fn remembered_pattern(substitute: bool) -> Pattern {
    let mut pat = super::retired::pattern_slot(PatternSlot::from_is_substitute(substitute));
    if substitute {
        pat.offset = Offset::NONE;
    }
    pat
}
/// Remembers `pat` in place of the pattern before it.
pub fn remember_pattern(substitute: bool, mut pat: Pattern) {
    if substitute {
        pat.offset = Offset::NONE;
    }
    super::retired::update_slot(PatternSlot::from_is_substitute(substitute), |slot| {
        *slot = pat
    });
    if !substitute {
        reovim_search_set_forward();
    }
}
export!(reovim_search_get_pattern, (pat: *mut SearchPattern) -> (), {
    *pat = remembered_pattern(false).as_c_layout();
});
export!(reovim_search_get_substitute, (pat: *mut SearchPattern) -> (), {
    *pat = remembered_pattern(true).as_c_layout();
});
pub fn reovim_search_pattern_timestamp(substitute: bool) -> u64 {
    super::retired::read_slot(PatternSlot::from_is_substitute(substitute), |pat| {
        pat.timestamp
    })
}
pub fn reovim_search_pattern_cleared(substitute: bool) -> bool {
    super::retired::read_slot(PatternSlot::from_is_substitute(substitute), |pat| {
        pat.text.is_none()
    })
}
export!(reovim_search_set_pattern, (pat: SearchPattern) -> (), {
    remember_pattern(false, Pattern::from_c_layout(pat));
});
export!(reovim_search_set_substitute, (pat: SearchPattern) -> (), {
    remember_pattern(true, Pattern::from_c_layout(pat));
});
pub fn reovim_search_set_last_used(substitute: bool) {
    super::retired::last_index()
        .store(i32::from(substitute), core::sync::atomic::Ordering::Relaxed);
}
pub fn reovim_search_used_last() -> bool {
    super::retired::last_index().load(core::sync::atomic::Ordering::Relaxed) == 0
}

#[cfg(test)]
mod tests {
    use super::{
        is_line_white, reovim_search_character_forward, reovim_search_character_until,
        reovim_search_set_character_direction, reovim_search_set_character_until,
        reovim_search_set_last_used, reovim_search_used_last,
    };

    #[test]
    fn line_white_recognizes_spaces_and_tabs_only() {
        assert!(is_line_white(b""));
        assert!(is_line_white(b"   \t\t "));
        assert!(!is_line_white(b"  a "));
        assert!(!is_line_white(b"\n"));
    }

    #[test]
    fn atomic_search_state_accessors_round_trip() {
        reovim_search_set_character_direction(-1);
        assert_eq!(reovim_search_character_forward(), 0);
        reovim_search_set_character_direction(1);
        assert_eq!(reovim_search_character_forward(), 1);

        reovim_search_set_character_until(0);
        assert_eq!(reovim_search_character_until(), 0);
        reovim_search_set_character_until(1);
        assert_eq!(reovim_search_character_until(), 1);

        reovim_search_set_last_used(true);
        assert!(!reovim_search_used_last());
        reovim_search_set_last_used(false);
        assert!(reovim_search_used_last());
    }

    #[test]
    fn copy_cstr_bounded_truncates_and_nul_terminates() {
        use super::copy_cstr_bounded;
        let mut dst = [0xffu8; 6];
        assert_eq!(copy_cstr_bounded(b"hi", &mut dst), 2);
        assert_eq!(&dst[..3], b"hi\0");
        assert_eq!(copy_cstr_bounded(b"abcdefg", &mut dst), 5);
        assert_eq!(&dst, b"abcde\0");
        assert_eq!(copy_cstr_bounded(b"xy\0z", &mut dst), 2);
        assert_eq!(&dst[..3], b"xy\0");
    }

    #[test]
    fn pattern_slot_safe_accessors_and_lastc_atomic_round_trip() {
        use super::{
            PatternSlot, reovim_search_last_pattern, reovim_search_last_pattern_len,
            reovim_search_last_used_pattern, reovim_search_pattern_cleared,
            reovim_search_pattern_timestamp, reovim_search_set_direction,
            reovim_search_set_last_used,
        };
        use core::sync::atomic::Ordering;

        assert_eq!(PatternSlot::from_is_substitute(false), PatternSlot::Search);
        assert_eq!(
            PatternSlot::from_is_substitute(true),
            PatternSlot::Substitute
        );
        assert_eq!(PatternSlot::from_index(0), PatternSlot::Search);
        assert_eq!(PatternSlot::from_index(1), PatternSlot::Substitute);

        let saved_lastc = super::super::retired::last_char().load(Ordering::Relaxed);
        assert!(reovim_search_last_used_pattern().is_null());
        assert!(reovim_search_last_pattern().is_null());
        super::super::retired::update_slot(PatternSlot::Search, |pat| {
            pat.text = Some(super::SharedText::new(b"twelve bytes"));
            pat.timestamp = 99;
        });
        reovim_search_set_direction(i32::from(b'?'));
        assert_eq!(reovim_search_last_pattern_len(), 12);
        assert_eq!(reovim_search_pattern_timestamp(false), 99);
        assert!(!reovim_search_pattern_cleared(false));
        assert!(reovim_search_pattern_cleared(true));
        assert_eq!(super::remembered_pattern(false).offset.dir, b'?');
        assert_eq!(super::remembered_pattern(true).offset.dir, 0);
        reovim_search_set_last_used(false);
        assert_eq!(
            reovim_search_last_used_pattern(),
            reovim_search_last_pattern()
        );

        super::super::retired::last_char().store(b'x', Ordering::Relaxed);
        assert_eq!(
            super::super::retired::last_char().load(Ordering::Relaxed),
            b'x'
        );

        super::reovim_search_free_patterns();
        super::super::retired::last_char().store(saved_lastc, Ordering::Relaxed);
    }
}
