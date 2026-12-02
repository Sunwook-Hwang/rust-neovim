//! Compile-time signature verification for all link-time upcalls (`R1b`).
//!
//! Every `extern` symbol declared in `crate::upcalls` is paired with its defining
//! function in the upper crate so any ABI or signature mismatch fails to compile.

use core::ffi::c_void;
use reovim_lua::lua::converter::executor;
use reovim_lua::upcall_targets as lua_retired;
use reovim_state::allocation::Arena;
use reovim_state::ffi::luajit::State;
use reovim_state::garray::GArray;
use reovim_state::script::api_object::{ApiArray, ApiError, ApiObject, ApiString};
use reovim_state::script::lua_abi::RuntimeHost;
use reovim_state::upcalls;
use reovim_state::value::Value;
use reovim_state::value::abi_types::ExCommand;
use reovim_state::value::abi_types::ScriptContext;

macro_rules! check_upcall {
    ($name:ident, $def:path, $ty:ty) => {
        const _: () = {
            let _: $ty = upcalls::$name;
            let _: $ty = $def;
        };
    };
}

check_upcall!(
    reovim_lua_get_global,
    executor::reovim_lua_get_global,
    unsafe extern "C-unwind" fn(*const RuntimeHost) -> *mut State
);
check_upcall!(
    reovim_lua_free_ref,
    executor::reovim_lua_free_ref,
    unsafe extern "C-unwind" fn(i32, *const RuntimeHost)
);
check_upcall!(
    reovim_lua_copy_ref,
    executor::reovim_lua_copy_ref,
    unsafe extern "C-unwind" fn(i32, *const RuntimeHost) -> i32
);
check_upcall!(
    reovim_lua_is_table,
    executor::reovim_lua_is_table,
    unsafe extern "C-unwind" fn(*const Value, *const RuntimeHost) -> bool
);
check_upcall!(
    reovim_lua_table_callable,
    executor::reovim_lua_table_callable,
    unsafe extern "C-unwind" fn(*const Value, *const RuntimeHost) -> *mut u8
);
check_upcall!(
    reovim_lua_typval_eval,
    executor::reovim_lua_typval_eval,
    unsafe extern "C-unwind" fn(ApiString, *mut Value, *mut Value, *const RuntimeHost)
);
check_upcall!(
    reovim_lua_typval_call,
    executor::reovim_lua_typval_call,
    unsafe extern "C-unwind" fn(*const u8, usize, *mut Value, i32, *mut Value, *const RuntimeHost)
);
check_upcall!(
    reovim_lua_typval_callable,
    executor::reovim_lua_typval_callable,
    unsafe extern "C-unwind" fn(i32, i32, *mut Value, *mut Value, *const RuntimeHost) -> i32
);
check_upcall!(
    reovim_lua_call_ref_ctx,
    executor::reovim_lua_call_ref_ctx,
    unsafe extern "C-unwind" fn(
        bool,
        i32,
        *const u8,
        ApiArray,
        i32,
        *mut Arena,
        *mut ApiError,
        *const RuntimeHost,
    ) -> ApiObject
);
check_upcall!(
    reovim_lua_call_ref,
    executor::reovim_lua_call_ref,
    unsafe extern "C-unwind" fn(
        i32,
        *const u8,
        ApiArray,
        i32,
        *mut Arena,
        *mut ApiError,
        *const RuntimeHost,
    ) -> ApiObject
);
check_upcall!(
    reovim_lua_user_expand,
    executor::reovim_lua_user_expand,
    unsafe extern "C-unwind" fn(*mut c_void, *mut Value, *const RuntimeHost)
);
check_upcall!(
    reovim_lua_expand_pat,
    executor::reovim_lua_expand_pat,
    unsafe extern "C-unwind" fn(*mut c_void, *const RuntimeHost)
);
check_upcall!(
    reovim_lua_expand_get_matches,
    executor::reovim_lua_expand_get_matches,
    unsafe extern "C-unwind" fn(*mut i32, *mut *mut *mut u8, *const RuntimeHost) -> i32
);
check_upcall!(
    reovim_lua_execute_on_key,
    executor::reovim_lua_execute_on_key,
    unsafe extern "C-unwind" fn(i32, *mut u8, *const RuntimeHost) -> bool
);
check_upcall!(
    reovim_lua_set_sctx,
    executor::reovim_lua_set_sctx,
    unsafe extern "C-unwind" fn(*mut ScriptContext, *const RuntimeHost)
);
check_upcall!(
    reovim_lua_func_exists,
    executor::reovim_lua_func_exists,
    unsafe extern "C-unwind" fn(*const u8, *const RuntimeHost) -> bool
);
check_upcall!(
    reovim_lua_funcref_str,
    executor::reovim_lua_funcref_str,
    unsafe extern "C-unwind" fn(i32, *mut Arena, *const RuntimeHost) -> *mut u8
);
check_upcall!(
    reovim_lua_do_ucmd,
    executor::reovim_lua_do_ucmd,
    unsafe extern "C-unwind" fn(*mut c_void, *mut ExCommand, bool, *const RuntimeHost) -> i32
);
check_upcall!(
    api_free_luaref,
    lua_retired::api_free_luaref,
    unsafe extern "C-unwind" fn(i32)
);
check_upcall!(
    nlua_exec,
    lua_retired::nlua_exec,
    unsafe extern "C-unwind" fn(
        ApiString,
        *const u8,
        ApiArray,
        i32,
        *mut Arena,
        *mut ApiError,
    ) -> ApiObject
);
check_upcall!(
    nlua_is_deferred_safe,
    lua_retired::nlua_is_deferred_safe,
    unsafe extern "C-unwind" fn() -> bool
);
check_upcall!(
    ex_lua,
    lua_retired::ex_lua,
    unsafe extern "C-unwind" fn(*mut ExCommand)
);
check_upcall!(
    nlua_set_sctx,
    lua_retired::nlua_set_sctx,
    unsafe extern "C-unwind" fn(*mut ScriptContext)
);
check_upcall!(
    nlua_funcref_str,
    lua_retired::nlua_funcref_str,
    unsafe extern "C-unwind" fn(i32, *mut Arena) -> *mut u8
);
check_upcall!(
    reovim_lua_exec_file,
    executor::reovim_lua_exec_file,
    unsafe extern "C-unwind" fn(*const u8, *const RuntimeHost) -> bool
);
check_upcall!(
    reovim_lua_exec_ga,
    executor::reovim_lua_exec_ga,
    unsafe extern "C-unwind" fn(*mut GArray, *const u8, *const RuntimeHost)
);
check_upcall!(
    reovim_lua_init,
    executor::reovim_lua_init,
    unsafe extern "C-unwind" fn(*mut *mut u8, i32, i32, *const RuntimeHost)
);
check_upcall!(
    reovim_lua_init_defaults,
    executor::reovim_lua_init_defaults,
    unsafe extern "C-unwind" fn(*const RuntimeHost)
);
check_upcall!(
    reovim_lua_pcall,
    executor::reovim_lua_pcall,
    unsafe extern "C-unwind" fn(*mut State, i32, i32, *const RuntimeHost) -> i32
);
check_upcall!(
    reovim_lua_run_script,
    executor::reovim_lua_run_script,
    unsafe extern "C-unwind" fn(*mut *mut u8, i32, i32, *const RuntimeHost) -> !
);
check_upcall!(
    reovim_lua_ref_count,
    executor::reovim_lua_ref_count,
    unsafe extern "C-unwind" fn(*const RuntimeHost) -> i32
);
check_upcall!(
    reovim_lua_deferred_safe,
    executor::reovim_lua_deferred_safe,
    unsafe extern "C-unwind" fn(*const RuntimeHost) -> bool
);
check_upcall!(
    reovim_lua_ref_is_function,
    executor::reovim_lua_ref_is_function,
    unsafe extern "C-unwind" fn(i32, *const RuntimeHost) -> bool
);
check_upcall!(
    reovim_lua_exec,
    executor::reovim_lua_exec,
    unsafe extern "C-unwind" fn(
        ApiString,
        *const u8,
        ApiArray,
        i32,
        *mut Arena,
        *mut ApiError,
        *const RuntimeHost,
    ) -> ApiObject
);
check_upcall!(
    reovim_lua_ex_lua,
    executor::reovim_lua_ex_lua,
    unsafe extern "C-unwind" fn(
        *mut crate::value::expression::evaluator::userfunc::ExCommand,
        *const RuntimeHost,
    )
);
check_upcall!(
    reovim_lua_ex_luado,
    executor::reovim_lua_ex_luado,
    unsafe extern "C-unwind" fn(
        *mut crate::value::expression::evaluator::userfunc::ExCommand,
        *const RuntimeHost,
    )
);
check_upcall!(
    reovim_lua_ex_luafile,
    executor::reovim_lua_ex_luafile,
    unsafe extern "C-unwind" fn(
        *mut crate::value::expression::evaluator::userfunc::ExCommand,
        *const RuntimeHost,
    )
);
check_upcall!(
    reovim_lua_ex_trust,
    reovim_lua::upcall_targets::reovim_lua_ex_trust,
    unsafe extern "C-unwind" fn(*mut crate::value::expression::evaluator::userfunc::ExCommand)
);

// L0 `reovim-base` -> higher layers (allocator out-of-memory path).
const _: () = {
    let _: unsafe extern "C-unwind" fn(bool) = reovim_base::upcalls::clear_sb_text;
    let _: unsafe extern "C-unwind" fn(bool) = crate::message::retired::clear_sb_text;
    let _: unsafe extern "C-unwind" fn() -> bool = reovim_base::upcalls::mf_release_all;
    let _: unsafe extern "C-unwind" fn() -> bool = crate::storage::memfile::mf_release_all;
    let _: unsafe extern "C-unwind" fn(*const u8) -> bool = reovim_base::upcalls::emsg;
    let _: unsafe extern "C-unwind" fn(*const u8) -> bool = crate::message::retired::emsg;
    // `preserve_exit` is defined `extern "C"` and declared `C-unwind` in L0 (it never
    // unwinds), so each side is pinned to the same parameter and return types.
    let _: unsafe extern "C-unwind" fn(*const core::ffi::c_char) -> ! =
        reovim_base::upcalls::preserve_exit;
    let _: unsafe extern "C" fn(*const core::ffi::c_char) -> ! =
        crate::startup::main_retired::preserve_exit;
    let _: unsafe extern "C-unwind" fn(*const u8, *const u8) -> i32 =
        reovim_base::upcalls::path_fnamecmp;
    let _: unsafe extern "C" fn(*const u8, *const u8) -> i32 =
        crate::paths::retired::entry_path_fnamecmp;
    let _: unsafe extern "C-unwind" fn(i32, usize, usize) =
        reovim_base::upcalls::reovim_upcall_l0_array_warn;
    let _: unsafe extern "C-unwind" fn(i32, usize, usize) =
        crate::upcall_exports_l0::reovim_upcall_l0_array_warn;
    let _: unsafe extern "C-unwind" fn(*const u8, usize) =
        reovim_base::upcalls::reovim_upcall_l0_siemsg_bytes;
    let _: unsafe extern "C-unwind" fn(*const u8, usize) =
        crate::upcall_exports_l0::reovim_upcall_l0_siemsg_bytes;
    let _: unsafe extern "C-unwind" fn(*const u8, *const u8, *mut i32) -> bool =
        reovim_base::upcalls::reovim_upcall_l0_utf_composinglike;
    let _: unsafe extern "C-unwind" fn(*const u8, *const u8, *mut i32) -> bool =
        crate::upcall_exports_l0::reovim_upcall_l0_utf_composinglike;
    let _: unsafe extern "C-unwind" fn(i32) -> bool = reovim_base::upcalls::vim_isprintc;
    let _: unsafe extern "C" fn(i32) -> bool =
        crate::value::expression::text::retired::entry_vim_isprintc;
    let _: unsafe extern "C-unwind" fn(*const u8) -> *mut u8 =
        reovim_base::upcalls::reovim_upcall_l0_get_var_value;
    let _: unsafe extern "C-unwind" fn(*const u8) -> *mut u8 =
        reovim_expr::upcall_exports::reovim_upcall_l0_get_var_value;
    let _: unsafe extern "C-unwind" fn(i32) -> *const u8 =
        reovim_base::upcalls::reovim_upcall_l0_transchar;
    let _: unsafe extern "C-unwind" fn(i32) -> *const u8 =
        reovim_expr::upcall_exports::reovim_upcall_l0_transchar;
    let _: unsafe extern "C-unwind" fn() -> i64 = reovim_base::upcalls::reovim_upcall_l0_os_get_pid;
    let _: unsafe extern "C-unwind" fn() -> i64 =
        crate::upcall_exports_l0::reovim_upcall_l0_os_get_pid;
    let _: unsafe extern "C-unwind" fn(
        *mut core::ffi::c_char,
        usize,
        core::ffi::c_int,
        unsafe extern "C" fn(*const core::ffi::c_char, core::ffi::c_int),
    ) = reovim_base::upcalls::reovim_upcall_l0_log_path_init;
    let _: unsafe extern "C-unwind" fn(
        *mut core::ffi::c_char,
        usize,
        core::ffi::c_int,
        unsafe extern "C" fn(*const core::ffi::c_char, core::ffi::c_int),
    ) = crate::upcall_exports_l0::reovim_upcall_l0_log_path_init;
    let _: unsafe extern "C-unwind" fn(*mut u8, *mut usize) -> i32 =
        reovim_base::upcalls::reovim_upcall_l0_os_exepath;
    let _: unsafe extern "C-unwind" fn(*mut u8, *mut usize) -> i32 =
        crate::upcall_exports_l0::reovim_upcall_l0_os_exepath;
};

