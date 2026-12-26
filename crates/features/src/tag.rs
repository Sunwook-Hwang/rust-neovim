//! Tag records borrow their packed line; patterns share canonical regex ownership.
use crate::regex::Match;
use core::{ffi::CStr, ops::Range, ptr};
use reovim_base::arena::WindowId;
use std::ffi::CString;

/// The parts of one line of a tags file, as places in it.
pub(crate) struct TagLine<'a> {
    text: &'a CStr,
    name_end: usize,
    filename_end: usize,
    command: usize,
    /// Where the command ends when fields follow it.
    command_end: Option<usize>,
    kind: Option<Range<usize>>,
    user_data: Option<Range<usize>>,
    /// The number after `line:`.
    line: i32,
}

impl<'a> TagLine<'a> {
    /// `None` when the line is not a name, a file and a command.
    pub(crate) fn parse(text: &'a CStr) -> Option<Self> {
        let (name_end, filename_end, command) = parse_tag_line_spans(text.to_bytes())?;
        let mut tag = Self {
            text,
            name_end,
            filename_end,
            command,
            command_end: None,
            kind: None,
            user_data: None,
            line: 0,
        };
        if let Some(at) = extra_fields_at(text, command) {
            let bytes = text.to_bytes();
            let bar = at > command && bytes[at - 1] == b'|';
            tag.command_end = Some(at - usize::from(bar));
            if bytes.get(at + 2) == Some(&b'\t') {
                let start = at + 3;
                let fields = parse_extra_fields(&bytes[start..]);
                let place = |(from, to)| start + from..start + to;
                tag.line = fields.line;
                tag.kind = fields.kind.map(place);
                tag.user_data = fields.user_data.map(place);
            }
        }
        Some(tag)
    }

    pub(crate) fn name(&self) -> &'a [u8] {
        &self.text.to_bytes()[..self.name_end]
    }

    pub(crate) fn filename(&self) -> &'a [u8] {
        &self.text.to_bytes()[self.name_end + 1..self.filename_end]
    }

    /// The command, when fields follow it.
    pub(crate) fn command(&self) -> Option<&'a [u8]> {
        Some(&self.text.to_bytes()[self.command..self.command_end?])
    }

    /// The command and all that follows it.
    pub(crate) fn command_and_rest(&self) -> &'a [u8] {
        &self.text.to_bytes()[self.command..]
    }

    pub(crate) fn kind(&self) -> Option<&'a [u8]> {
        self.kind.clone().map(|place| &self.text.to_bytes()[place])
    }

    pub(crate) fn user_data(&self) -> Option<&'a [u8]> {
        self.user_data
            .clone()
            .map(|place| &self.text.to_bytes()[place])
    }

    /// Where the fields after the command start: behind `;"` and the byte that follows.
    fn fields_start(&self) -> Option<usize> {
        Some((self.command_end? + 3).min(self.text.count_bytes()))
    }

    fn is_static(&self) -> bool {
        is_static_tag_command(self.command_and_rest())
    }
}

/// What is searched for, with the program of a regular expression.
pub(super) struct Pattern {
    /// Ends with a NUL.
    pub text: Vec<u8>,
    /// How many bytes of the text count.
    pub len: usize,
    /// The start of the text that every match has: its place and length.
    pub head: usize,
    pub head_len: usize,
    pub matched: Match,
}

