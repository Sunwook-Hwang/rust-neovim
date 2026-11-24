//! Retired `eval/funcs.c` (REOVIM_RUST_CORE): the builtin function table (embedded by
//! `build.rs` from `funcs.generated.h`), its lookup and call entry points, and the table
//! wrappers whose host is defined outside `eval/funcs.c`. The wrappers and host tables that
//! belong to one builtin module live in that module's `*_funcs_retired.rs` child.
#![allow(non_upper_case_globals)]
use super::*;
use core::ffi::{CStr, c_void};

/// `EvalFuncData`: a union of pointers, passed by value to every builtin.
#[repr(C)]
#[derive(Clone, Copy)]
pub union Data {
    pub float_func: unsafe extern "C" fn(f64) -> f64,
    pub api_handler: *const c_void,
    pub null: *const c_void,
}

/// `VimLFunc`.
pub type Function = unsafe extern "C" fn(*mut Value, *mut Value, Data);

/// `EvalFuncDef` (`eval/funcs.h`); `function` is NULL only in the sentinel entry.
#[repr(C)]
pub struct Def {
    name: *const u8,
    min_argc: u8,
    max_argc: u8,
    base_arg: u8,
    fast: bool,
    function: Option<Function>,
    data: Data,
}

#[repr(transparent)]
pub(super) struct Functions<const N: usize>([Def; N]);
// SAFETY: the table and the strings and functions it names are never written.
unsafe impl<const N: usize> Sync for Functions<N> {}

const MAX_FUNC_ARGS: u8 = 20;
const NULL_DATA: Data = Data { null: ptr::null() };
const SENTINEL: Def = Def {
    name: ptr::null(),
    min_argc: 0,
    max_argc: 0,
    base_arg: 0,
    fast: false,
    function: None,
    data: NULL_DATA,
};

// Without `REOVIM_EVAL_FUNCS` (plain `cargo`), the generated table is only the sentinel.
#[allow(dead_code, unused_mut, clippy::let_and_return)]
mod table {
    use super::*;
    /// `MsgpackRpcRequestHandler` (`api/private/dispatch.h`); only its size is used, to address
    /// `method_handlers[i]`.
    #[repr(C)]
    struct RequestHandler {
        name: *const u8,
        function: *const c_void,
        fast: bool,
        ret_alloc: bool,
    }

    const fn def(name: &CStr, min: u8, max: u8, base: u8, fast: bool, f: Function, d: Data) -> Def {
        Def {
            name: name.as_ptr().cast(),
            min_argc: min,
            max_argc: max,
            base_arg: base,
            fast,
            function: Some(f),
            data: d,
        }
    }
    /// `{ .api_handler = &method_handlers[index] }`.
    const fn api(index: usize) -> Data {
        Data {
            api_handler: (&raw const method_handlers)
                .cast::<RequestHandler>()
                .wrapping_add(index)
                .cast(),
        }
    }
    include!(concat!(env!("OUT_DIR"), "/eval_funcs.rs"));
    pub(super) fn positions() -> &'static [u8] {
        &POSITIONS
    }
    pub(super) fn ranges() -> *const u16 {
        RANGES.as_ptr().cast()
    }
}

/// `functions`, the builtin table `reovim_remaining_builtin_host` names.
pub(crate) const BUILTIN_FUNCTIONS: *const Builtin = (&raw const table::FUNCTIONS).cast();

/// `kRetObject`, `kRetNilBool` (`LuaRetMode`), `kObjectTypeBoolean`.
pub(crate) const K_RET_OBJECT: i32 = 0;
pub(crate) const K_RET_NIL_BOOL: i32 = 1;
pub(crate) const K_OBJECT_TYPE_BOOLEAN: i32 = 1;

/// The constants the ported `eval/funcs.c` callbacks and wrappers use, in the order the
/// verification test names them.
#[unsafe(no_mangle)]
pub static reovim_funcs_native_constants: [i64; 18] = [
    K_RET_OBJECT as i64,
    K_RET_NIL_BOOL as i64,
    K_OBJECT_TYPE_BOOLEAN as i64,
    MAX_FUNC_ARGS as i64,
    size_of::<Def>() as i64,
    search_builtins::search_builtins_funcs_retired::K_OPT_CPOPTIONS as i64,
    search_builtins::search_builtins_funcs_retired::K_OPT_VAL_TYPE_STRING as i64,
    job_environment::job_environment_funcs_retired::VV_SEND_SERVER as i64,
    remaining_builtins::remaining_builtins_funcs_retired::EXPAND_SIZE as i64,
    capture::capture_funcs_retired::LIST_FLAGS as i64,
    channel_builtins::channel_builtins_funcs_retired::PROC_STATUS as i64,
    channel_builtins::channel_builtins_funcs_retired::PROC_STOPPED_TIME as i64,
    crate::value::builtin::builtin_funcs_retired::SIGINT as i64,
    input_builtins::input_builtins_funcs_retired::K_UI_MESSAGES as i64,
    registers::registers_funcs_retired::YREG_YANK as i64,
    registers::registers_funcs_retired::DELETION_REGISTER as i64,
    registers::registers_funcs_retired::STAR_REGISTER as i64,
    registers::registers_funcs_retired::PLUS_REGISTER as i64,
];

