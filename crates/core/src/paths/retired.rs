//! Retired `path.c`: under REOVIM_RUST_CORE the C file no longer compiles.
//! Its C entry points and `reovim_native_path_host` live here.
#![allow(non_upper_case_globals)]
use super::compare::CompareHost;
use super::expand::ExpandHost;
use super::generate::GenerateHost;
use super::identity::{FileId, IdentityHost};
use super::resolve::ResolveHost;
use super::tree::TreeHost;
use super::wildcard::WildHost;
use super::*;
use crate::allocation::AllocationHost;
use crate::fileio::patterns::PatternHost;
use crate::garray::{ArrayHost, GArray};
use crate::options::OptionHost;
use core::ffi::c_void;

#[allow(clashing_extern_declarations)]
unsafe extern "C" {
    static reovim_allocation_host: AllocationHost;
    static reovim_option_host: OptionHost;
    static reovim_array_host: ArrayHost;
    static reovim_mbyte_host: crate::value::mbyte::MbyteHost;
    static reovim_filename_host: crate::command::filename::FilenameHost;
    static reovim_file_pattern_host: PatternHost;
    static curbuf: *mut u8;
    static p_arshape: i32;
    static p_tbidi: i32;
    static mut emsg_off: i32;
    static mut emsg_silent: i32;
    static got_int: bool;
    static mut NameBuff: [u8; 4096];

    fn isalpha(c: i32) -> i32;
    fn qsort(
        base: *mut c_void,
        nmemb: usize,
        size: usize,
        compar: unsafe extern "C" fn(*const c_void, *const c_void) -> i32,
    );
    fn utf8proc_grapheme_break_stateful(c1: i32, c2: i32, state: *mut i32) -> bool;
    fn utf8proc_decompose_char(
        c: i32,
        dst: *mut i32,
        bufsize: isize,
        options: i32,
        last_boundclass: *mut i32,
    ) -> isize;
    fn os_dirname(buf: *mut u8, len: usize) -> i32;
    fn os_realpath(name: *const u8, buf: *mut u8, len: usize) -> *mut u8;
    fn os_path_exists(path: *const u8) -> bool;
    fn os_fileinfo_id(info: *const crate::filesystem::Stat, id: *mut FileId);
    fn os_isdir(name: *const u8) -> bool;
    fn os_can_exe(name: *const u8, abspath: *mut *mut u8, force: bool) -> bool;
    fn os_fileid(path: *const u8, id: *mut FileId) -> bool;
    fn os_scandir(dir: *mut c_void, path: *const u8) -> bool;
    fn os_scandir_next(dir: *mut c_void) -> *const u8;
    fn os_closedir(dir: *mut c_void);
    fn os_file_is_readable(name: *const u8) -> bool;
    fn os_getenv(name: *const u8) -> *mut u8;
    fn os_breakcheck();
    fn expand_env(src: *mut u8, dst: *mut u8, dstlen: i32) -> usize;
    #[cfg(windows)]
    fn _getdrive() -> i32;
}

#[allow(clashing_extern_declarations)]
unsafe extern "C-unwind" {
    fn os_expand_wildcards(
        num_pat: i32,
        pat: *mut *mut u8,
        num_file: *mut i32,
        file: *mut *mut *mut u8,
        flags: i32,
    ) -> i32;
    fn eval_to_string(arg: *mut u8, convert: bool, use_sandbox: bool) -> *mut u8;
    fn get_cmd_output(cmd: *mut u8, infile: *mut u8, flags: i32, ret_len: *mut usize) -> *mut u8;
    fn expand_env_save_opt(src: *mut u8, one: bool) -> *mut u8;
    fn globpath(path: *mut u8, file: *mut u8, ga: *mut GArray, expand_options: i32, dirs: bool);
}

#[repr(C, align(8))]
struct DirectoryStorage([u8; 456]);

const MAXPATHL: usize = 4096;
const BUF_B_P_PATH: usize = 10840;
const BUF_B_FFNAME: usize = 160;
const UTF8PROC_CASEFOLD: i32 = 1024;
const K_SHELL_OPT_SILENT: i32 = 8;
const K_OPT_SUFFIXES: i32 = 295;

#[cfg(unix)]
const PLATFORM: u32 = UNIX;
#[cfg(windows)]
const PLATFORM: u32 = BACKSLASH | WINDOWS;

#[cfg(unix)]
const PATHSEP_STR: *const u8 = c"/".as_ptr().cast();
#[cfg(windows)]
const PATHSEP_STR: *const u8 = c"\\".as_ptr().cast();

