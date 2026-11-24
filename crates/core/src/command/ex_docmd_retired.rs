//! Retired `ex_docmd.c` (REOVIM_RUST_CORE): the generated `cmdnames[]`/`cmdidxs1`/`cmdidxs2`
//! tables, `cmdmods[]`, all 23 `reovim_*_host` tables, file-scope state, static callbacks,
//! and all exported C entry points and `ex_*` command handlers.
#![allow(
    non_upper_case_globals,
    non_snake_case,
    clippy::missing_safety_doc,
    clippy::missing_transmute_annotations
)]

use crate::{
    allocation::AllocationHost,
    api::incoming::{
        reovim_api_direct_api_free_object, reovim_api_direct_nvim__chan_set_detach,
        reovim_api_direct_nvim_command, reovim_api_direct_remote_ui_connect,
        reovim_api_direct_remote_ui_disconnect,
    },
    command::{
        arguments::ArgumentHost,
        buffer_commands::BufferCommandHost,
        commandline::CommandlineHost,
        directories::DirectoryHost,
        dispatch::{DispatchHost, NativeModifiers},
        display::DisplayHost,
        editing::EditingHost,
        execution::ExecutionHost,
        features::FeatureHost,
        filename::FilenameHost,
        files::FileHost,
        lifecycle::LifecycleHost,
        lines::LineHost,
        lookup::{Definition, LookupHost, Modifier},
        navigation::NavigationHost,
        normal::NormalCommandHost,
        operations::{OperationHost, Operator},
        parser::ParserHost,
        ranges::{Exarg, RangeHost},
        redirection::RedirectionHost,
        restart::RestartHost,
        services::ServiceHost,
        settings::SettingHost,
        shell_controller::ShellControllerHost,
        substitution::SubstitutionHost,
        ui::UiCommandHost,
    },
    completion::{boundary::BoundaryHost, registry::RegistryHost, user_context::ContextHost},
    decoration::{ApiArray, ApiData, ApiError, ApiObject, ApiString},
    ex_eval::{cleanup::CleanupHost, lifecycle::LifecycleHost as ExceptionLifecycle},
    garray::{ArrayHost, GArray, string_len},
    options::OptionHost,
    regex::Prog,
    value::{
        List, Value, ValueHost,
        expression::{evaluator::parser::ScriptContext, text::TextHost},
        mbyte::Position,
    },
};
use core::{
    ffi::{CStr, c_void},
    ptr,
};

/// `OptVal` holding a `String` (`CSTR_AS_OPTVAL`).
#[repr(C)]
struct OptVal {
    kind: i32,
    data: ApiString,
}

/// `Callback` (`eval/typval_defs.h`), 16 bytes, 8-byte aligned.
#[repr(C)]
#[derive(Clone, Copy)]
struct Callback {
    data: *mut c_void,
    kind: i32,
}

/// `CallbackReader` (`channel_defs.h`), 64 bytes, 8-byte aligned (`fwd_err` at offset 50).
#[repr(C, align(8))]
#[derive(Clone, Copy)]
struct CallbackReader([u8; 64]);

/// Stack buffer matching `sizeof(exarg_T) == 192`, align 8.
#[repr(C, align(8))]
struct ExargBuf([u64; 24]);

/// `EvalFuncData` (`eval_defs.h`), 8 bytes.
#[repr(C)]
#[derive(Clone, Copy)]
pub struct EvalFuncData(usize);

#[repr(transparent)]
pub struct SyncCmdDefs<const N: usize>(pub [Definition; N]);
unsafe impl<const N: usize> Sync for SyncCmdDefs<N> {}

#[repr(transparent)]
struct SyncModifiers<const N: usize>([Modifier; N]);
unsafe impl<const N: usize> Sync for SyncModifiers<N> {}

#[repr(transparent)]
struct SyncPtrs<const N: usize>([*const c_void; N]);
unsafe impl<const N: usize> Sync for SyncPtrs<N> {}

#[repr(transparent)]
struct SyncStrings<const N: usize>([*mut u8; N]);
unsafe impl<const N: usize> Sync for SyncStrings<N> {}

type Getter = unsafe extern "C-unwind" fn(i32, *mut c_void, i32, bool) -> *mut u8;
type CompleteGetter = unsafe extern "C" fn(*mut c_void, i32) -> *mut u8;

#[repr(transparent)]
struct SyncCompleteGetters<const N: usize>([Option<CompleteGetter>; N]);
unsafe impl<const N: usize> Sync for SyncCompleteGetters<N> {}

const CMD_SIZE: i32 = 557;
const EXPAND_NOTHING: i32 = 0;
const MSG_BUF_LEN: usize = 480;
const MAXPATHL: usize = 4096;
const IOSIZE: usize = 1025;
const DIALOG_MSG_SIZE: usize = 1000;
const VIM_QUESTION: i32 = 4;
const OPT_VAL_STRING: i32 = 2;
const OPT_FILETYPE: i32 = 97;
const OPT_EVENTIGNORE: i32 = 88;
const OPT_LOCAL: i32 = 2;
const SID_NONE: i32 = -6;
const HLF_E: i32 = 6;
const K_RET_OBJECT: i32 = 0;
const K_RET_NIL_BOOL: i32 = 1;
const VV_OLDFILES: i32 = 58;
const VV_PROGPATH: i32 = 60;
const VV_ARGV: i32 = 89;

#[inline(always)]
fn s(text: &CStr) -> *const u8 {
    text.as_ptr().cast()
}

#[inline(always)]
unsafe fn borrowed(text: *const u8) -> ApiString {
    ApiString {
        data: text.cast_mut(),
        size: unsafe { string_len(text) },
    }
}

mod cmds {
    use super::SyncCmdDefs;
    include!(concat!(env!("OUT_DIR"), "/ex_cmds_defs.rs"));
}
use cmds::{CMDIDXS1, CMDIDXS2, CMDNAMES, COMMAND_COUNT};

// File-scope statics of the retired `ex_docmd.c`.
static mut quitmore: i32 = 0;
static mut ex_pressedreturn: bool = false;
static mut cmdline_call_depth: i32 = 0;
static mut dollar_command: [u8; 2] = [b'$', 0];
static mut ex_error_buf: [u8; MSG_BUF_LEN] = [0; MSG_BUF_LEN];
static mut exmode_plus: [u8; 2] = [b'+', 0];
static mut ffu_cb: Callback = Callback {
    data: ptr::null_mut(),
    kind: 0,
};
static mut filetype_detect: i32 = -1; // kNone
static mut filetype_plugin: i32 = -1; // kNone
static mut filetype_indent: i32 = -1; // kNone
static mut prev_dir: *mut u8 = ptr::null_mut();
static mut reovim_commandline_recursive: i32 = 0;
#[cfg(windows)]
static mut reovim_filename_nobslash: *mut u8 = c" \t\"|".as_ptr().cast::<u8>().cast_mut();

static cmdmods: SyncModifiers<24> = SyncModifiers([
    Modifier {
        name: c"aboveleft".as_ptr().cast(),
        minimum: 3,
        count: 0,
    },
    Modifier {
        name: c"belowright".as_ptr().cast(),
        minimum: 3,
        count: 0,
    },
    Modifier {
        name: c"botright".as_ptr().cast(),
        minimum: 2,
        count: 0,
    },
    Modifier {
        name: c"browse".as_ptr().cast(),
        minimum: 3,
        count: 0,
    },
    Modifier {
        name: c"confirm".as_ptr().cast(),
        minimum: 4,
        count: 0,
    },
    Modifier {
        name: c"filter".as_ptr().cast(),
        minimum: 4,
        count: 0,
    },
    Modifier {
        name: c"hide".as_ptr().cast(),
        minimum: 3,
        count: 0,
    },
    Modifier {
        name: c"horizontal".as_ptr().cast(),
        minimum: 3,
        count: 0,
    },
    Modifier {
        name: c"keepalt".as_ptr().cast(),
        minimum: 5,
        count: 0,
    },
    Modifier {
        name: c"keepjumps".as_ptr().cast(),
        minimum: 5,
        count: 0,
    },
    Modifier {
        name: c"keepmarks".as_ptr().cast(),
        minimum: 3,
        count: 0,
    },
    Modifier {
        name: c"keeppatterns".as_ptr().cast(),
        minimum: 5,
        count: 0,
    },
    Modifier {
        name: c"leftabove".as_ptr().cast(),
        minimum: 5,
        count: 0,
    },
    Modifier {
        name: c"lockmarks".as_ptr().cast(),
        minimum: 3,
        count: 0,
    },
    Modifier {
        name: c"noautocmd".as_ptr().cast(),
        minimum: 3,
        count: 0,
    },
    Modifier {
        name: c"noswapfile".as_ptr().cast(),
        minimum: 3,
        count: 0,
    },
    Modifier {
        name: c"rightbelow".as_ptr().cast(),
        minimum: 6,
        count: 0,
    },
    Modifier {
        name: c"sandbox".as_ptr().cast(),
        minimum: 3,
        count: 0,
    },
    Modifier {
        name: c"silent".as_ptr().cast(),
        minimum: 3,
        count: 0,
    },
    Modifier {
        name: c"tab".as_ptr().cast(),
        minimum: 3,
        count: 1,
    },
    Modifier {
        name: c"topleft".as_ptr().cast(),
        minimum: 2,
        count: 0,
    },
    Modifier {
        name: c"unsilent".as_ptr().cast(),
        minimum: 3,
        count: 0,
    },
    Modifier {
        name: c"verbose".as_ptr().cast(),
        minimum: 4,
        count: 1,
    },
    Modifier {
        name: c"vertical".as_ptr().cast(),
        minimum: 4,
        count: 0,
    },
]);

