//! Dispatch wildcard expansion across patterns and transfer the collected names to the caller.
use super::expand::reovim_path_expand_in;
#[cfg(unix)]
use super::retired::os_expand_wildcards;
use super::retired::{
    entry_path_fnamencmp, expand_env_save_opt, path_buffer_file, path_local_option,
    reovim_allocation_host, reovim_array_host,
};
use super::tree::reovim_path_expand;
use super::unique::reovim_path_uniquefy;
use super::wildcard::{reovim_path_add_file, reovim_path_backtick, reovim_path_expand_backtick};
use super::{UNIX, absolute, reovim_path_special_wild, reovim_path_wild, separator};
use crate::allocation::{reovim_xfree, reovim_xmemdupz};
use crate::garray::{GArray, reovim_ga_clear_strings, reovim_ga_init};
use crate::text::{halve_with, length};
use crate::value::expression::text::reovim_rem_backslash;
use core::{
    mem::{MaybeUninit, size_of},
    ptr, slice,
    sync::atomic::{AtomicBool, Ordering::Relaxed},
};

const K_OPT_PATH: i32 = 217;
const K_OPT_CDPATH: i32 = 33;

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
unsafe fn path_opt() -> *mut u8 {
    unsafe { option_str(K_OPT_PATH) }
}

#[inline]
unsafe fn cdpath_opt() -> *mut u8 {
    unsafe { option_str(K_OPT_CDPATH) }
}

static RECURSIVE: AtomicBool = AtomicBool::new(false);
const NOTFOUND: i32 = 0x04;
const PATH: i32 = 0x80;
const ICASE: i32 = 0x100;
const KEEPDOLLAR: i32 = 0x800;
const EMPTYOK: i32 = 0x8000;
const NOTENV: i32 = 0x10000;
const CDPATH: i32 = 0x20000;

pub(super) unsafe extern "C-unwind" fn reovim_path_generate(
    count: i32,
    patterns: *mut *mut u8,
    num: *mut i32,
    files: *mut *mut *mut u8,
    flags: i32,
    platform: u32,
) -> i32 {
    unsafe {
        let alloc = &raw const reovim_allocation_host;
        let arrays = &raw const reovim_array_host;
        let text = &raw const crate::value::expression::text::retired::reovim_text_host;
        let local = path_local_option();
        let option = if *local == 0 { path_opt() } else { local };
        #[cfg(unix)]
        let special: *const u8 = c"`'{".as_ptr().cast();
        #[cfg(not(unix))]
        let special: *const u8 = ptr::null();
        let shell = |flags| {
            #[cfg(unix)]
            {
                os_expand_wildcards(count, patterns, num, files, flags)
            }
            #[cfg(not(unix))]
            {
                let _ = flags;
                0
            }
        };
        if RECURSIVE.load(Relaxed) {
            return if special.is_null() { 0 } else { shell(flags) };
        }
        if !special.is_null() {
            for i in 0..count {
                let pat = *patterns.add(i as usize);
                if reovim_path_special_wild(pat, special, flags & NOTFOUND != 0)
                    && !(reovim_path_backtick(pat) && *pat.add(1) == b'=')
                {
                    return shell(flags);
                }
            }
        }

        // Expansion may run an expression or an editor event that replaces the
        // option. Shortening uses the value selected on entry throughout this call.
        let mut search_path = if flags & (PATH | CDPATH) != 0 {
            slice::from_raw_parts(option, length(option) + 1).to_vec()
        } else {
            Vec::new()
        };
        RECURSIVE.store(true, Relaxed);
        let mut ga = MaybeUninit::<GArray>::uninit();
        reovim_ga_init(arrays, ga.as_mut_ptr(), size_of::<*mut u8>() as i32, 30);
        let mut ga = ga.assume_init();
        let mut expanded_in_path = false;
        for i in 0..count {
            if ((&raw const crate::startup::globals_retired::got_int).cast::<bool>())
                .read_volatile()
            {
                break;
            }
            let slot = patterns.add(i as usize);
            let mut pat = *slot;
            let mut added = -1;
            if reovim_path_backtick(pat) {
                added = reovim_path_expand_backtick(&mut ga, pat, flags, platform);
                if added == -1 {
                    RECURSIVE.store(false, Relaxed);
                    reovim_ga_clear_strings(arrays, &mut ga);
                    *num = 0;
                    *files = ptr::null_mut();
                    return 0;
                }
            } else {
                if (*pat == b'~') || (reovim_path_wild(pat, platform, 2) && flags & NOTENV == 0) {
                    let expanded = expand_env_save_opt(pat, true);
                    if !expanded.is_null() {
                        pat = expanded;
                        if platform & UNIX != 0
                            && (reovim_path_wild(pat, platform, 2) || *pat == b'~')
                        {
                            reovim_xfree(pat.cast(), alloc);
                            reovim_ga_clear_strings(arrays, &mut ga);
                            let result = shell(flags | KEEPDOLLAR);
                            RECURSIVE.store(false, Relaxed);
                            return result;
                        }
                    }
                }
                if reovim_path_wild(pat, platform, 1) || flags & ICASE != 0 {
                    let dotted = *pat == b'.'
                        && (separator((*pat.add(1)).into(), platform, false)
                            || (*pat.add(1) == b'.'
                                && separator((*pat.add(2)).into(), platform, false)));
                    // These paths poll editor events, which may request another expansion.
                    RECURSIVE.store(false, Relaxed);
                    if flags & (PATH | CDPATH) != 0 && !absolute(pat, platform) && !dotted {
                        added = reovim_path_expand_in(
                            &mut ga,
                            pat,
                            flags,
                            platform,
                            path_local_option(),
                            path_opt(),
                            cdpath_opt(),
                            path_buffer_file(),
                        );
                        expanded_in_path = true;
                    } else {
                        added = reovim_path_expand(&mut ga, pat, flags, platform) as i32;
                    }
                    RECURSIVE.store(true, Relaxed);
                }
            }

            if added == -1 || (added == 0 && flags & NOTFOUND != 0) {
                let literal = reovim_xmemdupz(pat.cast(), length(pat), alloc).cast::<u8>();
                halve_with(literal, |p| reovim_rem_backslash(text, p));
                let flags = if flags & NOTFOUND != 0 {
                    flags | 3
                } else {
                    flags
                };
                reovim_path_add_file(&mut ga, literal, flags, platform);
                reovim_xfree(literal.cast(), alloc);
            }
            if expanded_in_path && ga.len != 0 && flags & (PATH | CDPATH) != 0 {
                RECURSIVE.store(false, Relaxed);
                reovim_path_uniquefy(
                    &mut ga,
                    pat,
                    search_path.as_mut_ptr(),
                    platform,
                    path_buffer_file,
                    entry_path_fnamencmp,
                );
                RECURSIVE.store(true, Relaxed);
            }
            if pat != *slot {
                reovim_xfree(pat.cast(), alloc);
            }
        }
        *num = ga.len;
        *files = ga.data.cast();
        RECURSIVE.store(false, Relaxed);
        i32::from(flags & EMPTYOK != 0 || !ga.data.is_null())
    }
}
