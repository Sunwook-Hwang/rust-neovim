//! Retired `eval/fs.c`: under REOVIM_RUST_CORE the C file no longer compiles.
//! Its C entry points and `reovim_fs_host` table live here.
#![allow(non_upper_case_globals)]
use super::*;

#[allow(clashing_extern_declarations)]
unsafe extern "C" {
    static reovim_window_host: crate::value::window::WindowHost;
    static reovim_value_host: ValueHost;
    static reovim_value_control_host: control::ControlHost;
    static reovim_expression_host: expression::ExpressionHost;
    static reovim_evaluator_host: expression::evaluator::EvaluatorHost;
    static reovim_user_function_host: expression::evaluator::userfunc::UserFunctionHost;
    static reovim_option_host: crate::options::OptionHost;
    static globaldir: *const u8;
    static curbuf: *mut u8;
    static current_sctx: i32;
    static e_invargNval: u8;

    fn changedir_func(new_dir: *mut u8, scope: i32) -> bool;
    fn os_rmdir(path: *const u8) -> i32;
    fn delete_recursive(name: *const u8) -> i32;
    fn os_fileinfo_fd(fd: i32, info: *mut crate::filesystem::Stat) -> bool;
    fn fileno(stream: *mut c_void) -> i32;
    #[cfg(unix)]
    fn fseeko(stream: *mut c_void, offset: i64, whence: i32) -> i32;
    #[cfg(windows)]
    fn _fseeki64(stream: *mut c_void, offset: i64, whence: i32) -> i32;
    fn vim_copyfile(from: *const u8, to: *const u8) -> i32;
    fn vim_rename(from: *const u8, to: *const u8) -> i32;
    fn find_file_in_path_option(
        ptr: *mut u8,
        len: usize,
        options: i32,
        first: i32,
        path_option: *mut u8,
        find_what: i32,
        rel_fname: *mut u8,
        suffixes: *mut u8,
        search_ctx: *mut *mut u8,
        dir: *mut *mut u8,
    ) -> *mut u8;
    fn vim_findfile_cleanup(ctx: *mut c_void);
    fn script_is_lua(sid: i32) -> bool;
    fn file_open(fp: *mut c_void, name: *const u8, flags: i32, mode: i32) -> i32;
    fn file_write(fp: *mut c_void, buf: *const u8, size: usize) -> isize;
    fn file_flush(fp: *mut c_void) -> i32;
    fn file_close(fp: *mut c_void, fsync: bool) -> i32;
    fn uv_strerror(err: i32) -> *const u8;
    fn os_mkdir_recurse(
        dir: *const u8,
        mode: i32,
        failed_dir: *mut *mut u8,
        err: *mut *mut u8,
    ) -> i32;
    fn vim_mkdir_emsg(name: *const u8, prot: i32) -> i32;
    fn readdir_core(
        gap: *mut GArray,
        path: *const u8,
        context: *mut c_void,
        checkitem: unsafe extern "C" fn(*mut c_void, *const u8) -> i64,
    ) -> i32;
    fn ExpandInit(xp: *mut c_void);
    fn file_pat_to_reg_pat(
        pat: *const u8,
        pat_end: *const u8,
        allow_dirs: *mut u8,
        no_bslash: i32,
    ) -> *mut u8;
    fn expand_env_save(src: *mut u8) -> *mut u8;
    fn simplify_filename(filename: *mut u8) -> usize;
    fn vim_tempname() -> *mut u8;
    fn semsg(fmt: *const u8, ...) -> bool;
    #[cfg(windows)]
    fn os_resolve_shortcut(fname: *const u8) -> *mut u8;
    #[cfg(windows)]
    fn os_is_reparse_point_include(fname: *const u8) -> bool;
}

const BUF_B_P_PATH: usize = 10840;
const BUF_B_FFNAME: usize = 160;
const XP_CONTEXT: usize = 8;
const XP_NUMFILES: usize = 80;
const XP_FILES: usize = 104;
const EXPAND_FILES: i32 = 2;
const K_OPT_PATH: i32 = 217;
const K_OPT_WILDIGNORECASE: i32 = 350;

unsafe fn option_var_ptr(opt_idx: i32) -> *mut c_void {
    unsafe {
        let opt = (reovim_option_host.option)(opt_idx);
        *(opt
            .cast::<u8>()
            .add(reovim_option_host.option_var)
            .cast::<*mut c_void>())
    }
}

unsafe extern "C" fn fs_lstat(path: *const u8, out: *mut FileData) -> bool {
    unsafe {
        let mut info = crate::filesystem::Stat::default();
        if !crate::filesystem::reovim_os_fileinfo_link(path, &mut info) {
            return false;
        }
        *out = FileData {
            mode: info.mode,
            size: info.size,
            time: info.modified_time().0,
        };
        true
    }
}

