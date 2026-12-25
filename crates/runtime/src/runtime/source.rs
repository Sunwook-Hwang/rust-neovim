//! Select and source runtime and package files, preserving runtimepath and packpath order.
use super::search::{Visit, reovim_do_in_cached_path, search_path};
use crate::value::abi_types::Exarg;
use core::ffi::{CStr, c_void};
use reovim_base::expand::Expand;

pub(super) type Callback = unsafe extern "C" fn(i32, *mut *mut u8, bool, *mut c_void) -> bool;
pub(super) const ALL: i32 = 1;
pub(super) const START: i32 = 8;
pub(super) const OPT: i32 = 16;
pub(super) const NO_RTP: i32 = 32;
pub(super) const AFTER: i32 = 128;

fn skip_ascii_blank(bytes: &[u8]) -> &[u8] {
    let idx = bytes
        .iter()
        .position(|&b| !matches!(b, b' ' | b'\t'))
        .unwrap_or(bytes.len());
    &bytes[idx..]
}

fn skip_to_white_len(bytes: &[u8]) -> usize {
    bytes
        .iter()
        .position(|&b| matches!(b, b' ' | b'\t'))
        .unwrap_or(bytes.len())
}

fn skip_escaped_offset(bytes: &[u8]) -> usize {
    let mut i = 0;
    let mut literal = 0;
    while i < bytes.len() && !matches!(bytes[i], b' ' | b'\t') {
        if matches!(bytes[i], b'\\' | 22) {
            if i + 1 < bytes.len() {
                i += 1;
            }
            literal = 0;
        } else if literal == 8 {
            while i < bytes.len() && !matches!(bytes[i], b' ' | b'\t' | b'\\' | 0x16) {
                i += 1;
            }
            literal = 0;
            continue;
        } else {
            literal += 1;
        }
        i += 1;
    }
    i
}

fn reovim_get_runtime_cmd_flags(arg: &mut &[u8], len: usize) -> i32 {
    let body_len = arg.len().saturating_sub(1);
    if len == 0 || len > body_len {
        return 0;
    }
    let token = &arg[..len];
    for (name, flags) in [
        (b"START".as_slice(), START | NO_RTP),
        (b"OPT", OPT | NO_RTP),
        (b"PACK", START | OPT | NO_RTP),
        (b"ALL", START | OPT),
    ] {
        if name.starts_with(token) {
            *arg = skip_ascii_blank(&arg[len..]);
            return flags;
        }
    }
    0
}

pub(crate) fn reovim_ex_runtime(e: *mut Exarg) {
    // SAFETY: `e` points to a valid `Exarg` with a NUL-terminated `arg`.
    let (arg_bytes, forceit) = unsafe {
        (
            CStr::from_ptr((*e).arg.cast()).to_bytes_with_nul(),
            (*e).forceit != 0,
        )
    };
    let mut arg = arg_bytes;
    let len = skip_to_white_len(&arg[..arg.len() - 1]);
    let flags = reovim_get_runtime_cmd_flags(&mut arg, len) | i32::from(forceit);
    do_in_runtimepath(
        CStr::from_bytes_until_nul(arg).ok(),
        flags,
        &mut |files, all| {
            source_all(files, all, None);
        },
    );
}

/// Sets what the argument of `:runtime` completes to, and `flags` to the places to look in.
pub(super) fn reovim_set_context_in_runtime_cmd(
    xp: &Expand,
    argument: &CStr,
    flags: &core::sync::atomic::AtomicI32,
    context: i32,
) {
    let text = argument.to_bytes_with_nul();
    let mut rest = text;
    let len = skip_to_white_len(&rest[..rest.len() - 1]);
    let parsed = if len == rest.len() - 1 {
        0
    } else {
        reovim_get_runtime_cmd_flags(&mut rest, len)
    };
    flags.store(parsed, core::sync::atomic::Ordering::Relaxed);
    loop {
        let next = skip_escaped_offset(&rest[..rest.len() - 1]);
        if next == rest.len() - 1 {
            break;
        }
        if flags.load(core::sync::atomic::Ordering::Relaxed) == 0 {
            flags.store(ALL, core::sync::atomic::Ordering::Relaxed);
        }
        rest = skip_ascii_blank(&rest[next..]);
    }
    xp.complete(context, argument, text.len() - rest.len());
}

