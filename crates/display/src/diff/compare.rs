//! Compare buffer lines and trim common edges from a diff block.
use super::{Block, Buffers, DiffTabs, active_slots, reovim_diff_check_sanity};
use crate::{
    allocation::xstrdup,
    grapheme::{cluster_len_slice, reovim_cluster_len, utf8proc_grapheme_break_stateful},
    options::field,
    storage::memline::reovim_ml_get_buf,
    text_unicode::{
        reovim_text_utf_compare, reovim_utf8proc_decompose_casefold as utf8proc_decompose_char,
    },
    utf8::decode_with_length_slice,
    utf8proc::{fold_single, grapheme_break_stateful},
};
use core::{
    cmp::Ordering,
    ffi::{CStr, c_void},
};

const IGNORE_BLANK: i32 = 2;
const IGNORE_CASE: i32 = 4;
const SPACE_CHANGE: i32 = 8;
const ALL_SPACE: i32 = 16;
const END_SPACE: i32 = 32;
// Checked against utf8proc.h by the native adapter.
const CASEFOLD: i32 = 1 << 10;

fn skip_ascii_white(mut s: &[u8]) -> &[u8] {
    while let Some(&b) = s.first() {
        if !matches!(b, b' ' | b'\t') {
            break;
        }
        s = &s[1..];
    }
    s
}

fn is_blank_line(s: &[u8]) -> bool {
    skip_ascii_white(s).is_empty()
}

fn compare_c_bytes(a: &[u8], b: &[u8]) -> i32 {
    match a.cmp(b) {
        Ordering::Less => -1,
        Ordering::Equal => 0,
        Ordering::Greater => 1,
    }
}

fn equal_single_byte(a: u8, b: u8, icase: bool) -> bool {
    a == b || (icase && a.eq_ignore_ascii_case(&b))
}

#[inline]
pub(crate) fn cluster_slice(bytes: &[u8], arabic: bool) -> usize {
    let Some(&first) = bytes.first() else {
        return 0;
    };
    if first == 0 {
        return 0;
    }
    if first < 128 && (bytes.len() == 1 || bytes[1] < 128) {
        return 1;
    }
    cluster_len_slice::<false>(bytes, arabic, |a, b, state| {
        grapheme_break_stateful(a, b, Some(state))
    })
}

#[inline]
pub(crate) fn fold(code: i32) -> i32 {
    fold_single(code)
}

fn equal_cluster_bytes(a: &[u8], b: &[u8], icase: bool, arabic: bool) -> Option<usize> {
    let n = cluster_slice(a, arabic);
    if n != cluster_slice(b, arabic) {
        return None;
    }
    let equal = if n > 1 {
        a[..n] == b[..n]
            || (icase && fold(decode_with_length_slice(a).1) == fold(decode_with_length_slice(b).1))
    } else if n == 1 {
        equal_single_byte(a[0], b[0], icase)
    } else {
        true
    };
    equal.then_some(n.max(1))
}

fn diff_cmp_with_spaces(
    mut a: &[u8],
    mut b: &[u8],
    flags: i32,
    mut equal_cluster: impl FnMut(&[u8], &[u8], bool) -> Option<usize>,
) -> i32 {
    let icase = flags & IGNORE_CASE != 0;
    while let (Some(&ca), Some(&cb)) = (a.first(), b.first()) {
        let left = matches!(ca, b' ' | b'\t');
        let right = matches!(cb, b' ' | b'\t');
        if (flags & SPACE_CHANGE != 0 && left && right)
            || (flags & ALL_SPACE != 0 && (left || right))
        {
            a = skip_ascii_white(a);
            b = skip_ascii_white(b);
        } else {
            let Some(n) = equal_cluster(a, b, icase) else {
                break;
            };
            a = &a[n..];
            b = &b[n..];
        }
    }
    i32::from(!is_blank_line(a) || !is_blank_line(b))
}

pub(crate) unsafe fn cluster(p: *const u8) -> i32 {
    // SAFETY: Caller passes a valid NUL-terminated UTF-8 byte string.
    unsafe {
        if (*p).is_ascii() && (*p == 0 || (*p.add(1)).is_ascii()) {
            return i32::from(*p != 0);
        }
        reovim_cluster_len(
            p,
            0,
            false,
            utf8proc_grapheme_break_stateful,
            crate::value::mbyte::arabic_shaping(),
        )
    }
}

pub(super) unsafe extern "C" fn reovim_diff_equal_char(
    a: *const u8,
    b: *const u8,
    len: *mut i32,
    flags: i32,
) -> bool {
    // SAFETY: Caller provides valid NUL-terminated UTF-8 strings `a`/`b` and a writable `len`.
    let (a_bytes, b_bytes) = unsafe {
        (
            CStr::from_ptr(a.cast()).to_bytes(),
            CStr::from_ptr(b.cast()).to_bytes(),
        )
    };
    let icase = flags & IGNORE_CASE != 0;
    let arabic = crate::value::mbyte::arabic_shaping();
    if let Some(n) = equal_cluster_bytes(a_bytes, b_bytes, icase, arabic) {
        // SAFETY: Caller provides a writable `len` out-pointer.
        unsafe {
            *len = n as i32;
        }
        true
    } else {
        false
    }
}