/// The C globals and functions the retired `eval/funcs.c` hosts and callbacks name.
pub(crate) mod native {
    #![allow(non_upper_case_globals, non_snake_case)]
    use super::*;
    use crate::allocation::{AllocationHost, Arena, Block};
    use crate::compositor::Grid;
    use crate::decoration::{ApiArray, ApiDict, ApiError, ApiObject};
    use crate::input::{
        buffer::{BufferHost, OperatorArguments},
        register::BlockDefinition,
    };
    use crate::value::builtin::BuiltinHost;
    use crate::value::expression::text::TextHost;
    use crate::value::mbyte::MbyteHost;
    use context_builtins::Context;
    use remaining_builtins::TagCursor;
    use search_builtins::Arguments;
    #[allow(clashing_extern_declarations)]
    unsafe extern "C" {
        #[cfg(windows)]
        pub(crate) fn CloseHandle(handle: *mut c_void) -> i32;
        #[cfg(windows)]
        pub(crate) fn DebugBreakProcess(process: *mut c_void) -> i32;
        pub(crate) fn ExpandCleanup(xp: *mut c_void);
        pub(crate) fn ExpandInit(xp: *mut c_void);
        pub(crate) fn ExpandOne(
            xp: *mut c_void,
            str: *mut u8,
            orig: *mut u8,
            options: i32,
            mode: i32,
        ) -> *mut u8;
        pub(crate) static mut IObuff: u8;
        pub(crate) static mut NameBuff: u8;
        #[cfg(windows)]
        pub(crate) fn OpenProcess(access: u32, inherit: i32, pid: u32) -> *mut c_void;
        pub(crate) static Rows: i32;
        pub(crate) static State: i32;
        pub(crate) fn apply_autocmds(
            event: i32,
            fname: *mut u8,
            fname_io: *mut u8,
            force: bool,
            buf: *mut u8,
        ) -> bool;
        pub(crate) fn atoi(s: *const u8) -> i32;
        pub(crate) static autocmd_busy: bool;
        pub(crate) fn block_prep(
            oap: *mut OperatorArguments,
            bdp: *mut BlockDefinition,
            lnum: i32,
            is_del: bool,
        );
        pub(crate) fn buf_close_terminal(buf: *mut u8);
        pub(crate) fn buflist_findnr(nr: i32) -> *mut c_void;
        pub(crate) fn buflist_findpat(
            pattern: *const u8,
            pattern_end: *const u8,
            unlisted: bool,
            diffmode: bool,
            curtab_only: bool,
        ) -> i32;
        pub(crate) static called_emsg: i32;
        pub(crate) static mut capture_ga: *mut GArray;
        pub(crate) fn channel_connect(
            tcp: bool,
            address: *const u8,
            rpc: bool,
            on_output: CallbackReader,
            timeout: i32,
            error: *mut *const u8,
        ) -> u64;
        pub(crate) fn charwise_block_prep(
            start: crate::value::mbyte::Position,
            end: crate::value::mbyte::Position,
            bdp: *mut BlockDefinition,
            lnum: i32,
            inclusive: bool,
        );
        pub(crate) fn check_cursor(wp: *mut u8);
        pub(crate) static cmdline_row: i32;
        pub(crate) static mut cmdline_star: i32;
        pub(crate) fn concat_fnames_realloc(
            fname1: *mut u8,
            fname2: *const u8,
            sep: bool,
        ) -> *mut u8;
        pub(crate) fn ctx_free(ctx: *mut Context);
        pub(crate) fn ctx_from_dict(dict: ApiDict, ctx: *mut Context, err: *mut ApiError) -> i32;
        pub(crate) fn ctx_get(index: usize) -> *mut Context;
        pub(crate) fn ctx_restore(ctx: *mut Context, flags: i32) -> bool;
        pub(crate) fn ctx_save(ctx: *mut Context, flags: i32);
        pub(crate) fn ctx_size() -> usize;
        pub(crate) fn ctx_to_dict(ctx: *mut Context, arena: *mut Arena) -> ApiDict;
        pub(crate) static mut curbuf: *mut c_void;
        pub(crate) fn cursor_pos_info(dict: *mut Dict);
        pub(crate) static curtab: *mut c_void;
        pub(crate) static mut curwin: *mut c_void;
        pub(crate) fn decl(lp: *mut Position) -> i32;
        pub(crate) static mut did_emsg: i32;
        pub(crate) fn do_cmdline(
            cmdline: *mut u8,
            fgetline: unsafe extern "C" fn(i32, *mut c_void, i32, bool) -> *mut u8,
            cookie: *mut c_void,
            flags: i32,
        ) -> i32;
        pub(crate) fn do_cmdline_cmd(cmd: *const core::ffi::c_char) -> i32;
        pub(crate) fn do_dialog(
            kind: i32,
            title: *const u8,
            message: *const u8,
            buttons: *const u8,
            default_button: i32,
            textfield: *const u8,
            ex_cmd: i32,
        ) -> i32;
        pub(crate) static e_api_error: u8;
        pub(crate) static e_buffer_is_not_loaded: u8;
        pub(crate) static e_invalid_column_number_nr: u8;
        pub(crate) static e_invalid_line_number_nr: u8;
        pub(crate) static e_invarg: u8;
        pub(crate) static e_invarg2: u8;
        pub(crate) static e_invargNval: u8;
        pub(crate) static e_invargval: u8;
        pub(crate) static mut empty_string_option: u8;
        pub(crate) static mut emsg_noredir: bool;
        pub(crate) static mut emsg_off: i32;
        pub(crate) static mut emsg_silent: i32;
        pub(crate) fn eval_vars(
            src: *mut u8,
            srcstart: *const u8,
            usedlen: *mut usize,
            lnump: *mut i32,
            errormsg: *mut *const u8,
            escaped: *mut i32,
            empty_is_error: bool,
        ) -> *mut u8;
        pub(crate) fn expand_filename(
            eap: *mut userfunc::ExCommand,
            cmdlinep: *mut *mut u8,
            errormsgp: *mut *const u8,
        ) -> i32;
        pub(crate) fn find_buffer(avar: *mut Value) -> *mut c_void;
        pub(crate) fn find_decl(
            ptr: *mut u8,
            len: usize,
            locally: bool,
            thisblock: bool,
            flags_arg: i32,
        ) -> bool;
        pub(crate) fn find_win_by_nr_or_id(vp: *mut Value) -> *mut u8;
        pub(crate) static firstwin: *mut u8;
        pub(crate) fn format_reg_type(reg_type: i32, reg_width: i32, buf: *mut u8, buf_len: usize);
        pub(crate) fn free_string_option(p: *mut u8);
        pub(crate) fn get_appname(namelike: bool) -> *const u8;
        pub(crate) fn get_client_info(chan: *mut c_void, key: *const u8) -> *const u8;
        pub(crate) fn get_highlight_name_ext(
            xp: *mut c_void,
            idx: i32,
            skip_cleared: bool,
        ) -> *const u8;
        pub(crate) fn get_menu_cmd_modes(
            cmd: *const u8,
            forceit: bool,
            noremap: *mut i32,
            unmenu: *mut bool,
        ) -> i32;
        pub(crate) fn get_mode(buf: *mut u8);
        pub(crate) fn get_reg_contents(regname: i32, flags: i32) -> *mut c_void;
        pub(crate) fn get_reg_type(regname: i32, reg_width: *mut i32) -> i32;
        pub(crate) fn get_sw_value(buf: *mut c_void) -> i32;
        pub(crate) fn get_sw_value_col(buf: *mut c_void, col: i32, left: bool) -> i32;
        pub(crate) fn get_syntax_info(seqnrp: *mut i32) -> i32;
        pub(crate) fn get_tagfname(tnp: *mut TagCursor, first: i32, buf: *mut u8) -> i32;
        pub(crate) fn get_tags(list: *mut List, pat: *mut u8, buf_fname: *mut u8) -> i32;
        pub(crate) fn get_tagstack(wp: *mut u8, retdict: *mut Dict);
        pub(crate) fn get_unname_register() -> i32;
        pub(crate) fn get_vim_var_str(idx: i32) -> *mut u8;
        pub(crate) fn get_was_safe_state() -> bool;
        pub(crate) fn get_xdg_home(idx: i32) -> *mut u8;
        pub(crate) fn get_yank_register(regname: i32, mode: i32) -> *mut c_void;
        pub(crate) fn getvvcol(
            wp: *mut u8,
            pos: *mut crate::value::mbyte::Position,
            start: *mut i32,
            cursor: *mut i32,
            end: *mut i32,
        );
        pub(crate) static mut got_int: bool;
        pub(crate) fn grid_getchar(grid: *mut Grid, row: i32, col: i32, attrp: *mut i32) -> u32;
        pub(crate) fn has_nvim_version(version_str: *const u8) -> bool;
        pub(crate) fn has_vim_patch(n: i32, minor: i32) -> bool;
        pub(crate) fn highlight_color(hl_id: i32, what: *const u8, modec: i32) -> *const u8;
        pub(crate) fn highlight_exists(name: *const u8) -> i32;
        pub(crate) fn highlight_has_attr(hl_id: i32, flag: i32, modec: i32) -> *const u8;
        pub(crate) fn home_replace(
            buf: *const u8,
            src: *const u8,
            dst: *mut u8,
            dstlen: usize,
            one: bool,
        ) -> usize;
        pub(crate) fn incl(lp: *mut Position) -> i32;
        pub(crate) fn ins_compl_active() -> bool;
        pub(crate) static kCtxAll: i32;
        pub(crate) fn last_csearch() -> *const u8;
        pub(crate) fn last_csearch_forward() -> i32;
        pub(crate) fn last_csearch_until() -> i32;
        pub(crate) static lastbuf: *mut c_void;
        pub(crate) static mut lines_left: i32;
        pub(crate) fn loop_on_put(queue: *mut c_void, data: *mut c_void);
        pub(crate) fn loop_poll_events(lp: *mut c_void, ms: i64) -> bool;
        pub(crate) static mut main_loop: u8;
        pub(crate) fn mb_adjust_cursor();
        pub(crate) fn menu_get(path_name: *mut u8, modes: i32, list: *mut List) -> bool;
        pub(crate) fn mktime(tm: *mut c_void) -> i64;
        pub(crate) fn ml_find_line_or_offset(
            buf: *mut c_void,
            lnum: i32,
            offp: *mut i32,
            no_ff: bool,
        ) -> i32;
        pub(crate) fn ml_get(lnum: i32) -> *mut u8;
        pub(crate) fn ml_get_buf_len(buf: *mut u8, lnum: i32) -> i32;
        pub(crate) fn ml_get_len(lnum: i32) -> i32;
        pub(crate) fn ml_get_pos(pos: *const crate::value::mbyte::Position) -> *mut u8;
        pub(crate) fn ml_open(buf: *mut u8) -> i32;
        pub(crate) static mouse_row: i32;
        pub(crate) fn msg_clr_eos();
        pub(crate) static mut msg_col: i32;
        pub(crate) fn msg_ext_set_kind(kind: *const u8);
        pub(crate) fn msg_putchar(c: i32);
        pub(crate) fn msg_puts(s: *const u8);
        pub(crate) static mut msg_row: i32;
        pub(crate) static mut msg_scroll: i32;
        pub(crate) fn msg_scroll_flush();
        pub(crate) static msg_scrolled: i32;
        pub(crate) static mut msg_silent: i32;
        pub(crate) fn msg_start();
        pub(crate) fn multiqueue_empty(this: *mut c_void) -> bool;
        pub(crate) fn multiqueue_free(this: *mut c_void);
        pub(crate) fn multiqueue_new(
            on_put: unsafe extern "C" fn(*mut c_void, *mut c_void),
            data: *mut c_void,
        ) -> *mut c_void;
        pub(crate) fn multiqueue_process_events(this: *mut c_void);
        pub(crate) fn multiqueue_replace_parent(this: *mut c_void, new_parent: *mut c_void);
        pub(crate) static mut on_print: Callback;
        pub(crate) fn op_reg_set_previous(name: i8) -> bool;
        pub(crate) fn os_copy_fullenv(env: *mut *mut u8, env_size: usize);
        pub(crate) fn os_free_fullenv(env: *mut *mut u8);
        pub(crate) fn os_get_fullenv_size() -> usize;
        pub(crate) fn os_get_hostname(hostname: *mut u8, size: usize);
        pub(crate) fn os_get_pid() -> i64;
        pub(crate) fn os_getenv(name: *const u8) -> *mut u8;
        pub(crate) fn os_hrtime() -> u64;
        pub(crate) fn os_isdir(name: *const u8) -> bool;
        pub(crate) fn os_libcall(
            libname: *const u8,
            funcname: *const u8,
            argv: *const u8,
            argi: i32,
            str_out: *mut *mut u8,
            int_out: *mut i32,
        ) -> bool;
        pub(crate) fn os_localtime_r(clock: *const i64, result: *mut c_void) -> *mut c_void;
        pub(crate) fn os_setperm(name: *const u8, perm: i32) -> i32;
        pub(crate) fn os_strptime(str: *const u8, format: *const u8, tm: *mut c_void) -> *mut u8;
        pub(crate) static mut p_cpo: *mut u8;
        #[cfg(windows)]
        pub(crate) static mut p_csl: *mut u8;
        pub(crate) static mut p_magic: i32;
        pub(crate) static p_sel: *const u8;
        pub(crate) static p_spk: *const u8;
        pub(crate) static p_tgc: i32;
        pub(crate) static p_verbose: i64;
        pub(crate) static p_wic: i32;
        pub(crate) static mut p_ws: i32;
        pub(crate) fn proc_stop(proc: *mut c_void);
        pub(crate) fn proc_wait(proc: *mut c_void, ms: i32, events: *mut c_void) -> i32;
        pub(crate) fn profile_end(tm: u64) -> u64;
        pub(crate) fn profile_msg(tm: u64) -> *const u8;
        pub(crate) fn profile_start() -> u64;
        pub(crate) fn prompt_for_input(
            prompt: *mut u8,
            hl_id: i32,
            one_key: bool,
            mouse_used: *mut bool,
        ) -> i32;
        pub(crate) fn pty_proc_resize(ptyproc: *mut c_void, width: u16, height: u16);
        pub(crate) fn pum_set_event_info(dict: *mut Dict);
        pub(crate) fn pum_visible() -> bool;
        pub(crate) fn recover_names(
            fname: *mut u8,
            do_list: bool,
            ret_list: *mut List,
            nr: i32,
            fname_out: *mut *mut u8,
        ) -> i32;
        pub(crate) static mut redir_off: bool;
        pub(crate) static reg_executing: i32;
        pub(crate) static reg_recorded: i32;
        pub(crate) static reg_recording: i32;
        pub(crate) static reovim_allocation_host: AllocationHost;
        pub(crate) fn reovim_api_api_clear_error_native(err: *mut ApiError);
        pub(crate) fn reovim_api_api_free_object_native(obj: ApiObject);
        pub(crate) fn reovim_api_api_metadata_native() -> ApiObject;
        pub(crate) fn reovim_api_indirect_reovim_evaluator_input_feed(
            keys: *const u8,
            flags: *const u8,
        );
        pub(crate) fn reovim_api_indirect_reovim_job_set_variable(
            dict: *mut Dict,
            name: *const u8,
            value: i64,
            error: *mut ApiError,
        );
        pub(crate) fn reovim_api_object_to_vim_native(
            obj: ApiObject,
            tv: *mut Value,
            err: *mut ApiError,
        );
        pub(crate) fn reovim_api_object_to_vim_take_luaref_native(
            obj: *mut ApiObject,
            tv: *mut Value,
            take_luaref: bool,
            err: *mut ApiError,
        );
        pub(crate) fn reovim_api_vim_to_object_native(
            tv: *mut Value,
            arena: *mut Arena,
            reuse: bool,
        ) -> ApiObject;
        pub(crate) static reovim_builtin_host: BuiltinHost;
        pub(crate) fn reovim_channel_close_native(
            id: u64,
            part: i32,
            error: *mut *const u8,
        ) -> bool;
        pub(crate) fn reovim_channel_create_event_native(chan: *mut u8, ext_source: *const u8);
        pub(crate) fn reovim_channel_decref_native(chan: *mut u8);
        pub(crate) fn reovim_channel_find_native(id: u64) -> *mut c_void;
        pub(crate) fn reovim_channel_from_stdio_native(
            rpc: bool,
            on_output: CallbackReader,
            error: *mut *const u8,
        ) -> u64;
        pub(crate) fn reovim_channel_incref_native(chan: *mut u8);
        pub(crate) fn reovim_channel_job_start_native(
            argv: *mut *mut u8,
            exepath: *const u8,
            on_stdout: CallbackReader,
            on_stderr: CallbackReader,
            on_exit: Callback,
            pty: bool,
            rpc: bool,
            overlapped: bool,
            detach: bool,
            stdin_mode: i32,
            cwd: *const u8,
            pty_width: u16,
            pty_height: u16,
            env: *mut Dict,
            status_out: *mut i64,
        ) -> *mut u8;
        pub(crate) fn reovim_channel_send_native(
            id: u64,
            data: *mut u8,
            len: usize,
            data_owned: bool,
            error: *mut *const u8,
        ) -> usize;
        pub(crate) fn reovim_channel_terminal_alloc_native(buf: *mut u8, chan: *mut u8);
        pub(crate) static reovim_cursor_host: crate::cursor::CursorHost;
        pub(crate) static reovim_evaluator_host: EvaluatorHost;
        pub(crate) static reovim_gc_host: gc::GcHost;
        pub(crate) static reovim_input_buffer_host: BufferHost;
        pub(crate) static reovim_lvalue_host: lvalue::LValueHost;
        pub(crate) static reovim_mbyte_host: MbyteHost;
        pub(crate) static reovim_message_core_host: crate::message::Host;
        pub(crate) static reovim_option_host: crate::options::OptionHost;
        pub(crate) static reovim_position_host: position::PositionHost;
        pub(crate) static reovim_prompt_host: prompt::PromptHost;
        pub(crate) static reovim_provider_host: provider::ProviderHost;
        pub(crate) static reovim_search_host: crate::search::patterns::SearchHost;
        pub(crate) static reovim_sha_host: u8;
        pub(crate) fn reovim_spell_language_parse_direct(w: *mut u8) -> *mut u8;
        pub(crate) fn reovim_spell_lookup_check_direct(
            w: *mut u8,
            ptr: *mut u8,
            attrp: *mut i32,
            capcol: *mut i32,
            docount: bool,
        ) -> usize;
        pub(crate) fn reovim_spell_navigation_move_direct(
            w: *mut u8,
            maxcount: i32,
            behaviour: i32,
            allwords: bool,
            attrp: *mut i32,
        ) -> usize;
        pub(crate) fn reovim_spell_soundfold_direct(word: *const u8) -> *mut u8;
        pub(crate) static reovim_system_host: system::SystemHost;
        pub(crate) static reovim_text_host: TextHost;
        pub(crate) static reovim_timer_host: timer::TimerHost;
        pub(crate) static reovim_user_function_host: userfunc::UserFunctionHost;
        pub(crate) static reovim_value_control_host: control::ControlHost;
        pub(crate) static reovim_value_host: ValueHost;
        pub(crate) static reovim_viewport_host: crate::cursor::viewport::Host;
        pub(crate) fn reset_lbr() -> bool;
        pub(crate) fn restore_lbr(lbr_saved: bool);
        pub(crate) fn rpc_send_call(
            id: u64,
            method_name: *const u8,
            args: ApiArray,
            result_mem: *mut *mut Block,
            err: *mut ApiError,
        ) -> ApiObject;
        pub(crate) fn rpc_send_event(id: u64, name: *const u8, args: ApiArray) -> bool;
        pub(crate) fn schar_from_char(c: i32) -> u32;
        pub(crate) fn schar_get(buf_out: *mut u8, sc: u32) -> usize;
        pub(crate) fn searchit(
            win: *mut u8,
            buf: *mut c_void,
            pos: *mut Position,
            end_pos: *mut Position,
            dir: i32,
            pat: *mut u8,
            patlen: usize,
            count: i32,
            options: i32,
            pat_use: i32,
            extra_arg: *mut Arguments,
        ) -> i32;
        pub(crate) fn server_address_list(size: *mut usize) -> *mut *mut u8;
        pub(crate) fn set_option_value_give_err(
            opt_idx: i32,
            value: crate::options::OptionValue,
            opt_flags: i32,
        );
        pub(crate) fn set_tagstack(wp: *mut u8, d: *const Dict, action: i32) -> i32;
        pub(crate) fn setfname(
            buf: *mut u8,
            ffname_arg: *mut u8,
            sfname_arg: *mut u8,
            message: bool,
        ) -> i32;
        pub(crate) fn setmark_pos(c: i32, pos: *mut Position, fnum: i32, view: *mut c_void) -> i32;
        pub(crate) fn setpcmark();
        pub(crate) fn shell_free_argv(argv: *mut *mut u8);
        pub(crate) static mut skip_update_topline: bool;
        pub(crate) fn spell_suggest_list(
            gap: *mut GArray,
            word: *mut u8,
            maxcount: i32,
            need_cap: bool,
            interactive: bool,
        );
        pub(crate) static starting: i32;
        pub(crate) static stdin_isatty: bool;
        pub(crate) static stdout_isatty: bool;
        pub(crate) fn stdpaths_get_xdg_var(idx: i32) -> *mut u8;
        pub(crate) fn str2special_save(
            str: *const u8,
            replace_spaces: bool,
            replace_lt: bool,
        ) -> *mut u8;
        pub(crate) fn strcase_save(orig: *const u8, upper: bool) -> *mut u8;
        #[cfg(not(windows))]
        pub(crate) fn strcasecmp(a: *const u8, b: *const u8) -> i32;
        pub(crate) fn strftime(
            buf: *mut u8,
            size: usize,
            format: *const u8,
            tm: *const c_void,
        ) -> usize;
        #[cfg(not(windows))]
        pub(crate) fn strncasecmp(a: *const u8, b: *const u8, n: usize) -> i32;
        pub(crate) fn strtoul(s: *const u8, end: *mut *mut u8, base: i32) -> core::ffi::c_ulong;
        pub(crate) fn swapfile_dict(fname: *const u8, d: *mut Dict);
        pub(crate) fn syn_get_final_id(hl_id: i32) -> i32;
        pub(crate) fn syn_get_id(
            wp: *mut u8,
            lnum: i32,
            col: i32,
            trans: i32,
            spellp: *mut bool,
            keep_state: i32,
        ) -> i32;
        pub(crate) fn syn_get_stack_item(i: i32) -> i32;
        pub(crate) fn syn_get_sub_char() -> i32;
        pub(crate) fn syn_name2id(name: *const u8) -> i32;
        pub(crate) fn syntax_present(win: *mut c_void) -> bool;
        pub(crate) fn tagname_free(tnp: *mut TagCursor);
        pub(crate) fn terminal_buf(term: *const u8) -> i32;
        pub(crate) fn terminal_open(termpp: *mut *mut u8, buf: *mut u8);
        pub(crate) fn terminal_running(term: *const u8) -> bool;
        pub(crate) fn text_locked() -> bool;
        pub(crate) fn text_locked_msg();
        pub(crate) fn time(tloc: *mut i64) -> i64;
        pub(crate) fn time_watcher_close(
            watcher: *mut c_void,
            cb: unsafe extern "C" fn(*mut c_void, *mut c_void),
        );
        pub(crate) fn time_watcher_init(lp: *mut c_void, watcher: *mut c_void, data: *mut c_void);
        pub(crate) fn time_watcher_start(
            watcher: *mut c_void,
            cb: unsafe extern "C" fn(*mut c_void, *mut c_void),
            timeout: u64,
            repeat: u64,
        );
        pub(crate) fn time_watcher_stop(watcher: *mut c_void);
        pub(crate) fn tv_dict_get_string(d: *const Dict, key: *const u8, save: bool) -> *mut u8;
        pub(crate) fn tv_get_string(tv: *const Value) -> *const u8;
        pub(crate) fn tv_get_string_chk(tv: *const Value) -> *const u8;
        pub(crate) static typebuf: u8;
        pub(crate) fn ui_busy_start();
        pub(crate) fn ui_busy_stop();
        pub(crate) fn ui_comp_get_grid_at_coord(row: i32, col: i32) -> *mut Grid;
        pub(crate) fn ui_current_col() -> i32;
        pub(crate) fn ui_current_row() -> i32;
        pub(crate) fn ui_flush();
        pub(crate) fn ui_gui_attached() -> bool;
        pub(crate) fn ui_has(ext: i32) -> bool;
        pub(crate) fn ui_rgb_attached() -> bool;
        pub(crate) fn unadjust_for_sel_inner(pp: *mut crate::value::mbyte::Position) -> bool;
        pub(crate) fn using_script() -> i32;
        pub(crate) fn utfc_ptr2len(p: *const u8) -> i32;
        pub(crate) fn uv_kill(pid: i32, signum: i32) -> i32;
        pub(crate) fn uv_random(
            loop_: *mut c_void,
            req: *mut c_void,
            buf: *mut c_void,
            buflen: usize,
            flags: u32,
            cb: *mut c_void,
        ) -> i32;
        pub(crate) fn uv_strerror(err: i32) -> *const u8;
        pub(crate) fn verb_msg(s: *const u8) -> i32;
        pub(crate) fn vgetc() -> i32;
        pub(crate) static vgetc_busy: i32;
        pub(crate) fn vim_FullName(fname: *const u8, buf: *mut u8, len: usize, force: bool) -> i32;
        pub(crate) fn vim_env_iter(
            delim: i8,
            val: *const u8,
            iter: *const c_void,
            dir: *mut *const u8,
            len: *mut usize,
        ) -> *const c_void;
        pub(crate) static mut vim_ignored: i32;
        pub(crate) fn vim_setenv_ext(name: *const u8, val: *const u8);
        #[cfg(windows)]
        pub(crate) fn vim_stricmp(a: *const u8, b: *const u8) -> i32;
        #[cfg(windows)]
        pub(crate) fn vim_strnicmp(a: *const u8, b: *const u8, n: usize) -> i32;
        pub(crate) fn vim_strsave_escape_ks(p: *mut u8) -> *mut u8;
        pub(crate) fn vim_strsave_shellescape(
            string: *const u8,
            do_special: bool,
            do_newline: bool,
        ) -> *mut u8;
        pub(crate) fn vim_unsetenv_ext(var: *const u8);
        pub(crate) fn virtual_active(window: *mut c_void) -> bool;
        pub(crate) static mut virtual_op: i32;
        pub(crate) static wild_menu_showing: i32;
        pub(crate) fn win_col_off(wp: *mut u8) -> i32;
        pub(crate) fn win_id2wp_tp(id: i32, tpp: *mut *mut c_void) -> *mut u8;
        pub(crate) static windowsVersion: [u8; 20];
        pub(crate) fn write_reg_contents_ex(
            name: i32,
            str: *const u8,
            len: isize,
            must_append: bool,
            yank_type: i32,
            block_len: i32,
        );
        pub(crate) fn write_reg_contents_lst(
            name: i32,
            strings: *mut *mut u8,
            must_append: bool,
            yank_type: i32,
            block_len: i32,
        );
    }
}
use native::*;

