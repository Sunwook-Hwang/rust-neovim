//! Select and source runtime and package files, preserving runtimepath and packpath order.
use super::search::{reovim_do_in_cached_path, reovim_do_in_path};
use crate::{
    text::{reovim_text_skip_escaped, reovim_text_skiptowhite, reovim_text_skipwhite},
    value::abi_types::Exarg,
};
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

fn reovim_get_runtime_cmd_flags(arg: &mut &CStr, len: usize) -> i32 {
    let bytes = arg.to_bytes();
    if len == 0 || len > bytes.len() {
        return 0;
    }
    let token = &bytes[..len];
    for (name, flags) in [
        (b"START".as_slice(), START | NO_RTP),
        (b"OPT", OPT | NO_RTP),
        (b"PACK", START | OPT | NO_RTP),
        (b"ALL", START | OPT),
    ] {
        if name.starts_with(token) {
            // SAFETY: `len <= bytes.len()` and `arg` is NUL-terminated, so `add(len)` and `reovim_text_skipwhite` stay within `arg`.
            unsafe {
                *arg = CStr::from_ptr(reovim_text_skipwhite(arg.as_ptr().add(len).cast()).cast());
            }
            return flags;
        }
    }
    0
}

pub(crate) unsafe fn reovim_ex_runtime(e: *mut Exarg) {
    // SAFETY: `e` points to a valid `Exarg` with a NUL-terminated `arg`.
    unsafe {
        let mut arg = CStr::from_ptr((*e).arg.cast());
        let len = reovim_text_skiptowhite(arg.as_ptr().cast_mut().cast())
            .offset_from(arg.as_ptr().cast()) as usize;
        let flags = reovim_get_runtime_cmd_flags(&mut arg, len) | i32::from((*e).forceit != 0);
        reovim_source_runtime(arg.as_ptr().cast_mut().cast(), flags);
    }
}

pub(super) fn reovim_set_context_in_runtime_cmd(
    mut arg: &CStr,
    flags: &core::sync::atomic::AtomicI32,
    context: &mut i32,
    context_id: i32,
    pattern: &mut *mut u8,
) {
    // SAFETY: `arg` is a valid `CStr`; text-scanning helpers return pointers within `arg`.
    unsafe {
        let p = reovim_text_skiptowhite(arg.as_ptr().cast_mut().cast());
        let parsed = if *p == 0 {
            0
        } else {
            let len = p.offset_from(arg.as_ptr().cast()) as usize;
            reovim_get_runtime_cmd_flags(&mut arg, len)
        };
        flags.store(parsed, core::sync::atomic::Ordering::Relaxed);
        loop {
            let next = reovim_text_skip_escaped(arg.as_ptr().cast_mut().cast());
            if *next == 0 {
                break;
            }
            if flags.load(core::sync::atomic::Ordering::Relaxed) == 0 {
                flags.store(ALL, core::sync::atomic::Ordering::Relaxed);
            }
            arg = CStr::from_ptr(reovim_text_skipwhite(next).cast());
        }
    }
    *context = context_id;
    *pattern = arg.as_ptr().cast_mut().cast();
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

pub(super) unsafe extern "C" fn reovim_source_callback_vim_lua(
    count: i32,
    files: *mut *mut u8,
    all: bool,
    cookie: *mut c_void,
) -> bool {
    // SAFETY: `files` points to `count` valid NUL-terminated path pointers.
    let files = unsafe { slice::from_raw_parts(files, count.max(0) as usize) };
    let vim = source_matching(files, all, cookie, Some(c"vim"));
    if vim && !all {
        return true;
    }
    let lua = source_matching(files, all, cookie, Some(c"lua"));
    vim || lua
}

pub(super) unsafe extern "C" fn reovim_source_callback(
    count: i32,
    files: *mut *mut u8,
    all: bool,
    cookie: *mut c_void,
) -> bool {
    // SAFETY: `files` points to `count` valid NUL-terminated path pointers.
    let known = unsafe { reovim_source_callback_vim_lua(count, files, all, cookie) };
    if known && !all {
        return true;
    }
    // SAFETY: `files` points to `count` valid NUL-terminated path pointers.
    let files = unsafe { slice::from_raw_parts(files, count.max(0) as usize) };
    source_matching(files, all, cookie, None) || known
}

fn non_empty_cstr(name: Option<&CStr>) -> Option<&CStr> {
    name.filter(|s| !s.is_empty())
}

pub(super) unsafe fn reovim_do_in_path_and_pp(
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
            done = reovim_do_in_path(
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
                    done |= reovim_do_in_path(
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

pub unsafe fn reovim_do_in_runtimepath(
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

pub(crate) unsafe fn reovim_source_runtime(name: *mut u8, flags: i32) -> i32 {
    // SAFETY: `name` is a valid NUL-terminated C string on the main thread.
    unsafe { reovim_do_in_runtimepath(name, flags, reovim_source_callback, ptr::null_mut()) }
}
pub(crate) unsafe fn reovim_source_runtime_vim_lua(name: *mut u8, flags: i32) -> i32 {
    // SAFETY: `name` is a valid NUL-terminated C string on the main thread.
    unsafe {
        reovim_do_in_runtimepath(name, flags, reovim_source_callback_vim_lua, ptr::null_mut())
    }
}
pub(super) fn reovim_source_in_path_vim_lua(path: &CStr, name: &CStr, flags: i32) -> i32 {
    // SAFETY: `path` and `name` are valid `CStr`s and `reovim_source_callback_vim_lua` takes a null cookie.
    unsafe {
        reovim_do_in_path_and_pp(
            path,
            Some(name),
            flags,
            reovim_source_callback_vim_lua,
            ptr::null_mut(),
        )
    }
}
