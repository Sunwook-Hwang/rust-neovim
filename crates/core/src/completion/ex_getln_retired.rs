//! Retired `ex_getln.c` (REOVIM_RUST_CORE): all global C entry points, layout/state
//! accessors, file-scope statics, static callbacks, and `reovim_command_boundary_host`
//! now live here.
#![allow(non_upper_case_globals, non_snake_case)]

use super::{
    boundary::{
        BoundaryHost, reovim_cmdline_at_end, reovim_cmdline_init, reovim_cmdline_overstrike,
        reovim_cmdpreview_get_bufnr, reovim_cmdpreview_get_ns, reovim_f_getcmdcomplpat,
        reovim_f_getcmdcompltype, reovim_f_getcmdline, reovim_f_getcmdpos,
        reovim_f_getcmdscreenpos, reovim_f_getcmdtype, reovim_get_cmdline_firstc,
        reovim_get_cmdline_info, reovim_get_cmdline_last_prompt_id, reovim_get_text_locked_msg,
        reovim_getcmdline, reovim_init_incsearch_state, reovim_is_in_cmdwin,
        reovim_text_locked_msg, reovim_trigger_cmd_autocmd, reovim_ui_ext_cmdline_block_leave,
        reovim_ui_ext_cmdline_hide,
    },
    reovim_allbuf_locked, reovim_check_opt_wim, reovim_cmd_screencol, reovim_cmdline_paste_str,
    reovim_cmdline_screen_cleared, reovim_cmdline_ui_flush, reovim_command_line_check,
    reovim_command_line_execute, reovim_compute_cmdrow, reovim_curbuf_locked, reovim_cursorcmd,
    reovim_escape_fname, reovim_f_getcmdprompt, reovim_f_setcmdline, reovim_f_setcmdpos,
    reovim_f_wildtrigger, reovim_get_list_range, reovim_get_user_input, reovim_getcmdline_prompt,
    reovim_getexline, reovim_gotocmdline, reovim_parse_pattern_and_range, reovim_put_on_cmdline,
    reovim_putcmdline, reovim_realloc_cmdbuff, reovim_redrawcmd, reovim_redrawcmdline,
    reovim_script_get, reovim_text_locked, reovim_text_or_buf_locked, reovim_tilde_replace,
    reovim_ui_ext_cmdline_block_append, reovim_unputcmdline, reovim_vim_strsave_fnameescape,
};
use crate::{
    decoration::{ApiArray, ApiString},
    host_tables::option,
    options::{OptionHost, OptionSet},
    value::{Callback, Value, mbyte::Position},
};
use core::{ffi::c_void, mem, ptr};

#[allow(clashing_extern_declarations)]
unsafe extern "C" {
    static reovim_option_host: OptionHost;
    static e_textlock: u8;
    static e_cmdwin: u8;
    static mut cmdline_was_last_drawn: bool;
    static cmdline_win: *mut c_void;

    fn getcmdkeycmd(c: i32, cookie: *mut c_void, indent: i32, do_concat: bool) -> *mut u8;
    fn parse_command_modifiers(
        eap: *mut c_void,
        errormsg: *mut *const u8,
        cmdmodp: *mut c_void,
        skip_only: bool,
    ) -> i32;
    fn parse_cmd_address(eap: *mut c_void, errormsg: *mut *const u8, silent: bool) -> i32;
}
use crate::autocmd::retired::apply_autocmds;
use crate::command::commandline::do_cmdline;
use crate::input::state::state_enter;
use crate::ui::retired::{
    ui_call_cmdline_block_hide, ui_call_cmdline_hide, ui_call_cmdline_special_char, ui_has,
};
use crate::value::expression::evaluator::vars::retired::entry_set_vim_var_char as set_vim_var_char;

// Verified C struct sizes, offsets, and enum constants (probed against Neovim headers).
const CMDLINE_INFO_SIZE: usize = 184;
const EXPAND_SIZE: usize = 392;
const EXARG_SIZE: usize = 192;
const EXARG_CMD_OFFSET: usize = 40;
const EXARG_LINE1_OFFSET: usize = 84;
const EXARG_LINE2_OFFSET: usize = 88;
const EXARG_ADDR_TYPE_OFFSET: usize = 92;
const ADDR_LINES: i32 = 0;
const DOCMD_NOWAIT: i32 = 2;
const EVENT_CMDLINELEAVEPRE: i32 = 28;
const EVENT_CMDWINENTER: i32 = 30;
const EVENT_CMDWINLEAVE: i32 = 31;
const K_UI_POPUPMENU: i32 = 1;
const K_OPT_WOP_FLAG_PUM: u32 = 4;
const MAX_CB_ERRORS: i32 = 1;

#[repr(C, align(8))]
struct CmdlineStorage([u8; CMDLINE_INFO_SIZE]);

