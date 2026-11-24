//! Retired `eval/fs.c`: under REOVIM_RUST_CORE the C file no longer compiles.
//! Its C entry points and `reovim_fs_host` table live here.
#![allow(non_upper_case_globals)]
use super::*;

pub(super) use crate::command::ex_docmd_retired::{changedir_func, vim_mkdir_emsg};
pub(super) use crate::completion::retired::ExpandInit;
use crate::ffi::libuv::uv_strerror;
pub(super) use crate::fileio::retired::{
    c_delete_recursive as delete_recursive, c_file_pat_to_reg_pat as file_pat_to_reg_pat,
    c_vim_copyfile as vim_copyfile, c_vim_rename as vim_rename, c_vim_tempname as vim_tempname,
};
pub(super) use crate::filesystem::operations::{
    os_mkdir_recurse_c as os_mkdir_recurse, reovim_os_rmdir as os_rmdir,
};
#[cfg(windows)]
pub(super) use crate::filesystem::windows_links::{
    reovim_os_is_reparse_point_include as os_is_reparse_point_include,
    reovim_os_resolve_shortcut as os_resolve_shortcut,
};
use crate::options::retired::REOVIM_OPTION_HOST as reovim_option_host;
pub(super) use crate::paths::file_search::{find_file_in_path_option, vim_findfile_cleanup};
pub(super) use crate::paths::retired::entry_simplify_filename as simplify_filename;
use crate::runtime::retired::c_script_is_lua as script_is_lua;
pub(super) use crate::value::expression::evaluator::retired::hosts::reovim_expression_host;
pub(super) use crate::value::expression::evaluator::userfunc::retired::reovim_user_function_host;
pub(super) use crate::value::expression::evaluator::vars::retired::reovim_evaluator_host;
pub(super) use crate::value::typval_retired::{reovim_value_control_host, reovim_value_host};
pub(super) use crate::value::window::reovim_window_host;

#[inline]
pub(super) unsafe fn file_open(fp: *mut c_void, name: *const u8, flags: i32, mode: i32) -> i32 {
    unsafe { crate::filesystem::buffered::entry_file_open(fp.cast(), name, flags, mode) }
}
#[inline]
pub(super) unsafe fn file_write(fp: *mut c_void, buf: *const u8, size: usize) -> isize {
    unsafe { crate::filesystem::buffered::entry_file_write(fp.cast(), buf, size) }
}
#[inline]
pub(super) unsafe fn file_flush(fp: *mut c_void) -> i32 {
    unsafe { crate::filesystem::buffered::entry_file_flush(fp.cast()) }
}
#[inline]
pub(super) unsafe fn file_close(fp: *mut c_void, fsync: bool) -> i32 {
    unsafe { crate::filesystem::buffered::entry_file_close(fp.cast(), fsync) }
}
#[inline]
pub(super) unsafe fn readdir_core(
    gap: *mut GArray,
    path: *const u8,
    context: *mut c_void,
    checkitem: unsafe extern "C" fn(*mut c_void, *const u8) -> i64,
) -> i32 {
    struct CheckCtx {
        context: *mut c_void,
        checkitem: unsafe extern "C" fn(*mut c_void, *const u8) -> i64,
    }
    unsafe extern "C-unwind" fn adapter(ctx: *mut c_void, name: *const u8) -> i32 {
        unsafe {
            let ctx = &*ctx.cast::<CheckCtx>();
            (ctx.checkitem)(ctx.context, name) as i32
        }
    }
    let mut ctx = CheckCtx { context, checkitem };
    unsafe {
        crate::fileio::retired::c_readdir_core(gap, path, (&raw mut ctx).cast(), Some(adapter))
    }
}
#[inline]
pub(super) unsafe fn expand_env_save(src: *mut u8) -> *mut u8 {
    unsafe { crate::environment::expand::expand_env_save(src.cast_const()) }
}

#[allow(clashing_extern_declarations)]
unsafe extern "C" {
    pub(super) fn os_fileinfo_fd(fd: i32, info: *mut crate::filesystem::Stat) -> bool;
    pub(super) fn fileno(stream: *mut c_void) -> i32;
    #[cfg(unix)]
    pub(super) fn fseeko(stream: *mut c_void, offset: i64, whence: i32) -> i32;
    #[cfg(windows)]
    pub(super) fn _fseeki64(stream: *mut c_void, offset: i64, whence: i32) -> i32;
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
        let opt = crate::options::retired::get_option(opt_idx);
        let host = &*(&raw const reovim_option_host).cast::<crate::options::OptionHost>();
        *(opt.cast::<u8>().add(host.option_var).cast::<*mut c_void>())
    }
}

