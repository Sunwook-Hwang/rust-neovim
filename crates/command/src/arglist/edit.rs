//! Parse :args input in place, expand filenames, and apply list edits.
use super::index::{delete_range, reovim_arglist_check_indices};
use super::{Host, current_list};
use crate::allocation::reovim_xfree;
use crate::options::reovim_magic_isset;
use crate::regex::{Match, reovim_vim_regcomp, reovim_vim_regexec_string};
use crate::value::expression::text::reovim_rem_backslash;
use core::{ffi::CStr, ptr};
use reovim_base::found_names::FoundNames;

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

/// The arguments in `text`; all of it is one argument when it is not `escaped`.
fn parse_arglist_tokens(text: &CStr, escaped: bool) -> FoundNames {
    let mut tokens = FoundNames::default();
    if text.is_empty() {
        return tokens;
    }
    if !escaped {
        tokens.push(text.to_bytes());
        return tokens;
    }
    let mut buf = text.to_bytes_with_nul().to_vec();
    let mut offset = 0usize;
    while offset < text.count_bytes() && buf[offset] != 0 {
        // SAFETY: what the call gets is the rest of `buf`, which ends with a NUL.
        let advance = arglist_one_in_place(&mut buf[offset..], |s| unsafe {
            reovim_rem_backslash(s.as_ptr())
        });
        let token = buf[offset..].split(|&b| b == 0).next().unwrap_or_default();
        tokens.push(token);
        if advance == 0 {
            break;
        }
        offset += advance;
    }
    tokens
}

const FILE: i32 = 2;
const NOTFOUND: i32 = 4;

pub(super) fn reovim_arglist_expand(text: &CStr, wildignore: bool) -> Option<FoundNames> {
    let arguments = parse_arglist_tokens(text, true);
    let patterns: Vec<&CStr> = arguments.names().collect();
    let flags = FILE | NOTFOUND | 0x400;
    if wildignore {
        crate::paths::native::expand_wildcards(&patterns, flags)
    } else {
        crate::paths::native::gen_expand_wildcards(&patterns, flags)
    }
}

fn delete_arglist_patterns(names: &FoundNames, h: &Host) {
    // SAFETY: the patterns end with a NUL and `h` holds live arglist/window state.
    unsafe {
        let mut m = Match {
            prog: ptr::null_mut(),
            start: [ptr::null_mut(); 10],
            end: [ptr::null_mut(); 10],
            col: 0,
            ic: reovim_base::option_values::FILEIGNORECASE.get(),
        };
        for name in names.names() {
            if reovim_base::editor_globals::got_int() {
                break;
            }
            let pat = crate::fileio::patterns::translate(
                name.as_ptr().cast(),
                ptr::null(),
                ptr::null_mut(),
                0,
            );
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
                let item = super::entry_name(&(*current_list(h)).entries()[j as usize]);
                if reovim_vim_regexec_string(&mut m, item, 0, false) {
                    found = true;
                    delete_range(j, j + 1, h);
                    if let Some(mut win) = crate::value::window::host::curwin_live_mut() {
                        let index = win.read(reovim_state::typed_refs::win::ARG_INDEX);
                        if index > j {
                            win.write(reovim_state::typed_refs::win::ARG_INDEX, index - 1);
                        }
                    }
                } else {
                    j += 1;
                }
            }
            crate::options::host::completion_free_regex(m.prog);
            reovim_xfree(pat.cast());
            if !found {
                (h.no_match)(Some(name.to_bytes()));
            }
        }
    }
}

pub(super) fn reovim_arglist_edit(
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
            let Some(curbuf) = crate::value::window::host::curbuf_live() else {
                return 0;
            };
            if curbuf
                .read(reovim_state::typed_refs::buf::FULL_NAME)
                .is_null()
            {
                return 0;
            }
            text = curbuf.read(reovim_state::typed_refs::buf::FNAME);
            escaped = false;
        }
        let names = parse_arglist_tokens(CStr::from_ptr(text.cast()), escaped);
        if action == ArglistAction::Delete {
            delete_arglist_patterns(&names, h);
        } else {
            let patterns: Vec<&CStr> = names.names().collect();
            let Some(files) =
                crate::paths::native::expand_wildcards(&patterns, 1 | FILE | NOTFOUND | 8)
                    .filter(|files| !files.is_empty())
            else {
                (h.no_match)(None);
                return 0;
            };
            if action == ArglistAction::Add {
                super::reovim_arglist_add_list(&files, after, will_edit, h);
            } else {
                debug_assert_eq!(action, ArglistAction::Set);
                super::retired::alist_set(
                    current_list(h),
                    &files,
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

pub(super) fn reovim_arglist_replace(text: *mut u8, h: &Host) {
    reovim_arglist_edit(text, ArglistAction::Set, 0, true, h);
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