#[repr(C)]
struct VimState {
    check: unsafe extern "C" fn(*mut c_void) -> i32,
    execute: unsafe extern "C" fn(*mut c_void, i32) -> i32,
}

// File-scope statics of retired `ex_getln.c`.
static mut LAST_PROMPT_ID: u32 = 0;
static mut CCLINE: CmdlineStorage = CmdlineStorage([0; CMDLINE_INFO_SIZE]);
static mut NEW_CMDPOS: i32 = 0;
static mut CMDLINE_BLOCK: ApiArray = ApiArray {
    size: 0,
    capacity: 0,
    items: ptr::null_mut(),
};
static mut GETLN_INTERRUPTED_HIGHLIGHT: bool = false;
static mut CEDIT_KEY: i32 = -1;
static mut CMDPREVIEW_BUFNR: i32 = 0;
static mut CMDPREVIEW_NS: i32 = 0;
static mut COLOR_PREVIOUS_PROMPT: u32 = u32::MAX;
static mut COLOR_PREVIOUS_ERRORS: i32 = 0;
static mut CMDLINE_LEVEL: i32 = 0;

// Layout tables verified against Neovim C structs.
static SEARCH_INCSTATE_FIELDS: [usize; 10] = [0, 12, 108, 56, 112, 109, 84, 96, 28, 24];
static SEARCH_VIEW_FIELDS: [usize; 14] =
    [148, 0, 384, 4, 388, 8, 364, 12, 372, 16, 608, 20, 612, 24];
static COMMAND_STATE_FIELDS: [usize; 29] = [
    196, 200, 16, 28, 217, 216, 224, 632, 64, 20, 218, 616, 624, 52, 56, 60, 40, 48, 32, 24, 180,
    184, 637, 219, 636, 33, 188, 192, 208,
];
static PREVIEW_UNDO_FIELDS: [usize; 39] = [
    7780, 28, 1, 7752, 0, 8, 7760, 8, 8, 7768, 16, 8, 7776, 24, 4, 7784, 32, 4, 7788, 36, 4, 7792,
    40, 4, 7800, 48, 8, 7808, 56, 4, 7816, 64, 8, 7824, 72, 4, 7828, 76, 4,
];
static CMDPREVIEW_STATE_LAYOUT: [usize; 27] = [
    24, 0, 48, 56, 304, 136, 56, 248, 7704, 7728, 224, 4, 8, 0, 0, 16, 8, 20, 24, 36, 48, 56, 0, 8,
    20, 48, 52,
];
static CMDPREVIEW_DISPATCH_LAYOUT: [usize; 4] = [68, 84, 88, 0];
static CMDLINE_EXECUTE_LAYOUT: [usize; 2] = [704, 24];
static CMDLINE_ENTER_LAYOUT: [usize; 3] = [640, 1016, 40];

// Static callbacks of retired `ex_getln.c`.
unsafe extern "C" fn reovim_command_popup_ui() -> bool {
    unsafe { ui_has(K_UI_POPUPMENU) }
}

unsafe extern "C" fn command_line_check(state: *mut c_void) -> i32 {
    unsafe { reovim_command_line_check(state, option()) }
}

unsafe extern "C" fn command_line_execute(state: *mut c_void, key: i32) -> i32 {
    unsafe { reovim_command_line_execute(state, key, option()) }
}

// SAFETY: the host table is immutable; its pointers name process-lifetime objects.
unsafe impl Sync for BoundaryHost {}

#[unsafe(no_mangle)]
pub static reovim_command_boundary_host: BoundaryHost = BoundaryHost {
    base: &raw const reovim_option_host,
    line: (&raw mut CCLINE).cast(),
    prompt_sequence: &raw const LAST_PROMPT_ID,
    preview_buffer: &raw const CMDPREVIEW_BUFNR,
    preview_namespace: &raw const CMDPREVIEW_NS,
    lock_error: &raw const e_textlock,
    window_lock_error: &raw const e_cmdwin,
    was_drawn: &raw mut cmdline_was_last_drawn,
    hide: ui_call_cmdline_hide,
    block_hide: ui_call_cmdline_block_hide,
    // SAFETY: same C ABI signature; only the unwind flavour differs.
    free_array: unsafe {
        mem::transmute::<unsafe extern "C-unwind" fn(ApiArray), unsafe extern "C" fn(ApiArray)>(
            crate::api::incoming::reovim_api_direct_api_free_array,
        )
    },
    apply_event: unsafe {
        mem::transmute::<
            unsafe extern "C" fn(i32, *mut u8, *mut u8, bool, *mut c_void) -> bool,
            unsafe extern "C" fn(i32, *const u8, *const u8, bool, *mut c_void) -> bool,
        >(apply_autocmds)
    },
    popup_ui: reovim_command_popup_ui,
    command_window: &raw const cmdline_win,
    wildmenu_popup: K_OPT_WOP_FLAG_PUM,
    expansion_size: EXPAND_SIZE,
};