impl Pattern {
    pub(crate) fn new(text: &CStr) -> Self {
        Self {
            text: text.to_bytes_with_nul().to_vec(),
            len: text.count_bytes(),
            head: 0,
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

    /// Keeps the first `len` bytes only.
    fn truncate(&mut self, len: usize) {
        self.text.truncate(len);
        self.text.push(0);
        self.len = len;
    }

    fn head(&self) -> &[u8] {
        &self.text[self.head..self.head + self.head_len]
    }

    fn prepare(&mut self, has_regex: bool) {
        self.head_len = self.len;
        if !has_regex {
            return;
        }
        self.head = match self.text[..] {
            [b'^', ..] => 1,
            [b'\\', b'<', ..] => 2,
            _ => 0,
        };
        self.head_len = 0;
        if self.head != 0 {
            let magic = crate::options::reovim_magic_isset();
            let special = |byte: &u8| {
                matches!(byte, 0 | b'\\' | b'$')
                    || magic && matches!(byte, b'.' | b'[' | b'~' | b'*')
            };
            let head = &self.text[self.head..];
            self.head_len = head.iter().position(special).unwrap_or(head.len());
        }
        self.head_len = shorten_to_taglength(self.head_len);
        let magic = i32::from(crate::options::reovim_magic_isset());
        // SAFETY: the text ends with a NUL and is only read; `drop` frees the program.
        self.matched.prog =
            unsafe { crate::regex::reovim_vim_regcomp(self.text.as_ptr().cast_mut(), magic) };
    }
}

impl Drop for Pattern {
    fn drop(&mut self) {
        if !self.matched.prog.is_null() {
            // SAFETY: the program is the one `prepare` or its last use left, freed only here.
            unsafe { crate::regex::boundaries::reovim_regex_free_program(self.matched.prog) };
        }
    }
}

/// `len`, or 'taglength' when that is less.
fn shorten_to_taglength(len: usize) -> usize {
    match reovim_base::option_values::TAGLENGTH.get() {
        0 => len,
        limit => len.min(usize::try_from(limit).unwrap_or(0)),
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

/// Where the regular expression at `start`, which ends at `delimiter`, ends in `text`.
fn regexp_end(text: &CStr, start: usize, delimiter: u8) -> usize {
    let rest = text.to_bytes_with_nul()[start..].as_ptr();
    // SAFETY: `rest` ends with a NUL; without a copy or a new start the pattern is only read, and
    // the result is a place in it.
    let end = unsafe {
        crate::regex::boundaries::reovim_regex_skip(rest.cast_mut(), i32::from(delimiter), 0)
    };
    start + (end.addr() - rest.addr())
}

/// The place of the `;"` that ends the command at `start`, when fields can follow it.
fn extra_fields_at(text: &CStr, start: usize) -> Option<usize> {
    let bytes = text.to_bytes_with_nul();
    let mut at = start;
    let mut first = bytes[at];
    loop {
        match bytes[at] {
            b'0'..=b'9' => {
                at += bytes[at..]
                    .iter()
                    .take_while(|b| b.is_ascii_digit())
                    .count();
            }
            delimiter @ (b'/' | b'?') => {
                at = regexp_end(text, at + 1, delimiter);
                if bytes[at] != first {
                    return None;
                }
                at += 1;
            }
            _ => {
                at += memchr::memmem::find(&bytes[at..], b"|;\"")? + 1;
                break;
            }
        }
        if bytes[at] != b';' || !matches!(bytes[at + 1], b'0'..=b'9' | b'/' | b'?') {
            break;
        }
        at += 1;
        first = bytes[at];
    }
    bytes[at..].starts_with(b";\"").then_some(at)
}
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
struct TagExtraFields {
    kind: Option<(usize, usize)>,
    user_data: Option<(usize, usize)>,
    line: i32,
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
            fields.line = reovim_base::text::atoi(&rest[pos + 5..]);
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

/// The full name of the file in the current buffer. Callbacks can end the buffer: it is a copy.
fn current_file() -> Option<CString> {
    let buffer = crate::value::window::host::curbuf_live()?;
    let name = buffer.read_cstr(reovim_state::typed_refs::buf::FULL_NAME)?;
    Some(name.to_owned())
}

fn current_window() -> Option<WindowId> {
    WindowId::from_ptr(crate::value::window::host::curwin_live()?.as_ptr())
}

/// Jumps to `tag`. `kind`: a `DT_` value.
pub fn jump_to(tag: &core::ffi::CStr, kind: i32, count: i32, force: bool, verbose: bool) {
    controller::reovim_tag_control(tag, kind, count, i32::from(force), verbose);
}

pub mod files;

pub mod stream;

pub mod matches;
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

    #[test]
    fn tag_line_places_follow_the_command() {
        use super::TagLine;
        let tag = TagLine::parse(c"a\tf.c\t/^x;\"$/;\"\tkind:fn\tline:7\tuser_data:u").unwrap();
        assert_eq!((tag.name(), tag.filename()), (&b"a"[..], &b"f.c"[..]));
        assert_eq!(
            &tag.command_and_rest()[..tag.command_end.unwrap() - 6],
            b"/^x;\"$/"
        );
        assert_eq!((tag.kind(), tag.line), (Some(&b"fn"[..]), 7));
        assert_eq!(tag.user_data(), Some(&b"u"[..]));
        let tag = TagLine::parse(c"a\tf\tcall x|;\"\tv").unwrap();
        assert_eq!(tag.command_end, Some(10));
        assert_eq!(tag.kind(), Some(&b"v"[..]));
        let tag = TagLine::parse(c"a\tf\t12;/x/;\"").unwrap();
        assert_eq!((tag.command_end, tag.fields_start()), (Some(10), Some(12)));
        let tag = TagLine::parse(c"a\tf\t/x;\"\tv").unwrap();
        assert_eq!((tag.command_end, tag.kind()), (None, None));
        assert!(TagLine::parse(c"a\tf").is_none());
    }
}
