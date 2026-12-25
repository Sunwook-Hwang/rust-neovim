//! Tag records borrow their packed line; patterns share canonical regex ownership.
use crate::regex::Match;
use core::ptr;
use reovim_base::arena::WindowId;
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

impl Default for Pointers {
    fn default() -> Self {
        Self {
            name: ptr::null_mut(),
            name_end: ptr::null_mut(),
            filename: ptr::null_mut(),
            filename_end: ptr::null_mut(),
            command: ptr::null_mut(),
            command_end: ptr::null_mut(),
            tag_filename: ptr::null_mut(),
            kind: ptr::null_mut(),
            kind_end: ptr::null_mut(),
            user_data: ptr::null_mut(),
            user_data_end: ptr::null_mut(),
            line: 0,
        }
    }
}

#[repr(C)]
pub struct Pattern {
    pub pattern: *mut u8,
    pub len: i32,
    pub head: *mut u8,
    pub head_len: i32,
    pub matched: Match,
}

impl Pattern {
    pub(crate) fn new(pattern: *mut u8, len: i32) -> Self {
        Self {
            pattern,
            len,
            head: ptr::null_mut(),
            head_len: 0,
            matched: Match {
                prog: ptr::null_mut(),
                start: [ptr::null_mut(); 10],
                end: [ptr::null_mut(); 10],
                col: 0,
                ic: false,
            },
        }
    }
}
use crate::ffi::libc_ext::strstr;
use crate::garray::string_len as length;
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

