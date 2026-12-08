//! Parse :args input in place, expand filenames, and apply list edits.
use super::index::{delete_range, reovim_arglist_check_indices};
use super::{Host, current_list, entry};
use crate::allocation::reovim_xfree;
use crate::garray::string_len;
use crate::options::reovim_magic_isset;
use crate::regex::{Match, reovim_vim_regcomp, reovim_vim_regexec_string};
use crate::value::expression::text::reovim_rem_backslash;
use core::ptr;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum ArglistAction {
    Set,
    Add,
    Delete,
}

/// Split a single arglist token in place within `buf` (up to the first NUL byte),
/// respecting backslash escapes (`is_rem_backslash`) and backtick-quoted spans.
/// NUL-terminates the token in place and returns the byte offset of the next token
/// (after skipping ASCII space/tab whitespace).
pub(crate) fn arglist_one_in_place(
    buf: &mut [u8],
    mut is_rem_backslash: impl FnMut(&[u8]) -> bool,
) -> usize {
    let mut src = 0usize;
    let mut dst = 0usize;
    let mut backtick = false;
    while src < buf.len() && buf[src] != 0 {
        if is_rem_backslash(&buf[src..]) {
            buf[dst] = buf[src];
            dst += 1;
            src += 1;
        } else {
            if !backtick && matches!(buf[src], 9..=13 | b' ') {
                break;
            }
            if buf[src] == b'`' {
                backtick = !backtick;
            }
        }
        if src < buf.len() && buf[src] != 0 {
            buf[dst] = buf[src];
            dst += 1;
            src += 1;
        }
    }
    let mut next = src;
    while next < buf.len() && matches!(buf[next], b' ' | b'\t') {
        next += 1;
    }
    if dst < buf.len() {
        buf[dst] = 0;
    }
    next
}

unsafe fn parse_arglist_tokens(text: *mut u8, escaped: bool) -> Vec<*mut u8> {
    // SAFETY: `text` is a valid mutable NUL-terminated C string for the duration of parsing.
    unsafe {
        let total_len = string_len(text);
        if total_len == 0 {
            return Vec::new();
        }
        if !escaped {
            return vec![text];
        }
        let mut tokens = Vec::new();
        let buf = core::slice::from_raw_parts_mut(text, total_len + 1);
        let mut offset = 0usize;
        while offset < total_len && buf[offset] != 0 {
            tokens.push(text.add(offset));
            let advance =
                arglist_one_in_place(&mut buf[offset..], |s| reovim_rem_backslash(s.as_ptr()));
            if advance == 0 {
                break;
            }
            offset += advance;
        }
        tokens
    }
}

const FILE: i32 = 2;
const NOTFOUND: i32 = 4;

pub(super) unsafe fn reovim_arglist_expand(
    text: *mut u8,
    count: *mut i32,
    files: *mut *mut *mut u8,
    wildignore: bool,
    _h: &Host,
) -> i32 {
    // SAFETY: `text` is mutable NUL-terminated; `count`/`files` are valid out-pointers.
    unsafe {
        let mut names = parse_arglist_tokens(text, true);
        let names_ptr = if names.is_empty() {
            ptr::null_mut()
        } else {
            names.as_mut_ptr()
        };
        let flags = FILE | NOTFOUND | 0x400;
        if wildignore {
            crate::paths::native::expand_wildcards(
                names.len() as i32,
                names_ptr,
                count,
                files,
                flags,
            )
        } else {
            crate::paths::native::gen_expand_wildcards(
                names.len() as i32,
                names_ptr,
                count,
                files,
                flags,
            )
        }
    }
}

unsafe fn delete_arglist_patterns(names: &[*mut u8], h: &Host) {
    // SAFETY: `names` holds valid NUL-terminated patterns and `h` holds live arglist/window state.
    unsafe {
        let mut m = Match {
            prog: ptr::null_mut(),
            start: [ptr::null_mut(); 10],
            end: [ptr::null_mut(); 10],
            col: 0,
            ic: *crate::value::window::host::file_ignore_case() != 0,
        };
        for &name in names {
            if h.interrupted.read_volatile() {
                break;
            }
            let pat = crate::fileio::patterns::translate(name, ptr::null(), ptr::null_mut(), 0);
            if pat.is_null() {
                break;
            }
            m.prog = reovim_vim_regcomp(pat, i32::from(reovim_magic_isset()));
            if m.prog.is_null() {
                reovim_xfree(pat.cast());
                break;
            }
            let mut found = false;
            let mut j = 0;
            while j < (*current_list(h)).entries.len {
                let item = super::retired::alist_name(entry(current_list(h), j));
                if reovim_vim_regexec_string(&mut m, item, 0, false) {
                    found = true;
                    delete_range(j, j + 1, h);
                    let index = reovim_state::typed_refs::WindowRef::from_raw_unchecked(
                        *crate::value::window::host::current_win(),
                    )
                    .field(reovim_state::typed_refs::win::ARG_INDEX);
                    if *index > j {
                        *index -= 1;
                    }
                } else {
                    j += 1;
                }
            }
            crate::options::host::completion_free_regex(m.prog);
            reovim_xfree(pat.cast());
            if !found {
                (h.no_match)(name);
            }
        }
    }
}

