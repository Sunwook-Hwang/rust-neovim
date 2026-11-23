//! Tag records borrow their packed line; patterns share canonical regex ownership.
use crate::regex::{Match, RegexHost};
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
#[repr(C)]
pub struct TagHost {
    pub regex: *const RegexHost,
    pub options: *const crate::options::OptionHost,
    pub length: *const i64,
}
#[inline]
unsafe fn cluster_len(h: &TagHost, p: *const u8) -> i32 {
    unsafe {
        if *p == 0 {
            return 0;
        }
        if *p < 0x80 && *p.add(1) < 0x80 {
            return 1;
        }
        let r = &*h.regex;
        let arabic = *r.arabic_shape != 0 && *r.terminal_bidi == 0;
        crate::grapheme::cluster_from_length_with::<false>(
            p,
            usize::MAX,
            crate::utf8::byte_length(p, usize::MAX),
            |first, second, state| {
                crate::grapheme::reovim_composinglike(
                    first,
                    second,
                    state,
                    r.grapheme_break,
                    arabic,
                )
            },
        )
    }
}
unsafe extern "C" {
    fn strstr(text: *const u8, needle: *const u8) -> *mut u8;
    fn atoi(text: *const u8) -> i32;
    fn strpbrk(text: *const u8, accept: *const u8) -> *mut u8;
}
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
unsafe fn parse_line(line: *mut u8, t: *mut Pointers) -> i32 {
    unsafe {
        (*t).name = line;
        let mut p = find(line, b'\t');
        if p.is_null() {
            return 0;
        }
        (*t).name_end = p;
        if *p != 0 {
            p = p.add(1);
        }
        (*t).filename = p;
        p = find(p, b'\t');
        if p.is_null() {
            return 0;
        }
        (*t).filename_end = p;
        if *p != 0 {
            p = p.add(1);
        }
        if *p == 0 {
            return 0;
        }
        (*t).command = p;
        1
    }
}
unsafe fn extra(h: &TagHost, position: *mut *mut u8) -> i32 {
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
                    h.regex,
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
unsafe fn parse_match(h: &TagHost, mut line: *mut u8, t: *mut Pointers) -> i32 {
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
        if extra(h, &mut p) == 1 {
            (*t).command_end = if p > (*t).command && *p.sub(1) == b'|' {
                p.sub(1)
            } else {
                p
            };
            p = p.add(2);
            let separator = *p;
            p = p.add(1);
            if separator == b'\t' {
                while (*p).is_ascii_alphabetic() || cluster_len(h, p) > 1 {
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
                    p = tab.add(cluster_len(h, tab) as usize);
                }
            }
        }
        if !(*t).kind.is_null() {
            p = (*t).kind;
            while *p != 0 && !matches!(*p, b'\t' | b'\r' | b'\n') {
                p = p.add(cluster_len(h, p) as usize);
            }
            (*t).kind_end = p;
        }
        if !(*t).user_data.is_null() {
            p = (*t).user_data;
            while *p != 0 && !matches!(*p, b'\t' | b'\r' | b'\n') {
                p = p.add(cluster_len(h, p) as usize);
            }
            (*t).user_data_end = p;
        }
        result
    }
}
unsafe fn static_tag(t: *const Pointers) -> bool {
    unsafe {
        let mut p = (*t).command;
        loop {
            p = find(p, b'\t');
            if p.is_null() {
                return false;
            }
            p = p.add(1);
            if prefix(p, b"file:") {
                return true;
            }
        }
    }
}
unsafe fn compare(mut left: *const u8, mut right: *const u8, mut count: usize) -> i32 {
    unsafe {
        while count > 0 {
            let difference =
                (*left).to_ascii_uppercase() as i32 - (*right).to_ascii_uppercase() as i32;
            if difference != 0 {
                return difference;
            }
            if *left == 0 {
                break;
            }
            left = left.add(1);
            right = right.add(1);
            count -= 1;
        }
        0
    }
}
unsafe fn prepare(h: &TagHost, p: *mut Pattern, has_regex: bool) {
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
                    let magic = crate::options::reovim_magic_isset(h.options);
                    let byte = *(*p).head.offset((*p).head_len as isize);
                    if matches!(byte, b'\\' | b'$')
                        || magic && matches!(byte, b'.' | b'[' | b'~' | b'*')
                    {
                        break;
                    }
                    (*p).head_len += 1;
                }
            }
            if *h.length != 0 && i64::from((*p).head_len) > *h.length {
                (*p).head_len = *h.length as i32;
            }
        }
        (*p).matched.prog = if has_regex {
            crate::regex::reovim_vim_regcomp(
                (*p).pattern,
                i32::from(crate::options::reovim_magic_isset(h.options)),
                h.regex,
            )
        } else {
            ptr::null_mut()
        };
    }
}
macro_rules! export{
 ($symbol:ident,$inner:ident,($($arg:ident:$ty:ty),*)->$ret:ty)=>{
 /// # Safety
 /// Native inputs and host obey the packed tag/parser pointer and program ownership contracts.
 #[allow(dead_code)] pub(crate) unsafe extern "C" fn $symbol($($arg:$ty,)*host:*const TagHost)->$ret{unsafe{$inner(&*host,$($arg),*)}}
 };
}
unsafe fn line_entry(_h: &TagHost, line: *mut u8, t: *mut Pointers) -> i32 {
    unsafe { parse_line(line, t) }
}
unsafe fn static_entry(_h: &TagHost, t: *const Pointers) -> bool {
    unsafe { static_tag(t) }
}
unsafe fn compare_entry(_h: &TagHost, left: *const u8, right: *const u8, n: usize) -> i32 {
    unsafe { compare(left, right, n) }
}
unsafe fn packed_len(_h: &TagHost, line: *const u8) -> usize {
    unsafe {
        let p = line.add(length(line.add(1)) + 2);
        p.offset_from(line) as usize + length(p)
    }
}
export!(reovim_tag_parse_line,line_entry,(line:*mut u8,t:*mut Pointers)->i32);
export!(reovim_tag_parse_match,parse_match,(line:*mut u8,t:*mut Pointers)->i32);
export!(reovim_tag_extra,extra,(position:*mut *mut u8)->i32);
export!(reovim_tag_static,static_entry,(t:*const Pointers)->bool);
export!(reovim_tag_compare,compare_entry,(left:*const u8,right:*const u8,n:usize)->i32);
export!(reovim_tag_prepare,prepare,(p:*mut Pattern,has_regex:bool)->());
export!(reovim_tag_packed_len,packed_len,(line:*const u8)->usize);
crate::foundations::layout!(
    reovim_tag_layout,
    Pointers {
        name,
        name_end,
        filename,
        filename_end,
        command,
        command_end,
        tag_filename,
        kind,
        kind_end,
        user_data,
        user_data_end,
        line
    },
    Pattern {
        pattern,
        len,
        head,
        head_len,
        matched
    },
    TagHost {
        regex,
        options,
        length
    }
);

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
