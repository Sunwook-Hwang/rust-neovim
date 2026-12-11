//! Line parsing, directory/file stacks and entry creation share one Quickfix owner.
use super::{
    Entry, List,
    input::{LineStatus, State},
    parser::{self, Fields, Format},
    retired,
};
use crate::allocation::reovim_xstrdup as duplicate;
use crate::{
    storage::buffer,
    value::{self, Value, window},
};
use core::{ffi::CStr, ptr};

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
/// Pushes `name` (NUL-terminated byte slice) onto a directory/file stack.
///
/// For relative directory pushes (`!is_file && !is_abs`) onto a non-empty stack, searches
/// from top to bottom for an existing directory formed by `concat_and_check_dir(ancestor, name)`,
/// unwinding any non-matching entries above it; if none matches, clears the stack and pushes `name`.
fn push_path_stack_safe(
    stack: &mut Vec<Vec<u8>>,
    name: &[u8],
    is_file: bool,
    is_abs: bool,
    mut concat_if_dir: impl FnMut(&[u8], &[u8]) -> Option<Vec<u8>>,
) {
    let mut owned = Vec::with_capacity(name.len() + 1);
    owned.extend_from_slice(name);
    owned.push(0);
    if is_abs || stack.is_empty() || is_file {
        stack.push(owned);
        return;
    }
    for idx in (0..stack.len()).rev() {
        if let Some(joined) = concat_if_dir(&stack[idx], &owned) {
            stack.truncate(idx + 1);
            stack.push(joined);
            return;
        }
    }
    stack.clear();
    stack.push(owned);
}

