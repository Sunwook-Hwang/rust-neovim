//! Retired `lua/executor.c` (REOVIM_RUST_CORE): its 42 C entry points, `active_lstate`, the
//! file-scope state (`global_lstate`, `in_fast_callback`, `in_script`, `require_ref`,
//! `main_thread`, `expand_result_array`, `reovim_lua_key_recursive`), the generated
//! `builtin_modules` table, the `static` Lua C functions, luv/event/timer callbacks and host
//! helpers, and `reovim_lua_runtime_host` now live here. Every scalar host field is the value
//! of the original C initializer and every pointer names the same object or function (checked
//! by `tests/lua_retired_executor_verify.py`).
#![allow(non_upper_case_globals, non_snake_case)]
use super::*;
use crate::allocation::Block;
use crate::api::incoming::{
    reovim_api_direct_api_clear_error, reovim_api_direct_ns_initialized,
    reovim_api_indirect_reovim_lua_argument_conversion_error,
    reovim_api_indirect_reovim_lua_context, reovim_api_indirect_reovim_lua_invalid_channel,
    reovim_api_indirect_reovim_lua_runtime_error, reovim_api_indirect_reovim_lua_try_enter,
    reovim_api_indirect_reovim_lua_try_leave,
};
use crate::cursor::CursorHost;
use crate::filesystem::buffered::{
    Descriptor, entry_file_close, entry_file_open_stdin, entry_file_read,
};
use crate::garray::{ArrayHost, GArray};
use crate::lua::converter::stdlib::StdlibHost;
use crate::value::ValueHost;
use crate::value::expression::evaluator::parser::ScriptContext;
use crate::value::expression::evaluator::userfunc::ExCommand;
use core::mem::{size_of, transmute};

// C functions and globals the table and the ported helpers name. Other modules declare some
// of them with other pointee types or the other unwind ABI.
#[allow(clashing_extern_declarations)]
unsafe extern "C-unwind" {
    static reovim_cursor_host: CursorHost;
    static reovim_lua_converter_host: ConverterHost;
    static reovim_lua_stdlib_host: StdlibHost;
    static reovim_array_host: ArrayHost;
    static reovim_value_host: ValueHost;
    static mut nlua_global_refs: *mut RefState;
    static nlua_disable_preload: bool;
    static mut IObuff: [u8; IOSIZE];
    /// `Loop`; only addresses inside it are used here.
    static mut main_loop: u8;
    static ui_event_ns_id: u32;
    static mut textlock: i32;
    static mut expr_map_lock: i32;
    static mut got_int: bool;
    static e_argreq: [u8; 0];
    static time_fd: *mut c_void;
    static mod_mask: i32;
    static mut force_abort: bool;
    static mut suppress_errthrow: bool;
    static mut did_throw: bool;
    static mut did_emsg: i32;
    static mut current_sctx: ScriptContext;
    static p_verbose: i64;
    static ui_ext_names: [*const u8; 0];
    static mut ui_refresh_cmdheight: bool;
    static mut curbuf: *mut c_void;
    static curwin: *mut c_void;
    /// `cmdmod_T`; only its address is used here.
    static mut cmdmod: u8;
    #[cfg_attr(target_os = "macos", link_name = "__stderrp")]
    static stderr: *mut c_void;

    fn check_secure() -> bool;
    fn ui_remove_cb(namespace: u32, checkerr: bool);
    fn os_getenv_noalloc(name: *const u8) -> *mut u8;
    fn multiqueue_empty(queue: *mut c_void) -> bool;
    fn multiqueue_process_events(queue: *mut c_void);
    fn os_hrtime() -> u64;
    fn ui_flush();
    fn vgetc() -> i32;
    fn time_push(rel: *mut u64, start: *mut u64);
    fn cmd_source_buffer(command: *const c_void, lua: bool);
    fn script_get(command: *mut c_void, length: *mut usize) -> *mut u8;
    fn rpc_send_call(
        channel: u64,
        method: *const u8,
        args: ApiArray,
        result_mem: *mut *mut Block,
        error: *mut ApiError,
    ) -> ApiObject;
    fn rpc_send_event(channel: u64, name: *const u8, args: ApiArray) -> bool;
    fn special_to_buf(key: i32, modifiers: i32, escape_ks: bool, dst: *mut u8) -> u32;
    fn vim_unescape_ks(text: *mut u8);
    fn find_internal_func(name: *const u8) -> *const c_void;
    fn nlua_add_api_functions(state: *mut State);
    fn nlua_init_types(state: *mut State);
    fn nlua_treesitter_init(state: *mut State);
    fn nlua_treesitter_free();
    fn luaopen_luv(state: *mut State) -> i32;
    fn os_env_exists(name: *const u8, nonempty: bool) -> bool;
    fn os_exit(status: i32) -> !;
    fn script_is_lua(id: i32) -> bool;
    fn fix_fname(name: *const u8) -> *mut u8;
    fn find_script_by_name(name: *mut u8) -> i32;
    fn new_script_item(name: *mut u8, id: *mut i32) -> *mut c_void;
    fn ui_add_cb(namespace: u32, callback: i32, extensions: *mut bool);
    fn u_save(top: i32, bottom: i32) -> i32;
    fn ml_get_buf(buffer: *mut c_void, line: i32) -> *mut u8;
    fn ml_get_buf_len(buffer: *mut c_void, line: i32) -> i32;
    fn ml_replace(line: i32, text: *mut u8, copy: bool) -> i32;
    fn redraw_curbuf_later(kind: i32);
    fn ui_ext_cmdline_block_leave();
    fn msg_putchar(c: i32);
    fn uc_split_args_iter(
        arg: *const u8,
        length: usize,
        end: *mut usize,
        buffer: *mut u8,
        word_length: *mut usize,
    ) -> bool;
    fn cmdpreview_get_ns() -> i32;
    fn cmdpreview_get_bufnr() -> i32;

    fn preserve_exit(message: *const u8) -> !;
    fn lua_close(state: *mut State);
    fn pthread_exit(value: *mut c_void) -> !;
    fn multiqueue_put_event(queue: *mut c_void, event: Event);
    fn loop_schedule_deferred(event_loop: *mut c_void, event: Event);
    fn time_watcher_init(event_loop: *mut c_void, timer: *mut c_void, data: *mut c_void);
    fn time_watcher_start(timer: *mut c_void, callback: TimeCallback, timeout: u64, repeat: u64);
    fn time_watcher_stop(timer: *mut c_void);
    fn time_watcher_close(timer: *mut c_void, callback: TimeCallback);
    fn loop_poll_events(event_loop: *mut c_void, ms: i64) -> bool;
    fn msg_multihl(
        id: ApiObject,
        message: PrintMessage,
        kind: *const u8,
        history: bool,
        err: bool,
        data: *mut c_void,
        clear: *mut bool,
    ) -> ApiObject;
    fn time_msg(message: *const u8, start: *const u64);
    fn emsg(text: *const u8) -> bool;
    fn get_user_input(args: *const Value, result: *mut Value, dialog: bool, secret: bool);
    fn ui_has(extension: i32) -> bool;
    fn ui_ext_cmdline_block_append(indent: usize, line: *const u8);
    fn uc_mods(buffer: *mut u8, modifiers: *const c_void, quote: bool) -> usize;
    fn home_replace_save(buffer: *mut c_void, path: *const u8) -> *mut u8;
    fn fputs(text: *const u8, stream: *mut c_void) -> i32;
    fn luv_set_loop(state: *mut State, uv_loop: *mut c_void);
    fn luv_set_callback(state: *mut State, pcall: CfPcall);
    fn luv_set_thread(state: *mut State, pcall: CfPcall);
    fn luv_set_cthread(state: *mut State, cpcall: CfCpcall);
    fn luv_set_thread_cb(
        acquire: unsafe extern "C-unwind" fn() -> *mut State,
        release: unsafe extern "C-unwind" fn(*mut State),
    );
    fn uv_thread_self() -> usize;
    fn uv_thread_equal(left: *const usize, right: *const usize) -> i32;
}
#[allow(clashing_extern_declarations)]
unsafe extern "C" {
    // Declared with the plain C ABI, as elsewhere in the crate; the table stores them as the
    // `C-unwind` pointers its fields name (same machine ABI).
    fn time_pop(start: u64);
    fn exit(status: i32) -> !;
    fn fprintf(stream: *mut c_void, format: *const u8, ...) -> i32;
    fn snprintf(output: *mut u8, size: usize, format: *const u8, ...) -> i32;
    fn vim_snprintf(output: *mut u8, size: usize, format: *const u8, ...) -> i32;
    fn semsg_multiline(kind: *const u8, format: *const u8, ...) -> bool;
    fn arena_printf(arena: *mut Arena, format: *const u8, ...) -> ApiString;
}