unsafe extern "C" fn fs_stream_info(stream: *mut c_void, out: *mut FileData) -> bool {
    unsafe {
        let mut info = crate::filesystem::Stat::default();
        if !os_fileinfo_fd(fileno(stream), &mut info) {
            return false;
        }
        *out = FileData {
            mode: info.mode,
            size: info.size,
            time: info.modified_time().0,
        };
        true
    }
}

unsafe extern "C" fn fs_stream_seek(stream: *mut c_void, offset: i64, whence: i32) -> i32 {
    #[cfg(unix)]
    {
        unsafe { fseeko(stream, offset, whence) }
    }
    #[cfg(windows)]
    {
        unsafe { _fseeki64(stream, offset, whence) }
    }
}

unsafe extern "C" fn fs_scope_error(scope: *const u8) {
    unsafe {
        semsg(
            crate::os_shell::reovim_text_gettext(&raw const e_invargNval),
            c"scope".as_ptr().cast::<u8>(),
            scope,
        );
    }
}

unsafe extern "C" fn fs_io_error(format: *const u8, error: i32, name: *const u8) {
    unsafe {
        let fmt = crate::os_shell::reovim_text_gettext(format);
        let err = uv_strerror(error);
        if name.is_null() {
            semsg(fmt, err);
        } else {
            semsg(fmt, name, err);
        }
    }
}

unsafe extern "C" fn fs_global_directory() -> *const u8 {
    unsafe { globaldir }
}

unsafe extern "C" fn fs_search_path() -> *const u8 {
    unsafe {
        let bp = *(curbuf.add(BUF_B_P_PATH).cast::<*const u8>());
        if !bp.is_null() && *bp != 0 {
            bp
        } else {
            *(option_var_ptr(K_OPT_PATH).cast::<*const u8>())
        }
    }
}

unsafe extern "C" fn fs_buffer_name() -> *const u8 {
    unsafe { *(curbuf.add(BUF_B_FFNAME).cast::<*const u8>()) }
}

unsafe extern "C" fn fs_lua_script() -> bool {
    unsafe { script_is_lua(current_sctx) }
}

unsafe extern "C" fn fs_expand_init(context: *mut c_void) {
    unsafe {
        ExpandInit(context);
        *(context.cast::<u8>().add(XP_CONTEXT).cast::<i32>()) = EXPAND_FILES;
    }
}

unsafe extern "C" fn fs_expand_count(context: *mut c_void) -> i32 {
    unsafe { *(context.cast::<u8>().add(XP_NUMFILES).cast::<i32>()) }
}

unsafe extern "C" fn fs_expand_files(context: *mut c_void) -> *mut *mut u8 {
    unsafe { *(context.cast::<u8>().add(XP_FILES).cast::<*mut *mut u8>()) }
}

unsafe extern "C" fn fs_wild_ignorecase() -> bool {
    unsafe { *(option_var_ptr(K_OPT_WILDIGNORECASE).cast::<i32>()) != 0 }
}

unsafe extern "C" fn fs_shortcut(path: *const u8) -> *mut u8 {
    #[cfg(windows)]
    {
        unsafe { os_resolve_shortcut(path) }
    }
    #[cfg(not(windows))]
    {
        let _ = path;
        ptr::null_mut()
    }
}

unsafe extern "C" fn fs_reparse(path: *const u8) -> bool {
    #[cfg(windows)]
    {
        unsafe { os_is_reparse_point_include(path) }
    }
    #[cfg(not(windows))]
    {
        let _ = path;
        false
    }
}

// SAFETY: `FsHost` holds immutable process-lifetime pointers and function pointers.
unsafe impl Sync for FsHost {}

static REOVIM_FS_HOST: FsHost = FsHost {
    window_owner: &raw const reovim_window_host,
    values: &raw const reovim_value_host,
    control: &raw const reovim_value_control_host,
    expression: &raw const reovim_expression_host,
    max_path: 4096,
    change_directory: changedir_func,
    scope_error: fs_scope_error,
    rmdir: os_rmdir,
    delete_recursive,
    lstat: fs_lstat,
    file_modes: [
        0xf000, 0x8000, 0x4000, 0xa000, 0x6000, 0x2000, 0x1000, 0xc000,
    ],
    copy_file: vim_copyfile,
    rename: vim_rename,
    invalid_argument: c"E474: Invalid argument".as_ptr().cast(),
    invalid_expression: c"E15: Invalid expression: \"%s\"".as_ptr().cast(),
    backslash: cfg!(windows),
    global_directory: fs_global_directory,
    search_path: fs_search_path,
    buffer_name: fs_buffer_name,
    find_path: find_file_in_path_option,
    search_cleanup: vim_findfile_cleanup,
    user: &raw const reovim_user_function_host,
    lua_script: fs_lua_script,
    file_open,
    file_write,
    file_flush,
    file_close,
    io_error: fs_io_error,
    write_error: c"E80: Error while writing: %s".as_ptr().cast(),
    mkdir_recurse: os_mkdir_recurse,
    mkdir_error: vim_mkdir_emsg,
    mkdir_failure: c"E739: Cannot create directory %s: %s".as_ptr().cast(),
    stream_info: fs_stream_info,
    stream_seek: fs_stream_seek,
    directory_error: c"E17: \"%s\" is a directory".as_ptr().cast(),
    open_error: c"E484: Can't open file %s".as_ptr().cast(),
    read_error: c"E485: Can't read file %s".as_ptr().cast(),
    seek_set: 0,
    seek_end: 2,
    evaluator: &raw const reovim_evaluator_host,
    value_index: 35,
    readdir: readdir_core,
    expand_init: fs_expand_init,
    expand_count: fs_expand_count,
    expand_files: fs_expand_files,
    wild_ignorecase: fs_wild_ignorecase,
    pattern_regex: file_pat_to_reg_pat,
    unix_paths: cfg!(unix),
    windows_paths: cfg!(windows),
    expand_env: expand_env_save,
    resolve_mode: if cfg!(windows) { 0 } else { 1 },
    shortcut: fs_shortcut,
    reparse: fs_reparse,
    simplify: simplify_filename,
    tempname: vim_tempname,
};