pub(super) unsafe fn reovim_arglist_edit(
    mut text: *mut u8,
    action: ArglistAction,
    after: i32,
    will_edit: bool,
    h: &Host,
) -> i32 {
    // SAFETY: `text` is mutable NUL-terminated and `h` holds live arglist/buffer/window state.
    unsafe {
        if super::reovim_arglist_check_locked(h) == 0 {
            return 0;
        }
        let mut escaped = true;
        if action == ArglistAction::Add && *text == 0 {
            let curbuf = reovim_state::typed_refs::BufferRef::from_raw_unchecked(
                *crate::value::window::host::current_buf(),
            );
            if curbuf
                .read(reovim_state::typed_refs::buf::FULL_NAME)
                .is_null()
            {
                return 0;
            }
            text = curbuf.read(reovim_state::typed_refs::buf::FNAME);
            escaped = false;
        }
        let mut names = parse_arglist_tokens(text, escaped);
        if action == ArglistAction::Delete {
            delete_arglist_patterns(&names, h);
        } else {
            let names_ptr = if names.is_empty() {
                ptr::null_mut()
            } else {
                names.as_mut_ptr()
            };
            let mut count = 0;
            let mut files = ptr::null_mut();
            let ok = crate::paths::native::expand_wildcards(
                names.len() as i32,
                names_ptr,
                &mut count,
                &mut files,
                1 | FILE | NOTFOUND | 8,
            );
            if ok == 0 || count == 0 {
                (h.no_match)(ptr::null());
                return 0;
            }
            if action == ArglistAction::Add {
                super::reovim_arglist_add_list(count, files, after, will_edit, h);
                reovim_xfree(files.cast());
            } else {
                debug_assert_eq!(action, ArglistAction::Set);
                super::retired::alist_set(
                    current_list(h),
                    count,
                    files,
                    i32::from(will_edit),
                    ptr::null(),
                    0,
                );
            }
        }
        reovim_arglist_check_indices(h);
        1
    }
}

pub(super) unsafe fn reovim_arglist_replace(text: *mut u8, h: &Host) {
    // SAFETY: Caller upholds `text` and `h` contracts for `reovim_arglist_edit`.
    unsafe {
        reovim_arglist_edit(text, ArglistAction::Set, 0, true, h);
    }
}

#[cfg(test)]
mod tests {
    use super::arglist_one_in_place;

    fn split_all(input: &[u8]) -> Vec<Vec<u8>> {
        let mut buf = input.to_vec();
        buf.push(0);
        let total = input.len();
        let mut out = Vec::new();
        let mut off = 0;
        while off < total && buf[off] != 0 {
            let advance = arglist_one_in_place(&mut buf[off..], |s| {
                s.len() >= 2 && s[0] == b'\\' && s[1] != 0
            });
            let nul = buf[off..].iter().position(|&b| b == 0).unwrap();
            out.push(buf[off..off + nul].to_vec());
            if advance == 0 {
                break;
            }
            off += advance;
        }
        out
    }

    #[test]
    fn arglist_one_splits_spaces_escapes_and_backticks() {
        assert_eq!(
            split_all(b"foo.c  bar.c\tbaz.c"),
            vec![b"foo.c".to_vec(), b"bar.c".to_vec(), b"baz.c".to_vec()]
        );
        assert_eq!(
            split_all(b"my\\ file.txt next.txt"),
            vec![b"my\\ file.txt".to_vec(), b"next.txt".to_vec()]
        );
        assert_eq!(
            split_all(b"`echo a b` tail.txt"),
            vec![b"`echo a b`".to_vec(), b"tail.txt".to_vec()]
        );
        assert_eq!(split_all(b""), Vec::<Vec<u8>>::new());
    }
}
