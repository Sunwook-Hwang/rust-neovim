//! Retired `quickfix.c` (REOVIM_RUST_CORE): its 40 C entry points, file-scope state,
//! and static C callback shims.
#![allow(non_upper_case_globals, non_snake_case)]

use super::{
    Delete, Host, Stack, command, control, display, help, intake, jump, lifecycle, make,
    navigation, open, parser::Format, vimgrep, window_state,
};
use crate::{
    command::ranges::Exarg,
    decoration::ApiString,
    extmark::native::extmark_splice,
    filesystem::reovim_os_fileinfo_link,
    garray::GArray,
    message::reovim_internal_error,
    options::OptionHost,
    startup::globals_retired,
    storage::{
        buffer,
        buffer_retired::reovim_storage_buffer_host as storage_buffer_host_raw,
        memline::{self, native::REOVIM_MEMLINE_HOST},
    },
    value::{
        Callback, Dict, List as Values, Value,
        expression::{EvalFuncData, ExpressionHost},
        operators::retired::get_region_bytecount as operators_get_region_bytecount,
        typval_retired::reovim_dictionary_number_buffer as dict_num_buf,
        window::{WindowHost, eval_retired::REOVIM_WINDOW_HOST},
    },
};
use core::{
    ffi::c_void,
    mem::{MaybeUninit, size_of},
    ptr,
};

pub(super) use crate::arglist::retired::get_arglist_exp;
pub(super) use crate::autocmd::retired::{
    reovim_autocmd_context_host, reovim_autocmd_dispatch_host,
};
pub(super) use crate::command::ex_cmds_retired::{
    reovim_buffer_command_host, reovim_file_edit_host, reovim_shell_controller_host,
    retired_check_secure as check_secure,
};
pub(super) use crate::command::ex_docmd_retired::{reovim_directory_host, reovim_ex_lookup_host};
pub(super) use crate::command::help::retired::reovim_help_host;
pub(super) use crate::cursor::retired::entry_coladvance as coladvance;
pub(super) use crate::decoration_provider::reovim_message_core_host;
pub(super) use crate::ex_eval::retired::reovim_ex_cleanup_host;
pub(super) use crate::fileio::retired::c_shorten_buf_fname as shorten_buf_fname;
pub(super) use crate::filesystem::descriptors::os_open_stdin_fd;
pub(super) use crate::input::edit::retired::reovim_insert_motion_host;
pub(super) use crate::regex::reovim_regex_boundary_host;
pub(super) use crate::screen::retired::{redraw_buf_later, redraw_curbuf_later};
pub(super) use crate::search::patterns::retired::{reovim_search_host, reovim_search_state_host};
pub(super) use crate::storage::undo::retired::entry_u_clearallandblockfree as u_clearallandblockfree;
pub(super) use crate::value::expression::evaluator::vars::retired::{
    entry_set_internal_string_var as set_internal_string_var, reovim_evaluator_host,
};
pub(super) use crate::value::expression::text::retired::reovim_text_host;
pub(super) use crate::value::mbyte::retired::reovim_mbyte_host;
pub(super) use crate::value::typval_retired::{
    entry_tv_get_string_chk as tv_get_string_chk, reovim_value_host,
};
pub(super) use crate::value::window::retired::check_lnums;

#[inline]
pub(super) unsafe fn internal_error(where_: *const u8) {
    unsafe { reovim_internal_error(where_, &raw const reovim_message_core_host) }
}
#[inline]
pub(super) unsafe fn get_region_bytecount(
    buf: *mut c_void,
    start_row: i32,
    end_row: i32,
    start_col: i32,
    end_col: i32,
) -> isize {
    unsafe { operators_get_region_bytecount(buf, start_row, end_row, start_col, end_col) as isize }
}

