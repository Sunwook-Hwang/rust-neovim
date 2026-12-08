//! Select and source runtime and package files, preserving runtimepath and packpath order.
use super::search::reovim_do_in_cached_path;
use crate::value::abi_types::Exarg;
use core::{
    ffi::{CStr, c_void},
    ptr, slice,
};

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
    unsafe {
        let mut arg = CStr::from_ptr((*e).arg.cast()).to_bytes_with_nul();
        let len = skip_to_white_len(&arg[..arg.len() - 1]);
        let flags = reovim_get_runtime_cmd_flags(&mut arg, len) | i32::from((*e).forceit != 0);
        reovim_source_runtime(arg.as_ptr().cast_mut().cast(), flags);
    }
}

pub(super) fn reovim_set_context_in_runtime_cmd(
    arg: &CStr,
    flags: &core::sync::atomic::AtomicI32,
    context: &mut i32,
    context_id: i32,
    pattern: &mut *mut u8,
) {
    let mut rest = arg.to_bytes_with_nul();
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
    *context = context_id;
    *pattern = rest.as_ptr().cast_mut().cast();
}

fn source_matching(files: &[*mut u8], all: bool, cookie: *mut c_void, ext: Option<&CStr>) -> bool {
    let mut sourced = false;
    // SAFETY: Each pointer in `files` is a valid NUL-terminated path and `cookie` is forwarded to `reovim_do_source`.
    unsafe {
        for &name in files {
            let matches = if let Some(ext) = ext {
                crate::paths::native::path_with_extension(name, ext.as_ptr().cast())
            } else {
                !crate::paths::native::path_with_extension(name, c"vim".as_ptr().cast())
                    && !crate::paths::native::path_with_extension(name, c"lua".as_ptr().cast())
            };
            if matches {
                super::commands::reovim_do_source(name, false, 0, cookie.cast());
                sourced = true;
                if !all {
                    break;
                }
            }
        }
    }
    sourced
}

fn source_vim_lua(files: &[*mut u8], all: bool, cookie: *mut c_void) -> bool {
    let vim = source_matching(files, all, cookie, Some(c"vim"));
    if vim && !all {
        return true;
    }
    let lua = source_matching(files, all, cookie, Some(c"lua"));
    vim || lua
}

pub(super) unsafe extern "C" fn reovim_source_callback_vim_lua(
    count: i32,
    files: *mut *mut u8,
    all: bool,
    cookie: *mut c_void,
) -> bool {
    // SAFETY: `files` points to `count` valid NUL-terminated path pointers.
    let files = unsafe { slice::from_raw_parts(files, count.max(0) as usize) };
    source_vim_lua(files, all, cookie)
}

pub(super) unsafe extern "C" fn reovim_source_callback(
    count: i32,
    files: *mut *mut u8,
    all: bool,
    cookie: *mut c_void,
) -> bool {
    // SAFETY: `files` points to `count` valid NUL-terminated path pointers.
    let files = unsafe { slice::from_raw_parts(files, count.max(0) as usize) };
    let known = source_vim_lua(files, all, cookie);
    if known && !all {
        return true;
    }
    source_matching(files, all, cookie, None) || known
}

fn non_empty_cstr(name: Option<&CStr>) -> Option<&CStr> {
    name.filter(|s| !s.is_empty())
}

pub(super) fn reovim_do_in_path_and_pp(
    path: &CStr,
    name: Option<&CStr>,
    flags: i32,
    callback: Callback,
    cookie: *mut c_void,
) -> i32 {
    let raw_name = |s: Option<&CStr>| s.map_or(ptr::null_mut(), |c| c.as_ptr().cast_mut().cast());
    // SAFETY: `path` and optional `name` are valid `CStr`s and `callback`/`cookie` are valid on the main thread.
    unsafe {
        let mut done = 0;
        if flags & NO_RTP == 0 {
            done = super::search::reovim_do_in_path(
                path.as_ptr().cast(),
                c"".as_ptr().cast(),
                raw_name(non_empty_cstr(name)),
                flags,
                callback,
                cookie,
            );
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
                for part in [prefix, short] {
                    if done != 0 && flags & ALL == 0 {
                        break;
                    }
                    done |= super::search::reovim_do_in_path(
                        *crate::startup::globals_retired::p_pp
                            .get()
                            .cast_const()
                            .cast::<*const u8>(),
                        part.as_ptr().cast(),
                        raw_name(name),
                        search_flags,
                        callback,
                        cookie,
                    );
                }
            }
        }
        done
    }
}

