//! Resume a depth-first file search and ascend to each permitted parent directory.
use super::{
    ApiString, Context, PATHSEPSTR, Stack,
    init::{append, needs_separator},
    isalpha,
    state::*,
    state_host,
};
use crate::paths::{reovim_path_abs_name, reovim_path_shorten, reovim_path_with_url, separator};
use core::ptr;
use reovim_base::allocation::{reovim_xfree, reovim_xmalloc, reovim_xmemdupz};
use reovim_base::text::length;
use reovim_base::text_unicode::starts;
type Expand =
    unsafe extern "C-unwind" fn(i32, *mut *mut u8, *mut i32, *mut *mut *mut u8, i32) -> i32;

#[repr(C)]
pub struct WalkCfg {
    pub options: *const core::ffi::c_void,
    pub interrupted: *const bool,
    pub breakcheck: unsafe extern "C-unwind" fn(),
    pub expand: Expand,
    pub exists: unsafe extern "C" fn(*const u8) -> bool,
    pub suffixes: unsafe extern "C" fn() -> *mut u8,
    pub simplify: unsafe extern "C" fn(*mut u8) -> usize,
    pub signed_char: bool,
    pub trace: Option<unsafe extern "C" fn(i32, *const u8, *const u8)>,
}

unsafe fn children(
    stack: *mut Stack,
    ctx: *mut Context,
    file: &mut ApiString,
    flags: u32,
    h: &WalkCfg,
) -> Result<ApiString, ()> {
    unsafe {
        let state = state_host();
        let sep = PATHSEPSTR.as_ptr();
        let cap = state.maxpath;
        let fixed = (*stack).fixed;
        let mut rest = (*stack).wild;
        if !(*stack).names.is_null() {
            return Ok(ApiString {
                data: rest.data.add(rest.size),
                size: 0,
            });
        }
        let mut paths = [file.data, ptr::null_mut()];
        let start = (*ctx).start;
        if !reovim_path_abs_name(fixed.data, flags) && !start.data.is_null() {
            if start.size + 1 >= cap {
                return Err(());
            }
            append(file, start.data, start.size);
            if needs_separator(start, flags) {
                append(file, sep, 1);
            }
        }
        if file.size + fixed.size + 1 >= cap {
            return Err(());
        }
        append(file, fixed.data, fixed.size);
        if needs_separator(fixed, flags) {
            append(file, sep, 1);
        }
        if *rest.data != 0 {
            if starts(rest.data, b"**") {
                let depth = rest.data.add(2);
                // The restrict byte is plain C char, including its signedness.
                if *depth != 0 && (!h.signed_char || (*depth as i8) > 0) {
                    *depth -= 1;
                    if file.size + 1 >= cap {
                        return Err(());
                    }
                    *file.data.add(file.size) = b'*';
                    file.size += 1;
                }
                if *depth == 0 {
                    ptr::copy(rest.data.add(3), rest.data, rest.size - 3 + 1);
                    rest.size -= 3;
                    (*stack).wild.size = rest.size;
                } else {
                    rest.data = rest.data.add(3);
                    rest.size -= 3;
                }
                if (*stack).empty_star == 0 {
                    (*stack).empty_star = 1;
                    paths[1] = fixed.data;
                }
            }
            while *rest.data != 0 && !separator((*rest.data).into(), flags, false) {
                if file.size + 1 >= cap {
                    return Err(());
                }
                *file.data.add(file.size) = *rest.data;
                file.size += 1;
                rest.data = rest.data.add(1);
                rest.size -= 1;
            }
            *file.data.add(file.size) = 0;
            if separator((*rest.data).into(), flags, false) {
                rest.data = rest.data.add(1);
                rest.size -= 1;
            }
        }
        if reovim_path_with_url(paths[0]) != 0 {
            (*stack).names = reovim_xmalloc(core::mem::size_of::<*mut u8>(), state.alloc).cast();
            *(*stack).names = reovim_xmemdupz(paths[0].cast(), file.size, state.alloc).cast();
            (*stack).count = 1;
        } else {
            (h.expand)(
                if paths[1].is_null() { 1 } else { 2 },
                paths.as_mut_ptr(),
                &raw mut (*stack).count,
                &raw mut (*stack).names,
                1 | 8 | 0x20 | 0x400,
            );
        }
        (*stack).index = 0;
        (*stack).stage = 0;
        Ok(rest)
    }
}

