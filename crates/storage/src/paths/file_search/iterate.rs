//! Resume a depth-first file search and ascend to each permitted parent directory.
use super::{
    ApiString, CBytes, Context, PATHSEPSTR, StackFrame,
    init::{append, needs_separator_ptr},
    isalpha,
    state::*,
    state_host,
};
use crate::paths::{reovim_path_abs_name, reovim_path_shorten, reovim_path_with_url, separator};
use core::ptr;
use reovim_base::allocation::{reovim_xfree, reovim_xmalloc, reovim_xmemdupz};
use reovim_base::text::length;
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
    stack: &mut StackFrame,
    ctx: &Context,
    file: &mut ApiString,
    flags: u32,
    h: &WalkCfg,
) -> Result<usize, ()> {
    // SAFETY: Caller provides valid `file` scratch buffer of `maxpath` bytes and live `WalkCfg`.
    unsafe {
        let state = state_host();
        let sep = PATHSEPSTR.as_ptr();
        let cap = state.maxpath;
        if !stack.names.is_null() {
            return Ok(stack.wild.len());
        }
        let mut paths = [file.data, ptr::null_mut()];
        if !reovim_path_abs_name(stack.fixed.as_ptr(), flags)
            && let Some(start) = ctx.start.as_ref()
        {
            if start.len() + 1 >= cap {
                return Err(());
            }
            append(file, start.as_ptr(), start.len());
            if needs_separator_ptr(start.as_ptr(), start.len(), flags) {
                append(file, sep, 1);
            }
        }
        if file.size + stack.fixed.len() + 1 >= cap {
            return Err(());
        }
        append(file, stack.fixed.as_ptr(), stack.fixed.len());
        if needs_separator_ptr(stack.fixed.as_ptr(), stack.fixed.len(), flags) {
            append(file, sep, 1);
        }
        let mut wild_off = 0usize;
        if !stack.wild.is_empty() {
            if stack.wild.as_bytes().starts_with(b"**") && stack.wild.len() >= 3 {
                let depth = stack.wild.as_bytes()[2];
                // The restrict byte is plain C char, including its signedness.
                if depth != 0 && (!h.signed_char || (depth as i8) > 0) {
                    stack.wild.as_mut_bytes()[2] = depth - 1;
                    if file.size + 1 >= cap {
                        return Err(());
                    }
                    *file.data.add(file.size) = b'*';
                    file.size += 1;
                }
                if stack.wild.as_bytes()[2] == 0 {
                    stack.wild.remove_prefix(3);
                } else {
                    wild_off = 3;
                }
                if stack.empty_star == 0 {
                    stack.empty_star = 1;
                    paths[1] = stack.fixed.as_mut_ptr();
                }
            }
            let wild_bytes = stack.wild.as_bytes();
            while wild_off < wild_bytes.len()
                && !separator(i32::from(wild_bytes[wild_off]), flags, false)
            {
                if file.size + 1 >= cap {
                    return Err(());
                }
                *file.data.add(file.size) = wild_bytes[wild_off];
                file.size += 1;
                wild_off += 1;
            }
            *file.data.add(file.size) = 0;
            if wild_off < wild_bytes.len()
                && separator(i32::from(wild_bytes[wild_off]), flags, false)
            {
                wild_off += 1;
            }
        }
        if reovim_path_with_url(paths[0]) != 0 {
            stack.names = reovim_xmalloc(core::mem::size_of::<*mut u8>()).cast();
            *stack.names = reovim_xmemdupz(paths[0].cast(), file.size).cast();
            stack.count = 1;
        } else {
            (h.expand)(
                if paths[1].is_null() { 1 } else { 2 },
                paths.as_mut_ptr(),
                &raw mut stack.count,
                &raw mut stack.names,
                1 | 8 | 0x20 | 0x400,
            );
        }
        stack.index = 0;
        stack.stage = 0;
        Ok(wild_off)
    }
}

