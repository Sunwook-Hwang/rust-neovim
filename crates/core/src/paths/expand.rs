//! Wildcard entry points, result ordering and executable-path discovery.
use super::absolute;
use super::compare::{CompareHost, reovim_path_match_suffix};
use super::identity::IdentityHost;
use super::resolve::reovim_path_save_full_name;
use super::search::reovim_path_expand_option;
use super::wildcard::WildHost;
use crate::allocation::{reovim_xfree, reovim_xmalloc};
use crate::command::filename::{FilenameHost, reovim_eval_filename};
use crate::garray::{GArray, reovim_ga_clear_strings, reovim_ga_concat_strings, reovim_ga_init};
use crate::text::{length, reovim_text_strlcat, reovim_text_strlcpy};
use crate::text_unicode::equals;
use crate::value::expression::text::{TextHost, reovim_concat_str};
use core::{
    ffi::c_char,
    mem::{MaybeUninit, size_of},
    ptr, slice,
};

const EW_KEEPALL: i32 = 0x10;

#[repr(C)]
pub(super) struct ExpandHost {
    pub(super) wild: *const WildHost,
    pub(super) compare: *const CompareHost,
    pub(super) identity: *const IdentityHost,
    pub(super) filename: *const FilenameHost,
    pub(super) text: *const TextHost,
    pub(super) wildignore: *const *mut u8,
    pub(super) suffixes: *const *mut u8,
    pub(super) emsg_off: *mut i32,
    pub(super) interrupted: *const bool,
    pub(super) native: *const super::NativePathHost,
    pub(super) patterns: *const crate::fileio::patterns::PatternHost,
    pub(super) glob: unsafe extern "C-unwind" fn(*mut u8, *mut u8, *mut GArray, i32, bool),
}

const K_OPT_WILDIGNORE: i32 = 349;
const K_OPT_SUFFIXES: i32 = 295;

#[inline]
unsafe fn option_str(host: &ExpandHost, opt_idx: i32) -> *mut u8 {
    unsafe {
        let options = &*(*host.compare).options;
        let opt = (options.option)(opt_idx);
        let varp = *(opt
            .cast::<u8>()
            .add(options.option_var)
            .cast::<*const *mut u8>());
        *varp
    }
}

#[inline]
unsafe fn wildignore(host: &ExpandHost) -> *mut u8 {
    unsafe {
        if !host.wildignore.is_null() {
            *host.wildignore
        } else {
            option_str(host, K_OPT_WILDIGNORE)
        }
    }
}

#[inline]
unsafe fn suffixes(host: &ExpandHost) -> *mut u8 {
    unsafe {
        if !host.suffixes.is_null() {
            *host.suffixes
        } else {
            option_str(host, K_OPT_SUFFIXES)
        }
    }
}

