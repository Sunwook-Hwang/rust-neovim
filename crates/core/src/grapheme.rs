//! Neovim byte clusters with borrowed utf8proc rules and option snapshots.
use crate::utf8::byte_length;
use std::ffi::c_int;
type Compose = unsafe extern "C" fn(*const u8, *const u8, *mut i32) -> bool;

#[inline]
unsafe fn cluster_length<const BOUNDED: bool>(
    p: *const u8,
    size: usize,
    compose: Compose,
) -> c_int {
    // SAFETY: exported entry points guarantee a bounded or terminated string.
    unsafe {
        if size == 0 || *p == 0 {
            return 0;
        }
        let first = *p;
        if first < 0x80 && (size == 1 || *p.add(1) < 0x80) {
            return 1;
        }
        cluster_from_length::<BOUNDED>(p, size, byte_length(p, size), compose)
    }
}

// Reuse the first decoding pass when the caller also needs the character.
#[inline]
pub(crate) unsafe fn cluster_from_length<const BOUNDED: bool>(
    p: *const u8,
    size: usize,
    len: usize,
    compose: Compose,
) -> c_int {
    unsafe {
        cluster_from_length_with::<BOUNDED>(p, size, len, |first, second, state| {
            compose(first, second, state)
        })
    }
}

// Rust owners can borrow their composing state without a C callback adapter.
#[inline]
pub(crate) unsafe fn cluster_from_length_with<const BOUNDED: bool>(
    p: *const u8,
    size: usize,
    mut len: usize,
    mut compose: impl FnMut(*const u8, *const u8, *mut i32) -> bool,
) -> c_int {
    // SAFETY: caller supplies the same byte length and bounds as cluster_length.
    unsafe {
        let first = *p;
        if first == 0 {
            return 0;
        }
        if (len == 1 && first >= 0x80) || len > size {
            return 1;
        }
        let (mut prev, mut state) = (0, 0);
        while len < size {
            if *p.add(len) < 0x80 {
                break;
            }
            let next_len = if BOUNDED {
                let next = byte_length(p.add(len), size - len);
                if next > size - len {
                    break;
                }
                next
            } else {
                0
            };
            if !compose(p.add(prev), p.add(len), &mut state) {
                break;
            }
            prev = len;
            len += if BOUNDED {
                next_len
            } else {
                byte_length(p.add(len), usize::MAX)
            };
        }
        len as c_int
    }
}

/// Return the first cluster's byte length, keeping the host's Unicode rules.
///
/// # Safety
/// `p` must be a readable NUL-terminated byte string whose first cluster fits
/// in `c_int`. `compose` must implement the host's composing predicate, may
/// read only within the provided terminated string, and must not unwind or
/// retain the state pointer. Legacy 5/6-byte encodings are intentionally kept.
pub unsafe extern "C" fn reovim_utfc_ptr2len(p: *const u8, compose: Compose) -> c_int {
    // SAFETY: the caller provides a terminated string and valid callback.
    unsafe { cluster_length::<false>(p, usize::MAX, compose) }
}

/// Return the first cluster's byte length within `size`, or zero for size <= 0.
///
/// # Safety
/// For positive size, `p` must point to `size` readable bytes or a shorter
/// NUL-terminated string. The callback must obey the same contract as above.
/// Each non-ASCII next character is checked for truncation before the callback.
pub unsafe extern "C" fn reovim_utfc_ptr2len_len(
    p: *const u8,
    size: c_int,
    compose: Compose,
) -> c_int {
    if size <= 0 {
        return 0;
    }
    // SAFETY: the caller supplies a bounded/terminated string and callback.
    unsafe { cluster_length::<true>(p, size as usize, compose) }
}

/// utf8proc's stateful break predicate. The state pointer may be null.
pub type Break = unsafe extern "C" fn(i32, i32, *mut i32) -> bool;