#[inline]
pub(super) fn storage_buffer_host() -> *const buffer::Host {
    (&raw const storage_buffer_host_raw).cast()
}
#[inline]
pub(super) fn option_host() -> &'static OptionHost {
    unsafe { &reovim_option_host }
}
#[inline]
pub(super) fn memline_host() -> &'static memline::Host {
    &REOVIM_MEMLINE_HOST.0
}
#[inline]
pub(super) fn window_host() -> &'static WindowHost {
    &REOVIM_WINDOW_HOST.0
}
#[inline]
pub(super) fn expression_host() -> &'static ExpressionHost {
    unsafe { &reovim_expression_host }
}

macro_rules! global_ptr {
    ($fn_name:ident, $sym:ident, $ty:ty) => {
        #[inline]
        pub(super) fn $fn_name() -> *mut $ty {
            (&raw mut globals_retired::$sym).cast()
        }
    };
}
global_ptr!(iobuff_ptr, IObuff, u8);
global_ptr!(key_typed_ptr, KeyTyped, bool);
global_ptr!(got_int_ptr, got_int, bool);
global_ptr!(textlock_ptr, textlock, i32);
global_ptr!(p_efm_ptr, p_efm, *mut u8);
global_ptr!(p_qftf_ptr, p_qftf, *mut u8);
global_ptr!(p_swb_ptr, p_swb, *mut u8);
global_ptr!(swb_flags_ptr, swb_flags, u32);
global_ptr!(p_hh_ptr, p_hh, i64);
global_ptr!(fdo_flags_ptr, fdo_flags, u32);
global_ptr!(must_redraw_ptr, must_redraw, i32);
global_ptr!(p_ef_ptr, p_ef, *mut u8);
global_ptr!(p_menc_ptr, p_menc, *mut u8);
global_ptr!(p_shq_ptr, p_shq, *mut u8);
global_ptr!(p_sp_ptr, p_sp, *mut u8);
global_ptr!(p_mef_ptr, p_mef, *mut u8);
global_ptr!(p_gp_ptr, p_gp, *mut u8);
global_ptr!(p_gefm_ptr, p_gefm, *mut u8);
global_ptr!(p_cpo_ptr, p_cpo, *mut u8);
global_ptr!(p_mls_ptr, p_mls, i64);
global_ptr!(p_ic_ptr, p_ic, i32);

#[inline]
pub(super) fn dict_number_buffer_ptr() -> *mut u8 {
    (&raw mut dict_num_buf).cast()
}

#[allow(clashing_extern_declarations)]
unsafe extern "C" {
    static reovim_expression_host: ExpressionHost;
    static reovim_option_host: OptionHost;
    fn set_option_value_give_err(index: i32, value: OptVal, flags: i32);
    #[cfg(target_os = "macos")]
    fn __error() -> *mut i32;
    #[cfg(not(target_os = "macos"))]
    fn __errno_location() -> *mut i32;
    pub(super) fn fgets(buf: *mut u8, size: i32, file: *mut c_void) -> *mut u8;
    pub(super) fn fclose(file: *mut c_void) -> i32;
    pub(super) fn fdopen(fd: i32, mode: *const u8) -> *mut c_void;
    pub(super) fn ferror(file: *mut c_void) -> i32;
}

#[allow(clashing_extern_declarations)]
unsafe extern "C-unwind" {
    pub(super) fn eval_expr(arg: *mut u8, eap: *mut Exarg) -> *mut Value;
}

pub(super) const IOSIZE: usize = 1025;
const OPT_VAL_STRING: i32 = 2;
pub(super) const OPT_LOCAL: i32 = 2;
const K_OPT_FILETYPE: i32 = 97;
const EVENT_BUFREADPOST: i32 = 13;
const EVENT_BUFWINENTER: i32 = 16;
const K_EXTMARK_NO_UNDO: i32 = 2;

#[repr(C)]
struct OptVal {
    kind: i32,
    data: ApiString,
}
const _: () = assert!(size_of::<OptVal>() == 24);