type CfPcall = unsafe extern "C-unwind" fn(*mut State, i32, i32, i32) -> i32;
type CfCpcall = unsafe extern "C-unwind" fn(
    *mut State,
    unsafe extern "C-unwind" fn(*mut State) -> i32,
    *mut c_void,
    i32,
) -> i32;
type TimeCallback = unsafe extern "C-unwind" fn(*mut c_void, *mut c_void);
type LuaFunction = unsafe extern "C-unwind" fn(*mut State) -> i32;

/// `Event` (event/defs.h): a handler and `EVENT_HANDLER_MAX_ARGC` arguments.
#[repr(C)]
pub struct Event {
    handler: unsafe extern "C-unwind" fn(*mut *mut c_void),
    argv: [*mut c_void; 10],
}

// Values of the original C expressions (the test checks each one against C).
const IOSIZE: usize = 1025;
/// `LUA_ERRMEM`, `LUVF_CALLBACK_NOEXIT`.
const LUA_ERRMEM: i32 = 4;
const LUVF_CALLBACK_NOEXIT: i32 = 1;
/// `FCERR_NONE`, `FCERR_OTHER`.
const FCERR_NONE: i32 = 5;
const FCERR_OTHER: i32 = 6;
/// `offsetof(Loop, uv / events / fast_events / closing)`.
const LOOP_UV: usize = 0;
const LOOP_EVENTS: usize = 1072;
const LOOP_FAST_EVENTS: usize = 1088;
const LOOP_CLOSING: usize = 1924;
/// `sizeof(TimeWatcher)`, `offsetof(TimeWatcher, events)`.
const TIME_WATCHER_SIZE: usize = 192;
const TIME_WATCHER_EVENTS: usize = 176;
const CMD_equal: i32 = 552;
/// `offsetof(expand_T, xp_luaref / xp_pattern / xp_line / xp_col)`.
const XP_LUAREF: usize = 40;
const XP_PATTERN: usize = 0;
const XP_LINE: usize = 112;
const XP_COL: usize = 84;
/// `offsetof(EvalFuncDef, fast)`.
const EVAL_FUNC_FAST: usize = 11;
/// `offsetof(win_T, w_cursor.lnum)`.
const WIN_CURSOR_LNUM: usize = 136;
/// `sizeof(lua_Debug)` and `offsetof(lua_Debug, what / source / currentline / linedefined)`.
const LUA_DEBUG_SIZE: usize = 120;
const LUA_DEBUG_WHAT: usize = 24;
const LUA_DEBUG_SOURCE: usize = 32;
const LUA_DEBUG_LINE: usize = 40;
const LUA_DEBUG_DEFINED: usize = 48;
/// `offsetof(scriptitem_T, sn_lua)`, `offsetof(buf_T, b_ml.ml_line_count)`.
const SCRIPT_LUA: usize = 16;
const BUFFER_LINE_COUNT: usize = 8;
const UPD_NOT_VALID: i32 = 40;
/// `offsetof(ucmd_T, uc_name / uc_argt / uc_def / uc_preview_luaref / uc_luaref)`.
const UCMD_OFFSETS: [usize; 5] = [0, 8, 24, 76, 80];
/// `EX_NOSPC`, `EX_NEEDARG`, `EX_EXTRA`.
const ARGUMENT_FLAGS: [u32; 3] = [16, 128, 4];
/// `offsetof(cmdmod_T, cmod_flags / cmod_split / cmod_tab / cmod_verbose)`.
const CMDMOD_OFFSETS: [usize; 4] = [0, 4, 8, 204];
/// `WSP_ABOVE, WSP_BELOW, WSP_TOP, WSP_BOT, WSP_VERT, WSP_HOR`.
const SPLIT_FLAGS: [i32; 6] = [128, 64, 8, 16, 2, 4];
/// `CMOD_SILENT, CMOD_ERRSILENT, CMOD_UNSILENT, CMOD_SANDBOX, CMOD_NOAUTOCMD, CMOD_BROWSE,
/// CMOD_CONFIRM, CMOD_HIDE, CMOD_KEEPALT, CMOD_KEEPJUMPS, CMOD_KEEPMARKS, CMOD_KEEPPATTERNS,
/// CMOD_LOCKMARKS, CMOD_NOSWAPFILE`.
const MODIFIER_FLAGS: [i32; 14] = [
    2, 4, 8, 1, 16, 64, 128, 32, 256, 1024, 512, 4096, 2048, 8192,
];
/// `kUICmdline`.
const UI_CMDLINE: i32 = 0;
/// `LUA_REFNIL`.
const LUA_REFNIL: i32 = -1;