/// Pure-Rust `utf8proc_grapheme_break_stateful` (2.11.3) behind the [`Break`] callback ABI.
///
/// # Safety
/// `state` is null or points to a writable `int32_t` grapheme state, as in utf8proc.
pub(crate) unsafe extern "C" fn utf8proc_grapheme_break_stateful(
    c1: i32,
    c2: i32,
    state: *mut i32,
) -> bool {
    // SAFETY: the caller passes null or a valid exclusive state pointer (utf8proc contract).
    crate::utf8proc::grapheme_break_stateful(c1, c2, unsafe { state.as_mut() })
}

/// Pure-Rust `utf8proc_grapheme_break` (2.11.3) for callback slots taking a pair predicate.
pub(crate) extern "C" fn utf8proc_grapheme_break(c1: i32, c2: i32) -> bool {
    crate::utf8proc::grapheme_break(c1, c2)
}

#[inline(always)]
fn maycombine(two: i32, arabic: bool) -> bool {
    arabic && matches!(two, 0x0622 | 0x0623 | 0x0625 | 0x0627)
}

pub extern "C" fn reovim_arabic_maycombine(two: i32, arabic: bool) -> bool {
    maycombine(two, arabic)
}

pub extern "C" fn reovim_arabic_combine(one: i32, two: i32, arabic: bool) -> bool {
    one == 0x0644 && maycombine(two, arabic)
}

#[inline(always)]
pub(crate) unsafe fn composes(
    first: i32,
    second: i32,
    state: *mut i32,
    breaks: Break,
    arabic: bool,
) -> bool {
    // SAFETY: the host predicate accepts these codes and the caller's state.
    unsafe { !breaks(first, second, state) || (first == 0x0644 && maycombine(second, arabic)) }
}

/// # Safety
/// breaks implements utf8proc with a nullable state pointer and does not retain it.
pub unsafe extern "C" fn reovim_iscomposing(
    first: i32,
    second: i32,
    state: *mut i32,
    breaks: Break,
    arabic: bool,
) -> bool {
    // SAFETY: caller supplies the host predicate and valid optional state.
    unsafe { composes(first, second, state, breaks, arabic) }
}

/// # Safety
/// first/second are terminated through their first decoding boundary; breaks and
/// state obey reovim_iscomposing's contract.
pub unsafe extern "C" fn reovim_composinglike(
    first: *const u8,
    second: *const u8,
    state: *mut i32,
    breaks: Break,
    arabic: bool,
) -> bool {
    // SAFETY: caller supplies readable character boundaries and valid callback.
    unsafe {
        *second >= 128
            && composes(
                crate::utf8::reovim_utf_ptr2char(first),
                crate::utf8::reovim_utf_ptr2char(second),
                state,
                breaks,
                arabic,
            )
    }
}

// The first decode is reused by both width calculation and cluster traversal.
#[inline(always)]
pub(crate) unsafe fn decoded_cluster<const BOUNDED: bool>(
    p: *const u8,
    size: usize,
    first: (usize, i32),
    breaks: Break,
    arabic: bool,
) -> usize {
    // SAFETY: caller supplies the first decode and bounded/terminated bytes.
    unsafe {
        let (mut len, mut previous) = first;
        if len == 1 && *p >= 128 {
            return 1;
        }
        let mut state = 0;
        while len < size && *p.add(len) >= 128 {
            let Some((next_len, next)) = crate::render::decode_bounded(
                p.add(len),
                if BOUNDED { size - len } else { usize::MAX },
            ) else {
                break;
            };
            if !composes(previous, next, &mut state, breaks, arabic) {
                break;
            }
            previous = next;
            len += next_len;
        }
        len
    }
}

/// # Safety
/// For bounded traversal, p has size readable bytes or an earlier NUL; unbounded
/// traversal requires a NUL-terminated cluster. breaks obeys the host rules.
pub unsafe extern "C" fn reovim_cluster_len(
    p: *const u8,
    size: i32,
    bounded: bool,
    breaks: Break,
    arabic: bool,
) -> i32 {
    // SAFETY: reads stay within the bound or first terminated cluster.
    unsafe {
        if bounded && size <= 0 {
            return 0;
        }
        if *p == 0 {
            return 0;
        }
        let max = if bounded { size as usize } else { usize::MAX };
        let Some(first) = crate::render::decode_bounded(p, max) else {
            return 1;
        };
        if bounded {
            decoded_cluster::<true>(p, max, first, breaks, arabic) as i32
        } else {
            decoded_cluster::<false>(p, max, first, breaks, arabic) as i32
        }
    }
}

