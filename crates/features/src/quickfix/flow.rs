//! Line parsing, directory/file stacks and entry creation share one Quickfix owner.
use super::{
    Directory, Entry, List,
    input::State,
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
<<<<<<< HEAD
const PATH_FLAGS: u32 = 1;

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
=======
const PATH_FLAGS: u32 = crate::paths::HOST_PATH_FLAGS;
unsafe fn duplicate(p: *const u8) -> *mut u8 {
    unsafe {
        let n = crate::text::length(p) + 1;
        let out = crate::allocation::xmalloc(n).cast();
        ptr::copy_nonoverlapping(p, out, n);
        out
>>>>>>> e54c9f7a (fix(options,paths): structural fix for P0 Bugs #56 and #57)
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
unsafe fn push(name: *mut u8, slot: *mut *mut Directory, file: bool) -> *mut u8 {
    unsafe {
        let mut node =
            crate::allocation::xmalloc(core::mem::size_of::<Directory>()).cast::<Directory>();
        (*node).next = *slot;
        *slot = node;
        if crate::paths::reovim_path_abs_name(name, PATH_FLAGS) || (**slot).next.is_null() || file {
            (**slot).name = duplicate(name);
        } else {
            node = (**slot).next;
            (**slot).name = ptr::null_mut();
            while !node.is_null() {
                let path = crate::paths::native::concat_fnames((*node).name, name);
                if crate::filesystem::reovim_os_isdir(path) {
                    crate::allocation::xfree((**slot).name.cast());
                    (**slot).name = path;
                    break;
                }
                crate::allocation::xfree(path.cast());
                node = (*node).next;
            }
            while (**slot).next != node {
                let old = (**slot).next;
                (**slot).next = (*old).next;
                crate::allocation::xfree((*old).name.cast());
                crate::allocation::xfree(old.cast());
            }
            if node.is_null() {
                crate::allocation::xfree((**slot).name.cast());
                (**slot).name = duplicate(name);
            }
        }
        if !(**slot).name.is_null() {
            return (**slot).name;
        }
        let old = *slot;
        *slot = (*old).next;
        crate::allocation::xfree(old.cast());
        ptr::null_mut()
    }
}
unsafe fn pop(slot: *mut *mut Directory) -> *mut u8 {
    unsafe {
        if !(*slot).is_null() {
            let old = *slot;
            *slot = (*old).next;
            crate::allocation::xfree((*old).name.cast());
            crate::allocation::xfree(old.cast());
        }
        if (*slot).is_null() {
            ptr::null_mut()
        } else {
            (**slot).name
        }
    }
}
unsafe fn guess(list: *mut List, name: *mut u8) -> *mut u8 {
    unsafe {
        if (*list).directories.is_null() {
            return ptr::null_mut();
        }
        let mut node = (*(*list).directories).next;
        let mut full: *mut u8 = ptr::null_mut();
        while !node.is_null() {
            crate::allocation::xfree(full.cast());
            full = crate::paths::native::concat_fnames((*node).name, name);
            if crate::filesystem::reovim_os_path_exists(full) {
                break;
            }
            node = (*node).next;
        }
        crate::allocation::xfree(full.cast());
        while (*(*list).directories).next != node {
            let old = (*(*list).directories).next;
            (*(*list).directories).next = (*old).next;
            crate::allocation::xfree((*old).name.cast());
            crate::allocation::xfree(old.cast());
        }
        if node.is_null() {
            ptr::null_mut()
        } else {
            (*node).name
        }
    }
}
unsafe fn fnum(list: *mut List, mut directory: *mut u8, name: *mut u8) -> i32 {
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
                directory = guess(list, name);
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
        let cache_ref = retired::qf_last_bufref.get().cast::<buffer::Reference>();
        let b;
        if !(*retired::qf_last_bufname.get()).is_null()
            && CStr::from_ptr(text.cast()).to_bytes()
                == CStr::from_ptr((*retired::qf_last_bufname.get()).cast()).to_bytes()
            && window::reovim_bufref_valid(cache_ref.cast())
        {
            b = (*cache_ref).buffer;
            crate::allocation::xfree(allocated.cast());
        } else {
            crate::allocation::xfree((*retired::qf_last_bufname.get()).cast());
            b = window::reovim_buflist_new(text, ptr::null_mut(), 0, 16);
            *retired::qf_last_bufname.get() = if text == allocated {
                text
            } else {
                duplicate(text)
            };
            buffer::reovim_buffer_reference(cache_ref.cast(), b);
        }
        if b.is_null() {
            return 0;
        }
        *b.add(BUFFER_ENTRY).cast::<i32>() = if (*list).kind == 0 { 1 } else { 2 };
        *b.add(crate::value::window::BUF_NUMBER).cast::<i32>()
    }
}
unsafe fn directory_prefix(code: i32, f: *mut Fields, list: *mut List) -> i32 {
    unsafe {
        if code == b'D' as i32 {
            if *(*f).filename == 0 {
                crate::message::emsg(c"E379: Missing or empty directory name".as_ptr().cast());
                return 0;
            }
            (*list).directory = push((*f).filename, &raw mut (*list).directories, false);
            if (*list).directory.is_null() {
                return 0;
            }
        } else if code == b'X' as i32 {
            (*list).directory = pop(&raw mut (*list).directories);
        }
        1
    }
}
unsafe fn file_prefix(code: i32, f: *mut Fields, list: *mut List, tail: *const u8) -> i32 {
    unsafe {
        (*f).valid = false;
        if *(*f).filename == 0 || crate::filesystem::reovim_os_path_exists((*f).filename) {
            if *(*f).filename != 0 && code == b'P' as i32 {
                (*list).filename = push((*f).filename, &raw mut (*list).files, true);
            } else if code == b'Q' as i32 {
                (*list).filename = pop(&raw mut (*list).files);
            }
            *(*f).filename = 0;
            if !tail.is_null() && *tail != 0 {
                (*list).scan = true;
                return 5;
            }
        }
        1
    }
}
unsafe fn filename(list: *mut List, f: *const Fields) -> *mut u8 {
    unsafe {
        if *(*f).filename != 0 || !(*list).directory.is_null() {
            (*f).filename
        } else if !(*list).filename.is_null() && (*f).valid {
            (*list).filename
        } else {
            ptr::null_mut()
        }
    }
}
unsafe fn multiline(code: i32, list: *mut List, f: *mut Fields) -> i32 {
    unsafe {
        if !(*list).ignore {
            let e = (*list).last;
            if e.is_null() {
                return 0;
            }
            if *(*f).message != 0 {
                let n = crate::text::length((*e).text);
                let m = crate::text::length((*f).message);
                (*e).text = crate::allocation::xrealloc((*e).text.cast(), n + m + 2).cast();
                *(*e).text.add(n) = b'\n';
                ptr::copy_nonoverlapping((*f).message, (*e).text.add(n + 1), m + 1);
            }
            merge_multiline_metadata(&mut *e, &*f, |ch| {
                crate::unicode::reovim_isprint(
                    ch,
                    crate::upcalls_l4_eval::reovim_upcall_l4e_t_chartab(),
                )
            });
            if (*e).buffer == 0 {
                (*e).buffer = fnum(list, (*list).directory, filename(list, f));
            }
        }
        if code == b'Z' as i32 {
            (*list).multiline = false;
            (*list).ignore = false;
        }
        crate::upcalls_l5_input::reovim_upcall_l5i_os_line_breakcheck();
        4
    }
}
unsafe fn line(
    list: *mut List,
    mut text: *mut u8,
    mut len: usize,
    first: *mut Format,
    f: *mut Fields,
) -> i32 {
    unsafe {
        let mut tail = ptr::null_mut();
        let mut code = 0;
        loop {
            let start = retired::fmt_start.get();
            let mut format = if (*start).is_null() {
                first
            } else {
                let p = *start;
                *start = ptr::null_mut();
                p
            };
            (*f).valid = true;
            while !format.is_null() {
                code = (*format).prefix as u8 as i32;
                let result = parser::reovim_qf_parse_fields(
                    text,
                    len,
                    format,
                    f,
                    (*list).multiline as i32,
                    (*list).scan as i32,
                    &mut tail,
                );
                if result == 3 {
                    return result;
                }
                if result == 1 {
                    break;
                }
                format = (*format).next;
            }
            (*list).scan = false;
            let prefix = FormatPrefix::from_byte(code as u8);
            if format.is_null()
                || matches!(
                    prefix,
                    FormatPrefix::DirectoryEnter | FormatPrefix::DirectoryLeave
                )
            {
                if !format.is_null() {
                    let result = directory_prefix(code, f, list);
                    if result != 1 {
                        return result;
                    }
                }
                let result = parser::reovim_qf_nomatch(text, len, f);
                if result != 1 {
                    return result;
                }
                if format.is_null() {
                    (*list).multiline = false;
                    (*list).ignore = false;
                }
            } else {
                if (*format).continue_here != 0 {
                    *start = format;
                }
                match prefix {
                    FormatPrefix::MultilineStart => {
                        (*list).multiline = true;
                        (*list).ignore = false;
                    }
                    FormatPrefix::MultilineCont | FormatPrefix::MultilineEnd => {
                        let result = multiline(code, list, f);
                        if result != 1 {
                            return result;
                        }
                    }
                    FormatPrefix::FileOpen | FormatPrefix::FilePush | FormatPrefix::FilePop
                        if file_prefix(code, f, list, tail) == 5 =>
                    {
                        let p = crate::text::reovim_text_skipwhite(tail);
                        let n = crate::text::length(p);
                        if n >= len {
                            return 4;
                        }
                        text = p;
                        len = n;
                        continue;
                    }
                    _ => {}
                }
                if (*format).flags == b'-' as i8 {
                    if (*list).multiline {
                        (*list).ignore = true;
                    }
                    return 4;
                }
            }
            return 1;
        }
    }
}
/// # Safety
/// Arguments retain the corresponding Native Quickfix entry-addition contract.
#[allow(clippy::too_many_arguments)]
pub(super) unsafe fn reovim_qf_add_entry(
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
/// # Safety
/// Arguments retain the corresponding Native Quickfix line-processing contract.
pub(super) unsafe fn reovim_qf_process_line(
    list: *mut List,
    first: *mut Format,
    s: *mut State,
    f: *mut Fields,
) -> i32 {
    // SAFETY: Caller passes valid `List`, `Format`, `State`, and `Fields` pointers on the editor thread.
    unsafe {
        let result = (*s).next_line();
        if result != 1 {
            return result;
        }
        let result = line(list, (*s).line, (*s).length, first, f);
        if result != 1 {
            return result;
        }
        reovim_qf_add_entry(
            list,
            (*list).directory,
            filename(list, f),
            (*f).module,
            (*f).buffer,
            (*f).message,
            (*f).line,
            (*f).end_line,
            (*f).column,
            (*f).end_column,
            (*f).visual as i8,
            (*f).pattern,
            (*f).number,
            (*f).kind,
            (*f).user,
            (*f).valid as i8,
        )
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
            filename: ptr::null_mut(),
            module: ptr::null_mut(),
            message: ptr::null_mut(),
            message_capacity: 0,
            pattern: ptr::null_mut(),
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
}
