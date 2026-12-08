//! Retired `ex_getln.c` (REOVIM_RUST_CORE): all global C entry points, layout/state
//! accessors, file-scope statics, static callbacks, and `reovim_command_boundary_host`
//! now live here.
#![allow(non_upper_case_globals, non_snake_case)]

pub use super::boundary::{
    reovim_cmdpreview_get_bufnr as c_cmdpreview_get_bufnr,
    reovim_cmdpreview_get_ns as c_cmdpreview_get_ns,
    reovim_get_text_locked_msg as c_get_text_locked_msg,
    reovim_text_locked_msg as c_text_locked_msg,
    reovim_ui_ext_cmdline_block_leave as c_ui_ext_cmdline_block_leave,
};
use super::{
    boundary::{
        reovim_f_getcmdcomplpat, reovim_f_getcmdcompltype, reovim_f_getcmdline, reovim_f_getcmdpos,
        reovim_f_getcmdscreenpos, reovim_f_getcmdtype, reovim_getcmdline,
        reovim_trigger_cmd_autocmd,
    },
    reovim_command_line_check, reovim_command_line_execute, reovim_f_getcmdprompt,
    reovim_f_setcmdline, reovim_f_setcmdpos, reovim_f_wildtrigger,
};
pub use super::{
    reovim_allbuf_locked as c_allbuf_locked, reovim_curbuf_locked as c_curbuf_locked,
    reovim_get_user_input as c_get_user_input, reovim_getcmdline_prompt as c_getcmdline_prompt,
    reovim_getexline as c_getexline, reovim_gotocmdline as c_gotocmdline,
    reovim_script_get as c_script_get, reovim_text_locked as c_text_locked,
    reovim_text_or_buf_locked as c_text_or_buf_locked,
    reovim_ui_ext_cmdline_block_append as c_ui_ext_cmdline_block_append,
};
pub use crate::options::reovim_did_set_cedit as did_set_cedit;
use crate::value::abi_types::EvalFuncData as Data;
use crate::{
    decoration::{ApiArray, ApiString},
    value::Value,
};
use core::{
    cell::{Cell, UnsafeCell},
    ffi::c_void,
    ptr,
};

use crate::upcalls_l4_eval::reovim_upcall_l4e_do_cmdline as do_cmdline;
use crate::upcalls_l4_eval::reovim_upcall_l4e_x_set_vim_var_char as set_vim_var_char;
use crate::upcalls_l5_input::reovim_upcall_l5i_buf_getcmdkeycmd as getcmdkeycmd;
use crate::upcalls_l5_input::reovim_upcall_l5i_st_enter as state_enter;
use crate::upcalls_l6_ui::{
    reovim_upcall_l6u_c_cmdline_special_char as ui_call_cmdline_special_char,
    reovim_upcall_l6u_has as ui_has,
};

// Verified C struct sizes, offsets, and enum constants (probed against Neovim headers).
const CMDLINE_INFO_SIZE: usize = 184;
pub(super) const EXPAND_SIZE: usize = 392;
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
pub(super) const K_OPT_WOP_FLAG_PUM: u32 = 4;

#[repr(C, align(8))]
pub(super) struct CmdlineStorage([u8; CMDLINE_INFO_SIZE]);

#[repr(C)]
struct VimState {
    check: unsafe extern "C" fn(*mut c_void) -> i32,
    execute: unsafe extern "C" fn(*mut c_void, i32) -> i32,
}

// Editor-thread statics of retired `ex_getln.c`.
struct ExGetlnState {
    last_prompt_id: Cell<u32>,
    ccline: UnsafeCell<CmdlineStorage>,
    new_cmdpos: Cell<i32>,
    cmdline_block: UnsafeCell<ApiArray>,
    getln_interrupted_highlight: Cell<bool>,
    cedit_key: Cell<i32>,
    cmdpreview_bufnr: Cell<i32>,
    cmdpreview_ns: Cell<i32>,
}