pub(crate) unsafe fn cluster_len_with(p: *const u8, breaks: Break, arabic: bool) -> i32 {
    unsafe {
        if *p == 0 {
            return 0;
        }
        if *p < 0x80 && *p.add(1) < 0x80 {
            return 1;
        }
        reovim_cluster_len(p, 0, false, breaks, arabic)
    }
}

pub(crate) unsafe fn utfc_ptr2len(p: *const u8) -> i32 {
    unsafe {
        let m = &*crate::os_shell::message_host();
        cluster_len_with(p, m.breaks(), *m.arabic() != 0 && *m.bidi() == 0)
    }
}

pub extern "C" fn reovim_prop_is_emojilike(class: i32) -> bool {
    matches!(class, 11 | 19)
}
pub extern "C" fn reovim_utf_eat_space(character: i32) -> bool {
    matches!(character,0x2000..=0x206f|0x2e00..=0x2e7f|0x3000..=0x303f|0xff01..=0xff0f|0xff1a..=0xff20|0xff3b..=0xff40|0xff5b..=0xff65)
}
pub extern "C" fn reovim_utf_byte2len(byte: i32) -> i32 {
    crate::utf8::lead_length(byte as u8) as i32
}
pub extern "C" fn reovim_utf_iscomposing_legacy(category: i32) -> bool {
    matches!(category, 6 | 8)
}
/// # Safety
/// The callback implements the native utf8proc Unicode pair predicate.
pub unsafe extern "C" fn reovim_utf_iscomposing_first(
    character: i32,
    breaks: unsafe extern "C" fn(i32, i32) -> bool,
) -> bool {
    unsafe { character >= 128 && !breaks(32, character) }
}

#[cfg(test)]
mod tests {
    use super::*;
    unsafe extern "C" fn never(_: *const u8, _: *const u8, _: *mut i32) -> bool {
        false
    }
    #[test]
    fn keeps_invalid_and_truncated_bytes_and_legacy_lengths() {
        unsafe {
            assert_eq!(reovim_utfc_ptr2len_len(std::ptr::null(), -1, never), 0);
            assert_eq!(reovim_utfc_ptr2len(c"".as_ptr().cast(), never), 0);
            assert_eq!(reovim_utfc_ptr2len(c"A".as_ptr().cast(), never), 1);
            assert_eq!(reovim_utfc_ptr2len(c"\xe2".as_ptr().cast(), never), 1);
            assert_eq!(reovim_utfc_ptr2len_len(b"\xe2\x82".as_ptr(), 2, never), 1);
            assert_eq!(
                reovim_utfc_ptr2len(c"\xfc\x80\x80\x80\x80\x80".as_ptr().cast(), never),
                6
            );
        }
    }
    #[test]
    fn truncated_next_character_never_reaches_composing_callback() {
        unsafe extern "C" fn must_not_call(_: *const u8, _: *const u8, _: *mut i32) -> bool {
            panic!("incomplete character must be excluded")
        }
        unsafe {
            assert_eq!(
                reovim_utfc_ptr2len_len(b"a\xe2\x82".as_ptr(), 3, must_not_call),
                1
            );
        }
    }
    #[test]
    fn cluster_len_with_handles_ascii_fast_path_and_clusters() {
        unsafe extern "C" fn always_break(_: i32, _: i32, _: *mut i32) -> bool {
            true
        }
        unsafe extern "C" fn join_combining(_: i32, next: i32, _: *mut i32) -> bool {
            next != 0x0301
        }
        unsafe {
            assert_eq!(
                cluster_len_with(c"".as_ptr().cast(), always_break, false),
                0
            );
            assert_eq!(
                cluster_len_with(c"ab".as_ptr().cast(), always_break, false),
                1
            );
            assert_eq!(
                cluster_len_with(c"─x".as_ptr().cast(), always_break, false),
                3
            );
            assert_eq!(
                cluster_len_with(c"e\u{0301}x".as_ptr().cast(), join_combining, false),
                3
            );
        }
    }
}