/// Unwinds intermediate entries below the top of `stack` until an ancestor satisfies
/// `exists_in_dir(ancestor, name)`. Keeps the current top entry intact and returns the index
/// of the matched ancestor (if any).
fn guess_dir_stack_safe(
    stack: &mut Vec<Vec<u8>>,
    mut exists_in_dir: impl FnMut(&[u8]) -> bool,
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

fn push_path(name: *mut u8, stack: &mut Vec<Vec<u8>>, file: bool) -> *mut u8 {
    // SAFETY: `name` is a valid NUL-terminated C string on the editor main thread.
    unsafe {
        let name_bytes = CStr::from_ptr(name.cast()).to_bytes();
        let is_abs = crate::paths::reovim_path_abs_name(name, PATH_FLAGS);
        push_path_stack_safe(stack, name_bytes, file, is_abs, |ancestor, rel| {
            let path = crate::paths::native::concat_fnames(
                ancestor.as_ptr().cast_mut(),
                rel.as_ptr().cast_mut(),
            );
            let is_dir = crate::filesystem::reovim_os_isdir(path);
            if is_dir {
                let bytes = CStr::from_ptr(path.cast()).to_bytes_with_nul().to_vec();
                crate::allocation::xfree(path.cast());
                Some(bytes)
            } else {
                crate::allocation::xfree(path.cast());
                None
            }
        });
        stack
            .last()
            .map_or(ptr::null_mut(), |v| v.as_ptr().cast_mut())
    }
}

fn guess(list: &mut List, name: *mut u8) -> *mut u8 {
    // SAFETY: `name` and entries in `list.directories` are valid NUL-terminated C strings.
    unsafe {
        let matched = guess_dir_stack_safe(&mut list.directories, |ancestor| {
            let full = crate::paths::native::concat_fnames(ancestor.as_ptr().cast_mut(), name);
            let exists = crate::filesystem::reovim_os_path_exists(full);
            crate::allocation::xfree(full.cast());
            exists
        });
        matched.map_or(ptr::null_mut(), |idx| {
            list.directories[idx].as_ptr().cast_mut()
        })
    }
}

fn fnum(list: *mut List, mut directory: *mut u8, name: *mut u8) -> i32 {
    // SAFETY: `list` is a live `List`; `directory` and `name` are null or NUL-terminated C strings.
    unsafe {
        if name.is_null() || *name == 0 {
            return 0;
        }
        let mut allocated = ptr::null_mut();
        let text = if !directory.is_null() && !crate::paths::reovim_path_abs_name(name, PATH_FLAGS)
        {
            allocated = crate::paths::native::concat_fnames(directory, name);
            if !crate::filesystem::reovim_os_path_exists(allocated) {
                crate::allocation::xfree(allocated.cast());
                directory = guess(&mut *list, name);
                allocated = if !directory.is_null() {
                    crate::paths::native::concat_fnames(directory, name)
                } else {
                    duplicate(name)
                };
            }
            allocated
        } else {
            name
        };
        let text_bytes = CStr::from_ptr(text.cast()).to_bytes();
        let cache_ref = retired::last_bufref_ptr();
        let cache_hit = retired::with_last_bufname_mut(|last| last.as_deref() == Some(text_bytes))
            && window::reovim_bufref_valid(cache_ref.cast());
        let b = if cache_hit {
            (*cache_ref).buffer
        } else {
            let b = window::reovim_buflist_new(text, ptr::null_mut(), 0, 16);
            retired::with_last_bufname_mut(|last| *last = Some(text_bytes.to_vec()));
            buffer::reovim_buffer_reference(cache_ref.cast(), b);
            b
        };
        crate::allocation::xfree(allocated.cast());
        if b.is_null() {
            return 0;
        }
        *b.add(BUFFER_ENTRY).cast::<i32>() = if (*list).kind == 0 { 1 } else { 2 };
        *b.add(crate::value::window::BUF_NUMBER).cast::<i32>()
    }
}
fn directory_prefix(code: i32, f: &mut Fields, list: *mut List) -> bool {
    // SAFETY: `list` is a valid pointer on the editor main thread.
    unsafe {
        if code == b'D' as i32 {
            if !f.has_filename() {
                crate::message::emsg(c"E379: Missing or empty directory name".as_ptr().cast());
                return false;
            }
            if push_path(f.filename_ptr(), &mut (*list).directories, false).is_null() {
                return false;
            }
        } else if code == b'X' as i32 {
            (*list).directories.pop();
        }
        true
    }
}
fn file_prefix(code: i32, f: &mut Fields, list: *mut List, tail: *const u8) -> FilePrefix {
    // SAFETY: `list` and optional `tail` are valid pointers on the editor main thread.
    unsafe {
        f.valid = false;
        if !f.has_filename() || crate::filesystem::reovim_os_path_exists(f.filename_ptr()) {
            if f.has_filename() && code == b'P' as i32 {
                let _ = push_path(f.filename_ptr(), &mut (*list).files, true);
            } else if code == b'Q' as i32 {
                (*list).files.pop();
            }
            f.clear_filename();
            if !tail.is_null() && *tail != 0 {
                (*list).scan = true;
                return FilePrefix::RescanTail;
            }
        }
        FilePrefix::Done
    }
}
fn filename(list: &List, f: &mut Fields) -> *mut u8 {
    let cur_file = list.current_filename_ptr();
    if f.has_filename() || !list.directories.is_empty() {
        f.filename_ptr()
    } else if !cur_file.is_null() && f.valid {
        cur_file
    } else {
        ptr::null_mut()
    }
}
fn multiline(code: i32, list: *mut List, f: &mut Fields) -> ParsedLine {
    // SAFETY: `list` is a live `List` on the editor main thread.
    unsafe {
        if !(*list).ignore {
            let e = (*list).last;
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
                (*e).buffer = fnum(list, (*list).current_directory_ptr(), filename(&*list, f));
            }
        }
        if code == b'Z' as i32 {
            (*list).multiline = false;
            (*list).ignore = false;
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
                    (*list).multiline,
                    (*list).scan,
                    &mut tail,
                ) {
                    matched_idx = Some(idx);
                    break;
                }
            }
            (*list).scan = false;
            let prefix = FormatPrefix::from_byte(code as u8);
            if matched_idx.is_none()
                || matches!(
                    prefix,
                    FormatPrefix::DirectoryEnter | FormatPrefix::DirectoryLeave
                )
            {
                if matched_idx.is_some() && !directory_prefix(code, f, list) {
                    return ParsedLine::Failed;
                }
                let text_slice = if len == 0 || text.is_null() {
                    &[]
                } else {
                    core::slice::from_raw_parts(text, len)
                };
                f.set_nomatch(text_slice);
                if matched_idx.is_none() {
                    (*list).multiline = false;
                    (*list).ignore = false;
                }
            } else if let Some(idx) = matched_idx {
                if formats[idx].continue_here != 0 {
                    retired::set_fmt_start_idx(Some(idx));
                }
                match prefix {
                    FormatPrefix::MultilineStart => {
                        (*list).multiline = true;
                        (*list).ignore = false;
                    }
                    FormatPrefix::MultilineCont | FormatPrefix::MultilineEnd => {
                        return multiline(code, list, f);
                    }
                    FormatPrefix::FileOpen | FormatPrefix::FilePush | FormatPrefix::FilePop
                        if file_prefix(code, f, list, tail) == FilePrefix::RescanTail =>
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
                    if (*list).multiline {
                        (*list).ignore = true;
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
                *b.add(BUFFER_ENTRY).cast::<i32>() |= if (*list).kind == 0 { 1 } else { 2 };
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
            (*list).has_user = true;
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
        let last = &raw mut (*list).last;
        if (*list).count <= 0 {
            (*list).first = e;
            (*list).current = e;
            (*list).index = 0;
            (*e).previous = ptr::null_mut();
        } else {
            assert!(!(*last).is_null());
            (*e).previous = *last;
            (**last).next = e;
        }
        (*e).next = ptr::null_mut();
        (*e).cleared = 0;
        *last = e;
        (*list).count = (*list).count.wrapping_add(1);
        if (*list).index == 0 && (*e).valid != 0 {
            (*list).index = (*list).count;
            (*list).current = e;
        }
        1
    }
}
pub(super) fn reovim_qf_process_line(
    list: &mut List,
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
    let dir = list.current_directory_ptr();
    let fname = filename(list, f);
    let added = reovim_qf_add_entry(
        list,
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
    use crate::value::Payload;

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
            user: Value {
                kind: 0,
                lock: 0,
                data: Payload { number: 0 },
            },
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
        let mut dirs: Vec<Vec<u8>> = Vec::new();
        push_path_stack_safe(&mut dirs, b"/root", false, true, |_, _| None);
        assert_eq!(dirs, vec![b"/root\0".to_vec()]);

        // Relative subdir found under /root
        push_path_stack_safe(&mut dirs, b"sub", false, false, |anc, rel| {
            if anc == b"/root\0" && rel == b"sub\0" {
                Some(b"/root/sub\0".to_vec())
            } else {
                None
            }
        });
        assert_eq!(dirs, vec![b"/root\0".to_vec(), b"/root/sub\0".to_vec()]);

        // Push a third nested dir, then guess finds /root (index 0) and unwinds /root/sub
        push_path_stack_safe(&mut dirs, b"/other", false, true, |_, _| None);
        let found = guess_dir_stack_safe(&mut dirs, |anc| anc == b"/root\0");
        assert_eq!(found, Some(0));
        assert_eq!(dirs, vec![b"/root\0".to_vec(), b"/other\0".to_vec()]);

        // File stack always pushes without directory lookup
        let mut files: Vec<Vec<u8>> = Vec::new();
        push_path_stack_safe(&mut files, b"a.rs", true, false, |_, _| unreachable!());
        push_path_stack_safe(&mut files, b"b.rs", true, false, |_, _| unreachable!());
        assert_eq!(files.pop(), Some(b"b.rs\0".to_vec()));
        assert_eq!(files, vec![b"a.rs\0".to_vec()]);
    }
}
