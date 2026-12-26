//! Line parsing, directory/file stacks and entry creation share one Quickfix owner.
use super::{
    Entry, EntryKey, List, ListHandle,
    input::{LineStatus, State},
    parser::{self, Fields, Format},
    retired,
};
use crate::allocation::reovim_xstrdup as duplicate;
use crate::value::TypedPayload;
use crate::{
    filesystem::{os_isdir, os_path_exists},
    paths::native::join,
    storage::buffer,
    value::{self, Value, window},
};
use core::{ffi::CStr, ptr};
use reovim_base::buffer_store::BufferNumber;
use reovim_base::typed_refs::{LiveBuffer, buf};
use std::ffi::CString;

const BUFFER_ENTRY: usize = 10168;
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

fn fnum(list: *mut List, directory: *mut u8, name: *mut u8) -> i32 {
    // SAFETY: `list` is a live `List`; `directory` and `name` are null or NUL-terminated C strings.
    unsafe {
        if name.is_null() || *name == 0 {
            return 0;
        }
        let name = CStr::from_ptr(name.cast());
        let mut joined = None;
        if !directory.is_null() && !crate::paths::is_abs_name_bytes(name.to_bytes(), PATH_FLAGS) {
            let mut path = join(CStr::from_ptr(directory.cast()), name);
            if !os_path_exists(&path) {
                path = guess(&mut (*list).contents.directories, name)
                    .map_or_else(|| name.to_owned(), |directory| join(directory, name));
            }
            joined = Some(path);
        }
        let text = joined.as_deref().unwrap_or(name);
        let text_bytes = text.to_bytes();
        let made = retired::last_buffer(text_bytes).unwrap_or_else(|| {
            let made =
                window::reovim_buflist_new(text.as_ptr().cast_mut().cast(), ptr::null_mut(), 0, 16);
            let made = BufferNumber::of_opt(LiveBuffer::from_raw(made));
            retired::set_last_buffer(text_bytes, made);
            made
        });
        let Some(mut b) = made.get_mut() else {
            return 0;
        };
        b.write(
            buf::HAS_QF_ENTRY,
            if (*list).contents.kind == 0 { 1 } else { 2 },
        );
        b.read(buf::NUMBER)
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
/// The file of a `%P` line, for an entry without a name of its own. The list can lose it while
/// autocommands run.
fn pushed_file(list: &List, f: &Fields) -> Option<CString> {
    let own = f.has_filename() || !list.directories.is_empty() || !f.valid;
    if own {
        None
    } else {
        list.files.last().cloned()
    }
}
fn filename(pushed: &Option<CString>, f: &mut Fields) -> *mut u8 {
    match pushed {
        Some(file) => file.as_ptr().cast_mut().cast(),
        None if f.has_filename() => f.filename_ptr(),
        None => ptr::null_mut(),
    }
}
fn multiline(code: i32, list: *mut List, f: &mut Fields) -> ParsedLine {
    // SAFETY: `list` is a live `List` on the editor main thread.
    unsafe {
        if !(*list).contents.ignore {
            let e = (*list).contents.last;
            if e.is_null() {
                return ParsedLine::Failed;
            }
            if f.has_message() {
                let n = crate::text::length((*e).text);
                let m = crate::text::length(f.message_ptr());
                (*e).text = crate::allocation::xrealloc((*e).text.cast(), n + m + 2).cast();
                *(*e).text.add(n) = b'\n';
                ptr::copy_nonoverlapping(f.message_ptr(), (*e).text.add(n + 1), m + 1);
            }
            merge_multiline_metadata(&mut *e, f, |ch| {
                crate::unicode::reovim_isprint(
                    ch,
                    crate::upcalls_l4_eval::reovim_upcall_l4e_t_chartab(),
                )
            });
            if (*e).buffer == 0 {
                let e = EntryKey::new(&mut *list, e);
                let file = pushed_file(&*list, f);
                let number = fnum(list, (*list).current_directory_ptr(), filename(&file, f));
                let e = e.get();
                if !e.is_null() {
                    (*e).buffer = number;
                }
            }
        }
        if code == b'Z' as i32 {
            (*list).contents.multiline = false;
            (*list).contents.ignore = false;
        }
        crate::upcalls_l5_input::reovim_upcall_l5i_os_line_breakcheck();
        ParsedLine::Ignored
    }
}
fn line(
    list: *mut List,
    mut text: *mut u8,
    mut len: usize,
    formats: &mut [Format],
    f: &mut Fields,
) -> ParsedLine {
    // SAFETY: `list` is a live `List` and `text` is a mutable NUL-terminated buffer of `len` bytes.
    unsafe {
        let mut tail = ptr::null_mut();
        let mut code = 0;
        loop {
            let start_idx = retired::take_fmt_start_idx().unwrap_or(0);
            f.valid = true;
            let mut matched_idx = None;
            for (idx, fmt) in formats.iter_mut().enumerate().skip(start_idx) {
                code = fmt.prefix as u8 as i32;
                if parser::parse_fields(
                    text,
                    len,
                    fmt,
                    f,
                    (*list).contents.multiline,
                    (*list).contents.scan,
                    &mut tail,
                ) {
                    matched_idx = Some(idx);
                    break;
                }
            }
            (*list).contents.scan = false;
            let prefix = FormatPrefix::from_byte(code as u8);
            if matched_idx.is_none()
                || matches!(
                    prefix,
                    FormatPrefix::DirectoryEnter | FormatPrefix::DirectoryLeave
                )
            {
                if matched_idx.is_some() && !directory_prefix(code, f, &mut *list) {
                    crate::message::emsg_cstr(c"E379: Missing or empty directory name");
                    return ParsedLine::Failed;
                }
                let text_slice = if len == 0 || text.is_null() {
                    &[]
                } else {
                    core::slice::from_raw_parts(text, len)
                };
                f.set_nomatch(text_slice);
                if matched_idx.is_none() {
                    (*list).contents.multiline = false;
                    (*list).contents.ignore = false;
                }
            } else if let Some(idx) = matched_idx {
                if formats[idx].continue_here != 0 {
                    retired::set_fmt_start_idx(Some(idx));
                }
                match prefix {
                    FormatPrefix::MultilineStart => {
                        (*list).contents.multiline = true;
                        (*list).contents.ignore = false;
                    }
                    FormatPrefix::MultilineCont | FormatPrefix::MultilineEnd => {
                        return multiline(code, list, f);
                    }
                    FormatPrefix::FileOpen | FormatPrefix::FilePush | FormatPrefix::FilePop
                        if file_prefix(code, f, &mut *list, !tail.is_null() && *tail != 0)
                            == FilePrefix::RescanTail =>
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
                    if (*list).contents.multiline {
                        (*list).contents.ignore = true;
                    }
                    return ParsedLine::Ignored;
                }
            }
            return ParsedLine::Entry;
        }
    }
}
#[allow(clippy::too_many_arguments)]
pub(super) fn reovim_qf_add_entry(
    list: *mut List,
    dir: *mut u8,
    name: *mut u8,
    module: *mut u8,
    number: i32,
    message: *mut u8,
    lnum: i32,
    end: i32,
    col: i32,
    end_col: i32,
    visual: i8,
    pattern: *mut u8,
    nr: i32,
    mut kind: i8,
    user: *mut Value,
    valid: i8,
) -> i32 {
    // SAFETY: Caller passes a live quickfix `List` and valid optional C string / `Value` pointers.
    unsafe {
        let e = crate::allocation::xmalloc(core::mem::size_of::<Entry>()).cast::<Entry>();
        let b;
        if number != 0 {
            b = window::reovim_buflist_findnr(number);
            (*e).buffer = number;
            if !b.is_null() {
                *b.add(BUFFER_ENTRY).cast::<i32>() |=
                    if (*list).contents.kind == 0 { 1 } else { 2 };
            }
        } else {
            (*e).buffer = fnum(list, dir, name);
            b = window::reovim_buflist_findnr((*e).buffer);
        }
        let full = if !name.is_null() {
            crate::paths::native::fix_name(name)
        } else {
            ptr::null_mut()
        };
        (*e).filename = ptr::null_mut();
        if !b.is_null() {
            let bname = *b
                .add(crate::value::window::BUFFER_FULL_NAME)
                .cast::<*mut u8>();
            if !bname.is_null()
                && !full.is_null()
                && crate::paths::native::fnamecmp(full, bname) != 0
            {
                let p = super::try_shorten_fname(full);
                if !p.is_null() {
                    (*e).filename = duplicate(p);
                }
            }
        }
        crate::allocation::xfree(full.cast());
        (*e).text = duplicate(message);
        (*e).line = lnum;
        (*e).end_line = end;
        (*e).column = col;
        (*e).end_column = end_col;
        (*e).visual = visual;
        if user.is_null() || (*user).kind == 0 {
            (*e).user.kind = 0;
        } else {
            value::reovim_tv_copy(user, &raw mut (*e).user);
            (*list).contents.has_user = true;
        }
        (*e).pattern = if pattern.is_null() || *pattern == 0 {
            ptr::null_mut()
        } else {
            duplicate(pattern)
        };
        (*e).module = if module.is_null() || *module == 0 {
            ptr::null_mut()
        } else {
            duplicate(module)
        };
        (*e).number = nr;
        if kind != 1
            && !crate::unicode::reovim_isprint(
                kind as i32,
                crate::upcalls_l4_eval::reovim_upcall_l4e_t_chartab(),
            )
        {
            kind = 0;
        }
        (*e).kind = kind;
        (*e).valid = valid;
        let last = &raw mut (*list).contents.last;
        if (*list).contents.count <= 0 {
            (*list).contents.first = e;
            (*list).contents.current = e;
            (*list).contents.index = 0;
            (*e).previous = ptr::null_mut();
        } else {
            assert!(!(*last).is_null());
            (*e).previous = *last;
            (**last).next = e;
        }
        (*e).next = ptr::null_mut();
        (*e).cleared = 0;
        *last = e;
        (*list).contents.count = (*list).contents.count.wrapping_add(1);
        if (*list).contents.index == 0 && (*e).valid != 0 {
            (*list).contents.index = (*list).contents.count;
            (*list).contents.current = e;
        }
        1
    }
}
pub(super) fn reovim_qf_process_line(
    list: ListHandle,
    formats: &mut [Format],
    s: &mut State,
    f: &mut Fields,
) -> NextLine {
    match s.next_line() {
        LineStatus::Line => {}
        LineStatus::Eof => return NextLine::Eof,
        LineStatus::Error => return NextLine::Failed,
    }
    match line(list.as_ptr(), s.line_ptr(), s.line_len(), formats, f) {
        ParsedLine::Entry => {}
        ParsedLine::Ignored => return NextLine::Ignored,
        ParsedLine::Failed => return NextLine::Failed,
    }
    let (dir, file) = list.with(|list| (list.current_directory_ptr(), pushed_file(list, f)));
    let fname = filename(&file, f);
    let added = reovim_qf_add_entry(
        list.as_ptr(),
        dir,
        fname,
        f.module_ptr(),
        f.buffer,
        f.message_ptr(),
        f.line,
        f.end_line,
        f.column,
        f.end_column,
        f.visual as i8,
        f.pattern_ptr(),
        f.number,
        f.kind,
        f.user,
        f.valid as i8,
    );
    if added == 1 {
        NextLine::Added
    } else {
        NextLine::Failed
    }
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
            next: ptr::null_mut(),
            previous: ptr::null_mut(),
            line: 0,
            end_line: 9,
            buffer: 0,
            column: 0,
            end_column: 0,
            number: -1,
            module: ptr::null_mut(),
            filename: ptr::null_mut(),
            pattern: ptr::null_mut(),
            text: ptr::null_mut(),
            visual: 0,
            cleared: 0,
            kind: 0,
            user: Value::new(TypedPayload::Unknown),
            valid: 1,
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
            user: ptr::null_mut(),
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