// L2 `reovim-storage` -> higher layers (`garray_retired` + `memfile` upcalls).
const _: () = {
    let _: unsafe extern "C-unwind" fn(*mut GArray, i32, i32) = reovim_storage::upcalls::ga_init;
    let _: unsafe extern "C" fn(*mut GArray, i32, i32) =
        crate::foundations::garray_retired::ga_init;
    let _: unsafe extern "C-unwind" fn(*mut GArray, *const u8, usize) =
        reovim_storage::upcalls::ga_concat_len;
    let _: unsafe extern "C" fn(*mut GArray, *const u8, usize) =
        crate::foundations::garray_retired::ga_concat_len;
    let _: unsafe extern "C-unwind" fn(i32, *mut c_void, usize) -> isize =
        reovim_storage::upcalls::reovim_upcall_l2_mf_read_eintr;
    let _: unsafe extern "C-unwind" fn(i32, *mut c_void, usize) -> isize =
        crate::upcall_exports_l2::reovim_upcall_l2_mf_read_eintr;
    let _: unsafe extern "C-unwind" fn(i32, *mut c_void, usize) -> isize =
        reovim_storage::upcalls::reovim_upcall_l2_mf_write_eintr;
    let _: unsafe extern "C-unwind" fn(i32, *mut c_void, usize) -> isize =
        crate::upcall_exports_l2::reovim_upcall_l2_mf_write_eintr;
    let _: unsafe extern "C-unwind" fn(i32) -> i32 =
        reovim_storage::upcalls::reovim_upcall_l2_mf_os_fsync;
    let _: unsafe extern "C-unwind" fn(i32) -> i32 =
        crate::upcall_exports_l2::reovim_upcall_l2_mf_os_fsync;
    let _: unsafe extern "C-unwind" fn(*const u8) -> i32 =
        reovim_storage::upcalls::reovim_upcall_l2_mf_os_remove;
    let _: unsafe extern "C-unwind" fn(*const u8) -> i32 =
        crate::upcall_exports_l2::reovim_upcall_l2_mf_os_remove;
    let _: unsafe extern "C-unwind" fn(i32) -> u64 =
        reovim_storage::upcalls::reovim_upcall_l2_mf_block_size;
    let _: unsafe extern "C-unwind" fn(i32) -> u64 =
        crate::upcall_exports_l2::reovim_upcall_l2_mf_block_size;
    let _: unsafe extern "C-unwind" fn(*const u8) -> bool =
        reovim_storage::upcalls::reovim_upcall_l2_mf_link_exists;
    let _: unsafe extern "C-unwind" fn(*const u8) -> bool =
        crate::upcall_exports_l2::reovim_upcall_l2_mf_link_exists;
    let _: unsafe extern "C-unwind" fn(i32) = reovim_storage::upcalls::reovim_upcall_l2_mf_cloexec;
    let _: unsafe extern "C-unwind" fn(i32) = crate::upcall_exports_l2::reovim_upcall_l2_mf_cloexec;
    let _: unsafe extern "C-unwind" fn() =
        reovim_storage::upcalls::reovim_upcall_l2_mf_os_breakcheck;
    let _: unsafe extern "C-unwind" fn() =
        crate::upcall_exports_l2::reovim_upcall_l2_mf_os_breakcheck;
    let _: unsafe extern "C-unwind" fn() -> bool =
        reovim_storage::upcalls::reovim_upcall_l2_mf_os_char_avail;
    let _: unsafe extern "C-unwind" fn() -> bool =
        crate::upcall_exports_l2::reovim_upcall_l2_mf_os_char_avail;
    let _: unsafe extern "C-unwind" fn(*const u8, bool) -> *mut u8 =
        reovim_storage::upcalls::reovim_upcall_l2_mf_full_name_save;
    let _: unsafe extern "C-unwind" fn(*const u8, bool) -> *mut u8 =
        crate::upcall_exports_l2::reovim_upcall_l2_mf_full_name_save;
    let _: unsafe extern "C-unwind" fn(*mut c_void, i32) -> *mut u8 =
        reovim_storage::upcalls::reovim_upcall_l2_mf_ml_get_buf;
    let _: unsafe extern "C-unwind" fn(*mut c_void, i32) -> *mut u8 =
        crate::upcall_exports_l2::reovim_upcall_l2_mf_ml_get_buf;
    let _: unsafe extern "C-unwind" fn(*mut c_void) =
        reovim_storage::upcalls::reovim_upcall_l2_mf_ml_open_file;
    let _: unsafe extern "C-unwind" fn(*mut c_void) =
        crate::upcall_exports_l2::reovim_upcall_l2_mf_ml_open_file;
    let _: unsafe extern "C-unwind" fn(i32) = reovim_storage::upcalls::reovim_upcall_l2_mf_error;
    let _: unsafe extern "C-unwind" fn(i32) = crate::upcall_exports_l2::reovim_upcall_l2_mf_error;
    let _: unsafe extern "C-unwind" fn(*const u8) -> *const u8 =
        reovim_base::upcalls::reovim_upcall_l0_os_getenv_noalloc;
    let _: unsafe extern "C-unwind" fn(*const u8) -> *const u8 =
        crate::upcall_exports_l0::reovim_upcall_l0_os_getenv_noalloc;
    let _: unsafe extern "C-unwind" fn(*const u8, usize) =
        reovim_base::upcalls::reovim_upcall_l0_semsg_bytes;
    let _: unsafe extern "C-unwind" fn(*const u8, usize) =
        crate::upcall_exports_l0::reovim_upcall_l0_semsg_bytes;
    let _: unsafe extern "C-unwind" fn(*const u8, *const u8, core::ffi::c_char, bool) -> *mut u8 =
        reovim_base::upcalls::reovim_upcall_l0_escape_text;
    let _: unsafe extern "C-unwind" fn(*const u8, *const u8, core::ffi::c_char, bool) -> *mut u8 =
        reovim_expr::upcall_exports::reovim_upcall_l0_escape_text;
    let _: unsafe extern "C-unwind" fn(*mut c_void, *mut i32, *mut i32) =
        reovim_storage::upcalls::reovim_upcall_l2_diff_ml_lines_info;
    let _: unsafe extern "C-unwind" fn(*mut c_void, *mut i32, *mut i32) =
        crate::upcall_exports_l2::reovim_upcall_l2_diff_ml_lines_info;
    let _: unsafe extern "C-unwind" fn(*mut c_void, i32) -> i32 =
        reovim_storage::upcalls::reovim_upcall_l2_diff_ml_get_length;
    let _: unsafe extern "C-unwind" fn(*mut c_void, i32) -> i32 =
        crate::upcall_exports_l2::reovim_upcall_l2_diff_ml_get_length;
    let _: unsafe extern "C-unwind" fn(*const c_void) -> i32 =
        reovim_storage::upcalls::reovim_upcall_l2_fileio_default_fileformat;
    let _: unsafe extern "C-unwind" fn(*const c_void) -> i32 =
        crate::upcall_exports_l2::reovim_upcall_l2_fileio_default_fileformat;
    let _: unsafe extern "C-unwind" fn(i32, i32, *const c_void) =
        reovim_storage::upcalls::reovim_upcall_l2_fileio_set_fileformat;
    let _: unsafe extern "C-unwind" fn(i32, i32, *const c_void) =
        crate::upcall_exports_l2::reovim_upcall_l2_fileio_set_fileformat;
    let _: unsafe extern "C-unwind" fn(i32, *mut u8, i32, i32, *const c_void) -> i32 =
        reovim_storage::upcalls::reovim_upcall_l2_fileio_ml_append_current;
    let _: unsafe extern "C-unwind" fn(i32, *mut u8, i32, i32, *const c_void) -> i32 =
        crate::upcall_exports_l2::reovim_upcall_l2_fileio_ml_append_current;
    let _: unsafe extern "C-unwind" fn(
        *const c_void,
        *mut c_void,
        *mut *const u8,
        *mut usize,
        *mut *mut u8,
        *mut usize,
        *mut bool,
    ) -> usize = reovim_storage::upcalls::reovim_upcall_l2_fileio_iconv_step;
    let _: unsafe extern "C-unwind" fn(
        *const c_void,
        *mut c_void,
        *mut *const u8,
        *mut usize,
        *mut *mut u8,
        *mut usize,
        *mut bool,
    ) -> usize = crate::upcall_exports_l2::reovim_upcall_l2_fileio_iconv_step;
    let _: unsafe extern "C-unwind" fn(*const c_void, *const u8, *const u8) -> i32 =
        reovim_storage::upcalls::reovim_upcall_l2_fileio_utf_head_off;
    let _: unsafe extern "C-unwind" fn(*const c_void, *const u8, *const u8) -> i32 =
        crate::upcall_exports_l2::reovim_upcall_l2_fileio_utf_head_off;
    let _: unsafe extern "C-unwind" fn(*const c_void, *mut i32, *mut bool) =
        reovim_storage::upcalls::reovim_upcall_l2_fileio_decode_context;
    let _: unsafe extern "C-unwind" fn(*const c_void, *mut i32, *mut bool) =
        crate::upcall_exports_l2::reovim_upcall_l2_fileio_decode_context;
    let _: unsafe extern "C-unwind" fn(*mut u8, i32) -> i32 =
        reovim_storage::upcalls::reovim_upcall_l2_fs_os_file_mkdir;
    let _: unsafe extern "C-unwind" fn(*mut u8, i32) -> i32 =
        crate::upcall_exports_l2::reovim_upcall_l2_fs_os_file_mkdir;
    let _: unsafe extern "C-unwind" fn() -> i32 =
        reovim_storage::upcalls::reovim_upcall_l2_fs_stdin_fd;
    let _: unsafe extern "C-unwind" fn() -> i32 =
        crate::upcall_exports_l2::reovim_upcall_l2_fs_stdin_fd;
    let _: unsafe extern "C-unwind" fn(*const u8, i32, i32) -> i32 =
        reovim_storage::upcalls::reovim_upcall_l2_fs_uv_open;
    let _: unsafe extern "C-unwind" fn(*const u8, i32, i32) -> i32 =
        crate::upcall_exports_l2::reovim_upcall_l2_fs_uv_open;
    let _: unsafe extern "C-unwind" fn(i32) -> i32 =
        reovim_storage::upcalls::reovim_upcall_l2_fs_uv_close;
    let _: unsafe extern "C-unwind" fn(i32) -> i32 =
        crate::upcall_exports_l2::reovim_upcall_l2_fs_uv_close;
    let _: unsafe extern "C-unwind" fn(i32) -> i32 =
        reovim_storage::upcalls::reovim_upcall_l2_fs_uv_from_sys_error;
    let _: unsafe extern "C-unwind" fn(i32) -> i32 =
        crate::upcall_exports_l2::reovim_upcall_l2_fs_uv_from_sys_error;
    #[cfg(unix)]
    {
        let _: unsafe extern "C-unwind" fn(i32, *const u8, usize, i32, i32, u32) =
            reovim_storage::upcalls::reovim_upcall_l2_fs_log_cloexec_err;
        let _: unsafe extern "C-unwind" fn(i32, *const u8, usize, i32, i32, u32) =
            crate::upcall_exports_l2::reovim_upcall_l2_fs_log_cloexec_err;
    }
    #[cfg(windows)]
    {
        let _: unsafe extern "C-unwind" fn() =
            reovim_storage::upcalls::reovim_upcall_l2_fs_replace_stdin_to_conin;
        let _: unsafe extern "C-unwind" fn() =
            crate::upcall_exports_l2::reovim_upcall_l2_fs_replace_stdin_to_conin;
    }
    // PR A4i (`memline` core)
    let _: unsafe extern "C-unwind" fn() -> *mut *mut c_void =
        reovim_storage::upcalls::reovim_upcall_l2_ml_curbuf_ptr;
    let _: unsafe extern "C-unwind" fn() -> *mut *mut c_void =
        crate::upcall_exports_l2::reovim_upcall_l2_ml_curbuf_ptr;
    let _: unsafe extern "C-unwind" fn() -> *const i32 =
        reovim_storage::upcalls::reovim_upcall_l2_ml_inhibit_ptr;
    let _: unsafe extern "C-unwind" fn() -> *const i32 =
        crate::upcall_exports_l2::reovim_upcall_l2_ml_inhibit_ptr;
    let _: unsafe extern "C-unwind" fn(i32, *mut c_void, i64) =
        reovim_storage::upcalls::reovim_upcall_l2_ml_error;
    let _: unsafe extern "C-unwind" fn(i32, *mut c_void, i64) =
        crate::upcall_exports_l2::reovim_upcall_l2_ml_error;
    let _: unsafe extern "C-unwind" fn() -> i32 =
        reovim_storage::upcalls::reovim_upcall_l2_ml_open_buffer;
    let _: unsafe extern "C-unwind" fn() -> i32 =
        crate::upcall_exports_l2::reovim_upcall_l2_ml_open_buffer;
    let _: unsafe extern "C-unwind" fn(*mut c_void) -> i32 =
        reovim_storage::upcalls::reovim_upcall_l2_ml_get_fileformat;
    let _: unsafe extern "C-unwind" fn(*mut c_void) -> i32 =
        crate::upcall_exports_l2::reovim_upcall_l2_ml_get_fileformat;
    let _: unsafe extern "C-unwind" fn(*const u8, *const u8) -> i32 =
        reovim_storage::upcalls::reovim_upcall_l2_ml_utf_head_off;
    let _: unsafe extern "C-unwind" fn(*const u8, *const u8) -> i32 =
        crate::upcall_exports_l2::reovim_upcall_l2_ml_utf_head_off;
    let _: unsafe extern "C-unwind" fn(*const u8) -> i32 =
        reovim_storage::upcalls::reovim_upcall_l2_ml_utfc_ptr2len;
    let _: unsafe extern "C-unwind" fn(*const u8) -> i32 =
        crate::upcall_exports_l2::reovim_upcall_l2_ml_utfc_ptr2len;
    // PR A4j (`fileio_encoding`, `fileio_patterns`, `fileio_read_stream`)
    let _: unsafe extern "C-unwind" fn() -> *mut u8 =
        reovim_storage::upcalls::reovim_upcall_l2_fileio_p_enc;
    let _: unsafe extern "C-unwind" fn() -> *mut u8 =
        crate::upcall_exports_l2::reovim_upcall_l2_fileio_p_enc;
    let _: unsafe extern "C-unwind" fn() -> *mut u8 =
        reovim_storage::upcalls::reovim_upcall_l2_fileio_p_ccv;
    let _: unsafe extern "C-unwind" fn() -> *mut u8 =
        crate::upcall_exports_l2::reovim_upcall_l2_fileio_p_ccv;
    let _: unsafe extern "C-unwind" fn() -> *mut u8 =
        reovim_storage::upcalls::reovim_upcall_l2_fileio_p_fencs;
    let _: unsafe extern "C-unwind" fn() -> *mut u8 =
        crate::upcall_exports_l2::reovim_upcall_l2_fileio_p_fencs;
    let _: unsafe extern "C-unwind" fn() -> *mut u8 =
        reovim_storage::upcalls::reovim_upcall_l2_fileio_p_ffs;
    let _: unsafe extern "C-unwind" fn() -> *mut u8 =
        crate::upcall_exports_l2::reovim_upcall_l2_fileio_p_ffs;
    let _: unsafe extern "C-unwind" fn() -> *mut bool =
        reovim_storage::upcalls::reovim_upcall_l2_fileio_got_int_ptr;
    let _: unsafe extern "C-unwind" fn() -> *mut bool =
        crate::upcall_exports_l2::reovim_upcall_l2_fileio_got_int_ptr;
    let _: unsafe extern "C-unwind" fn(*const u8) -> i32 =
        reovim_storage::upcalls::reovim_upcall_l2_fileio_enc_canon_props;
    let _: unsafe extern "C-unwind" fn(*const u8) -> i32 =
        crate::upcall_exports_l2::reovim_upcall_l2_fileio_enc_canon_props;
    let _: unsafe extern "C-unwind" fn(*const u8) -> *mut u8 =
        reovim_storage::upcalls::reovim_upcall_l2_fileio_enc_canonize;
    let _: unsafe extern "C-unwind" fn(*const u8) -> *mut u8 =
        crate::upcall_exports_l2::reovim_upcall_l2_fileio_enc_canonize;
    let _: unsafe extern "C-unwind" fn(*const u8, *const u8) -> *mut c_void =
        reovim_storage::upcalls::reovim_upcall_l2_fileio_my_iconv_open;
    let _: unsafe extern "C-unwind" fn(*const u8, *const u8) -> *mut c_void =
        crate::upcall_exports_l2::reovim_upcall_l2_fileio_my_iconv_open;
    let _: unsafe extern "C-unwind" fn(*mut c_void, *mut c_void) -> i32 =
        reovim_storage::upcalls::reovim_upcall_l2_fileio_get_fileformat_force;
    let _: unsafe extern "C-unwind" fn(*mut c_void, *mut c_void) -> i32 =
        crate::upcall_exports_l2::reovim_upcall_l2_fileio_get_fileformat_force;
    let _: unsafe extern "C-unwind" fn(i32, i32) =
        reovim_storage::upcalls::reovim_upcall_l2_fileio_set_ff;
    let _: unsafe extern "C-unwind" fn(i32, i32) =
        crate::upcall_exports_l2::reovim_upcall_l2_fileio_set_ff;
    let _: unsafe extern "C-unwind" fn(*const u8) -> i32 =
        reovim_storage::upcalls::reovim_upcall_l2_fileio_os_remove;
    let _: unsafe extern "C-unwind" fn(*const u8) -> i32 =
        crate::upcall_exports_l2::reovim_upcall_l2_fileio_os_remove;
    let _: unsafe extern "C-unwind" fn(*const u8) -> bool =
        reovim_storage::upcalls::reovim_upcall_l2_fileio_has_undofile;
    let _: unsafe extern "C-unwind" fn(*const u8) -> bool =
        crate::upcall_exports_l2::reovim_upcall_l2_fileio_has_undofile;
    let _: unsafe extern "C-unwind" fn(*const u8) =
        reovim_storage::upcalls::reovim_upcall_l2_fileio_emsg;
    let _: unsafe extern "C-unwind" fn(*const u8) =
        crate::upcall_exports_l2::reovim_upcall_l2_fileio_emsg;
    let _: unsafe extern "C-unwind" fn(*mut c_void) =
        reovim_storage::upcalls::reovim_upcall_l2_fileio_iconv_close;
    let _: unsafe extern "C-unwind" fn(*mut c_void) =
        crate::upcall_exports_l2::reovim_upcall_l2_fileio_iconv_close;
    let _: unsafe extern "C-unwind" fn() -> *const c_void =
        reovim_storage::upcalls::reovim_upcall_l2_fileio_read_host_ptr;
    let _: unsafe extern "C-unwind" fn() -> *const c_void =
        crate::upcall_exports_l2::reovim_upcall_l2_fileio_read_host_ptr;
    let _: unsafe extern "C-unwind" fn(*mut u8, *mut u8, *mut i32) -> *mut u8 =
        reovim_storage::upcalls::reovim_upcall_l2_fileio_convert;
    let _: unsafe extern "C-unwind" fn(*mut u8, *mut u8, *mut i32) -> *mut u8 =
        crate::upcall_exports_l2::reovim_upcall_l2_fileio_convert;
    let _: unsafe extern "C-unwind" fn(*mut c_void, *mut i32, *mut i32, *mut *mut u8) =
        reovim_storage::upcalls::reovim_upcall_l2_fileio_exarg_info;
    let _: unsafe extern "C-unwind" fn(*mut c_void, *mut i32, *mut i32, *mut *mut u8) =
        crate::upcall_exports_l2::reovim_upcall_l2_fileio_exarg_info;
    let _: unsafe extern "C-unwind" fn(*mut u8) -> *mut u8 =
        reovim_storage::upcalls::reovim_upcall_l2_pat_tail;
    let _: unsafe extern "C-unwind" fn(*mut u8) -> *mut u8 =
        crate::upcall_exports_l2::reovim_upcall_l2_pat_tail;
    let _: unsafe extern "C-unwind" fn(*mut *mut u8, *mut u8, usize, *mut u8) -> usize =
        reovim_storage::upcalls::reovim_upcall_l2_pat_copy_option_part;
    let _: unsafe extern "C-unwind" fn(*mut *mut u8, *mut u8, usize, *mut u8) -> usize =
        crate::upcall_exports_l2::reovim_upcall_l2_pat_copy_option_part;
    let _: unsafe extern "C-unwind" fn(*mut u8, i32) -> *mut c_void =
        reovim_storage::upcalls::reovim_upcall_l2_pat_regcomp;
    let _: unsafe extern "C-unwind" fn(*mut u8, i32) -> *mut c_void =
        crate::upcall_exports_l2::reovim_upcall_l2_pat_regcomp;
    let _: unsafe extern "C-unwind" fn(*mut c_void, *mut u8) -> bool =
        reovim_storage::upcalls::reovim_upcall_l2_pat_regexec_file;
    let _: unsafe extern "C-unwind" fn(*mut c_void, *mut u8) -> bool =
        crate::upcall_exports_l2::reovim_upcall_l2_pat_regexec_file;
    let _: unsafe extern "C-unwind" fn(*mut c_void) =
        reovim_storage::upcalls::reovim_upcall_l2_pat_regfree;
    let _: unsafe extern "C-unwind" fn(*mut c_void) =
        crate::upcall_exports_l2::reovim_upcall_l2_pat_regfree;
    // PR A4k (`paths` core 9 modules)
    let _: unsafe extern "C-unwind" fn(*const u8, *mut *mut u8, bool) -> bool =
        reovim_storage::upcalls::reovim_upcall_l2_path_os_can_exe;
    let _: unsafe extern "C-unwind" fn(*const u8, *mut *mut u8, bool) -> bool =
        crate::upcall_exports_l2::reovim_upcall_l2_path_os_can_exe;
    let _: unsafe extern "C-unwind" fn(*mut u8, usize) -> i32 =
        reovim_storage::upcalls::reovim_upcall_l2_path_os_dirname;
    let _: unsafe extern "C-unwind" fn(*mut u8, usize) -> i32 =
        crate::upcall_exports_l2::reovim_upcall_l2_path_os_dirname;
    let _: unsafe extern "C-unwind" fn(*const u8, *mut u8, usize) -> *mut u8 =
        reovim_storage::upcalls::reovim_upcall_l2_path_os_realpath;
    let _: unsafe extern "C-unwind" fn(*const u8, *mut u8, usize) -> *mut u8 =
        crate::upcall_exports_l2::reovim_upcall_l2_path_os_realpath;
    let _: unsafe extern "C-unwind" fn(*const u8) -> bool =
        reovim_storage::upcalls::reovim_upcall_l2_path_os_isdir;
    let _: unsafe extern "C-unwind" fn(*const u8) -> bool =
        crate::upcall_exports_l2::reovim_upcall_l2_path_os_isdir;
    let _: unsafe extern "C-unwind" fn(*const u8) -> bool =
        reovim_storage::upcalls::reovim_upcall_l2_path_os_path_exists;
    let _: unsafe extern "C-unwind" fn(*const u8) -> bool =
        crate::upcall_exports_l2::reovim_upcall_l2_path_os_path_exists;
    let _: unsafe extern "C-unwind" fn(*const u8) -> bool =
        reovim_storage::upcalls::reovim_upcall_l2_path_os_file_is_readable;
    let _: unsafe extern "C-unwind" fn(*const u8) -> bool =
        crate::upcall_exports_l2::reovim_upcall_l2_path_os_file_is_readable;
    let _: unsafe extern "C-unwind" fn(*const u8, *mut c_void) -> bool =
        reovim_storage::upcalls::reovim_upcall_l2_path_os_fileid;
    let _: unsafe extern "C-unwind" fn(*const u8, *mut c_void) -> bool =
        crate::upcall_exports_l2::reovim_upcall_l2_path_os_fileid;
    let _: unsafe extern "C-unwind" fn(*mut c_void, *const u8) -> bool =
        reovim_storage::upcalls::reovim_upcall_l2_path_os_scandir;
    let _: unsafe extern "C-unwind" fn(*mut c_void, *const u8) -> bool =
        crate::upcall_exports_l2::reovim_upcall_l2_path_os_scandir;
    let _: unsafe extern "C-unwind" fn(*mut c_void) -> *const u8 =
        reovim_storage::upcalls::reovim_upcall_l2_path_os_scandir_next;
    let _: unsafe extern "C-unwind" fn(*mut c_void) -> *const u8 =
        crate::upcall_exports_l2::reovim_upcall_l2_path_os_scandir_next;
    let _: unsafe extern "C-unwind" fn(*mut c_void) =
        reovim_storage::upcalls::reovim_upcall_l2_path_os_closedir;
    let _: unsafe extern "C-unwind" fn(*mut c_void) =
        crate::upcall_exports_l2::reovim_upcall_l2_path_os_closedir;
    let _: unsafe extern "C-unwind" fn(*const u8) -> bool =
        reovim_storage::upcalls::reovim_upcall_l2_path_link_exists;
    let _: unsafe extern "C-unwind" fn(*const u8) -> bool =
        crate::upcall_exports_l2::reovim_upcall_l2_path_link_exists;
    let _: unsafe extern "C-unwind" fn(*const u8, *mut c_void) -> bool =
        reovim_storage::upcalls::reovim_upcall_l2_path_link_id;
    let _: unsafe extern "C-unwind" fn(*const u8, *mut c_void) -> bool =
        crate::upcall_exports_l2::reovim_upcall_l2_path_link_id;
    let _: unsafe extern "C-unwind" fn(*mut u8, *mut u8, i32) -> usize =
        reovim_storage::upcalls::reovim_upcall_l2_path_expand_env;
    let _: unsafe extern "C-unwind" fn(*mut u8, *mut u8, i32) -> usize =
        crate::upcall_exports_l2::reovim_upcall_l2_path_expand_env;
    let _: unsafe extern "C-unwind" fn(*mut u8, bool) -> *mut u8 =
        reovim_storage::upcalls::reovim_upcall_l2_path_expand_env_save_opt;
    let _: unsafe extern "C-unwind" fn(*mut u8, bool) -> *mut u8 =
        crate::upcall_exports_l2::reovim_upcall_l2_path_expand_env_save_opt;
    let _: unsafe extern "C-unwind" fn(*mut u8, *mut u8, i32, *mut usize) -> *mut u8 =
        reovim_storage::upcalls::reovim_upcall_l2_path_get_cmd_output;
    let _: unsafe extern "C-unwind" fn(*mut u8, *mut u8, i32, *mut usize) -> *mut u8 =
        reovim_display::upcall_exports::reovim_upcall_l2_path_get_cmd_output;
    let _: unsafe extern "C-unwind" fn(i32, *mut *mut u8, *mut i32, *mut *mut *mut u8, i32) -> i32 =
        reovim_storage::upcalls::reovim_upcall_l2_path_os_expand_wildcards;
    let _: unsafe extern "C-unwind" fn(i32, *mut *mut u8, *mut i32, *mut *mut *mut u8, i32) -> i32 =
        reovim_display::upcall_exports::reovim_upcall_l2_path_os_expand_wildcards;
    let _: unsafe extern "C-unwind" fn(i32) -> *const c_void =
        reovim_storage::upcalls::reovim_upcall_l2_path_option_var;
    let _: unsafe extern "C-unwind" fn(i32) -> *const c_void =
        crate::upcall_exports_l2::reovim_upcall_l2_path_option_var;
    let _: unsafe extern "C-unwind" fn(i32) -> bool =
        reovim_storage::upcalls::reovim_upcall_l2_path_mb_isalpha;
    let _: unsafe extern "C-unwind" fn(i32) -> bool =
        crate::upcall_exports_l2::reovim_upcall_l2_path_mb_isalpha;
    let _: unsafe extern "C-unwind" fn(i32) -> i32 =
        reovim_storage::upcalls::reovim_upcall_l2_path_mb_toupper;
    let _: unsafe extern "C-unwind" fn(i32) -> i32 =
        crate::upcall_exports_l2::reovim_upcall_l2_path_mb_toupper;
    let _: unsafe extern "C-unwind" fn(bool, *const u8, *const u8) -> i32 =
        reovim_storage::upcalls::reovim_upcall_l2_path_mb_strcmp_ic;
    let _: unsafe extern "C-unwind" fn(bool, *const u8, *const u8) -> i32 =
        crate::upcall_exports_l2::reovim_upcall_l2_path_mb_strcmp_ic;
    let _: unsafe extern "C-unwind" fn() -> bool =
        reovim_storage::upcalls::reovim_upcall_l2_path_arabic_shaping;
    let _: unsafe extern "C-unwind" fn() -> bool =
        crate::upcall_exports_l2::reovim_upcall_l2_path_arabic_shaping;
    let _: unsafe extern "C-unwind" fn() -> *mut i32 =
        reovim_storage::upcalls::reovim_upcall_l2_path_emsg_off_ptr;
    let _: unsafe extern "C-unwind" fn() -> *mut i32 =
        crate::upcall_exports_l2::reovim_upcall_l2_path_emsg_off_ptr;
    let _: unsafe extern "C-unwind" fn() -> *mut i32 =
        reovim_storage::upcalls::reovim_upcall_l2_path_emsg_silent_ptr;
    let _: unsafe extern "C-unwind" fn() -> *mut i32 =
        crate::upcall_exports_l2::reovim_upcall_l2_path_emsg_silent_ptr;
    let _: unsafe extern "C-unwind" fn(*mut u8) =
        reovim_storage::upcalls::reovim_upcall_l2_path_fix_case;
    let _: unsafe extern "C-unwind" fn(*mut u8) =
        crate::upcall_exports_l2::reovim_upcall_l2_path_fix_case;
    let _: unsafe extern "C-unwind" fn(*mut c_void, bool, *mut u8) -> bool =
        reovim_storage::upcalls::reovim_upcall_l2_path_regexec_ic;
    let _: unsafe extern "C-unwind" fn(*mut c_void, bool, *mut u8) -> bool =
        crate::upcall_exports_l2::reovim_upcall_l2_path_regexec_ic;
    // PR A4l (`paths/file_search` 5 submodules)
    let _: unsafe extern "C-unwind" fn(i32) -> i32 =
        reovim_storage::upcalls::reovim_upcall_l2_path_mb_tolower;
    let _: unsafe extern "C-unwind" fn(i32) -> i32 =
        crate::upcall_exports_l2::reovim_upcall_l2_path_mb_tolower;
    let _: unsafe extern "C-unwind" fn() -> *mut u8 =
        reovim_storage::upcalls::reovim_upcall_l2_fs_p_cpo;
    let _: unsafe extern "C-unwind" fn() -> *mut u8 =
        crate::upcall_exports_l2::reovim_upcall_l2_fs_p_cpo;
    let _: unsafe extern "C-unwind" fn(bool) =
        reovim_storage::upcalls::reovim_upcall_l2_fs_init_error;
    let _: unsafe extern "C-unwind" fn(bool) =
        crate::upcall_exports_l2::reovim_upcall_l2_fs_init_error;
    let _: unsafe extern "C-unwind" fn() -> *const c_void =
        reovim_storage::upcalls::reovim_upcall_l2_fs_state_host_ptr;
    let _: unsafe extern "C-unwind" fn() -> *const c_void =
        crate::upcall_exports_l2::reovim_upcall_l2_fs_state_host_ptr;
};