// Public C entry points of retired `ex_getln.c`.

/// # Safety
/// Arguments follow the C contract of `parse_pattern_and_range`.
#[unsafe(export_name = "parse_pattern_and_range")]
pub unsafe extern "C" fn c_parse_pattern_and_range(
    incsearch_start: *mut Position,
    search_delim: *mut i32,
    skiplen: *mut i32,
    patlen: *mut i32,
) -> bool {
    unsafe {
        reovim_parse_pattern_and_range(incsearch_start, search_delim, skiplen, patlen, option())
    }
}

/// # Safety
/// Runs on the editor thread.
#[unsafe(export_name = "cmdpreview_get_bufnr")]
pub unsafe extern "C" fn c_cmdpreview_get_bufnr() -> i32 {
    unsafe { reovim_cmdpreview_get_bufnr(&raw const reovim_command_boundary_host) }
}

/// # Safety
/// Runs on the editor thread.
#[unsafe(export_name = "cmdpreview_get_ns")]
pub unsafe extern "C" fn c_cmdpreview_get_ns() -> i32 {
    unsafe { reovim_cmdpreview_get_ns(&raw const reovim_command_boundary_host) }
}

/// # Safety
/// Arguments follow the C contract of `getcmdline`.
#[unsafe(export_name = "getcmdline")]
pub unsafe extern "C" fn c_getcmdline(
    firstc: i32,
    count: i32,
    indent: i32,
    _do_concat: bool,
) -> *mut u8 {
    unsafe {
        reovim_getcmdline(
            firstc,
            count,
            indent,
            &raw const reovim_command_boundary_host,
        )
    }
}

/// # Safety
/// Arguments follow the C contract of `getcmdline_prompt`.
#[unsafe(export_name = "getcmdline_prompt")]
pub unsafe extern "C" fn c_getcmdline_prompt(
    firstc: i32,
    prompt: *const u8,
    hl_id: i32,
    xp_context: i32,
    xp_arg: *const u8,
    highlight_callback: Callback,
    one_key: bool,
    mouse_used: *mut bool,
) -> *mut u8 {
    unsafe {
        reovim_getcmdline_prompt(
            firstc,
            prompt,
            hl_id,
            xp_context,
            xp_arg,
            highlight_callback,
            one_key,
            mouse_used,
            option(),
        )
    }
}

/// # Safety
/// Runs on the editor thread.
#[unsafe(export_name = "check_opt_wim")]
pub unsafe extern "C" fn c_check_opt_wim() -> i32 {
    unsafe { reovim_check_opt_wim(option()) }
}

/// # Safety
/// Runs on the editor thread.
#[unsafe(export_name = "text_locked")]
pub unsafe extern "C" fn c_text_locked() -> bool {
    unsafe { reovim_text_locked(option()) }
}

/// # Safety
/// Runs on the editor thread.
#[unsafe(export_name = "text_locked_msg")]
pub unsafe extern "C" fn c_text_locked_msg() {
    unsafe { reovim_text_locked_msg(&raw const reovim_command_boundary_host) }
}

/// # Safety
/// Runs on the editor thread.
#[unsafe(export_name = "get_text_locked_msg")]
pub unsafe extern "C" fn c_get_text_locked_msg() -> *const u8 {
    unsafe { reovim_get_text_locked_msg(&raw const reovim_command_boundary_host) }
}

/// # Safety
/// Runs on the editor thread.
#[unsafe(export_name = "text_or_buf_locked")]
pub unsafe extern "C" fn c_text_or_buf_locked() -> bool {
    unsafe { reovim_text_or_buf_locked(option()) }
}

/// # Safety
/// Runs on the editor thread.
#[unsafe(export_name = "curbuf_locked")]
pub unsafe extern "C" fn c_curbuf_locked() -> bool {
    unsafe { reovim_curbuf_locked(option()) }
}

/// # Safety
/// Runs on the editor thread.
#[unsafe(export_name = "allbuf_locked")]
pub unsafe extern "C" fn c_allbuf_locked() -> bool {
    unsafe { reovim_allbuf_locked(option()) }
}

/// # Safety
/// Runs on the editor thread.
#[unsafe(export_name = "cmd_screencol")]
pub unsafe extern "C" fn c_cmd_screencol(bytepos: i32) -> i32 {
    unsafe { reovim_cmd_screencol(bytepos, option()) }
}

/// # Safety
/// Arguments follow the C contract of `getexline`.
#[unsafe(export_name = "getexline")]
pub unsafe extern "C" fn c_getexline(
    c: i32,
    cookie: *mut c_void,
    indent: i32,
    do_concat: bool,
) -> *mut u8 {
    unsafe { reovim_getexline(c, cookie, indent, do_concat, option()) }
}

