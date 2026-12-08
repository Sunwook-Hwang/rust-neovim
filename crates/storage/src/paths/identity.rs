//! Path comparisons and rewrites that depend on filesystem identity.
use super::compare::reovim_path_fnamecmp;
use super::resolve::reovim_path_full_name;
use super::retired::{
    MAXPATHL, expand_env, os_closedir, os_fileid, os_scandir, os_scandir_next, path_link_id,
    utf8proc_grapheme_break_stateful,
};
use super::{BACKSLASH, UNIX, reovim_path_after_separator, reovim_path_next, separator};
use core::{
    ffi::{CStr, c_void},
    ptr, slice,
};
use reovim_base::grapheme::reovim_cluster_len;
use reovim_base::text::{case_compare::strcasecmp, length, reovim_text_strlcpy};

#[derive(Default, PartialEq)]
#[repr(C)]
pub struct FileId {
    inode: u64,
    device: u64,
}
type Stat = unsafe extern "C-unwind" fn(*const u8, *mut c_void) -> bool;
fn identity(name: &CStr, stat: Stat) -> Option<FileId> {
    let mut id = FileId::default();
    // SAFETY: `name` is a valid NUL-terminated CStr and `id` is a valid `FileId` out buffer.
    unsafe { stat(name.as_ptr().cast(), (&mut id as *mut FileId).cast()) }.then_some(id)
}
fn prefix_identity(name: &mut [u8], end: usize, stat: Stat) -> Option<FileId> {
    let saved = name[end];
    name[end] = 0;
    let cstr = CStr::from_bytes_until_nul(&name[..=end]).expect("prefix is NUL-terminated");
    let id = identity(cstr, stat);
    name[end] = saved;
    id
}

/// Classifies two optional filesystem identities into Neovim's `fullpathcmp` return codes:
/// `1` (same file), `2` (different files), `4` (neither exists, names differ),
/// `6` (only one exists), `7` (neither exists, normalized full names match).
#[inline]
fn classify_file_ids(
    a: Option<&FileId>,
    b: Option<&FileId>,
    check_name: bool,
    same_full_name: impl FnOnce() -> bool,
) -> i32 {
    match (a, b) {
        (Some(a), Some(b)) => {
            if a == b {
                1
            } else {
                2
            }
        }
        (None, None) => {
            if check_name && same_full_name() {
                7
            } else {
                4
            }
        }
        _ => 6,
    }
}

/// Returns the byte length of a Windows drive prefix (`X:`) when `BACKSLASH` is enabled.
#[inline]
fn drive_prefix_len(head: &[u8], flags: u32) -> usize {
    if flags & BACKSLASH != 0 && head.len() >= 2 && head[1] == b':' {
        2
    } else {
        0
    }
}

/// Removes `[from, to)` from a NUL-terminated buffer `buf[..=*end]`, shifting the trailing
/// bytes and NUL terminator left and updating `*end`.
#[inline]
fn remove_range(buf: &mut [u8], end: &mut usize, from: usize, to: usize) {
    buf.copy_within(to..=*end, from);
    *end -= to - from;
}

#[allow(clippy::too_many_arguments)]
pub unsafe extern "C" fn reovim_path_full_compare(
    a: *mut u8,
    b: *const u8,
    check_name: bool,
    expand: bool,
    expanded: *mut u8,
    full_a: *mut u8,
    full_b: *mut u8,
    flags: u32,
) -> i32 {
    // SAFETY: Caller passes valid NUL-terminated paths `a`, `b` and writable `MAXPATHL` scratch buffers.
    unsafe {
        if expand {
            expand_env(a, expanded, MAXPATHL as i32);
        } else {
            reovim_text_strlcpy(expanded, a, MAXPATHL);
        }
        let id_a = identity(CStr::from_ptr(expanded.cast()), os_fileid);
        let id_b = identity(CStr::from_ptr(b.cast()), os_fileid);
        classify_file_ids(id_a.as_ref(), id_b.as_ref(), check_name, || {
            reovim_path_full_name(expanded, full_a, MAXPATHL, false, flags);
            reovim_path_full_name(b, full_b, MAXPATHL, false, flags);
            reovim_path_fnamecmp(full_a, full_b, flags) == 0
        })
    }
}