thread_local! {
    static EX_GETLN_STATE: ExGetlnState = const {
        ExGetlnState {
            last_prompt_id: Cell::new(0),
            ccline: UnsafeCell::new(CmdlineStorage([0; CMDLINE_INFO_SIZE])),
            new_cmdpos: Cell::new(0),
            cmdline_block: UnsafeCell::new(ApiArray {
                size: 0,
                capacity: 0,
                items: ptr::null_mut(),
            }),
            getln_interrupted_highlight: Cell::new(false),
            cedit_key: Cell::new(-1),
            cmdpreview_bufnr: Cell::new(0),
            cmdpreview_ns: Cell::new(0),
        }
    };
}

#[inline]
pub(super) fn last_prompt_id() -> u32 {
    EX_GETLN_STATE.with(|s| s.last_prompt_id.get())
}

#[inline]
pub(super) fn cmdpreview_bufnr() -> i32 {
    EX_GETLN_STATE.with(|s| s.cmdpreview_bufnr.get())
}

#[inline]
pub(super) fn cmdpreview_ns() -> i32 {
    EX_GETLN_STATE.with(|s| s.cmdpreview_ns.get())
}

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
pub(super) unsafe extern "C" fn reovim_command_popup_ui() -> bool {
    // SAFETY: Caller runs on the editor thread where UI capabilities are initialized.
    unsafe { ui_has(K_UI_POPUPMENU) }
}

use reovim_command_line_check as command_line_check;

use reovim_command_line_execute as command_line_execute;

// Public C entry points of retired `ex_getln.c`.

pub extern "C" fn c_getcmdline(firstc: i32, count: i32, indent: i32, _do_concat: bool) -> *mut u8 {
    reovim_getcmdline(firstc, count, indent)
}

/// # Safety
/// Arguments follow the C contract of `f_getcmdcomplpat`.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn f_getcmdcomplpat(_argvars: *mut Value, rettv: *mut Value, _fptr: Data) {
    // SAFETY: Caller passes a valid return `Value` pointer from the Vimscript evaluator.
    unsafe { reovim_f_getcmdcomplpat(rettv) }
}

/// # Safety
/// Arguments follow the C contract of `f_getcmdcompltype`.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn f_getcmdcompltype(_argvars: *mut Value, rettv: *mut Value, _fptr: Data) {
    // SAFETY: Caller passes a valid return `Value` pointer from the Vimscript evaluator.
    unsafe { reovim_f_getcmdcompltype(rettv) }
}

/// # Safety
/// Arguments follow the C contract of `f_getcmdline`.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn f_getcmdline(_argvars: *mut Value, rettv: *mut Value, _fptr: Data) {
    // SAFETY: Caller passes a valid return `Value` pointer from the Vimscript evaluator.
    unsafe { reovim_f_getcmdline(rettv) }
}

/// # Safety
/// Arguments follow the C contract of `f_getcmdpos`.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn f_getcmdpos(_argvars: *mut Value, rettv: *mut Value, _fptr: Data) {
    // SAFETY: Caller passes a valid return `Value` pointer from the Vimscript evaluator.
    unsafe { reovim_f_getcmdpos(rettv) }
}

/// # Safety
/// Arguments follow the C contract of `f_getcmdprompt`.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn f_getcmdprompt(argvars: *mut Value, rettv: *mut Value, fptr: Data) {
    // SAFETY: Caller passes valid evaluator argument and return value pointers.
    unsafe { reovim_f_getcmdprompt(argvars, rettv, fptr.null.cast_mut()) }
}

/// # Safety
/// Arguments follow the C contract of `f_getcmdscreenpos`.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn f_getcmdscreenpos(_argvars: *mut Value, rettv: *mut Value, _fptr: Data) {
    // SAFETY: Caller passes a valid return `Value` pointer from the Vimscript evaluator.
    unsafe { reovim_f_getcmdscreenpos(rettv) }
}

/// # Safety
/// Arguments follow the C contract of `f_getcmdtype`.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn f_getcmdtype(_argvars: *mut Value, rettv: *mut Value, _fptr: Data) {
    // SAFETY: Caller passes a valid return `Value` pointer from the Vimscript evaluator.
    unsafe { reovim_f_getcmdtype(rettv) }
}

