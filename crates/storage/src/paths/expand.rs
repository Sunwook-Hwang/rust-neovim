//! Wildcard entry points, result ordering and executable-path discovery.
use super::compare::reovim_path_match_suffix;
use super::identity::reovim_path_simplify;
use super::resolve::save_full_name_bytes;
use super::retired::{MAXPATHL, PATHSEP_BYTE, globpath, os_can_exe, os_dirname};
use super::search::expand_option;
use super::{BACKSLASH, is_absolute_bytes};
use crate::upcalls::reovim_upcall_l4e_eval_filename as reovim_eval_filename;
use core::{ffi::CStr, mem::size_of, ptr, slice};
use reovim_base::allocation::{reovim_xfree, reovim_xmalloc};
use reovim_base::found_names::FoundNames;
use reovim_base::garray::GArray;
use reovim_base::text::strlcpy_bytes;
use reovim_base::text_unicode::equals;
use std::ffi::CString;

const EW_KEEPALL: i32 = 0x10;

/// Maps `EW_*` expand flags to `WILD_*` globpath flags.
#[inline]
fn glob_flags_from_expand(expand: i32) -> i32 {
    let mut glob_flags = 0;
    if expand & 0x100 != 0 {
        glob_flags |= 0x100; // EW_ICASE -> WILD_ICASE
    }
    if expand & 0x08 != 0 {
        glob_flags |= 0x10; // EW_ADDSLASH -> WILD_ADD_SLASH
    }
    glob_flags
}

#[allow(clippy::too_many_arguments)]
pub(super) fn reovim_path_expand_in(
    gap: &mut GArray,
    pattern: &CStr,
    expand: i32,
    platform: u32,
    local: &[u8],
    global: &[u8],
    cdpath: &[u8],
    file: Option<&[u8]>,
) -> i32 {
    let cd = expand & 0x20000 != 0; // EW_CDPATH
    let option_bytes = if cd {
        cdpath
    } else if local.is_empty() {
        global
    } else {
        local
    };
    let mut cwd = vec![0u8; MAXPATHL];
    let cwd = os_dirname(&mut cwd).unwrap_or_else(|why| why);
    // SAFETY: `reovim_path_simplify` operates on a NUL-terminated scratch buffer, and `globpath`
    // receives valid NUL-terminated `paths`/`pattern` pointers and a live `GArray`.
    unsafe {
        let dirs = expand_option(
            cwd.to_bytes(),
            option_bytes,
            file,
            platform,
            PATHSEP_BYTE,
            |b| b.is_ascii_alphabetic(),
            |buf| reovim_path_simplify(buf.as_mut_ptr(), platform, ptr::null()),
        );
        if dirs.is_empty() {
            return 0;
        }
        let total_len: usize = dirs.iter().map(|d| d.len()).sum::<usize>() + dirs.len() - 1;
        let mut paths = Vec::with_capacity(total_len + 1);
        for (i, d) in dirs.iter().enumerate() {
            if i > 0 {
                paths.push(b',');
            }
            paths.extend_from_slice(d.as_bytes());
        }
        let glob_flags = glob_flags_from_expand(expand);
        let mut found = FoundNames::default();
        globpath(&paths, pattern.to_bytes(), &mut found, glob_flags, cd);
        reovim_base::garray::reovim_ga_grow(gap, found.len() as i32);
        for name in found.names() {
            let copy = reovim_base::allocation::reovim_xstrdup(name.as_ptr().cast());
            gap.data.cast::<*mut u8>().add(gap.len as usize).write(copy);
            gap.len += 1;
        }
    }
    gap.len
}

