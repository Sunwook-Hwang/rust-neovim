//! Line parsing, directory/file stacks and entry creation share one Quickfix owner.
use super::{
    Entry, EntryMark, HeldValue, List, ListHandle,
    input::{LineStatus, State},
    parser::{self, Fields, Format},
    retired,
};
use crate::{
    filesystem::{os_isdir, os_path_exists},
    paths::native::join,
    storage::buffer,
    value::{self, Value, window},
};
use core::{ffi::CStr, ptr};
use reovim_base::buffer_store::BufferNumber;
use reovim_base::typed_refs::{buf, win};
use std::{borrow::Cow, ffi::CString};

const PATH_FLAGS: u32 = crate::paths::HOST_PATH_FLAGS;

/// Outcome of parsing one input line against 'errorformat' (C `qf_parse_line`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum ParsedLine {
    /// The line yields a new entry (C `QF_OK`).
    Entry,
    /// The line was consumed without a new entry: a `%-` match or a `%C`/`%Z` continuation
    /// merged into the previous entry (C `QF_IGNORE_LINE`). Parsing goes on.
    Ignored,
    /// The input is invalid; the whole list is abandoned (C `QF_FAIL`).
    Failed,
}

/// Outcome of a `%O`/`%P`/`%Q` file-stack prefix (C `qf_parse_file_pfx`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum FilePrefix {
    Done,
    /// The rest of the line after the file name is scanned again (C `QF_MULTISCAN`).
    RescanTail,
}

/// Outcome of processing the next quickfix input line (C `qf_init_process_nextline`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum NextLine {
    Added,
    Ignored,
    Eof,
    Failed,
}

/// Semantic classification of a Vim `errorformat` prefix code byte.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum FormatPrefix {
    DirectoryEnter,
    DirectoryLeave,
    MultilineStart,
    MultilineCont,
    MultilineEnd,
    FilePush,
    FilePop,
    FileOpen,
    Standard,
}

impl FormatPrefix {
    #[inline]
    const fn from_byte(code: u8) -> Self {
        match code {
            b'D' => Self::DirectoryEnter,
            b'X' => Self::DirectoryLeave,
            b'A' | b'E' | b'W' | b'I' | b'N' => Self::MultilineStart,
            b'C' => Self::MultilineCont,
            b'Z' => Self::MultilineEnd,
            b'P' => Self::FilePush,
            b'Q' => Self::FilePop,
            b'O' => Self::FileOpen,
            _ => Self::Standard,
        }
    }
}

/// Merges unset scalar metadata fields from a multiline continuation line into `entry`.
fn merge_multiline_metadata(
    entry: &mut Entry,
    fields: &Fields,
    is_printable: impl Fn(i32) -> bool,
) {
    if entry.number == -1 {
        entry.number = fields.number;
    }
    if is_printable(fields.kind as i32) && entry.kind == 0 {
        entry.kind = fields.kind;
    }
    if entry.line == 0 {
        entry.line = fields.line;
    }
    if entry.end_line == 0 {
        entry.end_line = fields.end_line;
    }
    if entry.column == 0 {
        entry.column = fields.column;
        entry.visual = fields.visual as i8;
    }
    if entry.end_column == 0 {
        entry.end_column = fields.end_column;
    }
}
/// Pushes `name` onto a directory/file stack.
///
/// For relative directory pushes (`!is_file && !is_abs`) onto a non-empty stack, searches
/// from top to bottom for an existing directory formed by `concat_and_check_dir(ancestor, name)`,
/// unwinding any non-matching entries above it; if none matches, clears the stack and pushes `name`.
fn push_path_stack_safe(
    stack: &mut Vec<CString>,
    name: &CStr,
    is_file: bool,
    is_abs: bool,
    mut concat_if_dir: impl FnMut(&CStr, &CStr) -> Option<CString>,
) {
    if is_abs || stack.is_empty() || is_file {
        stack.push(name.to_owned());
        return;
    }
    for idx in (0..stack.len()).rev() {
        if let Some(joined) = concat_if_dir(&stack[idx], name) {
            stack.truncate(idx + 1);
            stack.push(joined);
            return;
        }
    }
    stack.clear();
    stack.push(name.to_owned());
}

