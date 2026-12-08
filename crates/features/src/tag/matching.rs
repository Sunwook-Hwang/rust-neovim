//! Match selection shares the stream state; packed match arrays retain their owners.
use super::{
    Pointers,
    stream::{MatchArgs, SearchInfo, State},
};
use core::{mem, ptr};
const FOLD_FLAGS: i32 = 1024;
use crate::text_unicode::reovim_utf8proc_decompose_casefold as utf8proc_decompose_char;

fn compare_c_prefix(a: &[u8], b: &[u8], n: usize) -> core::cmp::Ordering {
    let a_len = a
        .iter()
        .take(n)
        .position(|&x| x == 0)
        .unwrap_or(a.len().min(n));
    let b_len = b
        .iter()
        .take(n)
        .position(|&x| x == 0)
        .unwrap_or(b.len().min(n));
    a[..a_len].cmp(&b[..b_len])
}

#[inline]
fn clamp_tag_length(n: i32, taglength: i64) -> i32 {
    if taglength != 0 && i64::from(n) > taglength {
        taglength as i32
    } else {
        n
    }
}

#[inline]
fn initial_sort_char(first_byte: u8, fold: bool) -> i32 {
    if fold {
        let c = first_byte as i8 as i32;
        if (b'a' as i32..=b'z' as i32).contains(&c) {
            c - 32
        } else {
            c
        }
    } else {
        first_byte as i32
    }
}

fn unpack_tag_record_in_place(record: &mut [u8]) {
    if let Some((first, rest)) = record.split_first_mut() {
        *first = first.wrapping_sub(1);
        for byte in rest {
            if *byte == 2 {
                *byte = 0;
            }
        }
    }
}

