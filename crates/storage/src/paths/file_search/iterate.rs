//! Resume a depth-first file search and ascend to each permitted parent directory.
use super::{
    CBytes, Context, PATHSEPSTR, StackFrame, init::needs_separator, isalpha, state::*, state_host,
};
use crate::paths::{
    reovim_path_abs_name, reovim_path_shorten, reovim_path_with_url, separator,
    wildcard::reovim_path_free_wild,
};
use core::{ffi::CStr, ptr};
use reovim_base::allocation::reovim_xmemdupz;
use reovim_base::text::length;

/// Bounded, always NUL-terminated path scratch buffer replacing raw `ApiString` (`xmalloc`/`xfree`).
struct PathScratch {
    buf: Vec<u8>,
    size: usize,
    maxpath: usize,
}

impl PathScratch {
    fn new(maxpath: usize) -> Self {
        let cap = maxpath.max(1);
        Self {
            buf: vec![0u8; cap],
            size: 0,
            maxpath: cap,
        }
    }

    #[inline]
    fn clear(&mut self) {
        self.size = 0;
        self.buf[0] = 0;
    }

    #[inline]
    fn len(&self) -> usize {
        self.size
    }

    #[inline]
    fn as_bytes(&self) -> &[u8] {
        &self.buf[..self.size]
    }

    #[inline]
    fn as_ptr(&self) -> *const u8 {
        self.buf.as_ptr()
    }

    #[inline]
    fn as_mut_ptr(&mut self) -> *mut u8 {
        self.buf.as_mut_ptr()
    }

    #[inline]
    fn as_c_str(&self) -> &CStr {
        CStr::from_bytes_until_nul(&self.buf[..=self.size])
            .expect("PathScratch is always NUL-terminated")
    }

    fn append_bytes(&mut self, bytes: &[u8]) {
        debug_assert!(self.size + bytes.len() < self.maxpath);
        let end = self.size + bytes.len();
        self.buf[self.size..end].copy_from_slice(bytes);
        self.buf[end] = 0;
        self.size = end;
    }

    fn push_byte(&mut self, byte: u8) -> bool {
        if self.size + 1 >= self.maxpath {
            return false;
        }
        self.buf[self.size] = byte;
        self.size += 1;
        self.buf[self.size] = 0;
        true
    }

    fn trim_prefix(&mut self, offset: usize) {
        debug_assert!(offset <= self.size);
        self.buf.copy_within(offset..=self.size, 0);
        self.size -= offset;
    }

    fn set_len(&mut self, new_len: usize) {
        debug_assert!(new_len < self.maxpath);
        self.size = new_len;
        self.buf[self.size] = 0;
    }
}

/// Computes the new length of `path` after stripping one trailing directory component for upward search.
fn parent_dir_end(bytes: &[u8], mut end: usize, flags: u32) -> usize {
    while end > 0 && end < bytes.len() && separator(i32::from(bytes[end]), flags, false) {
        end -= 1;
    }
    while end > 0 && !separator(i32::from(bytes[end - 1]), flags, false) {
        end -= 1;
    }
    end
}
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

