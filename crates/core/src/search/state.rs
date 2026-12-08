//! Pattern slots and incremental highlights retain their canonical Native storage.
use super::Pattern;
use crate::ffi::libc_ext::strnlen;
use core::{
    ffi::{CStr, c_void},
    ptr,
};
/// `LSIZE`.
pub(crate) const LINE_CAPACITY: usize = 512;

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

export!(reovim_search_get_compiled, () -> *mut u8, { *super::retired::pattern() });
export!(reovim_search_free_patterns, () -> (), {
    for i in 0..2 {
        super::free_pattern(super::retired::patterns().add(i));
    }
    ptr::write_bytes(super::retired::patterns(), 0, 2);
    crate::allocation::xfree((*super::retired::pattern()).cast());
    *super::retired::pattern() = ptr::null_mut();
    super::retired::pattern_len().store(0, core::sync::atomic::Ordering::Relaxed);
});
export!(reovim_search_save_incremental, () -> (), {
    super::retired::saved_endcol().store(*super::retired::match_endcol(), core::sync::atomic::Ordering::Relaxed);
    super::retired::saved_lines().store(*super::retired::match_lines(), core::sync::atomic::Ordering::Relaxed);
});
export!(reovim_search_restore_incremental, () -> (), {
    *super::retired::match_endcol() = super::retired::saved_endcol().load(core::sync::atomic::Ordering::Relaxed);
    *super::retired::match_lines() = super::retired::saved_lines().load(core::sync::atomic::Ordering::Relaxed);
});
export!(reovim_search_last_pattern, () -> *mut u8, {
    (*super::retired::patterns()).pattern
});
export!(reovim_search_last_pattern_len, () -> usize, {
    (*super::retired::patterns()).len
});
export!(reovim_search_ignorecase, (pat: *mut u8) -> i32, {
    super::reovim_ignorecase_opt(pat, *super::retired::ignorecase(), *super::retired::smartcase())
});
/// # Safety
/// Host addresses and inputs obey the canonical Native slot and ownership contracts.
pub unsafe fn reovim_search_last_character() -> *const u8 {
    super::retired::char_bytes()
}
pub fn reovim_search_character_forward() -> i32 {
    i32::from(super::retired::last_direction().load(core::sync::atomic::Ordering::Relaxed) == 1)
}
pub fn reovim_search_character_until() -> i32 {
    i32::from(super::retired::last_until().load(core::sync::atomic::Ordering::Relaxed))
}
pub fn reovim_search_set_character_direction(direction: i32) {
    super::retired::last_direction().store(direction, core::sync::atomic::Ordering::Relaxed);
}
pub fn reovim_search_set_character_until(until: i32) {
    super::retired::last_until().store(until != 0, core::sync::atomic::Ordering::Relaxed);
}
export!(reovim_search_last_used_pattern, () -> *mut u8, {
    (*super::retired::patterns().add(
        super::retired::last_index().load(core::sync::atomic::Ordering::Relaxed) as usize,
    ))
    .pattern
});
export!(reovim_search_reset_direction, () -> (), {
    (*super::retired::patterns()).offset.dir = b'/';
    crate::upcalls_l4_eval::reovim_upcall_l4e_v_set_nr(super::retired::VV_SEARCHFORWARD, 1);
});
export!(reovim_search_set_direction, (direction: i32) -> (), {
    (*super::retired::patterns()).offset.dir = direction as u8;
});
export!(reovim_search_set_forward, () -> (), {
    crate::upcalls_l4_eval::reovim_upcall_l4e_v_set_nr(
        super::retired::VV_SEARCHFORWARD,
        i64::from((*super::retired::patterns()).offset.dir == b'/'),
    );
});
export!(reovim_search_find_match_default, (oap: *mut c_void, initial: i32) -> *mut crate::value::mbyte::Position, {
    super::reovim_findmatchlimit(oap, initial, 0, 0)
});
export!(reovim_search_line_white, (line: i32) -> bool, {
    let p = crate::storage::memline::native::ml_get_buf(*super::retired::current_buf(), line);
    is_line_white(CStr::from_ptr(p.cast()).to_bytes())
});
export!(reovim_search_copy_line, (line: i32, buffer: *mut u8) -> *mut u8, {
    let source = crate::storage::memline::native::ml_get_buf(*super::retired::current_buf(), line);
    let copied = strnlen(source.cast(), LINE_CAPACITY - 1);
    ptr::copy_nonoverlapping(source, buffer, copied);
    *buffer.add(copied) = 0;
    buffer
});
export!(reovim_search_get_pattern, (pat: *mut Pattern) -> (), {
    ptr::copy(super::retired::patterns(), pat, 1);
});
export!(reovim_search_get_substitute, (pat: *mut Pattern) -> (), {
    ptr::copy(super::retired::patterns().add(1), pat, 1);
    ptr::write_bytes(ptr::addr_of_mut!((*pat).offset), 0, 1);
});
export!(reovim_search_pattern_timestamp, (substitute: bool) -> u64, {
    (*super::retired::patterns().add(usize::from(substitute))).timestamp
});
export!(reovim_search_pattern_cleared, (substitute: bool) -> bool, {
    (*super::retired::patterns().add(usize::from(substitute))).pattern.is_null()
});
export!(reovim_search_set_pattern, (pat: Pattern) -> (), {
    super::free_pattern(super::retired::patterns());
    super::retired::patterns().write(pat);
    crate::upcalls_l4_eval::reovim_upcall_l4e_v_set_nr(
        super::retired::VV_SEARCHFORWARD,
        i64::from((*super::retired::patterns()).offset.dir == b'/'),
    );
});
export!(reovim_search_set_substitute, (pat: Pattern) -> (), {
    super::free_pattern(super::retired::patterns().add(1));
    super::retired::patterns().add(1).write(pat);
    ptr::write_bytes(ptr::addr_of_mut!((*super::retired::patterns().add(1)).offset), 0, 1);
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
}
