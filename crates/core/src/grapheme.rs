//! Preserve Neovim's byte traversal; Unicode/Arabic cluster rules stay in C.
use std::ffi::c_int;
type Compose = unsafe extern "C" fn(*const u8, *const u8, *mut i32) -> bool;

#[inline]
fn lead_length(byte: u8) -> usize {
    match byte {
        0xc0..=0xdf => 2,
        0xe0..=0xef => 3,
        0xf0..=0xf7 => 4,
        0xf8..=0xfb => 5,
        0xfc..=0xfd => 6,
        _ => 1,
    }
}

#[inline]
unsafe fn byte_length(p: *const u8, remaining: usize) -> usize {
    // SAFETY: caller supplies at least one byte; continuation reads are bounded
    // by remaining and stop immediately on a NUL or invalid continuation.
    unsafe {
        let len = lead_length(*p);
        for i in 1..len.min(remaining) {
            if *p.add(i) & 0xc0 != 0x80 {
                return 1;
            }
        }
        len
    }
}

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
        let mut len = byte_length(p, size);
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
#[unsafe(no_mangle)]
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
#[unsafe(no_mangle)]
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
}