// L10 `reovim-steel` startup & Ex/eval/API upcalls.
#[cfg(feature = "steel")]
macro_rules! check_upcall {
    ($name:ident, $def:path, $ty:ty) => {
        const _: () = {
            let _: $ty = reovim_state::upcalls_l8_l9::$name;
            let _: $ty = $def;
        };
    };
}

#[cfg(feature = "steel")]
check_upcall!(
    reovim_upcall_l10_register_editor_hooks,
    reovim_steel::steel::reovim_upcall_l10_register_editor_hooks,
    unsafe extern "C-unwind" fn()
);
#[cfg(feature = "steel")]
check_upcall!(
    reovim_upcall_l10_ex_steel,
    reovim_steel::upcall_exports::reovim_upcall_l10_ex_steel,
    unsafe extern "C-unwind" fn(*mut crate::value::expression::evaluator::userfunc::ExCommand)
);
#[cfg(feature = "steel")]
check_upcall!(
    reovim_upcall_l10_ex_steeldo,
    reovim_steel::upcall_exports::reovim_upcall_l10_ex_steeldo,
    unsafe extern "C-unwind" fn(*mut crate::value::expression::evaluator::userfunc::ExCommand)
);
#[cfg(feature = "steel")]
check_upcall!(
    reovim_upcall_l10_ex_steelfile,
    reovim_steel::upcall_exports::reovim_upcall_l10_ex_steelfile,
    unsafe extern "C-unwind" fn(*mut crate::value::expression::evaluator::userfunc::ExCommand)
);
#[cfg(feature = "steel")]
check_upcall!(
    reovim_upcall_l10_f_steeleval,
    reovim_steel::upcall_exports::reovim_upcall_l10_f_steeleval,
    unsafe extern "C-unwind" fn(
        *mut crate::value::Value,
        *mut crate::value::Value,
        crate::value::expression::evaluator::funcs_retired::Data,
    )
);
#[cfg(feature = "steel")]
check_upcall!(
    reovim_upcall_l10_nvim_exec_steel,
    reovim_steel::upcall_exports::reovim_upcall_l10_nvim_exec_steel,
    unsafe extern "C-unwind" fn(ApiString, ApiArray, *mut Arena, *mut ApiError) -> ApiObject
);