const _: () = assert!(size_of::<RuntimeHost>() == 1520);
const _: () = assert!(size_of::<RefState>() == 12);
const _: () = assert!(size_of::<Event>() == 88);
const _: () = assert!(size_of::<PrintMessage>() == 24);
const _: () = assert!(size_of::<ApiObject>() == 32);
const _: () = assert!(size_of::<GArray>() == 24);

/// `e_outofmem` and `e_fast_api_disabled` (errors.h): Rust copies of the message text.
const E_OUTOFMEM: &core::ffi::CStr = c"E41: Out of memory!";
const E_FAST_API_DISABLED: &core::ffi::CStr =
    c"E5560: %s must not be called in a fast event context";

const fn s(text: &core::ffi::CStr) -> *const u8 {
    text.as_ptr().cast()
}
fn host() -> *const RuntimeHost {
    &raw const reovim_lua_runtime_host
}
fn main_loop_at(offset: usize) -> *mut c_void {
    (&raw mut main_loop).wrapping_add(offset).cast()
}

// File-scope state of the retired file.

/// `lua_State *active_lstate = NULL;`
#[unsafe(no_mangle)]
pub static mut active_lstate: *mut State = ptr::null_mut();
static mut global_lstate: *mut State = ptr::null_mut();
static mut in_fast_callback: i32 = 0;
static mut in_script: bool = false;
static mut require_ref: i32 = LUA_REFNIL;
static mut main_thread: usize = 0;
/// `static garray_T expand_result_array = GA_EMPTY_INIT_VALUE;`
static mut expand_result_array: GArray = GArray {
    len: 0,
    maxlen: 0,
    itemsize: 0,
    growsize: 1,
    data: ptr::null_mut(),
};
static mut reovim_lua_key_recursive: bool = false;

/// `static ModuleDef builtin_modules[]` (lua/vim_module.generated.h), embedded by `build.rs`.
#[repr(transparent)]
struct Modules<const N: usize>([Module; N]);
// SAFETY: the table and the blobs it points to are never written.
unsafe impl<const N: usize> Sync for Modules<N> {}
include!(concat!(env!("OUT_DIR"), "/lua_modules.rs"));

// Exported entry points (executor.c's non-static functions).