fn diff_cmp_bytes(a_bytes: &[u8], b_bytes: &[u8], flags: i32, arabic: bool) -> i32 {
    if flags & IGNORE_BLANK != 0 && (is_blank_line(a_bytes) || is_blank_line(b_bytes)) {
        return 0;
    }
    if flags & (SPACE_CHANGE | ALL_SPACE | END_SPACE) == 0 {
        if flags & IGNORE_CASE == 0 {
            return compare_c_bytes(a_bytes, b_bytes);
        }
        // `reovim_text_utf_compare` reads up to the bounded slice lengths without requiring NUL.
        // SAFETY: Both pointers are valid for their respective slice lengths.
        return unsafe {
            reovim_text_utf_compare(
                a_bytes.as_ptr(),
                b_bytes.as_ptr(),
                a_bytes.len(),
                b_bytes.len(),
                CASEFOLD,
                utf8proc_decompose_char,
            )
        };
    }
    diff_cmp_with_spaces(a_bytes, b_bytes, flags, |sa, sb, icase| {
        equal_cluster_bytes(sa, sb, icase, arabic)
    })
}

pub(super) unsafe fn copy_line(buffer: *mut c_void, line: i32) -> *mut u8 {
    // SAFETY: Caller passes a live buffer and valid 1-based line number.
    unsafe { xstrdup(reovim_ml_get_buf(buffer, line)) }
}

pub(super) unsafe extern "C" fn reovim_diff_equal_entry(
    block: &Block,
    a: usize,
    b: usize,
    tabs: &DiffTabs,
) -> bool {
    let arabic = crate::value::mbyte::arabic_shaping();
    let mut scratch = Vec::new();
    // SAFETY: Current tabpage, its diff buffers, and `tabs` offsets are live editor state.
    unsafe {
        let buffers = &*field::<Buffers>(*crate::value::window::host::current_tab(), tabs.buffers);
        if block.count[a] != block.count[b]
            || !reovim_diff_check_sanity(block, buffers, crate::value::window::BUF_LINES)
        {
            return false;
        }
        let flags = super::retired::diff_flags();
        (0..block.count[a]).all(|off| {
            let line_a = CStr::from_ptr(reovim_ml_get_buf(buffers[a], block.line[a] + off).cast())
                .to_bytes();
            scratch.clear();
            scratch.extend_from_slice(line_a);
            let line_b = CStr::from_ptr(reovim_ml_get_buf(buffers[b], block.line[b] + off).cast())
                .to_bytes();
            diff_cmp_bytes(&scratch, line_b, flags, arabic) == 0
        })
    }
}

