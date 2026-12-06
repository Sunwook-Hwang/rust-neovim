//! Retired `lua/executor.c` (REOVIM_RUST_CORE): its C entry points, `active_lstate`, the
//! file-scope state (`global_lstate`, `in_fast_callback`, `in_script`, `require_ref`,
//! `main_thread`, `expand_result_array`, `reovim_lua_key_recursive`), the generated
//! `builtin_modules` table, and luv/event/timer host helpers live here.
#![allow(non_upper_case_globals, non_snake_case)]
use super::*;
pub(super) use crate::ffi::libc_ext::exit;
pub(super) use crate::ffi::libc_ext::{fprintf, fputs, pthread_exit, stderr};
pub(super) use crate::ffi::luajit::lua_close;
use crate::garray::GArray;
pub(super) use crate::lua::luv::luaopen_luv;
pub(super) use crate::lua::luv::{
    luv_set_callback, luv_set_cthread, luv_set_loop, luv_set_thread, luv_set_thread_cb,
};
use crate::runtime_rs::uv::os::ThreadId;
use crate::startup::globals_retired as globals;
use crate::value::expression::evaluator::parser::ScriptContext;
use core::mem::size_of;
use reovim_base::SyncCell;

pub(super) use crate::event::multiqueue::{
    entry_multiqueue_empty as multiqueue_empty,
    entry_multiqueue_process_events as multiqueue_process_events,
};
pub(super) use crate::event::watchers::entry_time_watcher_stop as time_watcher_stop;
pub(super) use crate::event::{
    loop_state::{
        entry_loop_poll_events as loop_poll_events,
        entry_loop_schedule_deferred as loop_schedule_deferred,
    },
    multiqueue::entry_multiqueue_put_event as multiqueue_put_event,
    watchers::{
        entry_time_watcher_close as time_watcher_close,
        entry_time_watcher_init as time_watcher_init,
        entry_time_watcher_start as time_watcher_start,
    },
};
pub(super) use crate::keycodes::retired::{
    entry_special_to_buf as special_to_buf, entry_vim_unescape_ks as vim_unescape_ks,
};
pub(super) use crate::lua::converter::{
    api_wrappers_retired::nlua_add_api_functions,
    converter_retired::entry_nlua_init_types as nlua_init_types,
};
pub(super) use crate::message::{emsg, msg_putchar};
pub(super) use crate::paths::retired::entry_fix_fname as fix_fname;
pub(super) use crate::profile_retired::time_msg;
pub(super) use crate::profile_retired::{time_pop, time_push};
pub(super) use crate::screen::retired::redraw_curbuf_later;
pub(super) use crate::storage::memline::native::{ml_get_buf, ml_get_buf_len, ml_replace};
pub(super) use crate::storage::undo::retired::entry_u_save as u_save;

pub(super) use crate::command::ex_cmds_retired::retired_check_secure as check_secure;
pub(super) use crate::completion::ex_getln_retired::{
    c_cmdpreview_get_bufnr as cmdpreview_get_bufnr, c_cmdpreview_get_ns as cmdpreview_get_ns,
    c_script_get as script_get, c_ui_ext_cmdline_block_leave as ui_ext_cmdline_block_leave,
};
pub(super) use crate::completion::ex_getln_retired::{
    c_get_user_input as get_user_input,
    c_ui_ext_cmdline_block_append as ui_ext_cmdline_block_append,
};
pub(super) use crate::completion::user_context::usercmd_retired::uc_mods;
pub(super) use crate::completion::user_context::usercmd_retired::uc_split_args_iter;
pub(super) use crate::environment::access::{
    reovim_os_env_exists as os_env_exists, reovim_os_getenv_noalloc as os_getenv_noalloc,
};
pub(super) use crate::environment::home::home_replace_save_c as home_replace_save;
pub(super) use crate::event::rpc_channel::retired::{rpc_send_call, rpc_send_event};
pub(super) use crate::input::buffer::retired::vgetc;
pub(super) use crate::lua::converter::treesitter::retired::{
    nlua_treesitter_free, nlua_treesitter_init,
};
pub(super) use crate::os_time::entry_os_hrtime as os_hrtime;
pub(super) use crate::runtime::retired::{
    c_cmd_source_buffer as cmd_source_buffer, c_find_script_by_name as find_script_by_name,
    c_new_script_item as new_script_item, c_script_is_lua as script_is_lua,
};
pub(super) use crate::startup::main_retired::os_exit;
pub(super) use crate::startup::main_retired::preserve_exit;
pub(super) use crate::ui::retired::ui_has;
pub(super) use crate::ui::retired::{ui_add_cb, ui_flush, ui_remove_cb};
pub(super) use crate::value::expression::evaluator::funcs_retired::find_internal_func;