/// Defines the `eval/funcs.c` table wrappers `f_X(argvars, rettv, fptr)` that forward to
/// `target(host, argvars, rettv)` (or, after `@last`, `target(argvars, rettv, host)`).
macro_rules! builtin_wrappers {
    ($host:expr; $($c:ident => $target:path),* $(,)?) => {$(
        /// # Safety
        /// The retired `eval/funcs.c` table wrapper; arguments as for every builtin.
        #[unsafe(no_mangle)]
        pub unsafe extern "C" fn $c(
            args: *mut $crate::value::Value,
            ret: *mut $crate::value::Value,
            _: $crate::value::expression::evaluator::funcs_retired::Data,
        ) {
            unsafe { $target($host, args, ret) }
        }
    )*};
    (@last $host:expr; $($c:ident => $target:path),* $(,)?) => {$(
        /// # Safety
        /// The retired `eval/funcs.c` table wrapper; arguments as for every builtin.
        #[unsafe(no_mangle)]
        pub unsafe extern "C" fn $c(
            args: *mut $crate::value::Value,
            ret: *mut $crate::value::Value,
            _: $crate::value::expression::evaluator::funcs_retired::Data,
        ) {
            unsafe { $target(args, ret, $host) }
        }
    )*};
}
pub(crate) use builtin_wrappers;

