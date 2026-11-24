//! Retired `path.c`: under REOVIM_RUST_CORE the C file no longer compiles.
//! Its C entry points and `reovim_native_path_host` live here.
#![allow(non_upper_case_globals)]
use super::identity::FileId;
use super::*;
use crate::fileio::patterns::PatternHost;
use crate::garray::{ArrayHost, GArray};
use core::ffi::c_void;

pub(super) use crate::command::ex_docmd_retired::reovim_filename_host;
pub(super) use crate::filesystem::executable::reovim_os_can_exe as os_can_exe;
pub(super) use crate::filesystem::operations::reovim_os_dirname as os_dirname;
pub(super) use crate::filesystem::operations::reovim_os_realpath as os_realpath;
pub(super) use crate::filesystem::reovim_os_isdir as os_isdir;
pub(super) use crate::filesystem::reovim_os_path_exists as os_path_exists;
pub(super) use crate::foundations::memory_retired::reovim_allocation_host;
pub(super) use crate::value::mbyte::retired::reovim_mbyte_host;
#[inline]
pub(super) unsafe extern "C" fn os_fileid(path: *const u8, id: *mut FileId) -> bool {
    unsafe { crate::filesystem::reovim_os_fileid(path, id.cast()) }
}
use crate::environment::access::reovim_os_getenv as os_getenv;
pub(super) use crate::filesystem::operations::os_scandir_next;
pub(super) use crate::filesystem::reovim_os_file_is_readable as os_file_is_readable;
use crate::input::os::retired::os_breakcheck;
#[inline]
pub(super) unsafe fn expand_env(src: *mut u8, dst: *mut u8, dstlen: i32) -> usize {
    unsafe { crate::environment::expand::reovim_expand_env(src.cast_const().cast(), dst, dstlen) }
}

#[allow(clashing_extern_declarations)]
unsafe extern "C" {
    pub(super) static reovim_array_host: ArrayHost;
    pub(super) static reovim_file_pattern_host: PatternHost;
    pub(super) fn isalpha(c: i32) -> i32;
    fn qsort(
        base: *mut c_void,
        nmemb: usize,
        size: usize,
        compar: unsafe extern "C" fn(*const c_void, *const c_void) -> i32,
    );
    pub(super) fn utf8proc_grapheme_break_stateful(c1: i32, c2: i32, state: *mut i32) -> bool;
    pub(super) fn utf8proc_decompose_char(
        c: i32,
        dst: *mut i32,
        bufsize: isize,
        options: i32,
        last_boundclass: *mut i32,
    ) -> isize;
    fn os_fileinfo_id(info: *const crate::filesystem::Stat, id: *mut FileId);
    pub(super) fn os_scandir(dir: *mut c_void, path: *const u8) -> bool;
    pub(super) fn os_closedir(dir: *mut c_void);
    #[cfg(windows)]
    pub(super) fn _getdrive() -> i32;
}

#[allow(clashing_extern_declarations)]
unsafe extern "C-unwind" {
    pub(super) fn os_expand_wildcards(
        num_pat: i32,
        pat: *mut *mut u8,
        num_file: *mut i32,
        file: *mut *mut *mut u8,
        flags: i32,
    ) -> i32;
    pub(super) fn eval_to_string(arg: *mut u8, convert: bool, use_sandbox: bool) -> *mut u8;
    pub(super) fn get_cmd_output(
        cmd: *mut u8,
        infile: *mut u8,
        flags: i32,
        ret_len: *mut usize,
    ) -> *mut u8;
    pub(super) fn expand_env_save_opt(src: *mut u8, one: bool) -> *mut u8;
    pub(super) fn globpath(
        path: *mut u8,
        file: *mut u8,
        ga: *mut GArray,
        expand_options: i32,
        dirs: bool,
    );
}

#[repr(C, align(8))]
pub(super) struct DirectoryStorage([u8; 456]);