fn children(
    stack: &mut StackFrame,
    ctx: &Context,
    file: &mut PathScratch,
    flags: u32,
    h: &WalkCfg,
) -> Result<usize, ()> {
    // SAFETY: `file` is a valid NUL-terminated `PathScratch` of `maxpath` bytes and `h` holds live `WalkCfg` callbacks.
    unsafe {
        let state = state_host();
        let sep = PATHSEPSTR[0];
        let cap = state.maxpath;
        if stack.names.is_some() {
            return Ok(stack.wild.len());
        }
        if !reovim_path_abs_name(stack.fixed.as_ptr(), flags)
            && let Some(start) = ctx.start.as_ref()
        {
            if start.len() + 1 >= cap {
                return Err(());
            }
            file.append_bytes(start.as_bytes());
            if needs_separator(start.as_bytes(), flags) {
                file.append_bytes(&[sep]);
            }
        }
        if file.len() + stack.fixed.len() + 1 >= cap {
            return Err(());
        }
        file.append_bytes(stack.fixed.as_bytes());
        if needs_separator(stack.fixed.as_bytes(), flags) {
            file.append_bytes(&[sep]);
        }
        let mut wild_off = 0usize;
        let mut extra_path = ptr::null_mut();
        if !stack.wild.is_empty() {
            if stack.wild.as_bytes().starts_with(b"**") && stack.wild.len() >= 3 {
                let depth = stack.wild.as_bytes()[2];
                // The restrict byte is plain C char, including its signedness.
                if depth != 0 && (!h.signed_char || (depth as i8) > 0) {
                    stack.wild.as_mut_bytes()[2] = depth - 1;
                    if !file.push_byte(b'*') {
                        return Err(());
                    }
                }
                if stack.wild.as_bytes()[2] == 0 {
                    stack.wild.remove_prefix(3);
                } else {
                    wild_off = 3;
                }
                if stack.empty_star == 0 {
                    stack.empty_star = 1;
                    extra_path = stack.fixed.as_mut_ptr();
                }
            }
            let wild_bytes = stack.wild.as_bytes();
            while wild_off < wild_bytes.len()
                && !separator(i32::from(wild_bytes[wild_off]), flags, false)
            {
                if !file.push_byte(wild_bytes[wild_off]) {
                    return Err(());
                }
                wild_off += 1;
            }
            if wild_off < wild_bytes.len()
                && separator(i32::from(wild_bytes[wild_off]), flags, false)
            {
                wild_off += 1;
            }
        }
        if reovim_path_with_url(file.as_ptr()) != 0 {
            stack.names = Some(vec![CBytes::from_bytes(file.as_bytes())]);
        } else {
            let mut paths = [file.as_mut_ptr(), extra_path];
            let mut raw_count = 0i32;
            let mut raw_names = ptr::null_mut();
            (h.expand)(
                if paths[1].is_null() { 1 } else { 2 },
                paths.as_mut_ptr(),
                &raw mut raw_count,
                &raw mut raw_names,
                1 | 8 | 0x20 | 0x400,
            );
            stack.names = if raw_names.is_null() {
                None
            } else {
                let count = raw_count.max(0) as usize;
                let mut owned = Vec::with_capacity(count);
                for i in 0..count {
                    let p = *raw_names.add(i);
                    owned.push(CBytes::from_bytes(core::slice::from_raw_parts(
                        p,
                        length(p),
                    )));
                }
                reovim_path_free_wild(raw_count, raw_names);
                Some(owned)
            };
        }
        stack.index = 0;
        stack.stage = 0;
        Ok(wild_off)
    }
}

fn check_names(
    stack: &mut StackFrame,
    ctx: &mut Context,
    file: &mut PathScratch,
    flags: u32,
    h: &WalkCfg,
) -> Result<bool, ()> {
    // SAFETY: `ctx.files` is initialized, `file` is NUL-terminated, and `h` holds live `WalkCfg` callbacks.
    unsafe {
        let state = state_host();
        let sep = PATHSEPSTR[0];
        let files_idx = ctx.files.expect("files list initialized");
        let Some(names) = stack.names.as_deref() else {
            return Ok(false);
        };
        for (i, dir) in names.iter().enumerate().skip(stack.index) {
            if reovim_path_with_url(dir.as_ptr()) == 0
                && !crate::upcalls::reovim_upcall_l3_os_isdir(dir.as_ptr())
            {
                continue;
            }
            let n = dir.len();
            if n + 1 + ctx.file.len() >= state.maxpath {
                return Err(());
            }
            file.clear();
            file.append_bytes(dir.as_bytes());
            if needs_separator(dir.as_bytes(), flags) {
                file.append_bytes(&[sep]);
            }
            file.append_bytes(&ctx.file.as_bytes()[..ctx.file.cstr_len()]);
            let base = file.len();
            let mut suffix = if ctx.tag != 0 {
                c"".as_ptr().cast_mut().cast()
            } else {
                (h.suffixes)()
            };
            loop {
                let url = reovim_path_with_url(file.as_ptr()) != 0;
                if url
                    || ((h.exists)(file.as_ptr())
                        && (ctx.what == 2
                            || ((ctx.what == 1)
                                == crate::upcalls::reovim_upcall_l3_os_isdir(file.as_ptr()))))
                {
                    let visited = visit_entry(
                        &mut ctx.file_lists[files_idx].visited,
                        file.as_c_str(),
                        Some(b""),
                        state,
                    );
                    if visited {
                        stack.index = i + 1;
                        if !url {
                            let new_len = (h.simplify)(file.as_mut_ptr());
                            file.set_len(new_len);
                        }
                        let mut dir_buf = vec![0u8; state.maxpath];
                        if crate::upcalls::reovim_upcall_l2_path_os_dirname(
                            dir_buf.as_mut_ptr(),
                            state.maxpath,
                        ) != 0
                        {
                            let short = reovim_path_shorten(
                                file.as_mut_ptr(),
                                dir_buf.as_mut_ptr(),
                                flags,
                                isalpha,
                                state.compare_n,
                            );
                            if !short.is_null() {
                                let offset = short.offset_from(file.as_ptr()) as usize;
                                file.trim_prefix(offset);
                            }
                        }
                        if let Some(trace) = h.trace {
                            trace(3, file.as_ptr(), ptr::null());
                        }
                        return Ok(true);
                    }
                    if let Some(trace) = h.trace {
                        trace(2, file.as_ptr(), ptr::null());
                    }
                }
                if *suffix == 0 {
                    break;
                }
                let added = reovim_base::text::copy_option_part_cstr(
                    &mut suffix,
                    file.as_mut_ptr().add(base),
                    state.maxpath - base,
                    c",".as_ptr().cast_mut().cast(),
                );
                file.set_len(base + added);
            }
        }
        Ok(false)
    }
}