/// # Safety
/// Runs on the editor thread.
#[unsafe(export_name = "cmdline_overstrike")]
pub unsafe extern "C" fn c_cmdline_overstrike() -> bool {
    unsafe { reovim_cmdline_overstrike(&raw const reovim_command_boundary_host) }
}

/// # Safety
/// Runs on the editor thread.
#[unsafe(export_name = "cmdline_at_end")]
pub unsafe extern "C" fn c_cmdline_at_end() -> bool {
    unsafe { reovim_cmdline_at_end(&raw const reovim_command_boundary_host) }
}

/// # Safety
/// Runs on the editor thread.
#[unsafe(export_name = "realloc_cmdbuff")]
pub unsafe extern "C" fn c_realloc_cmdbuff(len: i32) {
    unsafe { reovim_realloc_cmdbuff(len, option()) }
}

/// # Safety
/// Arguments follow the C contract of `ui_ext_cmdline_block_append`.
#[unsafe(export_name = "ui_ext_cmdline_block_append")]
pub unsafe extern "C" fn c_ui_ext_cmdline_block_append(indent: usize, line: *const u8) {
    unsafe { reovim_ui_ext_cmdline_block_append(indent, line, option()) }
}

/// # Safety
/// Runs on the editor thread.
#[unsafe(export_name = "ui_ext_cmdline_block_leave")]
pub unsafe extern "C" fn c_ui_ext_cmdline_block_leave() {
    unsafe { reovim_ui_ext_cmdline_block_leave(&raw const reovim_command_boundary_host) }
}

/// # Safety
/// Runs on the editor thread.
#[unsafe(export_name = "cmdline_screen_cleared")]
pub unsafe extern "C" fn c_cmdline_screen_cleared() {
    unsafe { reovim_cmdline_screen_cleared(option()) }
}

/// # Safety
/// Runs on the editor thread.
#[unsafe(export_name = "cmdline_ui_flush")]
pub unsafe extern "C" fn c_cmdline_ui_flush() {
    unsafe { reovim_cmdline_ui_flush(option()) }
}

/// # Safety
/// Runs on the editor thread.
#[unsafe(export_name = "putcmdline")]
pub unsafe extern "C" fn c_putcmdline(c: i8, shift: bool) {
    unsafe { reovim_putcmdline(c, shift, option()) }
}

/// # Safety
/// Runs on the editor thread.
#[unsafe(export_name = "unputcmdline")]
pub unsafe extern "C" fn c_unputcmdline() {
    unsafe { reovim_unputcmdline(option()) }
}

/// # Safety
/// Arguments follow the C contract of `put_on_cmdline`.
#[unsafe(export_name = "put_on_cmdline")]
pub unsafe extern "C" fn c_put_on_cmdline(str_: *const u8, len: i32, redraw: bool) {
    unsafe { reovim_put_on_cmdline(str_, len, redraw, option()) }
}

/// # Safety
/// Arguments follow the C contract of `cmdline_paste_str`.
#[unsafe(export_name = "cmdline_paste_str")]
pub unsafe extern "C" fn c_cmdline_paste_str(s: *const u8, literally: bool) {
    unsafe { reovim_cmdline_paste_str(s, literally, option()) }
}

/// # Safety
/// Runs on the editor thread.
#[unsafe(export_name = "redrawcmdline")]
pub unsafe extern "C" fn c_redrawcmdline() {
    unsafe { reovim_redrawcmdline(option()) }
}

/// # Safety
/// Runs on the editor thread.
#[unsafe(export_name = "redrawcmd")]
pub unsafe extern "C" fn c_redrawcmd() {
    unsafe { reovim_redrawcmd(option()) }
}

/// # Safety
/// Runs on the editor thread.
#[unsafe(export_name = "compute_cmdrow")]
pub unsafe extern "C" fn c_compute_cmdrow() {
    unsafe { reovim_compute_cmdrow(option()) }
}

/// # Safety
/// Runs on the editor thread.
#[unsafe(export_name = "cursorcmd")]
pub unsafe extern "C" fn c_cursorcmd() {
    unsafe { reovim_cursorcmd(option()) }
}

/// # Safety
/// Runs on the editor thread.
#[unsafe(export_name = "gotocmdline")]
pub unsafe extern "C" fn c_gotocmdline(clr: bool) {
    unsafe { reovim_gotocmdline(clr, option()) }
}

/// # Safety
/// Arguments follow the C contract of `vim_strsave_fnameescape`.
#[unsafe(export_name = "vim_strsave_fnameescape")]
pub unsafe extern "C" fn c_vim_strsave_fnameescape(fname: *const u8, what: i32) -> *mut u8 {
    unsafe { reovim_vim_strsave_fnameescape(fname, what, option()) }
}

/// # Safety
/// Arguments follow the C contract of `escape_fname`.
#[unsafe(export_name = "escape_fname")]
pub unsafe extern "C" fn c_escape_fname(pp: *mut *mut u8) {
    unsafe { reovim_escape_fname(pp, option()) }
}