const HOST: *const FsHost = &raw const REOVIM_FS_HOST;

/// # Safety
/// Retains the `modify_fname` C entry point of the retired `eval/fs.c`.
#[unsafe(export_name = "modify_fname")]
pub unsafe extern "C" fn entry_modify_fname(
    src: *mut u8,
    tilde_file: bool,
    usedlen: *mut usize,
    fnamep: *mut *mut u8,
    bufp: *mut *mut u8,
    fnamelen: *mut usize,
) -> i32 {
    unsafe { reovim_fs_modify_fname(src, tilde_file, usedlen, fnamep, bufp, fnamelen, HOST) }
}

macro_rules! eval_entry {
    ($($c:literal => $entry:ident => $kernel:ident;)*) => {$(
        /// # Safety
        /// Retains the C entry point of the retired `eval/fs.c`; same contract as the C builtin.
        #[unsafe(export_name = $c)]
        pub unsafe extern "C" fn $entry(
            argvars: *mut Value,
            rettv: *mut Value,
            _fptr: *mut c_void,
        ) {
            unsafe { super::$kernel(argvars, rettv, HOST) }
        }
    )*};
}

eval_entry! {
    "f_browse" => entry_f_browse => reovim_fs_browse;
    "f_browsedir" => entry_f_browsedir => reovim_fs_browsedir;
    "f_chdir" => entry_f_chdir => reovim_fs_chdir;
    "f_delete" => entry_f_delete => reovim_fs_delete;
    "f_executable" => entry_f_executable => reovim_fs_executable;
    "f_exepath" => entry_f_exepath => reovim_fs_exepath;
    "f_filecopy" => entry_f_filecopy => reovim_fs_filecopy;
    "f_filereadable" => entry_f_filereadable => reovim_fs_filereadable;
    "f_filewritable" => entry_f_filewritable => reovim_fs_filewritable;
    "f_finddir" => entry_f_finddir => reovim_fs_finddir;
    "f_findfile" => entry_f_findfile => reovim_fs_findfile;
    "f_fnamemodify" => entry_f_fnamemodify => reovim_fs_fnamemodify;
    "f_getcwd" => entry_f_getcwd => reovim_fs_getcwd;
    "f_getfperm" => entry_f_getfperm => reovim_fs_getfperm;
    "f_getfsize" => entry_f_getfsize => reovim_fs_getfsize;
    "f_getftime" => entry_f_getftime => reovim_fs_getftime;
    "f_getftype" => entry_f_getftype => reovim_fs_getftype;
    "f_glob" => entry_f_glob => reovim_fs_glob;
    "f_glob2regpat" => entry_f_glob2regpat => reovim_fs_glob2regpat;
    "f_globpath" => entry_f_globpath => reovim_fs_globpath;
    "f_haslocaldir" => entry_f_haslocaldir => reovim_fs_haslocaldir;
    "f_isabsolutepath" => entry_f_isabsolutepath => reovim_fs_isabsolutepath;
    "f_isdirectory" => entry_f_isdirectory => reovim_fs_isdirectory;
    "f_mkdir" => entry_f_mkdir => reovim_fs_mkdir;
    "f_pathshorten" => entry_f_pathshorten => reovim_fs_pathshorten;
    "f_readblob" => entry_f_readblob => reovim_fs_readblob;
    "f_readdir" => entry_f_readdir => reovim_fs_readdir;
    "f_readfile" => entry_f_readfile => reovim_fs_readfile;
    "f_rename" => entry_f_rename => reovim_fs_rename;
    "f_resolve" => entry_f_resolve => reovim_fs_resolve;
    "f_simplify" => entry_f_simplify => reovim_fs_simplify;
    "f_tempname" => entry_f_tempname => reovim_fs_tempname;
    "f_writefile" => entry_f_writefile => reovim_fs_writefile;
}