/// `semsg_multiline(kind, format, ...)`, formatting through the Rust message formatter.
pub(crate) unsafe fn semsg_multiline(
    kind: &CStr,
    format: &CStr,
    args: &[crate::message::FormatArg],
) -> bool {
    unsafe {
        let h = &raw const reovim_message_core_host;
        if crate::message::reovim_emsg_not_now(h) != 0 {
            return true;
        }
        crate::message::format_to_buf(
            (*h).multiline_buffer,
            (*h).multiline_capacity,
            format.as_ptr().cast(),
            args,
        );
        crate::message::reovim_semsg_multiline(kind.as_ptr().cast(), h)
    }
}

/// `get_list_line()`: the `getline` callback `execute()` runs a List through.
pub(crate) unsafe extern "C" fn get_list_line(
    c: i32,
    cookie: *mut c_void,
    indent: i32,
    concat: bool,
) -> *mut u8 {
    unsafe { reovim_get_list_line(&raw const reovim_evaluator_host, c, cookie, indent, concat) }
}

// Exported entry points (funcs.c's non-static functions).

/// # Safety
/// As the C function: `name` is NUL terminated.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn find_internal_func(name: *const u8) -> *const Def {
    let positions = table::positions();
    unsafe {
        remaining_builtins::reovim_remaining_find_internal(
            name,
            BUILTIN_FUNCTIONS,
            positions.as_ptr(),
            positions.len(),
            table::ranges(),
        )
        .cast()
    }
}