pub(super) unsafe extern "C" fn fs_lstat(path: *const u8, out: *mut FileData) -> bool {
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

pub(super) unsafe extern "C" fn fs_stream_info(stream: *mut c_void, out: *mut FileData) -> bool {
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

pub(super) unsafe extern "C" fn fs_stream_seek(
    stream: *mut c_void,
    offset: i64,
    whence: i32,
) -> i32 {
    #[cfg(unix)]
    {
        unsafe { fseeko(stream, offset, whence) }
    }
    #[cfg(windows)]
    {
        unsafe { _fseeki64(stream, offset, whence) }
    }
}

pub(super) unsafe extern "C" fn fs_scope_error(scope: *const u8) {
    unsafe {
        crate::message::semsg_fmt(
            crate::os_shell::reovim_text_gettext(
                (&raw const crate::startup::globals_retired::e_invargNval).cast(),
            ),
            &[
                crate::message::FormatArg::Str(c"scope".as_ptr().cast::<u8>()),
                crate::message::FormatArg::Str(scope),
            ],
        );
    }
}

pub(super) unsafe extern "C" fn fs_io_error(format: *const u8, error: i32, name: *const u8) {
    unsafe {
        let fmt = crate::os_shell::reovim_text_gettext(format);
        let err = uv_strerror(error);
        if name.is_null() {
            crate::message::semsg_fmt(fmt, &[crate::message::FormatArg::Str(err)]);
        } else {
            crate::message::semsg_fmt(
                fmt,
                &[
                    crate::message::FormatArg::Str(name),
                    crate::message::FormatArg::Str(err),
                ],
            );
        }
    }
}

pub(super) unsafe extern "C" fn fs_global_directory() -> *const u8 {
    unsafe { *(&raw const crate::startup::globals_retired::globaldir).cast::<*const u8>() }
}

pub(super) unsafe extern "C" fn fs_search_path() -> *const u8 {
    unsafe {
        let curbuf = *(&raw const crate::startup::globals_retired::curbuf).cast::<*mut u8>();
        let bp = *(curbuf.add(BUF_B_P_PATH).cast::<*const u8>());
        if !bp.is_null() && *bp != 0 {
            bp
        } else {
            *(option_var_ptr(K_OPT_PATH).cast::<*const u8>())
        }
    }
}

pub(super) unsafe extern "C" fn fs_buffer_name() -> *const u8 {
    unsafe {
        let curbuf = *(&raw const crate::startup::globals_retired::curbuf).cast::<*mut u8>();
        *(curbuf.add(BUF_B_FFNAME).cast::<*const u8>())
    }
}

pub(super) unsafe extern "C" fn fs_lua_script() -> bool {
    unsafe {
        script_is_lua(*(&raw const crate::startup::globals_retired::current_sctx).cast::<i32>())
    }
}

pub(super) unsafe extern "C" fn fs_expand_init(context: *mut c_void) {
    unsafe {
        ExpandInit(context);
        *(context.cast::<u8>().add(XP_CONTEXT).cast::<i32>()) = EXPAND_FILES;
    }
}

pub(super) unsafe extern "C" fn fs_expand_count(context: *mut c_void) -> i32 {
    unsafe { *(context.cast::<u8>().add(XP_NUMFILES).cast::<i32>()) }
}

pub(super) unsafe extern "C" fn fs_expand_files(context: *mut c_void) -> *mut *mut u8 {
    unsafe { *(context.cast::<u8>().add(XP_FILES).cast::<*mut *mut u8>()) }
}

pub(super) unsafe extern "C" fn fs_wild_ignorecase() -> bool {
    unsafe { *(option_var_ptr(K_OPT_WILDIGNORECASE).cast::<i32>()) != 0 }
}

pub(super) unsafe extern "C" fn fs_shortcut(path: *const u8) -> *mut u8 {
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

pub(super) unsafe extern "C" fn fs_reparse(path: *const u8) -> bool {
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
    unsafe { reovim_fs_modify_fname(src, tilde_file, usedlen, fnamep, bufp, fnamelen) }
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
            unsafe { super::$kernel(argvars, rettv) }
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