fn has_ascii_extension(path: &[u8], ext: &[u8], ignore_case: bool) -> bool {
    let Some(dot) = path.iter().rposition(|&b| b == b'.') else {
        return false;
    };
    let tail = &path[dot + 1..];
    if ignore_case {
        tail.eq_ignore_ascii_case(ext)
    } else {
        tail == ext
    }
}

fn source_matching(
    files: &[&CStr],
    all: bool,
    mut sid: Option<&mut i32>,
    ext: Option<&[u8]>,
) -> bool {
    let mut sourced = false;
    for &name in files {
        let bytes = name.to_bytes();
        let ignore_case = super::retired::ignore_case_file();
        let matches = if let Some(ext) = ext {
            has_ascii_extension(bytes, ext, ignore_case)
        } else {
            !has_ascii_extension(bytes, b"vim", ignore_case)
                && !has_ascii_extension(bytes, b"lua", ignore_case)
        };
        if matches {
            super::engine::reovim_do_source_ext(
                Some(name),
                false,
                0,
                sid.as_deref_mut(),
                None,
                false,
                None,
            );
            sourced = true;
            if !all {
                break;
            }
        }
    }
    sourced
}

pub(super) fn source_vim_lua(files: &[&CStr], all: bool, mut sid: Option<&mut i32>) -> bool {
    let vim = source_matching(files, all, sid.as_deref_mut(), Some(b"vim"));
    if vim && !all {
        return true;
    }
    let lua = source_matching(files, all, sid, Some(b"lua"));
    vim || lua
}

pub(super) fn source_all(files: &[&CStr], all: bool, mut sid: Option<&mut i32>) -> bool {
    let known = source_vim_lua(files, all, sid.as_deref_mut());
    if known && !all {
        return true;
    }
    source_matching(files, all, sid, None) || known
}

fn non_empty_cstr(name: Option<&CStr>) -> Option<&CStr> {
    name.filter(|s| !s.is_empty())
}

pub(super) fn reovim_do_in_path_and_pp(
    path: &CStr,
    name: Option<&CStr>,
    flags: i32,
    visit: &mut Visit<'_>,
) -> i32 {
    let mut done = 0;
    if flags & NO_RTP == 0 {
        done = i32::from(search_path(path, c"", non_empty_cstr(name), flags, visit));
    }
    let (start, short_start) = if flags & AFTER != 0 {
        (c"pack/*/start/*/after/", c"start/*/after/")
    } else {
        (c"pack/*/start/*/", c"start/*/")
    };
    for (bit, prefix, short, search_flags) in [
        (START, start, short_start, flags & !AFTER),
        (OPT, c"pack/*/opt/*/", c"opt/*/", flags),
    ] {
        if flags & bit != 0 {
            let packpath = reovim_base::option_values::PACKPATH.read();
            for part in [prefix, short] {
                if done != 0 && flags & ALL == 0 {
                    break;
                }
                done |= i32::from(search_path(&packpath, part, name, search_flags, visit));
            }
        }
    }
    done
}

pub(super) fn do_in_runtimepath(name: Option<&CStr>, mut flags: i32, visit: &mut Visit<'_>) -> i32 {
    let mut done = 0;
    if flags & NO_RTP == 0 {
        done = reovim_do_in_cached_path(non_empty_cstr(name), flags, visit);
        flags = (flags & !START) | NO_RTP;
    }
    if flags & (START | OPT) != 0 && (done == 0 || flags & ALL != 0) {
        let rtp = super::retired::rtp_cstring();
        done |= reovim_do_in_path_and_pp(&rtp, name, flags, visit);
    }
    done
}

