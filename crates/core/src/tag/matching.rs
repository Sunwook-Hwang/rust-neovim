//! Match selection shares the stream state; packed match arrays retain their owners.
use super::{
    Pointers,
    stream::{MatchArgs, SearchInfo, State},
};
use core::{mem, ptr};
const FOLD_FLAGS: i32 = 1024;
unsafe extern "C" {
    fn strncmp(a: *const core::ffi::c_char, b: *const core::ffi::c_char, n: usize) -> i32;
    fn utf8proc_decompose_char(
        codepoint: i32,
        dst: *mut i32,
        bufsize: isize,
        options: i32,
        last_boundclass: *mut i32,
    ) -> isize;
}
#[inline]
unsafe fn literal(a: *const u8, b: *const u8, n: usize) -> i32 {
    unsafe { strncmp(a.cast(), b.cast(), n) }
}
#[inline]
unsafe fn folded(a: *const u8, b: *const u8, n: usize) -> i32 {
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
#[inline]
unsafe fn clamp(n: i32) -> i32 {
    unsafe {
        let length = *super::retired::p_tl_ptr();
        if length != 0 && i64::from(n) > length {
            length as i32
        } else {
            n
        }
    }
}
#[inline]
unsafe fn initial(p: *const u8, fold: bool) -> i32 {
    unsafe {
        if fold {
            let c = *p as i8 as i32;
            if (b'a' as i32..=b'z' as i32).contains(&c) {
                c - 32
            } else {
                c
            }
        } else {
            *p as i32
        }
    }
}
pub(crate) unsafe fn reovim_tag_parse_candidate(
    s: *mut State,
    t: *mut Pointers,
    a: *mut MatchArgs,
    i: *mut SearchInfo,
) -> i32 {
    unsafe {
        let pattern = (*s).pattern;
        let status;
        if (*pattern).head_len != 0 {
            t.write_bytes(0, 1);
            (*t).name = (*s).line;
            (*t).name_end = super::find((*s).line, b'\t');
            if (*t).name_end.is_null() {
                return 2;
            }
            let mut n = clamp((*t).name_end.offset_from((*t).name) as i32);
            if (*s).flags & 4 != 0 && (*pattern).head_len < n {
                n = (*pattern).head_len;
            } else if (*s).state == 1 && (*pattern).head_len != n {
                return 4;
            }
            if (*s).state == 2 {
                let c = initial((*t).name, (*a).sorted_case);
                if c < (*i).low_char || c > (*i).high_char {
                    (*a).sort_error = true;
                }
                let mut cmp = if (*a).sorted_case {
                    super::compare((*t).name, (*pattern).head, n as usize)
                } else {
                    literal((*t).name, (*pattern).head, n as usize)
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
                        (*i).low_char = initial((*t).name, (*a).sorted_case);
                        return 4;
                    }
                }
                if cmp > 0 && (*i).current != (*i).high {
                    (*i).high = (*i).current;
                    (*i).high_char = initial((*t).name, (*a).sorted_case);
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
            (*t).filename_end = super::find((*t).filename, b'\t');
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
    unsafe {
        let pattern = (*s).pattern;
        let n = clamp((*t).name_end.offset_from((*t).name) as i32);
        let mut matched = false;
        if (*pattern).len == n {
            if (*pattern).matched.ic {
                matched = folded((*t).name, (*pattern).pattern, n as usize) == 0;
                if matched {
                    (*a).exact_case = literal((*t).name, (*pattern).pattern, n as usize) == 0;
                }
            } else {
                matched = literal((*t).name, (*pattern).pattern, n as usize) == 0;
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
                &raw const super::retired::reovim_regex_boundary_host,
            );
            if matched {
                (*a).offset = (*pattern).matched.start[0].offset_from((*t).name) as i32;
                if (*pattern).matched.ic {
                    (*pattern).matched.ic = false;
                    (*a).exact_case = crate::regex::boundaries::reovim_regex_exec(
                        ptr::addr_of_mut!((*pattern).matched),
                        (*t).name,
                        0,
                        &raw const super::retired::reovim_regex_boundary_host,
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
    unsafe {
        let r = &super::retired::reovim_regex_host;
        let names = (*s).flags & 2 != 0;
        let results = if (*s).count > 0 {
            r.alloc((*s).count as usize * mem::size_of::<*mut u8>())
                .cast::<*mut u8>()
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
                    r.free(record.cast());
                } else {
                    if !names {
                        *record = (*record).wrapping_sub(1);
                        let mut p = record.add(1);
                        loop {
                            p = super::find(p, 2);
                            if p.is_null() {
                                break;
                            }
                            *p = 0;
                            p = p.add(1);
                        }
                    }
                    *results.add((*s).count as usize) = record;
                    (*s).count += 1;
                }
                index += 1;
            }
            crate::garray::clear((*r.values).array, ptr::addr_of_mut!((*s).arrays[bucket]));
            crate::hashtab::reovim_hash_clear(
                ptr::addr_of_mut!((*s).tables[bucket]),
                super::retired::hash_host() as *const _,
            );
        }
        *out = results;
        (*s).count
    }
}