#[allow(clashing_extern_declarations)]
unsafe extern "C" {
    // External host tables.
    static reovim_allocation_host: AllocationHost;
    static reovim_array_host: ArrayHost;
    static reovim_text_host: TextHost;
    static reovim_option_host: OptionHost;
    static reovim_command_boundary_host: BoundaryHost;
    static reovim_user_context_host: ContextHost;
    static reovim_registry_host: RegistryHost;
    static reovim_buffer_command_host: BufferCommandHost;
    static reovim_substitution_host: SubstitutionHost;
    static reovim_value_host: ValueHost;
    static reovim_ex_lifecycle_host: ExceptionLifecycle;
    static reovim_ex_cleanup_host: CleanupHost;
    static reovim_shell_controller_host: ShellControllerHost;

    // External globals.
    static utf8len_tab: [u8; 256];
    static mut firstbuf: *mut c_void;
    static mut lastbuf: *mut c_void;
    static mut curbuf: *mut c_void;
    static mut curwin: *mut c_void;
    static mut firstwin: *mut c_void;
    static mut lastwin: *mut c_void;
    static mut curtab: *mut c_void;
    static mut first_tabpage: *mut c_void;
    static mut lastused_tabpage: *mut c_void;
    static mut topframe: *mut c_void;
    static mut exestack: GArray;
    static mut KeyTyped: bool;
    static mut virtual_op: i32;
    static mut VIsual_active: bool;
    static mut got_int: bool;
    static mut ex_no_reprint: bool;
    static mut magic_overruled: i32;
    static mut cmdwin_type: i32;
    static mut cmdwin_result: i32;
    static mut cmdmod: NativeModifiers;
    static Columns: i32;
    static Rows: i32;
    static p_pvh: i64;
    static mut g_do_tagpreview: i32;
    static mut emsg_off: i32;
    static mut no_hlsearch: bool;
    static p_hls: i32;
    static mut State: i32;
    static mut restart_edit: i32;
    static mut stop_insert_mode: bool;
    static cmdpreview: bool;
    static mut RedrawingDisabled: i32;
    static mut p_lz: i32;
    static mut must_redraw: i32;
    static mut redraw_cmdline: bool;
    static need_maketitle: bool;
    static mut msg_didout: bool;
    static mut msg_col: i32;
    static mut need_wait_return: bool;
    static mut exiting: bool;
    static mut secure: i32;
    static mut postponed_split: i32;
    static mut postponed_split_flags: i32;
    static mut postponed_split_tab: i32;
    static mut p_shada: *mut u8;
    static mut recoverymode: bool;
    static p_awa: i32;
    static mut exmode_active: bool;
    static p_cpo: *mut u8;
    static p_mfd: i64;
    static mut NameBuff: u8;
    static mut IObuff: u8;
    static mut globaldir: *mut u8;
    static mut last_chdir_reason: *mut u8;
    static p_cdh: i32;
    static mut p_verbose: i64;
    static mut redir_fd: *mut c_void;
    static mut redir_reg: i32;
    static mut redir_vname: bool;
    static mut redir_off: bool;
    static arg_had_last: bool;
    static expr_map_lock: i32;
    static mut main_loop: u8;
    static escape_chars: *mut u8;
    static p_wic: i32;
    static p_gp: *mut u8;
    static p_mp: *mut u8;
    static mut current_sctx: ScriptContext;
    static mut textlock: i32;
    static p_ffu: *mut u8;
    static autocmd_fname: *mut u8;
    static mut autocmd_fname_full: bool;
    static autocmd_bufnr: i32;
    static autocmd_match: *mut u8;
    static mut msg_scroll: i32;
    static mut finish_op: bool;
    static mut opcount: i32;
    static mut reg_executing: i32;
    static mut pending_end_reg_executing: bool;
    static mut force_restart_edit: bool;
    static typebuf: u8;
    static mut exec_from_reg: bool;
    static mut ex_normal_busy: i32;
    static p_mmd: i64;
    static mut did_syncbind: bool;
    static mut check_cstack: bool;
    static do_profiling: i32;
    static current_ui: u64;
    static p_rtp: *mut u8;
    static mut sandbox: i32;
    static mut msg_silent: i32;
    static mut emsg_silent: i32;
    static did_emsg: i32;
    static p_ei: *mut u8;
    static global_busy: i32;
    static mut emsg_skip: i32;
    static mut searchcmdlen: i32;
    static mut msg_row: i32;
    static mut cmdline_row: i32;
    static mut lines_left: i32;
    static mut pending_exmode_active: bool;
    static mut readonlymode: bool;
    static mut ex_nesting_level: i32;
    static mut did_emsg_syntax: bool;
    static mut did_endif: bool;
    static mut no_wait_return: i32;
    static mut msg_didany: bool;
    static debug_tick: i32;
    static debug_break_level: i32;
    static mut repeat_cmdline: *mut u8;
    static mut last_cmdline: *mut u8;
    static mut new_last_cmdline: *mut u8;

    // Error string arrays from `errors.h`.
    static e_invrange: [u8; 0];
    static e_no_errors: [u8; 0];
    static e_norange: [u8; 0];
    static e_zerocount: [u8; 0];
    static e_invchan: [u8; 0];
    static e_empty_buffer: [u8; 0];
    static e_autocmd_close: [u8; 0];

    // External C functions.
    fn reovim_text_gettext(message: *const u8) -> *const u8;
    fn valid_yank_reg(regname: i32, writing: bool) -> bool;
    fn qf_get_cur_idx(eap: *mut Exarg) -> usize;
    fn qf_get_cur_valid_idx(eap: *mut Exarg) -> i32;
    fn qf_get_valid_size(eap: *mut Exarg) -> usize;
    fn qf_get_size(eap: *mut Exarg) -> usize;
    fn get_highest_fnum() -> i32;
    fn setpcmark();
    fn beginline(flags: i32);
    fn os_breakcheck();
    fn end_visual_mode();
    fn beep_flush();
    fn u_clearline(buf: *mut c_void);
    fn u_compute_hash(buf: *mut c_void, hash: *mut u8);
    fn win_valid(win: *const c_void) -> bool;
    fn validate_cursor(win: *mut c_void);
    fn text_locked() -> bool;
    fn curbuf_locked() -> bool;
    fn window_layout_locked(cmd: i32) -> bool;
    fn win_setwidth_win(width: i32, wp: *mut c_void);
    fn win_setheight_win(height: i32, wp: *mut c_void);
    fn valid_tabpage(tp: *mut c_void) -> bool;
    fn find_tabpage(n: i32) -> *mut c_void;
    fn set_cursor_for_append_to_line();
    fn clearmode();
    fn update_topline(wp: *mut c_void);
    fn redraw_curbuf_later(type_: i32);
    fn status_redraw_curbuf();
    fn check_cursor(wp: *mut c_void);
    fn update_curswant();
    fn check_nomodeline(argp: *mut *mut u8) -> bool;
    fn foldManualAllowed(create: bool) -> i32;
    fn hasFolding(win: *mut c_void, lnum: i32, firstp: *mut i32, lastp: *mut i32) -> bool;
    fn ml_setmarked(lnum: i32);
    fn ml_clearmarked();
    fn skip_regexp(startp: *mut u8, delim: i32, magic: i32) -> *mut u8;
    fn u_save(top: i32, bot: i32) -> i32;
    fn check_fname() -> i32;
    fn ml_get(lnum: i32) -> *mut u8;
    fn u_savedel(lnum: i32, nlines: i32) -> i32;
    fn ml_delete(lnum: i32) -> i32;
    fn deleted_lines_mark(lnum: i32, count: i32);
    fn path_fnamecmp(fname1: *const u8, fname2: *const u8) -> i32;
    fn otherfile(ffname: *mut u8) -> bool;
    fn check_can_set_curbuf_forceit(forceit: i32) -> bool;
    fn bt_prompt(buf: *mut c_void) -> bool;
    fn start_batch_changes();
    fn end_batch_changes();
    fn goto_byte(cnt: i32);
    fn allbuf_locked() -> bool;
    fn os_dirname(buf: *mut u8, len: usize) -> i32;
    fn pathcmp(p: *const u8, q: *const u8, maxlen: i32) -> i32;
    fn vim_chdir(new_dir: *mut u8) -> i32;
    fn fclose(stream: *mut c_void) -> i32;
    fn os_mkdir(path: *const u8, mode: i32) -> i32;
    fn uv_strerror(errnum: i32) -> *const u8;
    fn get_vim_var_str(index: i32) -> *mut u8;
    fn get_vim_var_list(index: i32) -> *mut List;
    fn ui_call_suspend();
    fn cursor_valid(wp: *mut c_void) -> i32;
    fn setcursor_mayforce(wp: *mut c_void, force: bool);
    fn multiqueue_empty(q: *mut c_void) -> bool;
    fn os_hrtime() -> u64;
    fn get_fileformat_name(xp: *mut c_void, idx: i32) -> *mut u8;
    fn get_encoding_name(xp: *mut c_void, idx: i32) -> *mut u8;
    fn utf_head_off(base: *const u8, p: *const u8) -> i32;
    fn mb_copy_char(fp: *mut *const u8, tp: *mut *mut u8);
    fn grep_internal(cmdidx: i32) -> i32;
    fn msg_make(arg: *const u8);
    fn find_ident_under_cursor(text: *mut *mut u8, find_type: i32, col: *mut i32) -> usize;
    fn file_name_at_cursor(options: i32, count: i32, rel_fname: *mut i32) -> *mut u8;
    fn arg_all() -> *mut u8;
    fn buflist_findnr(nr: i32) -> *mut c_void;
    fn path_try_shorten_fname(full_path: *mut u8) -> *mut u8;
    fn estack_sfile(which: i32) -> *mut u8;
    fn modify_fname(
        src: *const u8,
        tilde_file: bool,
        usedlen: *mut usize,
        fnamep: *mut *mut u8,
        bufp: *mut *mut u8,
        fnamelen: *mut usize,
    ) -> i32;
    fn path_has_wildcard(p: *const u8) -> bool;
    fn expand_env_save(src: *mut u8) -> *mut u8;
    fn expand_env_esc(
        srcp: *const u8,
        dst: *mut u8,
        dstlen: i32,
        esc: bool,
        one: bool,
        prefix: *mut u8,
    ) -> usize;
    fn vim_strsave_escaped(string: *const u8, esc_chars: *const u8) -> *mut u8;
    fn backslash_halve(p: *mut u8);
    fn ExpandInit(xp: *mut c_void);
    fn del_trailing_spaces(ptr: *mut u8);
    fn get_option_sctx(opt_idx: i32) -> *mut ScriptContext;
    fn tv_clear(varp: *mut Value);
    fn get_copyID() -> i32;
    fn option_set_callback_func(optval: *mut u8, optcb: *mut Callback) -> i32;
    fn callback_free(callback: *mut Callback);
    fn get_scriptlocal_funcname(funcname: *mut u8) -> *mut u8;
    fn set_ref_in_callback(
        callback: *mut Callback,
        copyID: i32,
        ht_stack: *mut c_void,
        list_stack: *mut c_void,
    ) -> bool;
    fn save_typeahead(tp: *mut c_void);
    fn restore_typeahead(tp: *mut c_void);
    fn ui_cursor_shape();
    fn stuff_empty() -> bool;
    fn typebuf_typed() -> i32;
    fn ins_typebuf(str: *mut u8, noremap: i32, offset: i32, nottyped: bool, silent: bool) -> i32;
    fn check_cursor_moved(wp: *mut c_void);
    fn setmouse();
    fn get_vtopline(wp: *mut c_void) -> i32;
    fn plines_m_win_fill(wp: *mut c_void, first: i32, last: i32) -> i32;
    fn get_scrolloff_value(wp: *mut c_void) -> i64;
    fn scrollup(line_count: *mut c_void, byfold: i32, set_cur: bool) -> bool;
    fn scrolldown(line_count: *mut c_void, byfold: i32, set_cur: i32) -> bool;
    fn cursor_correct(wp: *mut c_void);
    fn checkpcmark();
    fn verbose_enter_scroll();
    fn verbose_leave_scroll();
    fn msg_puts(s: *const u8);
    fn v_exception(oldval: *mut u8) -> *mut u8;
    fn v_throwpoint(oldval: *mut u8) -> *mut u8;
    fn get_func_line(c: i32, cookie: *mut c_void, indent: i32, do_concat: bool) -> *mut u8;
    fn func_line_exec(cookie: *mut c_void);
    fn script_line_exec();
    fn ui_active() -> usize;
    fn reovim_channel_find_native(id: u64) -> *mut c_void;
    fn ui_call_error_exit(status: i64);
    fn add_win_cmd_modifiers(buf: *mut u8, cmod: *mut c_void, multi_mods: *mut bool) -> usize;
    fn msg_start();
    fn msg_outtrans(str: *const u8, hl_id: i32, hist: bool) -> i32;
    fn home_replace(
        buf: *mut c_void,
        src: *const u8,
        dst: *mut u8,
        dstlen: usize,
        one: bool,
    ) -> usize;
    fn vim_regfree(prog: *mut Prog);
    fn redirecting() -> i32;
    fn get_text_locked_msg() -> *const u8;
    fn buflist_findpat(
        pattern: *const u8,
        pattern_end: *const u8,
        unlisted: bool,
        diffmode: bool,
        curtab_only: bool,
    ) -> i32;
    fn cmdpreview_get_ns() -> i32;
    fn cmdpreview_get_bufnr() -> i32;
    fn mark_get_visual(buf: *mut c_void, name: i32) -> *mut c_void;
    fn mark_check(fm: *mut c_void, errormsg: *mut *const u8) -> bool;
    fn save_last_search_pattern();
    fn restore_last_search_pattern();
    fn is_aucmd_win(wp: *mut c_void) -> bool;
    fn get_findfunc() -> *mut u8;
    fn vim_findfile_cleanup(ctx: *mut u8);
    fn ui_has(ext: i32) -> bool;
    fn stuffReadbuff(s: *const u8);
    fn check_arg_idx(win: *mut c_void);
    fn create_environment(
        env: *mut c_void,
        clear_env: bool,
        is_terminal: bool,
        is_rpc: bool,
        pty_name: *const u8,
    ) -> *mut c_void;
    fn tv_dict_add_str(d: *mut c_void, key: *const u8, key_len: usize, val: *const u8) -> i32;
    fn arena_mem_free(mem: *mut c_void);
    fn proc_stop(proc: *mut c_void);
    fn getnextac(c: i32, cookie: *mut c_void, indent: i32, do_concat: bool) -> *mut u8;
    fn current_func_returned() -> i32;
    fn func_level(cookie: *mut c_void) -> i32;
    fn func_name(cookie: *mut c_void) -> *mut u8;
    fn func_breakpoint(cookie: *mut c_void) -> *mut i32;
    fn func_dbg_tick(cookie: *mut c_void) -> *mut i32;
    fn func_has_abort(cookie: *mut c_void) -> i32;
    fn func_has_ended(cookie: *mut c_void) -> i32;
    fn func_line_end(cookie: *mut c_void);
    fn func_line_start(cookie: *mut c_void);
    fn script_line_end();
    fn script_line_start();
    fn dbg_find_breakpoint(file: bool, fname: *mut u8, after: i32) -> i32;
    fn ui_ext_cmdline_block_append(indent: usize, line: *const u8);
    fn ui_ext_cmdline_block_leave();
    fn line_breakcheck();
    fn set_option_direct(opt_idx: i32, value: OptVal, opt_flags: i32, set_sid: i32);
    fn tv_get_string(varp: *const Value) -> *const u8;
    fn shorten_fnames(force: i32);
    fn ml_recover(checkext: bool);
    fn emsg(s: *const u8) -> bool;
    fn iemsg(s: *const u8);
    #[cfg(windows)]
    fn os_swap_to_hidden_console();
}

