//! Tag records borrow their packed line; patterns share canonical regex ownership.
use crate::regex::Match;
use core::ptr;
#[repr(C)]
pub struct Pointers {
    pub name: *mut u8,
    pub name_end: *mut u8,
    pub filename: *mut u8,
    pub filename_end: *mut u8,
    pub command: *mut u8,
    pub command_end: *mut u8,
    pub tag_filename: *mut u8,
    pub kind: *mut u8,
    pub kind_end: *mut u8,
    pub user_data: *mut u8,
    pub user_data_end: *mut u8,
    pub line: i32,
}
#[repr(C)]
pub struct Pattern {
    pub pattern: *mut u8,
    pub len: i32,
    pub head: *mut u8,
    pub head_len: i32,
    pub matched: Match,
}
#[inline]
unsafe fn cluster_len(p: *const u8) -> i32 {
    unsafe {
        if *p == 0 {
            return 0;
        }
        if *p < 0x80 && *p.add(1) < 0x80 {
            return 1;
        }
        let arabic = *crate::regex::arabic_shape() != 0 && *crate::regex::terminal_bidi() == 0;
        crate::grapheme::cluster_from_length_with::<false>(
            p,
            usize::MAX,
            crate::utf8::byte_length(p, usize::MAX),
            |first, second, state| {
                crate::grapheme::reovim_composinglike(
                    first,
                    second,
                    state,
                    crate::regex::grapheme_break(),
                    arabic,
                )
            },
        )
    }
}
use crate::ffi::libc_ext::{atoi, strpbrk, strstr};
#[inline]
unsafe fn find(text: *const u8, byte: u8) -> *mut u8 {
    unsafe { crate::text_unicode::entry_vim_strchr(text, byte as i32) }
}
#[inline]
unsafe fn length(text: *const u8) -> usize {
    unsafe { core::ffi::CStr::from_ptr(text.cast()).to_bytes().len() }
}
#[inline]
unsafe fn prefix(text: *const u8, expected: &[u8]) -> bool {
    unsafe {
        for (i, &byte) in expected.iter().enumerate() {
            if *text.add(i) != byte {
                return false;
            }
        }
        true
    }
}
fn parse_tag_line_spans(line: &[u8]) -> Option<(usize, usize, usize)> {
    let name_end = line.iter().position(|&b| b == b'\t')?;
    let filename_start = name_end + 1;
    let filename_rel = line[filename_start..].iter().position(|&b| b == b'\t')?;
    let filename_end = filename_start + filename_rel;
    let command_start = filename_end + 1;
    if command_start >= line.len() {
        return None;
    }
    Some((name_end, filename_end, command_start))
}

fn is_static_tag_command(command: &[u8]) -> bool {
    let mut rest = command;
    while let Some(tab) = rest.iter().position(|&b| b == b'\t') {
        rest = &rest[tab + 1..];
        if rest.starts_with(b"file:") {
            return true;
        }
    }
    false
}

fn compare_ascii_nocase(left: &[u8], right: &[u8], count: usize) -> i32 {
    for i in 0..count {
        let l = left.get(i).copied().unwrap_or(0);
        let r = right.get(i).copied().unwrap_or(0);
        let difference = i32::from(l.to_ascii_uppercase()) - i32::from(r.to_ascii_uppercase());
        if difference != 0 {
            return difference;
        }
        if l == 0 {
            break;
        }
    }
    0
}

