//! Resume a depth-first file search and ascend to each permitted parent directory.
use super::{CBytes, Context, MAX_PATH, PATHSEPSTR, StackFrame, init::needs_separator, state::*};
use crate::paths::{
    compare::fnamecmp_cstr,
    expand::expand_wildcards,
    identity::simplify,
    is_abs_name_bytes,
    retired::{PLATFORM, os_dirname, os_isdir, os_path_exists, path_breakcheck},
    search::offset_in_directory,
    separator, with_url_bytes,
};
use core::ffi::CStr;
use reovim_base::text::{copy_option_part_bytes, skip_to_option_part_offset};
use reovim_base::typed_refs::buf;
use std::ffi::CString;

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
/// A copy of 'suffixesadd' of the current buffer.
pub(super) fn suffixes_to_add() -> Vec<u8> {
    reovim_base::live_state::current_buffer().map_or_else(Vec::new, |buffer| {
        buffer.read_cstr_bytes(buf::SUFFIXESADD).to_vec()
    })
}

fn children(
    stack: &mut StackFrame,
    ctx: &Context,
    file: &mut PathScratch,
    flags: u32,
) -> Result<usize, ()> {
    let sep = PATHSEPSTR[0];
    let cap = MAX_PATH;
    if stack.names.is_some() {
        return Ok(stack.wild.len());
    }
    if !is_abs_name_bytes(stack.fixed.as_bytes(), flags)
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
    let mut below_start = false;
    if !stack.wild.is_empty() {
        if stack.wild.as_bytes().starts_with(b"**") && stack.wild.len() >= 3 {
            let depth = stack.wild.as_bytes()[2];
            // The restrict byte is plain C char, including its signedness.
            if depth != 0 && (core::ffi::c_char::MIN == 0 || (depth as i8) > 0) {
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
                below_start = true;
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
        if wild_off < wild_bytes.len() && separator(i32::from(wild_bytes[wild_off]), flags, false) {
            wild_off += 1;
        }
    }
    if with_url_bytes(file.as_bytes()) != 0 {
        stack.names = Some(vec![CBytes::from_bytes(file.as_bytes())]);
    } else {
        let paths = [file.as_c_str(), stack.fixed.as_c_str()];
        let paths = if below_start { &paths[..] } else { &paths[..1] };
        stack.names = expand_wildcards(paths, 1 | 8 | 0x20 | 0x400, PLATFORM).map(|found| {
            found
                .names()
                .map(|name| CBytes::from_bytes(name.to_bytes()))
                .collect()
        });
    }
    stack.index = 0;
    stack.stage = 0;
    Ok(wild_off)
}

fn check_names(
    stack: &mut StackFrame,
    ctx: &mut Context,
    file: &mut PathScratch,
    flags: u32,
) -> Result<bool, ()> {
    let sep = PATHSEPSTR[0];
    let files_idx = ctx.files.expect("files list initialized");
    let Some(names) = stack.names.as_deref() else {
        return Ok(false);
    };
    let suffixes = if ctx.tag {
        Vec::new()
    } else {
        suffixes_to_add()
    };
    for (i, dir) in names.iter().enumerate().skip(stack.index) {
        if with_url_bytes(dir.as_bytes()) == 0 && !os_isdir(dir.as_c_str()) {
            continue;
        }
        let n = dir.len();
        if n + 1 + ctx.file.len() >= MAX_PATH {
            return Err(());
        }
        file.clear();
        file.append_bytes(dir.as_bytes());
        if needs_separator(dir.as_bytes(), flags) {
            file.append_bytes(&[sep]);
        }
        file.append_bytes(&ctx.file.as_bytes()[..ctx.file.cstr_len()]);
        let base = file.len();
        let mut suf_off = 0usize;
        loop {
            let url = with_url_bytes(file.as_bytes()) != 0;
            if (url
                || (os_path_exists(file.as_c_str())
                    && (ctx.what == 2 || ((ctx.what == 1) == os_isdir(file.as_c_str())))))
                && visit_entry(
                    &mut ctx.file_lists[files_idx].visited,
                    file.as_c_str(),
                    Some(b""),
                )
            {
                stack.index = i + 1;
                if !url {
                    let new_len = simplify(&mut file.buf, flags);
                    file.set_len(new_len);
                }
                let mut dir_buf = vec![0u8; MAX_PATH];
                if let Ok(dir) = os_dirname(&mut dir_buf)
                    && let Some(start) = offset_in_directory(file.as_c_str(), dir, flags)
                {
                    file.trim_prefix(start);
                }
                return Ok(true);
            }
            if suf_off >= suffixes.len() {
                break;
            }
            let (added, consumed) =
                copy_option_part_bytes(&suffixes[suf_off..], b",", &mut file.buf[base..]);
            let skip = skip_to_option_part_offset(&suffixes[suf_off + consumed..]);
            suf_off += consumed + skip;
            file.set_len(base + added);
        }
    }
    Ok(false)
}

fn push_dirs(stack: &StackFrame, ctx: &mut Context, wild: &[u8], star: bool) {
    let Some(names) = stack.names.as_deref() else {
        return;
    };
    for dir in names.iter().skip(stack.index) {
        if star && fnamecmp_cstr(dir.as_c_str(), stack.fixed.as_c_str(), PLATFORM) == 0 {
            continue;
        }
        if os_isdir(dir.as_c_str()) {
            ctx.stack.push(StackFrame::new(
                dir.as_bytes(),
                wild,
                stack.level - 1,
                i32::from(star),
            ));
        }
    }
}

fn process(
    stack: &mut StackFrame,
    ctx: &mut Context,
    file: &mut PathScratch,
    flags: u32,
) -> Result<bool, ()> {
    let dirs_idx = ctx.dirs.expect("dirs list initialized");
    let seen = stack.names.is_none()
        && !visit_entry(
            &mut ctx.dir_lists[dirs_idx].visited,
            stack.fixed.as_c_str(),
            Some(stack.wild.as_bytes()),
        );
    if seen || stack.level <= 0 {
        return Ok(false);
    }
    file.clear();
    let rest_off = children(stack, ctx, file, flags)?;
    if stack.stage == 0 {
        if rest_off >= stack.wild.len() {
            if check_names(stack, ctx, file, flags)? {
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

impl Context {
    /// The next match, simplified and relative to the current directory; `None` when there is none.
    pub fn next(&mut self, flags: u32) -> Option<CString> {
        let ctx = self;
        let sep = PATHSEPSTR[0];
        // Clearing all visited lists leaves the active headers empty. Recreate
        // them before the first access, including for a freshly reset context.
        if ctx.files.is_none() {
            ctx.files = Some(get_or_insert_list(ctx.file.as_c_str(), &mut ctx.file_lists));
        }
        if ctx.dirs.is_none() {
            ctx.dirs = Some(get_or_insert_list(ctx.file.as_c_str(), &mut ctx.dir_lists));
        }
        let mut file = PathScratch::new(MAX_PATH);
        let mut end = ctx.start.as_ref().map_or(0, CBytes::len);
        'upward: loop {
            loop {
                path_breakcheck();
                if reovim_base::editor_globals::got_int() {
                    break;
                }
                let Some(mut stack) = ctx.stack.pop() else {
                    break;
                };
                match process(&mut stack, ctx, &mut file, flags) {
                    Ok(true) => {
                        ctx.stack.push(stack);
                        return Some(file.as_c_str().to_owned());
                    }
                    Ok(false) => {}
                    Err(()) => break 'upward,
                }
            }
            if reovim_base::editor_globals::got_int() {
                break;
            }
            let (Some(start), Some(stops)) = (ctx.start.as_mut(), ctx.stops.as_deref()) else {
                break;
            };
            let plen = end + usize::from(end < start.len());
            if in_stoplist(start, plen, stops, flags) {
                break;
            }
            end = parent_dir_end(start.as_bytes(), end, flags);
            start.truncate(end);
            if start.is_empty() {
                break;
            }
            end -= 1;
            if start.len() + 1 + ctx.fixed.len() >= MAX_PATH {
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
        None
    }
}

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