/// # Safety
/// As the C function: `fdef` is an entry of the builtin table.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn check_internal_func(fdef: *const Def, argcount: i32) -> i32 {
    unsafe { reovim_check_internal_func(&raw const reovim_evaluator_host, fdef.cast(), argcount) }
}

/// # Safety
/// As the C function.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn call_internal_func(
    fname: *const u8,
    argcount: i32,
    argvars: *mut Value,
    rettv: *mut Value,
) -> i32 {
    unsafe {
        reovim_call_internal_func(
            &raw const reovim_evaluator_host,
            fname,
            argcount,
            argvars,
            rettv,
        )
    }
}

/// # Safety
/// As the C function.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn call_internal_method(
    fname: *const u8,
    argcount: i32,
    argvars: *mut Value,
    rettv: *mut Value,
    basetv: *mut Value,
) -> i32 {
    unsafe {
        reovim_call_internal_method(
            &raw const reovim_evaluator_host,
            fname,
            argcount,
            argvars,
            rettv,
            basetv,
        )
    }
}

/// # Safety
/// As the C function: `xp` is the live completion context.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn get_expr_name(xp: *mut c_void, idx: i32) -> *mut u8 {
    unsafe { reovim_get_expr_name(&raw const reovim_evaluator_host, xp, idx) }
}