pub(super) type TimeCallback = unsafe extern "C-unwind" fn(*mut c_void, *mut c_void);

/// `Event` (event/defs.h): a handler and `EVENT_HANDLER_MAX_ARGC` arguments.
#[repr(C)]
pub struct Event {
    handler: unsafe extern "C-unwind" fn(*mut *mut c_void),
    argv: [*mut c_void; 10],
}

// Values of the original C expressions (the test checks each one against C).
pub(crate) const IOSIZE: usize = 1025;
/// `LUA_ERRMEM`, `LUVF_CALLBACK_NOEXIT`.
pub(crate) const LUA_ERRMEM: i32 = 4;
pub(crate) const LUVF_CALLBACK_NOEXIT: i32 = 1;
/// `FCERR_NONE`, `FCERR_OTHER`.
pub(crate) const FCERR_NONE: i32 = 5;
pub(crate) const FCERR_OTHER: i32 = 6;
/// `offsetof(Loop, uv / events / fast_events / closing)`.
pub(super) const LOOP_UV: usize = 0;
pub(crate) const LOOP_EVENTS: usize = 1072;
pub(crate) const LOOP_FAST_EVENTS: usize = 1088;
pub(super) const LOOP_CLOSING: usize = 1924;
/// `sizeof(TimeWatcher)`, `offsetof(TimeWatcher, events)`.
pub(crate) const TIME_WATCHER_SIZE: usize = 192;
pub(crate) const TIME_WATCHER_EVENTS: usize = 176;
pub(crate) const CMD_equal: i32 = 552;
/// `offsetof(expand_T, xp_luaref / xp_pattern / xp_line / xp_col)`.
pub(crate) use crate::script::lua_abi::XP_LUAREF;
pub(crate) const XP_PATTERN: usize = 0;
pub(crate) const XP_LINE: usize = 112;
pub(crate) const XP_COL: usize = 84;
/// `offsetof(EvalFuncDef, fast)`.
pub(crate) const EVAL_FUNC_FAST: usize = 11;
/// `offsetof(win_T, w_cursor.lnum)`.
pub(super) const WIN_CURSOR_LNUM: usize = 136;
/// `sizeof(lua_Debug)` and `offsetof(lua_Debug, what / source / currentline / linedefined)`.
pub(crate) const LUA_DEBUG_SIZE: usize = 120;
pub(crate) const LUA_DEBUG_WHAT: usize = 24;
pub(crate) const LUA_DEBUG_SOURCE: usize = 32;
pub(crate) const LUA_DEBUG_LINE: usize = 40;
pub(crate) const LUA_DEBUG_DEFINED: usize = 48;
/// `offsetof(scriptitem_T, sn_lua)`, `offsetof(buf_T, b_ml.ml_line_count)`.
pub(crate) const SCRIPT_LUA: usize = 16;
pub(crate) const BUFFER_LINE_COUNT: usize = 8;
pub(crate) const UPD_NOT_VALID: i32 = 40;
/// `offsetof(ucmd_T, uc_name / uc_argt / uc_def / uc_preview_luaref / uc_luaref)`.
pub(crate) const UCMD_OFFSETS: [usize; 5] = [0, 8, 24, 76, 80];
/// `EX_NOSPC`, `EX_NEEDARG`, `EX_EXTRA`.
pub(crate) const ARGUMENT_FLAGS: [u32; 3] = [16, 128, 4];
/// `offsetof(cmdmod_T, cmod_flags / cmod_split / cmod_tab / cmod_verbose)`.
pub(crate) const CMDMOD_OFFSETS: [usize; 4] = [0, 4, 8, 204];
/// `WSP_ABOVE, WSP_BELOW, WSP_TOP, WSP_BOT, WSP_VERT, WSP_HOR`.
pub(crate) const SPLIT_FLAGS: [i32; 6] = [128, 64, 8, 16, 2, 4];
/// `CMOD_SILENT, CMOD_ERRSILENT, CMOD_UNSILENT, CMOD_SANDBOX, CMOD_NOAUTOCMD, CMOD_BROWSE,
/// CMOD_CONFIRM, CMOD_HIDE, CMOD_KEEPALT, CMOD_KEEPJUMPS, CMOD_KEEPMARKS, CMOD_KEEPPATTERNS,
/// CMOD_LOCKMARKS, CMOD_NOSWAPFILE`.
pub(crate) const MODIFIER_FLAGS: [i32; 14] = [
    2, 4, 8, 1, 16, 64, 128, 32, 256, 1024, 512, 4096, 2048, 8192,
];
/// `kUICmdline`.
pub(super) const UI_CMDLINE: i32 = 0;
/// `LUA_REFNIL`.
const LUA_REFNIL: i32 = -1;