// File-scope state owned by the retired `quickfix.c`.
static mut ql_info_actual: MaybeUninit<Stack> = MaybeUninit::zeroed();
static mut ql_info: *mut Stack = ptr::null_mut();
static mut last_qf_id: u32 = 0;
static mut quickfix_busy: i32 = 0;
static mut qf_delq_head: *mut Delete = ptr::null_mut();
pub(super) static mut fmt_start: *mut Format = ptr::null_mut();
pub(super) static mut qf_last_bufname: *mut u8 = ptr::null_mut();
pub(super) static mut qf_last_bufref: MaybeUninit<buffer::Reference> = MaybeUninit::zeroed();
pub(super) static mut reovim_qf_format_cache: *mut Format = ptr::null_mut();
pub(super) static mut reovim_qf_last_format: *mut u8 = ptr::null_mut();
pub(super) static mut reovim_qf_buffer_error_seen: bool = false;
pub(super) static mut qftf_cb: MaybeUninit<Callback> = MaybeUninit::zeroed();
pub(super) static mut qfga: MaybeUninit<GArray> = MaybeUninit::zeroed();
pub(super) static mut reovim_qf_render_initialized: bool = false;
pub(super) static mut reovim_qf_render_recursive: bool = false;
pub(super) static mut reovim_qf_render_short: [u8; 3] = [0; 3];
pub(super) static mut reovim_qf_render_number: [u8; 20] = [0; 20];
pub(super) static mut reovim_qf_command_recursive: i32 = 0;
pub(super) static mut reovim_qf_command_title_buffer: [u8; IOSIZE] = [0; IOSIZE];
pub(super) static mut qfFile_hl_id: i32 = 0;
pub(super) static mut qfSep_hl_id: i32 = 0;
pub(super) static mut qfLine_hl_id: i32 = 0;
pub(super) static mut reovim_qf_make_start: i32 = -1;
pub(super) static mut reovim_qf_make_offset: i32 = 0;

// Static callback shims matching the retired `quickfix.c` helpers.
pub(super) unsafe fn reovim_qf_input_errno() -> *mut i32 {
    #[cfg(target_os = "macos")]
    unsafe {
        __error()
    }
    #[cfg(not(target_os = "macos"))]
    unsafe {
        __errno_location()
    }
}

pub(super) unsafe fn reovim_qf_buffer_filetype() {
    unsafe {
        set_option_value_give_err(
            K_OPT_FILETYPE,
            OptVal {
                kind: OPT_VAL_STRING,
                data: ApiString {
                    data: c"qf".as_ptr().cast::<u8>().cast_mut(),
                    size: 2,
                },
            },
            OPT_LOCAL,
        )
    }
}

pub(super) unsafe fn reovim_qf_buffer_autocmd(event: i32, b: *mut c_void) {
    unsafe {
        crate::autocmd::apply_autocmds(
            if event != 0 {
                EVENT_BUFWINENTER
            } else {
                EVENT_BUFREADPOST
            },
            c"quickfix".as_ptr().cast(),
            ptr::null(),
            false,
            b,
        );
    }
}

#[allow(clippy::too_many_arguments)]
pub(super) unsafe fn reovim_qf_buffer_splice(
    b: *mut c_void,
    row: i32,
    col: i32,
    old_row: i32,
    old_col: i32,
    old_bytes: isize,
    new_row: i32,
    new_col: i32,
    new_bytes: isize,
) {
    unsafe {
        extmark_splice(
            b,
            row,
            col,
            old_row,
            old_col,
            old_bytes,
            new_row,
            new_col,
            new_bytes,
            K_EXTMARK_NO_UNDO,
        )
    }
}

pub(super) unsafe fn reovim_qf_make_exists(name: *const u8) -> bool {
    let mut info = MaybeUninit::<crate::filesystem::Stat>::uninit();
    unsafe { reovim_os_fileinfo_link(name, info.as_mut_ptr()) }
}

// SAFETY: `reovim_quickfix_host` is immutable and its pointers name process-lifetime objects.
unsafe impl Sync for Host {}