/// # Safety
/// As the C function.
#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn get_global_lstate() -> *mut State {
    unsafe { reovim_lua_get_global(host()) }
}
/// # Safety
/// As the C function.
#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn nlua_error(state: *mut State, message: *const u8) {
    unsafe { reovim_lua_error(state, message, host()) }
}
/// # Safety
/// As the C function.
#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn nlua_pcall(state: *mut State, nargs: i32, nresults: i32) -> i32 {
    unsafe { reovim_lua_pcall(state, nargs, nresults, host()) }
}
/// # Safety
/// As the C function.
#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn nlua_get_nil_ref(state: *mut State) -> i32 {
    unsafe { reovim_lua_get_nil_ref(state, host()) }
}
/// # Safety
/// As the C function.
#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn nlua_get_empty_dict_ref(state: *mut State) -> i32 {
    unsafe { reovim_lua_get_empty_dict_ref(state, host()) }
}
/// # Safety
/// As the C function.
#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn nlua_get_global_ref_count() -> i32 {
    unsafe { reovim_lua_ref_count(host()) }
}
/// # Safety
/// As the C function.
#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn nlua_init(argv: *mut *mut u8, argc: i32, lua_arg0: i32) {
    unsafe { reovim_lua_init(argv, argc, lua_arg0, host()) }
}
/// # Safety
/// As the C function.
#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn nlua_run_script(argv: *mut *mut u8, argc: i32, lua_arg0: i32) -> ! {
    unsafe { reovim_lua_run_script(argv, argc, lua_arg0, host()) }
}
/// # Safety
/// As the C function.
#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn nlua_free_all_mem() {
    unsafe { reovim_lua_free_all_mem(host()) }
}
/// # Safety
/// As the C function (also the `vim.in_fast_event` Lua function).
#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn nlua_in_fast_event(state: *mut State) -> i32 {
    unsafe { reovim_lua_in_fast_event(state, host()) }
}
/// # Safety
/// As the C function (also the `vim.call` Lua function).
#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn nlua_call(state: *mut State) -> i32 {
    unsafe { reovim_lua_call(state, host()) }
}
/// # Safety
/// As the C function.
#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn nlua_ref(
    state: *mut State,
    refs: *mut RefState,
    index: i32,
) -> i32 {
    unsafe { reovim_lua_ref(state, refs, index, host()) }
}
/// # Safety
/// As the C function.
#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn nlua_ref_global(state: *mut State, index: i32) -> i32 {
    unsafe { reovim_lua_ref_global(state, index, host()) }
}
/// # Safety
/// As the C function.
#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn nlua_unref(state: *mut State, refs: *mut RefState, ref_: i32) {
    unsafe { reovim_lua_unref(state, refs, ref_, host()) }
}
/// # Safety
/// As the C function.
#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn nlua_unref_global(state: *mut State, ref_: i32) {
    unsafe { reovim_lua_unref_global(state, ref_, host()) }
}
/// # Safety
/// As the C function.
#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn api_free_luaref(ref_: i32) {
    unsafe { reovim_lua_free_ref(ref_, host()) }
}
/// # Safety
/// As the C function.
#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn nlua_pushref(state: *mut State, ref_: i32) {
    unsafe { reovim_lua_push_ref(state, ref_, host()) }
}
/// # Safety
/// As the C function.
#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn api_new_luaref(original: i32) -> i32 {
    unsafe { reovim_lua_copy_ref(original, host()) }
}
/// # Safety
/// As the C function.
#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn nlua_typval_eval(
    text: ApiString,
    arg: *mut Value,
    result: *mut Value,
) {
    unsafe { reovim_lua_typval_eval(text, arg, result, host()) }
}
/// # Safety
/// As the C function.
#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn nlua_typval_call(
    text: *const u8,
    length: usize,
    args: *mut Value,
    count: i32,
    result: *mut Value,
) {
    unsafe { reovim_lua_typval_call(text, length, args, count, result, host()) }
}
/// # Safety
/// As the C function.
#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn nlua_call_user_expand_func(
    expansion: *mut c_void,
    result: *mut Value,
) {
    unsafe { reovim_lua_user_expand(expansion, result, host()) }
}
/// # Safety
/// As the C function.
#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn nlua_exec_ga(array: *mut GArray, name: *const u8) {
    unsafe { reovim_lua_exec_ga(array, name, host()) }
}
/// # Safety
/// As the C function.
#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn typval_exec_lua_callable(
    ref_: i32,
    count: i32,
    args: *mut Value,
    result: *mut Value,
) -> i32 {
    unsafe { reovim_lua_typval_callable(ref_, count, args, result, host()) }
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
    unsafe { reovim_lua_exec(text, chunkname, args, mode, arena, error, host()) }
}
/// # Safety
/// As the C function.
#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn nlua_ref_is_function(ref_: i32) -> bool {
    unsafe { reovim_lua_ref_is_function(ref_, host()) }
}
/// # Safety
/// As the C function.
#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn nlua_call_ref(
    ref_: i32,
    name: *const u8,
    args: ApiArray,
    mode: i32,
    arena: *mut Arena,
    error: *mut ApiError,
) -> ApiObject {
    unsafe { reovim_lua_call_ref(ref_, name, args, mode, arena, error, host()) }
}
/// # Safety
/// As the C function.
#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn nlua_call_ref_ctx(
    fast: bool,
    ref_: i32,
    name: *const u8,
    args: ApiArray,
    mode: i32,
    arena: *mut Arena,
    error: *mut ApiError,
) -> ApiObject {
    unsafe { reovim_lua_call_ref_ctx(fast, ref_, name, args, mode, arena, error, host()) }
}
/// # Safety
/// As the C function.
#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn nlua_is_deferred_safe() -> bool {
    unsafe { reovim_lua_deferred_safe(host()) }
}
/// # Safety
/// As the C function.
#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn ex_lua(command: *mut ExCommand) {
    unsafe { reovim_lua_ex_lua(command, host()) }
}
/// # Safety
/// As the C function.
#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn ex_luado(command: *mut ExCommand) {
    unsafe { reovim_lua_ex_luado(command, host()) }
}
/// # Safety
/// As the C function.
#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn ex_luafile(command: *mut ExCommand) {
    unsafe { reovim_lua_ex_luafile(command, host()) }
}
/// # Safety
/// As the C function.
#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn nlua_exec_file(path: *const u8) -> bool {
    unsafe { reovim_lua_exec_file(path, host()) }
}
/// # Safety
/// As the C function.
#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn nlua_expand_pat(expansion: *mut c_void) {
    unsafe { reovim_lua_expand_pat(expansion, host()) }
}
/// # Safety
/// As the C function.
#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn nlua_expand_get_matches(
    count: *mut i32,
    results: *mut *mut *mut u8,
) -> i32 {
    unsafe { reovim_lua_expand_get_matches(count, results, host()) }
}
/// # Safety
/// As the C function.
#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn nlua_is_table_from_lua(arg: *const Value) -> bool {
    unsafe { reovim_lua_is_table(arg, host()) }
}
/// # Safety
/// As the C function.
#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn nlua_register_table_as_callable(arg: *const Value) -> *mut u8 {
    unsafe { reovim_lua_table_callable(arg, host()) }
}
/// # Safety
/// As the C function.
#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn nlua_execute_on_key(key: i32, typed: *mut u8) -> bool {
    unsafe { reovim_lua_execute_on_key(key, typed, host()) }
}
/// # Safety
/// As the C function.
#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn nlua_set_sctx(current: *mut ScriptContext) {
    unsafe { reovim_lua_set_sctx(current, host()) }
}
/// # Safety
/// As the C function.
#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn nlua_do_ucmd(
    user: *mut c_void,
    command: *mut ExCommand,
    preview: bool,
) -> i32 {
    unsafe { reovim_lua_do_ucmd(user, command, preview, host()) }
}
/// # Safety
/// As the C function.
#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn nlua_funcref_str(ref_: i32, arena: *mut Arena) -> *mut u8 {
    unsafe { reovim_lua_funcref_str(ref_, arena, host()) }
}
/// # Safety
/// As the C function.
#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn nlua_init_defaults() {
    unsafe { reovim_lua_init_defaults(host()) }
}
/// # Safety
/// As the C function.
#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn nlua_func_exists(name: *const u8) -> bool {
    unsafe { reovim_lua_func_exists(name, host()) }
}

// The `static` Lua C functions and callbacks (each was a one-line forward to its
// `reovim_lua_*` implementation with `&reovim_lua_runtime_host`).

