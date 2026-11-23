//! Path comparisons and rewrites that depend on filesystem identity.
use super::compare::{CompareHost, reovim_path_fnamecmp};
use super::resolve::{ResolveHost, reovim_path_full_name};
use super::{BACKSLASH, UNIX, reovim_path_after_separator, reovim_path_next, separator};
use crate::grapheme::{Break, reovim_cluster_len};
use crate::text::{case_compare::strcasecmp, length, reovim_text_strlcpy};
use crate::value::mbyte::{MbyteHost, reovim_utf_head_off};
use core::{ffi::c_void, ptr, slice};

#[derive(Default, PartialEq)]
#[repr(C)]
pub(super) struct FileId {
    inode: u64,
    device: u64,
}
type Stat = unsafe extern "C" fn(*const u8, *mut FileId) -> bool;
#[repr(C)]
pub(super) struct IdentityHost {
    pub(super) resolve: *const ResolveHost,
    pub(super) mbyte: *const MbyteHost,
    pub(super) breaks: Break,
    pub(super) stat: Stat,
    pub(super) lstat: Stat,
    pub(super) expand: unsafe extern "C" fn(*mut u8, *mut u8, i32) -> usize,
    pub(super) compare: *const CompareHost,
    pub(super) scan: unsafe extern "C" fn(*mut c_void, *const u8) -> bool,
    pub(super) next: unsafe extern "C" fn(*mut c_void) -> *const u8,
    pub(super) close: unsafe extern "C" fn(*mut c_void),
}
unsafe fn identity(name: *const u8, stat: Stat) -> Option<FileId> {
    let mut id = FileId::default();
    unsafe { stat(name, &mut id) }.then_some(id)
}
unsafe fn prefix_identity(name: *mut u8, end: usize, stat: Stat) -> Option<FileId> {
    unsafe {
        let saved = *name.add(end);
        *name.add(end) = 0;
        let id = identity(name, stat);
        *name.add(end) = saved;
        id
    }
}

pub(super) unsafe extern "C" fn reovim_path_full_compare(
    a: *mut u8,
    b: *const u8,
    check_name: bool,
    expand: bool,
    expanded: *mut u8,
    full_a: *mut u8,
    full_b: *mut u8,
    flags: u32,
    host: &IdentityHost,
) -> i32 {
    unsafe {
        let resolve = &*host.resolve;
        if expand {
            (host.expand)(a, expanded, resolve.maxpath as i32);
        } else {
            reovim_text_strlcpy(expanded, a, resolve.maxpath);
        }
        match (identity(expanded, host.stat), identity(b, host.stat)) {
            (Some(a), Some(b)) => {
                if a == b {
                    1
                } else {
                    2
                }
            }
            (None, None) => {
                if check_name {
                    reovim_path_full_name(expanded, full_a, resolve.maxpath, false, flags, resolve);
                    reovim_path_full_name(b, full_b, resolve.maxpath, false, flags, resolve);
                    if reovim_path_fnamecmp(full_a, full_b, flags, &*host.compare) == 0 {
                        return 7;
                    }
                }
                4
            }
            _ => 6,
        }
    }
}

pub(super) unsafe extern "C" fn reovim_path_fix_case(
    name: *mut u8,
    candidate: *mut u8,
    directory: *mut c_void,
    host: &IdentityHost,
) {
    unsafe {
        let Some(id) = identity(name, host.lstat) else {
            return;
        };
        let bytes = slice::from_raw_parts(name, length(name));
        let (offset, open) = if let Some(i) = bytes.iter().rposition(|&c| c == b'/') {
            *name.add(i) = 0;
            let open = (host.scan)(directory, name);
            *name.add(i) = b'/';
            (i + 1, open)
        } else {
            (0, (host.scan)(directory, c".".as_ptr().cast()))
        };
        if !open {
            return;
        }
        let tail = name.add(offset);
        let size = length(tail);
        let cap = (*host.resolve).maxpath + 1;
        if offset < cap {
            loop {
                let entry = (host.next)(directory);
                if entry.is_null() {
                    break;
                }
                if strcasecmp(tail, entry) != 0 || length(entry) != size {
                    continue;
                }
                reovim_text_strlcpy(candidate, name, cap);
                reovim_text_strlcpy(candidate.add(offset), entry, cap - offset);
                if identity(candidate, host.lstat).as_ref() == Some(&id) {
                    ptr::copy_nonoverlapping(entry, tail, size + 1);
                    break;
                }
            }
        }
        (host.close)(directory);
    }
}

// Remove [from, to), including moving the existing terminator.
unsafe fn remove(name: *mut u8, end: &mut usize, from: usize, to: usize) {
    unsafe { ptr::copy(name.add(to), name.add(from), *end - to + 1) };
    *end -= to - from;
}

#[unsafe(no_mangle)]
pub(super) unsafe extern "C" fn reovim_path_simplify(
    name: *mut u8,
    flags: u32,
    host: &IdentityHost,
) -> usize {
    unsafe {
        let mb = &*host.mbyte;
        let arabic = *mb.arabic != 0 && *mb.bidi == 0;
        let sep = |i| separator(i32::from(*name.add(i)), flags, false);
        let skip_separators = |mut i| {
            while sep(i) {
                i += reovim_cluster_len(name.add(i), 0, false, host.breaks, arabic) as usize;
            }
            i
        };
        let mut end = length(name);
        let mut p = if flags & BACKSLASH != 0 && end >= 2 && *name.add(1) == b':' {
            2
        } else {
            0
        };
        let relative = !sep(p);
        while sep(p) {
            p += 1;
        }
        if flags & UNIX != 0 && p > 2 {
            remove(name, &mut end, 1, p);
            p = 1;
        }
        let start = p;
        let mut components = 0;
        let mut disabled = false;
        while *name.add(p) != 0 {
            let rest = name.add(p);
            if sep(p) {
                remove(name, &mut end, p, p + 1);
            } else if *rest == b'.' && (*rest.add(1) == 0 || sep(p + 1)) {
                let next = p + 1;
                if p == start && relative {
                    p = next + usize::from(*name.add(next) != 0);
                } else {
                    let tail = skip_separators(next);
                    if *name.add(next) == 0 && p > start {
                        p -= 1;
                    }
                    remove(name, &mut end, p, tail);
                }
            } else if *rest == b'.' && *rest.add(1) == b'.' && (*rest.add(2) == 0 || sep(p + 2)) {
                let mut tail = skip_separators(p + 2);
                if components == 0 {
                    if p == start && !relative {
                        remove(name, &mut end, p, tail);
                    } else {
                        if p == start + 2 && *name.add(start) == b'.' {
                            remove(name, &mut end, p - 2, p);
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
                    let existed = prefix_identity(name, p - 1, host.lstat).is_some();
                    p -= 1;
                    while p > start
                        && reovim_path_after_separator(name.add(start), name.add(p), flags) == 0
                    {
                        p -= 1;
                        p -= reovim_utf_head_off(name.add(start), name.add(p), mb) as usize;
                    }
                    if !existed {
                        strip = true;
                    } else if let Some(parent) = prefix_identity(name, tail, host.stat) {
                        let stripped = if p == start && relative {
                            identity(c".".as_ptr().cast(), host.stat)
                        } else {
                            prefix_identity(name, p, host.stat)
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
                    remove(name, &mut end, p, tail);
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