unsafe fn check_names(
    stack: &mut StackFrame,
    ctx: &mut Context,
    file: &mut ApiString,
    flags: u32,
    h: &WalkCfg,
) -> Result<bool, ()> {
    // SAFETY: Caller guarantees `stack.names[..stack.count]` are valid C strings and `ctx.files` is set.
    unsafe {
        let state = state_host();
        let sep = PATHSEPSTR.as_ptr();
        let files_idx = ctx.files.expect("files list initialized");
        for i in stack.index..stack.count {
            let dir = *stack.names.add(i as usize);
            if reovim_path_with_url(dir) == 0 && !crate::upcalls::reovim_upcall_l3_os_isdir(dir) {
                continue;
            }
            let n = length(dir);
            if n + 1 + ctx.file.len() >= state.maxpath {
                return Err(());
            }
            file.size = 0;
            append(file, dir, n);
            if needs_separator_ptr(dir, n, flags) {
                append(file, sep, 1);
            }
            append(file, ctx.file.as_ptr(), ctx.file.cstr_len());
            let base = file.size;
            let mut suffix = if ctx.tag != 0 {
                c"".as_ptr().cast_mut().cast()
            } else {
                (h.suffixes)()
            };
            loop {
                let url = reovim_path_with_url(file.data) != 0;
                if url
                    || ((h.exists)(file.data)
                        && (ctx.what == 2
                            || ((ctx.what == 1)
                                == crate::upcalls::reovim_upcall_l3_os_isdir(file.data))))
                {
                    let visited = visit_entry(
                        &mut ctx.file_lists[files_idx].visited,
                        file.data,
                        file.size,
                        Some(b""),
                        state,
                    );
                    if visited {
                        stack.index = i + 1;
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
                    + reovim_base::text::copy_option_part_cstr(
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

unsafe fn push_dirs(stack: &StackFrame, ctx: &mut Context, wild: &[u8], star: bool) {
    // SAFETY: Caller guarantees `stack.names[..stack.count]` are valid C strings.
    unsafe {
        let state = state_host();
        for i in stack.index..stack.count {
            let dir = *stack.names.add(i as usize);
            if star && (state.compare)(dir, stack.fixed.as_ptr()) == 0 {
                continue;
            }
            if crate::upcalls::reovim_upcall_l3_os_isdir(dir) {
                let dir_slice = core::slice::from_raw_parts(dir, length(dir));
                ctx.stack.push(StackFrame::new(
                    dir_slice,
                    wild,
                    stack.level - 1,
                    i32::from(star),
                ));
            }
        }
    }
}

unsafe fn process(
    stack: &mut StackFrame,
    ctx: &mut Context,
    file: &mut ApiString,
    flags: u32,
    h: &WalkCfg,
) -> Result<bool, ()> {
    // SAFETY: Caller provides valid `file` scratch buffer and live `WalkCfg`.
    unsafe {
        let state = state_host();
        let dirs_idx = ctx.dirs.expect("dirs list initialized");
        let seen = stack.names.is_null()
            && !visit_entry(
                &mut ctx.dir_lists[dirs_idx].visited,
                stack.fixed.as_ptr(),
                stack.fixed.len(),
                Some(stack.wild.as_bytes()),
                state,
            );
        if let Some(trace) = h.trace {
            trace(i32::from(!seen), stack.fixed.as_ptr(), stack.wild.as_ptr());
        }
        if seen || stack.level <= 0 {
            return Ok(false);
        }
        *file.data = 0;
        file.size = 0;
        let rest_off = children(stack, ctx, file, flags, h)?;
        if stack.stage == 0 {
            if rest_off >= stack.wild.len() {
                if check_names(stack, ctx, file, flags, h)? {
                    return Ok(true);
                }
            } else {
                push_dirs(stack, ctx, &stack.wild.as_bytes()[rest_off..], false);
            }
            stack.index = 0;
            stack.stage = 1;
        }
        if stack.wild.as_bytes().starts_with(b"**") {
            push_dirs(stack, ctx, stack.wild.as_bytes(), true);
        }
        Ok(false)
    }
}

pub unsafe fn reovim_file_search_next(ctx: *mut Context, flags: u32, h: &WalkCfg) -> *mut u8 {
    // SAFETY: Caller provides a nullable `Context` created by `reovim_file_search_init` and live `WalkCfg`.
    unsafe {
        if ctx.is_null() {
            return ptr::null_mut();
        }
        let ctx = &mut *ctx;
        let state = state_host();
        let sep = PATHSEPSTR.as_ptr();
        // Clearing all visited lists leaves the active headers empty. Recreate
        // them before the first access, including for a freshly reset context.
        if ctx.files.is_none() {
            ctx.files = Some(get_or_insert_list(
                ctx.file.as_ptr(),
                ctx.file.len(),
                &mut ctx.file_lists,
                state,
            ));
        }
        if ctx.dirs.is_none() {
            ctx.dirs = Some(get_or_insert_list(
                ctx.file.as_ptr(),
                ctx.file.len(),
                &mut ctx.dir_lists,
                state,
            ));
        }
        let mut file = ApiString {
            data: reovim_xmalloc(state.maxpath).cast(),
            size: 0,
        };
        let mut end = ctx.start.as_ref().map_or(0, CBytes::len);
        'upward: loop {
            loop {
                (h.breakcheck)();
                if h.interrupted.read_volatile() {
                    break;
                }
                let Some(mut stack) = ctx.stack.pop() else {
                    break;
                };
                match process(&mut stack, ctx, &mut file, flags, h) {
                    Ok(true) => {
                        ctx.stack.push(stack);
                        return file.data;
                    }
                    Ok(false) => {}
                    Err(()) => break 'upward,
                }
            }
            if h.interrupted.read_volatile() {
                break;
            }
            let (Some(start), Some(stops)) = (ctx.start.as_mut(), ctx.stops.as_deref()) else {
                break;
            };
            let plen = end + usize::from(end < start.len());
            if in_stoplist(start.as_ptr(), plen, stops, flags, state) {
                break;
            }
            while end > 0
                && end < start.len()
                && separator(i32::from(start.as_bytes()[end]), flags, false)
            {
                end -= 1;
            }
            while end > 0 && !separator(i32::from(start.as_bytes()[end - 1]), flags, false) {
                end -= 1;
            }
            start.truncate(end);
            if start.is_empty() {
                break;
            }
            end -= 1;
            if start.len() + 1 + ctx.fixed.len() >= state.maxpath {
                break;
            }
            file.size = 0;
            append(&mut file, start.as_ptr(), start.len());
            if needs_separator_ptr(start.as_ptr(), start.len(), flags) {
                append(&mut file, sep, 1);
            }
            append(&mut file, ctx.fixed.as_ptr(), ctx.fixed.len());
            let fixed_slice = core::slice::from_raw_parts(file.data, file.size);
            let wild_slice = ctx.wild.as_ref().map_or(&[][..], CBytes::as_bytes);
            ctx.stack
                .push(StackFrame::new(fixed_slice, wild_slice, ctx.level, 0));
        }
        reovim_xfree(file.data.cast());
        ptr::null_mut()
    }
}

// SAFETY: `WalkCfg` holds immutable static callbacks and global pointers.
unsafe impl Sync for WalkCfg {}