unsafe fn parse_line(line: *mut u8, t: *mut Pointers) -> i32 {
    // SAFETY: `line` is a NUL-terminated tag line buffer and `t` is a live `Pointers` struct.
    unsafe {
        (*t).name = line;
        let bytes = core::ffi::CStr::from_ptr(line.cast()).to_bytes();
        let Some((name_end, filename_end, command_start)) = parse_tag_line_spans(bytes) else {
            return 0;
        };
        (*t).name_end = line.add(name_end);
        (*t).filename = line.add(name_end + 1);
        (*t).filename_end = line.add(filename_end);
        (*t).command = line.add(command_start);
        1
    }
}
unsafe fn extra(position: *mut *mut u8) -> i32 {
    unsafe {
        let mut p = *position;
        let mut first = *p;
        loop {
            if (*p).is_ascii_digit() {
                p = crate::text::reovim_text_skipdigits(p.add(1));
            } else if *p == b'/' || *p == b'?' {
                p = crate::regex::reovim_skip_regexp_ex(
                    p.add(1),
                    *p as i32,
                    0,
                    ptr::null_mut(),
                    ptr::null_mut(),
                    ptr::null_mut(),
                );
                p = if *p != first {
                    ptr::null_mut()
                } else {
                    p.add(1)
                };
            } else {
                p = strstr(p, c"|;\"".as_ptr().cast());
                if !p.is_null() {
                    p = p.add(1);
                    break;
                }
            }
            if p.is_null()
                || *p != b';'
                || !(*p.add(1)).is_ascii_digit() && !matches!(*p.add(1), b'/' | b'?')
            {
                break;
            }
            p = p.add(1);
            first = *p;
        }
        if !p.is_null() && *p == b';' && *p.add(1) == b'"' {
            *position = p;
            1
        } else {
            0
        }
    }
}
unsafe fn parse_match(mut line: *mut u8, t: *mut Pointers) -> i32 {
    unsafe {
        (*t).tag_filename = line.add(1);
        line = line.add(length((*t).tag_filename) + 2);
        let result = parse_line(line, t);
        (*t).kind = ptr::null_mut();
        (*t).user_data = ptr::null_mut();
        (*t).line = 0;
        (*t).command_end = ptr::null_mut();
        if result != 1 {
            return result;
        }
        let mut p = (*t).command;
        if extra(&mut p) == 1 {
            (*t).command_end = if p > (*t).command && *p.sub(1) == b'|' {
                p.sub(1)
            } else {
                p
            };
            p = p.add(2);
            let separator = *p;
            p = p.add(1);
            if separator == b'\t' {
                while (*p).is_ascii_alphabetic() || cluster_len(p) > 1 {
                    if prefix(p, b"kind:") {
                        (*t).kind = p.add(5);
                    } else if prefix(p, b"user_data:") {
                        (*t).user_data = p.add(10);
                    } else if prefix(p, b"line:") {
                        (*t).line = atoi(p.add(5));
                    }
                    if !(*t).kind.is_null() && !(*t).user_data.is_null() {
                        break;
                    }
                    let delimiter = strpbrk(p, c":\t".as_ptr().cast());
                    let tab = if !delimiter.is_null() && *delimiter == b':' {
                        find(delimiter.add(1), b'\t')
                    } else {
                        (*t).kind = p;
                        delimiter
                    };
                    if tab.is_null() {
                        break;
                    }
                    p = tab.add(cluster_len(tab) as usize);
                }
            }
        }
        if !(*t).kind.is_null() {
            p = (*t).kind;
            while *p != 0 && !matches!(*p, b'\t' | b'\r' | b'\n') {
                p = p.add(cluster_len(p) as usize);
            }
            (*t).kind_end = p;
        }
        if !(*t).user_data.is_null() {
            p = (*t).user_data;
            while *p != 0 && !matches!(*p, b'\t' | b'\r' | b'\n') {
                p = p.add(cluster_len(p) as usize);
            }
            (*t).user_data_end = p;
        }
        result
    }
}
unsafe fn static_tag(t: *const Pointers) -> bool {
    // SAFETY: `(*t).command` is a valid NUL-terminated C string from a parsed tag line.
    unsafe {
        let command = core::ffi::CStr::from_ptr((*t).command.cast()).to_bytes();
        is_static_tag_command(command)
    }
}
unsafe fn compare(left: *const u8, right: *const u8, count: usize) -> i32 {
    // SAFETY: `left` and `right` are valid NUL-terminated C strings.
    unsafe {
        let l = core::ffi::CStr::from_ptr(left.cast()).to_bytes();
        let r = core::ffi::CStr::from_ptr(right.cast()).to_bytes();
        compare_ascii_nocase(l, r, count)
    }
}
unsafe fn prepare(p: *mut Pattern, has_regex: bool) {
    unsafe {
        (*p).head = (*p).pattern;
        (*p).head_len = (*p).len;
        if has_regex {
            let pattern = (*p).pattern;
            if *pattern == b'^' {
                (*p).head = pattern.add(1);
            } else if *pattern == b'\\' && *pattern.add(1) == b'<' {
                (*p).head = pattern.add(2);
            }
            if (*p).head == pattern {
                (*p).head_len = 0;
            } else {
                (*p).head_len = 0;
                while *(*p).head.offset((*p).head_len as isize) != 0 {
                    // Keep the original repeated magic query: it is a Native option accessor.
                    let magic = crate::options::reovim_magic_isset();
                    let byte = *(*p).head.offset((*p).head_len as isize);
                    if matches!(byte, b'\\' | b'$')
                        || magic && matches!(byte, b'.' | b'[' | b'~' | b'*')
                    {
                        break;
                    }
                    (*p).head_len += 1;
                }
            }
            if *retired::p_tl_ptr() != 0 && i64::from((*p).head_len) > *retired::p_tl_ptr() {
                (*p).head_len = *retired::p_tl_ptr() as i32;
            }
        }
        (*p).matched.prog = if has_regex {
            crate::regex::reovim_vim_regcomp(
                (*p).pattern,
                i32::from(crate::options::reovim_magic_isset()),
            )
        } else {
            ptr::null_mut()
        };
    }
}
unsafe fn packed_len(line: *const u8) -> usize {
    unsafe {
        let p = line.add(length(line.add(1)) + 2);
        p.offset_from(line) as usize + length(p)
    }
}

