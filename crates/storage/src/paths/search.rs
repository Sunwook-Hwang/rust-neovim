//! Expand search directories and find the shortest distinguishing path suffix.
use super::compare::reovim_path_fnamecmp;
use super::identity::reovim_path_simplify;
use super::retired::{MAXPATHL, PATHSEP_STR, os_dirname};
use super::{Alpha, Compare, WINDOWS, absolute, reovim_path_shorten, separator, tail, with_url};
use core::{ptr, slice};
use reovim_base::allocation::{reovim_xfree, reovim_xmalloc, reovim_xmemdupz};
use reovim_base::garray::{GArray, grow};
use reovim_base::grapheme::{Break, reovim_cluster_len};
use reovim_base::text::length;

pub use super::reovim_path_head_length;

pub unsafe extern "C" fn reovim_path_previous_separator(
    base: *mut u8,
    position: *mut *mut u8,
    flags: u32,
    _mbyte: *const core::ffi::c_void,
) -> i32 {
    // SAFETY: Caller provides valid NUL-terminated path `base` and `position` within `base`.
    unsafe {
        let mut p = *position;
        let sep = |p: *mut u8| separator(i32::from(*p), flags, false);
        if p > base && sep(p) {
            p = p.sub(1);
        }
        while p > base && !sep(p) {
            p = p.sub(1);
            p = p.sub(crate::upcalls::reovim_upcall_l2_ml_utf_head_off(base, p) as usize);
        }
        *position = p;
        i32::from(p > base)
    }
}

pub unsafe extern "C" fn reovim_path_unique(
    candidate: *const u8,
    paths: &GArray,
    index: i32,
    flags: u32,
) -> bool {
    // SAFETY: Caller provides valid NUL-terminated `candidate` and `GArray` of NUL-terminated path strings.
    unsafe {
        let size = length(candidate);
        for i in 0..paths.len {
            if i == index {
                continue;
            }
            let other = *paths.data.cast::<*const u8>().add(i as usize);
            let Some(start) = length(other).checked_sub(size) else {
                continue;
            };
            let suffix = other.add(start);
            if reovim_path_fnamecmp(candidate, suffix, flags) == 0
                && (start == 0 || separator(i32::from(*suffix.sub(1)), flags, false))
            {
                return false;
            }
        }
        true
    }
}

/// Returns the length of the longest common prefix of `name` and `directory`,
/// treating `/` and `\` as equal on Windows.
fn common_prefix_len(name: &[u8], directory: &[u8], flags: u32) -> usize {
    let sep = |c: u8| separator(i32::from(c), flags, false);
    name.iter()
        .zip(directory.iter())
        .take_while(|&(&a, &b)| a == b || (flags & WINDOWS != 0 && sep(a) && sep(b)))
        .count()
}

pub unsafe extern "C" fn reovim_path_cutoff(
    name: *mut u8,
    dirs: &GArray,
    flags: u32,
    breaks: Break,
    arabic: bool,
) -> *mut u8 {
    // SAFETY: Caller provides valid NUL-terminated `name` and `GArray` of NUL-terminated directory strings.
    unsafe {
        let sep = |c: u8| separator(i32::from(c), flags, false);
        let name_bytes = slice::from_raw_parts(name, length(name));
        let mut longest = 0;
        for i in 0..dirs.len {
            let directory = *dirs.data.cast::<*const u8>().add(i as usize);
            let dir_bytes = slice::from_raw_parts(directory, length(directory));
            longest = longest.max(common_prefix_len(name_bytes, dir_bytes, flags));
        }
        if longest == 0 {
            return ptr::null_mut();
        }
        let mut p = name.add(longest);
        while sep(*p) {
            p = p.add(reovim_cluster_len(p, 0, false, breaks, arabic) as usize);
        }
        p
    }
}

pub unsafe extern "C" fn reovim_path_try_shorten(
    path: *mut u8,
    flags: u32,
    alpha: Alpha,
    compare: Compare,
) -> *mut u8 {
    // SAFETY: Caller provides valid NUL-terminated `path` and valid callback pointers.
    unsafe {
        let dir = reovim_xmalloc(MAXPATHL).cast();
        let mut result = path;
        if os_dirname(dir, MAXPATHL) != 0 {
            let suffix = reovim_path_shorten(path, dir, flags, alpha, compare);
            if !suffix.is_null() && *suffix != 0 {
                result = suffix;
            }
        }
        reovim_xfree(dir.cast());
        result
    }
}

#[allow(clippy::too_many_arguments)]
#[derive(Debug, PartialEq, Eq)]
enum PathOptionAction {
    Skip,
    RelativeToFile { suffix_offset: Option<usize> },
    UseCwd,
    Absolute,
    RelativeToCwd,
}

fn classify_path_option_part(
    part: &[u8],
    flags: u32,
    has_url: bool,
    is_absolute: bool,
) -> PathOptionAction {
    if part.contains(&b'`') {
        return PathOptionAction::Skip;
    }
    if part.first() == Some(&b'.') {
        if part.len() == 1 {
            return PathOptionAction::RelativeToFile {
                suffix_offset: None,
            };
        }
        if separator(i32::from(part[1]), flags, false) {
            return PathOptionAction::RelativeToFile {
                suffix_offset: Some(2),
            };
        }
    }
    if part.is_empty() {
        return PathOptionAction::UseCwd;
    }
    if has_url {
        return PathOptionAction::Skip;
    }
    if is_absolute {
        return PathOptionAction::Absolute;
    }
    PathOptionAction::RelativeToCwd
}