const _: () = {
    let _: unsafe extern "C-unwind" fn() -> *mut *mut c_void =
        reovim_text::upcalls::reovim_upcall_l3_curwin_ptr;
    let _: unsafe extern "C-unwind" fn() -> *mut *mut c_void =
        crate::upcall_exports_l3::reovim_upcall_l3_curwin_ptr;
    let _: unsafe extern "C-unwind" fn() -> *mut i64 =
        reovim_text::upcalls::reovim_upcall_l3_p_verbose_ptr;
    let _: unsafe extern "C-unwind" fn() -> *mut i64 =
        crate::upcall_exports_l3::reovim_upcall_l3_p_verbose_ptr;
    let _: unsafe extern "C-unwind" fn() -> *mut bool =
        reovim_text::upcalls::reovim_upcall_l3_got_int_ptr;
    let _: unsafe extern "C-unwind" fn() -> *mut bool =
        crate::upcall_exports_l3::reovim_upcall_l3_got_int_ptr;
    let _: unsafe extern "C-unwind" fn() =
        reovim_text::upcalls::reovim_upcall_l3_veryfast_breakcheck;
    let _: unsafe extern "C-unwind" fn() =
        crate::upcall_exports_l3::reovim_upcall_l3_veryfast_breakcheck;
    let _: unsafe extern "C-unwind" fn() = reovim_text::upcalls::reovim_upcall_l3_fast_breakcheck;
    let _: unsafe extern "C-unwind" fn() =
        crate::upcall_exports_l3::reovim_upcall_l3_fast_breakcheck;
    let _: unsafe extern "C-unwind" fn(*const u8) -> i32 =
        reovim_text::upcalls::reovim_upcall_l3_utfc_ptr2len;
    let _: unsafe extern "C-unwind" fn(*const u8) -> i32 =
        crate::upcall_exports_l3::reovim_upcall_l3_utfc_ptr2len;
    let _: unsafe extern "C-unwind" fn() =
        reovim_text::upcalls::reovim_upcall_l3_spell_wordtree_compressing;
    let _: unsafe extern "C-unwind" fn() =
        crate::upcall_exports_l3::reovim_upcall_l3_spell_wordtree_compressing;
    let _: unsafe extern "C-unwind" fn(*mut c_void, *const u8, i32, i32, i64) =
        reovim_text::upcalls::reovim_upcall_l3_spell_wordtree_compressed;
    let _: unsafe extern "C-unwind" fn(*mut c_void, *const u8, i32, i32, i64) =
        crate::upcall_exports_l3::reovim_upcall_l3_spell_wordtree_compressed;
    let _: unsafe extern "C-unwind" fn(*mut c_void, i32, *mut u8, i32) -> bool =
        reovim_text::upcalls::reovim_upcall_l3_spell_sugtable_append;
    let _: unsafe extern "C-unwind" fn(*mut c_void, i32, *mut u8, i32) -> bool =
        crate::upcall_exports_l3::reovim_upcall_l3_spell_sugtable_append;
    let _: unsafe extern "C-unwind" fn() -> *mut *mut c_void =
        reovim_text::upcalls::reovim_upcall_l3_curbuf_ptr;
    let _: unsafe extern "C-unwind" fn() -> *mut *mut c_void =
        crate::upcall_exports_l3::reovim_upcall_l3_curbuf_ptr;
    let _: unsafe extern "C-unwind" fn() -> *mut *mut c_void =
        reovim_text::upcalls::reovim_upcall_l3_firstbuf_ptr;
    let _: unsafe extern "C-unwind" fn() -> *mut *mut c_void =
        crate::upcall_exports_l3::reovim_upcall_l3_firstbuf_ptr;
    let _: unsafe extern "C-unwind" fn() -> *mut *mut c_void =
        reovim_text::upcalls::reovim_upcall_l3_firstwin_ptr;
    let _: unsafe extern "C-unwind" fn() -> *mut *mut c_void =
        crate::upcall_exports_l3::reovim_upcall_l3_firstwin_ptr;
    let _: unsafe extern "C-unwind" fn() -> *mut *mut u8 =
        reovim_text::upcalls::reovim_upcall_l3_p_enc_ptr;
    let _: unsafe extern "C-unwind" fn() -> *mut *mut u8 =
        crate::upcall_exports_l3::reovim_upcall_l3_p_enc_ptr;
    let _: unsafe extern "C-unwind" fn() -> *mut i32 =
        reovim_text::upcalls::reovim_upcall_l3_p_arshape_ptr;
    let _: unsafe extern "C-unwind" fn() -> *mut i32 =
        crate::upcall_exports_l3::reovim_upcall_l3_p_arshape_ptr;
    let _: unsafe extern "C-unwind" fn() -> *mut i32 =
        reovim_text::upcalls::reovim_upcall_l3_p_tbidi_ptr;
    let _: unsafe extern "C-unwind" fn() -> *mut i32 =
        crate::upcall_exports_l3::reovim_upcall_l3_p_tbidi_ptr;
    let _: unsafe extern "C-unwind" fn(i32) -> bool =
        reovim_text::upcalls::reovim_upcall_l3_mb_isupper;
    let _: unsafe extern "C-unwind" fn(i32) -> bool =
        crate::upcall_exports_l3::reovim_upcall_l3_mb_isupper;
    let _: unsafe extern "C-unwind" fn(i32) -> bool =
        reovim_text::upcalls::reovim_upcall_l3_mb_islower;
    let _: unsafe extern "C-unwind" fn(i32) -> bool =
        crate::upcall_exports_l3::reovim_upcall_l3_mb_islower;
    let _: unsafe extern "C-unwind" fn(i32) -> i32 =
        reovim_text::upcalls::reovim_upcall_l3_mb_toupper;
    let _: unsafe extern "C-unwind" fn(i32) -> i32 =
        crate::upcall_exports_l3::reovim_upcall_l3_mb_toupper;
    let _: unsafe extern "C-unwind" fn(*const u8, *const u8) -> i32 =
        reovim_text::upcalls::reovim_upcall_l3_utf_head_off;
    let _: unsafe extern "C-unwind" fn(*const u8, *const u8) -> i32 =
        crate::upcall_exports_l3::reovim_upcall_l3_utf_head_off;
    let _: unsafe extern "C-unwind" fn(i32, *const u64) -> i32 =
        reovim_text::upcalls::reovim_upcall_l3_utf_class;
    let _: unsafe extern "C-unwind" fn(i32, *const u64) -> i32 =
        crate::upcall_exports_l3::reovim_upcall_l3_utf_class;
    let _: unsafe extern "C-unwind" fn(*const u8) = reovim_text::upcalls::reovim_upcall_l3_emsg;
    let _: unsafe extern "C-unwind" fn(*const u8) = crate::upcall_exports_l3::reovim_upcall_l3_emsg;
    let _: unsafe extern "C-unwind" fn(*const u8, *const u8) -> bool =
        reovim_text::upcalls::reovim_upcall_l3_valid_name;
    let _: unsafe extern "C-unwind" fn(*const u8, *const u8) -> bool =
        crate::upcall_exports_l3::reovim_upcall_l3_valid_name;
    let _: unsafe extern "C-unwind" fn(*mut *mut u8, *mut u8, usize, *mut u8) -> usize =
        reovim_text::upcalls::reovim_upcall_l3_copy_option_part;
    let _: unsafe extern "C-unwind" fn(*mut *mut u8, *mut u8, usize, *mut u8) -> usize =
        crate::upcall_exports_l3::reovim_upcall_l3_copy_option_part;
    let _: unsafe extern "C-unwind" fn(i32) -> bool =
        reovim_text::upcalls::reovim_upcall_l3_text_fname;
    let _: unsafe extern "C-unwind" fn(i32) -> bool =
        reovim_expr::upcall_exports::reovim_upcall_l3_text_fname;
    let _: unsafe extern "C-unwind" fn(*const u8, *const u8) -> *mut c_void =
        reovim_text::upcalls::reovim_upcall_l3_os_fopen;
    let _: unsafe extern "C-unwind" fn(*const u8, *const u8) -> *mut c_void =
        crate::upcall_exports_l3::reovim_upcall_l3_os_fopen;
    let _: unsafe extern "C-unwind" fn(*const u8) -> i32 =
        reovim_text::upcalls::reovim_upcall_l3_os_remove;
    let _: unsafe extern "C-unwind" fn(*const u8) -> i32 =
        crate::upcall_exports_l3::reovim_upcall_l3_os_remove;
    let _: unsafe extern "C-unwind" fn(*const u8, *const u8) =
        reovim_text::upcalls::reovim_upcall_l3_semsg_str;
    let _: unsafe extern "C-unwind" fn(*const u8, *const u8) =
        crate::upcall_exports_l3::reovim_upcall_l3_semsg_str;
    let _: unsafe extern "C-unwind" fn(*mut c_void) -> i32 =
        reovim_text::upcalls::reovim_upcall_l3_storage_open;
    let _: unsafe extern "C-unwind" fn(*mut c_void) -> i32 =
        crate::upcall_exports_l3::reovim_upcall_l3_storage_open;
    let _: unsafe extern "C-unwind" fn(*mut c_void) =
        reovim_text::upcalls::reovim_upcall_l3_storage_open_file;
    let _: unsafe extern "C-unwind" fn(*mut c_void) =
        crate::upcall_exports_l3::reovim_upcall_l3_storage_open_file;
    let _: unsafe extern "C-unwind" fn(*mut c_void, i32) =
        reovim_text::upcalls::reovim_upcall_l3_storage_close;
    let _: unsafe extern "C-unwind" fn(*mut c_void, i32) =
        crate::upcall_exports_l3::reovim_upcall_l3_storage_close;
    let _: unsafe extern "C-unwind" fn(*mut reovim_text::regex_types::Prog) =
        reovim_text::upcalls::reovim_upcall_l3_regex_free_program;
    let _: unsafe extern "C-unwind" fn(
        *mut *mut reovim_text::regex_types::Prog,
        bool,
        *const u8,
        i32,
    ) -> bool = reovim_text::upcalls::reovim_upcall_l3_regex_exec_program;
    let _: unsafe extern "C-unwind" fn(
        *mut *mut reovim_text::regex_types::Prog,
        bool,
        *const u8,
        i32,
    ) -> bool = crate::upcall_exports_l3::reovim_upcall_l3_regex_exec_program;
    let _: unsafe extern "C-unwind" fn(u32) =
        reovim_text::upcalls::reovim_upcall_l3_log_open_memline_err;
    let _: unsafe extern "C-unwind" fn(u32) =
        crate::upcall_exports_l3::reovim_upcall_l3_log_open_memline_err;
    let _: unsafe extern "C-unwind" fn(
        *mut *mut reovim_text::regex_types::Prog,
        *mut u8,
        *mut i32,
    ) = reovim_text::upcalls::reovim_upcall_l3_regex_exec_cap;
    let _: unsafe extern "C-unwind" fn(
        *mut *mut reovim_text::regex_types::Prog,
        *mut u8,
        *mut i32,
    ) = crate::upcall_exports_l3::reovim_upcall_l3_regex_exec_cap;
    let _: unsafe extern "C-unwind" fn(*const u8, i32) -> *mut reovim_text::regex_types::Prog =
        reovim_text::upcalls::reovim_upcall_l3_vim_regcomp;
    let _: unsafe extern "C-unwind" fn(*mut u8, i32, *mut c_void) -> bool =
        reovim_text::upcalls::reovim_upcall_l3_vim_fgets;
    let _: unsafe extern "C-unwind" fn(*mut u8, i32, *mut c_void) -> bool =
        crate::upcall_exports_l3::reovim_upcall_l3_vim_fgets;
    let _: unsafe extern "C-unwind" fn() = reovim_text::upcalls::reovim_upcall_l3_line_breakcheck;
    let _: unsafe extern "C-unwind" fn() =
        crate::upcall_exports_l3::reovim_upcall_l3_line_breakcheck;
    let _: unsafe extern "C-unwind" fn(*const u8) -> *mut u8 =
        reovim_text::upcalls::reovim_upcall_l3_enc_canonize;
    let _: unsafe extern "C-unwind" fn(*const u8) -> *mut u8 =
        crate::upcall_exports_l3::reovim_upcall_l3_enc_canonize;
    let _: unsafe extern "C-unwind" fn(*mut c_void, *const u8) =
        reovim_text::upcalls::reovim_upcall_l3_spell_affix_reading;
    let _: unsafe extern "C-unwind" fn(*mut c_void, *const u8) =
        crate::upcall_exports_l3::reovim_upcall_l3_spell_affix_reading;
    let _: unsafe extern "C-unwind" fn(*mut c_void) -> bool =
        reovim_text::upcalls::reovim_upcall_l3_spell_affix_conv_active;
    let _: unsafe extern "C-unwind" fn(*mut c_void) -> bool =
        crate::upcall_exports_l3::reovim_upcall_l3_spell_affix_conv_active;
    let _: unsafe extern "C-unwind" fn(*mut c_void, *mut u8) -> *mut u8 =
        reovim_text::upcalls::reovim_upcall_l3_spell_affix_convert;
    let _: unsafe extern "C-unwind" fn(*mut c_void, *mut u8) -> *mut u8 =
        crate::upcall_exports_l3::reovim_upcall_l3_spell_affix_convert;
    let _: unsafe extern "C-unwind" fn(*mut c_void, *mut u8) -> bool =
        reovim_text::upcalls::reovim_upcall_l3_spell_affix_conv_setup_failed;
    let _: unsafe extern "C-unwind" fn(*mut c_void, *mut u8) -> bool =
        crate::upcall_exports_l3::reovim_upcall_l3_spell_affix_conv_setup_failed;
    let _: unsafe extern "C-unwind" fn(*mut c_void) =
        reovim_text::upcalls::reovim_upcall_l3_spell_affix_conv_fail;
    let _: unsafe extern "C-unwind" fn(*mut c_void) =
        crate::upcall_exports_l3::reovim_upcall_l3_spell_affix_conv_fail;
    let _: unsafe extern "C-unwind" fn(*const u8, usize) =
        reovim_text::upcalls::reovim_upcall_l3_smsg_bytes;
    let _: unsafe extern "C-unwind" fn(*const u8, usize) =
        crate::upcall_exports_l3::reovim_upcall_l3_smsg_bytes;
    let _: unsafe extern "C-unwind" fn(*const u8, *const u8) =
        reovim_text::upcalls::reovim_upcall_l3_smsg_s;
    let _: unsafe extern "C-unwind" fn(*const u8, *const u8) =
        crate::upcall_exports_l3::reovim_upcall_l3_smsg_s;
    let _: unsafe extern "C-unwind" fn(*const u8, *const u8, *const u8) =
        reovim_text::upcalls::reovim_upcall_l3_smsg_ss;
    let _: unsafe extern "C-unwind" fn(*const u8, *const u8, *const u8) =
        crate::upcall_exports_l3::reovim_upcall_l3_smsg_ss;
    let _: unsafe extern "C-unwind" fn(*const u8, *const u8, *const u8, *const u8) =
        reovim_text::upcalls::reovim_upcall_l3_smsg_sss;
    let _: unsafe extern "C-unwind" fn(*const u8, *const u8, *const u8, *const u8) =
        crate::upcall_exports_l3::reovim_upcall_l3_smsg_sss;
    let _: unsafe extern "C-unwind" fn(*const u8, *const u8, u64) =
        reovim_text::upcalls::reovim_upcall_l3_smsg_su;
    let _: unsafe extern "C-unwind" fn(*const u8, *const u8, u64) =
        crate::upcall_exports_l3::reovim_upcall_l3_smsg_su;
    let _: unsafe extern "C-unwind" fn(*const u8, *const u8, u64, *const u8) =
        reovim_text::upcalls::reovim_upcall_l3_smsg_sus;
    let _: unsafe extern "C-unwind" fn(*const u8, *const u8, u64, *const u8) =
        crate::upcall_exports_l3::reovim_upcall_l3_smsg_sus;
    let _: unsafe extern "C-unwind" fn(*const u8, u64, *const u8) =
        reovim_text::upcalls::reovim_upcall_l3_smsg_us;
    let _: unsafe extern "C-unwind" fn(*const u8, u64, *const u8) =
        crate::upcall_exports_l3::reovim_upcall_l3_smsg_us;
    let _: unsafe extern "C-unwind" fn() -> u64 = reovim_text::upcalls::reovim_upcall_l3_os_time;
    let _: unsafe extern "C-unwind" fn() -> u64 =
        crate::upcall_exports_l3::reovim_upcall_l3_os_time;
    let _: unsafe extern "C-unwind" fn(*mut c_void, *const u8) =
        reovim_text::upcalls::reovim_upcall_l3_spell_wordfile_reading_dic;
    let _: unsafe extern "C-unwind" fn(*mut c_void, *const u8) =
        crate::upcall_exports_l3::reovim_upcall_l3_spell_wordfile_reading_dic;
    let _: unsafe extern "C-unwind" fn(*mut c_void, *const u8) =
        reovim_text::upcalls::reovim_upcall_l3_spell_wordfile_reading_words;
    let _: unsafe extern "C-unwind" fn(*mut c_void, *const u8) =
        crate::upcall_exports_l3::reovim_upcall_l3_spell_wordfile_reading_words;
    let _: unsafe extern "C-unwind" fn(i32, i32, *const u8) =
        reovim_text::upcalls::reovim_upcall_l3_spell_wordfile_progress;
    let _: unsafe extern "C-unwind" fn(i32, i32, *const u8) =
        crate::upcall_exports_l3::reovim_upcall_l3_spell_wordfile_progress;
    let _: unsafe extern "C-unwind" fn(*mut c_void, i32) =
        reovim_text::upcalls::reovim_upcall_l3_spell_wordfile_ignored;
    let _: unsafe extern "C-unwind" fn(*mut c_void, i32) =
        crate::upcall_exports_l3::reovim_upcall_l3_spell_wordfile_ignored;
    let _: unsafe extern "C-unwind" fn(*const u8, usize) =
        reovim_text::upcalls::reovim_upcall_l3_semsg_bytes;
    let _: unsafe extern "C-unwind" fn(*const u8, usize) =
        crate::upcall_exports_l3::reovim_upcall_l3_semsg_bytes;
    let _: unsafe extern "C-unwind" fn(*const u8, *const u8, *const u8) =
        reovim_text::upcalls::reovim_upcall_l3_semsg_ss;
    let _: unsafe extern "C-unwind" fn(*const u8, *const u8, *const u8) =
        crate::upcall_exports_l3::reovim_upcall_l3_semsg_ss;
    let _: unsafe extern "C-unwind" fn(*const u8) -> *mut u8 =
        reovim_text::upcalls::reovim_upcall_l3_path_tail;
    let _: unsafe extern "C-unwind" fn(*const u8) -> *mut u8 =
        crate::upcall_exports_l3::reovim_upcall_l3_path_tail;
    let _: unsafe extern "C-unwind" fn(i32, *mut u8, i32) =
        reovim_text::upcalls::reovim_upcall_l3_estack_push;
    let _: unsafe extern "C-unwind" fn(i32, *mut u8, i32) =
        crate::upcall_exports_l3::reovim_upcall_l3_estack_push;
    let _: unsafe extern "C-unwind" fn() = reovim_text::upcalls::reovim_upcall_l3_estack_pop;
    let _: unsafe extern "C-unwind" fn() = crate::upcall_exports_l3::reovim_upcall_l3_estack_pop;
    let _: unsafe extern "C-unwind" fn(bool, *const u8) =
        reovim_text::upcalls::reovim_upcall_l3_spell_file_reading;
    let _: unsafe extern "C-unwind" fn(bool, *const u8) =
        crate::upcall_exports_l3::reovim_upcall_l3_spell_file_reading;
    let _: unsafe extern "C-unwind" fn(*const u8, u64) =
        reovim_text::upcalls::reovim_upcall_l3_smsg_u;
    let _: unsafe extern "C-unwind" fn(*const u8, u64) =
        crate::upcall_exports_l3::reovim_upcall_l3_smsg_u;
    let _: unsafe extern "C-unwind" fn(*const u8, u64) =
        reovim_text::upcalls::reovim_upcall_l3_semsg_u;
    let _: unsafe extern "C-unwind" fn(*const u8, u64) =
        crate::upcall_exports_l3::reovim_upcall_l3_semsg_u;
    let _: unsafe extern "C-unwind" fn() = reovim_text::upcalls::reovim_upcall_l3_verbose_enter;
    let _: unsafe extern "C-unwind" fn() = crate::upcall_exports_l3::reovim_upcall_l3_verbose_enter;
    let _: unsafe extern "C-unwind" fn() = reovim_text::upcalls::reovim_upcall_l3_verbose_leave;
    let _: unsafe extern "C-unwind" fn() = crate::upcall_exports_l3::reovim_upcall_l3_verbose_leave;
    let _: unsafe extern "C-unwind" fn(*const u8) -> bool =
        reovim_text::upcalls::reovim_upcall_l3_os_path_exists;
    let _: unsafe extern "C-unwind" fn(*const u8) -> bool =
        crate::upcall_exports_l3::reovim_upcall_l3_os_path_exists;
    let _: unsafe extern "C-unwind" fn(*const u8) -> bool =
        reovim_text::upcalls::reovim_upcall_l3_os_isdir;
    let _: unsafe extern "C-unwind" fn(*const u8) -> bool =
        crate::upcall_exports_l3::reovim_upcall_l3_os_isdir;
    let _: unsafe extern "C-unwind" fn(*const u8, *const u8) -> i32 =
        reovim_text::upcalls::reovim_upcall_l3_fnamecmp;
    let _: unsafe extern "C-unwind" fn(*const u8, *const u8) -> i32 =
        crate::upcall_exports_l3::reovim_upcall_l3_fnamecmp;
    let _: unsafe extern "C-unwind" fn(*mut c_void) -> i32 =
        reovim_text::upcalls::reovim_upcall_l3_spell_sugfile_line_count;
    let _: unsafe extern "C-unwind" fn(*mut c_void) -> i32 =
        crate::upcall_exports_l3::reovim_upcall_l3_spell_sugfile_line_count;
    let _: unsafe extern "C-unwind" fn(*mut c_void, i32, *mut i32) -> *const u8 =
        reovim_text::upcalls::reovim_upcall_l3_spell_sugfile_line;
    let _: unsafe extern "C-unwind" fn(*mut c_void, i32, *mut i32) -> *const u8 =
        crate::upcall_exports_l3::reovim_upcall_l3_spell_sugfile_line;
    let _: unsafe extern "C-unwind" fn(*const u8) =
        reovim_text::upcalls::reovim_upcall_l3_spell_sugfile_show;
    let _: unsafe extern "C-unwind" fn(*const u8) =
        crate::upcall_exports_l3::reovim_upcall_l3_spell_sugfile_show;
    let _: unsafe extern "C-unwind" fn(*mut c_void) =
        reovim_text::upcalls::reovim_upcall_l3_spell_builder_conv_none;
    let _: unsafe extern "C-unwind" fn(*mut c_void) =
        crate::upcall_exports_l3::reovim_upcall_l3_spell_builder_conv_none;
    let _: unsafe extern "C-unwind" fn(*mut c_void) =
        reovim_text::upcalls::reovim_upcall_l3_spell_builder_conv_reset;
    let _: unsafe extern "C-unwind" fn(*mut c_void) =
        crate::upcall_exports_l3::reovim_upcall_l3_spell_builder_conv_reset;
    let _: unsafe extern "C-unwind" fn(*const u8) =
        reovim_text::upcalls::reovim_upcall_l3_internal_error;
    let _: unsafe extern "C-unwind" fn(*const u8) =
        crate::upcall_exports_l3::reovim_upcall_l3_internal_error;
    let _: unsafe extern "C-unwind" fn(*mut c_void, i32) -> *mut u8 =
        reovim_text::upcalls::reovim_upcall_l3_ml_get_buf;
    let _: unsafe extern "C-unwind" fn(*mut c_void, i32) -> *mut u8 =
        crate::upcall_exports_l3::reovim_upcall_l3_ml_get_buf;
    let _: unsafe extern "C-unwind" fn(i32) -> bool =
        reovim_text::upcalls::reovim_upcall_l3_utf_iscomposing;
    let _: unsafe extern "C-unwind" fn(i32) -> bool =
        crate::upcall_exports_l3::reovim_upcall_l3_utf_iscomposing;
    let _: unsafe extern "C-unwind" fn() = reovim_text::upcalls::reovim_upcall_l3_os_breakcheck;
    let _: unsafe extern "C-unwind" fn() = crate::upcall_exports_l3::reovim_upcall_l3_os_breakcheck;
    let _: unsafe extern "C-unwind" fn(i64) -> u64 =
        reovim_text::upcalls::reovim_upcall_l3_profile_setlimit;
    let _: unsafe extern "C-unwind" fn(i64) -> u64 =
        reovim_features::reovim_upcall_l3_profile_setlimit;
    let _: unsafe extern "C-unwind" fn(u64) -> bool =
        reovim_text::upcalls::reovim_upcall_l3_profile_passed_limit;
    let _: unsafe extern "C-unwind" fn(u64) -> bool =
        reovim_features::reovim_upcall_l3_profile_passed_limit;
    let _: unsafe extern "C-unwind" fn() -> *mut *mut u8 =
        reovim_text::upcalls::reovim_upcall_l3_p_sps_ptr;
    let _: unsafe extern "C-unwind" fn() -> *mut *mut u8 =
        crate::upcall_exports_l3::reovim_upcall_l3_p_sps_ptr;
    let _: unsafe extern "C-unwind" fn(*mut *mut u8, bool, i32) -> i32 =
        reovim_text::upcalls::reovim_upcall_l3_getdigits_int;
    let _: unsafe extern "C-unwind" fn(*mut *mut u8, bool, i32) -> i32 =
        reovim_expr::upcall_exports::reovim_upcall_l3_getdigits_int;
    let _: unsafe extern "C-unwind" fn() -> i32 =
        reovim_text::upcalls::reovim_upcall_l3_plain_vgetc;
    let _: unsafe extern "C-unwind" fn() -> i32 =
        crate::upcall_exports_l3::reovim_upcall_l3_plain_vgetc;
    let _: unsafe extern "C-unwind" fn(
        *mut u8,
        *mut u8,
        unsafe extern "C-unwind" fn(*mut c_void, *const u8, i32),
        *mut c_void,
    ) = reovim_text::upcalls::reovim_upcall_l3_spell_sugdrive_expr_each;
    let _: unsafe extern "C-unwind" fn(
        *mut u8,
        *mut u8,
        unsafe extern "C-unwind" fn(*mut c_void, *const u8, i32),
        *mut c_void,
    ) = crate::upcall_exports_l3::reovim_upcall_l3_spell_sugdrive_expr_each;
    let _: unsafe extern "C-unwind" fn() -> *mut *mut u8 =
        reovim_text::upcalls::reovim_upcall_l3_p_msm_ptr;
    let _: unsafe extern "C-unwind" fn() -> *mut *mut u8 =
        crate::upcall_exports_l3::reovim_upcall_l3_p_msm_ptr;
    let _: unsafe extern "C-unwind" fn(i32) =
        reovim_text::upcalls::reovim_upcall_l3_redraw_all_later;
    let _: unsafe extern "C-unwind" fn(i32) =
        crate::upcall_exports_l3::reovim_upcall_l3_redraw_all_later;
    let _: unsafe extern "C-unwind" fn(i32, *mut *mut u8) =
        reovim_text::upcalls::reovim_upcall_l3_free_wild;
    let _: unsafe extern "C-unwind" fn(i32, *mut *mut u8) =
        crate::upcall_exports_l3::reovim_upcall_l3_free_wild;
    let _: unsafe extern "C-unwind" fn(i32) -> bool =
        reovim_text::upcalls::reovim_upcall_l3_is_pathsep;
    let _: unsafe extern "C-unwind" fn(i32) -> bool =
        crate::upcall_exports_l3::reovim_upcall_l3_is_pathsep;
    let _: unsafe extern "C-unwind" fn(i32) -> *mut u8 =
        reovim_text::upcalls::reovim_upcall_l3_get_xdg_home;
    let _: unsafe extern "C-unwind" fn(i32) -> *mut u8 =
        crate::upcall_exports_l3::reovim_upcall_l3_get_xdg_home;
    let _: unsafe extern "C-unwind" fn(*const u8, i32, *mut *mut u8) -> i32 =
        reovim_text::upcalls::reovim_upcall_l3_os_mkdir_recurse;
    let _: unsafe extern "C-unwind" fn(*const u8, i32, *mut *mut u8) -> i32 =
        crate::upcall_exports_l3::reovim_upcall_l3_os_mkdir_recurse;
    let _: unsafe extern "C-unwind" fn() -> *mut u8 =
        reovim_text::upcalls::reovim_upcall_l3_tempname;
    let _: unsafe extern "C-unwind" fn() -> *mut u8 =
        crate::upcall_exports_l3::reovim_upcall_l3_tempname;
    let _: unsafe extern "C-unwind" fn(*const u8) -> bool =
        reovim_text::upcalls::reovim_upcall_l3_directory_exists;
    let _: unsafe extern "C-unwind" fn(*const u8) -> bool =
        crate::upcall_exports_l3::reovim_upcall_l3_directory_exists;
    let _: unsafe extern "C-unwind" fn(*mut u8) -> *mut u8 =
        reovim_text::upcalls::reovim_upcall_l3_path_tail_with_sep;
    let _: unsafe extern "C-unwind" fn(*mut u8) -> *mut u8 =
        crate::upcall_exports_l3::reovim_upcall_l3_path_tail_with_sep;
    let _: unsafe extern "C-unwind" fn(*mut u8, *mut i32, *mut *mut *mut u8) -> bool =
        reovim_text::upcalls::reovim_upcall_l3_spell_command_arglist;
    let _: unsafe extern "C-unwind" fn(*mut u8, *mut i32, *mut *mut *mut u8) -> bool =
        crate::upcall_exports_l3::reovim_upcall_l3_spell_command_arglist;
    let _: unsafe extern "C-unwind" fn(i32, *const u8, *const u8, i32, i32) =
        reovim_text::upcalls::reovim_upcall_l3_spell_wordlist_message;
    let _: unsafe extern "C-unwind" fn(i32, *const u8, *const u8, i32, i32) =
        crate::upcall_exports_l3::reovim_upcall_l3_spell_wordlist_message;
    let _: unsafe extern "C-unwind" fn(*mut u8) -> *mut c_void =
        reovim_text::upcalls::reovim_upcall_l3_spell_wordlist_find_buffer;
    let _: unsafe extern "C-unwind" fn(*mut u8) -> *mut c_void =
        crate::upcall_exports_l3::reovim_upcall_l3_spell_wordlist_find_buffer;
    let _: unsafe extern "C-unwind" fn(*mut c_void) -> bool =
        reovim_text::upcalls::reovim_upcall_l3_spell_wordlist_changed;
    let _: unsafe extern "C-unwind" fn(*mut c_void) -> bool =
        crate::upcall_exports_l3::reovim_upcall_l3_spell_wordlist_changed;
    let _: unsafe extern "C-unwind" fn(*mut c_void) =
        reovim_text::upcalls::reovim_upcall_l3_spell_wordlist_reload;
    let _: unsafe extern "C-unwind" fn(*mut c_void) =
        crate::upcall_exports_l3::reovim_upcall_l3_spell_wordlist_reload;
    let _: unsafe extern "C-unwind" fn(*const u8) =
        reovim_text::upcalls::reovim_upcall_l3_spell_wordlist_set;
    let _: unsafe extern "C-unwind" fn(*const u8) =
        crate::upcall_exports_l3::reovim_upcall_l3_spell_wordlist_set;
    let _: unsafe extern "C-unwind" fn(*const u8, *mut u8, i32) =
        reovim_text::upcalls::reovim_upcall_l3_expand_env;
    let _: unsafe extern "C-unwind" fn(*const u8, *mut u8, i32) =
        crate::upcall_exports_l3::reovim_upcall_l3_expand_env;
    #[cfg(not(unix))]
    {
        let _: unsafe extern "C-unwind" fn(*const u8, *const u8) -> bool =
            reovim_text::upcalls::reovim_upcall_l3_same_file_nonunix;
        let _: unsafe extern "C-unwind" fn(*const u8, *const u8) -> bool =
            crate::upcall_exports_l3::reovim_upcall_l3_same_file_nonunix;
    }
    let _: unsafe extern "C-unwind" fn(
        *const u8,
        i32,
        unsafe extern "C" fn(i32, *mut *mut u8, bool, *mut c_void) -> bool,
        *mut c_void,
    ) -> i32 = reovim_text::upcalls::reovim_upcall_l3_do_in_runtimepath;
    let _: unsafe extern "C-unwind" fn(
        *const u8,
        i32,
        unsafe extern "C" fn(i32, *mut *mut u8, bool, *mut c_void) -> bool,
        *mut c_void,
    ) -> i32 = crate::upcall_exports_l3::reovim_upcall_l3_do_in_runtimepath;
    let _: unsafe extern "C-unwind" fn(*mut u8, *mut u8, *mut c_void) -> bool =
        reovim_text::upcalls::reovim_upcall_l3_autocmd_spellfilemissing;
    let _: unsafe extern "C-unwind" fn(*mut u8, *mut u8, *mut c_void) -> bool =
        crate::upcall_exports_l3::reovim_upcall_l3_autocmd_spellfilemissing;
    let _: unsafe extern "C-unwind" fn() -> i32 =
        reovim_text::upcalls::reovim_upcall_l3_starting_val;
    let _: unsafe extern "C-unwind" fn() -> i32 =
        crate::upcall_exports_l3::reovim_upcall_l3_starting_val;
    let _: unsafe extern "C-unwind" fn(*const u8) =
        reovim_text::upcalls::reovim_upcall_l3_do_cmdline_cmd;
    let _: unsafe extern "C-unwind" fn(*const u8) =
        reovim_command::upcall_exports::reovim_upcall_l3_do_cmdline_cmd;
    let _: unsafe extern "C-unwind" fn(*mut c_void, *mut c_void) =
        reovim_text::upcalls::reovim_upcall_l3_bufref_init;
    let _: unsafe extern "C-unwind" fn(*mut c_void, *mut c_void) =
        crate::upcall_exports_l3::reovim_upcall_l3_bufref_init;
    let _: unsafe extern "C-unwind" fn(*mut c_void, *mut c_void) -> bool =
        reovim_text::upcalls::reovim_upcall_l3_bufref_and_win_valid;
    let _: unsafe extern "C-unwind" fn(*mut c_void, *mut c_void) -> bool =
        crate::upcall_exports_l3::reovim_upcall_l3_bufref_and_win_valid;
    let _: unsafe extern "C-unwind" fn(*mut c_void, i32) =
        reovim_text::upcalls::reovim_upcall_l3_redraw_later;
    let _: unsafe extern "C-unwind" fn(*mut c_void, i32) =
        crate::upcall_exports_l3::reovim_upcall_l3_redraw_later;

    let _: unsafe extern "C-unwind" fn(
        *mut *mut reovim_text::regex_types::Prog,
        *mut u8,
        *mut u8,
    ) -> bool = reovim_text::upcalls::reovim_upcall_l3_regex_exec_end;
    let _: unsafe extern "C-unwind" fn(
        *mut *mut reovim_text::regex_types::Prog,
        *mut u8,
        *mut u8,
    ) -> bool = crate::upcall_exports_l3::reovim_upcall_l3_regex_exec_end;
    let _: unsafe extern "C-unwind" fn(*mut c_void, i32) -> i32 =
        reovim_text::upcalls::reovim_upcall_l3_ml_get_length;
    let _: unsafe extern "C-unwind" fn(*mut c_void, i32) -> i32 =
        crate::upcall_exports_l3::reovim_upcall_l3_ml_get_length;
    let _: unsafe extern "C-unwind" fn() -> i32 = reovim_text::upcalls::reovim_upcall_l3_p_ws_val;
    let _: unsafe extern "C-unwind" fn() -> i32 =
        crate::upcall_exports_l3::reovim_upcall_l3_p_ws_val;
    let _: unsafe extern "C-unwind" fn(bool) = reovim_text::upcalls::reovim_upcall_l3_nav_wrap_warn;
    let _: unsafe extern "C-unwind" fn(bool) =
        crate::upcall_exports_l3::reovim_upcall_l3_nav_wrap_warn;
    let _: unsafe extern "C-unwind" fn(i32, i32, *const u8) =
        reovim_text::upcalls::reovim_upcall_l3_sugcmd_message;
    let _: unsafe extern "C-unwind" fn(i32, i32, *const u8) =
        crate::upcall_exports_l3::reovim_upcall_l3_sugcmd_message;
    let _: unsafe extern "C-unwind" fn(i32, *const u8) -> bool =
        reovim_text::upcalls::reovim_upcall_l3_sugcmd_choose_begin;
    let _: unsafe extern "C-unwind" fn(i32, *const u8) -> bool =
        crate::upcall_exports_l3::reovim_upcall_l3_sugcmd_choose_begin;
    let _: unsafe extern "C-unwind" fn(*const u8) =
        reovim_text::upcalls::reovim_upcall_l3_sugcmd_msg_puts;
    let _: unsafe extern "C-unwind" fn(*const u8) =
        crate::upcall_exports_l3::reovim_upcall_l3_sugcmd_msg_puts;
    let _: unsafe extern "C-unwind" fn(i32) =
        reovim_text::upcalls::reovim_upcall_l3_sugcmd_msg_advance;
    let _: unsafe extern "C-unwind" fn(i32) =
        crate::upcall_exports_l3::reovim_upcall_l3_sugcmd_msg_advance;
    let _: unsafe extern "C-unwind" fn(bool) =
        reovim_text::upcalls::reovim_upcall_l3_sugcmd_msg_newline;
    let _: unsafe extern "C-unwind" fn(bool) =
        crate::upcall_exports_l3::reovim_upcall_l3_sugcmd_msg_newline;
    let _: unsafe extern "C-unwind" fn(i32, i32) -> i32 =
        reovim_text::upcalls::reovim_upcall_l3_sugcmd_choose_prompt;
    let _: unsafe extern "C-unwind" fn(i32, i32) -> i32 =
        crate::upcall_exports_l3::reovim_upcall_l3_sugcmd_choose_prompt;
    let _: unsafe extern "C-unwind" fn(*mut i32, *mut i32, *mut i32) =
        reovim_text::upcalls::reovim_upcall_l3_sugcmd_msg_state;
    let _: unsafe extern "C-unwind" fn(*mut i32, *mut i32, *mut i32) =
        crate::upcall_exports_l3::reovim_upcall_l3_sugcmd_msg_state;
    let _: unsafe extern "C-unwind" fn() =
        reovim_text::upcalls::reovim_upcall_l3_sugcmd_set_confirm_kind;
    let _: unsafe extern "C-unwind" fn() =
        crate::upcall_exports_l3::reovim_upcall_l3_sugcmd_set_confirm_kind;
    let _: unsafe extern "C-unwind" fn(i32, *mut i32, *mut i32) -> i32 =
        reovim_text::upcalls::reovim_upcall_l3_sugcmd_visual_select;
    let _: unsafe extern "C-unwind" fn(i32, *mut i32, *mut i32) -> i32 =
        crate::upcall_exports_l3::reovim_upcall_l3_sugcmd_visual_select;
    let _: unsafe extern "C-unwind" fn(*mut usize) -> *const u8 =
        reovim_text::upcalls::reovim_upcall_l3_sugcmd_cursor_line;
    let _: unsafe extern "C-unwind" fn(*mut usize) -> *const u8 =
        crate::upcall_exports_l3::reovim_upcall_l3_sugcmd_cursor_line;
    let _: unsafe extern "C-unwind" fn() = reovim_text::upcalls::reovim_upcall_l3_sugcmd_beep_flush;
    let _: unsafe extern "C-unwind" fn() =
        crate::upcall_exports_l3::reovim_upcall_l3_sugcmd_beep_flush;
    let _: unsafe extern "C-unwind" fn() -> bool =
        reovim_text::upcalls::reovim_upcall_l3_sugcmd_undo_save_cursor;
    let _: unsafe extern "C-unwind" fn() -> bool =
        crate::upcall_exports_l3::reovim_upcall_l3_sugcmd_undo_save_cursor;
    let _: unsafe extern "C-unwind" fn(i32, *mut u8, i32, i32, i32, i32) =
        reovim_text::upcalls::reovim_upcall_l3_sugcmd_apply_replace;
    let _: unsafe extern "C-unwind" fn(i32, *mut u8, i32, i32, i32, i32) =
        crate::upcall_exports_l3::reovim_upcall_l3_sugcmd_apply_replace;
    let _: unsafe extern "C-unwind" fn(*const u8, *const u8) =
        reovim_text::upcalls::reovim_upcall_l3_regex_message_arg;
    let _: unsafe extern "C-unwind" fn(*const u8, *const u8) =
        crate::upcall_exports_l3::reovim_upcall_l3_regex_message_arg;
    let _: unsafe extern "C-unwind" fn(*const u8) =
        reovim_text::upcalls::reovim_upcall_l3_regex_iemsg;
    let _: unsafe extern "C-unwind" fn(*const u8) =
        crate::upcall_exports_l3::reovim_upcall_l3_regex_iemsg;
    let _: unsafe extern "C-unwind" fn(i32) -> bool =
        reovim_text::upcalls::reovim_upcall_l3_regex_isprintc;
    let _: unsafe extern "C-unwind" fn(i32) -> bool =
        crate::upcall_exports_l3::reovim_upcall_l3_regex_isprintc;
    let _: unsafe extern "C-unwind" fn(i32) -> i32 =
        reovim_text::upcalls::reovim_upcall_l3_regex_mb_tolower;
    let _: unsafe extern "C-unwind" fn(i32) -> i32 =
        crate::upcall_exports_l3::reovim_upcall_l3_regex_mb_tolower;
    let _: unsafe extern "C-unwind" fn() -> *const *mut u8 =
        reovim_text::upcalls::reovim_upcall_l3_regex_p_cpo_ptr;
    let _: unsafe extern "C-unwind" fn() -> *const *mut u8 =
        crate::upcall_exports_l3::reovim_upcall_l3_regex_p_cpo_ptr;
    let _: unsafe extern "C-unwind" fn(*mut *mut u8, bool, i32) -> i32 =
        reovim_text::upcalls::reovim_upcall_l3_regex_getdigits;
    let _: unsafe extern "C-unwind" fn(*mut *mut u8, bool, i32) -> i32 =
        reovim_expr::upcall_exports::reovim_upcall_l3_regex_getdigits;
    let _: unsafe extern "C-unwind" fn(i32) -> bool =
        reovim_text::upcalls::reovim_upcall_l3_regex_is_ident;
    let _: unsafe extern "C-unwind" fn(i32) -> bool =
        reovim_expr::upcall_exports::reovim_upcall_l3_regex_is_ident;
    let _: unsafe extern "C-unwind" fn(i32) -> bool =
        reovim_text::upcalls::reovim_upcall_l3_regex_is_file;
    let _: unsafe extern "C-unwind" fn(i32) -> bool =
        reovim_expr::upcall_exports::reovim_upcall_l3_regex_is_file;
    let _: unsafe extern "C-unwind" fn(*const u8, *const c_void) -> bool =
        reovim_text::upcalls::reovim_upcall_l3_regex_word_text;
    let _: unsafe extern "C-unwind" fn(*const u8, *const c_void) -> bool =
        reovim_expr::upcall_exports::reovim_upcall_l3_regex_word_text;
    let _: unsafe extern "C-unwind" fn(*mut c_void, *mut c_void, i32, *mut i32, *mut i32) -> bool =
        reovim_text::upcalls::reovim_upcall_l3_regex_mark_position;
    let _: unsafe extern "C-unwind" fn(*mut c_void, *mut c_void, i32, *mut i32, *mut i32) -> bool =
        crate::upcall_exports_l3::reovim_upcall_l3_regex_mark_position;
    let _: unsafe extern "C-unwind" fn() -> *const c_void =
        reovim_text::upcalls::reovim_upcall_l3_regex_visual_pos_ptr;
    let _: unsafe extern "C-unwind" fn() -> *const c_void =
        crate::upcall_exports_l3::reovim_upcall_l3_regex_visual_pos_ptr;
    let _: unsafe extern "C-unwind" fn() -> *const bool =
        reovim_text::upcalls::reovim_upcall_l3_regex_visual_active_ptr;
    let _: unsafe extern "C-unwind" fn() -> *const bool =
        crate::upcall_exports_l3::reovim_upcall_l3_regex_visual_active_ptr;
    let _: unsafe extern "C-unwind" fn() -> *const i32 =
        reovim_text::upcalls::reovim_upcall_l3_regex_visual_mode_ptr;
    let _: unsafe extern "C-unwind" fn() -> *const i32 =
        crate::upcall_exports_l3::reovim_upcall_l3_regex_visual_mode_ptr;
    let _: unsafe extern "C-unwind" fn() -> *const *mut u8 =
        reovim_text::upcalls::reovim_upcall_l3_regex_p_sel_ptr;
    let _: unsafe extern "C-unwind" fn() -> *const *mut u8 =
        crate::upcall_exports_l3::reovim_upcall_l3_regex_p_sel_ptr;
    let _: unsafe extern "C-unwind" fn() -> *const i32 =
        reovim_text::upcalls::reovim_upcall_l3_regex_called_emsg_ptr;
    let _: unsafe extern "C-unwind" fn() -> *const i32 =
        crate::upcall_exports_l3::reovim_upcall_l3_regex_called_emsg_ptr;
    let _: unsafe extern "C-unwind" fn() -> bool =
        reovim_text::upcalls::reovim_upcall_l3_regex_arabic_shaping;
    let _: unsafe extern "C-unwind" fn() -> bool =
        crate::upcall_exports_l3::reovim_upcall_l3_regex_arabic_shaping;
    let _: unsafe extern "C-unwind" fn(i32) -> u32 =
        reovim_text::upcalls::reovim_upcall_l3_regex_input_unicode_property;
    let _: unsafe extern "C-unwind" fn(i32) -> u32 =
        crate::upcall_exports_l3::reovim_upcall_l3_regex_input_unicode_property;
    let _: unsafe extern "C-unwind" fn(i64) -> *mut c_void =
        reovim_text::upcalls::reovim_upcall_l3_regex_tv_list_alloc;
    let _: unsafe extern "C-unwind" fn(i64) -> *mut c_void =
        crate::upcall_exports_l3::reovim_upcall_l3_regex_tv_list_alloc;
    let _: unsafe extern "C-unwind" fn(*mut c_void, *const u8, isize) =
        reovim_text::upcalls::reovim_upcall_l3_regex_tv_list_append_string;
    let _: unsafe extern "C-unwind" fn(*mut c_void, *const u8, isize) =
        crate::upcall_exports_l3::reovim_upcall_l3_regex_tv_list_append_string;
    let _: unsafe extern "C-unwind" fn() -> *mut i64 =
        reovim_text::upcalls::reovim_upcall_l3_regex_option_engine_ptr;
    let _: unsafe extern "C-unwind" fn() -> *mut i64 =
        crate::upcall_exports_l3::reovim_upcall_l3_regex_option_engine_ptr;
    let _: unsafe extern "C-unwind" fn() -> i64 =
        reovim_text::upcalls::reovim_upcall_l3_regex_maxmem;
    let _: unsafe extern "C-unwind" fn() -> i64 =
        crate::upcall_exports_l3::reovim_upcall_l3_regex_maxmem;
    let _: unsafe extern "C-unwind" fn(*mut c_void, i32) -> i32 =
        reovim_text::upcalls::reovim_upcall_l3_regex_line_len;
    let _: unsafe extern "C-unwind" fn(*mut c_void, i32) -> i32 =
        crate::upcall_exports_l3::reovim_upcall_l3_regex_line_len;
    let _: unsafe extern "C-unwind" fn(i64) =
        reovim_text::upcalls::reovim_upcall_l3_regex_class_error;
    let _: unsafe extern "C-unwind" fn(i64) =
        crate::upcall_exports_l3::reovim_upcall_l3_regex_class_error;
    let _: unsafe extern "C-unwind" fn(*mut c_void, i32, *const u8, i32) -> i32 =
        reovim_text::upcalls::reovim_upcall_l3_regex_virtual_width;
    let _: unsafe extern "C-unwind" fn(*mut c_void, i32, *const u8, i32) -> i32 =
        crate::upcall_exports_l3::reovim_upcall_l3_regex_virtual_width;
    let _: unsafe extern "C-unwind" fn(i32, bool, i32) =
        reovim_text::upcalls::reovim_upcall_l3_regex_bt_error;
    let _: unsafe extern "C-unwind" fn(i32, bool, i32) =
        crate::upcall_exports_l3::reovim_upcall_l3_regex_bt_error;
    let _: unsafe extern "C-unwind" fn(i32) =
        reovim_text::upcalls::reovim_upcall_l3_regex_sub_error;
    let _: unsafe extern "C-unwind" fn(i32) =
        crate::upcall_exports_l3::reovim_upcall_l3_regex_sub_error;
    let _: unsafe extern "C-unwind" fn(
        *mut c_void,
        *mut reovim_text::regex_types::Match,
    ) -> *mut u8 = reovim_text::upcalls::reovim_upcall_l3_regex_sub_eval_expr;
    let _: unsafe extern "C-unwind" fn(
        *mut c_void,
        *mut reovim_text::regex_types::Match,
    ) -> *mut u8 = reovim_expr::upcall_exports::reovim_upcall_l3_regex_sub_eval_expr;
    // PR A3r (`spell_output`)
    let _: unsafe extern "C-unwind" fn() -> *mut u8 =
        reovim_text::upcalls::reovim_upcall_l3_out_iobuff_ptr;
    let _: unsafe extern "C-unwind" fn() -> *mut u8 =
        crate::upcall_exports_l3::reovim_upcall_l3_out_iobuff_ptr;
    let _: unsafe extern "C-unwind" fn() -> i32 =
        reovim_text::upcalls::reovim_upcall_l3_out_p_ic_val;
    let _: unsafe extern "C-unwind" fn() -> i32 =
        crate::upcall_exports_l3::reovim_upcall_l3_out_p_ic_val;
    let _: unsafe extern "C-unwind" fn() -> *mut i32 =
        reovim_text::upcalls::reovim_upcall_l3_out_p_ws_ptr;
    let _: unsafe extern "C-unwind" fn() -> *mut i32 =
        crate::upcall_exports_l3::reovim_upcall_l3_out_p_ws_ptr;
    let _: unsafe extern "C-unwind" fn() -> *mut i32 =
        reovim_text::upcalls::reovim_upcall_l3_out_sub_nsubs_ptr;
    let _: unsafe extern "C-unwind" fn() -> *mut i32 =
        crate::upcall_exports_l3::reovim_upcall_l3_out_sub_nsubs_ptr;
    let _: unsafe extern "C-unwind" fn() -> *mut i32 =
        reovim_text::upcalls::reovim_upcall_l3_out_sub_nlines_ptr;
    let _: unsafe extern "C-unwind" fn() -> *mut i32 =
        crate::upcall_exports_l3::reovim_upcall_l3_out_sub_nlines_ptr;
    let _: unsafe extern "C-unwind" fn(i32, *mut u8) =
        reovim_text::upcalls::reovim_upcall_l3_out_ml_append_current;
    let _: unsafe extern "C-unwind" fn(i32, *mut u8) =
        crate::upcall_exports_l3::reovim_upcall_l3_out_ml_append_current;
    let _: unsafe extern "C-unwind" fn(i32) =
        reovim_text::upcalls::reovim_upcall_l3_out_ml_delete_current;
    let _: unsafe extern "C-unwind" fn(i32) =
        crate::upcall_exports_l3::reovim_upcall_l3_out_ml_delete_current;
    let _: unsafe extern "C-unwind" fn(i32, *mut u8, bool) =
        reovim_text::upcalls::reovim_upcall_l3_out_ml_replace_current;
    let _: unsafe extern "C-unwind" fn(i32, *mut u8, bool) =
        crate::upcall_exports_l3::reovim_upcall_l3_out_ml_replace_current;
    let _: unsafe extern "C-unwind" fn(i32, i32, i32, i32) =
        reovim_text::upcalls::reovim_upcall_l3_out_change_inserted;
    let _: unsafe extern "C-unwind" fn(i32, i32, i32, i32) =
        crate::upcall_exports_l3::reovim_upcall_l3_out_change_inserted;
    let _: unsafe extern "C-unwind" fn(*const u8, usize) -> i32 =
        reovim_text::upcalls::reovim_upcall_l3_out_do_search;
    let _: unsafe extern "C-unwind" fn(*const u8, usize) -> i32 =
        crate::upcall_exports_l3::reovim_upcall_l3_out_do_search;
    let _: unsafe extern "C-unwind" fn() =
        reovim_text::upcalls::reovim_upcall_l3_out_msg_start_list;
    let _: unsafe extern "C-unwind" fn() =
        crate::upcall_exports_l3::reovim_upcall_l3_out_msg_start_list;
    let _: unsafe extern "C-unwind" fn(i32) =
        reovim_text::upcalls::reovim_upcall_l3_out_msg_putchar;
    let _: unsafe extern "C-unwind" fn(i32) =
        crate::upcall_exports_l3::reovim_upcall_l3_out_msg_putchar;
    let _: unsafe extern "C-unwind" fn() = reovim_text::upcalls::reovim_upcall_l3_out_msg_end;
    let _: unsafe extern "C-unwind" fn() = crate::upcall_exports_l3::reovim_upcall_l3_out_msg_end;
    let _: unsafe extern "C-unwind" fn() -> bool =
        reovim_text::upcalls::reovim_upcall_l3_out_ex_dump_open_new_buf;
    let _: unsafe extern "C-unwind" fn() -> bool =
        crate::upcall_exports_l3::reovim_upcall_l3_out_ex_dump_open_new_buf;
};

