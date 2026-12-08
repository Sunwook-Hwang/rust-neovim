//! Remove duplicate search results and shorten each match against the others.
use super::compare::reovim_path_fnamencmp;
use super::directory::reovim_path_directory_end;
use super::retired::{
    MAXPATHL, PATHSEP_STR, isalpha, os_dirname, path_breakcheck, utf8proc_grapheme_break_stateful,
};
use super::search::{
    reovim_path_cutoff, reovim_path_expand_option, reovim_path_previous_separator,
    reovim_path_unique,
};
use super::{Compare, absolute, reovim_path_shorten, separator};
use core::{
    mem::{MaybeUninit, size_of},
    ptr,
};
use reovim_base::allocation::{reovim_xfree, reovim_xmalloc};
use reovim_base::garray::{
    GArray, reovim_ga_clear_strings, reovim_ga_init, reovim_ga_remove_duplicate_strings,
};
use reovim_base::text::length;

fn build_prefixed_pattern(pattern: &[u8]) -> Vec<u8> {
    let mut out = Vec::with_capacity(pattern.len() + 2);
    out.push(b'*');
    out.extend_from_slice(pattern);
    out.push(0);
    out
}

pub unsafe extern "C-unwind" fn reovim_path_uniquefy(
    gap: *mut GArray,
    pattern: *const u8,
    option: *mut u8,
    platform: u32,
    buffer_file: unsafe extern "C" fn() -> *const u8,
    cmp: Compare,
) {
    unsafe {
        let names = (*gap).data.cast::<*mut u8>();
        reovim_ga_remove_duplicate_strings(gap);
        let mut dirs = MaybeUninit::<GArray>::uninit();
        reovim_ga_init(dirs.as_mut_ptr(), size_of::<*mut u8>() as i32, 1);
        let mut dirs = dirs.assume_init();
        let pattern_bytes = core::ffi::CStr::from_ptr(pattern.cast()).to_bytes();
        let prefixed = build_prefixed_pattern(pattern_bytes);
        let regex_pattern =
            crate::fileio_patterns::translate(prefixed.as_ptr(), ptr::null(), ptr::null_mut(), 0);
        if regex_pattern.is_null() {
            return;
        }
        let prog = crate::upcalls::reovim_upcall_l3_vim_regcomp(regex_pattern, 3);
        reovim_xfree(regex_pattern.cast());
        if prog.is_null() {
            return;
        }
        let mut cwd_buf = vec![0u8; MAXPATHL];
        let cwd = cwd_buf.as_mut_ptr();
        os_dirname(cwd, MAXPATHL);
        reovim_path_expand_option(
            cwd,
            option,
            &mut dirs,
            buffer_file(),
            platform,
            isalpha,
            core::ptr::null(),
        );
        let count = (*gap).len as usize;
        let mut current: Vec<Option<Vec<u8>>> = vec![None; count];
        let mut sort = false;
        for (i, current_slot) in current.iter_mut().enumerate() {
            if (crate::startup::globals_retired::got_int
                .get()
                .cast_const()
                .cast::<bool>())
            .read_volatile()
            {
                break;
            }
            let path = *names.add(i);
            let arabic = crate::upcalls::arabic_shaping();
            let dir_len =
                reovim_path_directory_end(path, platform, utf8proc_grapheme_break_stateful, arabic)
                    .offset_from(path) as usize;
            let size = length(path);
            if reovim_path_fnamencmp(cwd, path, dir_len, platform) == 0
                && dir_len < MAXPATHL
                && cwd_buf[dir_len] == 0
            {
                let mut saved = Vec::with_capacity(size + 1);
                saved.extend_from_slice(core::slice::from_raw_parts(path, size));
                saved.push(0);
                *current_slot = Some(saved);
            }
            let cutoff = reovim_path_cutoff(
                path,
                &dirs,
                platform,
                utf8proc_grapheme_break_stateful,
                arabic,
            );
            let recursive_pattern = *pattern == b'*'
                && *pattern.add(1) == b'*'
                && separator((*pattern.add(2)).into(), platform, true);
            if recursive_pattern
                && !cutoff.is_null()
                && crate::upcalls::reovim_upcall_l2_path_regexec_ic(prog, true, cutoff)
                && reovim_path_unique(cutoff, &*gap, i as i32, platform)
            {
                ptr::copy(cutoff, path, length(cutoff) + 1);
                sort = true;
            } else if size > 0 {
                let mut sep = path.add(size - 1);
                while reovim_path_previous_separator(path, &mut sep, platform, core::ptr::null())
                    != 0
                {
                    let name = sep.add(1);
                    if crate::upcalls::reovim_upcall_l2_path_regexec_ic(prog, true, name)
                        && reovim_path_unique(name, &*gap, i as i32, platform)
                        && !cutoff.is_null()
                        && name >= cutoff
                    {
                        ptr::copy(name, path, length(name) + 1);
                        sort = true;
                        break;
                    }
                }
            }
            if absolute(path, platform) {
                let short = reovim_path_shorten(path, cwd, platform, isalpha, cmp);
                if !short.is_null() && short > path.add(1) {
                    let size = length(short).min(MAXPATHL - 3);
                    ptr::copy(short, path.add(2), size);
                    *path = b'.';
                    *path.add(1) = *PATHSEP_STR;
                    *path.add(size + 2) = 0;
                }
            }
            path_breakcheck();
        }

        // A previous shortening can change whether a later basename is unique.
        for (i, slot) in current.iter_mut().enumerate() {
            if (crate::startup::globals_retired::got_int
                .get()
                .cast_const()
                .cast::<bool>())
            .read_volatile()
            {
                break;
            }
            let Some(saved) = slot.as_mut() else {
                continue;
            };
            let path = saved.as_mut_ptr();
            let mut short = reovim_path_shorten(path, cwd, platform, isalpha, cmp);
            if short.is_null() {
                short = path;
            }
            let size = length(short);
            if reovim_path_unique(short, &*gap, i as i32, platform) {
                ptr::copy_nonoverlapping(short, *names.add(i), size + 1);
                continue;
            }
            let relative = reovim_xmalloc(size + 3).cast::<u8>();
            *relative = b'.';
            *relative.add(1) = *PATHSEP_STR;
            ptr::copy_nonoverlapping(short, relative.add(2), size + 1);
            reovim_xfree((*names.add(i)).cast());
            *names.add(i) = relative;
            sort = true;
            path_breakcheck();
        }
        reovim_ga_clear_strings(&mut dirs);
        crate::upcalls::reovim_upcall_l3_regex_free_program(prog);
        if sort {
            reovim_ga_remove_duplicate_strings(gap);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn build_prefixed_pattern_prepends_star_and_nul() {
        assert_eq!(build_prefixed_pattern(b"foo.rs"), b"*foo.rs\0");
        assert_eq!(build_prefixed_pattern(b""), b"*\0");
    }
}