fn apply_path_option_action(
    buf: &mut [u8],
    size: usize,
    action: PathOptionAction,
    cwd: &[u8],
    file_prefix: Option<&[u8]>,
    pathsep: u8,
) -> Option<(usize, bool)> {
    let cap = buf.len();
    match action {
        PathOptionAction::Skip => None,
        PathOptionAction::RelativeToFile { suffix_offset } => {
            let prefix = file_prefix?;
            if prefix.len() + size >= cap {
                return None;
            }
            let new_len = match suffix_offset {
                None => {
                    buf[..prefix.len()].copy_from_slice(prefix);
                    buf[prefix.len()] = 0;
                    prefix.len()
                }
                Some(off) => {
                    let tail_len = size - off;
                    buf.copy_within(off..size + 1, prefix.len());
                    buf[..prefix.len()].copy_from_slice(prefix);
                    prefix.len() + tail_len
                }
            };
            Some((new_len, true))
        }
        PathOptionAction::UseCwd => {
            if cwd.len() >= cap {
                return None;
            }
            buf[..cwd.len()].copy_from_slice(cwd);
            buf[cwd.len()] = 0;
            Some((cwd.len(), false))
        }
        PathOptionAction::Absolute => Some((size, false)),
        PathOptionAction::RelativeToCwd => {
            if cwd.len() + size + 3 > cap {
                return None;
            }
            buf.copy_within(0..size + 1, cwd.len() + 1);
            buf[..cwd.len()].copy_from_slice(cwd);
            buf[cwd.len()] = pathsep;
            Some((cwd.len() + 1 + size, true))
        }
    }
}

pub unsafe extern "C" fn reovim_path_expand_option(
    cwd: *const u8,
    mut option: *mut u8,
    dirs: *mut GArray,
    file: *const u8,
    flags: u32,
    alpha: Alpha,
    _options: *const core::ffi::c_void,
) {
    // SAFETY: Caller provides valid NUL-terminated `cwd`, `option`, optional `file`, and live `GArray` `dirs`.
    unsafe {
        let cap = MAXPATHL;
        let buf = reovim_xmalloc(cap).cast::<u8>();
        let cwd_slice = core::slice::from_raw_parts(cwd, length(cwd));
        let file_prefix = if file.is_null() {
            None
        } else {
            let prefix_len = tail(file, flags, alpha).offset_from(file) as usize;
            Some(core::slice::from_raw_parts(file, prefix_len))
        };
        while *option != 0 {
            let mut size = crate::upcalls::reovim_upcall_l2_pat_copy_option_part(
                &mut option,
                buf,
                cap,
                c" ,".as_ptr().cast_mut().cast(),
            );
            let buf_slice = core::slice::from_raw_parts_mut(buf, cap);
            let part = &buf_slice[..size];
            let action =
                classify_path_option_part(part, flags, with_url(buf) != 0, absolute(buf, flags));
            let Some((next_size, needs_simplify)) = apply_path_option_action(
                buf_slice,
                size,
                action,
                cwd_slice,
                file_prefix,
                *PATHSEP_STR,
            ) else {
                continue;
            };
            size = if needs_simplify {
                reovim_path_simplify(buf, flags, ptr::null())
            } else {
                next_size
            };
            grow(dirs, 1);
            let entry = reovim_xmemdupz(buf.cast(), size).cast::<u8>();
            *(*dirs).data.cast::<*mut u8>().add((*dirs).len as usize) = entry;
            (*dirs).len += 1;
        }
        reovim_xfree(buf.cast());
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn classify_and_apply_path_option_parts() {
        assert_eq!(
            classify_path_option_part(b"`cmd`", 1, false, false),
            PathOptionAction::Skip
        );
        assert_eq!(
            classify_path_option_part(b".", 1, false, false),
            PathOptionAction::RelativeToFile {
                suffix_offset: None
            }
        );
        assert_eq!(
            classify_path_option_part(b"./sub", 1, false, false),
            PathOptionAction::RelativeToFile {
                suffix_offset: Some(2)
            }
        );
        assert_eq!(
            classify_path_option_part(b"", 1, false, false),
            PathOptionAction::UseCwd
        );
        assert_eq!(
            classify_path_option_part(b"http://a", 1, true, false),
            PathOptionAction::Skip
        );
        assert_eq!(
            classify_path_option_part(b"/abs", 1, false, true),
            PathOptionAction::Absolute
        );
        assert_eq!(
            classify_path_option_part(b"rel/dir", 1, false, false),
            PathOptionAction::RelativeToCwd
        );

        let mut buf = [0u8; 64];
        buf[..5].copy_from_slice(b"./sub");
        let (len, simplify) = apply_path_option_action(
            &mut buf,
            5,
            PathOptionAction::RelativeToFile {
                suffix_offset: Some(2),
            },
            b"/cwd",
            Some(b"/proj/"),
            b'/',
        )
        .unwrap();
        assert!(simplify);
        assert_eq!(&buf[..len], b"/proj/sub");

        let mut buf2 = [0u8; 64];
        buf2[..3].copy_from_slice(b"src");
        let (len2, simplify2) = apply_path_option_action(
            &mut buf2,
            3,
            PathOptionAction::RelativeToCwd,
            b"/work",
            None,
            b'/',
        )
        .unwrap();
        assert!(simplify2);
        assert_eq!(&buf2[..len2], b"/work/src");
    }
}