#[unsafe(no_mangle)]
pub static reovim_quickfix_host: Host = Host {
    values: &raw const reovim_value_host,
    expression: &raw const reovim_expression_host,
    actual: (&raw mut ql_info_actual).cast(),
    global: &raw mut ql_info,
    last_id: &raw mut last_qf_id,
    busy: &raw mut quickfix_busy,
    delete_queue: &raw mut qf_delq_head,
    abort_on_internal: false,
};

// All 40 non-static C entry points of the retired `quickfix.c`.

/// `int cexpr_core(const exarg_T *eap, typval_T *tv)`
///
/// # Safety
/// `eap` and `tv` obey the Neovim C contract.
#[unsafe(export_name = "cexpr_core")]
pub unsafe extern "C-unwind" fn cexpr_core(eap: *const Exarg, tv: *mut Value) -> i32 {
    unsafe { intake::reovim_qf_intake_expr_core(eap, tv) }
}

/// `void copy_loclist_stack(win_T *from, win_T *to)`
///
/// # Safety
/// `from` and `to` are live windows.
#[unsafe(export_name = "copy_loclist_stack")]
pub unsafe extern "C" fn copy_loclist_stack(from: *mut c_void, to: *mut c_void) {
    unsafe { control::reovim_qf_copy_stack(from, to) }
}

/// `const char *did_set_quickfixtextfunc(optset_T *args)`
///
/// # Safety
/// `args` obeys the option callback contract.
#[unsafe(export_name = "did_set_quickfixtextfunc")]
pub unsafe extern "C" fn did_set_quickfixtextfunc(args: *mut c_void) -> *const u8 {
    unsafe { command::reovim_qf_command_option(args) }
}

/// `void ex_cbelow(exarg_T *eap)`
///
/// # Safety
/// `eap` is a live Ex command argument.
#[unsafe(export_name = "ex_cbelow")]
pub unsafe extern "C-unwind" fn ex_cbelow(eap: *mut Exarg) {
    unsafe { navigation::reovim_qf_nearby(eap) }
}

/// `void ex_cbottom(exarg_T *eap)`
///
/// # Safety
/// `eap` is a live Ex command argument.
#[unsafe(export_name = "ex_cbottom")]
pub unsafe extern "C" fn ex_cbottom(eap: *mut Exarg) {
    unsafe { command::reovim_qf_command_bottom(eap) }
}

/// `void ex_cbuffer(exarg_T *eap)`
///
/// # Safety
/// `eap` is a live Ex command argument.
#[unsafe(export_name = "ex_cbuffer")]
pub unsafe extern "C-unwind" fn ex_cbuffer(eap: *mut Exarg) {
    unsafe { intake::reovim_qf_intake_buffer(eap) }
}

/// `void ex_cc(exarg_T *eap)`
///
/// # Safety
/// `eap` is a live Ex command argument.
#[unsafe(export_name = "ex_cc")]
pub unsafe extern "C-unwind" fn ex_cc(eap: *mut Exarg) {
    unsafe { navigation::reovim_qf_select(eap) }
}

/// `void ex_cclose(exarg_T *eap)`
///
/// # Safety
/// `eap` is a live Ex command argument.
#[unsafe(export_name = "ex_cclose")]
pub unsafe extern "C" fn ex_cclose(eap: *mut Exarg) {
    unsafe { command::reovim_qf_command_close(eap) }
}

/// `void ex_cexpr(exarg_T *eap)`
///
/// # Safety
/// `eap` is a live Ex command argument.
#[unsafe(export_name = "ex_cexpr")]
pub unsafe extern "C-unwind" fn ex_cexpr(eap: *mut Exarg) {
    unsafe { intake::reovim_qf_intake_expr(eap) }
}

/// `void ex_cfile(exarg_T *eap)`
///
/// # Safety
/// `eap` is a live Ex command argument.
#[unsafe(export_name = "ex_cfile")]
pub unsafe extern "C-unwind" fn ex_cfile(eap: *mut Exarg) {
    unsafe { intake::reovim_qf_intake_file(eap) }
}