/// Unwinds intermediate entries below the top of `stack` until an ancestor satisfies
/// `exists_in_dir(ancestor, name)`. Keeps the current top entry intact and returns the index
/// of the matched ancestor (if any).
fn guess_dir_stack_safe(
    stack: &mut Vec<CString>,
    mut exists_in_dir: impl FnMut(&CStr) -> bool,
) -> Option<usize> {
    if stack.len() < 2 {
        return None;
    }
    let top = stack.pop().unwrap();
    let mut matched = None;
    for idx in (0..stack.len()).rev() {
        if exists_in_dir(&stack[idx]) {
            matched = Some(idx);
            break;
        }
    }
    match matched {
        Some(idx) => {
            stack.truncate(idx + 1);
            stack.push(top);
            Some(idx)
        }
        None => {
            stack.clear();
            stack.push(top);
            None
        }
    }
}

fn push_path(name: &CStr, stack: &mut Vec<CString>, file: bool) {
    let is_abs = crate::paths::is_abs_name_bytes(name.to_bytes(), PATH_FLAGS);
    push_path_stack_safe(stack, name, file, is_abs, |ancestor, rel| {
        Some(join(ancestor, rel)).filter(|path| os_isdir(path))
    });
}

/// The directory of the stack that `name` exists in, the top one left out.
fn guess<'a>(directories: &'a mut Vec<CString>, name: &CStr) -> Option<&'a CStr> {
    guess_dir_stack_safe(directories, |ancestor| {
        os_path_exists(&join(ancestor, name))
    })
    .map(|index| directories[index].as_c_str())
}

/// The file that `name` in the directory of the list means, when that is not `name` itself.
fn name_in_list_directory(list: &mut List, name: &CStr) -> Option<CString> {
    let directory = list.directories.last()?;
    if crate::paths::is_abs_name_bytes(name.to_bytes(), PATH_FLAGS) {
        return None;
    }
    let path = join(directory, name);
    if os_path_exists(&path) {
        return Some(path);
    }
    // It may be in one of the directories entered before.
    guess(&mut list.directories, name).map(|directory| join(directory, name))
}

/// The number of the buffer for the file `name`, made when there is none; 0 without a name.
///
/// To make a buffer runs autocommands, which can change the list.
fn file_number(list: &ListHandle, in_directory: bool, name: Option<&CStr>) -> i32 {
    let Some(name) = name.filter(|name| !name.is_empty()) else {
        return 0;
    };
    let joined = in_directory
        .then(|| list.with(|list| name_in_list_directory(list, name)))
        .flatten();
    let text = joined.as_deref().unwrap_or(name);
    let text_bytes = text.to_bytes();
    let made = retired::last_buffer(text_bytes).unwrap_or_else(|| {
        // buflist_new runs autocommands, which can wipe the buffer that it made.
        let made = window::buflist_new(Some(text), None, 0, 16);
        let made = made.map_or(BufferNumber::NONE, |b| BufferNumber::of(b.as_ref()));
        retired::set_last_buffer(text_bytes, made);
        made
    });
    let Some(mut b) = made.get_mut() else {
        return 0;
    };
    b.write(buf::HAS_QF_ENTRY, entry_flag(list));
    b.read(buf::NUMBER)
}

/// What a buffer with an entry in `list` notes: 1 for a quickfix list, 2 for a location list.
fn entry_flag(list: &ListHandle) -> i32 {
    if list.with(|list| list.kind) == 0 {
        1
    } else {
        2
    }
}
fn directory_prefix(code: i32, f: &mut Fields, list: &mut List) -> bool {
    if code == b'D' as i32 {
        if !f.has_filename() {
            return false;
        }
        push_path(f.filename(), &mut list.directories, false);
    } else if code == b'X' as i32 {
        list.directories.pop();
    }
    true
}
fn file_prefix(code: i32, f: &mut Fields, list: &mut List, has_tail: bool) -> FilePrefix {
    f.valid = false;
    if !f.has_filename() || os_path_exists(f.filename()) {
        if f.has_filename() && code == b'P' as i32 {
            push_path(f.filename(), &mut list.files, true);
        } else if code == b'Q' as i32 {
            list.files.pop();
        }
        f.clear_filename();
        if has_tail {
            list.scan = true;
            return FilePrefix::RescanTail;
        }
    }
    FilePrefix::Done
}
/// The file of an entry: the one in its line, or the one that `%P` named. In a directory that `%D`
/// entered an entry without a file has the empty name. The list can change while autocommands run.
fn filename<'a>(list: &List, f: &'a Fields) -> Option<Cow<'a, CStr>> {
    if f.has_filename() || !list.directories.is_empty() {
        Some(Cow::Borrowed(f.filename()))
    } else if f.valid {
        list.files.last().cloned().map(Cow::Owned)
    } else {
        None
    }
}