/// `float_op_wrapper()`: the table entry of every `float_func` builtin.
///
/// # Safety
/// `fptr.float_func` is the entry's math function.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn float_op_wrapper(args: *mut Value, ret: *mut Value, fptr: Data) {
    unsafe {
        crate::value::expression::reovim_float_op_wrapper(
            &raw const reovim_expression_host,
            args,
            ret,
            fptr.float_func,
        )
    }
}

/// `"setcharsearch()"` function.
///
/// # Safety
/// As every builtin.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn f_setcharsearch(args: *mut Value, _: *mut Value, _: Data) {
    unsafe { crate::search::patterns::reovim_f_setcharsearch(args, &raw const reovim_search_host) }
}

builtin_wrappers!(&raw const reovim_evaluator_host;
    f_call => reovim_f_call,
    f_char2nr => reovim_f_char2nr,
    f_copy => builtins::reovim_f_copy,
    f_dictwatcheradd => reovim_f_dictwatcheradd,
    f_dictwatcherdel => reovim_f_dictwatcherdel,
    f_escape => reovim_f_escape,
    f_eval => reovim_f_eval,
    f_exists => reovim_f_exists,
    f_flatten => builtins::reovim_f_flatten,
    f_flattennew => builtins::reovim_f_flattennew,
    f_funcref => builtins::reovim_f_funcref,
    f_function => builtins::reovim_f_function,
    f_get => reovim_f_get,
    f_id => builtins::reovim_f_id,
    f_json_decode => reovim_f_json_decode,
    f_json_encode => builtins::reovim_f_json_encode,
    f_luaeval => reovim_f_luaeval,
    f_matchbufline => reovim_f_matchbufline,
    f_match => builtins::reovim_f_match,
    f_matchend => builtins::reovim_f_matchend,
    f_matchlist => builtins::reovim_f_matchlist,
    f_matchstr => builtins::reovim_f_matchstr,
    f_matchstrlist => reovim_f_matchstrlist,
    f_matchstrpos => builtins::reovim_f_matchstrpos,
    f_max => builtins::reovim_f_max,
    f_min => builtins::reovim_f_min,
    f_msgpackdump => reovim_f_msgpackdump,
    f_msgpackparse => reovim_f_msgpackparse,
    f_printf => reovim_f_printf,
    f_rand => reovim_f_rand,
    f_split => reovim_f_split,
    f_str2float => reovim_f_str2float,
    f_submatch => reovim_f_submatch,
    f_substitute => reovim_f_substitute,
);