unsafe fn check_names(
    stack: *mut Stack,
    ctx: *mut Context,
    file: &mut ApiString,
    flags: u32,
    h: &WalkCfg,
) -> Result<bool, ()> {
    unsafe {
        let state = state_host();
        let sep = PATHSEPSTR.as_ptr();
        for i in (*stack).index..(*stack).count {
            let dir = *(*stack).names.add(i as usize);
            if reovim_path_with_url(dir) == 0
                && !crate::upcalls::reovim_upcall_l2_path_os_isdir(dir)
            {
                continue;
            }
            let n = length(dir);
            if n + 1 + (*ctx).file.size >= state.maxpath {
                return Err(());
            }
            file.size = 0;
            append(file, dir, n);
            if needs_separator(ApiString { data: dir, size: n }, flags) {
                append(file, sep, 1);
            }
            append(file, (*ctx).file.data, length((*ctx).file.data));
            let base = file.size;
            let mut suffix = if (*ctx).tag != 0 {
                c"".as_ptr().cast_mut().cast()
            } else {
                (h.suffixes)()
            };
            loop {
                let url = reovim_path_with_url(file.data) != 0;
                if url
                    || ((h.exists)(file.data)
                        && ((*ctx).what == 2
                            || (((*ctx).what == 1)
                                == crate::upcalls::reovim_upcall_l2_path_os_isdir(file.data))))
                {
                    let visited = reovim_file_search_visit(
                        &raw mut (*(*ctx).files).visited,
                        file.data,
                        file.size,
                        c"".as_ptr().cast(),
                        0,
                        state,
                    );
                    if visited != 0 {
                        (*stack).index = i + 1;
                        reovim_file_search_push(ctx, stack);
                        if !url {
                            file.size = (h.simplify)(file.data);
                        }
                        let scratch = state.scratch;
                        if crate::upcalls::reovim_upcall_l2_path_os_dirname(
                            (*scratch).data,
                            state.maxpath,
                        ) != 0
                        {
                            (*scratch).size = length((*scratch).data);
                            let short = reovim_path_shorten(
                                file.data,
                                (*scratch).data,
                                flags,
                                isalpha,
                                state.compare_n,
                            );
                            if !short.is_null() {
                                let offset = short.offset_from(file.data) as usize;
                                ptr::copy(short, file.data, file.size - offset + 1);
                                file.size -= offset;
                            }
                        }
                        if let Some(trace) = h.trace {
                            trace(3, file.data, ptr::null());
                        }
                        return Ok(true);
                    }
                    if let Some(trace) = h.trace {
                        trace(2, file.data, ptr::null());
                    }
                }
                if *suffix == 0 {
                    break;
                }
                file.size = base
                    + crate::upcalls::reovim_upcall_l2_pat_copy_option_part(
                        &mut suffix,
                        file.data.add(base),
                        state.maxpath - base,
                        c",".as_ptr().cast_mut().cast(),
                    );
            }
        }
        Ok(false)
    }
}

unsafe fn push_dirs(
    stack: *mut Stack,
    ctx: *mut Context,
    wild: ApiString,
    star: bool,
    _h: &WalkCfg,
) {
    unsafe {
        let state = state_host();
        for i in (*stack).index..(*stack).count {
            let dir = *(*stack).names.add(i as usize);
            if star && (state.compare)(dir, (*stack).fixed.data) == 0 {
                continue;
            }
            if crate::upcalls::reovim_upcall_l2_path_os_isdir(dir) {
                let next = reovim_file_search_stack_new(
                    dir,
                    length(dir),
                    wild.data,
                    wild.size,
                    (*stack).level - 1,
                    i32::from(star),
                    state,
                );
                reovim_file_search_push(ctx, next);
            }
        }
    }
}

