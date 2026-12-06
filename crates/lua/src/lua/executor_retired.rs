//! Retired `lua/executor.c` (REOVIM_RUST_CORE): its C entry points, `active_lstate`, the
//! file-scope state (`global_lstate`, `in_fast_callback`, `in_script`, `require_ref`,
//! `main_thread`, `expand_result_array`, `reovim_lua_key_recursive`), the generated
//! `builtin_modules` table, and luv/event/timer host helpers live here.
#![allow(non_upper_case_globals, non_snake_case)]
use super::*;
pub(super) use crate::ffi::libc_ext::exit;
use crate::ffi::libc_ext::{fprintf, fputs, pthread_exit, stderr};
use crate::ffi::luajit::lua_close;
use crate::garray::GArray;
pub(super) use crate::lua::luv::luaopen_luv;
use crate::lua::luv::{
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
use crate::event::{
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
use crate::profile_retired::time_msg;
pub(super) use crate::profile_retired::{time_pop, time_push};
pub(super) use crate::screen::retired::redraw_curbuf_later;
pub(super) use crate::storage::memline::native::{ml_get_buf, ml_get_buf_len, ml_replace};
pub(super) use crate::storage::undo::retired::entry_u_save as u_save;

pub(super) use crate::command::ex_cmds_retired::retired_check_secure as check_secure;
pub(super) use crate::completion::ex_getln_retired::{
    c_cmdpreview_get_bufnr as cmdpreview_get_bufnr, c_cmdpreview_get_ns as cmdpreview_get_ns,
    c_script_get as script_get, c_ui_ext_cmdline_block_leave as ui_ext_cmdline_block_leave,
};
use crate::completion::ex_getln_retired::{
    c_get_user_input as get_user_input,
    c_ui_ext_cmdline_block_append as ui_ext_cmdline_block_append,
};
use crate::completion::user_context::usercmd_retired::uc_mods;
pub(super) use crate::completion::user_context::usercmd_retired::uc_split_args_iter;
pub(super) use crate::environment::access::{
    reovim_os_env_exists as os_env_exists, reovim_os_getenv_noalloc as os_getenv_noalloc,
};
use crate::environment::home::home_replace_save_c as home_replace_save;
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
use crate::startup::main_retired::preserve_exit;
use crate::ui::retired::ui_has;
pub(super) use crate::ui::retired::{ui_add_cb, ui_flush, ui_remove_cb};
pub(super) use crate::value::expression::evaluator::funcs_retired::find_internal_func;

type TimeCallback = unsafe extern "C-unwind" fn(*mut c_void, *mut c_void);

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
const LOOP_UV: usize = 0;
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
const WIN_CURSOR_LNUM: usize = 136;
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
const UI_CMDLINE: i32 = 0;
/// `LUA_REFNIL`.
const LUA_REFNIL: i32 = -1;

const _: () = assert!(size_of::<RefState>() == 12);
const _: () = assert!(size_of::<Event>() == 88);
const _: () = assert!(size_of::<PrintMessage>() == 24);
const _: () = assert!(size_of::<ApiObject>() == 32);
const _: () = assert!(size_of::<GArray>() == 24);

/// `e_outofmem` and `e_fast_api_disabled` (errors.h): Rust copies of the message text.
const E_OUTOFMEM: &core::ffi::CStr = c"E41: Out of memory!";
pub(super) const E_FAST_API_DISABLED: &core::ffi::CStr =
    c"E5560: %s must not be called in a fast event context";

const fn s(text: &core::ffi::CStr) -> *const u8 {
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
pub(super) unsafe extern "C-unwind" fn reovim_lua_track_ref(
    _state: *mut RefState,
    _ref: i32,
    _allocate: bool,
) {
}
pub(super) unsafe extern "C-unwind" fn reovim_lua_finish_ref_tracking(_refs: *mut RefState) {}
pub(super) unsafe extern "C-unwind" fn reovim_lua_runtime_message(
    message: *const u8,
    length: usize,
    text: *const u8,
    script: bool,
) {
    unsafe {
        if script {
            fprintf(stderr, message, length as i32, text);
            fprintf(stderr, s(c"\n"));
        } else {
            crate::message::semsg_multiline_fmt(
                s(c"lua_error"),
                message,
                &[
                    crate::message::FormatArg::Signed(length as i64),
                    crate::message::FormatArg::Str(text),
                ],
            );
        }
    }
}
/// `_(text)`: the build has no working libintl (`HAVE_WORKING_LIBINTL` unset), so `_()` is
/// the identity.
pub(super) unsafe extern "C-unwind" fn reovim_lua_translate(text: *const u8) -> *const u8 {
    text
}
pub(super) unsafe extern "C-unwind" fn reovim_lua_out_of_memory() {
    unsafe { preserve_exit(s(E_OUTOFMEM).cast()) }
}
pub(super) unsafe extern "C-unwind" fn reovim_lua_thread_out_of_memory(state: *mut State) {
    unsafe {
        fprintf(stderr, s(c"%s\n"), s(E_OUTOFMEM));
        lua_close(state);
        pthread_exit(ptr::null_mut());
    }
}
unsafe fn queue(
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
pub(super) unsafe extern "C-unwind" fn reovim_lua_queue_error(
    text: *mut u8,
    kind: i32,
    deferred: bool,
) {
    unsafe {
        queue(
            deferred,
            nlua_luv_error_event,
            text.cast(),
            kind as isize as *mut c_void,
        )
    }
}
pub(super) unsafe extern "C-unwind" fn reovim_lua_queue_schedule(ref_: i32, namespace: u32) {
    unsafe {
        queue(
            false,
            nlua_schedule_event,
            ref_ as isize as *mut c_void,
            namespace as isize as *mut c_void,
        )
    }
}
pub(super) unsafe extern "C-unwind" fn reovim_lua_queue_print(
    text: *mut u8,
    length: i32,
    thread: bool,
) {
    unsafe {
        queue(
            thread,
            nlua_print_event,
            text.cast(),
            length as isize as *mut c_void,
        )
    }
}
/// LuaJIT's default panic handler output for an unprotected error, then `exit(EXIT_FAILURE)`.
pub(super) unsafe fn reovim_lua_panic_exit(text: *const u8) -> ! {
    unsafe {
        let text = if text.is_null() {
            s(c"error object is not a string")
        } else {
            text
        };
        fprintf(
            stderr,
            s(c"PANIC: unprotected error in call to Lua API (%s)\n"),
            text,
        );
        crate::ffi::libc_ext::exit(1)
    }
}
pub(super) unsafe extern "C-unwind" fn reovim_lua_stderr_error(text: *const u8) {
    unsafe {
        fprintf(stderr, s(c"%s\n"), text);
    }
}
pub(crate) unsafe extern "C-unwind" fn reovim_lua_timer_init(timer: *mut c_void) {
    unsafe { time_watcher_init(main_loop_at(0), timer, ptr::null_mut()) }
}
pub(crate) unsafe extern "C-unwind" fn reovim_lua_timer_start(timer: *mut c_void, interval: u64) {
    unsafe {
        time_watcher_start(
            timer,
            core::mem::transmute::<TimeCallback, crate::event::watchers::TimeCallback>(
                dummy_timer_due_cb,
            ),
            interval,
            interval,
        )
    }
}
pub(crate) unsafe extern "C-unwind" fn reovim_lua_timer_close_service(timer: *mut c_void) {
    unsafe {
        time_watcher_close(
            timer,
            Some(core::mem::transmute::<
                TimeCallback,
                crate::event::watchers::TimeCallback,
            >(dummy_timer_close_cb)),
        )
    }
}
pub(crate) unsafe extern "C-unwind" fn reovim_lua_poll_events(timeout: i64) -> bool {
    unsafe { loop_poll_events(main_loop_at(0), timeout) }
}
pub(super) unsafe extern "C-unwind" fn reovim_lua_display_print(
    message: *mut PrintMessage,
    clear: *mut bool,
) {
    unsafe {
        // `NIL` message id: `(Object){ .type = kObjectTypeNil }`.
        let nil: ApiObject = core::mem::zeroed();
        crate::message::reovim_msg_multihl(
            nil,
            ptr::read(message.cast()),
            s(c"lua_print"),
            true,
            false,
            ptr::null_mut(),
            clear,
        );
    }
}
pub(super) unsafe extern "C-unwind" fn reovim_lua_format_print_error(
    buffer: *mut u8,
    capacity: usize,
    index: i32,
    length: usize,
    text: *const u8,
) -> usize {
    unsafe {
        let slice = if text.is_null() || length == 0 {
            ""
        } else {
            &String::from_utf8_lossy(core::slice::from_raw_parts(text, length))
        };
        let msg = format!("E5114: Converting print argument #{index}: {slice}");
        crate::message::copy_bytes_to_buf(buffer, capacity, msg.as_bytes())
    }
}
pub(super) unsafe extern "C-unwind" fn reovim_lua_require_message(
    name: *const u8,
    start: *const u64,
) {
    unsafe {
        let buffer = globals::IObuff.get().cast::<u8>();
        crate::message::format_to_buf(
            buffer,
            IOSIZE,
            s(c"require('%s')"),
            &[crate::message::FormatArg::Str(name)],
        );
        time_msg(buffer, start);
    }
}
pub(super) unsafe extern "C-unwind" fn reovim_lua_argument_required() {
    unsafe {
        emsg((&raw const globals::e_argreq).cast());
    }
}
pub(super) unsafe extern "C-unwind" fn reovim_lua_format_print_expression(
    buffer: *mut u8,
    size: usize,
    expression: *const u8,
) {
    unsafe {
        crate::message::format_to_buf(
            buffer,
            size,
            s(c"vim._print(true, %s)"),
            &[crate::message::FormatArg::Str(expression)],
        );
    }
}
pub(super) unsafe extern "C-unwind" fn reovim_lua_format_function_name(
    buffer: *mut u8,
    capacity: usize,
    name: *const u8,
) {
    unsafe {
        crate::message::format_to_buf(
            buffer,
            capacity,
            s(c"Vimscript function \"%s\""),
            &[crate::message::FormatArg::Str(name)],
        );
    }
}
pub(super) unsafe extern "C-unwind" fn reovim_lua_cursor_line() -> i32 {
    unsafe {
        let curwin = *globals::curwin.get().cast_const().cast::<*mut c_void>();
        *curwin.cast::<u8>().add(WIN_CURSOR_LNUM).cast::<i32>()
    }
}
pub(super) unsafe extern "C-unwind" fn reovim_lua_luv_main(state: *mut State) {
    unsafe {
        luv_set_loop(state, main_loop_at(LOOP_UV));
        luv_set_callback(state, Some(nlua_fast_cfpcall));
    }
}
pub(super) unsafe extern "C-unwind" fn reovim_lua_luv_thread(state: *mut State) {
    unsafe {
        luv_set_callback(state, Some(nlua_luv_thread_cb_cfpcall));
        luv_set_thread(state, Some(nlua_luv_thread_cfpcall));
        luv_set_cthread(state, Some(nlua_luv_thread_cfcpcall));
    }
}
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
pub(super) unsafe extern "C-unwind" fn reovim_lua_stderr_write(text: *const u8) {
    unsafe {
        fputs(text, stderr);
    }
}
pub(super) unsafe extern "C-unwind" fn reovim_lua_warn_ref_leaks(count: i32) {
    unsafe {
        fprintf(stderr, s(c"%d lua references were leaked!"), count);
    }
}
pub(super) unsafe extern "C-unwind" fn reovim_lua_plain_error(format: *const u8, text: *const u8) {
    unsafe {
        crate::message::semsg_multiline_fmt(
            s(c"lua_error"),
            format,
            &[crate::message::FormatArg::Str(text)],
        );
    }
}
pub(super) unsafe extern "C-unwind" fn reovim_lua_home_path(path: *const u8) -> *mut u8 {
    unsafe { home_replace_save(ptr::null_mut(), path) }
}
pub(super) unsafe extern "C-unwind" fn reovim_lua_plain_function_ref(
    arena: *mut Arena,
    ref_: i32,
) -> *mut u8 {
    unsafe { crate::format::output::arena_push_fmt(arena, format_args!("<Lua {ref_}>")).data }
}
pub(super) unsafe extern "C-unwind" fn reovim_lua_source_function_ref(
    arena: *mut Arena,
    ref_: i32,
    source: *const u8,
    line: i32,
) -> *mut u8 {
    unsafe {
        let src = crate::logging::cstr_lossy(source);
        crate::format::output::arena_push_fmt(arena, format_args!("<Lua {ref_}: {src}:{line}>"))
            .data
    }
}
pub(super) unsafe extern "C-unwind" fn reovim_lua_undo_failure() {
    unsafe {
        emsg(s(c"cannot save undo information"));
    }
}
pub(super) unsafe extern "C-unwind" fn reovim_lua_user_input(
    args: *const Value,
    result: *mut Value,
) {
    unsafe { get_user_input(args, result, false, false) }
}
pub(super) unsafe extern "C-unwind" fn reovim_lua_command_ui() -> bool {
    unsafe { ui_has(UI_CMDLINE) }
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

pub(super) unsafe extern "C-unwind" fn reovim_lua_debug_input_line(text: *const u8) {
    // SAFETY: `IObuff` has `IOSIZE` writable bytes and `text` is a valid NUL-terminated string.
    unsafe {
        let buffer = globals::IObuff.get().cast::<u8>();
        let out = core::slice::from_raw_parts_mut(buffer, IOSIZE);
        let text_bytes = core::ffi::CStr::from_ptr(text.cast()).to_bytes();
        format_lua_debug_line_into(out, text_bytes);
        ui_ext_cmdline_block_append(0, buffer);
    }
}
pub(super) unsafe extern "C-unwind" fn reovim_lua_format_modifiers(buffer: *mut u8) {
    // SAFETY: `buffer` is a valid caller-owned output buffer and `cmdmod` is initialized.
    unsafe {
        uc_mods(buffer, globals::cmdmod.get().cast_const().cast(), false);
    }
}
