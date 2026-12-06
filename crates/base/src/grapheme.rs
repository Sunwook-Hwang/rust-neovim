//! Neovim byte clusters with borrowed utf8proc rules and option snapshots.
use crate::utf8::{byte_length, decode_bounded_slice, decode_with_length_slice};
use std::ffi::c_int;
type Compose = unsafe extern "C" fn(*const u8, *const u8, *mut i32) -> bool;

// Rust owners can borrow their composing state without a C callback adapter.
#[inline]
pub unsafe fn cluster_from_length_with<const BOUNDED: bool>(
    p: *const u8,
    size: usize,
    mut len: usize,
    mut compose: impl FnMut(*const u8, *const u8, *mut i32) -> bool,
) -> c_int {
    // SAFETY: caller supplies the same byte length and bounds as `reovim_utfc_ptr2len*`.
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
pub unsafe fn reovim_utfc_ptr2len(p: *const u8, compose: Compose) -> c_int {
    // SAFETY: the caller provides a terminated string and valid callback.
    unsafe {
        let first = *p;
        if first == 0 {
            return 0;
        }
        if first < 0x80 && *p.add(1) < 0x80 {
            return 1;
        }
        cluster_from_length_with::<false>(
            p,
            usize::MAX,
            byte_length(p, usize::MAX),
            |a, b, state| compose(a, b, state),
        )
    }
}

/// Return the first cluster's byte length within `size`, or zero for size <= 0.
///
/// # Safety
/// For positive size, `p` must point to `size` readable bytes or a shorter
/// NUL-terminated string. The callback must obey the same contract as above.
/// Each non-ASCII next character is checked for truncation before the callback.
pub unsafe fn reovim_utfc_ptr2len_len(p: *const u8, size: c_int, compose: Compose) -> c_int {
    if size <= 0 {
        return 0;
    }
    let size = size as usize;
    // SAFETY: the caller supplies a bounded/terminated string and callback.
    unsafe {
        let first = *p;
        if first == 0 {
            return 0;
        }
        if first < 0x80 && (size == 1 || *p.add(1) < 0x80) {
            return 1;
        }
        cluster_from_length_with::<true>(p, size, byte_length(p, size), |a, b, state| {
            compose(a, b, state)
        })
    }
}

/// utf8proc's stateful break predicate. The state pointer may be null.
pub type Break = unsafe extern "C" fn(i32, i32, *mut i32) -> bool;

/// Pure-Rust `utf8proc_grapheme_break_stateful` (2.11.3) behind the [`Break`] callback ABI.
///
/// # Safety
/// `state` is null or points to a writable `int32_t` grapheme state, as in utf8proc.
pub unsafe extern "C" fn utf8proc_grapheme_break_stateful(
    c1: i32,
    c2: i32,
    state: *mut i32,
) -> bool {
    // SAFETY: the caller passes null or a valid exclusive state pointer (utf8proc contract).
    crate::utf8proc::grapheme_break_stateful(c1, c2, unsafe { state.as_mut() })
}

/// Pure-Rust `utf8proc_grapheme_break` (2.11.3) for callback slots taking a pair predicate.
pub extern "C" fn utf8proc_grapheme_break(c1: i32, c2: i32) -> bool {
    crate::utf8proc::grapheme_break(c1, c2)
}

#[inline(always)]
fn maycombine(two: i32, arabic: bool) -> bool {
    arabic && matches!(two, 0x0622 | 0x0623 | 0x0625 | 0x0627)
}

pub fn reovim_arabic_combine(one: i32, two: i32, arabic: bool) -> bool {
    one == 0x0644 && maycombine(two, arabic)
}

/// Safe composing predicate combining a break callback with Arabic lam-alef rules.
#[inline(always)]
pub fn composes_with(
    first: i32,
    second: i32,
    state: &mut i32,
    arabic: bool,
    breaks: impl FnOnce(i32, i32, &mut i32) -> bool,
) -> bool {
    !breaks(first, second, state) || (first == 0x0644 && maycombine(second, arabic))
}

/// Safe slice grapheme cluster length scanner.
///
/// When `BOUNDED` is true, truncated trailing sequences stop the cluster before
/// invoking `breaks`. When `BOUNDED` is false, end-of-slice is treated like a
/// NUL terminator (matching `decoded_cluster::<false>`).
#[inline]
pub fn cluster_len_slice<const BOUNDED: bool>(
    bytes: &[u8],
    arabic: bool,
    mut breaks: impl FnMut(i32, i32, &mut i32) -> bool,
) -> usize {
    let Some(&first_byte) = bytes.first() else {
        return 0;
    };
    if first_byte == 0 {
        return 0;
    }
    let (mut len, mut previous) = if BOUNDED {
        let Some(first) = decode_bounded_slice(bytes) else {
            return 1;
        };
        first
    } else {
        decode_with_length_slice(bytes)
    };
    if len == 1 && first_byte >= 128 {
        return 1;
    }
    let mut state = 0;
    while len < bytes.len() && bytes[len] >= 128 {
        let next_decoded = if BOUNDED {
            decode_bounded_slice(&bytes[len..])
        } else {
            Some(decode_with_length_slice(&bytes[len..]))
        };
        let Some((next_len, next)) = next_decoded else {
            break;
        };
        if !composes_with(previous, next, &mut state, arabic, &mut breaks) {
            break;
        }
        previous = next;
        len += next_len;
    }
    len
}

#[inline(always)]
pub unsafe fn composes(
    first: i32,
    second: i32,
    state: *mut i32,
    breaks: Break,
    arabic: bool,
) -> bool {
    // SAFETY: the host predicate accepts these codes and the caller's state.
    unsafe { !breaks(first, second, state) || (first == 0x0644 && maycombine(second, arabic)) }
}

pub use composes as reovim_iscomposing;

/// # Safety
/// first/second are terminated through their first decoding boundary; breaks and
/// state obey reovim_iscomposing's contract.
pub unsafe fn reovim_composinglike(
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
pub unsafe fn decoded_cluster<const BOUNDED: bool>(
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
pub unsafe fn reovim_cluster_len(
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

/// # Safety
/// `p` is a readable NUL-terminated string; `breaks` obeys the host grapheme break contract.
pub unsafe fn cluster_len_with(p: *const u8, breaks: Break, arabic: bool) -> i32 {
    // SAFETY: `p` is NUL-terminated; checking `*p.add(1)` only occurs when `*p != 0`.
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

pub fn reovim_prop_is_emojilike(class: i32) -> bool {
    matches!(class, 11 | 19)
}
pub fn reovim_utf_eat_space(character: i32) -> bool {
    matches!(character,0x2000..=0x206f|0x2e00..=0x2e7f|0x3000..=0x303f|0xff01..=0xff0f|0xff1a..=0xff20|0xff3b..=0xff40|0xff5b..=0xff65)
}
pub fn reovim_utf_byte2len(byte: i32) -> i32 {
    crate::utf8::lead_length(byte as u8) as i32
}
pub fn reovim_utf_iscomposing_legacy(category: i32) -> bool {
    matches!(category, 6 | 8)
}

/// Pure Safe Rust legacy composing-character predicate directly on a Unicode codepoint.
#[inline]
pub fn utf_iscomposing_legacy(c: i32) -> bool {
    reovim_utf_iscomposing_legacy(crate::utf8proc::category(c))
}

/// Pure Safe Rust first-composing-character predicate using the bundled utf8proc table.
#[inline]
pub fn utf_iscomposing_first(c: i32) -> bool {
    c >= 128 && !crate::utf8proc::grapheme_break(32, c)
}
/// # Safety
/// The callback implements the native utf8proc Unicode pair predicate.
pub unsafe fn reovim_utf_iscomposing_first(
    character: i32,
    breaks: unsafe extern "C" fn(i32, i32) -> bool,
) -> bool {
    // SAFETY: caller provides a valid pair break callback.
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
        // SAFETY: inputs are NUL-terminated or bounded to their exact slice length.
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
        // SAFETY: `b"a\xe2\x82"` has 3 readable bytes.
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
        // SAFETY: all test strings are NUL-terminated C literals.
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

    #[test]
    fn safe_cluster_len_slice_handles_combining_arabic_and_truncation() {
        let break_all = |_: i32, _: i32, _: &mut i32| true;
        let join_acute = |_: i32, next: i32, _: &mut i32| next != 0x0301;
        assert_eq!(cluster_len_slice::<true>(b"", false, break_all), 0);
        assert_eq!(cluster_len_slice::<true>(b"\0", false, break_all), 0);
        assert_eq!(cluster_len_slice::<true>(b"ab", false, break_all), 1);
        assert_eq!(
            cluster_len_slice::<true>("e\u{0301}x".as_bytes(), false, join_acute),
            3
        );
        // Bounded mode stops before calling breaks on truncated trailing bytes.
        assert_eq!(
            cluster_len_slice::<true>(b"a\xe2\x82", false, |_, _, _| {
                panic!("truncated sequence must not reach breaks")
            }),
            1
        );
        // Arabic lam (U+0644) + alef (U+0627) combines when arabic=true.
        let lam_alef = "\u{0644}\u{0627}".as_bytes();
        assert_eq!(cluster_len_slice::<true>(lam_alef, false, break_all), 2);
        assert_eq!(cluster_len_slice::<true>(lam_alef, true, break_all), 4);
    }
}