pub(crate) fn reovim_do_in_runtimepath(
    name: *mut u8,
    mut flags: i32,
    callback: Callback,
    cookie: *mut c_void,
) -> i32 {
    // SAFETY: Main-thread runtimepath/packpath traversal with valid `name` and `callback`.
    unsafe {
        let name_opt = (!name.is_null()).then(|| CStr::from_ptr(name.cast()));
        let mut done = 0;
        if flags & NO_RTP == 0 {
            done = reovim_do_in_cached_path(non_empty_cstr(name_opt), flags, callback, cookie);
            flags = (flags & !START) | NO_RTP;
        }
        if flags & (START | OPT) != 0 && (done == 0 || flags & ALL != 0) {
            let rtp = CStr::from_ptr(
                (*crate::startup::globals_retired::p_rtp
                    .get()
                    .cast_const()
                    .cast::<*const u8>())
                .cast(),
            );
            done |= reovim_do_in_path_and_pp(rtp, name_opt, flags, callback, cookie);
        }
        done
    }
}

pub(crate) fn reovim_source_runtime(name: *mut u8, flags: i32) -> i32 {
    reovim_do_in_runtimepath(name, flags, reovim_source_callback, ptr::null_mut())
}
pub(crate) fn reovim_source_runtime_vim_lua(name: *mut u8, flags: i32) -> i32 {
    reovim_do_in_runtimepath(name, flags, reovim_source_callback_vim_lua, ptr::null_mut())
}
pub(super) fn reovim_source_in_path_vim_lua(path: &CStr, name: &CStr, flags: i32) -> i32 {
    reovim_do_in_path_and_pp(
        path,
        Some(name),
        flags,
        reovim_source_callback_vim_lua,
        ptr::null_mut(),
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use core::sync::atomic::{AtomicI32, Ordering};

    #[test]
    fn runtime_cmd_context_parses_flags_and_advances_pattern() {
        let flags = AtomicI32::new(-1);
        let mut ctx = 0;
        let mut pat = ptr::null_mut();

        let arg = c"START";
        reovim_set_context_in_runtime_cmd(arg, &flags, &mut ctx, 51, &mut pat);
        assert_eq!(flags.load(Ordering::Relaxed), 0);
        assert_eq!(ctx, 51);
        assert_eq!(pat, arg.as_ptr().cast_mut().cast());

        let arg = c"START   foo/bar";
        reovim_set_context_in_runtime_cmd(arg, &flags, &mut ctx, 51, &mut pat);
        assert_eq!(flags.load(Ordering::Relaxed), START | NO_RTP);
        assert_eq!(pat.cast_const(), arg.as_ptr().cast::<u8>().wrapping_add(8));

        let arg = c"foo\\ bar baz";
        reovim_set_context_in_runtime_cmd(arg, &flags, &mut ctx, 51, &mut pat);
        assert_eq!(flags.load(Ordering::Relaxed), ALL);
        assert_eq!(pat.cast_const(), arg.as_ptr().cast::<u8>().wrapping_add(9));
    }

    #[test]
    fn skip_escaped_offset_respects_backslash_and_whitespace() {
        assert_eq!(skip_escaped_offset(b"foo\\ bar baz"), 8);
        assert_eq!(skip_escaped_offset(b"plain\trest"), 5);
        assert_eq!(skip_escaped_offset(b"single"), 6);
    }
}