// L9 `reovim-lsp-ts` link-time upcalls.
macro_rules! check_upcall {
    ($name:ident, $def:path, $ty:ty) => {
        const _: () = {
            let _: $ty = reovim_state::upcalls_l8_l9::$name;
            let _: $ty = $def;
        };
    };
}

check_upcall!(
    reovim_upcall_l9_lsp_dump_send_stats,
    reovim_lsp_ts::upcall_targets_l9::REOVIM_UPCALL_L9_LSP_DUMP_SEND_STATS,
    unsafe extern "C-unwind" fn()
);
check_upcall!(
    reovim_upcall_l9_ex_lsp,
    reovim_lsp_ts::upcall_targets_l9::REOVIM_UPCALL_L9_EX_LSP,
    unsafe extern "C-unwind" fn(*const u8, usize)
);
check_upcall!(
    reovim_upcall_l9_lsp_complete,
    reovim_lsp_ts::upcall_targets_l9::REOVIM_UPCALL_L9_LSP_COMPLETE,
    unsafe extern "C-unwind" fn(*const u8, usize, *mut Vec<String>)
);
check_upcall!(
    reovim_upcall_l9_lsp_terminate_remaining,
    reovim_lsp_ts::upcall_targets_l9::REOVIM_UPCALL_L9_LSP_TERMINATE_REMAINING,
    unsafe extern "C-unwind" fn()
);
check_upcall!(
    reovim_upcall_l9_lsp_client_count,
    reovim_lsp_ts::upcall_targets_l9::REOVIM_UPCALL_L9_LSP_CLIENT_COUNT,
    unsafe extern "C-unwind" fn() -> usize
);
check_upcall!(
    reovim_upcall_l9_ts_discard_bg_parses,
    reovim_lsp_ts::upcall_targets_l9::REOVIM_UPCALL_L9_TS_DISCARD_BG_PARSES,
    unsafe extern "C-unwind" fn()
);
check_upcall!(
    reovim_upcall_l9_ts_on_buffer_unload,
    reovim_lsp_ts::upcall_targets_l9::REOVIM_UPCALL_L9_TS_ON_BUFFER_UNLOAD,
    unsafe extern "C-unwind" fn(i32)
);
check_upcall!(
    reovim_upcall_l9_ts_active_highlight_lang,
    reovim_lsp_ts::upcall_targets_l9::REOVIM_UPCALL_L9_TS_ACTIVE_HIGHLIGHT_LANG,
    unsafe extern "C-unwind" fn(i32, *mut Option<String>)
);
check_upcall!(
    reovim_upcall_l9_ts_stop_in_editor,
    reovim_lsp_ts::upcall_targets_l9::REOVIM_UPCALL_L9_TS_STOP_IN_EDITOR,
    unsafe extern "C-unwind" fn(i32) -> bool
);
check_upcall!(
    reovim_upcall_l9_ts_start_in_editor,
    reovim_lsp_ts::reovim_upcall_l9_ts_start_in_editor,
    unsafe extern "C-unwind" fn(i32, *const u8, usize)
);
check_upcall!(
    reovim_upcall_l9_ts_get_captures_at_cursor,
    reovim_lsp_ts::upcall_targets_l9::REOVIM_UPCALL_L9_TS_GET_CAPTURES_AT_CURSOR,
    unsafe extern "C-unwind" fn(i32, *mut Vec<String>)
);
#[cfg(not(test))]
check_upcall!(
    reovim_upcall_l9_read_memline_line,
    reovim_lsp_ts::upcall_targets_l9::REOVIM_UPCALL_L9_READ_MEMLINE_LINE,
    unsafe extern "C-unwind" fn(i32, usize, *mut String)
);