pub unsafe extern "C" fn reovim_path_fix_case(
    name: *mut u8,
    candidate: *mut u8,
    directory: *mut c_void,
) {
    // SAFETY: Caller passes valid NUL-terminated `name`, writable `candidate[..=MAXPATHL]`, and an uninitialized `directory` handle buffer.
    unsafe {
        let Some(id) = identity(CStr::from_ptr(name.cast()), path_link_id) else {
            return;
        };
        let bytes = slice::from_raw_parts(name, length(name));
        let (offset, open) = if let Some(i) = bytes.iter().rposition(|&c| c == b'/') {
            *name.add(i) = 0;
            let open = os_scandir(directory, name);
            *name.add(i) = b'/';
            (i + 1, open)
        } else {
            (0, os_scandir(directory, c".".as_ptr().cast()))
        };
        if !open {
            return;
        }
        let tail = name.add(offset);
        let size = length(tail);
        let cap = MAXPATHL + 1;
        if offset < cap {
            loop {
                let entry = os_scandir_next(directory);
                if entry.is_null() {
                    break;
                }
                if strcasecmp(tail, entry) != 0 || length(entry) != size {
                    continue;
                }
                reovim_text_strlcpy(candidate, name, cap);
                reovim_text_strlcpy(candidate.add(offset), entry, cap - offset);
                if identity(CStr::from_ptr(candidate.cast()), path_link_id).as_ref() == Some(&id) {
                    ptr::copy_nonoverlapping(entry, tail, size + 1);
                    break;
                }
            }
        }
        os_closedir(directory);
    }
}