const _: () = assert!(size_of::<RefState>() == 12);
const _: () = assert!(size_of::<Event>() == 88);
const _: () = assert!(size_of::<PrintMessage>() == 24);
const _: () = assert!(size_of::<ApiObject>() == 32);
const _: () = assert!(size_of::<GArray>() == 24);

/// `e_outofmem` and `e_fast_api_disabled` (errors.h): Rust copies of the message text.
pub(super) const E_OUTOFMEM: &core::ffi::CStr = c"E41: Out of memory!";
pub(super) const E_FAST_API_DISABLED: &core::ffi::CStr =
    c"E5560: %s must not be called in a fast event context";

pub(super) const fn s(text: &core::ffi::CStr) -> *const u8 {
    text.as_ptr().cast()
}
pub(crate) fn main_loop_at(offset: usize) -> *mut c_void {
    globals::main_loop
        .get()
        .cast::<u8>()
        .wrapping_add(offset)
        .cast()
}

// File-scope state of the retired file.

/// `lua_State *active_lstate = NULL;`
pub static active_lstate: SyncCell<*mut State> = SyncCell::new(ptr::null_mut());
pub(crate) use crate::script::lua_abi::{global_lstate, in_fast_callback};
pub(crate) static in_script: SyncCell<bool> = SyncCell::new(false);
pub(crate) static require_ref: SyncCell<i32> = SyncCell::new(LUA_REFNIL);
static main_thread: std::sync::Mutex<ThreadId> = std::sync::Mutex::new(ThreadId::UNRECORDED);
/// `static garray_T expand_result_array = GA_EMPTY_INIT_VALUE;`
pub(crate) static expand_result_array: SyncCell<GArray> = SyncCell::new(GArray {
    len: 0,
    maxlen: 0,
    itemsize: 0,
    growsize: 1,
    data: ptr::null_mut(),
});
pub(crate) static reovim_lua_key_recursive: SyncCell<bool> = SyncCell::new(false);