/// # Safety
/// Arguments follow the C contract of `tilde_replace`.
#[unsafe(export_name = "tilde_replace")]
pub unsafe extern "C" fn c_tilde_replace(orig_pat: *mut u8, num_files: i32, files: *mut *mut u8) {
    unsafe { reovim_tilde_replace(orig_pat, num_files, files, option()) }
}

/// # Safety
/// Runs on the editor thread.
#[unsafe(export_name = "get_cmdline_info")]
pub unsafe extern "C" fn c_get_cmdline_info() -> *mut c_void {
    unsafe { reovim_get_cmdline_info(&raw const reovim_command_boundary_host) }
}

/// # Safety
/// Runs on the editor thread.
#[unsafe(export_name = "get_cmdline_last_prompt_id")]
pub unsafe extern "C" fn c_get_cmdline_last_prompt_id() -> u32 {
    unsafe { reovim_get_cmdline_last_prompt_id(&raw const reovim_command_boundary_host) }
}

/// # Safety
/// Arguments follow the C contract of `f_getcmdcomplpat`.
#[unsafe(export_name = "f_getcmdcomplpat")]
pub unsafe extern "C" fn c_f_getcmdcomplpat(
    _argvars: *mut Value,
    rettv: *mut Value,
    _fptr: *mut c_void,
) {
    unsafe { reovim_f_getcmdcomplpat(rettv, &raw const reovim_command_boundary_host) }
}

/// # Safety
/// Arguments follow the C contract of `f_getcmdcompltype`.
#[unsafe(export_name = "f_getcmdcompltype")]
pub unsafe extern "C" fn c_f_getcmdcompltype(
    _argvars: *mut Value,
    rettv: *mut Value,
    _fptr: *mut c_void,
) {
    unsafe { reovim_f_getcmdcompltype(rettv, &raw const reovim_command_boundary_host) }
}

/// # Safety
/// Arguments follow the C contract of `f_getcmdline`.
#[unsafe(export_name = "f_getcmdline")]
pub unsafe extern "C" fn c_f_getcmdline(
    _argvars: *mut Value,
    rettv: *mut Value,
    _fptr: *mut c_void,
) {
    unsafe { reovim_f_getcmdline(rettv, &raw const reovim_command_boundary_host) }
}

/// # Safety
/// Arguments follow the C contract of `f_getcmdpos`.
#[unsafe(export_name = "f_getcmdpos")]
pub unsafe extern "C" fn c_f_getcmdpos(
    _argvars: *mut Value,
    rettv: *mut Value,
    _fptr: *mut c_void,
) {
    unsafe { reovim_f_getcmdpos(rettv, &raw const reovim_command_boundary_host) }
}

/// # Safety
/// Arguments follow the C contract of `f_getcmdprompt`.
#[unsafe(export_name = "f_getcmdprompt")]
pub unsafe extern "C" fn c_f_getcmdprompt(
    argvars: *mut Value,
    rettv: *mut Value,
    fptr: *mut c_void,
) {
    unsafe { reovim_f_getcmdprompt(argvars, rettv, fptr, option()) }
}

/// # Safety
/// Arguments follow the C contract of `f_getcmdscreenpos`.
#[unsafe(export_name = "f_getcmdscreenpos")]
pub unsafe extern "C" fn c_f_getcmdscreenpos(
    _argvars: *mut Value,
    rettv: *mut Value,
    _fptr: *mut c_void,
) {
    unsafe { reovim_f_getcmdscreenpos(rettv, &raw const reovim_command_boundary_host) }
}

/// # Safety
/// Arguments follow the C contract of `f_getcmdtype`.
#[unsafe(export_name = "f_getcmdtype")]
pub unsafe extern "C" fn c_f_getcmdtype(
    _argvars: *mut Value,
    rettv: *mut Value,
    _fptr: *mut c_void,
) {
    unsafe { reovim_f_getcmdtype(rettv, &raw const reovim_command_boundary_host) }
}

/// # Safety
/// Arguments follow the C contract of `f_setcmdline`.
#[unsafe(export_name = "f_setcmdline")]
pub unsafe extern "C" fn c_f_setcmdline(argvars: *mut Value, rettv: *mut Value, fptr: *mut c_void) {
    unsafe { reovim_f_setcmdline(argvars, rettv, fptr, option()) }
}

/// # Safety
/// Arguments follow the C contract of `f_setcmdpos`.
#[unsafe(export_name = "f_setcmdpos")]
pub unsafe extern "C" fn c_f_setcmdpos(argvars: *mut Value, rettv: *mut Value, fptr: *mut c_void) {
    unsafe { reovim_f_setcmdpos(argvars, rettv, fptr, option()) }
}