macro_rules! forward {
    ($($name:ident($($arg:ident: $ty:ty),*) -> $ret:ty = $target:ident;)*) => {$(
        unsafe extern "C-unwind" fn $name($($arg: $ty),*) -> $ret {
            unsafe { $target($($arg,)* host()) }
        }
    )*};
}
forward! {
    nlua_luv_error_event(argv: *mut *mut c_void) -> () = reovim_lua_luv_error_event;
    nlua_fast_cfpcall(state: *mut State, nargs: i32, nresult: i32, flags: i32) -> i32 = reovim_lua_fast_call;
    nlua_luv_thread_cb_cfpcall(state: *mut State, nargs: i32, nresult: i32, flags: i32) -> i32 = reovim_lua_thread_callback_call;
    nlua_luv_thread_cfpcall(state: *mut State, nargs: i32, nresult: i32, flags: i32) -> i32 = reovim_lua_thread_call;
    nlua_luv_thread_cfcpcall(state: *mut State, func: LuaFunction, ud: *mut c_void, flags: i32) -> i32 = reovim_lua_thread_c_call;
    nlua_thr_api_nvim__get_runtime(state: *mut State) -> i32 = reovim_lua_thread_runtime;
    nlua_schedule_event(argv: *mut *mut c_void) -> () = reovim_lua_schedule_event;
    nlua_schedule(state: *mut State) -> i32 = reovim_lua_schedule;
    dummy_timer_due_cb(timer: *mut c_void, data: *mut c_void) -> () = reovim_lua_timer_due;
    dummy_timer_close_cb(timer: *mut c_void, data: *mut c_void) -> () = reovim_lua_timer_close;
    nlua_wait(state: *mut State) -> i32 = reovim_lua_wait;
    nlua_module_preloader(state: *mut State) -> i32 = reovim_lua_module_preloader;
    nlua_ui_attach(state: *mut State) -> i32 = reovim_lua_ui_attach;
    nlua_ui_detach(state: *mut State) -> i32 = reovim_lua_ui_detach;
    nlua_thread_acquire_vm() -> *mut State = reovim_lua_thread_acquire_vm;
    nlua_common_free_all_mem(state: *mut State) -> () = reovim_lua_common_free_all_mem;
    nlua_print_event(argv: *mut *mut c_void) -> () = reovim_lua_print_event;
    nlua_print(state: *mut State) -> i32 = reovim_lua_print;
    nlua_require(state: *mut State) -> i32 = reovim_lua_require;
    nlua_debug(state: *mut State) -> i32 = reovim_lua_debug;
    nlua_rpcrequest(state: *mut State) -> i32 = reovim_lua_rpcrequest;
    nlua_rpcnotify(state: *mut State) -> i32 = reovim_lua_rpcnotify;
    nlua_nil_tostring(state: *mut State) -> i32 = reovim_lua_nil_tostring;
    nlua_nil_index(state: *mut State) -> i32 = reovim_lua_nil_index;
    nlua_empty_dict_tostring(state: *mut State) -> i32 = reovim_lua_empty_dict_tostring;
    nlua_is_thread(state: *mut State) -> i32 = reovim_lua_is_thread;
    reovim_lua_getenv_callback(state: *mut State) -> i32 = reovim_lua_getenv;
}

// The ported `static` host helpers.

/// Reference tracking is compiled in only with AddressSanitizer (`NLUA_TRACK_REFS`).
unsafe extern "C-unwind" fn reovim_lua_track_ref(
    _state: *mut RefState,
    _ref: i32,
    _allocate: bool,
) {
}
unsafe extern "C-unwind" fn reovim_lua_finish_ref_tracking(_refs: *mut RefState) {}
unsafe extern "C-unwind" fn reovim_lua_runtime_message(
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
            semsg_multiline(s(c"lua_error"), message, length as i32, text);
        }
    }
}
/// `_(text)`: the build has no working libintl (`HAVE_WORKING_LIBINTL` unset), so `_()` is
/// the identity.
unsafe extern "C-unwind" fn reovim_lua_translate(text: *const u8) -> *const u8 {
    text
}
unsafe extern "C-unwind" fn reovim_lua_out_of_memory() {
    unsafe { preserve_exit(s(E_OUTOFMEM)) }
}
unsafe extern "C-unwind" fn reovim_lua_thread_out_of_memory(state: *mut State) {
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
    let event = Event { handler, argv };
    unsafe {
        if deferred {
            loop_schedule_deferred(main_loop_at(0), event);
        } else {
            multiqueue_put_event(*main_loop_at(LOOP_EVENTS).cast::<*mut c_void>(), event);
        }
    }
}
unsafe extern "C-unwind" fn reovim_lua_queue_error(text: *mut u8, kind: i32, deferred: bool) {
    unsafe {
        queue(
            deferred,
            nlua_luv_error_event,
            text.cast(),
            kind as isize as *mut c_void,
        )
    }
}
unsafe extern "C-unwind" fn reovim_lua_queue_schedule(ref_: i32, namespace: u32) {
    unsafe {
        queue(
            false,
            nlua_schedule_event,
            ref_ as isize as *mut c_void,
            namespace as isize as *mut c_void,
        )
    }
}
unsafe extern "C-unwind" fn reovim_lua_queue_print(text: *mut u8, length: i32, thread: bool) {
    unsafe {
        queue(
            thread,
            nlua_print_event,
            text.cast(),
            length as isize as *mut c_void,
        )
    }
}
unsafe extern "C-unwind" fn reovim_lua_stderr_error(text: *const u8) {
    unsafe {
        fprintf(stderr, s(c"%s\n"), text);
    }
}
unsafe extern "C-unwind" fn reovim_lua_timer_init(timer: *mut c_void) {
    unsafe { time_watcher_init(main_loop_at(0), timer, ptr::null_mut()) }
}
unsafe extern "C-unwind" fn reovim_lua_timer_start(timer: *mut c_void, interval: u64) {
    unsafe { time_watcher_start(timer, dummy_timer_due_cb, interval, interval) }
}
unsafe extern "C-unwind" fn reovim_lua_timer_close_service(timer: *mut c_void) {
    unsafe { time_watcher_close(timer, dummy_timer_close_cb) }
}
unsafe extern "C-unwind" fn reovim_lua_poll_events(timeout: i64) -> bool {
    unsafe { loop_poll_events(main_loop_at(0), timeout) }
}
unsafe extern "C-unwind" fn reovim_lua_display_print(message: *mut PrintMessage, clear: *mut bool) {
    unsafe {
        // `NIL` message id: `(Object){ .type = kObjectTypeNil }`.
        let nil: ApiObject = core::mem::zeroed();
        msg_multihl(
            nil,
            ptr::read(message),
            s(c"lua_print"),
            true,
            false,
            ptr::null_mut(),
            clear,
        );
    }
}
unsafe extern "C-unwind" fn reovim_lua_format_print_error(
    buffer: *mut u8,
    capacity: usize,
    index: i32,
    length: usize,
    text: *const u8,
) -> usize {
    unsafe {
        vim_snprintf(
            buffer,
            capacity,
            s(c"E5114: Converting print argument #%i: %.*s"),
            index,
            length as i32,
            text,
        ) as usize
    }
}
unsafe extern "C-unwind" fn reovim_lua_require_message(name: *const u8, start: *const u64) {
    unsafe {
        let buffer = (&raw mut IObuff).cast::<u8>();
        vim_snprintf(buffer, IOSIZE, s(c"require('%s')"), name);
        time_msg(buffer, start);
    }
}
unsafe extern "C-unwind" fn reovim_lua_argument_required() {
    unsafe {
        emsg((&raw const e_argreq).cast());
    }
}
unsafe extern "C-unwind" fn reovim_lua_format_print_expression(
    buffer: *mut u8,
    size: usize,
    expression: *const u8,
) {
    unsafe {
        vim_snprintf(buffer, size, s(c"vim._print(true, %s)"), expression);
    }
}
unsafe extern "C-unwind" fn reovim_lua_format_function_name(
    buffer: *mut u8,
    capacity: usize,
    name: *const u8,
) {
    unsafe {
        vim_snprintf(buffer, capacity, s(c"Vimscript function \"%s\""), name);
    }
}
unsafe extern "C-unwind" fn reovim_lua_cursor_line() -> i32 {
    unsafe { *curwin.cast::<u8>().add(WIN_CURSOR_LNUM).cast::<i32>() }
}
unsafe extern "C-unwind" fn reovim_lua_luv_main(state: *mut State) {
    unsafe {
        luv_set_loop(state, main_loop_at(LOOP_UV));
        luv_set_callback(state, nlua_fast_cfpcall);
    }
}
unsafe extern "C-unwind" fn reovim_lua_luv_thread(state: *mut State) {
    unsafe {
        luv_set_callback(state, nlua_luv_thread_cb_cfpcall);
        luv_set_thread(state, nlua_luv_thread_cfpcall);
        luv_set_cthread(state, nlua_luv_thread_cfcpcall);
    }
}
unsafe extern "C-unwind" fn reovim_lua_main_thread_current() -> bool {
    unsafe {
        let current = uv_thread_self();
        uv_thread_equal(&raw const main_thread, &current) != 0
    }
}
unsafe extern "C-unwind" fn reovim_lua_set_thread_callbacks() {
    unsafe { luv_set_thread_cb(nlua_thread_acquire_vm, nlua_common_free_all_mem) }
}
unsafe extern "C-unwind" fn reovim_lua_record_main_thread() {
    unsafe { main_thread = uv_thread_self() }
}
unsafe extern "C-unwind" fn reovim_lua_stderr_write(text: *const u8) {
    unsafe {
        fputs(text, stderr);
    }
}
unsafe extern "C-unwind" fn reovim_lua_warn_ref_leaks(count: i32) {
    unsafe {
        fprintf(stderr, s(c"%d lua references were leaked!"), count);
    }
}
unsafe extern "C-unwind" fn reovim_lua_plain_error(format: *const u8, text: *const u8) {
    unsafe {
        semsg_multiline(s(c"lua_error"), format, text);
    }
}
unsafe extern "C-unwind" fn reovim_lua_home_path(path: *const u8) -> *mut u8 {
    unsafe { home_replace_save(ptr::null_mut(), path) }
}
unsafe extern "C-unwind" fn reovim_lua_plain_function_ref(arena: *mut Arena, ref_: i32) -> *mut u8 {
    unsafe { arena_printf(arena, s(c"<Lua %d>"), ref_).data }
}
unsafe extern "C-unwind" fn reovim_lua_source_function_ref(
    arena: *mut Arena,
    ref_: i32,
    source: *const u8,
    line: i32,
) -> *mut u8 {
    unsafe { arena_printf(arena, s(c"<Lua %d: %s:%d>"), ref_, source, line).data }
}
unsafe extern "C-unwind" fn reovim_lua_undo_failure() {
    unsafe {
        emsg(s(c"cannot save undo information"));
    }
}
unsafe extern "C-unwind" fn reovim_lua_user_input(args: *const Value, result: *mut Value) {
    unsafe { get_user_input(args, result, false, false) }
}
unsafe extern "C-unwind" fn reovim_lua_command_ui() -> bool {
    unsafe { ui_has(UI_CMDLINE) }
}
unsafe extern "C-unwind" fn reovim_lua_debug_input_line(text: *const u8) {
    unsafe {
        let buffer = (&raw mut IObuff).cast::<u8>();
        snprintf(buffer, IOSIZE, s(c"lua_debug> %s"), text);
        ui_ext_cmdline_block_append(0, buffer);
    }
}
unsafe extern "C-unwind" fn reovim_lua_format_modifiers(buffer: *mut u8) {
    unsafe {
        uc_mods(buffer, (&raw const cmdmod).cast(), false);
    }
}