/// Adds a `%C` or `%Z` line to the last entry of the list.
fn multiline(code: i32, list: &ListHandle, f: &Fields) -> ParsedLine {
    if !list.with(|list| list.ignore) {
        let merged = list.with(|list| {
            let last = list.entries.len().checked_sub(1)?;
            let e = &mut list.entries[last];
            if f.has_message() {
                let mut text = core::mem::take(&mut e.text).into_bytes();
                text.push(b'\n');
                text.extend_from_slice(f.message().to_bytes());
                e.text = CString::new(text).expect("two texts without a NUL");
            }
            merge_multiline_metadata(e, f, |ch| crate::unicode::CHARTAB.is_printable(ch));
            Some((e.buffer, EntryMark::new(list, last)))
        });
        let Some((buffer, e)) = merged else {
            return ParsedLine::Failed;
        };
        if buffer == 0 {
            // The autocommands of a new buffer can free the entry.
            let file = list.with(|list| filename(list, f));
            let number = file_number(list, true, file.as_deref());
            list.with(|list| {
                if e.is_in(list) {
                    list.entries[e.at].buffer = number;
                }
            });
        }
    }
    if code == b'Z' as i32 {
        list.with(|list| {
            list.multiline = false;
            list.ignore = false;
        });
    }
    crate::upcalls_l5_input::reovim_upcall_l5i_os_line_breakcheck();
    ParsedLine::Ignored
}
fn line(
    list: &ListHandle,
    mut text: *mut u8,
    mut len: usize,
    formats: &mut [Format],
    f: &mut Fields,
) -> ParsedLine {
    // SAFETY: `list` is a live `List` and `text` is a mutable NUL-terminated buffer of `len` bytes.
    unsafe {
        let mut code = 0;
        loop {
            let line = CStr::from_ptr(text.cast());
            let input = core::slice::from_raw_parts(text, len);
            let mut rest = None;
            let start_idx = retired::take_fmt_start_idx().unwrap_or(0);
            f.valid = true;
            let mut matched_idx = None;
            for (idx, fmt) in formats.iter_mut().enumerate().skip(start_idx) {
                code = fmt.prefix as u8 as i32;
                if parser::parse_fields(
                    line,
                    input,
                    fmt,
                    f,
                    list.with(|list| list.multiline),
                    list.with(|list| list.scan),
                    &mut rest,
                ) {
                    matched_idx = Some(idx);
                    break;
                }
            }
            let tail = rest.map_or(ptr::null_mut(), |at| text.add(at));
            list.with(|list| list.scan = false);
            let prefix = FormatPrefix::from_byte(code as u8);
            if matched_idx.is_none()
                || matches!(
                    prefix,
                    FormatPrefix::DirectoryEnter | FormatPrefix::DirectoryLeave
                )
            {
                if matched_idx.is_some() && !list.with(|list| directory_prefix(code, f, list)) {
                    crate::message::emsg_cstr(c"E379: Missing or empty directory name");
                    return ParsedLine::Failed;
                }
                f.set_nomatch(input);
                if matched_idx.is_none() {
                    list.with(|list| {
                        list.multiline = false;
                        list.ignore = false;
                    });
                }
            } else if let Some(idx) = matched_idx {
                if formats[idx].continue_here != 0 {
                    retired::set_fmt_start_idx(Some(idx));
                }
                match prefix {
                    FormatPrefix::MultilineStart => {
                        list.with(|list| {
                            list.multiline = true;
                            list.ignore = false;
                        });
                    }
                    FormatPrefix::MultilineCont | FormatPrefix::MultilineEnd => {
                        return multiline(code, list, f);
                    }
                    FormatPrefix::FileOpen | FormatPrefix::FilePush | FormatPrefix::FilePop
                        if list.with(|list| {
                            file_prefix(code, f, list, !tail.is_null() && *tail != 0)
                        }) == FilePrefix::RescanTail =>
                    {
                        let p = crate::text::reovim_text_skipwhite(tail);
                        let n = crate::text::length(p);
                        if n >= len {
                            return ParsedLine::Ignored;
                        }
                        text = p;
                        len = n;
                        continue;
                    }
                    _ => {}
                }
                if formats[idx].flags == b'-' as i8 {
                    list.with(|list| list.ignore |= list.multiline);
                    return ParsedLine::Ignored;
                }
            }
            return ParsedLine::Entry;
        }
    }
}