#[allow(clashing_extern_declarations)]
unsafe extern "C-unwind" {
    fn set_expr_line(new_line: *mut u8);
    fn msg_ext_set_kind(kind: *const u8);
    fn getsourceline(c: i32, cookie: *mut c_void, indent: i32, do_concat: bool) -> *mut u8;
    fn dbg_breakpoint(name: *mut u8, lnum: i32);
    fn getout(exitval: i32) -> !;
    fn op_delete(oap: *mut Operator) -> i32;
    fn op_yank(oap: *mut Operator, message: bool) -> bool;
    fn op_shift(oap: *mut Operator, curs_top: bool, amount: i32);
    fn print_line(lnum: i32, use_number: bool, list: bool, cursor: bool);
    fn do_put(regname: i32, reg: *mut c_void, dir: i32, count: i32, flags: i32);
    fn do_join(
        count: usize,
        insert_space: bool,
        save_undo: bool,
        use_formatoptions: bool,
        set_mark: bool,
    ) -> i32;
    fn do_move(line1: i32, line2: i32, dest: i32) -> i32;
    fn ex_copy(line1: i32, line2: i32, n: i32);
    fn setmark(c: i32) -> i32;
    fn u_undo(count: i32);
    fn u_undo_and_forget(count: i32, clear: bool) -> bool;
    fn undo_time(step: i32, sec: bool, file: bool, absolute: bool);
    fn u_write_undo(name: *const u8, forceit: bool, buf: *mut c_void, hash: *mut u8);
    fn u_read_undo(name: *mut u8, hash: *const u8, orig_name: *const u8);
    fn goto_buffer(eap: *mut Exarg, start: i32, dir: i32, count: i32);
    fn prepare_tagpreview(undo_sync: bool) -> bool;
    fn win_enter(wp: *mut c_void, undo_sync: bool);
    fn do_bufdel(
        command: i32,
        arg: *mut u8,
        addr_count: i32,
        start_bnr: i32,
        end_bnr: i32,
        forceit: i32,
    ) -> *mut u8;
    fn win_goto(wp: *mut c_void);
    fn close_others(message: i32, forceit: i32);
    fn screen_resize(width: i32, height: i32);
    fn tabpage_move(nr: i32);
    fn trigger_tabclosedpre(tp: *mut c_void);
    fn source_runtime_vim_lua(name: *mut u8, flags: i32) -> i32;
    fn do_doautocmd(arg: *mut u8, do_msg: bool, did_something: *mut bool) -> i32;
    fn eval_to_string(arg: *mut u8, convert: bool, use_sandbox: bool) -> *mut u8;
    fn msg(s: *const u8, hl_id: i32) -> bool;
    fn load_colors(name: *mut u8) -> i32;
    fn do_highlight(line: *const u8, forceit: bool, init: bool);
    fn set_option_value_give_err(opt_idx: i32, value: OptVal, opt_flags: i32);
    fn maketitle();
    fn draw_tabline();
    fn do_autocmd(eap: *mut Exarg, arg: *mut u8, forceit: i32);
    fn do_augroup(arg: *mut u8, del_group: bool);
    fn foldCreate(wp: *mut c_void, start: Position, end: Position);
    fn opFoldRange(first: Position, last: Position, opening: i32, recurse: i32, had_visual: bool);
    fn global_exe(cmd: *mut u8);
    fn putdigraph(str: *mut u8);
    fn listdigraphs(use_headers: bool);
    fn do_tag(tag: *mut u8, type_: i32, count: i32, forceit: i32, verbose: bool);
    fn find_pattern_in_path(
        ptr: *mut u8,
        dir: i32,
        len: usize,
        whole: bool,
        skip_comments: bool,
        type_: i32,
        count: i32,
        action: i32,
        start_lnum: i32,
        end_lnum: i32,
        forceit: bool,
        all: bool,
    );
    fn shada_write_file(file: *const u8, nomerge: bool) -> i32;
    fn check_changed(buf: *mut c_void, flags: i32) -> bool;
    fn do_bang(addr_count: i32, eap: *mut Exarg, forceit: bool, do_in: bool, do_out: bool);
    fn setaltfname(ffname: *mut u8, sfname: *mut u8, lnum: i32) -> *mut c_void;
    fn u_redo(count: i32);
    fn win_float_remove(bang: bool, count: i32);
    fn pum_make_popup(path_name: *const u8, use_mouse_pos: i32);
    fn ml_preserve(buf: *mut c_void, message: bool, delay_timestamp: bool);
    fn do_autocmd_dirchanged(new_dir: *mut u8, scope: i32, cause: i32, pre: bool);
    fn var_redir_start(name: *mut u8, append: bool) -> i32;
    fn var_redir_stop();
    fn write_reg_contents(name: i32, str: *const u8, maxlen: isize, must_append: i32);
    fn text_locked_msg();
    fn vim_dialog_yesno(type_: i32, title: *const u8, message: *const u8, dflt: i32) -> i32;
    fn vpeekc() -> i32;
    fn multiqueue_process_events(q: *mut c_void);
    fn loop_poll_events(loop_: *mut c_void, ms: i64) -> bool;
    fn ExpandGeneric(
        pat: *const u8,
        xp: *mut c_void,
        regmatch: *mut c_void,
        matches: *mut *mut *mut u8,
        numMatches: *mut i32,
        func: Option<CompleteGetter>,
        escaped: bool,
    );
    fn ExpandOne(
        xp: *mut c_void,
        str: *mut u8,
        orig: *const u8,
        options: i32,
        mode: i32,
    ) -> *mut u8;
    fn emsg_multiline(s: *const u8, kind: *const u8, hl_id: i32, multiline: bool) -> bool;
    fn skip_expr(arg: *mut *mut u8, evalcookie: *mut c_void) -> i32;
    fn callback_call(
        callback: *mut Callback,
        argcount: i32,
        argvars: *mut Value,
        rettv: *mut Value,
    ) -> bool;
    fn do_execreg(regname: i32, colon: i32, addcr: i32, silent: i32) -> i32;
    fn getexline(c: i32, cookie: *mut c_void, indent: i32, do_concat: bool) -> *mut u8;
    fn normal_cmd(oap: *mut Operator, toplevel: bool);
    fn do_window(nchar: i32, Prenum: i32, xchar: i32);
    fn reovim_channel_close_native(id: u64, part: i32, error: *mut *const u8) -> bool;
    fn do_ucmd(eap: *mut Exarg, preview: bool) -> i32;
    fn vim_regcomp(expr_arg: *mut u8, re_flags: i32) -> *mut Prog;
    fn mark_get(
        win: *mut c_void,
        buf: *mut c_void,
        fmp: *mut c_void,
        flags: i32,
        name: i32,
    ) -> *mut c_void;
    fn mark_move_to(fm: *mut c_void, flags: i32) -> i32;
    fn do_search(
        oap: *mut c_void,
        dirc: i32,
        search_delim: i32,
        pat: *mut u8,
        patlen: usize,
        count: i32,
        options: i32,
        sia: *mut c_void,
    ) -> i32;
    fn searchit(
        win: *mut c_void,
        buf: *mut c_void,
        pos: *mut Position,
        end_pos: *mut Position,
        dir: i32,
        pat: *mut u8,
        patlen: usize,
        count: i32,
        options: i32,
        pat_use: i32,
        extra_arg: *mut c_void,
    ) -> i32;
    fn may_trigger_modechanged();
    fn msg_scroll_flush();
    fn print_line_no_prefix(lnum: i32, use_number: bool, list: bool);
    fn msg_clr_eos();
    fn do_write(eap: *mut Exarg) -> i32;
    fn win_close_othertab(win: *mut c_void, free_buf: i32, tp: *mut c_void, forceit: bool) -> bool;
    fn find_file_in_path(
        ptr: *mut u8,
        len: usize,
        options: i32,
        first: i32,
        rel_fname: *mut u8,
        ff_ctx: *mut *mut u8,
        search_ctx: *mut *mut u8,
    ) -> *mut u8;
    fn normal_enter(cmdwin: bool, noexmode: bool);
    fn do_ecmd(
        fnum: i32,
        ffname: *mut u8,
        sfname: *mut u8,
        eap: *mut Exarg,
        newlnum: i32,
        flags: i32,
        oldwin: *mut c_void,
    ) -> i32;
    fn text_or_buf_locked() -> bool;
    fn enter_cleanup(csp: *mut crate::ex_eval::cleanup::Cleanup);
    fn leave_cleanup(csp: *mut crate::ex_eval::cleanup::Cleanup);
    fn win_new_tabpage(
        after: i32,
        filename: *mut u8,
        tab_local: bool,
        new_tp: *mut *mut c_void,
    ) -> *mut c_void;
    fn win_split(size: i32, flags: i32) -> i32;
    fn do_check_scrollbind(check: bool);
    fn server_stop(endpoint: *const u8, silent: bool) -> bool;
    fn server_start(endpoint: *const u8) -> i32;
    fn channel_job_start(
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
        env: *mut c_void,
        status_out: *mut i64,
    ) -> *mut c_void;
    fn rpc_send_call(
        chan_id: u64,
        method_name: *const u8,
        args: ApiArray,
        mem: *mut *mut c_void,
        err: *mut ApiError,
    ) -> ApiObject;
    fn ui_call_restart(arg: ApiString);
    fn proc_wait(proc: *mut c_void, timeout: i32, mut_events: *mut c_void) -> i32;
    fn dbg_check_breakpoint(eap: *mut Exarg);
    fn ask_yesno(str: *const u8) -> i32;
    fn do_finish(eap: *mut Exarg, reanimate: bool);
    fn do_return(eap: *mut Exarg, reanimate: bool, is_cmd: bool, rettv: *mut c_void) -> bool;
    fn do_debug(cmd: *mut u8);
    fn wait_return(redraw: i32);
    fn nlua_exec(
        code: ApiString,
        name: *const u8,
        args: ApiArray,
        mode: i32,
        arena: *mut c_void,
        err: *mut ApiError,
    ) -> ApiObject;
}

// ---------------------------------------------------------------------------
// Static callbacks used by the 23 host tables
// ---------------------------------------------------------------------------

unsafe extern "C-unwind" fn reovim_ex_lookup_fatal() {
    unsafe {
        iemsg(reovim_text_gettext(s(
            c"E943: Command table needs to be updated, run 'make'",
        )));
        getout(1);
    }
}

unsafe extern "C-unwind" fn reovim_ex_range_error(kind: i32) -> *mut u8 {
    unsafe {
        match kind {
            0 => reovim_text_gettext((&raw const e_invrange).cast()).cast_mut(),
            1 => reovim_text_gettext((&raw const e_no_errors).cast()).cast_mut(),
            2 => reovim_text_gettext((&raw const e_norange).cast()).cast_mut(),
            3 => reovim_text_gettext((&raw const e_zerocount).cast()).cast_mut(),
            _ => {
                iemsg(reovim_text_gettext(s(
                    c"INTERNAL: Cannot use EX_DFLALL with ADDR_NONE, ADDR_UNSIGNED or ADDR_QUICKFIX",
                )));
                ptr::null_mut()
            }
        }
    }
}

unsafe extern "C-unwind" fn reovim_ex_setting_filetype(arg: *const u8) {
    unsafe {
        set_option_value_give_err(
            OPT_FILETYPE,
            OptVal {
                kind: OPT_VAL_STRING,
                data: borrowed(arg),
            },
            OPT_LOCAL,
        );
    }
}

unsafe extern "C-unwind" fn reovim_lifecycle_confirm_more(n: i32) -> i32 {
    unsafe {
        let mut text = [0u8; DIALOG_MSG_SIZE];
        let fmt = if n == 1 {
            s(c"%d more file to edit.  Quit anyway?")
        } else {
            s(c"%d more files to edit.  Quit anyway?")
        };
        crate::message::format_to_buf(
            text.as_mut_ptr(),
            DIALOG_MSG_SIZE,
            fmt,
            &[crate::message::FormatArg::Signed(i64::from(n))],
        );
        vim_dialog_yesno(VIM_QUESTION, ptr::null(), text.as_ptr(), 1)
    }
}

unsafe extern "C" fn reovim_filename_oldfiles() -> *mut List {
    unsafe { get_vim_var_list(VV_OLDFILES) }
}

unsafe extern "C" fn reovim_filename_stack(kind: i32) -> *mut u8 {
    unsafe { estack_sfile(kind) }
}

#[inline(always)]
unsafe fn sourcing_entry() -> *mut u8 {
    unsafe {
        let len = exestack.len as usize;
        exestack.data.cast::<u8>().add((len - 1) * 32)
    }
}

unsafe extern "C" fn reovim_filename_source_name() -> *const u8 {
    unsafe { *(sourcing_entry().add(8).cast::<*const u8>()) }
}

unsafe extern "C" fn reovim_filename_source_line() -> i32 {
    unsafe { *(sourcing_entry().cast::<i32>()) }
}

unsafe extern "C-unwind" fn reovim_filename_expand_one(
    arg: *mut u8,
    context: i32,
    flags: i32,
    mode: i32,
) -> *mut u8 {
    unsafe {
        let mut xp = [0u64; 49]; // sizeof(expand_T) == 392, align 8
        let p = xp.as_mut_ptr().cast::<c_void>();
        ExpandInit(p);
        *(xp.as_mut_ptr().cast::<u8>().add(8).cast::<i32>()) = context;
        ExpandOne(p, arg, ptr::null(), flags, mode)
    }
}

unsafe extern "C" fn reovim_normal_command_stack_check(_expected: i32) {}

unsafe extern "C-unwind" fn reovim_normal_command_multiline(text: *const u8, multiline: bool) {
    unsafe {
        emsg_multiline(text, s(c"emsg"), HLF_E, multiline);
    }
}

unsafe extern "C" fn reovim_ui_command_console() {
    #[cfg(windows)]
    unsafe {
        os_swap_to_hidden_console();
    }
}

unsafe extern "C" fn reovim_ui_command_log(channel: u64) {
    unsafe {
        crate::logging::log_fmt_raw(
            1, // INFO_LOG_LEVEL
            ptr::null(),
            s(c"reovim_ui_command_log"),
            -1,
            true,
            format_args!("detach current_ui={}", channel as i64),
        );
    }
}

unsafe extern "C-unwind" fn reovim_ui_command_lua(
    kind: i32,
    mods: *const u8,
    modslen: usize,
    arg: *const u8,
    err: *mut ApiError,
) {
    unsafe {
        if kind == 0 {
            let mut items = [
                ApiObject {
                    kind: 4,
                    data: ApiData {
                        string: ApiString {
                            data: mods.cast_mut(),
                            size: modslen,
                        },
                    },
                },
                ApiObject {
                    kind: 4,
                    data: ApiData {
                        string: borrowed(arg),
                    },
                },
            ];
            let args = ApiArray {
                size: 2,
                capacity: 2,
                items: items.as_mut_ptr(),
            };
            nlua_exec(
                borrowed(s(c"vim.health._check(...)")),
                ptr::null(),
                args,
                K_RET_NIL_BOOL,
                ptr::null_mut(),
                err,
            );
        } else {
            let mut items = [ApiObject {
                kind: 4,
                data: ApiData {
                    string: borrowed(arg),
                },
            }];
            let args = ApiArray {
                size: 1,
                capacity: 1,
                items: items.as_mut_ptr(),
            };
            nlua_exec(
                borrowed(s(c"require'vim._core.ex_cmd'.ex_lsp(...)")),
                ptr::null(),
                args,
                K_RET_NIL_BOOL,
                ptr::null_mut(),
                err,
            );
        }
    }
}

unsafe extern "C-unwind" fn reovim_ui_command_error(kind: i32, message: *const u8) {
    unsafe {
        match kind {
            0 => {
                emsg(message);
            }
            1 => {
                emsg((&raw const e_invchan).cast());
            }
            2 => {
                emsg(reovim_text_gettext(s(
                    c"E5009: $VIMRUNTIME is empty or unset",
                )));
            }
            3 => {
                crate::message::semsg_fmt(
                    reovim_text_gettext(s(c"E5009: Invalid $VIMRUNTIME: %s")),
                    &[crate::message::FormatArg::Str(message)],
                );
            }
            4 => {
                emsg(reovim_text_gettext(s(c"E5009: Invalid 'runtimepath'")));
            }
            5 => {
                crate::message::semsg_multiline_bytes(
                    s(c"emsg"),
                    if message.is_null() {
                        b""
                    } else {
                        core::ffi::CStr::from_ptr(message.cast()).to_bytes()
                    },
                );
            }
            _ => {
                emsg_multiline(message, s(c"lua_error"), HLF_E, true);
            }
        }
    }
}

unsafe extern "C" fn reovim_dispatch_eventignore(value: *const u8) {
    unsafe {
        set_option_direct(
            OPT_EVENTIGNORE,
            OptVal {
                kind: OPT_VAL_STRING,
                data: borrowed(value),
            },
            0,
            SID_NONE,
        );
    }
}

unsafe extern "C" fn reovim_dispatch_modifiable(buffer: *const c_void) -> bool {
    unsafe { *(buffer.cast::<u8>().add(10584)) != 0 }
}

unsafe extern "C" fn reovim_dispatch_locked_message() -> *const u8 {
    unsafe { reovim_text_gettext(get_text_locked_msg()) }
}

unsafe extern "C" fn reovim_editing_changedtick(buf: *const c_void) -> i64 {
    unsafe { *(buf.cast::<u8>().add(224).cast::<i64>()) }
}

unsafe extern "C" fn reovim_editing_cmdline_ui() -> bool {
    unsafe { ui_has(0) } // kUICmdline == 0
}

unsafe extern "C" fn reovim_editing_error_text(kind: i32) -> *const u8 {
    unsafe {
        match kind {
            0 => reovim_text_gettext(s(
                c"Entering Ex mode.  Type \"visual\" to go to Normal mode.",
            )),
            1 => reovim_text_gettext((&raw const e_empty_buffer).cast()),
            2 => reovim_text_gettext(s(c"E501: At end-of-file")),
            _ => reovim_text_gettext((&raw const e_autocmd_close).cast()),
        }
    }
}

unsafe extern "C-unwind" fn reovim_command_restart_session(args: ApiArray, err: *mut ApiError) {
    unsafe {
        nlua_exec(
            borrowed(s(c"require'vim._core.server'.ex_session_restart(...)")),
            ptr::null(),
            args,
            K_RET_NIL_BOOL,
            ptr::null_mut(),
            err,
        );
    }
}

unsafe extern "C-unwind" fn reovim_command_restart_canonical(err: *mut ApiError) -> ApiObject {
    unsafe {
        let empty = ApiArray {
            size: 0,
            capacity: 0,
            items: ptr::null_mut(),
        };
        nlua_exec(
            borrowed(s(
                c"return require('vim._core.server').restart_canonical_addr",
            )),
            ptr::null(),
            empty,
            K_RET_OBJECT,
            ptr::null_mut(),
            err,
        )
    }
}

unsafe extern "C" fn reovim_command_restart_executable() -> *const u8 {
    unsafe { get_vim_var_str(VV_PROGPATH) }
}

unsafe extern "C" fn reovim_command_restart_argv() -> *const List {
    unsafe { get_vim_var_list(VV_ARGV) }
}

unsafe extern "C" fn reovim_command_restart_environment() -> *mut c_void {
    unsafe { create_environment(ptr::null_mut(), false, false, false, ptr::null()) }
}

unsafe extern "C-unwind" fn reovim_command_restart_job(
    argv: *mut *mut u8,
    path: *const u8,
    env: *mut c_void,
    forward: bool,
    status: *mut i64,
) -> *mut c_void {
    unsafe {
        let on_out = CallbackReader([0u8; 64]);
        let mut on_err = CallbackReader([0u8; 64]);
        on_err.0[50] = u8::from(forward); // offsetof(CallbackReader, fwd_err) == 50
        let on_exit = Callback {
            data: ptr::null_mut(),
            kind: 0,
        };
        channel_job_start(
            argv,
            path,
            on_out,
            on_err,
            on_exit,
            false,
            true,
            true,
            true,
            0, // kChannelStdinPipe
            ptr::null(),
            0,
            0,
            env,
            status,
        )
    }
}

