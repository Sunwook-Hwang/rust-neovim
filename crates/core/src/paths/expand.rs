//! Wildcard entry points, result ordering and executable-path discovery.
use super::absolute;
use super::compare::reovim_path_match_suffix;
use super::resolve::reovim_path_save_full_name;
use super::retired::{
    MAXPATHL, PATHSEP_STR, globpath, isalpha, os_can_exe, os_dirname, reovim_allocation_host,
    reovim_array_host, reovim_file_pattern_host, reovim_filename_host, reovim_native_path_host,
};
use super::search::reovim_path_expand_option;
use crate::allocation::{reovim_xfree, reovim_xmalloc};
use crate::command::filename::reovim_eval_filename;
use crate::garray::{GArray, reovim_ga_clear_strings, reovim_ga_concat_strings, reovim_ga_init};
use crate::text::{length, reovim_text_strlcat, reovim_text_strlcpy};
use crate::text_unicode::equals;
use crate::value::expression::text::reovim_concat_str;
use core::{
    ffi::c_char,
    mem::{MaybeUninit, size_of},
    ptr, slice,
};

const EW_KEEPALL: i32 = 0x10;
const K_OPT_WILDIGNORE: i32 = 349;
const K_OPT_SUFFIXES: i32 = 295;

#[inline]
unsafe fn option_str(opt_idx: i32) -> *mut u8 {
    unsafe {
        let opt = ((*crate::host_tables::option()).option)(opt_idx);
        let varp = *(opt
            .cast::<u8>()
            .add((*crate::host_tables::option()).option_var)
            .cast::<*const *mut u8>());
        *varp
    }
}

#[inline]
unsafe fn wildignore() -> *mut u8 {
    unsafe { option_str(K_OPT_WILDIGNORE) }
}

#[inline]
unsafe fn suffixes() -> *mut u8 {
    unsafe { option_str(K_OPT_SUFFIXES) }
}

#[allow(clippy::too_many_arguments)]
pub(super) unsafe extern "C-unwind" fn reovim_path_expand_in(
    gap: *mut GArray,
    pattern: *mut u8,
    expand: i32,
    platform: u32,
    local: *mut u8,
    global: *mut u8,
    cdpath: *mut u8,
    file: *const u8,
) -> i32 {
    unsafe {
        let alloc = &raw const reovim_allocation_host;
        let arrays = &raw const reovim_array_host;
        let cd = expand & 0x20000 != 0; // EW_CDPATH
        let option = if cd {
            cdpath
        } else if *local == 0 {
            global
        } else {
            local
        };
        let cwd = reovim_xmalloc(MAXPATHL, alloc).cast();
        os_dirname(cwd, MAXPATHL);
        let mut dirs = MaybeUninit::<GArray>::uninit();
        reovim_ga_init(arrays, dirs.as_mut_ptr(), size_of::<*mut u8>() as i32, 1);
        let mut dirs = dirs.assume_init();
        reovim_path_expand_option(
            cwd,
            option,
            &mut dirs,
            file,
            platform,
            isalpha,
            crate::host_tables::option(),
            arrays,
        );
        reovim_xfree(cwd.cast(), alloc);
        if dirs.len == 0 {
            return 0;
        }
        let paths = reovim_ga_concat_strings(arrays, &dirs, c",".as_ptr().cast());
        reovim_ga_clear_strings(arrays, &mut dirs);
        let mut glob_flags = 0;
        if expand & 0x100 != 0 {
            glob_flags |= 0x100;
        } // EW_ICASE to WILD_ICASE
        if expand & 0x08 != 0 {
            glob_flags |= 0x10;
        } // EW_ADDSLASH to WILD_ADD_SLASH
        globpath(paths, pattern, gap, glob_flags, cd);
        reovim_xfree(paths.cast(), alloc);
        (*gap).len
    }
}

pub(super) unsafe extern "C-unwind" fn reovim_path_expand_wildcards(
    count: i32,
    patterns: *mut *mut u8,
    num_files: *mut i32,
    files: *mut *mut *mut u8,
    expand: i32,
    platform: u32,
) -> i32 {
    unsafe {
        let alloc = &raw const reovim_allocation_host;
        let ok =
            reovim_native_path_host.gen_expand_wildcards(count, patterns, num_files, files, expand);
        if ok == 0 || expand & EW_KEEPALL != 0 {
            return ok;
        }
        let wig = wildignore();
        if *wig != 0 {
            let scratch = reovim_xmalloc(MAXPATHL, alloc).cast::<u8>();
            let mut i = 0;
            while i < *num_files {
                let slot = (*files).add(i as usize);
                let full = reovim_path_save_full_name(*slot, false, platform);
                if reovim_file_pattern_host.matches_list(wig, *slot, full, scratch, MAXPATHL) {
                    reovim_xfree((*slot).cast(), alloc);
                    *num_files -= 1;
                    ptr::copy(slot.add(1), slot, (*num_files - i) as usize);
                } else {
                    i += 1;
                }
                reovim_xfree(full.cast(), alloc);
            }
            reovim_xfree(scratch.cast(), alloc);
        }
        if *num_files > 1
            && !((&raw const crate::startup::globals_retired::got_int).cast::<bool>())
                .read_volatile()
        {
            let mut primary = 0;
            let su = suffixes();
            for i in 0..*num_files as usize {
                let name = *(*files).add(i);
                if !reovim_path_match_suffix(name, su, platform) {
                    let dest = (*files).add(primary);
                    ptr::copy(dest, dest.add(1), i - primary);
                    *dest = name;
                    primary += 1;
                }
            }
        }
        if *num_files == 0 {
            reovim_xfree((*files).cast(), alloc);
            *files = ptr::null_mut();
            return 0;
        }
        ok
    }
}

