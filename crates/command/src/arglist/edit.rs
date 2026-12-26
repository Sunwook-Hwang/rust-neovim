//! Parse :args input in place, expand filenames, and apply list edits.
use super::{current_args, index::check_indices, may_change, retired};
use crate::fileio::patterns::file_pattern;
use crate::options::reovim_magic_isset;
use crate::regex::CompiledRegex;
use crate::value::expression::text::rem_backslash_slice;
use crate::value::window::host;
use core::ffi::CStr;
use reovim_base::found_names::FoundNames;
use reovim_state::typed_refs::{buf, win};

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
        let advance = arglist_one_in_place(&mut buf[offset..], rem_backslash_slice);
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

/// `:argdelete {pattern}`: deletes the arguments that match one of `patterns`.
fn delete_matching(patterns: &FoundNames) {
    let ignore_case = reovim_base::option_values::FILEIGNORECASE.get();
    for name in patterns.names() {
        if reovim_base::editor_globals::got_int() {
            break;
        }
        let Some(mut regex) = file_pattern(name, None)
            .and_then(|pattern| CompiledRegex::compile(&pattern, i32::from(reovim_magic_isset())))
        else {
            break;
        };
        regex.set_ignorecase(ignore_case);
        let Some(args) = current_args() else {
            return;
        };
        let mut found = false;
        let mut index = 0;
        while let Some(matches) = args.at(index, |argument| regex.is_match(argument.shown_name())) {
            if !matches {
                index += 1;
                continue;
            }
            found = true;
            args.remove(index as usize..index as usize + 1);
            if let Some(mut window) = host::curwin_live_mut() {
                let current = window.read(win::ARG_INDEX);
                if current > index {
                    window.write(win::ARG_INDEX, current - 1);
                }
            }
        }
        if !found {
            retired::no_match(Some(name.to_bytes()));
        }
    }
}

/// Changes the list of the current window by the arguments in `text`. `false` when it did not.
pub(super) fn reovim_arglist_edit(
    text: &CStr,
    action: ArglistAction,
    after: i32,
    will_edit: bool,
) -> bool {
    if !may_change() {
        return false;
    }
    let names = if action == ArglistAction::Add && text.is_empty() {
        let Some(name) = host::curbuf_live()
            .filter(|buffer| !buffer.read(buf::FULL_NAME).is_null())
            .and_then(|buffer| buffer.read_cstr(buf::FNAME))
        else {
            return false;
        };
        parse_arglist_tokens(name, false)
    } else {
        parse_arglist_tokens(text, true)
    };
    if action == ArglistAction::Delete {
        delete_matching(&names);
    } else {
        let patterns: Vec<&CStr> = names.names().collect();
        let Some(files) =
            crate::paths::native::expand_wildcards(&patterns, 1 | FILE | NOTFOUND | 8)
                .filter(|files| !files.is_empty())
        else {
            retired::no_match(None);
            return false;
        };
        if action == ArglistAction::Add {
            super::add_files(&files, after, will_edit);
        } else if let Some(args) = current_args() {
            retired::set(&args, &files, will_edit, &[]);
        }
    }
    check_indices();
    true
}

/// Makes `text` the arguments of the current window.
pub(crate) fn replace(text: &CStr) {
    reovim_arglist_edit(text, ArglistAction::Set, 0, true);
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