unsafe extern "C-unwind" fn reovim_command_execution_ask() -> i32 {
    unsafe { ask_yesno(reovim_text_gettext(s(c"Backwards range given, OK to swap"))) }
}

unsafe extern "C" fn reovim_commandline_source_name() -> *mut u8 {
    unsafe { *(sourcing_entry().add(8).cast::<*mut u8>()) }
}

unsafe extern "C" fn reovim_commandline_source_line() -> *mut i32 {
    unsafe { sourcing_entry().cast::<i32>() }
}

unsafe extern "C" fn reovim_commandline_has_ui() -> bool {
    unsafe { ui_has(0) } // kUICmdline == 0
}

unsafe extern "C-unwind" fn reovim_commandline_debug(text: *const u8) {
    unsafe {
        do_debug(text.cast_mut());
    }
}

// ---------------------------------------------------------------------------
// Offset / ID / skip-flag tables for the 23 host structs
// ---------------------------------------------------------------------------

static reovim_ex_argument_offsets: [usize; 13] =
    [0, 64, 68, 72, 96, 128, 132, 136, 140, 144, 148, 152, 40];
static reovim_ex_argument_ids: [i32; 11] = [205, 382, 410, 415, 344, 197, 151, 135, 139, 138, 136];
static reovim_ex_lookup_ids: [i32; 3] = [556, 548, 278];
static reovim_ex_range_offsets: [usize; 11] = [120, 128, 16, 0, 8, 112, 136, 784, 776, 0, 8];
static reovim_ex_range_ids: [i32; 5] = [527, 59, 243, 119, 122];
static reovim_ex_operation_offsets: [usize; 8] = [136, 1008, 40, 7792, 7768, 7760, 0, 32];
static reovim_ex_operation_ids: [i32; 18] = [
    546, 109, 553, 304, 549, 210, 272, 410, 134, 6, 5, 1, 2, 5, 4, 1, 2, 1,
];
static reovim_ex_navigation_offsets: [usize; 7] = [996, 10417, 444, 420, 16, 48, 80];
static reovim_ex_navigation_ids: [i32; 19] = [
    25, 42, 79, 311, 181, 459, 461, 458, 466, 460, 464, 465, 463, 454, 0, 2, -13821, 10, 462,
];
static reovim_ex_setting_files: SyncStrings<6> = SyncStrings([
    c"filetype.lua filetype.vim"
        .as_ptr()
        .cast::<u8>()
        .cast_mut(),
    c"ftplugin.vim".as_ptr().cast::<u8>().cast_mut(),
    c"indent.vim".as_ptr().cast::<u8>().cast_mut(),
    c"ftplugof.vim".as_ptr().cast::<u8>().cast_mut(),
    c"indoff.vim".as_ptr().cast::<u8>().cast_mut(),
    c"ftoff.vim".as_ptr().cast::<u8>().cast_mut(),
]);
static reovim_ex_setting_ids: [i32; 2] = [57, 35];
static reovim_ex_display_offsets: [usize; 3] = [136, 148, 1108];
static reovim_ex_display_ids: [i32; 6] = [432, 434, 50, 40, 20, 105];
static reovim_ex_feature_ids: [i32; 3] = [17, 166, 165];
static reovim_ex_file_offsets: [usize; 6] = [40, 160, 176, 0, 168, 184];
static reovim_ex_file_ids: [i32; 8] = [381, 375, 148, 23, 24, 133, 1, 10];
static reovim_directory_offsets: [usize; 4] = [800, 232, 792, 224];
static reovim_directory_ids: [i32; 5] = [448, 449, 225, 226, 0];
static reovim_lifecycle_offsets: [usize; 8] = [776, 0, 784, 176, 8, 136, 144, 140];
static reovim_lifecycle_ids: [i32; 7] = [128, 105, 91, 47, -14845, -15101, 128];
static reovim_filename_offsets: [usize; 11] =
    [0, 112, 16, 10808, 10816, 176, 10352, 10360, 80, 12, 0];
static reovim_filename_ids: [i32; 38] = [
    172, 239, 173, 240, 274, 248, 3, 3, 7, 2, -1, 5, 1, 2, 3, 510, 267, 511, 268, 8192, 8, 2048,
    554, 363, 0, 43, 184, 98, 548, 471, 16, 2065, 256, 2, 2, 99, 2, 1,
];
static reovim_normal_command_offsets: [usize; 8] = [12480, 1096, 40, 8, 4120, 700, 1256, 0];
static reovim_normal_command_ids: [i32; 23] = [
    101, 3, 128, 128, 254, 88, -1, 0, 10, 1, 2, 54, 2048, 4096, 140, 141, 1, 159, 143, 145, 146,
    147, 5,
];
static reovim_ui_command_offsets: [usize; 7] = [0, 24, 40, 10473, 10894, 8, 176];
static reovim_ui_command_ids: [i32; 3] = [4, 1, 23];
static reovim_dispatch_ids: [i32; 26] = [
    1, 2, 8, 4, 16, 318, 1281, 6, 8, 32768, 25, 42, 41, 65536, 488, 1048576, 344, 197, 524288,
    16777216, 75, 133, 154, 557, 64, 0,
];
static reovim_dispatch_offsets: [usize; 1] = [12480];
static reovim_parser_ids: [i32; 40] = [
    128, 64, 64, 16, 128, 512, 256, 4096, 1024, 4, 32, 2048, 16, 8192, 1, 2, 4, 8, 2, 8, 1, 557, 1,
    548, 360, 256, 2, 32, 8, 1, 0, 2147483647, 1024, 32, 12, 1, 0, -1, 1, 6,
];
static reovim_editing_offsets: [usize; 10] = [8, 10417, 136, 40, 160, 10616, 788, 768, 1096, 1136];
static reovim_editing_ids: [i32; 34] = [
    3, 532, 1, 4, 16, 79, 128, 1, 1, 40, 1, 508, 509, 291, 462, 456, 517, 1, 1, 8, 420, 519, 442,
    148, 24, 23, 4, 16, 32, 256, 457, 403, 116, 2,
];
static reovim_command_restart_offsets: [usize; 2] = [0, 32];
static reovim_command_restart_ids: [i32; 7] = [4, 1, 6, 5, 2, 128, 105];
static reovim_command_execution_ids: [i32; 16] = [
    1, 344, 197, 75, 133, 154, 548, 522, 503, 360, 551, 553, 471, 170, 504, 29,
];

const fn build_skip_flags() -> [u8; 557] {
    let mut flags = [0u8; 557];
    let indices: [usize; 78] = [
        3, 26, 31, 38, 53, 54, 97, 99, 115, 126, 127, 131, 132, 135, 136, 138, 139, 140, 141, 143,
        145, 146, 147, 149, 151, 157, 159, 167, 168, 176, 181, 183, 187, 188, 189, 198, 199, 206,
        207, 208, 209, 230, 231, 255, 256, 264, 278, 288, 298, 302, 323, 334, 346, 349, 351, 353,
        355, 371, 374, 378, 382, 407, 410, 415, 444, 453, 468, 473, 484, 488, 498, 499, 506, 507,
        525, 527, 550, 555,
    ];
    let mut i = 0;
    while i < indices.len() {
        flags[indices[i]] = 1;
        i += 1;
    }
    flags
}
static reovim_parser_skip_flags: [u8; 557] = build_skip_flags();

#[allow(clashing_extern_declarations)]
unsafe extern "C-unwind" {
    fn ex_map(eap: *mut c_void);
    fn ex_unmap(eap: *mut c_void);
    fn ex_mapclear(eap: *mut c_void);
    fn ex_abbreviate(eap: *mut c_void);
    fn ex_abclear(eap: *mut c_void);
    fn ex_substitute(eap: *mut Exarg);
    fn ex_substitute_preview(eap: *mut Exarg, ns: i32, bufnr: i32) -> i32;
    fn ex_lua(eap: *mut Exarg);
}

static reovim_ex_lookup_functions: SyncPtrs<7> = SyncPtrs([
    ex_map as *const c_void,
    ex_unmap as *const c_void,
    ex_mapclear as *const c_void,
    ex_abbreviate as *const c_void,
    ex_abclear as *const c_void,
    ex_ni as *const c_void,
    ex_script_ni as *const c_void,
]);

static reovim_filename_getters: SyncCompleteGetters<4> = SyncCompleteGetters([
    Some(get_fileformat_name),
    Some(get_encoding_name),
    Some(get_bad_name),
    Some(get_argopt_name),
]);

// ---------------------------------------------------------------------------
// Sync impls & the 23 exported `reovim_*_host` tables
// ---------------------------------------------------------------------------

unsafe impl Sync for ArgumentHost {}
unsafe impl Sync for LookupHost {}
unsafe impl Sync for RangeHost {}
unsafe impl Sync for LineHost {}
unsafe impl Sync for OperationHost {}
unsafe impl Sync for NavigationHost {}
unsafe impl Sync for SettingHost {}
unsafe impl Sync for DisplayHost {}
unsafe impl Sync for FeatureHost {}
unsafe impl Sync for FileHost {}
unsafe impl Sync for ServiceHost {}
unsafe impl Sync for DirectoryHost {}
unsafe impl Sync for RedirectionHost {}
unsafe impl Sync for LifecycleHost {}
unsafe impl Sync for FilenameHost {}
unsafe impl Sync for NormalCommandHost {}
unsafe impl Sync for UiCommandHost {}
unsafe impl Sync for DispatchHost {}
unsafe impl Sync for ParserHost {}
unsafe impl Sync for EditingHost {}
unsafe impl Sync for RestartHost {}
unsafe impl Sync for ExecutionHost {}
unsafe impl Sync for CommandlineHost {}

#[unsafe(no_mangle)]
pub static reovim_ex_argument_host: ArgumentHost = ArgumentHost {
    offsets: reovim_ex_argument_offsets.as_ptr(),
    ids: reovim_ex_argument_ids.as_ptr(),
    allocation: &raw const reovim_allocation_host,
    valid_register: valid_yank_reg,
    set_expression: set_expr_line,
    dollar: (&raw mut dollar_command).cast(),
    byte_lengths: (&raw const utf8len_tab).cast(),
};

#[unsafe(no_mangle)]
pub static reovim_ex_lookup_host: LookupHost = LookupHost {
    arguments: &raw const reovim_ex_argument_host,
    commands: CMDNAMES.0.as_ptr(),
    count: CMD_SIZE,
    generated_count: COMMAND_COUNT,
    index1: CMDIDXS1.as_ptr(),
    index2: CMDIDXS2.as_ptr().cast(),
    modifiers: cmdmods.0.as_ptr(),
    modifier_count: 24,
    ids: reovim_ex_lookup_ids.as_ptr(),
    functions: reovim_ex_lookup_functions.0.as_ptr(),
    users: &raw const reovim_user_context_host,
    registry: &raw const reovim_registry_host,
    fatal: reovim_ex_lookup_fatal,
    get_string: unsafe { core::mem::transmute(tv_get_string as *const ()) },
    user_index: 156,
    expand_nothing: EXPAND_NOTHING,
};

#[unsafe(no_mangle)]
pub static reovim_ex_range_host: RangeHost = RangeHost {
    lookup: &raw const reovim_ex_lookup_host,
    text: &raw const reovim_text_host,
    offsets: reovim_ex_range_offsets.as_ptr(),
    first_buffer: &raw mut firstbuf,
    last_buffer: &raw mut lastbuf,
    buffer: &raw mut curbuf,
    window: &raw mut curwin,
    first_window: &raw mut firstwin,
    tab: &raw mut curtab,
    first_tab: &raw mut first_tabpage,
    quickfix_index: qf_get_cur_idx,
    quickfix_valid_index: qf_get_cur_valid_idx,
    quickfix_size: qf_get_valid_size,
    highest_buffer: get_highest_fnum,
    error: reovim_ex_range_error,
    ids: reovim_ex_range_ids.as_ptr(),
};

#[unsafe(no_mangle)]
pub static reovim_ex_line_host: LineHost = LineHost {
    array: &raw const reovim_array_host,
    allocation: &raw const reovim_allocation_host,
    command: &raw const reovim_command_boundary_host,
    stack: &raw mut exestack,
    stack_entry_size: 32,
    stack_line_offset: 0,
    key_typed: &raw mut KeyTyped,
    loop_getter: get_loop_line as *const c_void,
};

#[unsafe(no_mangle)]
pub static reovim_ex_operation_host: OperationHost = OperationHost {
    range: &raw const reovim_ex_range_host,
    offsets: reovim_ex_operation_offsets.as_ptr(),
    ids: reovim_ex_operation_ids.as_ptr(),
    virtual_op: &raw mut virtual_op,
    visual_active: &raw mut VIsual_active,
    interrupted: &raw mut got_int,
    no_reprint: &raw mut ex_no_reprint,
    magic: &raw mut magic_overruled,
    mark: setpcmark,
    begin: beginline,
    breakcheck: os_breakcheck,
    end_visual: end_visual_mode,
    delete: op_delete,
    yank: op_yank,
    shift: op_shift,
    print: print_line,
    put: do_put,
    join: do_join,
    beep: beep_flush,
    address: get_address,
    move_lines: do_move,
    copy: ex_copy,
    clear_line: u_clearline,
    substitute: ex_substitute,
    preview: ex_substitute_preview,
    set_mark: setmark,
    undo: u_undo,
    forget: u_undo_and_forget,
    time: undo_time,
    hash: u_compute_hash,
    write: u_write_undo,
    read_undo: u_read_undo,
    lua: ex_lua,
};

#[unsafe(no_mangle)]
pub static reovim_ex_navigation_host: NavigationHost = NavigationHost {
    range: &raw const reovim_ex_range_host,
    offsets: reovim_ex_navigation_offsets.as_ptr(),
    ids: reovim_ex_navigation_ids.as_ptr(),
    last_window: &raw mut lastwin,
    last_tab: &raw mut lastused_tabpage,
    topframe: &raw mut topframe,
    command_window_type: &raw const cmdwin_type,
    command_window_result: &raw mut cmdwin_result,
    split: (&raw const cmdmod).cast::<u8>().wrapping_add(4).cast(),
    columns: &raw const Columns,
    rows: &raw const Rows,
    preview_height: &raw const p_pvh,
    tag_preview: &raw mut g_do_tagpreview,
    goto_buffer,
    command: do_cmdline_cmd,
    prepare: prepare_tagpreview,
    valid_window: win_valid,
    validate: validate_cursor,
    enter: win_enter,
    delete: do_bufdel,
    close: ex_win_close,
    text_locked,
    buffer_locked: curbuf_locked,
    layout_locked: window_layout_locked,
    goto_window: win_goto,
    close_others,
    width: win_setwidth_win,
    height: win_setheight_win,
    resize: screen_resize,
    valid_tab: valid_tabpage,
    move_tab: tabpage_move,
    find_tab: find_tabpage,
    closed_pre: trigger_tabclosedpre,
    beep: beep_flush,
    split_view: ex_splitview,
};

