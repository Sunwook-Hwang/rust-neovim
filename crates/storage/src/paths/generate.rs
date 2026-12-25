//! Dispatch wildcard expansion across patterns and transfer the collected names to the caller.
use super::expand::reovim_path_expand_in;
#[cfg(unix)]
use super::retired::os_expand_wildcards;
use super::retired::{
    entry_path_fnamencmp, expand_env_save_opt, path_buffer_file, path_local_option,
};
use super::tree::reovim_path_expand;
use super::unique::reovim_path_uniquefy;
use super::wildcard::{is_backtick_quoted, reovim_path_add_file, reovim_path_expand_backtick};
use super::{UNIX, is_absolute_bytes, separator, special_wild_bytes, wild_bytes};
use core::{
    ffi::CStr,
    mem::size_of,
    ptr,
    sync::atomic::{AtomicBool, Ordering::Relaxed},
};
use reovim_base::allocation::{reovim_xfree, reovim_xmemdupz};
use reovim_base::garray::{GArray, reovim_ga_clear_strings};
use reovim_base::text::halve_with;

/// Returns `true` if `pat` starts with `./` or `../` (using platform path separators).
fn is_dot_relative(pat: &[u8], platform: u32) -> bool {
    pat.first() == Some(&b'.')
        && (pat
            .get(1)
            .is_some_and(|&b| separator(b.into(), platform, false))
            || (pat.get(1) == Some(&b'.')
                && pat
                    .get(2)
                    .is_some_and(|&b| separator(b.into(), platform, false))))
}

static RECURSIVE: AtomicBool = AtomicBool::new(false);
const NOTFOUND: i32 = 0x04;
const PATH: i32 = 0x80;
const ICASE: i32 = 0x100;
const KEEPDOLLAR: i32 = 0x800;
const EMPTYOK: i32 = 0x8000;
const NOTENV: i32 = 0x10000;
const CDPATH: i32 = 0x20000;

pub unsafe extern "C-unwind" fn reovim_path_generate(
    count: i32,
    patterns: *mut *mut u8,
    num: *mut i32,
    files: *mut *mut *mut u8,
    flags: i32,
    platform: u32,
) -> i32 {
    // SAFETY: Caller passes `patterns[..count]` of NUL-terminated strings and valid out pointers `num`, `files`.
    unsafe {
        let local = path_local_option();
        let path = reovim_base::option_values::PATH.read();
        let option = if *local == 0 {
            path.as_ptr().cast_mut().cast()
        } else {
            local
        };
        #[cfg(unix)]
        let special: Option<&[u8]> = Some(b"`'{");
        #[cfg(not(unix))]
        let special: Option<&[u8]> = None;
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
            return if special.is_none() { 0 } else { shell(flags) };
        }
        if let Some(chars) = special {
            for i in 0..count {
                let pat = *patterns.add(i as usize);
                let bytes = CStr::from_ptr(pat.cast()).to_bytes();
                if special_wild_bytes(bytes, chars, flags & NOTFOUND != 0)
                    && !(is_backtick_quoted(bytes) && bytes[1] == b'=')
                {
                    return shell(flags);
                }
            }
        }

        // Expansion may run an expression or an editor event that replaces the
        // option. Shortening uses the value selected on entry throughout this call.
        let mut search_path = if flags & (PATH | CDPATH) != 0 {
            CStr::from_ptr(option.cast()).to_bytes_with_nul().to_vec()
        } else {
            Vec::new()
        };
        struct RecursiveGuard;
        impl Drop for RecursiveGuard {
            fn drop(&mut self) {
                RECURSIVE.store(false, Relaxed);
            }
        }
        RECURSIVE.store(true, Relaxed);
        let _recursive_guard = RecursiveGuard;
        let mut ga = GArray {
            len: 0,
            maxlen: 0,
            itemsize: size_of::<*mut u8>() as i32,
            growsize: 30,
            data: ptr::null_mut(),
        };
        let mut expanded_in_path = false;
        for i in 0..count {
            if reovim_base::editor_globals::got_int() {
                break;
            }
            let slot = patterns.add(i as usize);
            let mut pat = *slot;
            let mut pat_bytes = CStr::from_ptr(pat.cast()).to_bytes();
            let mut added = -1;
            if is_backtick_quoted(pat_bytes) {
                added = reovim_path_expand_backtick(&mut ga, pat_bytes, flags, platform);
                if added == -1 {
                    RECURSIVE.store(false, Relaxed);
                    reovim_ga_clear_strings(&mut ga);
                    *num = 0;
                    *files = ptr::null_mut();
                    return 0;
                }
            } else {
                if (pat_bytes.first() == Some(&b'~'))
                    || (wild_bytes(pat_bytes, platform, 2) && flags & NOTENV == 0)
                {
                    let expanded = expand_env_save_opt(pat, true);
                    if !expanded.is_null() {
                        pat = expanded;
                        pat_bytes = CStr::from_ptr(pat.cast()).to_bytes();
                        if platform & UNIX != 0
                            && (wild_bytes(pat_bytes, platform, 2)
                                || pat_bytes.first() == Some(&b'~'))
                        {
                            reovim_xfree(pat.cast());
                            reovim_ga_clear_strings(&mut ga);
                            let result = shell(flags | KEEPDOLLAR);
                            RECURSIVE.store(false, Relaxed);
                            return result;
                        }
                    }
                }
                if wild_bytes(pat_bytes, platform, 1) || flags & ICASE != 0 {
                    let dotted = is_dot_relative(pat_bytes, platform);
                    // These paths poll editor events, which may request another expansion.
                    RECURSIVE.store(false, Relaxed);
                    if flags & (PATH | CDPATH) != 0
                        && !is_absolute_bytes(pat_bytes, platform)
                        && !dotted
                    {
                        let local_opt = path_local_option();
                        let local_bytes = if local_opt.is_null() {
                            &[][..]
                        } else {
                            CStr::from_ptr(local_opt.cast()).to_bytes()
                        };
                        let buf_file = path_buffer_file();
                        let file_opt = (!buf_file.is_null())
                            .then(|| CStr::from_ptr(buf_file.cast()).to_bytes());
                        added = reovim_path_expand_in(
                            &mut ga,
                            CStr::from_ptr(pat.cast()),
                            flags,
                            platform,
                            local_bytes,
                            reovim_base::option_values::PATH.read().to_bytes(),
                            reovim_base::option_values::CDPATH.read().to_bytes(),
                            file_opt,
                        );
                        expanded_in_path = true;
                    } else {
                        added = reovim_path_expand(
                            &mut ga,
                            CStr::from_ptr(pat.cast()),
                            flags,
                            platform,
                        ) as i32;
                    }
                    RECURSIVE.store(true, Relaxed);
                }
            }

            if added == -1 || (added == 0 && flags & NOTFOUND != 0) {
                let literal = reovim_xmemdupz(pat.cast(), pat_bytes.len()).cast::<u8>();
                halve_with(literal, |p| {
                    crate::upcalls::reovim_upcall_l4e_t_rem_backslash(p)
                });
                let flags = if flags & NOTFOUND != 0 {
                    flags | 3
                } else {
                    flags
                };
                reovim_path_add_file(&mut ga, literal, flags, platform);
                reovim_xfree(literal.cast());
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
                reovim_xfree(pat.cast());
            }
        }
        *num = ga.len;
        *files = ga.data.cast();
        RECURSIVE.store(false, Relaxed);
        i32::from(flags & EMPTYOK != 0 || !ga.data.is_null())
    }
}