fn do_in_runtimepath_raw(name: *mut u8, flags: i32, visit: &mut Visit<'_>) -> i32 {
    // SAFETY: `name` is null or a valid NUL-terminated C string on the main thread.
    let name_opt = unsafe { (!name.is_null()).then(|| CStr::from_ptr(name.cast())) };
    do_in_runtimepath(name_opt, flags, visit)
}

pub(crate) fn reovim_do_in_runtimepath(
    name: *mut u8,
    flags: i32,
    callback: Callback,
    cookie: *mut c_void,
) -> i32 {
    do_in_runtimepath_raw(name, flags, &mut |files, all| {
        let ptrs: Vec<*mut u8> = files.iter().map(|s| s.as_ptr().cast_mut().cast()).collect();
        // SAFETY: `callback` takes `cookie` and an array of NUL-terminated paths it only reads.
        unsafe {
            callback(ptrs.len() as i32, ptrs.as_ptr().cast_mut(), all, cookie);
        }
    })
}

pub(crate) fn reovim_source_runtime(name: *mut u8, flags: i32) -> i32 {
    do_in_runtimepath_raw(name, flags, &mut |files, all| {
        source_all(files, all, None);
    })
}
pub(crate) fn reovim_source_runtime_vim_lua(name: *mut u8, flags: i32) -> i32 {
    do_in_runtimepath_raw(name, flags, &mut |files, all| {
        source_vim_lua(files, all, None);
    })
}
pub(super) fn source_runtime_vim_lua(name: &CStr, flags: i32) -> i32 {
    do_in_runtimepath(Some(name), flags, &mut |files, all| {
        source_vim_lua(files, all, None);
    })
}
pub(super) fn reovim_source_in_path_vim_lua(path: &CStr, name: &CStr, flags: i32) -> i32 {
    reovim_do_in_path_and_pp(path, Some(name), flags, &mut |files, all| {
        source_vim_lua(files, all, None);
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use core::sync::atomic::{AtomicI32, Ordering};

    #[test]
    fn runtime_cmd_context_parses_flags_and_advances_pattern() {
        let flags = AtomicI32::new(-1);
        let xp = Expand::empty();

        let arg = c"START";
        reovim_set_context_in_runtime_cmd(&xp, arg, &flags, 51);
        assert_eq!(flags.load(Ordering::Relaxed), 0);
        assert_eq!(xp.context.get(), 51);
        assert_eq!(xp.pattern().unwrap().to_bytes(), arg.to_bytes());

        let arg = c"START   foo/bar";
        reovim_set_context_in_runtime_cmd(&xp, arg, &flags, 51);
        assert_eq!(flags.load(Ordering::Relaxed), START | NO_RTP);
        assert_eq!(xp.pattern().unwrap().to_bytes(), &arg.to_bytes()[8..]);

        let arg = c"foo\\ bar baz";
        reovim_set_context_in_runtime_cmd(&xp, arg, &flags, 51);
        assert_eq!(flags.load(Ordering::Relaxed), ALL);
        assert_eq!(xp.pattern().unwrap().to_bytes(), &arg.to_bytes()[9..]);
    }

    #[test]
    fn skip_escaped_offset_respects_backslash_and_whitespace() {
        assert_eq!(skip_escaped_offset(b"foo\\ bar baz"), 8);
        assert_eq!(skip_escaped_offset(b"plain\trest"), 5);
        assert_eq!(skip_escaped_offset(b"single"), 6);
    }

    #[test]
    fn has_ascii_extension_matches_last_dot_and_case() {
        assert!(has_ascii_extension(b"/rtp/plugin/a.vim", b"vim", false));
        assert!(!has_ascii_extension(b"/rtp/plugin/a.VIM", b"vim", false));
        assert!(has_ascii_extension(b"/rtp/plugin/a.VIM", b"vim", true));
        assert!(has_ascii_extension(b"a.b.lua", b"lua", false));
        assert!(!has_ascii_extension(b"dir.vim/foo", b"vim", false));
        assert!(!has_ascii_extension(b"noext", b"vim", true));
        assert!(!has_ascii_extension(b"trailing.", b"vim", true));
    }
}