pub(super) unsafe extern "C-unwind" fn reovim_path_expand_eval(
    pattern: *mut *mut u8,
    num_files: *mut i32,
    files: *mut *mut *mut u8,
    expand: i32,
    platform: u32,
) -> i32 {
    unsafe {
        let alloc = &raw const reovim_allocation_host;
        let mut p = *pattern;
        let filename = matches!(*p, b'%' | b'#');
        let mut evaluated = ptr::null_mut();
        let mut star = false;
        if filename || *p == b'<' {
            let mut used = 0;
            let mut ignored = ptr::null();
            (*(&raw mut crate::startup::globals_retired::emsg_off).cast::<i32>()) += 1;
            evaluated = reovim_eval_filename(
                p,
                p,
                &mut used,
                ptr::null_mut(),
                &mut ignored,
                ptr::null_mut(),
                true,
                &raw const reovim_filename_host,
            );
            (*(&raw mut crate::startup::globals_retired::emsg_off).cast::<i32>()) -= 1;
            if !evaluated.is_null() {
                star = equals(p.add(used), b"*");
                p = reovim_concat_str(
                    &raw const crate::value::expression::text::retired::reovim_text_host,
                    evaluated,
                    p.add(used),
                );
            }
        }
        let mut ok = if p.is_null() {
            0
        } else {
            reovim_path_expand_wildcards(1, &mut p, num_files, files, expand, platform)
        };
        if !evaluated.is_null() {
            if *num_files == 0 && filename && star {
                *files = reovim_xmalloc(size_of::<*mut u8>(), alloc).cast();
                **files = evaluated;
                evaluated = ptr::null_mut();
                *num_files = 1;
                ok = 1;
            }
            reovim_xfree(p.cast(), alloc);
            reovim_xfree(evaluated.cast(), alloc);
        }
        ok
    }
}

#[allow(clippy::too_many_arguments)]
pub(super) unsafe extern "C" fn reovim_path_guess_executable(
    name: *const u8,
    buf: *mut u8,
    cap: usize,
    scratch: *mut u8,
    scratch_cap: usize,
    delim: c_char,
    platform: u32,
    getenv: unsafe extern "C" fn(*const u8) -> *mut u8,
) {
    unsafe {
        let alloc = &raw const reovim_allocation_host;
        let paths = getenv(c"PATH".as_ptr().cast());
        if !paths.is_null() && !absolute(name, platform) && cap != 0 {
            let bytes = slice::from_raw_parts(name, length(name));
            if bytes.first() == Some(&b'.') || bytes.contains(&*PATHSEP_STR) {
                let cwd = reovim_xmalloc(MAXPATHL, alloc).cast();
                if os_dirname(cwd, MAXPATHL) == 0 {
                    *cwd = 0;
                }
                reovim_text_strlcpy(buf, cwd, cap);
                reovim_xfree(cwd.cast(), alloc);
                reovim_text_strlcat(buf, PATHSEP_STR, cap);
                reovim_text_strlcat(buf, name, cap);
                reovim_xfree(paths.cast(), alloc);
                return;
            }
            for dir in slice::from_raw_parts(paths, length(paths)).split(|&c| c == delim as u8) {
                if dir.is_empty() {
                    break;
                }
                if dir.len() >= scratch_cap {
                    continue;
                }
                ptr::copy_nonoverlapping(dir.as_ptr(), scratch, dir.len());
                *scratch.add(dir.len()) = 0;
                reovim_text_strlcat(scratch, PATHSEP_STR, scratch_cap);
                reovim_text_strlcat(scratch, name, scratch_cap);
                if os_can_exe(scratch, ptr::null_mut(), false) {
                    reovim_text_strlcpy(buf, scratch, cap);
                    reovim_xfree(paths.cast(), alloc);
                    return;
                }
            }
        }
        reovim_text_strlcpy(buf, name, cap);
        reovim_xfree(paths.cast(), alloc);
    }
}