#[cfg(unix)]
const PATHSEP_CHAR: core::ffi::c_char = b'/' as core::ffi::c_char;
#[cfg(windows)]
const PATHSEP_CHAR: core::ffi::c_char = b'\\' as core::ffi::c_char;

#[cfg(unix)]
const ENV_SEPCHAR: core::ffi::c_char = b':' as core::ffi::c_char;
#[cfg(windows)]
const ENV_SEPCHAR: core::ffi::c_char = b';' as core::ffi::c_char;

unsafe extern "C" fn path_link_exists(name: *const u8) -> bool {
    unsafe {
        let mut info = crate::filesystem::Stat::default();
        crate::filesystem::reovim_os_fileinfo_link(name, &mut info)
    }
}

unsafe extern "C" fn path_link_id(name: *const u8, id: *mut FileId) -> bool {
    unsafe {
        let mut info = crate::filesystem::Stat::default();
        if !crate::filesystem::reovim_os_fileinfo_link(name, &mut info) {
            return false;
        }
        os_fileinfo_id(&info, id);
        true
    }
}

unsafe extern "C-unwind" fn path_breakcheck() {
    unsafe { os_breakcheck() }
}

unsafe extern "C" fn path_pstrcmp(a: *const c_void, b: *const c_void) -> i32 {
    unsafe { compare::reovim_path_compare_slots(a.cast(), b.cast(), PLATFORM, &PATH_COMPARE_HOST) }
}

unsafe extern "C" fn path_sort(names: *mut *mut u8, count: usize) {
    unsafe {
        qsort(
            names.cast(),
            count,
            core::mem::size_of::<*mut u8>(),
            path_pstrcmp,
        );
    }
}

unsafe extern "C" fn path_local_option() -> *mut u8 {
    unsafe { *(curbuf.add(BUF_B_P_PATH).cast::<*mut u8>()) }
}

unsafe extern "C" fn path_buffer_file() -> *const u8 {
    unsafe { *(curbuf.add(BUF_B_FFNAME).cast::<*const u8>()) }
}

// SAFETY: these host tables hold immutable process-lifetime pointers and function pointers.
unsafe impl Sync for ResolveHost {}
unsafe impl Sync for CompareHost {}
unsafe impl Sync for WildHost {}
unsafe impl Sync for IdentityHost {}
unsafe impl Sync for ExpandHost {}
unsafe impl Sync for TreeHost {}
unsafe impl Sync for GenerateHost {}
unsafe impl Sync for NativePathHost {}

static PATH_RESOLVE_HOST: ResolveHost = ResolveHost {
    maxpath: MAXPATHL,
    pathsep: PATHSEP_STR,
    allocation: &raw const reovim_allocation_host,
    cwd: os_dirname,
    realpath: os_realpath,
    adjust_slashes: None,
    #[cfg(any(target_os = "macos", windows))]
    fix_case: Some(entry_path_fix_case),
    #[cfg(not(any(target_os = "macos", windows)))]
    fix_case: None,
};

static PATH_COMPARE_HOST: CompareHost = CompareHost {
    options: &raw const reovim_option_host,
    breaks: utf8proc_grapheme_break_stateful,
    alpha: isalpha,
    ignore_case: ptr::null(),
    fold_option: UTF8PROC_CASEFOLD,
    decompose: utf8proc_decompose_char,
    #[cfg(windows)]
    current_drive: Some(_getdrive),
    #[cfg(not(windows))]
    current_drive: None,
};

static PATH_WILD_HOST: WildHost = WildHost {
    resolve: &raw const PATH_RESOLVE_HOST,
    arrays: &raw const reovim_array_host,
    illegal: ptr::null(),
    opposite_separator: ptr::null(),
    exists: os_path_exists,
    link_exists: path_link_exists,
    is_directory: os_isdir,
    executable: os_can_exe,
    eval: eval_to_string,
    shell_output: get_cmd_output,
    shell_silent: K_SHELL_OPT_SILENT,
};

static PATH_IDENTITY_HOST: IdentityHost = IdentityHost {
    resolve: &raw const PATH_RESOLVE_HOST,
    mbyte: &raw const reovim_mbyte_host,
    breaks: utf8proc_grapheme_break_stateful,
    stat: os_fileid,
    lstat: path_link_id,
    expand: expand_env,
    compare: &raw const PATH_COMPARE_HOST,
    scan: os_scandir,
    next: os_scandir_next,
    close: os_closedir,
};