fn push_dirs(stack: &StackFrame, ctx: &mut Context, wild: &[u8], star: bool) {
    // SAFETY: Main-thread directory probing via `state_host()` and `os_isdir`.
    unsafe {
        let state = state_host();
        let Some(names) = stack.names.as_deref() else {
            return;
        };
        for dir in names.iter().skip(stack.index) {
            if star && (state.compare)(dir.as_ptr(), stack.fixed.as_ptr()) == 0 {
                continue;
            }
            if crate::upcalls::reovim_upcall_l3_os_isdir(dir.as_ptr()) {
                ctx.stack.push(StackFrame::new(
                    dir.as_bytes(),
                    wild,
                    stack.level - 1,
                    i32::from(star),
                ));
            }
        }
    }
}

fn process(
    stack: &mut StackFrame,
    ctx: &mut Context,
    file: &mut PathScratch,
    flags: u32,
    h: &WalkCfg,
) -> Result<bool, ()> {
    // SAFETY: `file` is a valid `PathScratch` buffer and `h` holds live `WalkCfg` callbacks.
    unsafe {
        let state = state_host();
        let dirs_idx = ctx.dirs.expect("dirs list initialized");
        let seen = stack.names.is_none()
            && !visit_entry(
                &mut ctx.dir_lists[dirs_idx].visited,
                stack.fixed.as_c_str(),
                Some(stack.wild.as_bytes()),
                state,
            );
        if let Some(trace) = h.trace {
            trace(i32::from(!seen), stack.fixed.as_ptr(), stack.wild.as_ptr());
        }
        if seen || stack.level <= 0 {
            return Ok(false);
        }
        file.clear();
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
        let sep = PATHSEPSTR[0];
        // Clearing all visited lists leaves the active headers empty. Recreate
        // them before the first access, including for a freshly reset context.
        if ctx.files.is_none() {
            ctx.files = Some(get_or_insert_list(
                Some(ctx.file.as_c_str()),
                ctx.file.len(),
                &mut ctx.file_lists,
                state,
            ));
        }
        if ctx.dirs.is_none() {
            ctx.dirs = Some(get_or_insert_list(
                Some(ctx.file.as_c_str()),
                ctx.file.len(),
                &mut ctx.dir_lists,
                state,
            ));
        }
        let mut file = PathScratch::new(state.maxpath);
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
                        return reovim_xmemdupz(file.as_ptr().cast(), file.len()).cast();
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
            if in_stoplist(start, plen, stops, flags, state) {
                break;
            }
            end = parent_dir_end(start.as_bytes(), end, flags);
            start.truncate(end);
            if start.is_empty() {
                break;
            }
            end -= 1;
            if start.len() + 1 + ctx.fixed.len() >= state.maxpath {
                break;
            }
            file.clear();
            file.append_bytes(start.as_bytes());
            if needs_separator(start.as_bytes(), flags) {
                file.append_bytes(&[sep]);
            }
            file.append_bytes(ctx.fixed.as_bytes());
            let wild_slice = ctx.wild.as_ref().map_or(&[][..], CBytes::as_bytes);
            ctx.stack
                .push(StackFrame::new(file.as_bytes(), wild_slice, ctx.level, 0));
        }
        ptr::null_mut()
    }
}

// SAFETY: `WalkCfg` holds immutable static callbacks and global pointers.
unsafe impl Sync for WalkCfg {}

#[cfg(test)]
mod tests {
    use super::{PathScratch, parent_dir_end};
    use crate::paths::{BACKSLASH, UNIX};

    #[test]
    fn path_scratch_appends_trims_and_bounds_checks() {
        let mut s = PathScratch::new(10);
        s.append_bytes(b"abc");
        assert_eq!(s.as_bytes(), b"abc");
        assert!(s.push_byte(b'/'));
        assert_eq!(s.as_bytes(), b"abc/");
        s.trim_prefix(2);
        assert_eq!(s.as_bytes(), b"c/");
        s.clear();
        assert_eq!(s.as_bytes(), b"");
    }

    #[test]
    fn parent_dir_end_strips_one_component_and_trailing_seps() {
        assert_eq!(parent_dir_end(b"/a/b/c", 6, UNIX), 5);
        assert_eq!(parent_dir_end(b"/a/b/", 4, UNIX), 3);
        assert_eq!(parent_dir_end(b"a\\b\\c", 5, BACKSLASH), 4);
        assert_eq!(parent_dir_end(b"plain", 5, UNIX), 0);
    }
}