pub(super) unsafe extern "C-unwind" fn reovim_path_expand_in(
    gap: *mut GArray,
    pattern: *mut u8,
    expand: i32,
    platform: u32,
    local: *mut u8,
    global: *mut u8,
    cdpath: *mut u8,
    file: *const u8,
    host: &ExpandHost,
) -> i32 {
    unsafe {
        let wild = &*host.wild;
        let resolve = &*wild.resolve;
        let compare = &*host.compare;
        let cd = expand & 0x20000 != 0; // EW_CDPATH
        let option = if cd {
            cdpath
        } else if *local == 0 {
            global
        } else {
            local
        };
        let cwd = reovim_xmalloc(resolve.maxpath, resolve.allocation).cast();
        (resolve.cwd)(cwd, resolve.maxpath);
        let mut dirs = MaybeUninit::<GArray>::uninit();
        reovim_ga_init(
            wild.arrays,
            dirs.as_mut_ptr(),
            size_of::<*mut u8>() as i32,
            1,
        );
        let mut dirs = dirs.assume_init();
        reovim_path_expand_option(
            cwd,
            option,
            &mut dirs,
            file,
            platform,
            compare.alpha,
            compare.options,
            wild.arrays,
            resolve,
            &*host.identity,
        );
        reovim_xfree(cwd.cast(), resolve.allocation);
        if dirs.len == 0 {
            return 0;
        }
        let paths = reovim_ga_concat_strings(wild.arrays, &dirs, c",".as_ptr().cast());
        reovim_ga_clear_strings(wild.arrays, &mut dirs);
        let mut glob_flags = 0;
        if expand & 0x100 != 0 {
            glob_flags |= 0x100;
        } // EW_ICASE to WILD_ICASE
        if expand & 0x08 != 0 {
            glob_flags |= 0x10;
        } // EW_ADDSLASH to WILD_ADD_SLASH
        (host.glob)(paths, pattern, gap, glob_flags, cd);
        reovim_xfree(paths.cast(), resolve.allocation);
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
    host: &ExpandHost,
) -> i32 {
    unsafe {
        let ok = (*host.native).gen_expand_wildcards(count, patterns, num_files, files, expand);
        if ok == 0 || expand & EW_KEEPALL != 0 {
            return ok;
        }
        let resolve = &*(*host.wild).resolve;
        let wig = wildignore(host);
        if *wig != 0 {
            let scratch = reovim_xmalloc(resolve.maxpath, resolve.allocation).cast::<u8>();
            let mut i = 0;
            while i < *num_files {
                let slot = (*files).add(i as usize);
                let full = reovim_path_save_full_name(*slot, false, platform, resolve);
                if (*host.patterns).matches_list(wig, *slot, full, scratch, resolve.maxpath) {
                    reovim_xfree((*slot).cast(), resolve.allocation);
                    *num_files -= 1;
                    ptr::copy(slot.add(1), slot, (*num_files - i) as usize);
                } else {
                    i += 1;
                }
                reovim_xfree(full.cast(), resolve.allocation);
            }
            reovim_xfree(scratch.cast(), resolve.allocation);
        }
        if *num_files > 1 && !host.interrupted.read_volatile() {
            let mut primary = 0;
            let su = suffixes(host);
            for i in 0..*num_files as usize {
                let name = *(*files).add(i);
                if !reovim_path_match_suffix(name, su, platform, &*host.compare) {
                    let dest = (*files).add(primary);
                    ptr::copy(dest, dest.add(1), i - primary);
                    *dest = name;
                    primary += 1;
                }
            }
        }
        if *num_files == 0 {
            reovim_xfree((*files).cast(), resolve.allocation);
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
    host: &ExpandHost,
) -> i32 {
    unsafe {
        let alloc = (*(*host.wild).resolve).allocation;
        let mut p = *pattern;
        let filename = matches!(*p, b'%' | b'#');
        let mut evaluated = ptr::null_mut();
        let mut star = false;
        if filename || *p == b'<' {
            let mut used = 0;
            let mut ignored = ptr::null();
            *host.emsg_off += 1;
            evaluated = reovim_eval_filename(
                p,
                p,
                &mut used,
                ptr::null_mut(),
                &mut ignored,
                ptr::null_mut(),
                true,
                host.filename,
            );
            *host.emsg_off -= 1;
            if !evaluated.is_null() {
                star = equals(p.add(used), b"*");
                p = reovim_concat_str(host.text, evaluated, p.add(used));
            }
        }
        let mut ok = if p.is_null() {
            0
        } else {
            reovim_path_expand_wildcards(1, &mut p, num_files, files, expand, platform, host)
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

pub(super) unsafe extern "C" fn reovim_path_guess_executable(
    name: *const u8,
    buf: *mut u8,
    cap: usize,
    scratch: *mut u8,
    scratch_cap: usize,
    delim: c_char,
    platform: u32,
    getenv: unsafe extern "C" fn(*const u8) -> *mut u8,
    host: &WildHost,
) {
    unsafe {
        let resolve = &*host.resolve;
        let paths = getenv(c"PATH".as_ptr().cast());
        if !paths.is_null() && !absolute(name, platform) && cap != 0 {
            let bytes = slice::from_raw_parts(name, length(name));
            if bytes.first() == Some(&b'.') || bytes.contains(&*resolve.pathsep) {
                let cwd = reovim_xmalloc(resolve.maxpath, resolve.allocation).cast();
                if (resolve.cwd)(cwd, resolve.maxpath) == 0 {
                    *cwd = 0;
                }
                reovim_text_strlcpy(buf, cwd, cap);
                reovim_xfree(cwd.cast(), resolve.allocation);
                reovim_text_strlcat(buf, resolve.pathsep, cap);
                reovim_text_strlcat(buf, name, cap);
                reovim_xfree(paths.cast(), resolve.allocation);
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
                reovim_text_strlcat(scratch, resolve.pathsep, scratch_cap);
                reovim_text_strlcat(scratch, name, scratch_cap);
                if (host.executable)(scratch, ptr::null_mut(), false) {
                    reovim_text_strlcpy(buf, scratch, cap);
                    reovim_xfree(paths.cast(), resolve.allocation);
                    return;
                }
            }
        }
        reovim_text_strlcpy(buf, name, cap);
        reovim_xfree(paths.cast(), resolve.allocation);
    }
}