pub mod files;

pub mod stream;

pub mod matching;

pub mod collect;

pub mod enumerate;

pub mod search;

pub mod function;

pub mod stack;

pub mod resources;
pub mod results;

pub mod display;

pub mod jump;

pub mod controller;
pub mod retired;

#[cfg(test)]
mod tests {
    use super::{compare_ascii_nocase, is_static_tag_command, parse_tag_line_spans};

    #[test]
    fn tag_line_spans_parses_three_fields_and_rejects_malformed() {
        assert_eq!(
            parse_tag_line_spans(b"my_func\tsrc/lib.rs\t/^fn my_func/;\""),
            Some((7, 18, 19))
        );
        assert_eq!(parse_tag_line_spans(b""), None);
        assert_eq!(parse_tag_line_spans(b"no_tabs"), None);
        assert_eq!(parse_tag_line_spans(b"only_one\ttab"), None);
        assert_eq!(parse_tag_line_spans(b"empty_cmd\tfile.rs\t"), None);
    }

    #[test]
    fn static_tag_command_detects_tab_file_marker() {
        assert!(is_static_tag_command(b"/^static fn foo/;\t\"\tf\tfile:"));
        assert!(is_static_tag_command(b"12;\"\tfile:foo.c"));
        assert!(!is_static_tag_command(b"/^fn foo/;\"\tf"));
        assert!(!is_static_tag_command(b"file:not_after_tab"));
        assert!(!is_static_tag_command(b""));
    }

    #[test]
    fn compare_ascii_nocase_handles_case_and_prefix_bounds() {
        assert_eq!(compare_ascii_nocase(b"FooBar", b"foobar", 6), 0);
        assert_eq!(compare_ascii_nocase(b"FooBar", b"foobaz", 5), 0);
        assert!(compare_ascii_nocase(b"FooBar", b"foobaz", 6) < 0);
        assert!(compare_ascii_nocase(b"foo", b"fo", 5) > 0);
        assert_eq!(compare_ascii_nocase(b"", b"", 4), 0);
    }
}