/// # Safety
/// Arguments follow the C contract of `f_setcmdline`.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn f_setcmdline(argvars: *mut Value, rettv: *mut Value, fptr: Data) {
    // SAFETY: Caller passes valid evaluator argument and return value pointers.
    unsafe { reovim_f_setcmdline(argvars, rettv, fptr.null.cast_mut()) }
}

/// # Safety
/// Arguments follow the C contract of `f_setcmdpos`.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn f_setcmdpos(argvars: *mut Value, rettv: *mut Value, fptr: Data) {
    // SAFETY: Caller passes valid evaluator argument and return value pointers.
    unsafe { reovim_f_setcmdpos(argvars, rettv, fptr.null.cast_mut()) }
}

/// # Safety
/// Arguments follow the C contract of `f_wildtrigger`.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn f_wildtrigger(argvars: *mut Value, rettv: *mut Value, fptr: Data) {
    // SAFETY: Caller passes valid evaluator argument and return value pointers.
    unsafe { reovim_f_wildtrigger(argvars, rettv, fptr.null.cast_mut()) }
}

// Host helper accessors previously defined in `ex_getln.c` (referenced by `reovim_option_host`).

/// Returns the editor-thread `CmdlineInfo` storage pointer.
pub fn c_reovim_cmdline_current() -> *mut c_void {
    EX_GETLN_STATE.with(|s| s.ccline.get().cast())
}

/// Returns the editor-thread `new_cmdpos` slot pointer.
pub fn c_reovim_cmdline_new_position() -> *mut i32 {
    EX_GETLN_STATE.with(|s| s.new_cmdpos.as_ptr())
}

/// Emits a `cmdline_special_char` UI event.
pub fn c_reovim_cmdline_special_ui(character: i32, shift: bool, level: i32) {
    let mut text = [character as u8, 0u8];
    let s = ApiString {
        data: text.as_mut_ptr(),
        size: usize::from(text[0] != 0),
    };
    // SAFETY: `text` is a stack buffer valid for the duration of the UI call.
    unsafe { ui_call_cmdline_special_char(s, shift, i64::from(level)) }
}

/// Returns the editor-thread `cedit_key` slot pointer.
pub fn c_reovim_cmdline_edit_key() -> *mut i32 {
    EX_GETLN_STATE.with(|s| s.cedit_key.as_ptr())
}