unsafe fn process(
    stack: *mut Stack,
    ctx: *mut Context,
    file: &mut ApiString,
    flags: u32,
    h: &WalkCfg,
) -> Result<bool, ()> {
    unsafe {
        let state = state_host();
        let fixed = (*stack).fixed;
        let wild = (*stack).wild;
        let seen = (*stack).names.is_null()
            && reovim_file_search_visit(
                &raw mut (*(*ctx).dirs).visited,
                fixed.data,
                fixed.size,
                wild.data,
                wild.size,
                state,
            ) == 0;
        if let Some(trace) = h.trace {
            trace(i32::from(!seen), fixed.data, wild.data);
        }
        if seen || (*stack).level <= 0 {
            return Ok(false);
        }
        *file.data = 0;
        file.size = 0;
        let rest = children(stack, ctx, file, flags, h)?;
        if (*stack).stage == 0 {
            if *rest.data == 0 {
                if check_names(stack, ctx, file, flags, h)? {
                    return Ok(true);
                }
            } else {
                push_dirs(stack, ctx, rest, false, h);
            }
            (*stack).index = 0;
            (*stack).stage = 1;
        }
        if starts((*stack).wild.data, b"**") {
            push_dirs(stack, ctx, (*stack).wild, true, h);
        }
        Ok(false)
    }
}

pub unsafe fn reovim_file_search_next(ctx: *mut Context, flags: u32, h: &WalkCfg) -> *mut u8 {
    unsafe {
        if ctx.is_null() {
            return ptr::null_mut();
        }
        let state = state_host();
        let sep = PATHSEPSTR.as_ptr();
        // Clearing all visited lists leaves the active headers empty. Recreate
        // them before the first access, including for a freshly reset context.
        if (*ctx).files.is_null() {
            (*ctx).files = reovim_file_search_get_list(
                (*ctx).file.data,
                (*ctx).file.size,
                &raw mut (*ctx).file_lists,
                state,
            );
        }
        if (*ctx).dirs.is_null() {
            (*ctx).dirs = reovim_file_search_get_list(
                (*ctx).file.data,
                (*ctx).file.size,
                &raw mut (*ctx).dir_lists,
                state,
            );
        }
        let mut file = ApiString {
            data: reovim_xmalloc(state.maxpath, state.alloc).cast(),
            size: 0,
        };
        let mut end = (*ctx).start.size;
        'upward: loop {
            loop {
                (h.breakcheck)();
                if h.interrupted.read_volatile() {
                    break;
                }
                let stack = reovim_file_search_pop(ctx);
                if stack.is_null() {
                    break;
                }
                match process(stack, ctx, &mut file, flags, h) {
                    Ok(true) => return file.data,
                    Ok(false) => reovim_file_search_stack_free(stack, state),
                    Err(()) => {
                        reovim_file_search_stack_free(stack, state);
                        break 'upward;
                    }
                }
            }
            let start = (*ctx).start.data;
            if start.is_null() || (*ctx).stops.is_null() || h.interrupted.read_volatile() {
                break;
            }
            let plen = end + usize::from(*start.add(end) != 0);
            if reovim_file_search_in_stoplist(start, plen, (*ctx).stops, flags, state) {
                break;
            }
            while end > 0 && separator((*start.add(end)).into(), flags, false) {
                end -= 1;
            }
            while end > 0 && !separator((*start.add(end - 1)).into(), flags, false) {
                end -= 1;
            }
            *start.add(end) = 0;
            (*ctx).start.size = end;
            if *start == 0 {
                break;
            }
            end -= 1;
            if (*ctx).start.size + 1 + (*ctx).fixed.size >= state.maxpath {
                break;
            }
            file.size = 0;
            append(&mut file, start, (*ctx).start.size);
            if needs_separator((*ctx).start, flags) {
                append(&mut file, sep, 1);
            }
            append(&mut file, (*ctx).fixed.data, (*ctx).fixed.size);
            let stack = reovim_file_search_stack_new(
                file.data,
                file.size,
                (*ctx).wild.data,
                (*ctx).wild.size,
                (*ctx).level,
                0,
                state,
            );
            reovim_file_search_push(ctx, stack);
        }
        reovim_xfree(file.data.cast(), state.alloc);
        ptr::null_mut()
    }
}

// SAFETY: `WalkCfg` holds immutable static callbacks and global pointers.
unsafe impl Sync for WalkCfg {}
