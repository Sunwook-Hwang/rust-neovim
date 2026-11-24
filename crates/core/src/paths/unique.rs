//! Remove duplicate search results and shorten each match against the others.
use super::compare::reovim_path_fnamencmp;
use super::directory::reovim_path_directory_end;
use super::retired::{
    MAXPATHL, PATHSEP_STR, isalpha, os_dirname, path_breakcheck, reovim_allocation_host,
    reovim_array_host, reovim_file_pattern_host, utf8proc_grapheme_break_stateful,
};
use super::search::{
    reovim_path_cutoff, reovim_path_expand_option, reovim_path_previous_separator,
    reovim_path_unique,
};
use super::{Compare, absolute, reovim_path_shorten, separator};
use crate::allocation::{reovim_xcalloc, reovim_xfree, reovim_xmalloc, reovim_xmemdupz};
use crate::garray::{
    GArray, reovim_ga_clear_strings, reovim_ga_init, reovim_ga_remove_duplicate_strings,
};
use crate::regex::{Match, reovim_vim_regcomp, reovim_vim_regexec_string};
use crate::text::length;
use core::{
    mem::{MaybeUninit, size_of},
    ptr,
};

pub(super) unsafe extern "C-unwind" fn reovim_path_uniquefy(
    gap: *mut GArray,
    pattern: *const u8,
    option: *mut u8,
    platform: u32,
    buffer_file: unsafe extern "C" fn() -> *const u8,
    cmp: Compare,
) {
    unsafe {
        let options = &(*crate::host_tables::option());
        let mb = &*options.mbyte();
        let alloc = &raw const reovim_allocation_host;
        let arrays = &raw const reovim_array_host;
        let names = (*gap).data.cast::<*mut u8>();
        reovim_ga_remove_duplicate_strings(arrays, gap);
        let mut dirs = MaybeUninit::<GArray>::uninit();
        reovim_ga_init(arrays, dirs.as_mut_ptr(), size_of::<*mut u8>() as i32, 1);
        let mut dirs = dirs.assume_init();
        let pattern_len = length(pattern);
        let prefixed = reovim_xmalloc(pattern_len + 2, alloc).cast::<u8>();
        *prefixed = b'*';
        ptr::copy_nonoverlapping(pattern, prefixed.add(1), pattern_len + 1);
        let regex_pattern =
            reovim_file_pattern_host.translate(prefixed, ptr::null(), ptr::null_mut(), 0);
        reovim_xfree(prefixed.cast(), alloc);
        if regex_pattern.is_null() {
            return;
        }
        let mut m: Match = core::mem::zeroed();
        m.ic = true;
        m.prog = reovim_vim_regcomp(regex_pattern, 3, &raw const crate::regex::reovim_regex_host);
        reovim_xfree(regex_pattern.cast(), alloc);
        if m.prog.is_null() {
            return;
        }
        let cwd = reovim_xmalloc(MAXPATHL, alloc).cast::<u8>();
        os_dirname(cwd, MAXPATHL);
        reovim_path_expand_option(
            cwd,
            option,
            &mut dirs,
            buffer_file(),
            platform,
            isalpha,
            options,
            arrays,
        );
        let count = (*gap).len as usize;
        let current = reovim_xcalloc(count, size_of::<*mut u8>(), alloc).cast::<*mut u8>();
        let mut sort = false;
        for i in 0..count {
            if ((&raw const crate::startup::globals_retired::got_int).cast::<bool>())
                .read_volatile()
            {
                break;
            }
            let path = *names.add(i);
            let arabic = crate::value::mbyte::MbyteHost::arabic_shaping();
            let dir_len =
                reovim_path_directory_end(path, platform, utf8proc_grapheme_break_stateful, arabic)
                    .offset_from(path) as usize;
            let size = length(path);
            if reovim_path_fnamencmp(cwd, path, dir_len, platform) == 0
                && dir_len < MAXPATHL
                && *cwd.add(dir_len) == 0
            {
                *current.add(i) = reovim_xmemdupz(path.cast(), size, alloc).cast();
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
                && reovim_vim_regexec_string(
                    &mut m,
                    cutoff,
                    0,
                    false,
                    &raw const crate::regex::reovim_regex_host,
                )
                && reovim_path_unique(cutoff, &*gap, i as i32, platform)
            {
                ptr::copy(cutoff, path, length(cutoff) + 1);
                sort = true;
            } else if size > 0 {
                let mut sep = path.add(size - 1);
                while reovim_path_previous_separator(path, &mut sep, platform, mb) != 0 {
                    let name = sep.add(1);
                    if reovim_vim_regexec_string(
                        &mut m,
                        name,
                        0,
                        false,
                        &raw const crate::regex::reovim_regex_host,
                    ) && reovim_path_unique(name, &*gap, i as i32, platform)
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
        for i in 0..count {
            if ((&raw const crate::startup::globals_retired::got_int).cast::<bool>())
                .read_volatile()
            {
                break;
            }
            let path = *current.add(i);
            if path.is_null() {
                continue;
            }
            let mut short = reovim_path_shorten(path, cwd, platform, isalpha, cmp);
            if short.is_null() {
                short = path;
            }
            let size = length(short);
            if reovim_path_unique(short, &*gap, i as i32, platform) {
                ptr::copy_nonoverlapping(short, *names.add(i), size + 1);
                continue;
            }
            let relative = reovim_xmalloc(size + 3, alloc).cast::<u8>();
            *relative = b'.';
            *relative.add(1) = *PATHSEP_STR;
            ptr::copy_nonoverlapping(short, relative.add(2), size + 1);
            reovim_xfree((*names.add(i)).cast(), alloc);
            *names.add(i) = relative;
            sort = true;
            path_breakcheck();
        }
        reovim_xfree(cwd.cast(), alloc);
        for i in 0..count {
            reovim_xfree((*current.add(i)).cast(), alloc);
        }
        reovim_xfree(current.cast(), alloc);
        reovim_ga_clear_strings(arrays, &mut dirs);
        options.completion_free_regex(m.prog);
        if sort {
            reovim_ga_remove_duplicate_strings(arrays, gap);
        }
    }
}