/// `static ModuleDef builtin_modules[]` (lua/vim_module.generated.h), embedded by `build.rs`.
#[repr(transparent)]
struct Modules<const N: usize>([Module; N]);
// SAFETY: the table and the blobs it points to are never written.
unsafe impl<const N: usize> Sync for Modules<N> {}
include!(concat!(env!("OUT_DIR"), "/lua_modules.rs"));
/// The builtin module table the kernels index.
pub(super) fn builtin_modules() -> &'static [Module] {
    &BUILTIN_MODULES.0
}

// Exported entry points (executor.c's non-static functions).
pub use super::{
    reovim_lua_call as nlua_call, reovim_lua_ex_lua as ex_lua,
    reovim_lua_get_empty_dict_ref as nlua_get_empty_dict_ref,
    reovim_lua_get_nil_ref as nlua_get_nil_ref, reovim_lua_in_fast_event as nlua_in_fast_event,
    reovim_lua_push_ref as nlua_pushref, reovim_lua_ref_global as nlua_ref_global,
};

/// # Safety
/// As the C function.
#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn api_free_luaref(ref_: i32) {
    // SAFETY: Caller passes a valid Lua registry ref (or LUA_NOREF).
    unsafe { reovim_lua_free_ref(ref_) }
}
/// # Safety
/// As the C function (`LuaRetMode` is an `int`-sized enum).
#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn nlua_exec(
    text: ApiString,
    chunkname: *const u8,
    args: ApiArray,
    mode: i32,
    arena: *mut Arena,
    error: *mut ApiError,
) -> ApiObject {
    // SAFETY: Forwarded with caller-validated C ABI arguments.
    unsafe { reovim_lua_exec(text, chunkname, args, mode, arena, error) }
}
/// # Safety
/// As the C function.
#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn nlua_is_deferred_safe() -> bool {
    // SAFETY: Main-thread Lua runtime state is initialized.
    unsafe { reovim_lua_deferred_safe() }
}
/// # Safety
/// As the C function.
#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn nlua_set_sctx(current: *mut ScriptContext) {
    // SAFETY: Caller provides a valid `ScriptContext` pointer.
    unsafe { reovim_lua_set_sctx(current) }
}
/// # Safety
/// As the C function.
#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn nlua_funcref_str(ref_: i32, arena: *mut Arena) -> *mut u8 {
    // SAFETY: Caller provides a valid Lua ref and arena pointer.
    unsafe { reovim_lua_funcref_str(ref_, arena) }
}

// Re-exports of `reovim_lua_*` callbacks and Lua C functions under their legacy names.
pub(super) use super::{
    reovim_lua_common_free_all_mem as nlua_common_free_all_mem, reovim_lua_debug as nlua_debug,
    reovim_lua_empty_dict_tostring as nlua_empty_dict_tostring,
    reovim_lua_fast_call as nlua_fast_cfpcall, reovim_lua_getenv as reovim_lua_getenv_callback,
    reovim_lua_is_thread as nlua_is_thread, reovim_lua_luv_error_event as nlua_luv_error_event,
    reovim_lua_module_preloader as nlua_module_preloader, reovim_lua_nil_index as nlua_nil_index,
    reovim_lua_nil_tostring as nlua_nil_tostring, reovim_lua_print as nlua_print,
    reovim_lua_print_event as nlua_print_event, reovim_lua_require as nlua_require,
    reovim_lua_rpcnotify as nlua_rpcnotify, reovim_lua_rpcrequest as nlua_rpcrequest,
    reovim_lua_schedule as nlua_schedule, reovim_lua_schedule_event as nlua_schedule_event,
    reovim_lua_thread_acquire_vm as nlua_thread_acquire_vm,
    reovim_lua_thread_c_call as nlua_luv_thread_cfcpcall,
    reovim_lua_thread_call as nlua_luv_thread_cfpcall,
    reovim_lua_thread_callback_call as nlua_luv_thread_cb_cfpcall,
    reovim_lua_thread_runtime as nlua_thr_api_nvim__get_runtime,
    reovim_lua_timer_close as dummy_timer_close_cb, reovim_lua_timer_due as dummy_timer_due_cb,
    reovim_lua_ui_attach as nlua_ui_attach, reovim_lua_ui_detach as nlua_ui_detach,
    reovim_lua_wait as nlua_wait,
};