pub unsafe extern "C" fn reovim_path_simplify(
    name: *mut u8,
    flags: u32,
    _host: *const c_void,
) -> usize {
    // SAFETY: Caller passes a valid writable NUL-terminated path string `name`.
    unsafe {
        let arabic = crate::upcalls::arabic_shaping();
        let sep = |i| separator(i32::from(*name.add(i)), flags, false);
        let skip_separators = |mut i| {
            while sep(i) {
                i += reovim_cluster_len(
                    name.add(i),
                    0,
                    false,
                    utf8proc_grapheme_break_stateful,
                    arabic,
                ) as usize;
            }
            i
        };
        let mut end = length(name);
        let mut p = drive_prefix_len(slice::from_raw_parts(name, end), flags);
        let relative = !sep(p);
        while sep(p) {
            p += 1;
        }
        if flags & UNIX != 0 && p > 2 {
            let len = end + 1;
            remove_range(slice::from_raw_parts_mut(name, len), &mut end, 1, p);
            p = 1;
        }
        let start = p;
        let mut components = 0;
        let mut disabled = false;
        while *name.add(p) != 0 {
            let rest = name.add(p);
            if sep(p) {
                let len = end + 1;
                remove_range(slice::from_raw_parts_mut(name, len), &mut end, p, p + 1);
            } else if *rest == b'.' && (*rest.add(1) == 0 || sep(p + 1)) {
                let next = p + 1;
                if p == start && relative {
                    p = next + usize::from(*name.add(next) != 0);
                } else {
                    let tail = skip_separators(next);
                    if *name.add(next) == 0 && p > start {
                        p -= 1;
                    }
                    let len = end + 1;
                    remove_range(slice::from_raw_parts_mut(name, len), &mut end, p, tail);
                }
            } else if *rest == b'.' && *rest.add(1) == b'.' && (*rest.add(2) == 0 || sep(p + 2)) {
                let mut tail = skip_separators(p + 2);
                if components == 0 {
                    if p == start && !relative {
                        let len = end + 1;
                        remove_range(slice::from_raw_parts_mut(name, len), &mut end, p, tail);
                    } else {
                        if p == start + 2 && *name.add(start) == b'.' {
                            let len = end + 1;
                            remove_range(slice::from_raw_parts_mut(name, len), &mut end, p - 2, p);
                            tail -= 2;
                        }
                        p = tail;
                    }
                    continue;
                }
                // A combining mark can join the separator to its left during
                // backward traversal. Two counted components may then have
                // been removed together, leaving a parent at the path head.
                let mut strip = !disabled && p == start;
                if !disabled && p > start {
                    let existed = prefix_identity(
                        slice::from_raw_parts_mut(name, end + 1),
                        p - 1,
                        path_link_id,
                    )
                    .is_some();
                    p -= 1;
                    while p > start
                        && reovim_path_after_separator(name.add(start), name.add(p), flags) == 0
                    {
                        p -= 1;
                        p -= crate::upcalls::reovim_upcall_l3_utf_head_off(
                            name.add(start),
                            name.add(p),
                        ) as usize;
                    }
                    if !existed {
                        strip = true;
                    } else if let Some(parent) =
                        prefix_identity(slice::from_raw_parts_mut(name, end + 1), tail, os_fileid)
                    {
                        let stripped = if p == start && relative {
                            identity(c".", os_fileid)
                        } else {
                            prefix_identity(slice::from_raw_parts_mut(name, end + 1), p, os_fileid)
                        };
                        strip = stripped.as_ref() == Some(&parent);
                    } else {
                        disabled = true;
                    }
                }
                if !strip {
                    p = tail;
                    components = 0;
                    continue;
                }
                if p == start && relative && *name.add(tail - 1) == b'.' {
                    // Preserve the original returned end even when "dir/.." becomes ".".
                    *name.add(p) = b'.';
                    p += 1;
                    *name.add(p) = 0;
                } else {
                    if p > start && *name.add(tail - 1) == b'.' {
                        p -= 1;
                    }
                    let len = end + 1;
                    remove_range(slice::from_raw_parts_mut(name, len), &mut end, p, tail);
                }
                components -= 1;
            } else {
                components += 1;
                p = reovim_path_next(rest, flags).offset_from(name) as usize;
            }
        }
        end
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn remove_range_shifts_tail_and_nul_terminator() {
        let mut buf = *b"a//b/c\0";
        let mut end = 6;
        remove_range(&mut buf, &mut end, 1, 2);
        assert_eq!(end, 5);
        assert_eq!(&buf[..=end], b"a/b/c\0");

        remove_range(&mut buf, &mut end, 1, 5);
        assert_eq!(end, 1);
        assert_eq!(&buf[..=end], b"a\0");
    }

    #[test]
    fn classify_file_ids_covers_all_fullpathcmp_codes() {
        let a = FileId {
            inode: 1,
            device: 2,
        };
        let b = FileId {
            inode: 3,
            device: 2,
        };
        assert_eq!(classify_file_ids(Some(&a), Some(&a), false, || false), 1);
        assert_eq!(classify_file_ids(Some(&a), Some(&b), false, || false), 2);
        assert_eq!(classify_file_ids(Some(&a), None, true, || true), 6);
        assert_eq!(classify_file_ids(None, Some(&b), true, || true), 6);
        assert_eq!(classify_file_ids(None, None, false, || true), 4);
        assert_eq!(classify_file_ids(None, None, true, || false), 4);
        assert_eq!(classify_file_ids(None, None, true, || true), 7);
    }

    #[test]
    fn drive_prefix_len_checks_backslash_flag_and_colon() {
        assert_eq!(drive_prefix_len(b"C:\\foo", BACKSLASH), 2);
        assert_eq!(drive_prefix_len(b"C:/foo", UNIX), 0);
        assert_eq!(drive_prefix_len(b"C", BACKSLASH), 0);
        assert_eq!(drive_prefix_len(b"/tmp", BACKSLASH), 0);
    }
}
