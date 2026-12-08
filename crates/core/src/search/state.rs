//! Pattern slots and incremental highlights retain their canonical Native storage.
use super::{Pattern, retired::PatternSlot};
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

pub fn reovim_search_get_compiled() -> *mut u8 {
    super::retired::pattern().load(core::sync::atomic::Ordering::Relaxed)
}
pub fn reovim_search_free_patterns() {
    for slot in [PatternSlot::Search, PatternSlot::Substitute] {
        let mut pat = super::retired::pattern_slot(slot);
        super::free_pattern(&mut pat);
    }
    super::retired::clear_pattern_slots();
    let old = super::retired::pattern().swap(ptr::null_mut(), Ordering::Relaxed);
    super::retired::pattern_len().store(0, Ordering::Relaxed);
    // SAFETY: `old` was allocated via `xmalloc` (or is null) and is no longer referenced.
    unsafe {
        crate::allocation::xfree(old.cast());
    }
}
pub fn reovim_search_save_incremental() {
    // SAFETY: Called on the editor main thread where incremental match globals are exclusively accessed.
    unsafe {
        super::retired::saved_endcol().store(*super::retired::match_endcol(), Ordering::Relaxed);
        super::retired::saved_lines().store(*super::retired::match_lines(), Ordering::Relaxed);
    }
}
pub fn reovim_search_restore_incremental() {
    // SAFETY: Called on the editor main thread where incremental match globals are exclusively accessed.
    unsafe {
        *super::retired::match_endcol() = super::retired::saved_endcol().load(Ordering::Relaxed);
        *super::retired::match_lines() = super::retired::saved_lines().load(Ordering::Relaxed);
    }
}
pub fn reovim_search_last_pattern() -> *mut u8 {
    super::retired::pattern_slot(PatternSlot::Search).pattern
}
pub fn reovim_search_last_pattern_len() -> usize {
    super::retired::pattern_slot(PatternSlot::Search).len
}
export!(reovim_search_ignorecase, (pat: *mut u8) -> i32, {
    super::reovim_ignorecase_opt(pat, *super::retired::ignorecase(), *super::retired::smartcase())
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
pub fn reovim_search_last_used_pattern() -> *mut u8 {
    let slot = PatternSlot::from_index(super::retired::last_index().load(Ordering::Relaxed));
    super::retired::pattern_slot(slot).pattern
}
pub fn reovim_search_reset_direction() {
    super::retired::set_pattern_dir(PatternSlot::Search, b'/');
    reovim_search_set_forward();
}
pub fn reovim_search_set_direction(direction: i32) {
    super::retired::set_pattern_dir(PatternSlot::Search, direction as u8);
}
pub fn reovim_search_set_forward() {
    let dir = i64::from(super::retired::pattern_slot(PatternSlot::Search).offset.dir == b'/');
    // SAFETY: `VV_SEARCHFORWARD` is a valid numeric vim variable index on the main thread.
    unsafe {
        crate::upcalls_l4_eval::reovim_upcall_l4e_v_set_nr(super::retired::VV_SEARCHFORWARD, dir);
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
export!(reovim_search_get_pattern, (pat: *mut Pattern) -> (), {
    *pat = super::retired::pattern_slot(PatternSlot::Search);
});
export!(reovim_search_get_substitute, (pat: *mut Pattern) -> (), {
    let mut sub = super::retired::pattern_slot(PatternSlot::Substitute);
    sub.offset = super::retired::ZERO_OFFSET;
    *pat = sub;
});
pub fn reovim_search_pattern_timestamp(substitute: bool) -> u64 {
    super::retired::pattern_slot(PatternSlot::from_is_substitute(substitute)).timestamp
}
pub fn reovim_search_pattern_cleared(substitute: bool) -> bool {
    super::retired::pattern_slot(PatternSlot::from_is_substitute(substitute))
        .pattern
        .is_null()
}
/// # Safety
/// Caller guarantees `pat` holds valid owned pattern pointers on the editor main thread.
pub unsafe fn reovim_search_set_pattern(pat: Pattern) {
    let mut old = super::retired::pattern_slot(PatternSlot::Search);
    super::free_pattern(&mut old);
    super::retired::write_pattern_slot(PatternSlot::Search, pat);
    reovim_search_set_forward();
}
/// # Safety
/// Caller guarantees `pat` holds valid owned pattern pointers on the editor main thread.
pub unsafe fn reovim_search_set_substitute(mut pat: Pattern) {
    let mut old = super::retired::pattern_slot(PatternSlot::Substitute);
    super::free_pattern(&mut old);
    pat.offset = super::retired::ZERO_OFFSET;
    super::retired::write_pattern_slot(PatternSlot::Substitute, pat);
}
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

        let saved_search = super::super::retired::pattern_slot(PatternSlot::Search);
        let saved_sub = super::super::retired::pattern_slot(PatternSlot::Substitute);
        let saved_lastc = super::super::retired::last_char().load(Ordering::Relaxed);

        let mut p = saved_search;
        p.len = 12;
        p.timestamp = 99;
        super::super::retired::write_pattern_slot(PatternSlot::Search, p);
        reovim_search_set_direction(i32::from(b'?'));
        assert_eq!(reovim_search_last_pattern_len(), 12);
        assert_eq!(reovim_search_pattern_timestamp(false), 99);
        assert!(reovim_search_pattern_cleared(false));
        assert_eq!(
            super::super::retired::pattern_slot(PatternSlot::Search)
                .offset
                .dir,
            b'?'
        );
        reovim_search_set_last_used(false);
        assert!(reovim_search_last_used_pattern().is_null());
        assert!(reovim_search_last_pattern().is_null());

        super::super::retired::last_char().store(b'x', Ordering::Relaxed);
        assert_eq!(
            super::super::retired::last_char().load(Ordering::Relaxed),
            b'x'
        );

        super::super::retired::write_pattern_slot(PatternSlot::Search, saved_search);
        super::super::retired::write_pattern_slot(PatternSlot::Substitute, saved_sub);
        super::super::retired::last_char().store(saved_lastc, Ordering::Relaxed);
    }
}