fn parse_line(line: *mut u8, t: *mut Pointers) -> i32 {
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
fn extra(position: *mut *mut u8) -> i32 {
    // SAFETY: `position` points to a readable NUL-terminated extra-fields pointer inside a tag line.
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
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
struct TagExtraFields {
    kind: Option<(usize, usize)>,
    user_data: Option<(usize, usize)>,
    line: i32,
}

fn parse_decimal_prefix(bytes: &[u8]) -> i32 {
    let mut rest = bytes;
    while let Some(&b) = rest.first() {
        if matches!(b, b' ' | b'\t') {
            rest = &rest[1..];
        } else {
            break;
        }
    }
    let (neg, rest) = match rest.first() {
        Some(b'-') => (true, &rest[1..]),
        Some(b'+') => (false, &rest[1..]),
        _ => (false, rest),
    };
    let mut value = 0i32;
    for &b in rest {
        if !b.is_ascii_digit() {
            break;
        }
        value = value.wrapping_mul(10).wrapping_add(i32::from(b - b'0'));
    }
    if neg { value.wrapping_neg() } else { value }
}

fn field_value_end(bytes: &[u8], start: usize) -> usize {
    bytes[start..]
        .iter()
        .position(|&b| matches!(b, b'\t' | b'\r' | b'\n'))
        .map_or(bytes.len(), |rel| start + rel)
}

/// Parses tab-separated ctags extension fields (`kind:`, `user_data:`, `line:`,
/// or bare kind letter) from `rest` (the slice immediately after `;\"\t`) into
/// byte-range spans and parsed line number.
fn parse_extra_fields(rest: &[u8]) -> TagExtraFields {
    let mut fields = TagExtraFields::default();
    let mut pos = 0usize;
    while let Some(&first) = rest.get(pos) {
        if !first.is_ascii_alphabetic() && first < 0x80 {
            break;
        }
        let slice = &rest[pos..];
        if slice.starts_with(b"kind:") {
            let start = pos + 5;
            fields.kind = Some((start, field_value_end(rest, start)));
        } else if slice.starts_with(b"user_data:") {
            let start = pos + 10;
            fields.user_data = Some((start, field_value_end(rest, start)));
        } else if slice.starts_with(b"line:") {
            fields.line = parse_decimal_prefix(&rest[pos + 5..]);
        }
        if fields.kind.is_some() && fields.user_data.is_some() {
            break;
        }
        let delim = slice.iter().position(|&b| b == b':' || b == b'\t');
        let tab = match delim {
            Some(rel) if slice[rel] == b':' => slice[rel + 1..]
                .iter()
                .position(|&b| b == b'\t')
                .map(|t| pos + rel + 1 + t),
            other => {
                fields.kind = Some((pos, field_value_end(rest, pos)));
                other.map(|rel| pos + rel)
            }
        };
        let Some(tab_pos) = tab else {
            break;
        };
        pos = tab_pos + 1;
    }
    fields
}

fn parse_match(mut line: *mut u8, t: *mut Pointers) -> i32 {
    // SAFETY: `line` is a packed tag match record and `t` is a writable `Pointers` struct.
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
                let rest = core::ffi::CStr::from_ptr(p.cast()).to_bytes();
                let parsed = parse_extra_fields(rest);
                (*t).line = parsed.line;
                if let Some((start, end)) = parsed.kind {
                    (*t).kind = p.add(start);
                    (*t).kind_end = p.add(end);
                }
                if let Some((start, end)) = parsed.user_data {
                    (*t).user_data = p.add(start);
                    (*t).user_data_end = p.add(end);
                }
            }
        }
        result
    }
}
fn static_tag(t: *const Pointers) -> bool {
    // SAFETY: `(*t).command` is a valid NUL-terminated C string from a parsed tag line.
    unsafe {
        let command = core::ffi::CStr::from_ptr((*t).command.cast()).to_bytes();
        is_static_tag_command(command)
    }
}
fn compare(left: *const u8, right: *const u8, count: usize) -> i32 {
    // SAFETY: `left` and `right` are valid NUL-terminated C strings.
    unsafe {
        let l = core::ffi::CStr::from_ptr(left.cast()).to_bytes();
        let r = core::ffi::CStr::from_ptr(right.cast()).to_bytes();
        compare_ascii_nocase(l, r, count)
    }
}
fn prepare(p: *mut Pattern, has_regex: bool) {
    // SAFETY: `p` is a live `Pattern` struct with a valid NUL-terminated `pattern` pointer.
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
            if reovim_base::option_values::TAGLENGTH.get() != 0
                && i64::from((*p).head_len) > reovim_base::option_values::TAGLENGTH.get()
            {
                (*p).head_len = reovim_base::option_values::TAGLENGTH.get() as i32;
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
fn packed_len(line: *const u8) -> usize {
    // SAFETY: `line` is a packed NUL-delimited tag match record.
    unsafe {
        let p = line.add(length(line.add(1)) + 2);
        p.offset_from(line) as usize + length(p)
    }
}

fn current_window() -> Option<WindowId> {
    WindowId::from_ptr(crate::value::window::host::curwin_live()?.as_ptr())
}

/// Jumps to `tag`. `kind`: a `DT_` value.
pub fn jump_to(tag: &core::ffi::CStr, kind: i32, count: i32, force: bool, verbose: bool) {
    let mut tag = tag.to_bytes_with_nul().to_vec();
    controller::reovim_tag_control(tag.as_mut_ptr(), kind, count, i32::from(force), verbose);
}

pub mod files;

pub mod stream;

pub mod matching;

pub mod collect;

pub mod enumerate;

pub mod search;

pub mod function;
pub mod help;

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

    #[test]
    fn parse_extra_fields_extracts_bare_and_keyed_fields() {
        use super::{TagExtraFields, parse_extra_fields};
        let bare = b"f\tline:42\tuser_data:abc\n";
        let f = parse_extra_fields(bare);
        assert_eq!(f.kind, Some((0, 1)));
        assert_eq!(&bare[0..1], b"f");
        assert_eq!(f.line, 42);
        assert_eq!(f.user_data, Some((20, 23)));
        assert_eq!(&bare[20..23], b"abc");

        let keyed = b"line:108\tkind:struct\tlanguage:Rust";
        let k = parse_extra_fields(keyed);
        assert_eq!(k.line, 108);
        assert_eq!(k.kind, Some((14, 20)));
        assert_eq!(&keyed[14..20], b"struct");
        assert_eq!(k.user_data, None);

        assert_eq!(parse_extra_fields(b""), TagExtraFields::default());
        assert_eq!(parse_extra_fields(b"123invalid"), TagExtraFields::default());
    }
}
