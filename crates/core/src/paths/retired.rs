//! Retired `path.c`: under REOVIM_RUST_CORE the C file no longer compiles.
//! Its C entry points live here.
#![allow(non_upper_case_globals)]
use super::*;
use crate::garray::GArray;

#[repr(C, align(8))]
struct DirectoryStorage([u8; 456]);

use crate::environment::access::reovim_os_getenv as os_getenv;
/// Pure Safe Rust ASCII alphabetic check (`isalpha` C-ABI callback replacement).
pub(super) extern "C" fn isalpha(c: i32) -> i32 {
    i32::from(u8::try_from(c).is_ok_and(|b| b.is_ascii_alphabetic()))
}
pub(super) use crate::filesystem::reovim_os_isdir as os_isdir;
pub(super) use crate::grapheme::utf8proc_grapheme_break_stateful;

pub(super) const MAXPATHL: usize = 4096;
use crate::options::ids::K_OPT_SUFFIXES;

pub(super) const PLATFORM: u32 = HOST_PATH_FLAGS;

#[cfg(unix)]
pub(super) const PATHSEP_STR: *const u8 = c"/".as_ptr().cast();
#[cfg(windows)]
pub(super) const PATHSEP_STR: *const u8 = c"\\".as_ptr().cast();

#[cfg(unix)]
pub(super) const PATHSEP_BYTE: u8 = b'/';
#[cfg(windows)]
pub(super) const PATHSEP_BYTE: u8 = b'\\';

#[cfg(unix)]
pub(super) const PATHSEP_CHAR: core::ffi::c_char = b'/' as core::ffi::c_char;
#[cfg(windows)]
pub(super) const PATHSEP_CHAR: core::ffi::c_char = b'\\' as core::ffi::c_char;

#[cfg(unix)]
const ENV_SEPCHAR: core::ffi::c_char = b':' as core::ffi::c_char;
#[cfg(windows)]
const ENV_SEPCHAR: core::ffi::c_char = b';' as core::ffi::c_char;

macro_rules! safe_entry {
    ($c:literal, $name:ident, ($($arg:ident: $ty:ty),*) -> $ret:ty, $body:expr) => {
        /// # Safety
        /// Retains the C entry point of the retired `path.c`; same contract as the C function.
        #[unsafe(export_name = $c)]
        pub unsafe extern "C" fn $name($($arg: $ty),*) -> $ret {
            $body
        }
    };
}

macro_rules! entry {
    ($c:literal, $name:ident, ($($arg:ident: $ty:ty),*) -> $ret:ty, $body:expr) => {
        /// # Safety
        /// Retains the C entry point of the retired `path.c`; same contract as the C function.
        #[unsafe(export_name = $c)]
        pub unsafe extern "C" fn $name($($arg: $ty),*) -> $ret {
            // SAFETY: C entry point caller upholds the retired `path.c` pointer and lifetime contract.
            unsafe { $body }
        }
    };
}

macro_rules! entry_unwind {
    ($c:literal, $name:ident, ($($arg:ident: $ty:ty),*) -> $ret:ty, $body:expr) => {
        /// # Safety
        /// Retains the C entry point of the retired `path.c`; same contract as the C function.
        #[unsafe(export_name = $c)]
        pub unsafe extern "C-unwind" fn $name($($arg: $ty),*) -> $ret {
            // SAFETY: C entry point caller upholds the retired `path.c` pointer and lifetime contract.
            unsafe { $body }
        }
    };
}

entry!("path_full_compare", entry_path_full_compare,
(s1: *mut u8, s2: *mut u8, checkname: bool, expandenv: bool) -> i32, {
    let mut expanded = [0u8; MAXPATHL];
    let mut full1 = [0u8; MAXPATHL];
    let mut full2 = [0u8; MAXPATHL];
    identity::reovim_path_full_compare(
        s1,
        s2,
        checkname,
        expandenv,
        expanded.as_mut_ptr(),
        full1.as_mut_ptr(),
        full2.as_mut_ptr(),
        PLATFORM,
    )
});
entry!("path_tail", entry_path_tail, (fname: *const u8) -> *mut u8,
    reovim_path_tail(fname, PLATFORM, isalpha));
entry!("path_tail_with_sep", entry_path_tail_with_sep, (fname: *mut u8) -> *mut u8,
    reovim_path_tail_sep(fname, PLATFORM, isalpha));
entry!("invocation_path_tail", entry_invocation_path_tail,
(invocation: *const u8, len: *mut usize) -> *const u8,
reovim_path_invocation(
    invocation,
    len,
    PLATFORM,
    isalpha,
    utf8proc_grapheme_break_stateful,
    (*crate::startup::globals_retired::p_arshape.get().cast_const().cast::<i32>()) != 0 && (*crate::startup::globals_retired::p_tbidi.get().cast_const().cast::<i32>()) == 0,
));
entry!("path_next_component", entry_path_next_component, (fname: *const u8) -> *const u8,
    reovim_path_next(fname, PLATFORM));