#[inline]
unsafe fn folded(a: *const u8, b: *const u8, n: usize) -> i32 {
    // SAFETY: Caller guarantees `a` and `b` are readable for at least `n` bytes or NUL-terminated.
    unsafe {
        crate::text_unicode::reovim_text_utf_compare(
            a,
            b,
            n,
            n,
            FOLD_FLAGS,
            utf8proc_decompose_char,
        )
    }
}
pub(crate) unsafe fn reovim_tag_parse_candidate(
    s: *mut State,
    t: *mut Pointers,
    a: *mut MatchArgs,
    i: *mut SearchInfo,
) -> i32 {
    // SAFETY: Caller guarantees `s`, `t`, `a`, `i`, and the tag line/pattern buffers are valid.
    unsafe {
        let pattern = (*s).pattern;
        let status;
        if (*pattern).head_len != 0 {
            t.write_bytes(0, 1);
            (*t).name = (*s).line;
            (*t).name_end = crate::text_unicode::entry_vim_strchr((*s).line, i32::from(b'\t'));
            if (*t).name_end.is_null() {
                return 2;
            }
            let raw_name_len = (*t).name_end.offset_from((*t).name) as i32;
            let mut n = clamp_tag_length(raw_name_len, *super::retired::p_tl_ptr());
            if (*s).flags & 4 != 0 && (*pattern).head_len < n {
                n = (*pattern).head_len;
            } else if (*s).state == 1 && (*pattern).head_len != n {
                return 4;
            }
            if (*s).state == 2 {
                let c = initial_sort_char(*(*t).name, (*a).sorted_case);
                if c < (*i).low_char || c > (*i).high_char {
                    (*a).sort_error = true;
                }
                let mut cmp = if (*a).sorted_case {
                    super::compare((*t).name, (*pattern).head, n as usize)
                } else {
                    let name_slice = core::slice::from_raw_parts((*t).name, n as usize);
                    let head_slice =
                        core::slice::from_raw_parts((*pattern).head, (*pattern).head_len as usize);
                    compare_c_prefix(name_slice, head_slice, n as usize) as i32
                };
                if cmp == 0 {
                    cmp = n.cmp(&(*pattern).head_len) as i32;
                }
                if cmp == 0 {
                    (*s).state = 3;
                    (*i).matched = (*i).current;
                    return 4;
                }
                if cmp < 0 {
                    (*i).current = super::stream::tell_file((*s).file);
                    if (*i).current < (*i).high {
                        (*i).low = (*i).current;
                        (*i).low_char = initial_sort_char(*(*t).name, (*a).sorted_case);
                        return 4;
                    }
                }
                if cmp > 0 && (*i).current != (*i).high {
                    (*i).high = (*i).current;
                    (*i).high_char = initial_sort_char(*(*t).name, (*a).sorted_case);
                    return 4;
                }
                return 3;
            } else if (*s).state == 3 {
                if folded((*t).name, (*pattern).head, n as usize) != 0 {
                    (*s).state = 4;
                } else {
                    (*i).current = (*i).used;
                }
                return 4;
            } else if (*s).state == 4 {
                if folded((*t).name, (*pattern).head, n as usize) != 0 {
                    return if super::stream::tell_file((*s).file) > (*i).matched {
                        3
                    } else {
                        4
                    };
                }
            } else if folded((*t).name, (*pattern).head, n as usize) != 0 {
                return 4;
            }
            (*t).filename = (*t).name_end.add(1);
            (*t).filename_end =
                crate::text_unicode::entry_vim_strchr((*t).filename, i32::from(b'\t'));
            if (*t).filename_end.is_null() {
                status = 0;
            } else {
                (*t).command = (*t).filename_end.add(1);
                status = 1;
            }
        } else {
            status = super::parse_line((*s).line, t);
        }
        if status == 0 { 2 } else { 1 }
    }
}
pub(crate) unsafe fn reovim_tag_match_candidate(
    s: *mut State,
    t: *mut Pointers,
    a: *mut MatchArgs,
) -> bool {
    // SAFETY: Caller guarantees `s`, `t`, `a`, and tag name/pattern buffers are valid.
    unsafe {
        let pattern = (*s).pattern;
        let raw_name_len = (*t).name_end.offset_from((*t).name) as i32;
        let n = clamp_tag_length(raw_name_len, *super::retired::p_tl_ptr());
        let mut matched = false;
        if (*pattern).len == n {
            let name_slice = core::slice::from_raw_parts((*t).name, n as usize);
            let pat_slice = core::slice::from_raw_parts((*pattern).pattern, n as usize);
            if (*pattern).matched.ic {
                matched = folded((*t).name, (*pattern).pattern, n as usize) == 0;
                if matched {
                    (*a).exact_case = compare_c_prefix(name_slice, pat_slice, n as usize).is_eq();
                }
            } else {
                matched = compare_c_prefix(name_slice, pat_slice, n as usize).is_eq();
            }
        }
        (*a).regexp = false;
        if !matched && !(*pattern).matched.prog.is_null() {
            let saved = *(*t).name_end;
            *(*t).name_end = 0;
            matched = crate::regex::boundaries::reovim_regex_exec(
                ptr::addr_of_mut!((*pattern).matched),
                (*t).name,
                0,
            );
            if matched {
                (*a).offset = (*pattern).matched.start[0].offset_from((*t).name) as i32;
                if (*pattern).matched.ic {
                    (*pattern).matched.ic = false;
                    (*a).exact_case = crate::regex::boundaries::reovim_regex_exec(
                        ptr::addr_of_mut!((*pattern).matched),
                        (*t).name,
                        0,
                    );
                    (*pattern).matched.ic = true;
                }
            }
            *(*t).name_end = saved;
            (*a).regexp = true;
        }
        matched
    }
}
pub(crate) unsafe fn reovim_tag_copy_matches(s: *mut State, out: *mut *mut *mut u8) -> i32 {
    // SAFETY: Caller guarantees `s` and `out` are valid and match records are NUL-terminated.
    unsafe {
        let names = (*s).flags & 2 != 0;
        let results = if (*s).count > 0 {
            crate::regex::alloc((*s).count as usize * mem::size_of::<*mut u8>()).cast::<*mut u8>()
        } else {
            ptr::null_mut()
        };
        (*s).count = 0;
        for bucket in 0..16 {
            let mut index = 0;
            while index < (*s).arrays[bucket].len {
                let record = *(*s).arrays[bucket]
                    .data
                    .cast::<*mut u8>()
                    .add(index as usize);
                if results.is_null() {
                    crate::regex::free(record.cast());
                } else {
                    if !names {
                        let rest_len = super::length(record.add(1));
                        let slice = core::slice::from_raw_parts_mut(record, rest_len + 1);
                        unpack_tag_record_in_place(slice);
                    }
                    *results.add((*s).count as usize) = record;
                    (*s).count += 1;
                }
                index += 1;
            }
            crate::garray::clear(ptr::addr_of_mut!((*s).arrays[bucket]));
            crate::hashtab::reovim_hash_clear(ptr::addr_of_mut!((*s).tables[bucket]));
        }
        *out = results;
        (*s).count
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use core::cmp::Ordering;

    #[test]
    fn compare_c_prefix_respects_bound_and_nul_termination() {
        assert_eq!(compare_c_prefix(b"foobar", b"foobaz", 3), Ordering::Equal);
        assert_eq!(compare_c_prefix(b"foobar", b"foobaz", 6), Ordering::Less);
        assert_eq!(compare_c_prefix(b"foo\0x", b"foo\0y", 5), Ordering::Equal);
        assert_eq!(compare_c_prefix(b"foo\0", b"foobar", 6), Ordering::Less);
    }

    #[test]
    fn clamp_tag_length_applies_positive_limit_only() {
        assert_eq!(clamp_tag_length(10, 0), 10);
        assert_eq!(clamp_tag_length(10, 6), 6);
        assert_eq!(clamp_tag_length(4, 6), 4);
    }

    #[test]
    fn initial_sort_char_folds_ascii_lowercase_when_enabled() {
        assert_eq!(initial_sort_char(b'a', true), i32::from(b'A'));
        assert_eq!(initial_sort_char(b'z', true), i32::from(b'Z'));
        assert_eq!(initial_sort_char(b'A', true), i32::from(b'A'));
        assert_eq!(initial_sort_char(b'a', false), i32::from(b'a'));
        assert_eq!(initial_sort_char(0xFF, false), 255);
        assert_eq!(initial_sort_char(0xFF, true), -1);
    }

    #[test]
    fn unpack_tag_record_in_place_decrements_header_and_replaces_stx_with_nul() {
        let mut buf = vec![5u8, b'a', 2, b'b', 2, b'c'];
        unpack_tag_record_in_place(&mut buf);
        assert_eq!(buf, vec![4u8, b'a', 0, b'b', 0, b'c']);
    }
}