static PATH_EXPAND_HOST: ExpandHost = ExpandHost {
    wild: &raw const PATH_WILD_HOST,
    compare: &raw const PATH_COMPARE_HOST,
    identity: &raw const PATH_IDENTITY_HOST,
    filename: &raw const reovim_filename_host,
    text: &raw const crate::value::expression::text::retired::reovim_text_host,
    wildignore: ptr::null(),
    suffixes: ptr::null(),
    emsg_off: &raw mut emsg_off,
    interrupted: &raw const got_int,
    native: &raw const reovim_native_path_host,
    patterns: &raw const reovim_file_pattern_host,
    glob: globpath,
};

static PATH_TREE_HOST: TreeHost = TreeHost {
    expand: &raw const PATH_EXPAND_HOST,
    directory_size: core::mem::size_of::<DirectoryStorage>(),
    silent: &raw mut emsg_silent,
    breakcheck: path_breakcheck,
    readable: os_file_is_readable,
    pattern: &raw const reovim_file_pattern_host,
    sort: path_sort,
};

static PATH_GENERATE_HOST: GenerateHost = GenerateHost {
    tree: &raw const PATH_TREE_HOST,
    local_path: path_local_option,
    buffer_file: path_buffer_file,
    path: ptr::null(),
    cdpath: ptr::null(),
    cmp: entry_path_fnamencmp,
    expand_env: expand_env_save_opt,
    #[cfg(unix)]
    special: c"`'{".as_ptr().cast(),
    #[cfg(not(unix))]
    special: ptr::null(),
    #[cfg(unix)]
    shell: Some(os_expand_wildcards),
    #[cfg(not(unix))]
    shell: None,
};

#[unsafe(no_mangle)]
pub static reovim_native_path_host: NativePathHost = NativePathHost {
    platform: PLATFORM,
    resolve: &raw const PATH_RESOLVE_HOST,
    compare: &raw const PATH_COMPARE_HOST,
    generate: &raw const PATH_GENERATE_HOST,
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
        &PATH_IDENTITY_HOST,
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
    p_arshape != 0 && p_tbidi == 0,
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
    p_arshape != 0 && p_tbidi == 0,
));
entry!("shorten_dir", entry_shorten_dir, (s: *mut u8) -> (),
reovim_path_shorten_dir(
    s,
    1,
    PLATFORM,
    isalpha,
    utf8proc_grapheme_break_stateful,
    p_arshape != 0 && p_tbidi == 0,
));
entry!("dir_of_file_exists", entry_dir_of_file_exists, (fname: *mut u8) -> bool,
    directory::reovim_path_directory_exists(fname, PLATFORM, isalpha, os_isdir));
entry!("path_fnamecmp", entry_path_fnamecmp, (f1: *const u8, f2: *const u8) -> i32,
    compare::reovim_path_fnamecmp(f1, f2, PLATFORM, &PATH_COMPARE_HOST));
entry!("path_fnamencmp", entry_path_fnamencmp,
    (f1: *const u8, f2: *const u8, len: usize) -> i32,
    compare::reovim_path_fnamencmp(f1, f2, len, PLATFORM, &PATH_COMPARE_HOST));
entry!("concat_fnames", entry_concat_fnames,
    (f1: *const u8, f2: *const u8, sep: bool) -> *mut u8,
    directory::reovim_path_concat(f1, f2, sep, PLATFORM, PATHSEP_CHAR, &raw const reovim_allocation_host));
entry!("concat_fnames_realloc", entry_concat_fnames_realloc,
    (f1: *mut u8, f2: *const u8, sep: bool) -> *mut u8,
    directory::reovim_path_concat_realloc(f1, f2, sep, PLATFORM, PATHSEP_CHAR, &raw const reovim_allocation_host));
entry!("add_pathsep", entry_add_pathsep, (p: *mut u8) -> bool,
    reovim_native_path_host.add_pathsep(p));
entry!("FullName_save", entry_full_name_save, (fname: *const u8, force: bool) -> *mut u8,
    resolve::reovim_path_save_full_name(fname, force, PLATFORM, &PATH_RESOLVE_HOST));
entry!("save_abs_path", entry_save_abs_path, (name: *const u8) -> *mut u8,
    resolve::reovim_path_save_absolute(name, PLATFORM, &PATH_RESOLVE_HOST));
entry!("path_has_wildcard", entry_path_has_wildcard, (p: *const u8) -> bool,
    reovim_path_wild(p, PLATFORM, 0));