#[repr(transparent)]
pub struct Address(*const ());
// SAFETY: the addresses name immutable code or statics.
unsafe impl Sync for Address {}

/// The ported `static` callbacks and Lua C functions, in the order the test names them.
#[unsafe(no_mangle)]
pub static reovim_lua_native_callbacks: [Address; 63] = [
    Address(reovim_lua_track_ref as *const ()),
    Address(reovim_lua_runtime_message as *const ()),
    Address(reovim_lua_translate as *const ()),
    Address(reovim_lua_out_of_memory as *const ()),
    Address(reovim_lua_thread_out_of_memory as *const ()),
    Address(reovim_lua_queue_error as *const ()),
    Address(reovim_lua_queue_schedule as *const ()),
    Address(nlua_module_preloader as *const ()),
    Address(reovim_lua_stderr_error as *const ()),
    Address(reovim_lua_timer_init as *const ()),
    Address(reovim_lua_timer_start as *const ()),
    Address(reovim_lua_timer_close_service as *const ()),
    Address(reovim_lua_poll_events as *const ()),
    Address(reovim_lua_queue_print as *const ()),
    Address(reovim_lua_display_print as *const ()),
    Address(reovim_lua_format_print_error as *const ()),
    Address(nlua_require as *const ()),
    Address(reovim_lua_require_message as *const ()),
    Address(reovim_lua_argument_required as *const ()),
    Address(reovim_lua_format_print_expression as *const ()),
    Address(reovim_lua_format_function_name as *const ()),
    Address(reovim_lua_cursor_line as *const ()),
    Address(nlua_print as *const ()),
    Address(nlua_debug as *const ()),
    Address(reovim_lua_getenv_callback as *const ()),
    Address(nlua_schedule as *const ()),
    Address(nlua_rpcrequest as *const ()),
    Address(nlua_rpcnotify as *const ()),
    Address(nlua_wait as *const ()),
    Address(nlua_ui_attach as *const ()),
    Address(nlua_ui_detach as *const ()),
    Address(nlua_thr_api_nvim__get_runtime as *const ()),
    Address(nlua_is_thread as *const ()),
    Address(nlua_nil_tostring as *const ()),
    Address(nlua_nil_index as *const ()),
    Address(nlua_empty_dict_tostring as *const ()),
    Address(reovim_lua_luv_main as *const ()),
    Address(reovim_lua_luv_thread as *const ()),
    Address(reovim_lua_main_thread_current as *const ()),
    Address(reovim_lua_set_thread_callbacks as *const ()),
    Address(reovim_lua_record_main_thread as *const ()),
    Address(reovim_lua_stderr_write as *const ()),
    Address(reovim_lua_finish_ref_tracking as *const ()),
    Address(reovim_lua_warn_ref_leaks as *const ()),
    Address(reovim_lua_plain_error as *const ()),
    Address(reovim_lua_home_path as *const ()),
    Address(reovim_lua_plain_function_ref as *const ()),
    Address(reovim_lua_source_function_ref as *const ()),
    Address(reovim_lua_undo_failure as *const ()),
    Address(reovim_lua_user_input as *const ()),
    Address(reovim_lua_command_ui as *const ()),
    Address(reovim_lua_debug_input_line as *const ()),
    Address(reovim_lua_format_modifiers as *const ()),
    // Callbacks the table does not name but the ported helpers install.
    Address(nlua_luv_error_event as *const ()),
    Address(nlua_schedule_event as *const ()),
    Address(nlua_print_event as *const ()),
    Address(dummy_timer_due_cb as *const ()),
    Address(dummy_timer_close_cb as *const ()),
    Address(nlua_fast_cfpcall as *const ()),
    Address(nlua_luv_thread_cb_cfpcall as *const ()),
    Address(nlua_luv_thread_cfpcall as *const ()),
    Address(nlua_luv_thread_cfcpcall as *const ()),
    Address(nlua_thread_acquire_vm as *const ()),
];
/// The file-scope objects the host table points to: `global_lstate`, `in_fast_callback`,
/// `in_script`, `require_ref`, `expand_result_array`, `reovim_lua_key_recursive`,
/// `main_thread`, `builtin_modules`.
#[unsafe(no_mangle)]
pub static reovim_lua_native_state: [Address; 8] = [
    Address((&raw const global_lstate).cast()),
    Address((&raw const in_fast_callback).cast()),
    Address((&raw const in_script).cast()),
    Address((&raw const require_ref).cast()),
    Address((&raw const expand_result_array).cast()),
    Address((&raw const reovim_lua_key_recursive).cast()),
    Address((&raw const main_thread).cast()),
    Address((&raw const BUILTIN_MODULES).cast()),
];
/// Constants the ported helpers use, in the order the test names them.
#[unsafe(no_mangle)]
pub static reovim_lua_native_constants: [usize; 6] = [
    LOOP_UV,
    LOOP_EVENTS,
    WIN_CURSOR_LNUM,
    UI_CMDLINE as usize,
    size_of::<Event>(),
    size_of::<PrintMessage>(),
];