// The ported `static` host helpers.

/// Reference tracking is compiled in only with AddressSanitizer (`NLUA_TRACK_REFS`).
pub(super) fn reovim_lua_track_ref(_state: *mut RefState, _ref: i32, _allocate: bool) {}
pub(super) fn reovim_lua_finish_ref_tracking(_refs: *mut RefState) {}
/// `_(text)`: the build has no working libintl (`HAVE_WORKING_LIBINTL` unset), so `_()` is
/// the identity.
pub(super) fn reovim_lua_translate(text: *const u8) -> *const u8 {
    text
}
pub(super) unsafe fn queue(
    deferred: bool,
    handler: unsafe extern "C-unwind" fn(*mut *mut c_void),
    a: *mut c_void,
    b: *mut c_void,
) {
    let mut argv = [ptr::null_mut(); 10];
    argv[0] = a;
    argv[1] = b;
    // SAFETY: same `repr(C)` layout; the queue calls the `C-unwind` handler through the `C` ABI
    // pointer type it stores, as it did when this file declared the C prototypes.
    let event = unsafe {
        core::mem::transmute::<Event, crate::event::multiqueue::Event>(Event { handler, argv })
    };
    unsafe {
        if deferred {
            loop_schedule_deferred(main_loop_at(0), event);
        } else {
            multiqueue_put_event(*main_loop_at(LOOP_EVENTS).cast(), event);
        }
    }
}
/// LuaJIT's default panic handler output for an unprotected error, then `exit(EXIT_FAILURE)`.
pub(super) fn reovim_lua_main_thread_current() -> bool {
    main_thread
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .same_as(ThreadId::current())
}
pub(super) fn reovim_lua_set_thread_callbacks() {
    luv_set_thread_cb(Some(nlua_thread_acquire_vm), Some(nlua_common_free_all_mem));
}
pub(super) fn reovim_lua_record_main_thread() {
    *main_thread.lock().unwrap_or_else(|e| e.into_inner()) = ThreadId::current();
}
/// Pure Safe Rust bounded formatter for `"lua_debug> <text>\0"` into a fixed buffer.
pub fn format_lua_debug_line_into(out: &mut [u8], text: &[u8]) {
    const PREFIX: &[u8] = b"lua_debug> ";
    if out.is_empty() {
        return;
    }
    let limit = out.len() - 1;
    let prefix_len = PREFIX.len().min(limit);
    out[..prefix_len].copy_from_slice(&PREFIX[..prefix_len]);
    let body_len = text.len().min(limit - prefix_len);
    out[prefix_len..prefix_len + body_len].copy_from_slice(&text[..body_len]);
    out[prefix_len + body_len] = 0;
}

#[cfg(test)]
mod executor_retired_safe_tests {
    use super::{format_lua_debug_line_into, reovim_lua_translate};

    #[test]
    fn format_lua_debug_line_bounds_and_nul_terminates() {
        let mut buf = [0xAAu8; 20];
        format_lua_debug_line_into(&mut buf, b"print(1)");
        assert_eq!(&buf[..20], b"lua_debug> print(1)\0");

        let mut tiny = [0xAAu8; 6];
        format_lua_debug_line_into(&mut tiny, b"abcdef");
        assert_eq!(&tiny[..6], b"lua_d\0");

        let mut empty: [u8; 0] = [];
        format_lua_debug_line_into(&mut empty, b"x");
    }

    #[test]
    fn translate_is_identity_pointer() {
        let p = c"hello".as_ptr().cast::<u8>();
        assert_eq!(reovim_lua_translate(p), p);
    }
}