/// # Safety
/// Initializes `exarg_T` storage at `command` with `line1 = 1`, `line2 = 1`, `cmd = text`, `addr_type = ADDR_LINES`.
pub unsafe extern "C" fn c_reovim_search_parse_initialize(command: *mut c_void, text: *mut u8) {
    // SAFETY: Caller passes writable `exarg_T` storage of at least `EXARG_SIZE` bytes.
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

/// Returns the static `incsearch_state_T` field offset table.
pub fn c_reovim_search_incstate_fields() -> *const usize {
    SEARCH_INCSTATE_FIELDS.as_ptr()
}

/// Returns the static `win_T`/`viewstate_T` field offset table.
pub fn c_reovim_search_view_fields() -> *const usize {
    SEARCH_VIEW_FIELDS.as_ptr()
}

/// Returns the static `CommandLineState` field offset table.
pub fn c_reovim_command_state_fields() -> *const usize {
    COMMAND_STATE_FIELDS.as_ptr()
}

/// Returns the static `CpUndoInfo` field offset/size table.
pub fn c_reovim_preview_undo_fields() -> *const usize {
    PREVIEW_UNDO_FIELDS.as_ptr()
}

/// Returns the editor-thread `cmdpreview_bufnr` slot pointer.
pub fn c_reovim_cmdpreview_buffer_number() -> *mut i32 {
    EX_GETLN_STATE.with(|s| s.cmdpreview_bufnr.as_ptr())
}

/// Returns the static `CpInfo`/`CpBufInfo`/`CpWinInfo` layout table.
pub fn c_reovim_cmdpreview_state_layout() -> *const usize {
    CMDPREVIEW_STATE_LAYOUT.as_ptr()
}

/// Returns the current `cmdpreview_ns` value.
pub fn c_reovim_cmdpreview_namespace() -> i32 {
    cmdpreview_ns()
}

/// Returns the static preview dispatch layout table.
pub fn c_reovim_cmdpreview_dispatch_layout() -> *const usize {
    CMDPREVIEW_DISPATCH_LAYOUT.as_ptr()
}

/// Returns the editor-thread `cmdpreview_ns` slot pointer.
pub fn c_reovim_cmdpreview_namespace_slot() -> *mut i32 {
    EX_GETLN_STATE.with(|s| s.cmdpreview_ns.as_ptr())
}

/// Returns the editor-thread `last_prompt_id` slot pointer.
pub fn c_reovim_cmdline_prompt_sequence() -> *mut u32 {
    EX_GETLN_STATE.with(|s| s.last_prompt_id.as_ptr())
}

/// Returns the editor-thread `cmdline_block` array slot pointer.
pub fn c_reovim_cmdline_block() -> *mut ApiArray {
    EX_GETLN_STATE.with(|s| s.cmdline_block.get())
}

/// Returns the editor-thread `getln_interrupted_highlight` flag slot pointer.
pub fn c_reovim_cmdline_color_interrupted() -> *mut bool {
    EX_GETLN_STATE.with(|s| s.getln_interrupted_highlight.as_ptr())
}

/// Returns the static execute layout table.
pub fn c_reovim_cmdline_execute_layout() -> *const usize {
    CMDLINE_EXECUTE_LAYOUT.as_ptr()
}

/// Runs `do_cmdline(NULL, getcmdkeycmd, NULL, DOCMD_NOWAIT)`.
pub fn c_reovim_cmdline_execute_command() {
    // SAFETY: Runs on the editor thread with valid cmdline state.
    unsafe {
        do_cmdline(
            ptr::null_mut(),
            Some(getcmdkeycmd),
            ptr::null_mut(),
            DOCMD_NOWAIT,
        );
    }
}

/// Sets `v:char` to `key` and triggers `EVENT_CMDLINELEAVEPRE`.
pub fn c_reovim_cmdline_leave_pre(key: i32, kind: i32) {
    // SAFETY: Runs on the editor thread where Vim vars and autocmds are initialized.
    unsafe {
        set_vim_var_char(key);
    }
    reovim_trigger_cmd_autocmd(kind, EVENT_CMDLINELEAVEPRE);
}

/// Returns the static enter layout table.
pub fn c_reovim_cmdline_enter_layout() -> *const usize {
    CMDLINE_ENTER_LAYOUT.as_ptr()
}

/// # Safety
/// Installs `command_line_check`/`command_line_execute` into `CommandLineState::state` and enters the state loop.
pub unsafe extern "C" fn c_reovim_cmdline_state_enter(state: *mut c_void) {
    // SAFETY: Caller passes a valid `CommandLineState` pointer whose prefix is `VimState`.
    unsafe {
        let vim_state = state.cast::<VimState>();
        (*vim_state).check = command_line_check;
        (*vim_state).execute = command_line_execute;
        state_enter(state.cast());
    }
}

/// Triggers `EVENT_CMDWINENTER` or `EVENT_CMDWINLEAVE`.
pub fn c_reovim_cmdwin_trigger_event(kind: i32, enter: bool) {
    reovim_trigger_cmd_autocmd(
        kind,
        if enter {
            EVENT_CMDWINENTER
        } else {
            EVENT_CMDWINLEAVE
        },
    );
}

#[cfg(test)]
mod state_tests {
    use super::*;

    #[test]
    fn ex_getln_thread_local_defaults_and_tables_are_valid() {
        assert_eq!(last_prompt_id(), 0);
        assert_eq!(cmdpreview_bufnr(), 0);
        assert_eq!(cmdpreview_ns(), 0);
        assert_eq!(c_reovim_cmdpreview_namespace(), 0);
        assert!(!c_reovim_cmdline_current().is_null());
        assert!(!c_reovim_cmdline_edit_key().is_null());
        assert!(!c_reovim_cmdline_block().is_null());
        assert!(!c_reovim_search_incstate_fields().is_null());
        assert!(!c_reovim_cmdline_enter_layout().is_null());
    }
}