// L8 `reovim-runtime` link-time upcalls.
check_upcall!(
    reovim_upcall_l8_flush_deferred_insert_shows,
    reovim_runtime::upcall_targets_l8::REOVIM_UPCALL_L8_FLUSH_DEFERRED_INSERT_SHOWS,
    unsafe extern "C-unwind" fn()
);
check_upcall!(
    reovim_upcall_l8_run_checkhealth,
    reovim_runtime::upcall_targets_l8::REOVIM_UPCALL_L8_RUN_CHECKHEALTH,
    unsafe extern "C-unwind" fn(*const u8, usize, *const u8, usize)
);
check_upcall!(
    reovim_upcall_l8_health_complete_names,
    reovim_runtime::upcall_targets_l8::REOVIM_UPCALL_L8_HEALTH_COMPLETE_NAMES,
    unsafe extern "C-unwind" fn(*mut Vec<String>)
);
#[cfg(feature = "steel")]
check_upcall!(
    reovim_upcall_l8_try_call_native_man_fn,
    reovim_runtime::upcall_targets_l8::REOVIM_UPCALL_L8_TRY_CALL_NATIVE_MAN_FN,
    unsafe extern "C-unwind" fn(
        *const u8,
        usize,
        *mut crate::value::Value,
        i32,
        *mut crate::value::Value,
    ) -> bool
);
#[cfg(feature = "steel")]
check_upcall!(
    reovim_upcall_l8_dump_filetype_stats,
    reovim_runtime::upcall_targets_l8::REOVIM_UPCALL_L8_DUMP_FILETYPE_STATS,
    unsafe extern "C-unwind" fn()
);
check_upcall!(
    reovim_upcall_l8_matchparen_load_native,
    reovim_runtime::upcall_targets_l8::REOVIM_UPCALL_L8_MATCHPAREN_LOAD_NATIVE,
    unsafe extern "C-unwind" fn()
);
check_upcall!(
    reovim_upcall_l8_discard_processes,
    reovim_runtime::upcall_targets_l8::REOVIM_UPCALL_L8_DISCARD_PROCESSES,
    unsafe extern "C-unwind" fn()
);
const _: unsafe extern "C-unwind" fn(i32) -> i32 =
    reovim_state::upcalls_l2::reovim_upcall_l2_get_shada_parameter;