/// `void ex_cnext(exarg_T *eap)`
///
/// # Safety
/// `eap` is a live Ex command argument.
#[unsafe(export_name = "ex_cnext")]
pub unsafe extern "C-unwind" fn ex_cnext(eap: *mut Exarg) {
    unsafe { navigation::reovim_qf_next(eap) }
}

/// `void ex_copen(exarg_T *eap)`
///
/// # Safety
/// `eap` is a live Ex command argument.
#[unsafe(export_name = "ex_copen")]
pub unsafe extern "C-unwind" fn ex_copen(eap: *mut Exarg) {
    unsafe { open::reovim_qf_open(eap) }
}

/// `void ex_cwindow(exarg_T *eap)`
///
/// # Safety
/// `eap` is a live Ex command argument.
#[unsafe(export_name = "ex_cwindow")]
pub unsafe extern "C" fn ex_cwindow(eap: *mut Exarg) {
    unsafe { command::reovim_qf_command_window(eap) }
}

/// `void ex_helpgrep(exarg_T *eap)`
///
/// # Safety
/// `eap` is a live Ex command argument.
#[unsafe(export_name = "ex_helpgrep")]
pub unsafe extern "C-unwind" fn ex_helpgrep(eap: *mut Exarg) {
    unsafe { help::reovim_qf_help(eap) }
}

/// `void ex_make(exarg_T *eap)`
///
/// # Safety
/// `eap` is a live Ex command argument.
#[unsafe(export_name = "ex_make")]
pub unsafe extern "C-unwind" fn ex_make(eap: *mut Exarg) {
    unsafe { make::reovim_qf_make(eap) }
}

/// `void ex_vimgrep(exarg_T *eap)`
///
/// # Safety
/// `eap` is a live Ex command argument.
#[unsafe(export_name = "ex_vimgrep")]
pub unsafe extern "C-unwind" fn ex_vimgrep(eap: *mut Exarg) {
    unsafe { vimgrep::reovim_qf_vimgrep(eap) }
}

/// `void f_getloclist(typval_T *argvars, typval_T *rettv, EvalFuncData fptr)`
///
/// # Safety
/// `argvars` and `rettv` obey the Vimscript builtin contract.
#[unsafe(export_name = "f_getloclist")]
pub unsafe extern "C" fn f_getloclist(argvars: *mut Value, rettv: *mut Value, _fptr: EvalFuncData) {
    unsafe { command::reovim_qf_command_get_location(argvars, rettv) }
}

/// `void f_getqflist(typval_T *argvars, typval_T *rettv, EvalFuncData fptr)`
///
/// # Safety
/// `argvars` and `rettv` obey the Vimscript builtin contract.
#[unsafe(export_name = "f_getqflist")]
pub unsafe extern "C" fn f_getqflist(argvars: *mut Value, rettv: *mut Value, _fptr: EvalFuncData) {
    unsafe { command::reovim_qf_command_get_quick(argvars, rettv) }
}

/// `void f_setloclist(typval_T *argvars, typval_T *rettv, EvalFuncData fptr)`
///
/// # Safety
/// `argvars` and `rettv` obey the Vimscript builtin contract.
#[unsafe(export_name = "f_setloclist")]
pub unsafe extern "C" fn f_setloclist(argvars: *mut Value, rettv: *mut Value, _fptr: EvalFuncData) {
    unsafe { command::reovim_qf_command_set_location(argvars, rettv) }
}

/// `void f_setqflist(typval_T *argvars, typval_T *rettv, EvalFuncData fptr)`
///
/// # Safety
/// `argvars` and `rettv` obey the Vimscript builtin contract.
#[unsafe(export_name = "f_setqflist")]
pub unsafe extern "C" fn f_setqflist(argvars: *mut Value, rettv: *mut Value, _fptr: EvalFuncData) {
    unsafe { command::reovim_qf_command_set_quick(argvars, rettv) }
}