/// What a new entry is made of.
#[derive(Default)]
pub(super) struct NewEntry<'a> {
    /// The buffer; 0 for the one of the file `name`.
    pub buffer: i32,
    pub name: Option<&'a CStr>,
    /// Whether `name` can be in the directory that the list is in.
    pub in_directory: bool,
    pub module: Option<&'a CStr>,
    pub text: Cow<'a, CStr>,
    pub line: i32,
    pub end_line: i32,
    pub column: i32,
    pub end_column: i32,
    pub visual: i8,
    pub pattern: Option<&'a CStr>,
    pub number: i32,
    pub kind: i8,
    pub user: Option<HeldValue>,
    pub valid: bool,
}

/// Adds an entry at the end of the list.
///
/// This can make a buffer, and its autocommands can change the list: the entry goes to what is in
/// the place of the list then.
pub(super) fn reovim_qf_add_entry(list: &ListHandle, new: NewEntry<'_>) {
    let number = if new.buffer != 0 {
        if let Some(mut b) = BufferNumber::from(new.buffer).get_mut() {
            b.write(
                buf::HAS_QF_ENTRY,
                b.read(buf::HAS_QF_ENTRY) | entry_flag(list),
            );
        }
        new.buffer
    } else {
        file_number(list, new.in_directory, new.name)
    };
    // The name matters only when it is another one than that of the buffer. An entry without a buffer
    // can get one from a later line; until then number 0 is the alternate file, as everywhere.
    let filename = new.name.and_then(|name| {
        let buffer = if number != 0 {
            BufferNumber::from(number).get()
        } else {
            BufferNumber::from(window::host::curwin_live()?.read(win::ALT_FNUM)).get()
        };
        let known = buffer.as_ref()?.read_cstr(buf::FULL_NAME)?;
        let full = crate::paths::native::fix_name_text(name);
        (!crate::paths::native::same_name(&full, &known))
            .then(|| super::try_shorten_fname(&full).to_owned())
    });
    let given = |text: Option<&CStr>| text.filter(|text| !text.is_empty()).map(CStr::to_owned);
    let entry = Entry {
        line: new.line,
        end_line: new.end_line,
        buffer: number,
        column: new.column,
        end_column: new.end_column,
        number: new.number,
        module: given(new.module),
        filename,
        pattern: given(new.pattern),
        text: new.text.into_owned(),
        user: new.user.unwrap_or_default(),
        visual: new.visual,
        kind: if new.kind == 1 || crate::unicode::CHARTAB.is_printable(i32::from(new.kind)) {
            new.kind
        } else {
            0
        },
        cleared: false,
        valid: new.valid,
    };
    list.with(|list| {
        list.has_user |= entry.user.kind != 0;
        list.push(entry);
    });
}
pub(super) fn reovim_qf_process_line(
    list: &ListHandle,
    formats: &mut [Format],
    s: &mut State,
    f: &mut Fields,
) -> NextLine {
    match s.next_line() {
        LineStatus::Line => {}
        LineStatus::Eof => return NextLine::Eof,
        LineStatus::Error => return NextLine::Failed,
    }
    match line(list, s.line_ptr(), s.line_len(), formats, f) {
        ParsedLine::Entry => {}
        ParsedLine::Ignored => return NextLine::Ignored,
        ParsedLine::Failed => return NextLine::Failed,
    }
    let file = list.with(|list| filename(list, f));
    let new = NewEntry {
        buffer: f.buffer,
        name: file.as_deref(),
        in_directory: true,
        module: Some(f.module()),
        text: Cow::Borrowed(f.message()),
        line: f.line,
        end_line: f.end_line,
        column: f.column,
        end_column: f.end_column,
        visual: f.visual as i8,
        pattern: Some(f.pattern()),
        number: f.number,
        kind: f.kind,
        user: None,
        valid: f.valid,
    };
    reovim_qf_add_entry(list, new);
    NextLine::Added
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::value::TypedPayload;

    #[test]
    fn format_prefix_classifies_all_errorformat_codes() {
        assert_eq!(FormatPrefix::from_byte(b'D'), FormatPrefix::DirectoryEnter);
        assert_eq!(FormatPrefix::from_byte(b'X'), FormatPrefix::DirectoryLeave);
        for b in *b"AEWIN" {
            assert_eq!(FormatPrefix::from_byte(b), FormatPrefix::MultilineStart);
        }
        assert_eq!(FormatPrefix::from_byte(b'C'), FormatPrefix::MultilineCont);
        assert_eq!(FormatPrefix::from_byte(b'Z'), FormatPrefix::MultilineEnd);
        assert_eq!(FormatPrefix::from_byte(b'P'), FormatPrefix::FilePush);
        assert_eq!(FormatPrefix::from_byte(b'Q'), FormatPrefix::FilePop);
        assert_eq!(FormatPrefix::from_byte(b'O'), FormatPrefix::FileOpen);
        assert_eq!(FormatPrefix::from_byte(0), FormatPrefix::Standard);
        assert_eq!(FormatPrefix::from_byte(b'S'), FormatPrefix::Standard);
    }

    #[test]
    fn merge_multiline_metadata_fills_only_unset_fields() {
        let mut entry = Entry {
            end_line: 9,
            number: -1,
            valid: true,
            ..Entry::default()
        };
        let fields = Fields {
            filename: Vec::new(),
            module: Vec::new(),
            message: Vec::new(),
            pattern: Vec::new(),
            number: 42,
            kind: b'W' as i8,
            valid: true,
            line: 12,
            end_line: 99,
            column: 7,
            end_column: 15,
            visual: true,
            buffer: 0,
        };
        merge_multiline_metadata(&mut entry, &fields, |ch| (0x20..=0x7e).contains(&ch));
        assert_eq!(entry.number, 42);
        assert_eq!(entry.kind, b'W' as i8);
        assert_eq!(entry.line, 12);
        assert_eq!(entry.end_line, 9); // already set, must not be overwritten
        assert_eq!(entry.column, 7);
        assert_eq!(entry.visual, 1);
        assert_eq!(entry.end_column, 15);
    }

    #[test]
    fn dir_and_file_stack_push_and_guess_unwind_stale_ancestors() {
        let mut dirs: Vec<CString> = Vec::new();
        push_path_stack_safe(&mut dirs, c"/root", false, true, |_, _| None);
        assert_eq!(dirs, vec![c"/root".to_owned()]);

        // Relative subdir found under /root
        push_path_stack_safe(&mut dirs, c"sub", false, false, |anc, rel| {
            if anc == c"/root" && rel == c"sub" {
                Some(c"/root/sub".to_owned())
            } else {
                None
            }
        });
        assert_eq!(dirs, vec![c"/root".to_owned(), c"/root/sub".to_owned()]);

        // Push a third nested dir, then guess finds /root (index 0) and unwinds /root/sub
        push_path_stack_safe(&mut dirs, c"/other", false, true, |_, _| None);
        let found = guess_dir_stack_safe(&mut dirs, |anc| anc == c"/root");
        assert_eq!(found, Some(0));
        assert_eq!(dirs, vec![c"/root".to_owned(), c"/other".to_owned()]);

        // File stack always pushes without directory lookup
        let mut files: Vec<CString> = Vec::new();
        push_path_stack_safe(&mut files, c"a.rs", true, false, |_, _| unreachable!());
        push_path_stack_safe(&mut files, c"b.rs", true, false, |_, _| unreachable!());
        assert_eq!(files.pop(), Some(c"b.rs".to_owned()));
        assert_eq!(files, vec![c"a.rs".to_owned()]);
    }
}