const _: unsafe extern "C-unwind" fn(i32) -> i32 =
    reovim_runtime::upcall_targets_l8::REOVIM_UPCALL_L2_GET_SHADA_PARAMETER;
const _: unsafe extern "C-unwind" fn(*const core::ffi::c_char, bool) -> i32 =
    reovim_state::upcalls_l2::reovim_upcall_l2_shada_write_file;
const _: unsafe extern "C-unwind" fn(*const core::ffi::c_char, bool) -> i32 =
    reovim_runtime::upcall_targets_l8::REOVIM_UPCALL_L2_SHADA_WRITE_FILE;
check_upcall!(
    reovim_upcall_l8_shada_check_marks_read,
    reovim_runtime::upcall_targets_l8::REOVIM_UPCALL_L8_SHADA_CHECK_MARKS_READ,
    unsafe extern "C-unwind" fn()
);
check_upcall!(
    reovim_upcall_l8_shada_read_everything,
    reovim_runtime::upcall_targets_l8::REOVIM_UPCALL_L8_SHADA_READ_EVERYTHING,
    unsafe extern "C-unwind" fn(*const u8, bool, bool) -> i32
);
check_upcall!(
    reovim_upcall_l8_shada_encode_buflist,
    reovim_runtime::upcall_targets_l8::REOVIM_UPCALL_L8_SHADA_ENCODE_BUFLIST,
    unsafe extern "C-unwind" fn() -> crate::script::api_object::ApiString
);
check_upcall!(
    reovim_upcall_l8_shada_encode_gvars,
    reovim_runtime::upcall_targets_l8::REOVIM_UPCALL_L8_SHADA_ENCODE_GVARS,
    unsafe extern "C-unwind" fn() -> crate::script::api_object::ApiString
);
check_upcall!(
    reovim_upcall_l8_shada_encode_jumps,
    reovim_runtime::upcall_targets_l8::REOVIM_UPCALL_L8_SHADA_ENCODE_JUMPS,
    unsafe extern "C-unwind" fn() -> crate::script::api_object::ApiString
);
check_upcall!(
    reovim_upcall_l8_shada_encode_regs,
    reovim_runtime::upcall_targets_l8::REOVIM_UPCALL_L8_SHADA_ENCODE_REGS,
    unsafe extern "C-unwind" fn() -> crate::script::api_object::ApiString
);
check_upcall!(
    reovim_upcall_l8_shada_read_string,
    reovim_runtime::upcall_targets_l8::REOVIM_UPCALL_L8_SHADA_READ_STRING,
    unsafe extern "C-unwind" fn(crate::script::api_object::ApiString, i32)
);