/// `int grep_internal(cmdidx_T cmdidx)`
///
/// # Safety
/// Runs on the editor thread.
#[unsafe(export_name = "grep_internal")]
pub unsafe extern "C-unwind" fn grep_internal(cmdidx: i32) -> i32 {
    unsafe { make::reovim_qf_make_internal(cmdidx) }
}

/// `void ll_resize_stack(win_T *wp, int n)`
///
/// # Safety
/// `wp` is a live window.
#[unsafe(export_name = "ll_resize_stack")]
pub unsafe extern "C" fn ll_resize_stack(wp: *mut c_void, n: i32) {
    unsafe { window_state::reovim_qf_resize_location(wp, n) }
}

/// `void qf_age(exarg_T *eap)`
///
/// # Safety
/// `eap` is a live Ex command argument.
#[unsafe(export_name = "qf_age")]
pub unsafe extern "C-unwind" fn qf_age(eap: *mut Exarg) {
    unsafe { navigation::reovim_qf_age(eap) }
}

/// `linenr_T qf_current_entry(win_T *wp)`
///
/// # Safety
/// `wp` is a live window or null.
#[unsafe(export_name = "qf_current_entry")]
pub unsafe extern "C" fn qf_current_entry(wp: *mut c_void) -> i32 {
    unsafe { window_state::reovim_qf_current(wp) }
}

/// `void qf_free_all(win_T *wp)`
///
/// # Safety
/// `wp` is a live window or null.
#[unsafe(export_name = "qf_free_all")]
pub unsafe extern "C" fn qf_free_all(wp: *mut c_void) {
    unsafe { super::reovim_qf_free_all(wp, &raw const reovim_quickfix_host) }
}

/// `size_t qf_get_cur_idx(exarg_T *eap)`
///
/// # Safety
/// `eap` is a live Ex command argument.
#[unsafe(export_name = "qf_get_cur_idx")]
pub unsafe extern "C" fn qf_get_cur_idx(eap: *mut Exarg) -> usize {
    unsafe { command::reovim_qf_command_index(eap) }
}

/// `int qf_get_cur_valid_idx(exarg_T *eap)`
///
/// # Safety
/// `eap` is a live Ex command argument.
#[unsafe(export_name = "qf_get_cur_valid_idx")]
pub unsafe extern "C" fn qf_get_cur_valid_idx(eap: *mut Exarg) -> i32 {
    unsafe { command::reovim_qf_command_valid_index(eap) }
}

/// `size_t qf_get_size(exarg_T *eap)`
///
/// # Safety
/// `eap` is a live Ex command argument.
#[unsafe(export_name = "qf_get_size")]
pub unsafe extern "C" fn qf_get_size(eap: *mut Exarg) -> usize {
    unsafe { command::reovim_qf_command_size(eap) }
}

/// `size_t qf_get_valid_size(exarg_T *eap)`
///
/// # Safety
/// `eap` is a live Ex command argument.
#[unsafe(export_name = "qf_get_valid_size")]
pub unsafe extern "C" fn qf_get_valid_size(eap: *mut Exarg) -> usize {
    unsafe { command::reovim_qf_command_valid_size(eap) }
}

/// `void qf_history(exarg_T *eap)`
///
/// # Safety
/// `eap` is a live Ex command argument.
#[unsafe(export_name = "qf_history")]
pub unsafe extern "C-unwind" fn qf_history(eap: *mut Exarg) {
    unsafe { navigation::reovim_qf_history(eap) }
}

/// `int qf_init(win_T *wp, const char *efile, char *errorformat, int newlist, const char *qf_title, char *enc)`
///
/// # Safety
/// Arguments obey the Neovim C contract.
#[unsafe(export_name = "qf_init")]
pub unsafe extern "C" fn qf_init(
    wp: *mut c_void,
    efile: *const u8,
    errorformat: *mut u8,
    newlist: i32,
    qf_title: *const u8,
    enc: *mut u8,
) -> i32 {
    unsafe { command::reovim_qf_command_initialize(wp, efile, errorformat, newlist, qf_title, enc) }
}

