//! Wildcard entry points, result ordering and executable-path discovery.
use super::absolute;
use super::compare::reovim_path_match_suffix;
use super::resolve::reovim_path_save_full_name;
use super::retired::{MAXPATHL, PATHSEP_STR, globpath, isalpha, os_can_exe, os_dirname};
use super::search::reovim_path_expand_option;
use crate::upcalls::reovim_upcall_l4e_eval_filename as reovim_eval_filename;
use core::{
    ffi::c_char,
    mem::{MaybeUninit, size_of},
    ptr, slice,
};
use reovim_base::allocation::{reovim_xfree, reovim_xmalloc};
use reovim_base::garray::{
    GArray, reovim_ga_clear_strings, reovim_ga_concat_strings, reovim_ga_init,
};
use reovim_base::text::{length, reovim_text_strlcat, reovim_text_strlcpy};
use reovim_base::text_unicode::equals;

const EW_KEEPALL: i32 = 0x10;
const K_OPT_WILDIGNORE: i32 = 1;
const K_OPT_SUFFIXES: i32 = 2;

#[inline]
pub(super) unsafe fn option_str(opt_idx: i32) -> *mut u8 {
    // SAFETY: `reovim_upcall_l2_path_option_var` returns a valid pointer to the string option slot.
    unsafe { *(crate::upcalls::reovim_upcall_l2_path_option_var(opt_idx).cast::<*mut u8>()) }
}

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
pub unsafe extern "C-unwind" fn reovim_path_expand_in(
    gap: *mut GArray,
    pattern: *mut u8,
    expand: i32,
    platform: u32,
    local: *mut u8,
    global: *mut u8,
    cdpath: *mut u8,
    file: *const u8,
) -> i32 {
    // SAFETY: Caller provides a valid `GArray`, NUL-terminated pattern/options/file paths.
    unsafe {
        let cd = expand & 0x20000 != 0; // EW_CDPATH
        let option = if cd {
            cdpath
        } else if *local == 0 {
            global
        } else {
            local
        };
        let cwd = reovim_xmalloc(MAXPATHL).cast();
        os_dirname(cwd, MAXPATHL);
        let mut dirs = MaybeUninit::<GArray>::uninit();
        reovim_ga_init(dirs.as_mut_ptr(), size_of::<*mut u8>() as i32, 1);
        let mut dirs = dirs.assume_init();
        reovim_path_expand_option(
            cwd,
            option,
            &mut dirs,
            file,
            platform,
            isalpha,
            core::ptr::null(),
        );
        reovim_xfree(cwd.cast());
        if dirs.len == 0 {
            return 0;
        }
        let paths = reovim_ga_concat_strings(&dirs, c",".as_ptr().cast());
        reovim_ga_clear_strings(&mut dirs);
        let glob_flags = glob_flags_from_expand(expand);
        globpath(paths, pattern, gap, glob_flags, cd);
        reovim_xfree(paths.cast());
        (*gap).len
    }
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
        let wig = option_str(K_OPT_WILDIGNORE);
        if *wig != 0 {
            let scratch = reovim_xmalloc(MAXPATHL).cast::<u8>();
            let mut i = 0;
            while i < *num_files {
                let slot = (*files).add(i as usize);
                let full = reovim_path_save_full_name(*slot, false, platform);
                if crate::fileio_patterns::matches_list(wig, *slot, full, scratch, MAXPATHL) {
                    reovim_xfree((*slot).cast());
                    *num_files -= 1;
                    ptr::copy(slot.add(1), slot, (*num_files - i) as usize);
                } else {
                    i += 1;
                }
                reovim_xfree(full.cast());
            }
            reovim_xfree(scratch.cast());
        }
        if *num_files > 1
            && !(crate::startup::globals_retired::got_int
                .get()
                .cast_const()
                .cast::<bool>())
            .read_volatile()
        {
            let mut primary = 0;
            let su = option_str(K_OPT_SUFFIXES);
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
            (*crate::upcalls::reovim_upcall_l2_path_emsg_off_ptr()) += 1;
            evaluated = reovim_eval_filename(
                p,
                p,
                &mut used,
                ptr::null_mut(),
                &mut ignored,
                ptr::null_mut(),
                true,
            );
            (*crate::upcalls::reovim_upcall_l2_path_emsg_off_ptr()) -= 1;
            if !evaluated.is_null() {
                star = equals(p.add(used), b"*");
                p = crate::upcalls::reovim_upcall_l4e_t_concat_str(evaluated, p.add(used));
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

#[allow(clippy::too_many_arguments)]
pub unsafe extern "C" fn reovim_path_guess_executable(
    name: *const u8,
    buf: *mut u8,
    cap: usize,
    scratch: *mut u8,
    scratch_cap: usize,
    delim: c_char,
    platform: u32,
    getenv: unsafe extern "C" fn(*const u8) -> *mut u8,
) {
    // SAFETY: Caller provides NUL-terminated `name`, writable `buf[..cap]`, `scratch[..scratch_cap]`, and valid `getenv`.
    unsafe {
        let paths = getenv(c"PATH".as_ptr().cast());
        if !paths.is_null() && !absolute(name, platform) && cap != 0 {
            let bytes = slice::from_raw_parts(name, length(name));
            if bytes.first() == Some(&b'.') || bytes.contains(&*PATHSEP_STR) {
                let cwd = reovim_xmalloc(MAXPATHL).cast();
                if os_dirname(cwd, MAXPATHL) == 0 {
                    *cwd = 0;
                }
                reovim_text_strlcpy(buf, cwd, cap);
                reovim_xfree(cwd.cast());
                reovim_text_strlcat(buf, PATHSEP_STR, cap);
                reovim_text_strlcat(buf, name, cap);
                reovim_xfree(paths.cast());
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
                    reovim_xfree(paths.cast());
                    return;
                }
            }
        }
        reovim_text_strlcpy(buf, name, cap);
        reovim_xfree(paths.cast());
    }
}
