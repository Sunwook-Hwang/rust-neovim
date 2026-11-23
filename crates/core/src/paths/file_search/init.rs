//! Initialize or reuse a downward/upward search and encode recursive depth limits.
use super::{ApiString, Context, StateHost, state::*};
use crate::allocation::{reovim_xcalloc, reovim_xfree, reovim_xmalloc, reovim_xrealloc};
use crate::api::helpers::reovim_api_cstr_as_string;
use crate::paths::{
    Alpha, BACKSLASH, reovim_path_abs_name, reovim_path_after_separator, reovim_path_tail,
    separator,
};
use crate::text::length;
use crate::text_unicode::{reovim_text_strchr, starts};
use core::{ffi::c_long, mem::size_of, ptr};

#[repr(C)]
pub(super) struct InitHost {
    pub(super) state: *const StateHost,
    pub(super) sep: *const u8,
    pub(super) cpo: *const *mut u8,
    pub(super) alpha: Alpha,
    pub(super) cwd: unsafe extern "C" fn(*mut u8, usize) -> i32,
    pub(super) save_name: unsafe extern "C" fn(*const u8, bool) -> *mut u8,
    pub(super) full_name: unsafe extern "C" fn(*const u8, *mut u8, usize, bool) -> i32,
    pub(super) isdir: unsafe extern "C" fn(*const u8) -> bool,
    pub(super) error: unsafe extern "C-unwind" fn(bool),
    pub(super) parse: unsafe extern "C" fn(*const u8, *mut *mut u8, i32) -> c_long,
}

unsafe fn reset_scratch(s: *mut ApiString, p: *const u8, size: usize) {
    unsafe {
        ptr::copy(p, (*s).data, size);
        *(*s).data.add(size) = 0;
        (*s).size = size;
    }
}
pub(super) unsafe fn append(s: *mut ApiString, p: *const u8, size: usize) {
    unsafe {
        let end = (*s).data.add((*s).size);
        ptr::copy(p, end, size);
        *end.add(size) = 0;
        (*s).size += size;
    }
}
pub(super) unsafe fn needs_separator(s: ApiString, flags: u32) -> bool {
    unsafe { reovim_path_after_separator(s.data, s.data.add(s.size), flags) == 0 }
}

unsafe fn set_stops(ctx: *mut Context, mut walker: *mut u8, flags: u32, h: &InitHost) {
    unsafe {
        let state = &*h.state;
        let scratch = state.scratch;
        while *walker == b';' {
            walker = walker.add(1);
        }
        let mut n = 0;
        (*ctx).stops = reovim_xmalloc(size_of::<ApiString>(), state.alloc).cast();
        loop {
            (*ctx).stops = reovim_xrealloc(
                (*ctx).stops.cast(),
                (n + 2) * size_of::<ApiString>(),
                state.alloc,
            )
            .cast();
            let end = reovim_text_strchr(walker, i32::from(b';'));
            let len = if end.is_null() {
                length(walker)
            } else {
                end.offset_from(walker) as usize
            };
            let stop = if *walker != 0
                && !reovim_path_abs_name(walker, flags)
                && len + 1 < state.maxpath
            {
                reset_scratch(scratch, walker, len);
                // The native filename resolver receives the remaining stop list.
                reovim_api_cstr_as_string((h.save_name)(walker, len != 0))
            } else {
                copy_string(walker, len, state)
            };
            (*ctx).stops.add(n).write(stop);
            n += 1;
            if end.is_null() {
                break;
            }
            walker = end.add(1);
        }
        (*ctx).stops.add(n).write(ApiString {
            data: ptr::null_mut(),
            size: 0,
        });
    }
}

unsafe fn parts(ctx: *mut Context, path: *mut u8, flags: u32, h: &InitHost) -> bool {
    unsafe {
        let state = &*h.state;
        let scratch = state.scratch;
        let mut star = reovim_text_strchr(path, i32::from(b'*'));
        if star.is_null() {
            (*ctx).fixed = copy_string(path, length(path), state);
            return true;
        }
        (*ctx).fixed = copy_string(path, star.offset_from(path) as usize, state);
        (*scratch).size = 0;
        while *star != 0 {
            if (*scratch).size + 5 >= state.maxpath {
                (h.error)(false);
                break;
            }
            if starts(star, b"**") {
                append(scratch, star, 2);
                star = star.add(2);
                let mut end = ptr::null_mut();
                let depth = (h.parse)(star, &mut end, 10);
                let digits = end != star;
                if digits && depth == 0 {
                    (*scratch).size -= 2;
                } else {
                    let limit = if digits && (1..255).contains(&depth) {
                        depth as u8
                    } else {
                        30
                    };
                    *(*scratch).data.add((*scratch).size) = limit;
                    (*scratch).size += 1;
                }
                star = end;
                if *star != 0 && !separator((*star).into(), flags, false) {
                    (h.error)(true);
                    return false;
                }
            } else {
                *(*scratch).data.add((*scratch).size) = *star;
                (*scratch).size += 1;
                star = star.add(1);
            }
        }
        *(*scratch).data.add((*scratch).size) = 0;
        (*ctx).wild = copy_string((*scratch).data, (*scratch).size, state);
        true
    }
}