/// `void qf_init_stack(void)`
///
/// # Safety
/// Runs once during editor startup.
#[unsafe(export_name = "qf_init_stack")]
pub unsafe extern "C" fn qf_init_stack() {
    unsafe {
        super::reovim_qf_init_stack(
            *(&raw const globals_retired::p_chi).cast::<i64>() as i32,
            &raw const reovim_quickfix_host,
        )
    }
}

/// `void qf_jump(qf_info_T *qi, int dir, int errornr, int forceit)`
///
/// # Safety
/// `qi` is a live quickfix stack or null.
#[unsafe(export_name = "qf_jump")]
pub unsafe extern "C-unwind" fn qf_jump(qi: *mut Stack, dir: i32, errornr: i32, forceit: i32) {
    unsafe { jump::reovim_qf_jump(qi, dir, errornr, forceit) }
}

/// `void qf_list(exarg_T *eap)`
///
/// # Safety
/// `eap` is a live Ex command argument.
#[unsafe(export_name = "qf_list")]
pub unsafe extern "C-unwind" fn qf_list(eap: *mut Exarg) {
    unsafe { display::reovim_qf_display_list(eap) }
}

/// `bool qf_mark_adjust(buf_T *buf, win_T *wp, linenr_T line1, linenr_T line2, linenr_T amount, linenr_T amount_after)`
///
/// # Safety
/// `buf` and `wp` obey the Neovim mark-adjust contract.
#[unsafe(export_name = "qf_mark_adjust")]
pub unsafe extern "C" fn qf_mark_adjust(
    buf: *mut c_void,
    wp: *mut c_void,
    line1: i32,
    line2: i32,
    amount: i32,
    amount_after: i32,
) -> bool {
    unsafe { window_state::reovim_qf_adjust(buf, wp, line1, line2, amount, amount_after) }
}

/// `void qf_resize_stack(int n)`
///
/// # Safety
/// Runs on the editor thread after `qf_init_stack`.
#[unsafe(export_name = "qf_resize_stack")]
pub unsafe extern "C" fn qf_resize_stack(n: i32) {
    unsafe { super::reovim_qf_resize_global(n, &raw const reovim_quickfix_host) }
}

/// `int qf_stack_get_bufnr(void)`
///
/// # Safety
/// Runs on the editor thread after `qf_init_stack`.
#[unsafe(export_name = "qf_stack_get_bufnr")]
pub unsafe extern "C" fn qf_stack_get_bufnr() -> i32 {
    unsafe { super::reovim_qf_stack_buffer(&raw const reovim_quickfix_host) }
}

/// `void qf_view_result(bool split)`
///
/// # Safety
/// Runs on the editor thread.
#[unsafe(export_name = "qf_view_result")]
pub unsafe extern "C-unwind" fn qf_view_result(split: bool) {
    unsafe { navigation::reovim_qf_view(split) }
}

/// `int set_errorlist(win_T *wp, list_T *list, int action, char *title, dict_T *what)`
///
/// # Safety
/// Arguments obey the Neovim C contract.
#[unsafe(export_name = "set_errorlist")]
pub unsafe extern "C" fn set_errorlist(
    wp: *mut c_void,
    list: *mut Values,
    action: i32,
    title: *mut u8,
    what: *mut Dict,
) -> i32 {
    unsafe { lifecycle::reovim_qf_set_errors(wp, list, action, title, what) }
}

/// `bool set_ref_in_quickfix(int copyID)`
///
/// # Safety
/// Runs during Vimscript garbage collection.
#[unsafe(export_name = "set_ref_in_quickfix")]
pub unsafe extern "C" fn set_ref_in_quickfix(copy_id: i32) -> bool {
    unsafe { lifecycle::reovim_qf_mark(copy_id) }
}