safe_entry!("path_head_length", entry_path_head_length, () -> i32,
    search::reovim_path_head_length(PLATFORM));
entry!("is_path_head", entry_is_path_head, (path: *const u8) -> bool,
    reovim_path_head(path, PLATFORM, isalpha));
entry!("get_past_head", entry_get_past_head, (path: *const u8) -> *mut u8,
    reovim_path_past_head(path, PLATFORM, isalpha));
safe_entry!("vim_ispathsep", entry_vim_ispathsep, (c: i32) -> bool,
    reovim_path_separator(c, PLATFORM, false));
safe_entry!("vim_ispathsep_nocolon", entry_vim_ispathsep_nocolon, (c: i32) -> bool,
    reovim_path_separator(c, PLATFORM, true));
safe_entry!("vim_ispathlistsep", entry_vim_ispathlistsep, (c: i32) -> bool,
    reovim_path_list_separator(c, PLATFORM));
entry!("shorten_dir_len", entry_shorten_dir_len, (s: *mut u8, trim_len: i32) -> (),
reovim_path_shorten_dir(
    s,
    trim_len,
    PLATFORM,
    isalpha,
    utf8proc_grapheme_break_stateful,
    (*crate::startup::globals_retired::p_arshape.get().cast_const().cast::<i32>()) != 0 && (*crate::startup::globals_retired::p_tbidi.get().cast_const().cast::<i32>()) == 0,
));
entry!("shorten_dir", entry_shorten_dir, (s: *mut u8) -> (),
reovim_path_shorten_dir(
    s,
    1,
    PLATFORM,
    isalpha,
    utf8proc_grapheme_break_stateful,
    (*crate::startup::globals_retired::p_arshape.get().cast_const().cast::<i32>()) != 0 && (*crate::startup::globals_retired::p_tbidi.get().cast_const().cast::<i32>()) == 0,
));
entry!("dir_of_file_exists", entry_dir_of_file_exists, (fname: *mut u8) -> bool,
    directory::reovim_path_directory_exists(fname, PLATFORM, isalpha, os_isdir));
entry!("path_fnamecmp", entry_path_fnamecmp, (f1: *const u8, f2: *const u8) -> i32,
    compare::reovim_path_fnamecmp(f1, f2, PLATFORM));
entry!("path_fnamencmp", entry_path_fnamencmp,
    (f1: *const u8, f2: *const u8, len: usize) -> i32,
    compare::reovim_path_fnamencmp(f1, f2, len, PLATFORM));
entry!("concat_fnames", entry_concat_fnames,
    (f1: *const u8, f2: *const u8, sep: bool) -> *mut u8,
    directory::reovim_path_concat(f1, f2, sep, PLATFORM, PATHSEP_CHAR));
entry!("concat_fnames_realloc", entry_concat_fnames_realloc,
    (f1: *mut u8, f2: *const u8, sep: bool) -> *mut u8,
    directory::reovim_path_concat_realloc(f1, f2, sep, PLATFORM, PATHSEP_CHAR));
entry!("add_pathsep", entry_add_pathsep, (p: *mut u8) -> bool,
    native::add_pathsep(p));
entry!("FullName_save", entry_full_name_save, (fname: *const u8, force: bool) -> *mut u8,
    resolve::reovim_path_save_full_name(fname, force, PLATFORM));
entry!("save_abs_path", entry_save_abs_path, (name: *const u8) -> *mut u8,
    resolve::reovim_path_save_absolute(name, PLATFORM));
entry!("path_has_wildcard", entry_path_has_wildcard, (p: *const u8) -> bool,
    reovim_path_wild(p, PLATFORM, 0));
entry!("path_has_exp_wildcard", entry_path_has_exp_wildcard, (p: *const u8) -> bool,
    reovim_path_wild(p, PLATFORM, 1));
entry!("gettail_dir", entry_gettail_dir, (fname: *const u8) -> *const u8,
directory::reovim_path_directory_end(
    fname,
    PLATFORM,
    utf8proc_grapheme_break_stateful,
    (*crate::startup::globals_retired::p_arshape.get().cast_const().cast::<i32>()) != 0 && (*crate::startup::globals_retired::p_tbidi.get().cast_const().cast::<i32>()) == 0,
));
entry_unwind!("gen_expand_wildcards", entry_gen_expand_wildcards,
    (num_pat: i32, pat: *mut *mut u8, num_file: *mut i32, file: *mut *mut *mut u8, flags: i32) -> i32,
    native::gen_expand_wildcards(num_pat, pat, num_file, file, flags));
entry!("FreeWild", entry_free_wild, (count: i32, files: *mut *mut u8) -> (),
    native::free_wild(count, files));
entry!("addfile", entry_addfile, (gap: *mut GArray, f: *mut u8, flags: i32) -> (),
    wildcard::reovim_path_add_file(gap, f, flags, PLATFORM));
