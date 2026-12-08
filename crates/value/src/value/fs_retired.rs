//! Retired `eval/fs.c`: under REOVIM_RUST_CORE the C file no longer compiles.
//! Its C entry points and `reovim_fs_host` table live here.
#![allow(non_upper_case_globals)]
use super::*;

pub(super) use crate::completion::retired::ExpandInit;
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
pub(super) use crate::paths::file_search::{find_file_in_path_option, vim_findfile_cleanup};
pub(super) use crate::paths::retired::entry_simplify_filename as simplify_filename;
use crate::runtime::retired::c_script_is_lua as script_is_lua;
use crate::runtime_rs::uv::error::UvError;
pub(super) use crate::upcalls_l4_eval::{
    reovim_upcall_l4e_cmd_changedir_func as changedir_func,
    reovim_upcall_l4e_cmd_vim_mkdir_emsg as vim_mkdir_emsg,
};

#[inline]
pub unsafe fn expand_env_save(src: *mut u8) -> *mut u8 {
    // SAFETY: Caller passes a valid NUL-terminated string pointer.
    unsafe { crate::environment::expand::expand_env_save(src.cast_const()) }
}

#[cfg(windows)]
pub(super) use crate::ffi::libc_ext::_fseeki64;
pub(super) use crate::ffi::libc_ext::fileno;
#[cfg(unix)]
pub(super) use crate::ffi::libc_ext::fseeko;
pub(super) use crate::filesystem::reovim_os_fileinfo_fd as os_fileinfo_fd;

use crate::options::ids::{K_OPT_PATH, K_OPT_WILDIGNORECASE};

#[repr(C)]
struct OptionVarHeader {
    _head: [u8; crate::options::OPTION_VAR],
    var: *mut c_void,
}

const _: () = assert!(core::mem::offset_of!(OptionVarHeader, var) == crate::options::OPTION_VAR);

fn option_var_ptr(opt_idx: i32) -> *mut c_void {
    // SAFETY: `opt_idx` is a valid option ID on the editor main thread; `OptionVarHeader` matches the `vimoption_T::var` ABI offset.
    unsafe { (*crate::options::retired::get_option(opt_idx).cast::<OptionVarHeader>()).var }
}

pub(super) fn fs_lstat(path: &core::ffi::CStr) -> Option<FileData> {
    let mut info = crate::filesystem::Stat::default();
    // SAFETY: `path` is guaranteed NUL-terminated and `info` is writable `Stat` storage.
    unsafe { crate::filesystem::reovim_os_fileinfo_link(path.as_ptr().cast(), &mut info) }
        .then(|| FileData::from_stat(&info))
}

pub(super) unsafe fn fs_stream_info(stream: *mut c_void) -> Option<FileData> {
    let mut info = crate::filesystem::Stat::default();
    // SAFETY: Caller passes a valid `FILE*` stream.
    unsafe { os_fileinfo_fd(fileno(stream), &mut info) }.then(|| FileData::from_stat(&info))
}

pub(super) unsafe extern "C" fn fs_stream_seek(
    stream: *mut c_void,
    offset: i64,
    whence: i32,
) -> i32 {
    #[cfg(unix)]
    {
        // SAFETY: Caller passes a valid `FILE*` stream on the editor main thread.
        unsafe { fseeko(stream, offset, whence) }
    }
    #[cfg(windows)]
    {
        // SAFETY: Caller passes a valid `FILE*` stream on the editor main thread.
        unsafe { _fseeki64(stream, offset, whence) }
    }
}

pub(super) fn fs_scope_error(scope: &core::ffi::CStr) {
    // SAFETY: `scope` is a valid NUL-terminated `CStr` and `e_invargNval` is a static error format on the main thread.
    unsafe {
        crate::message::semsg_fmt(
            crate::os_shell::reovim_text_gettext(
                (&raw const crate::startup::globals_retired::e_invargNval).cast(),
            ),
            &[
                crate::message::FormatArg::Str(c"scope".as_ptr().cast::<u8>()),
                crate::message::FormatArg::Str(scope.as_ptr().cast::<u8>()),
            ],
        );
    }
}

pub(super) fn fs_io_error(format: &core::ffi::CStr, error: i32, name: Option<&core::ffi::CStr>) {
    // SAFETY: `format` and `name` (if present) are valid NUL-terminated `CStr`s on the main thread.
    unsafe {
        let fmt = crate::os_shell::reovim_text_gettext(format.as_ptr().cast());
        let err = UvError(error).message_ptr();
        match name {
            None => crate::message::semsg_fmt(fmt, &[crate::message::FormatArg::Str(err)]),
            Some(name) => crate::message::semsg_fmt(
                fmt,
                &[
                    crate::message::FormatArg::Str(name.as_ptr().cast()),
                    crate::message::FormatArg::Str(err),
                ],
            ),
        };
    }
}

pub(super) extern "C" fn fs_global_directory() -> *const u8 {
    // SAFETY: Reads main-thread `globaldir` option pointer.
    unsafe {
        *crate::startup::globals_retired::globaldir
            .get()
            .cast_const()
            .cast::<*const u8>()
    }
}