#[unsafe(no_mangle)]
pub static reovim_ex_setting_host: SettingHost = SettingHost {
    range: &raw const reovim_ex_range_host,
    options: &raw const reovim_option_host,
    did_filetype_offset: 7742,
    detect: &raw mut filetype_detect,
    plugin: &raw mut filetype_plugin,
    indent: &raw mut filetype_indent,
    files: reovim_ex_setting_files.0.as_ptr(),
    runtime_flags: 1, // DIP_ALL
    source: source_runtime_vim_lua,
    autocmd: do_doautocmd,
    errors_off: &raw mut emsg_off,
    evaluate: eval_to_string,
    kind: unsafe { core::mem::transmute(msg_ext_set_kind as *const ()) },
    message: msg,
    load_colors,
    highlight: do_highlight,
    set_filetype: reovim_ex_setting_filetype,
    no_search: &raw mut no_hlsearch,
    search_highlight: &raw const p_hls,
    ids: reovim_ex_setting_ids.as_ptr(),
};

#[unsafe(no_mangle)]
pub static reovim_ex_display_host: DisplayHost = DisplayHost {
    range: &raw const reovim_ex_range_host,
    offsets: reovim_ex_display_offsets.as_ptr(),
    ids: reovim_ex_display_ids.as_ptr(),
    state: &raw const State,
    insert_mode: 16,
    command_mode: 8,
    restart: &raw mut restart_edit,
    stop_insert: &raw mut stop_insert_mode,
    visual: &raw const VIsual_active,
    preview: &raw const cmdpreview,
    disabled: &raw mut RedrawingDisabled,
    lazy: &raw mut p_lz,
    must_redraw: &raw mut must_redraw,
    redraw_command: &raw mut redraw_cmdline,
    need_title: &raw const need_maketitle,
    message_output: &raw mut msg_didout,
    message_column: &raw mut msg_col,
    wait_return: &raw mut need_wait_return,
    exiting: &raw mut exiting,
    append: set_cursor_for_append_to_line,
    clear_mode: clearmode,
    validate: validate_cursor,
    topline: update_topline,
    redraw_buffer: redraw_curbuf_later,
    title: maketitle,
    status_buffer: status_redraw_curbuf,
    tabline: draw_tabline,
    check_cursor,
    cursor_want: update_curswant,
};

#[unsafe(no_mangle)]
pub static reovim_ex_feature_host: FeatureHost = FeatureHost {
    settings: &raw const reovim_ex_setting_host,
    navigation: &raw const reovim_ex_navigation_host,
    ids: reovim_ex_feature_ids.as_ptr(),
    secure: &raw mut secure,
    split_tab: (&raw const cmdmod).cast::<u8>().wrapping_add(8).cast(),
    postponed: &raw mut postponed_split,
    postponed_flags: &raw mut postponed_split_flags,
    postponed_tab: &raw mut postponed_split_tab,
    autocmd: do_autocmd,
    group: do_augroup,
    no_modeline: check_nomodeline,
    fold_allowed: foldManualAllowed,
    fold_create: foldCreate,
    fold_range: opFoldRange,
    folding: hasFolding,
    mark_line: ml_setmarked,
    global: global_exe,
    clear_marked: ml_clearmarked,
    put_digraph: putdigraph,
    list_digraphs: listdigraphs,
    tag: do_tag,
    skip_pattern: skip_regexp,
    find: find_pattern_in_path,
};

#[unsafe(no_mangle)]
pub static reovim_ex_file_host: FileHost = FileHost {
    range: &raw const reovim_ex_range_host,
    operations: &raw const reovim_ex_operation_host,
    settings: &raw const reovim_ex_setting_host,
    offsets: reovim_ex_file_offsets.as_ptr(),
    ids: reovim_ex_file_ids.as_ptr(),
    shada: &raw mut p_shada,
    recovery: &raw mut recoverymode,
    autowrite: &raw const p_awa,
    exmode: &raw const exmode_active,
    cpoptions: &raw const p_cpo,
    alternate_read: 97, // CPO_ALTREAD
    pressed_return: &raw mut ex_pressedreturn,
    shada_write: shada_write_file,
    changed: check_changed,
    recover: unsafe { core::mem::transmute(ml_recover as *const ()) },
    bang: do_bang,
    save: u_save,
    check_name: check_fname,
    alternate: setaltfname,
    line: ml_get,
    save_delete: u_savedel,
    delete: ml_delete,
    deleted_mark: deleted_lines_mark,
    compare_name: path_fnamecmp,
    other_file: otherfile,
    can_change: check_can_set_curbuf_forceit,
    prompt: bt_prompt,
    edit: do_exedit,
};

#[unsafe(no_mangle)]
pub static reovim_ex_service_host: ServiceHost = ServiceHost {
    files: &raw const reovim_ex_file_host,
    depth: &raw mut cmdline_call_depth,
    maximum_depth: &raw const p_mfd,
    start: start_batch_changes,
    end: end_batch_changes,
    command: do_cmdline,
    command_flags: 11, // DOCMD_VERBOSE|DOCMD_NOWAIT|DOCMD_KEYTYPED
    goto_byte,
    redo: u_redo,
    float_remove: win_float_remove,
    popup: pum_make_popup,
    preserve: ml_preserve,
    error_buffer: (&raw mut ex_error_buf).cast(),
    error_capacity: MSG_BUF_LEN,
};

#[unsafe(no_mangle)]
pub static reovim_directory_host: DirectoryHost = DirectoryHost {
    range: &raw const reovim_ex_range_host,
    offsets: reovim_directory_offsets.as_ptr(),
    ids: reovim_directory_ids.as_ptr(),
    name: &raw mut NameBuff,
    capacity: MAXPATHL,
    previous: &raw mut prev_dir,
    global: &raw mut globaldir,
    reason: &raw mut last_chdir_reason,
    home: &raw const p_cdh,
    verbose: &raw const p_verbose,
    key_typed: &raw const KeyTyped,
    cpoptions: &raw const p_cpo,
    no_symlinks: 126, // CPO_NOSYMLINKS
    backslash: cfg!(windows),
    locked: allbuf_locked,
    dirname: os_dirname,
    compare: pathcmp,
    autocmd: do_autocmd_dirchanged,
    chdir: vim_chdir,
    shorten: unsafe { core::mem::transmute(shorten_fnames as *const ()) },
};

#[unsafe(no_mangle)]
pub static reovim_redirection_host: RedirectionHost = RedirectionHost {
    range: &raw const reovim_ex_range_host,
    file: &raw mut redir_fd,
    register: &raw mut redir_reg,
    variable: &raw mut redir_vname,
    off: &raw mut redir_off,
    unix: cfg!(unix),
    close: fclose,
    variable_start: var_redir_start,
    variable_stop: var_redir_stop,
    write_register: write_reg_contents,
    mkdir: os_mkdir,
    strerror: uv_strerror,
};

#[unsafe(no_mangle)]
pub static reovim_quit_host: LifecycleHost = LifecycleHost {
    range: &raw const reovim_ex_range_host,
    navigation: &raw const reovim_ex_navigation_host,
    buffers: &raw const reovim_buffer_command_host,
    offsets: reovim_lifecycle_offsets.as_ptr(),
    ids: reovim_lifecycle_ids.as_ptr(),
    had_last: &raw const arg_had_last,
    quit_more: &raw mut quitmore,
    mapping_lock: &raw const expr_map_lock,
    interrupted: &raw const got_int,
    get_string: get_vim_var_str,
    current_locked: curbuf_locked,
    locked_message: text_locked_msg,
    confirm_more: reovim_lifecycle_confirm_more,
    suspend: ui_call_suspend,
    cursor_valid,
    cursor: setcursor_mayforce,
    peek: vpeekc,
    loop_: (&raw mut main_loop).cast(),
    events: (&raw const main_loop).wrapping_add(1072).cast(),
    empty: multiqueue_empty,
    process: multiqueue_process_events,
    poll: loop_poll_events,
    clock: os_hrtime,
};

#[unsafe(no_mangle)]
pub static reovim_filename_host: FilenameHost = FilenameHost {
    range: &raw const reovim_ex_range_host,
    substitution: &raw const reovim_substitution_host,
    values: &raw const reovim_value_host,
    offsets: reovim_filename_offsets.as_ptr(),
    ids: reovim_filename_ids.as_ptr(),
    dollar_command: (&raw mut dollar_command).cast(),
    io: &raw mut IObuff,
    io_size: IOSIZE,
    name: &raw mut NameBuff,
    path_size: MAXPATHL,
    unix: cfg!(unix),
    #[cfg(windows)]
    escape_chars: &raw const reovim_filename_nobslash,
    #[cfg(not(windows))]
    escape_chars: &raw const escape_chars,
    cpoptions: &raw const p_cpo,
    wildcard_ignore_case: &raw const p_wic,
    grep_program: &raw const p_gp,
    make_program: &raw const p_mp,
    context: &raw mut current_sctx,
    textlock: &raw mut textlock,
    find_option: &raw const p_ffu,
    find_callback: (&raw mut ffu_cb).cast(),
    autocmd_name: &raw const autocmd_fname,
    autocmd_full: &raw mut autocmd_fname_full,
    autocmd_buffer: &raw const autocmd_bufnr,
    autocmd_match: &raw const autocmd_match,
    complete: ExpandGeneric,
    complete_getters: reovim_filename_getters.0.as_ptr(),
    head_offset: utf_head_off,
    copy_character: mb_copy_char,
    grep_internal,
    make_message: msg_make,
    error: unsafe { core::mem::transmute(emsg as *const ()) },
    identifier: find_ident_under_cursor,
    cursor_filename: file_name_at_cursor,
    all_arguments: arg_all,
    oldfiles: reovim_filename_oldfiles,
    find_buffer: buflist_findnr,
    shorten: path_try_shorten_fname,
    stack_file: reovim_filename_stack,
    sourcing_name: reovim_filename_source_name,
    sourcing_line: reovim_filename_source_line,
    modify: unsafe { core::mem::transmute(modify_fname as *const ()) },
    wildcard: path_has_wildcard,
    skip_expression: skip_expr,
    expand_environment: expand_env_save,
    expand_environment_escape: expand_env_esc,
    escaped: vim_strsave_escaped,
    halve_backslashes: backslash_halve,
    expand_one: reovim_filename_expand_one,
    trailing_spaces: del_trailing_spaces,
    option_context: get_option_sctx,
    callback_call: unsafe { core::mem::transmute(callback_call as *const ()) },
    clear_value: tv_clear,
    copy_id: get_copyID,
    set_callback: unsafe { core::mem::transmute(option_set_callback_func as *const ()) },
    free_callback: unsafe { core::mem::transmute(callback_free as *const ()) },
    local_function_name: get_scriptlocal_funcname,
    reference: unsafe { core::mem::transmute(set_ref_in_callback as *const ()) },
};

#[unsafe(no_mangle)]
pub static reovim_normal_command_host: NormalCommandHost = NormalCommandHost {
    range: &raw const reovim_ex_range_host,
    operations: &raw const reovim_ex_operation_host,
    lifecycle: &raw const reovim_quit_host,
    exceptions: &raw const reovim_ex_lifecycle_host,
    filename: &raw const reovim_filename_host,
    services: &raw const reovim_ex_service_host,
    lines: &raw const reovim_ex_line_host,
    offsets: reovim_normal_command_offsets.as_ptr(),
    ids: reovim_normal_command_ids.as_ptr(),
    scroll: &raw mut msg_scroll,
    restart: &raw mut restart_edit,
    did_out: &raw mut msg_didout,
    state: &raw mut State,
    finish: &raw mut finish_op,
    count: &raw mut opcount,
    register: &raw mut reg_executing,
    pending_register: &raw mut pending_end_reg_executing,
    force_restart: &raw mut force_restart_edit,
    type_buffer: (&raw const typebuf).cast(),
    from_register: &raw mut exec_from_reg,
    normal_busy: &raw mut ex_normal_busy,
    maximum_depth: &raw const p_mmd,
    postponed_flags: &raw mut postponed_split_flags,
    postponed_tab: &raw mut postponed_split_tab,
    modifier_split: (&raw const cmdmod).cast::<u8>().wrapping_add(4).cast(),
    modifier_tab: (&raw const cmdmod).cast::<u8>().wrapping_add(8).cast(),
    synced: &raw mut did_syncbind,
    check_stack: &raw mut check_cstack,
    profiling: &raw const do_profiling,
    save_typeahead: unsafe { core::mem::transmute(save_typeahead as *const ()) },
    restore_typeahead: unsafe { core::mem::transmute(restore_typeahead as *const ()) },
    shape: ui_cursor_shape,
    execute_register: do_execreg,
    beep: beep_flush,
    stuff_empty,
    ex_getter: Some(getexline),
    typed: typebuf_typed,
    peek: vpeekc,
    update_cursor: update_topline_cursor,
    normal: normal_cmd,
    insert: ins_typebuf,
    cursor_moved: check_cursor_moved,
    mouse: setmouse,
    window_command: do_window,
    virtual_topline: get_vtopline,
    filled_lines: plines_m_win_fill,
    scrolloff: get_scrolloff_value,
    scroll_up: scrollup,
    scroll_down: scrolldown,
    correct_cursor: cursor_correct,
    check_mark: checkpcmark,
    verbose_enter: verbose_enter_scroll,
    verbose_leave: verbose_leave_scroll,
    puts: msg_puts,
    exception_variable: v_exception,
    throwpoint_variable: v_throwpoint,
    function_getter: get_func_line as *const c_void,
    source_getter: getsourceline as *const c_void,
    function_line: func_line_exec,
    script_line: script_line_exec,
    estack_check: reovim_normal_command_stack_check,
    multiline_error: reovim_normal_command_multiline,
};

#[unsafe(no_mangle)]
pub static reovim_ui_command_host: UiCommandHost = UiCommandHost {
    range: &raw const reovim_ex_range_host,
    navigation: &raw const reovim_ex_navigation_host,
    buffers: &raw const reovim_buffer_command_host,
    filename: &raw const reovim_filename_host,
    offsets: reovim_ui_command_offsets.as_ptr(),
    ids: reovim_ui_command_ids.as_ptr(),
    current_ui: &raw const current_ui,
    exiting: &raw mut exiting,
    modifiers: (&raw mut cmdmod).cast(),
    modifier_tab: (&raw const cmdmod).cast::<u8>().wrapping_add(8).cast(),
    modifier_split: (&raw const cmdmod).cast::<u8>().wrapping_add(4).cast(),
    runtimepath: &raw const p_rtp,
    last_tab: &raw const lastused_tabpage,
    interrupted: &raw const got_int,
    scroll: &raw mut msg_scroll,
    message_col: &raw const msg_col,
    windows: cfg!(windows),
    active: ui_active,
    connect: reovim_api_direct_remote_ui_connect,
    find_channel: reovim_channel_find_native,
    detach: unsafe { core::mem::transmute(reovim_api_direct_nvim__chan_set_detach as *const ()) },
    disconnect: reovim_api_direct_remote_ui_disconnect,
    close: reovim_channel_close_native,
    hidden_console: reovim_ui_command_console,
    log_detach: reovim_ui_command_log,
    error_exit: ui_call_error_exit,
    lua: reovim_ui_command_lua,
    add_modifiers: add_win_cmd_modifiers,
    error: reovim_ui_command_error,
    start: msg_start,
    kind: unsafe { core::mem::transmute(msg_ext_set_kind as *const ()) },
    outtrans: msg_outtrans,
    home_replace: unsafe { core::mem::transmute(home_replace as *const ()) },
};

