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

unsafe fn reovim_get_runtime_cmd_flags(arg: *mut *mut u8, len: usize) -> i32 {
    if len == 0 {
        return 0;
    }
    // SAFETY: `*arg` points to a NUL-terminated C string of at least `len` bytes.
    unsafe {
        let token = slice::from_raw_parts(*arg, len);
        for (name, flags) in [
            (b"START".as_slice(), START | NO_RTP),
            (b"OPT", OPT | NO_RTP),
            (b"PACK", START | OPT | NO_RTP),
            (b"ALL", START | OPT),
        ] {
            if name.starts_with(token) {
                *arg = reovim_text_skipwhite((*arg).add(len));
                return flags;
            }
        }
        0
    }
}

pub(crate) unsafe fn reovim_ex_runtime(e: *mut Exarg) {
    // SAFETY: `e` points to a valid `Exarg` with a NUL-terminated `arg`.
    unsafe {
        let mut arg = (*e).arg;
        let len = reovim_text_skiptowhite(arg).offset_from(arg) as usize;
        let flags = reovim_get_runtime_cmd_flags(&mut arg, len) | i32::from((*e).forceit != 0);
        reovim_source_runtime(arg, flags);
    }
}

pub(super) unsafe fn reovim_set_context_in_runtime_cmd(
    mut arg: *mut u8,
    flags: &core::sync::atomic::AtomicI32,
    context: *mut i32,
    context_id: i32,
    pattern: *mut *mut u8,
) {
    // SAFETY: `arg` is a NUL-terminated C string and `context`/`pattern` are valid out-pointers.
    unsafe {
        let p = reovim_text_skiptowhite(arg);
        let parsed = if *p == 0 {
            0
        } else {
            let len = p.offset_from(arg) as usize;
            reovim_get_runtime_cmd_flags(&mut arg, len)
        };
        flags.store(parsed, core::sync::atomic::Ordering::Relaxed);
        loop {
            let next = reovim_text_skip_escaped(arg);
            if *next == 0 {
                break;
            }
            if flags.load(core::sync::atomic::Ordering::Relaxed) == 0 {
                flags.store(ALL, core::sync::atomic::Ordering::Relaxed);
            }
            arg = reovim_text_skipwhite(next);
        }
        *context = context_id;
        *pattern = arg;
    }
}

unsafe fn source_matching(
    count: i32,
    files: *mut *mut u8,
    all: bool,
    cookie: *mut c_void,
    ext: Option<&CStr>,
) -> bool {
    unsafe {
        let mut sourced = false;
        for i in 0..count {
            let name = *files.add(i as usize);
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
        sourced
    }
}

pub(super) unsafe extern "C" fn reovim_source_callback_vim_lua(
    count: i32,
    files: *mut *mut u8,
    all: bool,
    cookie: *mut c_void,
) -> bool {
    unsafe {
        let vim = source_matching(count, files, all, cookie, Some(c"vim"));
        if vim && !all {
            return true;
        }
        let lua = source_matching(count, files, all, cookie, Some(c"lua"));
        vim || lua
    }
}

pub(super) unsafe extern "C" fn reovim_source_callback(
    count: i32,
    files: *mut *mut u8,
    all: bool,
    cookie: *mut c_void,
) -> bool {
    unsafe {
        let known = reovim_source_callback_vim_lua(count, files, all, cookie);
        if known && !all {
            return true;
        }
        source_matching(count, files, all, cookie, None) || known
    }
}

unsafe fn empty_to_null(name: *mut u8) -> *mut u8 {
    if !name.is_null() && unsafe { *name == 0 } {
        ptr::null_mut()
    } else {
        name
    }
}

pub(super) unsafe fn reovim_do_in_path_and_pp(
    path: *const u8,
    name: *mut u8,
    flags: i32,
    callback: Callback,
    cookie: *mut c_void,
) -> i32 {
    // SAFETY: `path` and optional `name` are valid NUL-terminated C strings on the main thread.
    unsafe {
        let mut done = 0;
        if flags & NO_RTP == 0 {
            done = reovim_do_in_path(
                path,
                c"".as_ptr().cast(),
                empty_to_null(name),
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
                        name,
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
        let mut done = 0;
        if flags & NO_RTP == 0 {
            done = reovim_do_in_cached_path(empty_to_null(name), flags, callback, cookie);
            flags = (flags & !START) | NO_RTP;
        }
        if flags & (START | OPT) != 0 && (done == 0 || flags & ALL != 0) {
            done |= reovim_do_in_path_and_pp(
                *crate::startup::globals_retired::p_rtp
                    .get()
                    .cast_const()
                    .cast::<*const u8>(),
                name,
                flags,
                callback,
                cookie,
            );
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
pub(super) unsafe fn reovim_source_in_path_vim_lua(
    path: *const u8,
    name: *mut u8,
    flags: i32,
) -> i32 {
    // SAFETY: `path` and `name` are valid NUL-terminated C strings on the main thread.
    unsafe {
        reovim_do_in_path_and_pp(
            path,
            name,
            flags,
            reovim_source_callback_vim_lua,
            ptr::null_mut(),
        )
    }
}