unsafe fn prepare(
    ctx: *mut Context,
    mut path: *mut u8,
    stops: *mut u8,
    related: *mut u8,
    level: i32,
    flags: u32,
    h: &InitHost,
) -> bool {
    unsafe {
        let state = &*h.state;
        let scratch = state.scratch;
        let cap = state.maxpath;
        if (*scratch).data.is_null() {
            (*scratch).size = 0;
            (*scratch).data = reovim_xmalloc(cap, state.alloc).cast();
        }
        if *path == b'.'
            && (*path.add(1) == 0 || separator((*path.add(1)).into(), flags, false))
            && ((*ctx).tag == 0 || reovim_text_strchr(*h.cpo, i32::from(b'd')).is_null())
            && !related.is_null()
        {
            let n = reovim_path_tail(related, flags, h.alpha).offset_from(related) as usize;
            (*ctx).start = if !reovim_path_abs_name(related, flags) && n + 1 < cap {
                reset_scratch(scratch, related, n);
                reovim_api_cstr_as_string((h.save_name)((*scratch).data, false))
            } else {
                copy_string(related, n, state)
            };
            path = path.add(1);
            if *path != 0 {
                path = path.add(1);
            }
        } else if *path == 0 || !reovim_path_abs_name(path, flags) {
            if flags & BACKSLASH != 0 && *path != 0 && *path.add(1) == b':' {
                let drive = [*path, b':', 0];
                if (h.full_name)(drive.as_ptr(), (*scratch).data, cap, true) == 0 {
                    return false;
                }
                path = path.add(2);
            } else if (h.cwd)((*scratch).data, cap) == 0 {
                return false;
            }
            (*scratch).size = length((*scratch).data);
            (*ctx).start = copy_string((*scratch).data, (*scratch).size, state);
        }
        if !stops.is_null() {
            set_stops(ctx, stops, flags, h);
        }
        (*ctx).level = level;
        if !parts(ctx, path, flags, h) {
            return false;
        }
        if (*ctx).start.data.is_null() {
            (*ctx).start = copy_string((*ctx).fixed.data, (*ctx).fixed.size, state);
            *(*ctx).fixed.data = 0;
            (*ctx).fixed.size = 0;
        }
        let fixed = (*ctx).fixed;
        let start = (*ctx).start;
        if start.size + fixed.size + 3 >= cap {
            (h.error)(false);
            return false;
        }
        reset_scratch(scratch, start.data, start.size);
        if needs_separator(start, flags) {
            append(scratch, h.sep, 1);
        }
        let mut candidate = Vec::with_capacity((*scratch).size + fixed.size + 1);
        candidate.extend_from_slice(core::slice::from_raw_parts(
            (*scratch).data,
            (*scratch).size,
        ));
        candidate.extend_from_slice(core::slice::from_raw_parts(fixed.data, fixed.size + 1));
        if (h.isdir)(candidate.as_ptr()) {
            if fixed.size != 0 {
                append(scratch, fixed.data, fixed.size);
                if needs_separator(fixed, flags) {
                    append(scratch, h.sep, 1);
                }
            }
        } else {
            let tail = reovim_path_tail(fixed.data, flags, h.alpha);
            let mut n = fixed.size;
            if tail > fixed.data {
                n = tail.offset_from(fixed.data) as usize - 1;
                if n >= 2 && starts(fixed.data, b"..") && (n == 2 || *fixed.data.add(2) == *h.sep) {
                    return false;
                }
                append(scratch, fixed.data, n);
                if needs_separator(fixed, flags) {
                    append(scratch, h.sep, 1);
                }
            }
            let wild = (*ctx).wild;
            if !wild.data.is_null() {
                let prefix = fixed.size - n;
                let out = reovim_xmalloc(prefix + wild.size + 1, state.alloc).cast::<u8>();
                ptr::copy_nonoverlapping(fixed.data.add(n), out, prefix);
                ptr::copy_nonoverlapping(wild.data, out.add(prefix), wild.size + 1);
                reovim_xfree(wild.data.cast(), state.alloc);
                (*ctx).wild = ApiString {
                    data: out,
                    size: prefix + wild.size,
                };
            }
        }
        let stack = reovim_file_search_stack_new(
            (*scratch).data,
            (*scratch).size,
            (*ctx).wild.data,
            (*ctx).wild.size,
            level,
            0,
            state,
        );
        reovim_file_search_push(ctx, stack);
        true
    }
}

#[allow(clippy::too_many_arguments)]
pub(super) unsafe fn reovim_file_search_init(
    path: *mut u8,
    name: *mut u8,
    name_len: usize,
    stops: *mut u8,
    level: i32,
    free_visited: i32,
    what: i32,
    mut ctx: *mut Context,
    tag: i32,
    related: *mut u8,
    flags: u32,
    h: &InitHost,
) -> *mut Context {
    unsafe {
        let state = &*h.state;
        if ctx.is_null() {
            ctx = reovim_xcalloc(1, size_of::<Context>(), state.alloc).cast();
        }
        (*ctx).what = what;
        (*ctx).tag = tag;
        reovim_file_search_clear(ctx, state);
        if free_visited == 1 {
            reovim_file_search_free_visited(ctx, state);
            (*ctx).files = ptr::null_mut();
            (*ctx).dirs = ptr::null_mut();
        } else {
            (*ctx).files =
                reovim_file_search_get_list(name, name_len, &raw mut (*ctx).file_lists, state);
            (*ctx).dirs =
                reovim_file_search_get_list(name, name_len, &raw mut (*ctx).dir_lists, state);
        }
        if prepare(ctx, path, stops, related, level, flags, h) {
            (*ctx).file = copy_string(name, name_len, state);
            return ctx;
        }
        reovim_file_search_cleanup(ctx, state);
        ptr::null_mut()
    }
}