// L6 `reovim-ui` (`tui` + `ui_client`) link-time upcalls.
const _: () = {
    use reovim_state::script::api_object::{ApiArray, ApiError, ApiObject};
    use reovim_state::upcalls_l6_api as l6a;
    use reovim_state::upcalls_l6_grid as l6g;
    use reovim_state::upcalls_l6_ui as l6u;
    use reovim_state::value::abi_types::UiClientHandler;
    use reovim_ui::upcall_exports as ui_ex;

    macro_rules! check_upcall_l6_ui {
        ($name:ident, $mod:ident, $ty:ty) => {
            let _: $ty = $mod::$name;
            let _: $ty = ui_ex::$name;
        };
    }

    check_upcall_l6_ui!(
        reovim_upcall_l6g_tui_tinput_layout,
        l6g,
        unsafe extern "C-unwind" fn() -> *const c_void
    );
    check_upcall_l6_ui!(
        reovim_upcall_l6g_tui_enable_extended_underline,
        l6g,
        unsafe extern "C-unwind" fn(*mut c_void)
    );
    check_upcall_l6_ui!(
        reovim_upcall_l6g_tui_handle_term_mode,
        l6g,
        unsafe extern "C-unwind" fn(*mut c_void, i32, i32)
    );
    check_upcall_l6_ui!(
        reovim_upcall_l6g_tui_query_bg_color,
        l6g,
        unsafe extern "C-unwind" fn(*mut c_void)
    );
    check_upcall_l6_ui!(
        reovim_upcall_l6g_tui_set_size,
        l6g,
        unsafe extern "C-unwind" fn(*mut c_void, i32, i32)
    );
    check_upcall_l6_ui!(
        reovim_upcall_l6g_tui_startup_timeout,
        l6g,
        unsafe extern "C-unwind" fn(*mut c_void)
    );

    check_upcall_l6_ui!(
        reovim_upcall_l6u_cl_free_all_mem,
        l6u,
        unsafe extern "C-unwind" fn()
    );
    check_upcall_l6_ui!(
        reovim_upcall_l6u_cl_ascii_runs_negotiated,
        l6u,
        unsafe extern "C-unwind" fn() -> bool
    );
    check_upcall_l6_ui!(
        reovim_upcall_l6u_cl_attach_to_restarted_server,
        l6u,
        unsafe extern "C-unwind" fn()
    );
    check_upcall_l6_ui!(
        reovim_upcall_l6u_cl_get_redraw_handler,
        l6u,
        unsafe extern "C-unwind" fn(*const u8, usize, *mut ApiError) -> UiClientHandler
    );
    check_upcall_l6_ui!(
        reovim_upcall_l6u_cl_stop,
        l6u,
        unsafe extern "C-unwind" fn()
    );
    check_upcall_l6_ui!(
        reovim_upcall_l6u_cl_run,
        l6u,
        unsafe extern "C-unwind" fn() -> !
    );
    check_upcall_l6_ui!(
        reovim_upcall_l6u_cl_start_server,
        l6u,
        unsafe extern "C-unwind" fn(*const u8, usize, *const *const u8) -> u64
    );
    check_upcall_l6_ui!(
        reovim_upcall_l6u_cl_event_raw_line,
        l6u,
        unsafe extern "C-unwind" fn(*mut c_void)
    );
    check_upcall_l6_ui!(
        reovim_upcall_l6u_is_grid_line_handler,
        l6u,
        unsafe extern "C-unwind" fn(*const c_void) -> bool
    );
    check_upcall_l6_ui!(
        reovim_upcall_l6u_is_redraw_handler,
        l6u,
        unsafe extern "C-unwind" fn(*const c_void) -> bool
    );
    check_upcall_l6_ui!(
        reovim_upcall_l6u_handle_ui_client_redraw,
        l6u,
        unsafe extern "C-unwind" fn(u64, ApiArray, *mut c_void, *mut ApiError) -> ApiObject
    );
    check_upcall_l6_ui!(
        reovim_upcall_l6a_help_escape_subject,
        l6a,
        unsafe extern "C-unwind" fn(*const u8, usize, *mut Vec<u8>)
    );
    check_upcall_l6_ui!(
        reovim_upcall_l6a_help_local_additions,
        l6a,
        unsafe extern "C-unwind" fn(*mut Option<String>)
    );
    check_upcall_l6_ui!(
        reovim_upcall_l6a_help_resolve_tag,
        l6a,
        unsafe extern "C-unwind" fn(*mut Option<Vec<u8>>)
    );
    check_upcall_l6_ui!(
        reovim_upcall_l6g_comp_syn_init,
        l6g,
        unsafe extern "C-unwind" fn()
    );
    check_upcall_l6_ui!(
        reovim_upcall_l6g_terminal_init,
        l6g,
        unsafe extern "C-unwind" fn()
    );
    check_upcall_l6_ui!(
        reovim_upcall_l6g_terminal_teardown,
        l6g,
        unsafe extern "C-unwind" fn()
    );
    check_upcall_l6_ui!(
        reovim_upcall_l6g_terminal_receive,
        l6g,
        unsafe extern "C-unwind" fn(*mut c_void, *const u8, usize)
    );
    check_upcall_l6_ui!(
        reovim_upcall_l6g_terminal_set_state,
        l6g,
        unsafe extern "C-unwind" fn(*mut c_void, bool)
    );
    check_upcall_l6_ui!(
        reovim_upcall_l6u_c_hl_group_set,
        l6u,
        unsafe extern "C-unwind" fn(reovim_state::script::api_object::ApiString, i64)
    );
};