entry!("simplify_filename", entry_simplify_filename, (filename: *mut u8) -> usize,
    identity::reovim_path_simplify(filename, PLATFORM, ptr::null()));
entry!("path_has_drive_letter", entry_path_has_drive_letter,
    (p: *const u8, path_len: usize) -> bool,
    reovim_path_drive(p, path_len));
entry!("path_is_url", entry_path_is_url, (p: *const u8) -> i32,
    reovim_path_url(p));
entry!("path_with_url", entry_path_with_url, (fname: *const u8) -> i32,
    reovim_path_with_url(fname));
entry!("path_with_extension", entry_path_with_extension,
    (path: *const u8, extension: *const u8) -> bool,
    native::path_with_extension(path, extension));
entry!("vim_isAbsName", entry_vim_is_abs_name, (name: *const u8) -> bool,
    reovim_path_abs_name(name, PLATFORM));
entry!("vim_FullName", entry_vim_full_name,
    (fname: *const u8, buf: *mut u8, len: usize, force: bool) -> i32,
    resolve::reovim_path_full_name(fname, buf, len, force, PLATFORM));
entry!("fix_fname", entry_fix_fname, (fname: *const u8) -> *mut u8,
    resolve::reovim_path_fix_name(fname, PLATFORM));
entry!("path_fix_case", entry_path_fix_case, (name: *mut u8) -> (), {
    let mut dir = DirectoryStorage([0; 456]);
    let mut candidate = [0u8; MAXPATHL + 1];
    identity::reovim_path_fix_case(
        name,
        candidate.as_mut_ptr(),
        (&raw mut dir).cast(),
    )
});
entry!("after_pathsep", entry_after_pathsep, (b: *const u8, p: *const u8) -> i32,
    reovim_path_after_separator(b, p, PLATFORM));
entry!("same_directory", entry_same_directory, (f1: *mut u8, f2: *mut u8) -> bool, {
    let mut full = [0u8; MAXPATHL];
    compare::reovim_path_same_directory(
        f1,
        f2,
        full.as_mut_ptr(),
        MAXPATHL,
        PLATFORM,
    )
});
entry!("pathcmp", entry_pathcmp, (p: *const u8, q: *const u8, maxlen: i32) -> i32,
    compare::reovim_path_compare(p, q, maxlen, PLATFORM));
entry!("path_try_shorten_fname", entry_path_try_shorten_fname, (full_path: *mut u8) -> *mut u8,
    search::reovim_path_try_shorten(full_path, PLATFORM, isalpha, entry_path_fnamencmp));
entry!("path_shorten_fname", entry_path_shorten_fname,
    (full_path: *mut u8, dir_name: *mut u8) -> *mut u8,
    reovim_path_shorten(full_path, dir_name, PLATFORM, isalpha, entry_path_fnamencmp));
entry_unwind!("expand_wildcards_eval", entry_expand_wildcards_eval,
    (pat: *mut *mut u8, num_file: *mut i32, file: *mut *mut *mut u8, flags: i32) -> i32,
    expand::reovim_path_expand_eval(pat, num_file, file, flags, PLATFORM));
entry_unwind!("expand_wildcards", entry_expand_wildcards,
    (num_pat: i32, pat: *mut *mut u8, num_files: *mut i32, files: *mut *mut *mut u8, flags: i32) -> i32,
    expand::reovim_path_expand_wildcards(num_pat, pat, num_files, files, flags, PLATFORM));
entry!("match_suffix", entry_match_suffix, (fname: *mut u8) -> bool, {
    let opt = crate::options::retired::get_option(K_OPT_SUFFIXES);
    let su = **(opt
        .cast::<u8>()
        .add(crate::options::OPTION_VAR)
        .cast::<*const *mut u8>());
    compare::reovim_path_match_suffix(fname, su, PLATFORM)
});
entry!("path_full_dir_name", entry_path_full_dir_name,
    (directory: *mut u8, buffer: *mut u8, len: usize) -> i32,
    resolve::reovim_path_full_directory(directory, buffer, len, PLATFORM));
entry!("append_path", entry_append_path,
    (path: *mut u8, to_append: *const u8, max_len: usize) -> i32,
    reovim_path_append(path, to_append, max_len, PLATFORM, PATHSEP_STR));
entry!("path_is_absolute", entry_path_is_absolute, (fname: *const u8) -> bool,
    reovim_path_absolute(fname, PLATFORM));
entry!("path_guess_exepath", entry_path_guess_exepath,
(argv0: *const u8, buf: *mut u8, bufsize: usize) -> (),
expand::reovim_path_guess_executable(
    argv0,
    buf,
    bufsize,
    (crate::startup::globals_retired::NameBuff.get().cast::<[u8; 4096]>()).cast(),
    MAXPATHL,
    ENV_SEPCHAR,
    PLATFORM,
    os_getenv,
));