/// # Safety
/// Runs on the editor thread.
#[unsafe(export_name = "get_cmdline_firstc")]
pub unsafe extern "C" fn c_get_cmdline_firstc() -> i32 {
    unsafe { reovim_get_cmdline_firstc(&raw const reovim_command_boundary_host) }
}

/// # Safety
/// Arguments follow the C contract of `get_list_range`.
#[unsafe(export_name = "get_list_range")]
pub unsafe extern "C" fn c_get_list_range(
    str_: *mut *mut u8,
    num1: *mut i32,
    num2: *mut i32,
) -> i32 {
    unsafe { reovim_get_list_range(str_, num1, num2, option()) }
}

/// # Safety
/// Runs on the editor thread.
#[unsafe(export_name = "cmdline_init")]
pub unsafe extern "C" fn c_cmdline_init() {
    unsafe { reovim_cmdline_init(&raw const reovim_command_boundary_host) }
}

/// # Safety
/// Arguments follow the C contract of `did_set_cedit`.
#[unsafe(export_name = "did_set_cedit")]
pub unsafe extern "C" fn c_did_set_cedit(args: *mut OptionSet) -> *const u8 {
    unsafe { crate::options::reovim_did_set_cedit(args, option()) }
}

/// # Safety
/// Runs on the editor thread.
#[unsafe(export_name = "is_in_cmdwin")]
pub unsafe extern "C" fn c_is_in_cmdwin() -> bool {
    unsafe { reovim_is_in_cmdwin(&raw const reovim_command_boundary_host) }
}

/// # Safety
/// Arguments follow the C contract of `script_get`.
#[unsafe(export_name = "script_get")]
pub unsafe extern "C" fn c_script_get(eap: *mut c_void, lenp: *mut usize) -> *mut u8 {
    unsafe { reovim_script_get(eap, lenp, option()) }
}

/// # Safety
/// Arguments follow the C contract of `get_user_input`.
#[unsafe(export_name = "get_user_input")]
pub unsafe extern "C" fn c_get_user_input(
    argvars: *const Value,
    rettv: *mut Value,
    inputdialog: bool,
    secret: bool,
) {
    unsafe { reovim_get_user_input(argvars, rettv, inputdialog, secret, option()) }
}

/// # Safety
/// Arguments follow the C contract of `f_wildtrigger`.
#[unsafe(export_name = "f_wildtrigger")]
pub unsafe extern "C" fn c_f_wildtrigger(
    argvars: *mut Value,
    rettv: *mut Value,
    fptr: *mut c_void,
) {
    unsafe { reovim_f_wildtrigger(argvars, rettv, fptr, option()) }
}

// Host helper accessors previously defined in `ex_getln.c` (referenced by `reovim_option_host`).

/// # Safety
/// Returns the static `CmdlineInfo` storage.
#[unsafe(export_name = "reovim_cmdline_current")]
pub unsafe extern "C" fn c_reovim_cmdline_current() -> *mut c_void {
    (&raw mut CCLINE).cast()
}

/// # Safety
/// Returns the static `new_cmdpos` slot.
#[unsafe(export_name = "reovim_cmdline_new_position")]
pub unsafe extern "C" fn c_reovim_cmdline_new_position() -> *mut i32 {
    &raw mut NEW_CMDPOS
}

/// # Safety
/// Emits a `cmdline_special_char` UI event.
#[unsafe(export_name = "reovim_cmdline_special_ui")]
pub unsafe extern "C" fn c_reovim_cmdline_special_ui(character: i32, shift: bool, level: i32) {
    let mut text = [character as u8, 0u8];
    let s = ApiString {
        data: text.as_mut_ptr(),
        size: usize::from(text[0] != 0),
    };
    unsafe { ui_call_cmdline_special_char(s, shift, i64::from(level)) }
}

/// # Safety
/// Returns the static `cedit_key` slot.
#[unsafe(export_name = "reovim_cmdline_edit_key")]
pub unsafe extern "C" fn c_reovim_cmdline_edit_key() -> *mut i32 {
    &raw mut CEDIT_KEY
}

/// # Safety
/// Initializes `exarg_T` storage at `command` with `line1 = 1`, `line2 = 1`, `cmd = text`, `addr_type = ADDR_LINES`.
#[unsafe(export_name = "reovim_search_parse_initialize")]
pub unsafe extern "C" fn c_reovim_search_parse_initialize(command: *mut c_void, text: *mut u8) {
    unsafe {
        let base = command.cast::<u8>();
        ptr::write_bytes(base, 0, EXARG_SIZE);
        base.add(EXARG_LINE1_OFFSET).cast::<i32>().write(1);
        base.add(EXARG_LINE2_OFFSET).cast::<i32>().write(1);
        base.add(EXARG_CMD_OFFSET).cast::<*mut u8>().write(text);
        base.add(EXARG_ADDR_TYPE_OFFSET)
            .cast::<i32>()
            .write(ADDR_LINES);
    }
}