pub(super) extern "C" fn fs_search_path() -> *const u8 {
    let bp = crate::value::window::host::curbuf_live().map_or(ptr::null(), |b| {
        b.read(reovim_base::typed_refs::buf::PATH).cast_const()
    });
    // SAFETY: `bp` is null or a valid NUL-terminated `b_p_path`; `K_OPT_PATH` is a valid string option.
    unsafe {
        if !bp.is_null() && *bp != 0 {
            bp
        } else {
            *(option_var_ptr(K_OPT_PATH).cast::<*const u8>())
        }
    }
}

pub(super) extern "C" fn fs_buffer_name() -> *const u8 {
    crate::value::window::host::curbuf_live().map_or(ptr::null(), |b| {
        b.read(reovim_base::typed_refs::buf::FULL_NAME).cast_const()
    })
}

pub(super) extern "C" fn fs_lua_script() -> bool {
    // SAFETY: Reads main-thread `current_sctx` script context ID.
    unsafe {
        script_is_lua(
            *crate::startup::globals_retired::current_sctx
                .get()
                .cast_const()
                .cast::<i32>(),
        )
    }
}

pub(super) extern "C" fn fs_wild_ignorecase() -> bool {
    // SAFETY: Reads main-thread `K_OPT_WILDIGNORECASE` boolean option.
    unsafe { *(option_var_ptr(K_OPT_WILDIGNORECASE).cast::<i32>()) != 0 }
}

pub(super) fn fs_shortcut(path: &core::ffi::CStr) -> *mut u8 {
    #[cfg(windows)]
    {
        // SAFETY: `path` is a valid NUL-terminated `CStr` on the main thread.
        unsafe { os_resolve_shortcut(path.as_ptr().cast()) }
    }
    #[cfg(not(windows))]
    {
        let _ = path;
        ptr::null_mut()
    }
}

pub(super) fn fs_reparse(path: &core::ffi::CStr) -> bool {
    #[cfg(windows)]
    {
        // SAFETY: `path` is a valid NUL-terminated `CStr` on the main thread.
        unsafe { os_is_reparse_point_include(path.as_ptr().cast()) }
    }
    #[cfg(not(windows))]
    {
        let _ = path;
        false
    }
}

/// # Safety
/// Retains the `modify_fname` C entry point of the retired `eval/fs.c`.
pub unsafe extern "C" fn entry_modify_fname(
    src: *mut u8,
    tilde_file: bool,
    usedlen: *mut usize,
    fnamep: *mut *mut u8,
    bufp: *mut *mut u8,
    fnamelen: *mut usize,
) -> i32 {
    // SAFETY: Caller satisfies the `modify_fname` C ABI pointer contract on the main thread.
    unsafe { reovim_fs_modify_fname(src, tilde_file, usedlen, fnamep, bufp, fnamelen) }
}

macro_rules! eval_entry {
    (safe $($c:literal => $entry:ident => $kernel:ident;)*) => {$(
        /// # Safety
        /// Retains the C entry point of the retired `eval/fs.c`; same contract as the C builtin.
        #[unsafe(export_name = $c)]
        pub unsafe extern "C" fn $entry(
            argvars: *mut Value,
            rettv: *mut Value,
            _fptr: *mut c_void,
        ) {
            // SAFETY: Caller passes valid `UNKNOWN`-terminated `argvars` and writable `rettv` on the main thread.
            let (eval_args, mut ret_val) = unsafe {
                (
                    super::EvalArgs::from_raw(argvars),
                    super::ValueMut::from_raw(rettv),
                )
            };
            super::$kernel(eval_args, &mut ret_val);
        }
    )*};
    ($($c:literal => $entry:ident => $kernel:ident;)*) => {$(
        /// # Safety
        /// Retains the C entry point of the retired `eval/fs.c`; same contract as the C builtin.
        #[unsafe(export_name = $c)]
        pub unsafe extern "C" fn $entry(
            argvars: *mut Value,
            rettv: *mut Value,
            _fptr: *mut c_void,
        ) {
            // SAFETY: Caller satisfies the eval builtin `argvars`/`rettv` ABI contract on the main thread.
            unsafe { super::$kernel(argvars, rettv) }
        }
    )*};
}

eval_entry! {
    safe
    "f_browse" => entry_f_browse => f_browse;
    "f_browsedir" => entry_f_browsedir => f_browsedir;
    "f_getfsize" => entry_f_getfsize => f_getfsize;
    "f_getftime" => entry_f_getftime => f_getftime;
    "f_getftype" => entry_f_getftype => f_getftype;
    "f_haslocaldir" => entry_f_haslocaldir => f_haslocaldir;
    "f_isabsolutepath" => entry_f_isabsolutepath => f_isabsolutepath;
}

eval_entry! {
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
    "f_glob" => entry_f_glob => reovim_fs_glob;
    "f_glob2regpat" => entry_f_glob2regpat => reovim_fs_glob2regpat;
    "f_globpath" => entry_f_globpath => reovim_fs_globpath;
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