builtin_wrappers!(&raw const reovim_expression_host;
    f_abs => crate::value::expression::reovim_f_abs,
    f_and => crate::value::expression::reovim_f_and,
    f_atan2 => crate::value::expression::reovim_f_atan2,
    f_deepcopy => crate::value::expression::reovim_f_deepcopy,
    f_empty => crate::value::expression::reovim_f_empty,
    f_float2nr => crate::value::expression::reovim_f_float2nr,
    f_fmod => crate::value::expression::reovim_f_fmod,
    f_index => crate::value::expression::reovim_f_index,
    f_indexof => crate::value::expression::reovim_f_indexof,
    f_invert => crate::value::expression::reovim_f_invert,
    f_isinf => crate::value::expression::reovim_f_isinf,
    f_isnan => crate::value::expression::reovim_f_isnan,
    f_len => crate::value::expression::reovim_f_len,
    f_nr2char => crate::value::expression::reovim_f_nr2char,
    f_or => crate::value::expression::reovim_f_or,
    f_pow => crate::value::expression::reovim_f_pow,
    f_srand => crate::value::expression::reovim_f_srand,
    f_range => crate::value::expression::reovim_f_range,
    f_repeat => crate::value::expression::reovim_f_repeat,
    f_reduce => crate::value::expression::reovim_f_reduce,
    f_type => crate::value::expression::reovim_f_type,
    f_xor => crate::value::expression::reovim_f_xor,
);

builtin_wrappers!(&raw const reovim_gc_host; f_garbagecollect => gc::reovim_f_garbagecollect);
builtin_wrappers!(&raw const reovim_lvalue_host; f_islocked => lvalue::reovim_f_islocked);
builtin_wrappers!(&raw const reovim_provider_host;
    f_py3eval => provider::reovim_f_py3eval,
    f_perleval => provider::reovim_f_perleval,
    f_rubyeval => provider::reovim_f_rubyeval,
);
builtin_wrappers!(&raw const reovim_timer_host;
    f_timer_info => timer::reovim_f_timer_info,
    f_timer_pause => timer::reovim_f_timer_pause,
    f_timer_start => timer::reovim_f_timer_start,
    f_timer_stop => timer::reovim_f_timer_stop,
    f_timer_stopall => timer::reovim_f_timer_stopall,
);
builtin_wrappers!(&raw const reovim_prompt_host;
    f_prompt_getprompt => prompt::reovim_f_prompt_getprompt,
    f_prompt_getinput => prompt::reovim_f_prompt_getinput,
);