pub(super) const MAXPATHL: usize = 4096;
const BUF_B_P_PATH: usize = 10840;
const BUF_B_FFNAME: usize = 160;
pub(super) const UTF8PROC_CASEFOLD: i32 = 1024;
pub(super) const K_SHELL_OPT_SILENT: i32 = 8;
const K_OPT_SUFFIXES: i32 = 295;

#[cfg(unix)]
const PLATFORM: u32 = UNIX;
#[cfg(windows)]
const PLATFORM: u32 = BACKSLASH | WINDOWS;

#[cfg(unix)]
pub(super) const PATHSEP_STR: *const u8 = c"/".as_ptr().cast();
#[cfg(windows)]
pub(super) const PATHSEP_STR: *const u8 = c"\\".as_ptr().cast();

#[cfg(unix)]
const PATHSEP_CHAR: core::ffi::c_char = b'/' as core::ffi::c_char;
#[cfg(windows)]
const PATHSEP_CHAR: core::ffi::c_char = b'\\' as core::ffi::c_char;

#[cfg(unix)]
const ENV_SEPCHAR: core::ffi::c_char = b':' as core::ffi::c_char;
#[cfg(windows)]
const ENV_SEPCHAR: core::ffi::c_char = b';' as core::ffi::c_char;

pub(super) unsafe extern "C" fn path_link_exists(name: *const u8) -> bool {
    unsafe {
        let mut info = crate::filesystem::Stat::default();
        crate::filesystem::reovim_os_fileinfo_link(name, &mut info)
    }
}

pub(super) unsafe extern "C" fn path_link_id(name: *const u8, id: *mut FileId) -> bool {
    unsafe {
        let mut info = crate::filesystem::Stat::default();
        if !crate::filesystem::reovim_os_fileinfo_link(name, &mut info) {
            return false;
        }
        os_fileinfo_id(&info, id);
        true
    }
}

pub(super) unsafe extern "C-unwind" fn path_breakcheck() {
    unsafe { os_breakcheck() }
}

unsafe extern "C" fn path_pstrcmp(a: *const c_void, b: *const c_void) -> i32 {
    unsafe { compare::reovim_path_compare_slots(a.cast(), b.cast(), PLATFORM) }
}

pub(super) unsafe extern "C" fn path_sort(names: *mut *mut u8, count: usize) {
    unsafe {
        qsort(
            names.cast(),
            count,
            core::mem::size_of::<*mut u8>(),
            path_pstrcmp,
        );
    }
}

pub(super) unsafe extern "C" fn path_local_option() -> *mut u8 {
    unsafe {
        *((*(&raw const crate::startup::globals_retired::curbuf).cast::<*mut u8>())
            .add(BUF_B_P_PATH)
            .cast::<*mut u8>())
    }
}

pub(super) unsafe extern "C" fn path_buffer_file() -> *const u8 {
    unsafe {
        *((*(&raw const crate::startup::globals_retired::curbuf).cast::<*mut u8>())
            .add(BUF_B_FFNAME)
            .cast::<*const u8>())
    }
}

// SAFETY: this host table holds only immutable platform metadata.
unsafe impl Sync for NativePathHost {}

#[unsafe(no_mangle)]
pub static reovim_native_path_host: NativePathHost = NativePathHost {
    platform: PLATFORM,
    #[cfg(test)]
    alpha: isalpha,
};