pub unsafe extern "C-unwind" fn reovim_path_expand_wildcards(
    count: i32,
    patterns: *mut *mut u8,
    num_files: *mut i32,
    files: *mut *mut *mut u8,
    expand: i32,
    platform: u32,
) -> i32 {
    // SAFETY: Caller provides `patterns[..count]` and valid out pointers `num_files`, `files`.
    unsafe {
        let ok = super::generate::reovim_path_generate(
            count,
            patterns,
            num_files,
            files,
            expand,
            super::retired::PLATFORM,
        );
        if ok == 0 || expand & EW_KEEPALL != 0 {
            return ok;
        }
        let wildignore = reovim_base::option_values::WILDIGNORE.read();
        if !wildignore.is_empty() {
            let mut scratch = vec![0u8; MAXPATHL];
            let mut i = 0;
            while i < *num_files {
                let slot = (*files).add(i as usize);
                let mut full =
                    save_full_name_bytes(CStr::from_ptr((*slot).cast()), false, platform);
                if crate::fileio_patterns::matches_list(
                    wildignore.as_ptr().cast_mut().cast(),
                    *slot,
                    full.as_mut_ptr(),
                    scratch.as_mut_ptr(),
                    MAXPATHL,
                ) {
                    reovim_xfree((*slot).cast());
                    *num_files -= 1;
                    ptr::copy(slot.add(1), slot, (*num_files - i) as usize);
                } else {
                    i += 1;
                }
            }
        }
        if *num_files > 1 && !reovim_base::editor_globals::got_int() {
            let mut primary = 0;
            let suffixes = reovim_base::option_values::SUFFIXES.read();
            let list = slice::from_raw_parts_mut(*files, *num_files as usize);
            for i in 0..list.len() {
                if !reovim_path_match_suffix(list[i], suffixes.as_ptr().cast_mut().cast(), platform)
                {
                    list[primary..=i].rotate_right(1);
                    primary += 1;
                }
            }
        }
        if *num_files == 0 {
            reovim_xfree((*files).cast());
            *files = ptr::null_mut();
            return 0;
        }
        ok
    }
}

pub unsafe extern "C-unwind" fn reovim_path_expand_eval(
    pattern: *mut *mut u8,
    num_files: *mut i32,
    files: *mut *mut *mut u8,
    expand: i32,
    platform: u32,
) -> i32 {
    // SAFETY: Caller provides valid `pattern` pointer and out pointers `num_files`, `files`.
    unsafe {
        let mut p = *pattern;
        let filename = matches!(*p, b'%' | b'#');
        let mut evaluated = ptr::null_mut();
        let mut star = false;
        if filename || *p == b'<' {
            let mut used = 0;
            let mut ignored = ptr::null();
            reovim_base::editor_globals::add_emsg_off(1);
            evaluated = reovim_eval_filename(
                p,
                p,
                &mut used,
                ptr::null_mut(),
                &mut ignored,
                ptr::null_mut(),
                true,
            );
            reovim_base::editor_globals::add_emsg_off(-1);
            if !evaluated.is_null() {
                star = equals(p.add(used), b"*");
                p = reovim_base::text::concat_str_cstr(evaluated, p.add(used));
            }
        }
        let mut ok = if p.is_null() {
            0
        } else {
            reovim_path_expand_wildcards(1, &mut p, num_files, files, expand, platform)
        };
        if !evaluated.is_null() {
            if *num_files == 0 && filename && star {
                *files = reovim_xmalloc(size_of::<*mut u8>()).cast();
                **files = evaluated;
                evaluated = ptr::null_mut();
                *num_files = 1;
                ok = 1;
            }
            reovim_xfree(p.cast());
            reovim_xfree(evaluated.cast());
        }
        ok
    }
}

/// Writes to `buf` where the program `name` is likely to be: below the current directory when it has a
/// directory of its own, else in one of the directories `paths`, which `delim` separates. An absolute
/// name and one that is not found stay as they are.
pub fn guess_executable(
    name: &CStr,
    buf: &mut [u8],
    paths: Option<&[u8]>,
    delim: u8,
    platform: u32,
) {
    let bytes = name.to_bytes();
    let sep = if platform & BACKSLASH != 0 {
        b'\\'
    } else {
        b'/'
    };
    let below = |dir: &[u8]| [dir, &[sep], bytes].concat();
    let found = paths
        .filter(|_| !is_absolute_bytes(bytes, platform))
        .and_then(|paths| {
            if bytes.first() == Some(&b'.') || bytes.contains(&sep) {
                let mut cwd = vec![0u8; MAXPATHL];
                return Some(below(os_dirname(&mut cwd).unwrap_or(c"").to_bytes()));
            }
            paths
                .split(|&c| c == delim)
                .take_while(|dir| !dir.is_empty())
                .filter(|dir| dir.len() < MAXPATHL)
                .map(below)
                .find(|path| {
                    CString::new(path.as_slice()).is_ok_and(|path| os_can_exe(&path, false))
                })
        });
    strlcpy_bytes(buf, found.as_deref().unwrap_or(bytes));
}