/// # Safety
/// Forwards to `parse_command_modifiers`.
#[unsafe(export_name = "reovim_search_parse_modifiers")]
pub unsafe extern "C" fn c_reovim_search_parse_modifiers(
    command: *mut c_void,
    error: *mut *const u8,
    modifiers: *mut c_void,
    skip: bool,
) -> i32 {
    unsafe { parse_command_modifiers(command, error, modifiers, skip) }
}

/// # Safety
/// Forwards to `parse_cmd_address`.
#[unsafe(export_name = "reovim_search_parse_address")]
pub unsafe extern "C" fn c_reovim_search_parse_address(
    command: *mut c_void,
    error: *mut *const u8,
    silent: bool,
) -> i32 {
    unsafe { parse_cmd_address(command, error, silent) }
}

/// # Safety
/// Returns the static `incsearch_state_T` field offset table.
#[unsafe(export_name = "reovim_search_incstate_fields")]
pub unsafe extern "C" fn c_reovim_search_incstate_fields() -> *const usize {
    SEARCH_INCSTATE_FIELDS.as_ptr()
}

/// # Safety
/// Returns the static `win_T`/`viewstate_T` field offset table.
#[unsafe(export_name = "reovim_search_view_fields")]
pub unsafe extern "C" fn c_reovim_search_view_fields() -> *const usize {
    SEARCH_VIEW_FIELDS.as_ptr()
}

/// # Safety
/// Returns the static `CommandLineState` field offset table.
#[unsafe(export_name = "reovim_command_state_fields")]
pub unsafe extern "C" fn c_reovim_command_state_fields() -> *const usize {
    COMMAND_STATE_FIELDS.as_ptr()
}

/// # Safety
/// Returns the static `CpUndoInfo` field offset/size table.
#[unsafe(export_name = "reovim_preview_undo_fields")]
pub unsafe extern "C" fn c_reovim_preview_undo_fields() -> *const usize {
    PREVIEW_UNDO_FIELDS.as_ptr()
}

/// # Safety
/// Returns the static `cmdpreview_bufnr` slot.
#[unsafe(export_name = "reovim_cmdpreview_buffer_number")]
pub unsafe extern "C" fn c_reovim_cmdpreview_buffer_number() -> *mut i32 {
    &raw mut CMDPREVIEW_BUFNR
}

/// # Safety
/// Returns the static `CpInfo`/`CpBufInfo`/`CpWinInfo` layout table.
#[unsafe(export_name = "reovim_cmdpreview_state_layout")]
pub unsafe extern "C" fn c_reovim_cmdpreview_state_layout() -> *const usize {
    CMDPREVIEW_STATE_LAYOUT.as_ptr()
}

/// # Safety
/// Returns the current `cmdpreview_ns` value.
#[unsafe(export_name = "reovim_cmdpreview_namespace")]
pub unsafe extern "C" fn c_reovim_cmdpreview_namespace() -> i32 {
    unsafe { CMDPREVIEW_NS }
}

/// # Safety
/// Returns the static preview dispatch layout table.
#[unsafe(export_name = "reovim_cmdpreview_dispatch_layout")]
pub unsafe extern "C" fn c_reovim_cmdpreview_dispatch_layout() -> *const usize {
    CMDPREVIEW_DISPATCH_LAYOUT.as_ptr()
}

/// # Safety
/// Returns the static `cmdpreview_ns` slot.
#[unsafe(export_name = "reovim_cmdpreview_namespace_slot")]
pub unsafe extern "C" fn c_reovim_cmdpreview_namespace_slot() -> *mut i32 {
    &raw mut CMDPREVIEW_NS
}

/// # Safety
/// Returns the static `last_prompt_id` slot.
#[unsafe(export_name = "reovim_cmdline_prompt_sequence")]
pub unsafe extern "C" fn c_reovim_cmdline_prompt_sequence() -> *mut u32 {
    &raw mut LAST_PROMPT_ID
}

/// # Safety
/// Returns the static `cmdline_block` array slot.
#[unsafe(export_name = "reovim_cmdline_block")]
pub unsafe extern "C" fn c_reovim_cmdline_block() -> *mut ApiArray {
    &raw mut CMDLINE_BLOCK
}

/// # Safety
/// Returns the static previous-prompt slot for cmdline coloring.
#[unsafe(export_name = "reovim_cmdline_color_previous_prompt")]
pub unsafe extern "C" fn c_reovim_cmdline_color_previous_prompt() -> *mut u32 {
    &raw mut COLOR_PREVIOUS_PROMPT
}

/// # Safety
/// Returns the static previous-errors slot for cmdline coloring.
#[unsafe(export_name = "reovim_cmdline_color_previous_errors")]
pub unsafe extern "C" fn c_reovim_cmdline_color_previous_errors() -> *mut i32 {
    &raw mut COLOR_PREVIOUS_ERRORS
}