entry!("path_has_exp_wildcard", entry_path_has_exp_wildcard, (p: *const u8) -> bool,
    reovim_path_wild(p, PLATFORM, 1));
entry!("gettail_dir", entry_gettail_dir, (fname: *const u8) -> *const u8,
directory::reovim_path_directory_end(
    fname,
    PLATFORM,
    utf8proc_grapheme_break_stateful,
    p_arshape != 0 && p_tbidi == 0,
));
entry_unwind!("gen_expand_wildcards", entry_gen_expand_wildcards,
    (num_pat: i32, pat: *mut *mut u8, num_file: *mut i32, file: *mut *mut *mut u8, flags: i32) -> i32,
    reovim_native_path_host.gen_expand_wildcards(num_pat, pat, num_file, file, flags));
entry!("FreeWild", entry_free_wild, (count: i32, files: *mut *mut u8) -> (),
    reovim_native_path_host.free_wild(count, files));
entry!("addfile", entry_addfile, (gap: *mut GArray, f: *mut u8, flags: i32) -> (),
    wildcard::reovim_path_add_file(gap, f, flags, PLATFORM, &PATH_WILD_HOST));
entry!("simplify_filename", entry_simplify_filename, (filename: *mut u8) -> usize,
    identity::reovim_path_simplify(filename, PLATFORM, &PATH_IDENTITY_HOST));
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
    resolve::reovim_path_full_name(fname, buf, len, force, PLATFORM, &PATH_RESOLVE_HOST));
entry!("fix_fname", entry_fix_fname, (fname: *const u8) -> *mut u8,
    resolve::reovim_path_fix_name(fname, PLATFORM, &PATH_RESOLVE_HOST));
entry!("path_fix_case", entry_path_fix_case, (name: *mut u8) -> (), {
    let mut dir = DirectoryStorage([0; 456]);
    let mut candidate = [0u8; MAXPATHL + 1];
    identity::reovim_path_fix_case(
        name,
        candidate.as_mut_ptr(),
        (&raw mut dir).cast(),
        &PATH_IDENTITY_HOST,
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
        &PATH_COMPARE_HOST,
        &PATH_RESOLVE_HOST,
    )
});
entry!("pathcmp", entry_pathcmp, (p: *const u8, q: *const u8, maxlen: i32) -> i32,
    compare::reovim_path_compare(p, q, maxlen, PLATFORM, &PATH_COMPARE_HOST));
entry!("path_try_shorten_fname", entry_path_try_shorten_fname, (full_path: *mut u8) -> *mut u8,
    search::reovim_path_try_shorten(full_path, PLATFORM, isalpha, entry_path_fnamencmp, &PATH_RESOLVE_HOST));
entry!("path_shorten_fname", entry_path_shorten_fname,
    (full_path: *mut u8, dir_name: *mut u8) -> *mut u8,
    reovim_path_shorten(full_path, dir_name, PLATFORM, isalpha, entry_path_fnamencmp));
entry_unwind!("expand_wildcards_eval", entry_expand_wildcards_eval,
    (pat: *mut *mut u8, num_file: *mut i32, file: *mut *mut *mut u8, flags: i32) -> i32,
    expand::reovim_path_expand_eval(pat, num_file, file, flags, PLATFORM, &PATH_EXPAND_HOST));
entry_unwind!("expand_wildcards", entry_expand_wildcards,
    (num_pat: i32, pat: *mut *mut u8, num_files: *mut i32, files: *mut *mut *mut u8, flags: i32) -> i32,
    expand::reovim_path_expand_wildcards(num_pat, pat, num_files, files, flags, PLATFORM, &PATH_EXPAND_HOST));
entry!("match_suffix", entry_match_suffix, (fname: *mut u8) -> bool, {
    let opt = (reovim_option_host.option)(K_OPT_SUFFIXES);
    let su = **(opt
        .cast::<u8>()
        .add(reovim_option_host.option_var)
        .cast::<*const *mut u8>());
    compare::reovim_path_match_suffix(fname, su, PLATFORM, &PATH_COMPARE_HOST)
});
entry!("path_full_dir_name", entry_path_full_dir_name,
    (directory: *mut u8, buffer: *mut u8, len: usize) -> i32,
    resolve::reovim_path_full_directory(directory, buffer, len, PLATFORM, &PATH_RESOLVE_HOST));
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
    (&raw mut NameBuff).cast(),
    MAXPATHL,
    ENV_SEPCHAR,
    PLATFORM,
    os_getenv,
    &PATH_WILD_HOST,
));