#[unsafe(no_mangle)]
pub static reovim_dispatch_host: DispatchHost = DispatchHost {
    range: &raw const reovim_ex_range_host,
    operations: &raw const reovim_ex_operation_host,
    filename: &raw const reovim_filename_host,
    services: &raw const reovim_ex_service_host,
    modifiers: &raw mut cmdmod,
    ids: reovim_dispatch_ids.as_ptr(),
    offsets: reovim_dispatch_offsets.as_ptr(),
    sandbox: &raw mut sandbox,
    verbose: &raw mut p_verbose,
    silent: &raw mut msg_silent,
    scroll: &raw mut msg_scroll,
    error_silent: &raw mut emsg_silent,
    errors: &raw const did_emsg,
    message_col: &raw mut msg_col,
    eventignore: &raw const p_ei,
    exmode: &raw const exmode_active,
    exmode_plus: (&raw mut exmode_plus).cast(),
    command_window: &raw const cmdwin_type,
    global_busy: &raw const global_busy,
    set_eventignore: reovim_dispatch_eventignore,
    free_regexp: vim_regfree,
    redirecting,
    modifiable: reovim_dispatch_modifiable,
    text_locked: unsafe { core::mem::transmute(text_locked as *const ()) },
    locked_message: reovim_dispatch_locked_message,
    buffer_locked: unsafe { core::mem::transmute(curbuf_locked as *const ()) },
    folding: hasFolding,
    buffer_pattern: buflist_findpat,
    user_command: do_ucmd,
    preview_namespace: cmdpreview_get_ns,
    preview_buffer: cmdpreview_get_bufnr,
};

#[unsafe(no_mangle)]
pub static reovim_command_parser_host: ParserHost = ParserHost {
    dispatch: &raw const reovim_dispatch_host,
    normal: &raw const reovim_normal_command_host,
    ids: reovim_parser_ids.as_ptr(),
    skip_flags: reovim_parser_skip_flags.as_ptr(),
    skip_count: 557,
    pressed_return: &raw mut ex_pressedreturn,
    message_skip: &raw mut emsg_skip,
    ex_getter: getexline as *const c_void,
    compile: vim_regcomp,
    visual_mark: mark_get_visual,
    mark_check,
    mark_line_offset: 0,
    check_cursor,
    save_search: save_last_search_pattern,
    restore_search: restore_last_search_pattern,
    mark_get,
    mark_move: mark_move_to,
    mark_number_offset: 12,
    buffer_handle_offset: 0,
    skip_regexp,
    search_length: &raw mut searchcmdlen,
    search: do_search,
    search_at: searchit,
    message: msg,
    quickfix_size: qf_get_size,
};

#[unsafe(no_mangle)]
pub static reovim_editing_host: EditingHost = EditingHost {
    normal: &raw const reovim_normal_command_host,
    display: &raw const reovim_ex_display_host,
    offsets: reovim_editing_offsets.as_ptr(),
    ids: reovim_editing_ids.as_ptr(),
    exmode: &raw mut exmode_active,
    pressed_return: &raw mut ex_pressedreturn,
    no_reprint: &raw mut ex_no_reprint,
    message_row: &raw mut msg_row,
    command_row: &raw mut cmdline_row,
    lines_left: &raw mut lines_left,
    ex_getter: Some(getexline),
    mode_changed: may_trigger_modechanged,
    tick: reovim_editing_changedtick,
    flush_scroll: msg_scroll_flush,
    print: print_line_no_prefix,
    clear_message: msg_clr_eos,
    error_text: reovim_editing_error_text,
    write: do_write,
    close_tab: win_close_othertab,
    autocmd_window: is_aucmd_win,
    can_set_buffer: unsafe { core::mem::transmute(check_can_set_curbuf_forceit as *const ()) },
    find_option: get_findfunc,
    find_path: find_file_in_path,
    cleanup_search: vim_findfile_cleanup,
    global_busy: &raw const global_busy,
    message: msg,
    pending_exmode: &raw mut pending_exmode_active,
    readonly: &raw mut readonlymode,
    cmdline_ui: reovim_editing_cmdline_ui,
    leave_cmdline: unsafe { core::mem::transmute(ui_ext_cmdline_block_leave as *const ()) },
    stuff: stuffReadbuff,
    enter_normal: normal_enter,
    edit_buffer: do_ecmd,
    text_or_buffer_locked: text_or_buf_locked,
    enter_cleanup,
    leave_cleanup,
    check_argument: check_arg_idx,
    new_tab: win_new_tabpage,
    split: win_split,
    scrollbind: do_check_scrollbind,
};

#[unsafe(no_mangle)]
pub static reovim_command_restart_host: RestartHost = RestartHost {
    ui: &raw const reovim_ui_command_host,
    offsets: reovim_command_restart_offsets.as_ptr(),
    ids: reovim_command_restart_ids.as_ptr(),
    windows: cfg!(windows),
    session: reovim_command_restart_session,
    canonical: reovim_command_restart_canonical,
    free_object: unsafe { core::mem::transmute(reovim_api_direct_api_free_object as *const ()) },
    executable: reovim_command_restart_executable,
    argv: reovim_command_restart_argv,
    string: tv_get_string,
    server_stop,
    server_start,
    environment: reovim_command_restart_environment,
    add_environment: tv_dict_add_str,
    start_job: reovim_command_restart_job,
    rpc: rpc_send_call,
    free_arena: arena_mem_free,
    restart_ui: ui_call_restart,
    command: reovim_api_direct_nvim_command,
    stop: proc_stop,
    wait: proc_wait,
};

#[unsafe(no_mangle)]
pub static reovim_command_execution_host: ExecutionHost = ExecutionHost {
    parser: &raw const reovim_command_parser_host,
    ids: reovim_command_execution_ids.as_ptr(),
    nesting: &raw mut ex_nesting_level,
    syntax_error: &raw mut did_emsg_syntax,
    exiting: &raw const exiting,
    terminal_offset: 12480,
    autocmd_getter: getnextac as *const c_void,
    breakpoint: dbg_check_breakpoint,
    ask: reovim_command_execution_ask,
    function_returned: current_func_returned,
    finish: do_finish,
    return_value: do_return,
};

#[unsafe(no_mangle)]
pub static reovim_commandline_host: CommandlineHost = CommandlineHost {
    execution: &raw const reovim_command_execution_host,
    cleanup: &raw const reovim_ex_cleanup_host,
    source_getter: getsourceline as *const c_void,
    loop_getter: Some(get_loop_line),
    recursive: &raw mut reovim_commandline_recursive,
    interrupted: &raw mut got_int,
    did_endif: &raw mut did_endif,
    redraw_disabled: &raw mut RedrawingDisabled,
    no_wait: &raw mut no_wait_return,
    need_wait: &raw mut need_wait_return,
    did_any: &raw mut msg_didany,
    debug_tick: &raw const debug_tick,
    debug_level: &raw const debug_break_level,
    repeat: &raw mut repeat_cmdline,
    last: &raw mut last_cmdline,
    new_last: &raw mut new_last_cmdline,
    func_level,
    func_name,
    func_breakpoint,
    func_tick: func_dbg_tick,
    source_name: reovim_commandline_source_name,
    source_line: reovim_commandline_source_line,
    func_abort: func_has_abort,
    func_ended: func_has_ended,
    func_end: func_line_end,
    func_start: func_line_start,
    script_end: script_line_end,
    script_start: script_line_start,
    find_breakpoint: unsafe { core::mem::transmute(dbg_find_breakpoint as *const ()) },
    breakpoint: unsafe { core::mem::transmute(dbg_breakpoint as *const ()) },
    has_ui: reovim_commandline_has_ui,
    block_append: ui_ext_cmdline_block_append,
    block_leave: ui_ext_cmdline_block_leave,
    message_start: msg_start,
    breakcheck: line_breakcheck,
    debug: reovim_commandline_debug,
    wait_return,
};

// ---------------------------------------------------------------------------
// Rust `reovim_*` implementation targets
// ---------------------------------------------------------------------------

#[allow(clashing_extern_declarations)]
unsafe extern "C-unwind" {
    fn reovim_do_exmode(h: *const EditingHost);
    fn reovim_do_cmdline_cmd(cmd: *const u8, h: *const ServiceHost) -> i32;
    fn reovim_do_cmdline(
        cmdline: *mut u8,
        fgetline: Option<Getter>,
        cookie: *mut c_void,
        flags: i32,
        h: *const CommandlineHost,
    ) -> i32;
    fn reovim_handle_did_throw(h: *const NormalCommandHost);
    fn reovim_cmd_loop_line(
        c: i32,
        cookie: *mut c_void,
        indent: i32,
        do_concat: bool,
        h: *const LineHost,
    ) -> *mut u8;
    fn reovim_cmd_getline_equal(
        fgetline: Option<Getter>,
        cookie: *mut c_void,
        func: Option<Getter>,
        h: *const LineHost,
    ) -> bool;
    fn reovim_cmd_getline_cookie(
        fgetline: Option<Getter>,
        cookie: *mut c_void,
        h: *const LineHost,
    ) -> *mut c_void;
    fn reovim_cmd_set_address(eap: *mut Exarg, p: *mut u8, h: *const RangeHost);
    fn reovim_cmd_default_range(eap: *mut Exarg, h: *const RangeHost) -> i32;
    fn reovim_cmd_all_range(eap: *mut Exarg, h: *const RangeHost);
    fn reovim_cmd_set_count(eap: *mut Exarg, count: i32, validate: bool, h: *const RangeHost);
    fn reovim_cmd_is_ni(cmdidx: i32, h: *const LookupHost) -> bool;
    fn reovim_cmd_has_expr_args(cmdidx: i32, h: *const ArgumentHost) -> bool;
    fn reovim_parse_cmdline(
        cmdline: *mut *mut u8,
        eap: *mut Exarg,
        cmdinfo: *mut c_void,
        errormsg: *mut *const u8,
        h: *const ParserHost,
    ) -> bool;
    fn reovim_execute_cmd(
        eap: *mut Exarg,
        cmdinfo: *mut c_void,
        preview: bool,
        h: *const DispatchHost,
    ) -> i32;
    fn reovim_ex_errmsg(msg: *const u8, arg: *const u8, h: *const ServiceHost) -> *mut u8;
    fn reovim_parse_modifiers(
        eap: *mut Exarg,
        errormsg: *mut *const u8,
        cmod: *mut NativeModifiers,
        skip_only: bool,
        h: *const ParserHost,
    ) -> i32;
    fn reovim_apply_cmdmod(cmod: *mut NativeModifiers, h: *const DispatchHost);
    fn reovim_undo_cmdmod(cmod: *mut NativeModifiers, h: *const DispatchHost);
    fn reovim_parse_address(
        eap: *mut Exarg,
        errormsg: *mut *const u8,
        silent: bool,
        h: *const ParserHost,
    ) -> i32;
    fn reovim_cmd_checkforcmd(pp: *mut *mut u8, cmd: *const u8, len: i32) -> bool;
    fn reovim_cmd_find_ex_command(eap: *mut Exarg, full: *mut i32, h: *const LookupHost)
    -> *mut u8;
    fn reovim_modifier_len(cmd: *const u8) -> i32;
    fn reovim_cmd_exists(name: *const u8, ea: *mut Exarg, h: *const LookupHost) -> i32;
    fn reovim_cmd_fullcommand(
        argvars: *mut Value,
        rettv: *mut Value,
        ea: *mut Exarg,
        h: *const LookupHost,
    );
    fn reovim_cmd_get_cmdidx(cmd: *const u8, len: usize, h: *const LookupHost) -> i32;
    fn reovim_cmd_get_argt(idx: i32, h: *const LookupHost) -> u32;
    fn reovim_ex_range(cmd: *const u8, ctx: *mut i32, nothing: i32) -> *mut u8;
    fn reovim_get_address(
        eap: *mut Exarg,
        ptr: *mut *mut u8,
        addr_type: i32,
        skip: bool,
        silent: bool,
        to_other_file: i32,
        address_count: i32,
        errormsg: *mut *const u8,
        h: *const ParserHost,
    ) -> i32;
    fn reovim_cmd_invalid_range(eap: *mut Exarg, h: *const RangeHost) -> *mut u8;
    fn reovim_replace_makeprg(
        eap: *mut Exarg,
        arg: *mut u8,
        cmdlinep: *mut *mut u8,
        h: *const FilenameHost,
    ) -> *mut u8;
    fn reovim_expand_filename(
        eap: *mut Exarg,
        cmdlinep: *mut *mut u8,
        errormsgp: *mut *const u8,
        h: *const FilenameHost,
    ) -> i32;
    fn reovim_separate_nextcmd(eap: *mut Exarg, h: *const FilenameHost);
    fn reovim_cmd_getargcmd(argp: *mut *mut u8, h: *const ArgumentHost) -> *mut u8;
    fn reovim_cmd_skip_arg(p: *mut u8, rembs: bool, h: *const ArgumentHost) -> *mut u8;
    fn reovim_cmd_get_bad_opt(p: *const u8, eap: *mut Exarg, h: *const ArgumentHost) -> i32;
    fn reovim_cmd_getargopt(eap: *mut Exarg, h: *const ArgumentHost) -> i32;
    fn reovim_expand_argopt(
        pat: *mut u8,
        xp: *mut c_void,
        rmp: *mut c_void,
        matches: *mut *mut *mut u8,
        num_matches: *mut i32,
        h: *const FilenameHost,
    ) -> i32;
    fn reovim_ends_excmd(c: i32) -> i32;
    fn reovim_cmd_find_nextcmd(p: *const u8) -> *mut u8;
    fn reovim_cmd_check_nextcmd(p: *mut u8) -> *mut u8;
    fn reovim_cmd_get_name(xp: *mut c_void, idx: i32, h: *const LookupHost) -> *mut u8;
    fn reovim_not_exiting(save_exiting: bool, h: *const DisplayHost);
    fn reovim_cmd_before_quit(
        wp: *mut c_void,
        quit_all: bool,
        forceit: bool,
        h: *const LifecycleHost,
    ) -> bool;
    fn reovim_cmd_before_quit_all(eap: *mut Exarg, h: *const LifecycleHost) -> i32;
    fn reovim_ex_window_close(
        forceit: i32,
        win: *mut c_void,
        tp: *mut c_void,
        h: *const EditingHost,
    );
    fn reovim_ex_close_tab(forceit: i32, h: *const NavigationHost);
    fn reovim_ex_close_other_tab(tp: *mut c_void, forceit: i32, h: *const NavigationHost);
    fn reovim_expand_findfunc(
        pat: *mut u8,
        files: *mut *mut *mut u8,
        num_matches: *mut i32,
        h: *const FilenameHost,
    ) -> i32;
    fn reovim_set_findfunc(args: *mut c_void, h: *const FilenameHost) -> *const u8;
    fn reovim_free_findfunc(h: *const FilenameHost);
    fn reovim_ref_findfunc(copy_id: i32, h: *const FilenameHost) -> bool;
    fn reovim_ex_new_tab(h: *const NavigationHost);
    fn reovim_do_exedit(eap: *mut Exarg, old_curwin: *mut c_void, h: *const EditingHost);
    fn reovim_cmd_free_directories(h: *const DirectoryHost);
    fn reovim_cmd_change_directory(new_dir: *mut u8, scope: i32, h: *const DirectoryHost) -> bool;
    fn reovim_cmd_sleep(msec: i64, hide_cursor: bool, h: *const LifecycleHost);
    fn reovim_cmd_mkdir(name: *const u8, prot: i32, h: *const RedirectionHost) -> i32;
    fn reovim_cmd_open_output(
        fname: *mut u8,
        forceit: i32,
        mode: *mut u8,
        h: *const RedirectionHost,
    ) -> *mut c_void;
    fn reovim_update_topline_cursor(h: *const DisplayHost);
    fn reovim_save_current_state(sst: *mut c_void, h: *const NormalCommandHost) -> bool;
    fn reovim_restore_current_state(sst: *mut c_void, h: *const NormalCommandHost);
    fn reovim_cmd_expression_locked(h: *const LifecycleHost) -> bool;
    fn reovim_execute_normal_command(
        cmd: *mut u8,
        remap: i32,
        silent: bool,
        h: *const NormalCommandHost,
    );
    fn reovim_execute_normal(was_typed: bool, use_vpeekc: bool, h: *const NormalCommandHost);
    fn reovim_cmdline_variable(src: *const u8, usedlen: *mut usize) -> isize;
    fn reovim_eval_filename(
        src: *mut u8,
        srcstart: *const u8,
        usedlen: *mut usize,
        lnump: *mut i32,
        errormsg: *mut *const u8,
        escaped: *mut i32,
        empty_is_error: bool,
        h: *const FilenameHost,
    ) -> *mut u8;
    fn reovim_expand_sfile(arg: *mut u8, h: *const FilenameHost) -> *mut u8;
    fn reovim_cmd_dialog_message(
        buff: *mut u8,
        format: *mut u8,
        fname: *mut u8,
        h: *const RedirectionHost,
    );
    fn reovim_filetype_plugin_enable(h: *const SettingHost);
    fn reovim_filetype_maybe_enable(h: *const SettingHost);
    fn reovim_set_no_hlsearch(flag: bool, h: *const SettingHost);
    fn reovim_cmd_is_loclist(cmdidx: i32, h: *const LookupHost) -> bool;
    fn reovim_get_pressedreturn(h: *const FileHost) -> bool;
    fn reovim_set_pressedreturn(val: bool, h: *const FileHost);
    fn reovim_verify_command(cmd: *mut u8, h: *const ParserHost);
    fn reovim_cmd_is_map(cmdidx: i32, h: *const LookupHost) -> bool;
    fn reovim_cmd_get_bad_name(xp: *mut c_void, idx: i32) -> *mut u8;
    fn reovim_cmd_get_argopt_name(xp: *mut c_void, idx: i32) -> *mut u8;
    fn reovim_ex_submagic_preview(
        eap: *mut Exarg,
        ns: i32,
        bufnr: i32,
        h: *const OperationHost,
    ) -> i32;
    fn reovim_ex_tabs(h: *const UiCommandHost);
    fn reovim_ex_syncbind(h: *const NormalCommandHost);
}