/// # Safety
/// Returns the static `getln_interrupted_highlight` flag slot.
#[unsafe(export_name = "reovim_cmdline_color_interrupted")]
pub unsafe extern "C" fn c_reovim_cmdline_color_interrupted() -> *mut bool {
    &raw mut GETLN_INTERRUPTED_HIGHLIGHT
}

/// # Safety
/// Returns `MAX_CB_ERRORS`.
#[unsafe(export_name = "reovim_cmdline_color_error_limit")]
pub unsafe extern "C" fn c_reovim_cmdline_color_error_limit() -> i32 {
    MAX_CB_ERRORS
}

/// # Safety
/// Returns the static execute layout table.
#[unsafe(export_name = "reovim_cmdline_execute_layout")]
pub unsafe extern "C" fn c_reovim_cmdline_execute_layout() -> *const usize {
    CMDLINE_EXECUTE_LAYOUT.as_ptr()
}

/// # Safety
/// Runs `do_cmdline(NULL, getcmdkeycmd, NULL, DOCMD_NOWAIT)`.
#[unsafe(export_name = "reovim_cmdline_execute_command")]
pub unsafe extern "C" fn c_reovim_cmdline_execute_command() {
    unsafe {
        do_cmdline(
            ptr::null_mut(),
            Some(mem::transmute::<
                unsafe extern "C" fn(i32, *mut c_void, i32, bool) -> *mut u8,
                unsafe extern "C-unwind" fn(i32, *mut c_void, i32, bool) -> *mut u8,
            >(getcmdkeycmd)),
            ptr::null_mut(),
            DOCMD_NOWAIT,
        );
    }
}

/// # Safety
/// Initializes `incsearch_state_T` at `search`.
#[unsafe(export_name = "reovim_cmdline_init_search")]
pub unsafe extern "C" fn c_reovim_cmdline_init_search(search: *mut c_void) {
    unsafe { reovim_init_incsearch_state(search, &raw const reovim_command_boundary_host) }
}

/// # Safety
/// Sets `v:char` to `key` and triggers `EVENT_CMDLINELEAVEPRE`.
#[unsafe(export_name = "reovim_cmdline_leave_pre")]
pub unsafe extern "C" fn c_reovim_cmdline_leave_pre(key: i32, kind: i32) {
    unsafe {
        set_vim_var_char(key);
        reovim_trigger_cmd_autocmd(
            kind,
            EVENT_CMDLINELEAVEPRE,
            &raw const reovim_command_boundary_host,
        );
    }
}

/// # Safety
/// Returns the static `cmdline_level` slot.
#[unsafe(export_name = "reovim_cmdline_level")]
pub unsafe extern "C" fn c_reovim_cmdline_level() -> *mut i32 {
    &raw mut CMDLINE_LEVEL
}

/// # Safety
/// Returns the static enter layout table.
#[unsafe(export_name = "reovim_cmdline_enter_layout")]
pub unsafe extern "C" fn c_reovim_cmdline_enter_layout() -> *const usize {
    CMDLINE_ENTER_LAYOUT.as_ptr()
}

/// # Safety
/// Installs `command_line_check`/`command_line_execute` into `CommandLineState::state` and enters the state loop.
#[unsafe(export_name = "reovim_cmdline_state_enter")]
pub unsafe extern "C" fn c_reovim_cmdline_state_enter(state: *mut c_void) {
    unsafe {
        let vim_state = state.cast::<VimState>();
        (*vim_state).check = command_line_check;
        (*vim_state).execute = command_line_execute;
        state_enter(state.cast());
    }
}

/// # Safety
/// Forwards to `ui_ext_cmdline_hide`.
#[unsafe(export_name = "reovim_cmdline_ui_hide")]
pub unsafe extern "C" fn c_reovim_cmdline_ui_hide(abort: bool) {
    unsafe { reovim_ui_ext_cmdline_hide(abort, &raw const reovim_command_boundary_host) }
}

/// # Safety
/// Triggers `EVENT_CMDWINENTER` or `EVENT_CMDWINLEAVE`.
#[unsafe(export_name = "reovim_cmdwin_trigger_event")]
pub unsafe extern "C" fn c_reovim_cmdwin_trigger_event(kind: i32, enter: bool) {
    unsafe {
        reovim_trigger_cmd_autocmd(
            kind,
            if enter {
                EVENT_CMDWINENTER
            } else {
                EVENT_CMDWINLEAVE
            },
            &raw const reovim_command_boundary_host,
        );
    }
}

/// # Safety
/// Returns the static `E199` error string.
#[unsafe(export_name = "reovim_option_private_cmdwin_changed_error")]
pub unsafe extern "C" fn c_reovim_option_private_cmdwin_changed_error() -> *const u8 {
    c"E199: Active window or buffer changed or deleted"
        .as_ptr()
        .cast()
}