pub(super) unsafe extern "C" fn reovim_diff_check_unchanged(
    tab: *mut c_void,
    block: &mut Block,
    tabs: &DiffTabs,
) {
    let arabic = crate::value::mbyte::arabic_shaping();
    let mut scratch = Vec::new();
    // SAFETY: Caller passes a live tabpage `tab`, mutable `block`, and verified `tabs`.
    unsafe {
        let buffers = &*field::<Buffers>(tab, tabs.buffers);
        let Some(first) = active_slots(buffers).next() else {
            return;
        };
        if !reovim_diff_check_sanity(block, buffers, crate::value::window::BUF_LINES) {
            return;
        }
        let flags = super::retired::diff_flags();
        for at_end in [false, true] {
            while block.count[first] > 0 {
                let off = |slot: usize| if at_end { block.count[slot] - 1 } else { 0 };
                let line_first = CStr::from_ptr(
                    reovim_ml_get_buf(buffers[first], block.line[first] + off(first)).cast(),
                )
                .to_bytes();
                scratch.clear();
                scratch.extend_from_slice(line_first);
                let same = active_slots(buffers).skip(1).all(|slot| {
                    if block.count[slot] <= 0 {
                        return false;
                    }
                    let other = CStr::from_ptr(
                        reovim_ml_get_buf(buffers[slot], block.line[slot] + off(slot)).cast(),
                    )
                    .to_bytes();
                    diff_cmp_bytes(&scratch, other, flags, arabic) == 0
                });
                if !same {
                    break;
                }
                for slot in active_slots(buffers) {
                    block.count[slot] -= 1;
                    if !at_end {
                        block.line[slot] += 1;
                    }
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ascii_cluster_eq(a: &[u8], b: &[u8], icase: bool) -> Option<usize> {
        let (&ca, &cb) = (a.first()?, b.first()?);
        equal_single_byte(ca, cb, icase).then_some(1)
    }

    #[test]
    fn skip_ascii_white_and_blank_line_handle_spaces_tabs_only() {
        assert_eq!(skip_ascii_white(b"  \t foo"), b"foo");
        assert_eq!(skip_ascii_white(b"\nfoo"), b"\nfoo");
        assert!(is_blank_line(b""));
        assert!(is_blank_line(b" \t  \t"));
        assert!(!is_blank_line(b"  x "));
    }

    #[test]
    fn compare_c_bytes_matches_unsigned_strcmp_ordering() {
        assert_eq!(compare_c_bytes(b"abc", b"abc"), 0);
        assert_eq!(compare_c_bytes(b"abc", b"abd"), -1);
        assert_eq!(compare_c_bytes(b"abd", b"abc"), 1);
        assert_eq!(compare_c_bytes(b"a", b"ab"), -1);
        assert_eq!(compare_c_bytes(b"\x7f", b"\x80"), -1);
    }

    #[test]
    fn equal_single_byte_respects_icase_flag() {
        assert!(equal_single_byte(b'A', b'a', true));
        assert!(!equal_single_byte(b'A', b'a', false));
        assert!(equal_single_byte(b'z', b'Z', true));
        assert!(!equal_single_byte(b'a', b'b', true));
        assert!(!equal_single_byte(0xc0, 0xe0, true));
    }

    #[test]
    fn equal_cluster_bytes_handles_utf8_and_casefold() {
        assert_eq!(
            equal_cluster_bytes("É".as_bytes(), "é".as_bytes(), true, false),
            Some(2)
        );
        assert_eq!(
            equal_cluster_bytes("É".as_bytes(), "é".as_bytes(), false, false),
            None
        );
        assert_eq!(
            equal_cluster_bytes("한".as_bytes(), "한".as_bytes(), false, false),
            Some(3)
        );
        assert_eq!(equal_cluster_bytes(b"", b"", false, false), Some(1));
    }

    #[test]
    fn diff_cmp_with_spaces_handles_space_change_all_space_and_end_space() {
        assert_eq!(
            diff_cmp_with_spaces(b"a   b\t ", b"a b", SPACE_CHANGE, ascii_cluster_eq),
            0
        );
        assert_ne!(
            diff_cmp_with_spaces(b"ab", b"a b", SPACE_CHANGE, ascii_cluster_eq),
            0
        );
        assert_eq!(
            diff_cmp_with_spaces(b"ab", b"a \t b", ALL_SPACE, ascii_cluster_eq),
            0
        );
        assert_eq!(
            diff_cmp_with_spaces(b"foo  \t", b"foo", END_SPACE, ascii_cluster_eq),
            0
        );
        assert_ne!(
            diff_cmp_with_spaces(b"foo  bar", b"foo bar", END_SPACE, ascii_cluster_eq),
            0
        );
    }

    #[test]
    fn diff_cmp_with_spaces_combines_ignore_case() {
        assert_eq!(
            diff_cmp_with_spaces(
                b"Hello   World  ",
                b"hello\tworld",
                SPACE_CHANGE | IGNORE_CASE,
                ascii_cluster_eq
            ),
            0
        );
        assert_ne!(
            diff_cmp_with_spaces(
                b"Hello   World",
                b"hello\tworld",
                SPACE_CHANGE,
                ascii_cluster_eq
            ),
            0
        );
    }

    #[test]
    fn diff_cmp_with_spaces_handles_empty_and_whitespace_only_lines() {
        assert_eq!(
            diff_cmp_with_spaces(b"", b"   \t ", END_SPACE, ascii_cluster_eq),
            0
        );
        assert_eq!(
            diff_cmp_with_spaces(b"\t  ", b"", ALL_SPACE, ascii_cluster_eq),
            0
        );
        assert_ne!(
            diff_cmp_with_spaces(b"a", b"", SPACE_CHANGE, ascii_cluster_eq),
            0
        );
    }

    #[test]
    fn diff_cmp_with_spaces_handles_multibyte_cluster_advances() {
        let two_byte_eq = |a: &[u8], b: &[u8], _icase: bool| -> Option<usize> {
            if a.len() >= 2 && b.len() >= 2 && a[..2] == b[..2] {
                Some(2)
            } else {
                None
            }
        };
        assert_eq!(
            diff_cmp_with_spaces(
                b"\xc3\xa9  \xc3\xa9",
                b"\xc3\xa9\t\xc3\xa9 ",
                SPACE_CHANGE,
                two_byte_eq
            ),
            0
        );
        assert_ne!(
            diff_cmp_with_spaces(
                b"\xc3\xa9\xc3\xa8",
                b"\xc3\xa9\xc3\xa9",
                SPACE_CHANGE,
                two_byte_eq
            ),
            0
        );
    }
}