// ---------------------------------------------------------------------------
// Exported C entry points (79 global functions + static-referenced helpers)
// ---------------------------------------------------------------------------

unsafe extern "C-unwind" fn get_loop_line(
    c: i32,
    cookie: *mut c_void,
    indent: i32,
    do_concat: bool,
) -> *mut u8 {
    unsafe { reovim_cmd_loop_line(c, cookie, indent, do_concat, &raw const reovim_ex_line_host) }
}
unsafe extern "C" fn get_bad_name(xp: *mut c_void, idx: i32) -> *mut u8 {
    unsafe { reovim_cmd_get_bad_name(xp, idx) }
}
unsafe extern "C" fn get_argopt_name(xp: *mut c_void, idx: i32) -> *mut u8 {
    unsafe { reovim_cmd_get_argopt_name(xp, idx) }
}

#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn ex_submagic_preview(eap: *mut Exarg, ns: i32, bufnr: i32) -> i32 {
    unsafe { reovim_ex_submagic_preview(eap, ns, bufnr, &raw const reovim_ex_operation_host) }
}

#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn do_exmode() {
    unsafe { reovim_do_exmode(&raw const reovim_editing_host) }
}
#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn do_cmdline_cmd(cmd: *const u8) -> i32 {
    unsafe { reovim_do_cmdline_cmd(cmd, &raw const reovim_ex_service_host) }
}
#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn do_cmdline(
    cmdline: *mut u8,
    fgetline: Option<Getter>,
    cookie: *mut c_void,
    flags: i32,
) -> i32 {
    unsafe {
        reovim_do_cmdline(
            cmdline,
            fgetline,
            cookie,
            flags,
            &raw const reovim_commandline_host,
        )
    }
}
#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn handle_did_throw() {
    unsafe { reovim_handle_did_throw(&raw const reovim_normal_command_host) }
}
#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn getline_equal(
    fgetline: Option<Getter>,
    cookie: *mut c_void,
    func: Option<Getter>,
) -> bool {
    unsafe { reovim_cmd_getline_equal(fgetline, cookie, func, &raw const reovim_ex_line_host) }
}
#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn getline_cookie(
    fgetline: Option<Getter>,
    cookie: *mut c_void,
) -> *mut c_void {
    unsafe { reovim_cmd_getline_cookie(fgetline, cookie, &raw const reovim_ex_line_host) }
}
#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn set_cmd_addr_type(eap: *mut Exarg, p: *mut u8) {
    unsafe { reovim_cmd_set_address(eap, p, &raw const reovim_ex_range_host) }
}
#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn get_cmd_default_range(eap: *mut Exarg) -> i32 {
    unsafe { reovim_cmd_default_range(eap, &raw const reovim_ex_range_host) }
}
#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn set_cmd_dflall_range(eap: *mut Exarg) {
    unsafe { reovim_cmd_all_range(eap, &raw const reovim_ex_range_host) }
}
#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn set_cmd_count(eap: *mut Exarg, count: i32, validate: bool) {
    unsafe { reovim_cmd_set_count(eap, count, validate, &raw const reovim_ex_range_host) }
}
#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn is_cmd_ni(cmdidx: i32) -> bool {
    unsafe { reovim_cmd_is_ni(cmdidx, &raw const reovim_ex_lookup_host) }
}
#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn cmd_has_expr_args(cmdidx: i32) -> bool {
    unsafe { reovim_cmd_has_expr_args(cmdidx, &raw const reovim_ex_argument_host) }
}
#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn parse_cmdline(
    cmdline: *mut *mut u8,
    eap: *mut Exarg,
    cmdinfo: *mut c_void,
    errormsg: *mut *const u8,
) -> bool {
    unsafe {
        reovim_parse_cmdline(
            cmdline,
            eap,
            cmdinfo,
            errormsg,
            &raw const reovim_command_parser_host,
        )
    }
}
#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn execute_cmd(
    eap: *mut Exarg,
    cmdinfo: *mut c_void,
    preview: bool,
) -> i32 {
    unsafe { reovim_execute_cmd(eap, cmdinfo, preview, &raw const reovim_dispatch_host) }
}
#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn ex_errmsg(msg: *const u8, arg: *const u8) -> *mut u8 {
    unsafe { reovim_ex_errmsg(msg, arg, &raw const reovim_ex_service_host) }
}
#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn parse_command_modifiers(
    eap: *mut Exarg,
    errormsg: *mut *const u8,
    cmod: *mut NativeModifiers,
    skip_only: bool,
) -> i32 {
    unsafe {
        reovim_parse_modifiers(
            eap,
            errormsg,
            cmod,
            skip_only,
            &raw const reovim_command_parser_host,
        )
    }
}
#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn apply_cmdmod(cmod: *mut NativeModifiers) {
    unsafe { reovim_apply_cmdmod(cmod, &raw const reovim_dispatch_host) }
}
#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn undo_cmdmod(cmod: *mut NativeModifiers) {
    unsafe { reovim_undo_cmdmod(cmod, &raw const reovim_dispatch_host) }
}
#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn parse_cmd_address(
    eap: *mut Exarg,
    errormsg: *mut *const u8,
    silent: bool,
) -> i32 {
    unsafe { reovim_parse_address(eap, errormsg, silent, &raw const reovim_command_parser_host) }
}
#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn checkforcmd(pp: *mut *mut u8, cmd: *const u8, len: i32) -> bool {
    unsafe { reovim_cmd_checkforcmd(pp, cmd, len) }
}
#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn find_ex_command(eap: *mut Exarg, full: *mut i32) -> *mut u8 {
    unsafe { reovim_cmd_find_ex_command(eap, full, &raw const reovim_ex_lookup_host) }
}
#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn modifier_len(cmd: *const u8) -> i32 {
    unsafe { reovim_modifier_len(cmd) }
}
#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn cmd_exists(name: *const u8) -> i32 {
    unsafe {
        let mut ea = ExargBuf([0; 24]);
        reovim_cmd_exists(name, (&raw mut ea).cast(), &raw const reovim_ex_lookup_host)
    }
}
#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn f_fullcommand(
    argvars: *mut Value,
    rettv: *mut Value,
    _fptr: EvalFuncData,
) {
    unsafe {
        let mut ea = ExargBuf([0; 24]);
        reovim_cmd_fullcommand(
            argvars,
            rettv,
            (&raw mut ea).cast(),
            &raw const reovim_ex_lookup_host,
        );
    }
}
#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn excmd_get_cmdidx(cmd: *const u8, len: usize) -> i32 {
    unsafe { reovim_cmd_get_cmdidx(cmd, len, &raw const reovim_ex_lookup_host) }
}
#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn excmd_get_argt(idx: i32) -> u32 {
    unsafe { reovim_cmd_get_argt(idx, &raw const reovim_ex_lookup_host) }
}
#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn skip_range(cmd: *const u8, ctx: *mut i32) -> *mut u8 {
    unsafe { reovim_ex_range(cmd, ctx, EXPAND_NOTHING) }
}
#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn get_address(
    eap: *mut Exarg,
    ptr: *mut *mut u8,
    addr_type: i32,
    skip: bool,
    silent: bool,
    to_other_file: i32,
    address_count: i32,
    errormsg: *mut *const u8,
) -> i32 {
    unsafe {
        reovim_get_address(
            eap,
            ptr,
            addr_type,
            skip,
            silent,
            to_other_file,
            address_count,
            errormsg,
            &raw const reovim_command_parser_host,
        )
    }
}
#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn invalid_range(eap: *mut Exarg) -> *mut u8 {
    unsafe { reovim_cmd_invalid_range(eap, &raw const reovim_ex_range_host) }
}
#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn replace_makeprg(
    eap: *mut Exarg,
    arg: *mut u8,
    cmdlinep: *mut *mut u8,
) -> *mut u8 {
    unsafe { reovim_replace_makeprg(eap, arg, cmdlinep, &raw const reovim_filename_host) }
}
#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn expand_filename(
    eap: *mut Exarg,
    cmdlinep: *mut *mut u8,
    errormsgp: *mut *const u8,
) -> i32 {
    unsafe { reovim_expand_filename(eap, cmdlinep, errormsgp, &raw const reovim_filename_host) }
}
#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn separate_nextcmd(eap: *mut Exarg) {
    unsafe { reovim_separate_nextcmd(eap, &raw const reovim_filename_host) }
}
#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn getargcmd(argp: *mut *mut u8) -> *mut u8 {
    unsafe { reovim_cmd_getargcmd(argp, &raw const reovim_ex_argument_host) }
}
#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn skip_cmd_arg(p: *mut u8, rembs: bool) -> *mut u8 {
    unsafe { reovim_cmd_skip_arg(p, rembs, &raw const reovim_ex_argument_host) }
}
#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn get_bad_opt(p: *const u8, eap: *mut Exarg) -> i32 {
    unsafe { reovim_cmd_get_bad_opt(p, eap, &raw const reovim_ex_argument_host) }
}
#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn getargopt(eap: *mut Exarg) -> i32 {
    unsafe { reovim_cmd_getargopt(eap, &raw const reovim_ex_argument_host) }
}
#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn expand_argopt(
    pat: *mut u8,
    xp: *mut c_void,
    rmp: *mut c_void,
    matches: *mut *mut *mut u8,
    num_matches: *mut i32,
) -> i32 {
    unsafe {
        reovim_expand_argopt(
            pat,
            xp,
            rmp,
            matches,
            num_matches,
            &raw const reovim_filename_host,
        )
    }
}
#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn ends_excmd(c: i32) -> i32 {
    unsafe { reovim_ends_excmd(c) }
}
#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn find_nextcmd(p: *const u8) -> *mut u8 {
    unsafe { reovim_cmd_find_nextcmd(p) }
}
#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn check_nextcmd(p: *mut u8) -> *mut u8 {
    unsafe { reovim_cmd_check_nextcmd(p) }
}
#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn get_command_name(xp: *mut c_void, idx: i32) -> *mut u8 {
    unsafe { reovim_cmd_get_name(xp, idx, &raw const reovim_ex_lookup_host) }
}
#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn not_exiting(save_exiting: bool) {
    unsafe { reovim_not_exiting(save_exiting, &raw const reovim_ex_display_host) }
}
#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn before_quit_autocmds(
    wp: *mut c_void,
    quit_all: bool,
    forceit: bool,
) -> bool {
    unsafe { reovim_cmd_before_quit(wp, quit_all, forceit, &raw const reovim_quit_host) }
}
#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn before_quit_all(eap: *mut Exarg) -> i32 {
    unsafe { reovim_cmd_before_quit_all(eap, &raw const reovim_quit_host) }
}
#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn ex_win_close(forceit: i32, win: *mut c_void, tp: *mut c_void) {
    unsafe { reovim_ex_window_close(forceit, win, tp, &raw const reovim_editing_host) }
}
#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn tabpage_close(forceit: i32) {
    unsafe { reovim_ex_close_tab(forceit, &raw const reovim_ex_navigation_host) }
}
#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn tabpage_close_other(tp: *mut c_void, forceit: i32) {
    unsafe { reovim_ex_close_other_tab(tp, forceit, &raw const reovim_ex_navigation_host) }
}
#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn expand_findfunc(
    pat: *mut u8,
    files: *mut *mut *mut u8,
    num_matches: *mut i32,
) -> i32 {
    unsafe { reovim_expand_findfunc(pat, files, num_matches, &raw const reovim_filename_host) }
}
#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn did_set_findfunc(args: *mut c_void) -> *const u8 {
    unsafe { reovim_set_findfunc(args, &raw const reovim_filename_host) }
}
#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn free_findfunc_option() {
    unsafe { reovim_free_findfunc(&raw const reovim_filename_host) }
}
#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn set_ref_in_findfunc(copy_id: i32) -> bool {
    unsafe { reovim_ref_findfunc(copy_id, &raw const reovim_filename_host) }
}
#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn tabpage_new() {
    unsafe { reovim_ex_new_tab(&raw const reovim_ex_navigation_host) }
}
#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn do_exedit(eap: *mut Exarg, old_curwin: *mut c_void) {
    unsafe { reovim_do_exedit(eap, old_curwin, &raw const reovim_editing_host) }
}
#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn free_cd_dir() {
    unsafe { reovim_cmd_free_directories(&raw const reovim_directory_host) }
}
#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn changedir_func(new_dir: *mut u8, scope: i32) -> bool {
    unsafe { reovim_cmd_change_directory(new_dir, scope, &raw const reovim_directory_host) }
}
#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn do_sleep(msec: i64, hide_cursor: bool) {
    unsafe { reovim_cmd_sleep(msec, hide_cursor, &raw const reovim_quit_host) }
}
#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn vim_mkdir_emsg(name: *const u8, prot: i32) -> i32 {
    unsafe { reovim_cmd_mkdir(name, prot, &raw const reovim_redirection_host) }
}
#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn open_exfile(
    fname: *mut u8,
    forceit: i32,
    mode: *mut u8,
) -> *mut c_void {
    unsafe { reovim_cmd_open_output(fname, forceit, mode, &raw const reovim_redirection_host) }
}
#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn update_topline_cursor() {
    unsafe { reovim_update_topline_cursor(&raw const reovim_ex_display_host) }
}
#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn save_current_state(sst: *mut c_void) -> bool {
    unsafe { reovim_save_current_state(sst, &raw const reovim_normal_command_host) }
}
#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn restore_current_state(sst: *mut c_void) {
    unsafe { reovim_restore_current_state(sst, &raw const reovim_normal_command_host) }
}
#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn expr_map_locked() -> bool {
    unsafe { reovim_cmd_expression_locked(&raw const reovim_quit_host) }
}
#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn exec_normal_cmd(cmd: *mut u8, remap: i32, silent: bool) {
    unsafe {
        reovim_execute_normal_command(cmd, remap, silent, &raw const reovim_normal_command_host)
    }
}
#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn exec_normal(was_typed: bool, use_vpeekc: bool) {
    unsafe { reovim_execute_normal(was_typed, use_vpeekc, &raw const reovim_normal_command_host) }
}
#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn find_cmdline_var(src: *const u8, usedlen: *mut usize) -> isize {
    unsafe { reovim_cmdline_variable(src, usedlen) }
}
#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn eval_vars(
    src: *mut u8,
    srcstart: *const u8,
    usedlen: *mut usize,
    lnump: *mut i32,
    errormsg: *mut *const u8,
    escaped: *mut i32,
    empty_is_error: bool,
) -> *mut u8 {
    unsafe {
        reovim_eval_filename(
            src,
            srcstart,
            usedlen,
            lnump,
            errormsg,
            escaped,
            empty_is_error,
            &raw const reovim_filename_host,
        )
    }
}
#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn expand_sfile(arg: *mut u8) -> *mut u8 {
    unsafe { reovim_expand_sfile(arg, &raw const reovim_filename_host) }
}
#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn dialog_msg(buff: *mut u8, format: *mut u8, fname: *mut u8) {
    unsafe { reovim_cmd_dialog_message(buff, format, fname, &raw const reovim_redirection_host) }
}
#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn filetype_plugin_enable() {
    unsafe { reovim_filetype_plugin_enable(&raw const reovim_ex_setting_host) }
}
#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn filetype_maybe_enable() {
    unsafe { reovim_filetype_maybe_enable(&raw const reovim_ex_setting_host) }
}
#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn set_no_hlsearch(flag: bool) {
    unsafe { reovim_set_no_hlsearch(flag, &raw const reovim_ex_setting_host) }
}
#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn is_loclist_cmd(cmdidx: i32) -> bool {
    unsafe { reovim_cmd_is_loclist(cmdidx, &raw const reovim_ex_lookup_host) }
}
#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn get_pressedreturn() -> bool {
    unsafe { reovim_get_pressedreturn(&raw const reovim_ex_file_host) }
}
#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn set_pressedreturn(val: bool) {
    unsafe { reovim_set_pressedreturn(val, &raw const reovim_ex_file_host) }
}
#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn verify_command(cmd: *mut u8) {
    unsafe { reovim_verify_command(cmd, &raw const reovim_command_parser_host) }
}
#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn is_map_cmd(cmdidx: i32) -> bool {
    unsafe { reovim_cmd_is_map(cmdidx, &raw const reovim_ex_lookup_host) }
}