// SAFETY: the table is never written; its pointers name statics and code.
unsafe impl Sync for RuntimeHost {}

#[unsafe(no_mangle)]
pub static reovim_lua_runtime_host: RuntimeHost = RuntimeHost {
    cursor_owner: &raw const reovim_cursor_host,
    converter: &raw const reovim_lua_converter_host,
    global: &raw mut global_lstate,
    refs: &raw mut nlua_global_refs,
    fast: &raw mut in_fast_callback,
    script: &raw mut in_script,
    ref_size: size_of::<RefState>(),
    track_ref: reovim_lua_track_ref,
    message: reovim_lua_runtime_message,
    translate: reovim_lua_translate,
    api_error: reovim_api_indirect_reovim_lua_runtime_error,
    secure: check_secure,
    clear_error: reovim_api_direct_api_clear_error,
    io_buffer: (&raw mut IObuff).cast(),
    io_size: IOSIZE,
    memory_error: LUA_ERRMEM,
    callback_noexit: LUVF_CALLBACK_NOEXIT,
    out_of_memory: reovim_lua_out_of_memory,
    thread_out_of_memory: reovim_lua_thread_out_of_memory,
    queue_error: reovim_lua_queue_error,
    closing: (&raw const main_loop).wrapping_add(LOOP_CLOSING).cast(),
    namespace: &raw const ui_event_ns_id,
    queue_schedule: reovim_lua_queue_schedule,
    textlock: &raw mut textlock,
    expr_lock: &raw mut expr_map_lock,
    remove_ui: ui_remove_cb,
    callable_ok: FCERR_NONE,
    callable_error: FCERR_OTHER,
    modules: (&raw const BUILTIN_MODULES).cast(),
    module_count: BUILTIN_MODULES.0.len(),
    disable_preload: &raw const nlua_disable_preload,
    module_loader: nlua_module_preloader,
    stderr_error: reovim_lua_stderr_error,
    getenv: os_getenv_noalloc,
    interrupted: &raw mut got_int,
    fast_error: s(E_FAST_API_DISABLED),
    timer_size: TIME_WATCHER_SIZE,
    timer_events_offset: TIME_WATCHER_EVENTS,
    timer_init: reovim_lua_timer_init,
    timer_start: reovim_lua_timer_start,
    // The C helpers only forwarded to these functions with the same ABI.
    timer_stop: time_watcher_stop,
    timer_close: reovim_lua_timer_close_service,
    events: (&raw const main_loop).wrapping_add(LOOP_EVENTS).cast(),
    fast_events: (&raw const main_loop).wrapping_add(LOOP_FAST_EVENTS).cast(),
    queue_empty: multiqueue_empty,
    process_events: multiqueue_process_events,
    poll_events: reovim_lua_poll_events,
    hrtime: os_hrtime,
    ui_flush,
    get_char: vgetc,
    array: &raw const reovim_array_host,
    queue_print: reovim_lua_queue_print,
    display_print: reovim_lua_display_print,
    format_print_error: reovim_lua_format_print_error,
    require_ref: &raw mut require_ref,
    time_file: &raw const time_fd,
    require_wrapper: nlua_require,
    time_push,
    // SAFETY (each transmute here): same signature apart from the unwind ABI marker.
    time_pop: unsafe {
        transmute::<unsafe extern "C" fn(u64), unsafe extern "C-unwind" fn(u64)>(time_pop)
    },
    require_message: reovim_lua_require_message,
    // `file_open_stdin`, `file_read`, `file_close` (Rust `filesystem::buffered` exports).
    stdin_open: unsafe {
        transmute::<
            unsafe extern "C" fn(*mut Descriptor) -> i32,
            unsafe extern "C-unwind" fn(*mut c_void) -> i32,
        >(entry_file_open_stdin)
    },
    stdin_read: unsafe {
        transmute::<
            unsafe extern "C" fn(*mut Descriptor, *mut u8, usize) -> isize,
            unsafe extern "C-unwind" fn(*mut c_void, *mut u8, usize) -> isize,
        >(entry_file_read)
    },
    file_close: unsafe {
        transmute::<
            unsafe extern "C" fn(*mut Descriptor, bool) -> i32,
            unsafe extern "C-unwind" fn(*mut c_void, bool) -> i32,
        >(entry_file_close)
    },
    source_buffer: cmd_source_buffer,
    script_get,
    argument_required: reovim_lua_argument_required,
    format_print_expression: reovim_lua_format_print_expression,
    equal_command: CMD_equal,
    expansion_ref: XP_LUAREF,
    expansion_pattern: XP_PATTERN,
    expansion_line: XP_LINE,
    expansion_column: XP_COL,
    expansion_results: &raw mut expand_result_array,
    rpc_call: rpc_send_call,
    rpc_event: rpc_send_event,
    invalid_channel: reovim_api_indirect_reovim_lua_invalid_channel,
    key_recursive: &raw mut reovim_lua_key_recursive,
    modifiers: &raw const mod_mask,
    special_key: special_to_buf,
    unescape_key: vim_unescape_ks,
    values: &raw const reovim_value_host,
    find_function: find_internal_func,
    fast_function_offset: EVAL_FUNC_FAST,
    format_function_name: reovim_lua_format_function_name,
    argument_conversion_error: reovim_api_indirect_reovim_lua_argument_conversion_error,
    force_abort: &raw mut force_abort,
    suppress_errthrow: &raw mut suppress_errthrow,
    did_throw: &raw mut did_throw,
    did_emsg: &raw mut did_emsg,
    script_context: &raw mut current_sctx,
    lua_context: reovim_api_indirect_reovim_lua_context,
    cursor_line: reovim_lua_cursor_line,
    try_enter: reovim_api_indirect_reovim_lua_try_enter,
    try_leave: reovim_api_indirect_reovim_lua_try_leave,
    state_functions: [
        nlua_print,
        nlua_debug,
        reovim_lua_getenv_callback,
        nlua_schedule,
        nlua_in_fast_event,
        nlua_call,
        nlua_rpcrequest,
        nlua_rpcnotify,
        nlua_wait,
        nlua_ui_attach,
        nlua_ui_detach,
        nlua_thr_api_nvim__get_runtime,
        nlua_require,
    ],
    common_functions: [
        nlua_is_thread,
        nlua_nil_tostring,
        nlua_nil_index,
        nlua_empty_dict_tostring,
    ],
    add_api: nlua_add_api_functions,
    init_types: nlua_init_types,
    init_treesitter: nlua_treesitter_init,
    free_treesitter: nlua_treesitter_free,
    stdlib: &raw const reovim_lua_stdlib_host,
    open_luv: luaopen_luv,
    luv_main: reovim_lua_luv_main,
    luv_thread: reovim_lua_luv_thread,
    windows: cfg!(windows),
    main_thread_current: reovim_lua_main_thread_current,
    active: &raw mut active_lstate,
    set_thread_callbacks: reovim_lua_set_thread_callbacks,
    record_main_thread: reovim_lua_record_main_thread,
    // `NLUA_TRACK_REFS` (AddressSanitizer builds only) is unset.
    track_refs: ptr::null_mut(),
    environment_exists: os_env_exists,
    stderr_write: reovim_lua_stderr_write,
    os_exit,
    finish_ref_tracking: reovim_lua_finish_ref_tracking,
    // `EXITFREE` is unset.
    exit_free: false,
    script_is_lua,
    verbose: &raw const p_verbose,
    debug_size: LUA_DEBUG_SIZE,
    debug_what: LUA_DEBUG_WHAT,
    debug_source: LUA_DEBUG_SOURCE,
    debug_line: LUA_DEBUG_LINE,
    fix_filename: fix_fname,
    find_script: find_script_by_name,
    new_script: new_script_item,
    script_lua_flag: SCRIPT_LUA,
    namespace_initialized: reovim_api_direct_ns_initialized,
    widget_names: (&raw const ui_ext_names).cast(),
    refresh_cmdheight: &raw mut ui_refresh_cmdheight,
    add_ui: ui_add_cb,
    warn_ref_leaks: reovim_lua_warn_ref_leaks,
    plain_lua_error: reovim_lua_plain_error,
    exit_process: unsafe {
        transmute::<unsafe extern "C" fn(i32) -> !, unsafe extern "C-unwind" fn(i32) -> !>(exit)
    },
    debug_defined: LUA_DEBUG_DEFINED,
    home_path: reovim_lua_home_path,
    plain_function_ref: reovim_lua_plain_function_ref,
    source_function_ref: reovim_lua_source_function_ref,
    undo_save: u_save,
    undo_failure: reovim_lua_undo_failure,
    current_buffer: &raw mut curbuf,
    buffer_line_count: BUFFER_LINE_COUNT,
    buffer_line: ml_get_buf,
    buffer_line_length: ml_get_buf_len,
    replace_line: ml_replace,
    inserted_bytes: crate::storage::change::retired::inserted_bytes,
    redraw_buffer: redraw_curbuf_later,
    redraw_code: UPD_NOT_VALID,
    user_input: reovim_lua_user_input,
    command_ui: reovim_lua_command_ui,
    debug_input_line: reovim_lua_debug_input_line,
    debug_input_leave: ui_ext_cmdline_block_leave,
    putchar: msg_putchar,
    user_command_offsets: UCMD_OFFSETS,
    argument_flags: ARGUMENT_FLAGS,
    command_modifiers: (&raw mut cmdmod).cast(),
    modifier_offsets: CMDMOD_OFFSETS,
    split_flags: SPLIT_FLAGS,
    modifier_flags: MODIFIER_FLAGS,
    split_args: uc_split_args_iter,
    format_modifiers: reovim_lua_format_modifiers,
    preview_namespace: cmdpreview_get_ns,
    preview_buffer: cmdpreview_get_bufnr,
};