macro_rules! entry {
    ($c:literal, $name:ident, ($($arg:ident: $ty:ty),*) -> $ret:ty, $body:expr) => {
        /// # Safety
        /// Retains the C entry point of the retired `path.c`; same contract as the C function.
        #[allow(unused_unsafe)]
        #[unsafe(export_name = $c)]
        pub unsafe extern "C" fn $name($($arg: $ty),*) -> $ret {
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
    (*(&raw const crate::startup::globals_retired::p_arshape).cast::<i32>()) != 0 && (*(&raw const crate::startup::globals_retired::p_tbidi).cast::<i32>()) == 0,
));
entry!("path_next_component", entry_path_next_component, (fname: *const u8) -> *const u8,
    reovim_path_next(fname, PLATFORM));
entry!("path_head_length", entry_path_head_length, () -> i32,
    search::reovim_path_head_length(PLATFORM));
entry!("is_path_head", entry_is_path_head, (path: *const u8) -> bool,
    reovim_path_head(path, PLATFORM, isalpha));
entry!("get_past_head", entry_get_past_head, (path: *const u8) -> *mut u8,
    reovim_path_past_head(path, PLATFORM, isalpha));
entry!("vim_ispathsep", entry_vim_ispathsep, (c: i32) -> bool,
    reovim_path_separator(c, PLATFORM, false));
entry!("vim_ispathsep_nocolon", entry_vim_ispathsep_nocolon, (c: i32) -> bool,
    reovim_path_separator(c, PLATFORM, true));
entry!("vim_ispathlistsep", entry_vim_ispathlistsep, (c: i32) -> bool,
    reovim_path_list_separator(c, PLATFORM));
entry!("shorten_dir_len", entry_shorten_dir_len, (s: *mut u8, trim_len: i32) -> (),
reovim_path_shorten_dir(
    s,
    trim_len,
    PLATFORM,
    isalpha,
    utf8proc_grapheme_break_stateful,
    (*(&raw const crate::startup::globals_retired::p_arshape).cast::<i32>()) != 0 && (*(&raw const crate::startup::globals_retired::p_tbidi).cast::<i32>()) == 0,
));
entry!("shorten_dir", entry_shorten_dir, (s: *mut u8) -> (),
reovim_path_shorten_dir(
    s,
    1,
    PLATFORM,
    isalpha,
    utf8proc_grapheme_break_stateful,
    (*(&raw const crate::startup::globals_retired::p_arshape).cast::<i32>()) != 0 && (*(&raw const crate::startup::globals_retired::p_tbidi).cast::<i32>()) == 0,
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
    directory::reovim_path_concat(f1, f2, sep, PLATFORM, PATHSEP_CHAR, &raw const reovim_allocation_host));
entry!("concat_fnames_realloc", entry_concat_fnames_realloc,
    (f1: *mut u8, f2: *const u8, sep: bool) -> *mut u8,
    directory::reovim_path_concat_realloc(f1, f2, sep, PLATFORM, PATHSEP_CHAR, &raw const reovim_allocation_host));
entry!("add_pathsep", entry_add_pathsep, (p: *mut u8) -> bool,
    reovim_native_path_host.add_pathsep(p));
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
    (*(&raw const crate::startup::globals_retired::p_arshape).cast::<i32>()) != 0 && (*(&raw const crate::startup::globals_retired::p_tbidi).cast::<i32>()) == 0,
));
entry_unwind!("gen_expand_wildcards", entry_gen_expand_wildcards,
    (num_pat: i32, pat: *mut *mut u8, num_file: *mut i32, file: *mut *mut *mut u8, flags: i32) -> i32,
    reovim_native_path_host.gen_expand_wildcards(num_pat, pat, num_file, file, flags));
entry!("FreeWild", entry_free_wild, (count: i32, files: *mut *mut u8) -> (),
    reovim_native_path_host.free_wild(count, files));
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
    reovim_native_path_host.path_with_extension(path, extension));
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
    let opt = ((*crate::host_tables::option()).option)(K_OPT_SUFFIXES);
    let su = **(opt
        .cast::<u8>()
        .add((*crate::host_tables::option()).option_var)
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
    ((&raw mut crate::startup::globals_retired::NameBuff).cast::<[u8; 4096]>()).cast(),
    MAXPATHL,
    ENV_SEPCHAR,
    PLATFORM,
    os_getenv,
));