// ---------------------------------------------------------------------------
// Exported `ex_*` command handlers (referenced by `cmdnames[]` or C callers)
// ---------------------------------------------------------------------------

macro_rules! ex_cmd {
    ($name:ident, $target:ident, $host:ident : $hty:ty) => {
        #[unsafe(no_mangle)]
        pub unsafe extern "C-unwind" fn $name(eap: *mut Exarg) {
            #[allow(clashing_extern_declarations)]
            unsafe extern "C-unwind" {
                fn $target(eap: *mut Exarg, host: *const $hty);
            }
            unsafe { $target(eap, &raw const $host) }
        }
    };
}

ex_cmd!(ex_ni, reovim_ex_ni, reovim_ex_setting_host: SettingHost);
ex_cmd!(ex_script_ni, reovim_ex_script_ni, reovim_ex_setting_host: SettingHost);
ex_cmd!(ex_splitview, reovim_ex_splitview, reovim_editing_host: EditingHost);
ex_cmd!(ex_cd, reovim_ex_cd, reovim_directory_host: DirectoryHost);
ex_cmd!(ex_may_print, reovim_ex_may_print, reovim_ex_operation_host: OperationHost);
ex_cmd!(ex_autocmd, reovim_ex_autocmd, reovim_ex_feature_host: FeatureHost);
ex_cmd!(ex_doautocmd, reovim_ex_doautocmd, reovim_ex_feature_host: FeatureHost);
ex_cmd!(ex_bunload, reovim_ex_bunload, reovim_ex_navigation_host: NavigationHost);
ex_cmd!(ex_buffer, reovim_ex_do_buffer, reovim_ex_navigation_host: NavigationHost);
ex_cmd!(ex_bmodified, reovim_ex_bmodified, reovim_ex_navigation_host: NavigationHost);
ex_cmd!(ex_bnext, reovim_ex_bnext, reovim_ex_navigation_host: NavigationHost);
ex_cmd!(ex_bprevious, reovim_ex_bprevious, reovim_ex_navigation_host: NavigationHost);
ex_cmd!(ex_brewind, reovim_ex_brewind, reovim_ex_navigation_host: NavigationHost);
ex_cmd!(ex_blast, reovim_ex_blast, reovim_ex_navigation_host: NavigationHost);
ex_cmd!(ex_colorscheme, reovim_ex_colorscheme, reovim_ex_setting_host: SettingHost);
ex_cmd!(ex_highlight, reovim_ex_highlight, reovim_ex_setting_host: SettingHost);
ex_cmd!(ex_quit, reovim_ex_quit, reovim_editing_host: EditingHost);
ex_cmd!(ex_cquit, reovim_ex_cquit, reovim_ui_command_host: UiCommandHost);
ex_cmd!(ex_quitall, reovim_ex_quitall, reovim_editing_host: EditingHost);
ex_cmd!(ex_restart, reovim_ex_restart, reovim_command_restart_host: RestartHost);
ex_cmd!(ex_close, reovim_ex_close, reovim_ex_navigation_host: NavigationHost);
ex_cmd!(ex_pclose, reovim_ex_pclose, reovim_ex_navigation_host: NavigationHost);
ex_cmd!(ex_tabclose, reovim_ex_tabclose, reovim_ex_navigation_host: NavigationHost);
ex_cmd!(ex_tabonly, reovim_ex_tabonly, reovim_ex_navigation_host: NavigationHost);
ex_cmd!(ex_only, reovim_ex_only, reovim_ex_navigation_host: NavigationHost);
ex_cmd!(ex_hide, reovim_ex_hide, reovim_ex_navigation_host: NavigationHost);
ex_cmd!(ex_stop, reovim_ex_stop, reovim_quit_host: LifecycleHost);
ex_cmd!(ex_exit, reovim_ex_exit, reovim_editing_host: EditingHost);
ex_cmd!(ex_print, reovim_ex_print, reovim_ex_operation_host: OperationHost);
ex_cmd!(ex_goto, reovim_ex_goto, reovim_ex_service_host: ServiceHost);
ex_cmd!(ex_preserve, reovim_ex_preserve, reovim_ex_service_host: ServiceHost);
ex_cmd!(ex_recover, reovim_ex_recover, reovim_ex_file_host: FileHost);
ex_cmd!(ex_wrongmodifier, reovim_ex_wrongmodifier, reovim_ex_setting_host: SettingHost);
ex_cmd!(ex_tabnext, reovim_ex_tabnext, reovim_ex_navigation_host: NavigationHost);
ex_cmd!(ex_tabmove, reovim_ex_tabmove, reovim_ex_navigation_host: NavigationHost);
ex_cmd!(ex_detach, reovim_ex_detach, reovim_ui_command_host: UiCommandHost);
ex_cmd!(ex_connect, reovim_ex_connect, reovim_ui_command_host: UiCommandHost);
ex_cmd!(ex_mode, reovim_ex_mode, reovim_ex_display_host: DisplayHost);
ex_cmd!(ex_resize, reovim_ex_resize, reovim_ex_navigation_host: NavigationHost);
ex_cmd!(ex_find, reovim_ex_find, reovim_editing_host: EditingHost);
ex_cmd!(ex_edit, reovim_ex_edit, reovim_ex_file_host: FileHost);
ex_cmd!(ex_nogui, reovim_ex_nogui, reovim_ui_command_host: UiCommandHost);
ex_cmd!(ex_popup, reovim_ex_popup, reovim_ex_service_host: ServiceHost);
ex_cmd!(ex_swapname, reovim_ex_swapname, reovim_ex_file_host: FileHost);
ex_cmd!(ex_read, reovim_ex_read, reovim_ex_file_host: FileHost);
ex_cmd!(ex_pwd, reovim_ex_pwd, reovim_directory_host: DirectoryHost);
ex_cmd!(ex_equal, reovim_ex_equal, reovim_ex_operation_host: OperationHost);
ex_cmd!(ex_sleep, reovim_ex_sleep, reovim_quit_host: LifecycleHost);
ex_cmd!(ex_winsize, reovim_ex_winsize, reovim_ex_navigation_host: NavigationHost);
ex_cmd!(ex_wincmd, reovim_ex_wincmd, reovim_normal_command_host: NormalCommandHost);
ex_cmd!(ex_operators, reovim_ex_operators, reovim_ex_operation_host: OperationHost);
ex_cmd!(ex_put, reovim_ex_put, reovim_ex_operation_host: OperationHost);
ex_cmd!(ex_iput, reovim_ex_iput, reovim_ex_operation_host: OperationHost);
ex_cmd!(ex_copymove, reovim_ex_copymove, reovim_ex_operation_host: OperationHost);
ex_cmd!(ex_submagic, reovim_ex_submagic, reovim_ex_operation_host: OperationHost);
ex_cmd!(ex_join, reovim_ex_join, reovim_ex_operation_host: OperationHost);
ex_cmd!(ex_at, reovim_ex_at, reovim_normal_command_host: NormalCommandHost);
ex_cmd!(ex_bang, reovim_ex_bang, reovim_ex_service_host: ServiceHost);
ex_cmd!(ex_undo, reovim_ex_undo, reovim_ex_operation_host: OperationHost);
ex_cmd!(ex_wundo, reovim_ex_wundo, reovim_ex_operation_host: OperationHost);
ex_cmd!(ex_rundo, reovim_ex_rundo, reovim_ex_operation_host: OperationHost);
ex_cmd!(ex_redo, reovim_ex_redo, reovim_ex_service_host: ServiceHost);
ex_cmd!(ex_later, reovim_ex_later, reovim_ex_operation_host: OperationHost);
ex_cmd!(ex_redir, reovim_ex_redir, reovim_redirection_host: RedirectionHost);
ex_cmd!(ex_redraw, reovim_ex_redraw, reovim_ex_display_host: DisplayHost);
ex_cmd!(ex_redrawstatus, reovim_ex_redrawstatus, reovim_ex_display_host: DisplayHost);
ex_cmd!(ex_redrawtabline, reovim_ex_redrawtabline, reovim_ex_display_host: DisplayHost);
ex_cmd!(ex_mark, reovim_ex_mark, reovim_ex_operation_host: OperationHost);
ex_cmd!(ex_normal, reovim_ex_normal, reovim_normal_command_host: NormalCommandHost);
ex_cmd!(ex_startinsert, reovim_ex_startinsert, reovim_ex_display_host: DisplayHost);
ex_cmd!(ex_stopinsert, reovim_ex_stopinsert, reovim_ex_display_host: DisplayHost);
ex_cmd!(ex_checkpath, reovim_ex_checkpath, reovim_ex_feature_host: FeatureHost);
ex_cmd!(ex_psearch, reovim_ex_psearch, reovim_ex_feature_host: FeatureHost);
ex_cmd!(ex_findpat, reovim_ex_findpat, reovim_ex_feature_host: FeatureHost);
ex_cmd!(ex_ptag, reovim_ex_ptag, reovim_ex_feature_host: FeatureHost);
ex_cmd!(ex_pedit, reovim_ex_preview_edit, reovim_editing_host: EditingHost);
ex_cmd!(ex_pbuffer, reovim_ex_pbuffer, reovim_ex_navigation_host: NavigationHost);
ex_cmd!(ex_stag, reovim_ex_stag, reovim_ex_feature_host: FeatureHost);
ex_cmd!(ex_tag, reovim_ex_tag, reovim_ex_feature_host: FeatureHost);
ex_cmd!(ex_shada, reovim_ex_shada, reovim_ex_file_host: FileHost);
ex_cmd!(ex_filetype, reovim_ex_filetype, reovim_ex_setting_host: SettingHost);
ex_cmd!(ex_setfiletype, reovim_ex_setfiletype, reovim_ex_setting_host: SettingHost);
ex_cmd!(ex_digraphs, reovim_ex_digraphs, reovim_ex_feature_host: FeatureHost);
ex_cmd!(ex_nohlsearch, reovim_ex_nohlsearch, reovim_ex_setting_host: SettingHost);
ex_cmd!(ex_fold, reovim_ex_fold, reovim_ex_feature_host: FeatureHost);
ex_cmd!(ex_foldopen, reovim_ex_foldopen, reovim_ex_feature_host: FeatureHost);
ex_cmd!(ex_folddo, reovim_ex_folddo, reovim_ex_feature_host: FeatureHost);
ex_cmd!(ex_checkhealth, reovim_ex_checkhealth, reovim_ui_command_host: UiCommandHost);
ex_cmd!(ex_terminal, reovim_ex_terminal, reovim_shell_controller_host: ShellControllerHost);
ex_cmd!(ex_lsp, reovim_ex_lsp, reovim_ui_command_host: UiCommandHost);
ex_cmd!(ex_fclose, reovim_ex_fclose, reovim_ex_service_host: ServiceHost);

#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn ex_tabs(_eap: *mut Exarg) {
    unsafe { reovim_ex_tabs(&raw const reovim_ui_command_host) }
}
#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn ex_syncbind(_eap: *mut Exarg) {
    unsafe { reovim_ex_syncbind(&raw const reovim_normal_command_host) }
}
