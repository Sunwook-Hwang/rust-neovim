//! Retired `ex_cmds.c` and `ex_cmds2.c` (REOVIM_RUST_CORE): all 37 C entry points and 11 host
//! tables from `ex_cmds.c`, plus all 22 C entry points and `reovim_buffer_command_host` from
//! `ex_cmds2.c`, along with their file-scope state, offset/id tables, and static C callbacks.
#![allow(unused_imports, non_upper_case_globals, non_snake_case)]

use crate::command::{
    buffer_commands::{
        BufferCommandHost, BufferReference, reovim_cmd_autowrite, reovim_cmd_autowrite_all,
        reovim_cmd_can_abandon, reovim_cmd_changed_any, reovim_cmd_check_changed,
        reovim_cmd_check_filename, reovim_cmd_close_terminal, reovim_cmd_dialog_changed,
        reovim_cmd_write_all, reovim_ex_checktime, reovim_ex_compiler, reovim_ex_drop,
        reovim_ex_listdo, reovim_script_host_execute, reovim_script_host_file,
        reovim_script_host_range,
    },
    dispatch::NativeModifiers,
    display::DisplayHost,
    file_edit::reovim_do_ecmd,
    global::{
        reovim_ex_global, reovim_ex_oldfiles, reovim_ex_substitute_entry,
        reovim_ex_substitute_preview_entry,
    },
    help::HelpHost,
    line_editing::{reovim_do_ascii, reovim_do_move, reovim_ex_append},
    navigation::NavigationHost,
    operations::OperationHost,
    printing::{
        PrintingHost, reovim_ex_align, reovim_ex_change, reovim_ex_copy, reovim_ex_z,
        reovim_global_execute, reovim_print_line, reovim_print_line_body, reovim_set_swapcommand,
        reovim_sub_message, reovim_tag_prepare_preview,
    },
    ranges::{Exarg, RangeHost},
    services::ServiceHost,
    settings::SettingHost,
    shell_controller::{reovim_do_bang, reovim_do_shell},
    sorting::{reovim_ex_sort, reovim_ex_uniq},
    substitution::{
        Replacement, reovim_filter_append_redir, reovim_filter_command, reovim_sub_get,
        reovim_sub_set, reovim_vimgrep_pattern,
    },
    write_commands::{
        WriteHost, reovim_ex_file, reovim_ex_update, reovim_ex_wnext, reovim_ex_write,
        reovim_write_deleted, reovim_write_getfile, reovim_write_rename, reovim_write_secure,
    },
    write_controller::{reovim_check_overwrite, reovim_do_wqall, reovim_do_write},
};
use crate::fileio::retired::c_buf_check_timestamp as buf_check_timestamp;
pub(super) use crate::fileio::retired::c_check_timestamps as check_timestamps;
pub(crate) use crate::fileio::retired::c_readfile as readfile;
pub(super) use crate::fileio::retired::c_set_file_options as set_file_options;
pub(super) use crate::fileio::retired::c_set_forced_fenc as set_forced_fenc;
pub(crate) use crate::fileio::retired::c_vim_tempname as vim_tempname;
pub(super) use crate::fileio::retired::c_write_lnum_adjust as write_lnum_adjust;
pub(super) use crate::os_shell::argv::entry_shell_free_argv as shell_free_argv;
use crate::value::mbyte::Position;
pub(super) use crate::value::window::eval_retired::fix_fname;
use core::{
    ffi::{CStr, c_void},
    ptr,
};

pub(crate) const MSG_BUF_LEN: usize = 480;
const MAXPATHL: usize = 4096;
const CMOD_FLAGS: usize = 0;

#[inline(always)]
fn s(text: &CStr) -> *const u8 {
    text.as_ptr().cast()
}

pub(super) use crate::command::ex_docmd_retired::dialog_msg;
pub(super) use crate::command::ex_docmd_retired::reovim_ex_display_host;
use crate::command::ex_docmd_retired::reovim_ex_navigation_host;
pub(super) use crate::command::ex_docmd_retired::reovim_ex_operation_host;
pub(super) use crate::command::ex_docmd_retired::reovim_ex_range_host;
use crate::command::ex_docmd_retired::reovim_ex_service_host;
use crate::command::ex_docmd_retired::reovim_ex_setting_host;
use crate::command::help::retired::reovim_help_host;
use crate::filesystem::operations::os_file_mkdir;
use crate::fold::retired::entry_foldMoveRange as dn_foldMoveRange;
use crate::fold::retired::entry_foldUpdate as dn_foldUpdate;
use crate::fold::retired::entry_foldUpdateAll as dn_foldUpdateAll;
pub(super) use crate::fold::retired::entry_hasAnyFolding as hasAnyFolding;
use crate::paths::retired::entry_invocation_path_tail as dn_invocation_path_tail;
use crate::paths::retired::entry_vim_full_name as dn_vim_FullName;
use crate::storage::buffer_retired::bt_dontwrite_msg as dn_bt_dontwrite_msg;
pub(super) use crate::storage::undo::retired::entry_bufIsChanged as bufIsChanged;
use crate::upcalls_l5_cursor::reovim_upcall_l5c_changed_line_abv_curs as dn_changed_line_abv_curs;
use crate::upcalls_l5_cursor::reovim_upcall_l5c_changed_window_setting as dn_changed_window_setting;
use crate::upcalls_l5_cursor::reovim_upcall_l5c_check_cursor as dn_check_cursor;
use crate::upcalls_l5_cursor::reovim_upcall_l5c_check_cursor_col as dn_check_cursor_col;
use crate::upcalls_l5_cursor::reovim_upcall_l5c_check_cursor_lnum as dn_check_cursor_lnum;
use crate::upcalls_l5_cursor::reovim_upcall_l5c_check_pos as dn_check_pos;
use crate::upcalls_l5_cursor::reovim_upcall_l5c_do_check_cursorbind as dn_do_check_cursorbind;
pub(super) use crate::upcalls_l5_cursor::reovim_upcall_l5c_get_cursor_line_ptr as get_cursor_line_ptr;
pub(super) use crate::upcalls_l5_cursor::reovim_upcall_l5c_get_cursor_pos_ptr as get_cursor_pos_ptr;
use crate::upcalls_l5_cursor::reovim_upcall_l5c_getvcol as dn_getvcol;
use crate::upcalls_l5_cursor::reovim_upcall_l5c_invalidate_botline_win as dn_invalidate_botline_win;
pub(super) use crate::upcalls_l5_cursor::reovim_upcall_l5c_plines_m_win_fill as plines_m_win_fill;
use crate::upcalls_l5_cursor::reovim_upcall_l5c_scrolldown_clamp as dn_scrolldown_clamp;
use crate::upcalls_l5_cursor::reovim_upcall_l5c_scrollup_clamp as dn_scrollup_clamp;
pub(super) use crate::upcalls_l5_edit::reovim_upcall_l5e_i_set_indent as set_indent;
use crate::upcalls_l5_edit::reovim_upcall_l5e_m_adjust as dn_mark_adjust;
use crate::upcalls_l5_edit::reovim_upcall_l5e_m_adjust_nofold as dn_mark_adjust_nofold;
use crate::upcalls_l5_edit::reovim_upcall_l5e_m_setpcmark as dn_setpcmark;
use crate::upcalls_l5_input::reovim_upcall_l5i_nm_reset_visual as dn_reset_VIsual;
pub(super) use crate::value::expression::text::retired::entry_rem_backslash as rem_backslash;
use crate::value::expression::text::retired::entry_transchar_nonprint as dn_transchar_nonprint;
pub(super) use crate::value::expression::text::retired::entry_vim_is_idc as vim_isIDc;
pub(super) use crate::value::expression::text::retired::entry_vim_isprintc as vim_isprintc;
// passb-adapter:setpcmark
#[inline]
pub(super) unsafe fn setpcmark() {
    unsafe { dn_setpcmark() }
}

// passb-adapter:mark_adjust
#[inline]
pub(super) unsafe fn mark_adjust(
    line1: i32,
    line2: i32,
    amount: i32,
    amount_after: i32,
    set_op: i32,
) {
    unsafe {
        dn_mark_adjust(
            line1 as _,
            line2 as _,
            amount as _,
            amount_after as _,
            set_op as _,
        )
    }
}

// passb-adapter:mark_adjust_nofold
#[inline]
pub(super) unsafe fn mark_adjust_nofold(
    line1: i32,
    line2: i32,
    amount: i32,
    amount_after: i32,
    set_op: i32,
) {
    unsafe {
        dn_mark_adjust_nofold(
            line1 as _,
            line2 as _,
            amount as _,
            amount_after as _,
            set_op as _,
        )
    }
}
// passb-adapter:invocation_path_tail
#[inline]
pub(super) unsafe fn invocation_path_tail(invocation: *mut u8, len: *mut usize) -> *mut u8 {
    unsafe { dn_invocation_path_tail(invocation as _, len as _) as _ }
}

// passb-adapter:check_pos
#[inline]
pub(super) unsafe fn check_pos(buf: *mut c_void, pos: *mut Position) {
    unsafe { dn_check_pos(buf as _, pos as _) }
}

// passb-adapter:check_cursor
#[inline]
pub(super) unsafe fn check_cursor(win: *mut c_void) {
    unsafe { dn_check_cursor(win as _) }
}

// passb-adapter:changed_line_abv_curs
#[inline]
pub(super) unsafe fn changed_line_abv_curs() {
    unsafe { dn_changed_line_abv_curs() }
}

// passb-adapter:check_cursor_lnum
#[inline]
pub(super) unsafe fn check_cursor_lnum(win: *mut c_void) {
    unsafe { dn_check_cursor_lnum(win as _) }
}

// passb-adapter:invalidate_botline_win
#[inline]
pub(super) unsafe fn invalidate_botline_win(wp: *mut c_void) {
    unsafe { dn_invalidate_botline_win(wp as _) }
}

// passb-adapter:foldUpdateAll
#[inline]
pub(super) unsafe fn foldUpdateAll(win: *mut c_void) {
    unsafe { dn_foldUpdateAll(win as _) }
}

// passb-adapter:check_cursor_col
#[inline]
pub(super) unsafe fn check_cursor_col(win: *mut c_void) {
    unsafe { dn_check_cursor_col(win as _) }
}

// passb-adapter:vim_FullName
#[inline]
unsafe fn vim_FullName(
    fname: *const core::ffi::c_char,
    buf: *mut core::ffi::c_char,
    len: usize,
    force: bool,
) -> i32 {
    unsafe { dn_vim_FullName(fname as _, buf as _, len as _, force as _) as _ }
}

// passb-adapter:transchar_nonprint
#[inline]
pub(super) unsafe fn transchar_nonprint(buf: *const c_void, charbuf: *mut u8, c: i32) {
    unsafe { dn_transchar_nonprint(buf as _, charbuf as _, c as _) }
}

// passb-adapter:do_check_cursorbind
#[inline]
pub(super) unsafe fn do_check_cursorbind() {
    unsafe { dn_do_check_cursorbind() }
}

// passb-adapter:getvcol
#[inline]
pub(super) unsafe fn getvcol(
    wp: *mut c_void,
    pos: *mut Position,
    start: *mut i32,
    cursor: *mut i32,
    end: *mut i32,
) {
    unsafe { dn_getvcol(wp as _, pos as _, start as _, cursor as _, end as _) }
}

// passb-adapter:scrollup_clamp
#[inline]
pub(super) unsafe fn scrollup_clamp() {
    unsafe { dn_scrollup_clamp() }
}

// passb-adapter:scrolldown_clamp
#[inline]
pub(super) unsafe fn scrolldown_clamp() {
    unsafe { dn_scrolldown_clamp() }
}

// passb-adapter:changed_window_setting
#[inline]
pub(super) unsafe fn changed_window_setting(wp: *mut c_void) {
    unsafe { dn_changed_window_setting(wp as _) }
}

// passb-adapter:foldMoveRange
#[inline]
pub(super) unsafe fn foldMoveRange(
    wp: *mut c_void,
    gap: *mut c_void,
    line1: i32,
    line2: i32,
    dest: i32,
) {
    unsafe { dn_foldMoveRange(wp as _, gap as _, line1 as _, line2 as _, dest as _) }
}

// passb-adapter:reset_VIsual
#[inline]
pub(super) unsafe fn reset_VIsual() {
    unsafe { dn_reset_VIsual() }
}

// passb-adapter:foldUpdate
#[inline]
pub(super) unsafe fn foldUpdate(wp: *mut c_void, top: i32, bot: i32) {
    unsafe { dn_foldUpdate(wp as _, top as _, bot as _) }
}
// passb-adapter:bt_dontwrite_msg
#[inline]
pub(super) unsafe fn bt_dontwrite_msg(buf: *const c_void) -> bool {
    unsafe { dn_bt_dontwrite_msg(buf as _) as _ }
}
pub(crate) use crate::filesystem::operations::reovim_os_remove as os_remove;
pub(super) use crate::options::option_retired::c_buf_copy_options as buf_copy_options;
pub(super) use crate::options::option_retired::c_get_fileformat as get_fileformat;
pub(super) use crate::options::option_retired::c_shortmess as shortmess;
pub(super) use crate::regex::reovim_regex_host;
pub(super) use crate::storage::buffer_retired::buflist_findname;
pub(super) use crate::storage::buffer_retired::fileinfo;
pub(super) use crate::storage::buffer_retired::fname_expand;
pub(super) use crate::storage::buffer_retired::otherfile;
pub(super) use crate::upcalls_l5_edit::reovim_upcall_l5e_i_get_indent as get_indent;
pub(super) use crate::upcalls_l5_edit::reovim_upcall_l5e_i_get_indent_lnum as get_indent_lnum;
pub(super) use crate::upcalls_l5_input::reovim_upcall_l5i_buf_append_redobuff as AppendToRedobuff;
pub(super) use crate::upcalls_l5_input::reovim_upcall_l5i_buf_append_redobuff_lit as AppendToRedobuffLit;
pub(super) use crate::upcalls_l6_ui::reovim_upcall_l6u_cursor_goto as ui_cursor_goto;
#[inline]
pub(super) unsafe fn add_win_cmd_modifiers(
    buf: *mut u8,
    cmod: *const NativeModifiers,
    multi_mods: *mut bool,
) -> usize {
    unsafe {
        crate::completion::user_context::usercmd_retired::add_win_cmd_modifiers(
            buf,
            cmod.cast(),
            multi_mods,
        )
    }
}
pub(super) use crate::storage::buffer_retired::buf_valid;
pub(super) use crate::storage::buffer_retired::buflist_altfpos;
pub(super) use crate::value::window::retired::win_valid_any_tab;
#[inline]
unsafe fn buflist_findfmark(buf: *mut c_void) -> *mut Position {
    unsafe { (crate::storage::buffer_retired::buflist_findfmark(buf)).cast() }
}
#[inline]
pub(super) unsafe fn terminal_running(buf: *const c_void) -> bool {
    unsafe { crate::upcalls_l6_grid::reovim_upcall_l6g_terminal_running(buf.cast_mut().cast()) }
}
pub(super) use crate::command::help::retired::prepare_help_buffer;
pub(super) use crate::storage::buffer_retired::buf_clear_file;
pub(super) use crate::storage::buffer_retired::get_winopts;
pub(super) use crate::upcalls_l4_display::reovim_upcall_l4d_diff_buf_add as diff_buf_add;
pub(super) use crate::upcalls_l4_display::reovim_upcall_l4d_diff_invalidate as diff_invalidate;
pub(super) use crate::value::window::retired::check_lnums;
pub(super) use crate::value::window::retired::curwin_init;
#[inline]
pub(super) unsafe fn terminal_check_size(buf: *mut c_void) {
    unsafe { crate::upcalls_l6_grid::reovim_upcall_l6g_terminal_check_size(buf.cast()) }
}
#[inline]
pub(super) unsafe fn set_bufref(bufref: *mut BufferReference, buf: *mut c_void) {
    unsafe { crate::storage::buffer_retired::set_bufref(bufref.cast(), buf) }
}
#[inline]
pub(super) unsafe fn bufref_valid(bufref: *mut BufferReference) -> bool {
    unsafe { crate::storage::buffer_retired::bufref_valid(bufref.cast()) }
}
pub(super) use crate::storage::buffer_retired::bt_dontwrite;
pub(super) use crate::storage::buffer_retired::buf_hide;
pub(super) use crate::storage::buffer_retired::buflist_findnr;
#[inline]
pub(super) unsafe fn buf_spname(buf: *mut c_void) -> *const u8 {
    unsafe {
        (crate::storage::buffer_retired::buf_spname(buf))
            .cast_const()
            .cast()
    }
}
pub(super) use crate::arglist::retired::editing_arg_idx;
#[inline]
pub(super) unsafe fn vim_regfree(prog: *mut crate::regex::Prog) {
    unsafe { crate::regex::entry_vim_regfree(prog.cast()) }
}
pub(super) use crate::upcalls_l5_input::reovim_upcall_l5i_os_fast_breakcheck as fast_breakcheck;
pub(super) use crate::value::mbyte::retired::utf_iscomposing_first;
#[inline]
pub(super) unsafe fn re_multiline(prog: *const crate::regex::Prog) -> i32 {
    unsafe { crate::regex::entry_re_multiline(prog.cast()) }
}
pub(super) use crate::completion::ex_getln_retired::c_gotocmdline as gotocmdline;

pub(super) use crate::autocmd::retired::augroup_exists;
pub(super) use crate::os_shell::argv::entry_shell_build_argv as shell_build_argv;
#[cfg(any(target_os = "macos", windows))]
use crate::paths::retired::entry_path_fix_case as path_fix_case;
pub(super) use crate::search::patterns::retired::entry_get_search_pat as get_search_pat;
pub(super) use crate::search::patterns::retired::entry_last_search_pat as last_search_pat;
pub(super) use crate::search::patterns::retired::entry_save_re_pat as save_re_pat;
pub(super) use crate::storage::buffer_retired::bt_help;
pub(super) use crate::storage::memline::native::makeswapname;
pub(super) use crate::upcalls_l5_cursor::reovim_upcall_l5c_coladvance as coladvance;
pub(super) use crate::upcalls_l5_input::reovim_upcall_l5i_dig_get_for_char as get_digraph_for_char;
pub(super) use crate::upcalls_l5_input::reovim_upcall_l5i_h_add as add_to_history;
pub(super) use crate::value::expression::evaluator::vars::retired::entry_get_vim_var_str as get_vim_var_str;
pub(super) use crate::value::expression::evaluator::vars::retired::entry_set_vim_var_string as set_vim_var_string;
pub(super) use crate::value::typval_retired::entry_tv_get_string as tv_get_string;

#[inline]
pub(super) unsafe fn set_option_direct(
    option: i32,
    value: super::sub_preview::OptVal,
    flags: i32,
    sid: i32,
) {
    const _: () = assert!(
        core::mem::size_of::<super::sub_preview::OptVal>()
            == core::mem::size_of::<crate::options::OptionValue>()
            && core::mem::align_of::<super::sub_preview::OptVal>()
                == core::mem::align_of::<crate::options::OptionValue>()
    );
    // SAFETY: `OptVal` and `OptionValue` share the C `OptVal` layout (`{ i32, ApiString }`).
    let value: crate::options::OptionValue = unsafe { core::mem::transmute(value) };
    unsafe { crate::options::option_retired::c_set_option_direct(option, value, flags, sid) }
}

pub(super) use crate::ffi::libc_ext::strtod;

pub(super) use crate::arglist::retired::do_argfile;
pub(super) use crate::arglist::retired::ex_all;
pub(super) use crate::arglist::retired::ex_rewind;
pub(super) use crate::arglist::retired::set_arglist;
use crate::autocmd::retired::apply_autocmds_retval;
pub(super) use crate::autocmd::retired::do_doautocmd;
pub(super) use crate::completion::ex_getln_retired::c_curbuf_locked as curbuf_locked;
#[inline]
pub(super) unsafe extern "C-unwind" fn ex_cc(eap: *mut crate::value::abi_types::Exarg) {
    // SAFETY: Caller passes valid `exarg_T*`.
    unsafe { crate::upcalls_features::reovim_upcall_feat_qf_ex_cc(eap.cast()) }
}
#[inline]
pub(super) unsafe extern "C-unwind" fn ex_cnext(eap: *mut crate::value::abi_types::Exarg) {
    // SAFETY: Caller passes valid `exarg_T*`.
    unsafe { crate::upcalls_features::reovim_upcall_feat_qf_ex_cnext(eap.cast()) }
}
pub(super) use crate::search::patterns::retired::entry_search_regcomp as search_regcomp;
pub(super) use crate::spell::retired::entry_parse_spelllang as parse_spelllang;
pub(super) use crate::storage::buffer_retired::buf_ensure_loaded;
pub(super) use crate::storage::buffer_retired::buf_freeall;
pub(super) use crate::storage::buffer_retired::buf_name_changed;
pub(super) use crate::storage::buffer_retired::close_buffer;
pub(super) use crate::storage::buffer_retired::fileinfo as fileinfo_unwind;
pub(super) use crate::storage::buffer_retired::no_write_message;
pub(super) use crate::storage::buffer_retired::no_write_message_buf;
pub(super) use crate::storage::buffer_retired::setaltfname;
pub(super) use crate::upcalls_l5_input::reovim_upcall_l5i_dig_keymap_init as keymap_init;
pub(super) use crate::upcalls_l5_input::reovim_upcall_l5i_prompt_for_input as prompt_for_input;
pub(super) use crate::value::window::retired::check_can_set_curbuf_forceit;

#[inline]
#[allow(clippy::too_many_arguments)]
pub(super) unsafe fn getcmdline_prompt(
    firstc: i32,
    prompt: *mut u8,
    hl_id: i32,
    xp_context: i32,
    xp_arg: *mut u8,
    highlight_callback: super::substitute_controller::Callback,
    one_key: bool,
    mouse_used: *mut bool,
) -> *mut u8 {
    const _: () = assert!(
        core::mem::size_of::<super::substitute_controller::Callback>()
            == core::mem::size_of::<crate::value::Callback>()
            && core::mem::align_of::<super::substitute_controller::Callback>()
                == core::mem::align_of::<crate::value::Callback>()
    );
    // SAFETY: both `Callback` types match Neovim's `Callback` C struct layout.
    let highlight_callback: crate::value::Callback =
        unsafe { core::mem::transmute(highlight_callback) };
    unsafe {
        crate::completion::ex_getln_retired::c_getcmdline_prompt(
            firstc,
            prompt.cast_const(),
            hl_id,
            xp_context,
            xp_arg.cast_const(),
            highlight_callback,
            one_key,
            mouse_used,
        )
    }
}

#[inline]
#[allow(clippy::too_many_arguments)]
pub(super) unsafe fn buf_write(
    buf: *mut c_void,
    fname: *mut u8,
    sfname: *mut u8,
    start: i32,
    end: i32,
    eap: *mut Exarg,
    append: bool,
    forceit: bool,
    reset_changed: bool,
    filtering: bool,
) -> i32 {
    unsafe {
        crate::value::window::frame::buf_write_entry(
            buf,
            fname,
            sfname,
            start,
            end,
            eap.cast(),
            append,
            forceit,
            reset_changed,
            filtering,
        )
    }
}

// ============================================================================
// File-scope mutable state previously in `ex_cmds.c`.
// ============================================================================

pub(super) static mut sort_lc: bool = false;
pub(super) static mut sort_ic: bool = false;
static mut prevcmd: *mut u8 = ptr::null_mut();
#[cfg(feature = "exitfree")]
pub(crate) unsafe fn free_prev_shellcmd() {
    unsafe { crate::allocation::xfree(prevcmd.cast()) }
}
static mut global_need_msg_kind: bool = false;
pub(super) static mut append_indent: i32 = 0;
static mut old_sub: Replacement = Replacement {
    sub: ptr::null_mut(),
    timestamp: 0,
    additional_data: ptr::null_mut(),
};
static mut global_need_beginline: i32 = 0;

// ============================================================================
// Verified offset and id tables (probed against build/reovim headers).
// ============================================================================

static reovim_substitution_ids: [i32; 4] = [2, 1, 2, 4];

static reovim_printing_offsets: [usize; 16] = [
    952, 1008, 10704, 10728, 504, 7704, 7728, 996, 988, 1096, 1136, 824, 1024, 500, 10108, 40,
];
static reovim_printing_ids: [i32; 16] =
    [373, 229, 63, 2, 1, 2048, 5, 13, 102, -6, 49, 2, 1, 1, 4, 1];

static reovim_write_offsets: [usize; 8] = [160, 168, 176, 140, 784, 768, 0, 136];
static reovim_write_ids: [i32; 14] = [2, 387, 5, 4, 8, 256, 70, 1, 2, 0, -1, 6, 1, 8];

static reovim_write_controller_offsets: [usize; 10] =
    [10616, 160, 176, 140, 16, 168, 10172, 10416, 12480, 10176];
static reovim_write_controller_ids: [i32; 13] = [128, 2, 8, 16, 79, 64, 387, 65, 5, 4, 0, 538, 533];

static reovim_shell_controller_offsets: [usize; 2] = [7704, 7728];
static reovim_shell_controller_ids: [i32; 13] =
    [100, 101, 2048, 4, 16, 32, 10, 1, 2, 512, 82, 0, 5];

static reovim_file_edit_offsets: [usize; 26] = [
    160, 176, 136, 148, 144, 8, 768, 120, 16, 11264, 7742, 140, 7704, 7728, 364, 824, 1036, 152,
    376, 7856, 4120, 0, 0, 1160, 12480, 4160,
];
static reovim_file_edit_ids: [i32; 21] = [
    256, 130, 1, 2, 7, 1, 2, 4, 32, 1, 128, 2, 8, 3, 16, 6, 5, 79, 70, 40, 49,
];

pub(super) static reovim_buffer_command_offsets: [usize; 25] = [
    10616, 160, 176, 136, 168, 12480, 10176, 8, 40, 984, 10417, 10894, 10473, 140, 784, 1096, 776,
    0, 16, 8, 16, 10172, 10688, 10848, 40,
];
pub(super) static reovim_buffer_command_ids: [i32; 23] = [
    128, 26, 2, 0, 528, 455, 10, 40, 62, 228, 66, 234, 512, 1, 3, 4096, 1, 49, 1, 404, 161, 1, 110,
];

// ============================================================================
// Static C callbacks previously in `ex_cmds.c` and `ex_cmds2.c`.
// ============================================================================

pub(super) unsafe extern "C-unwind" fn delbuf_msg(name: *mut u8) {
    unsafe { reovim_write_deleted(name, &raw const reovim_write_host) }
}

pub(super) unsafe extern "C" fn reovim_file_edit_case(text: *mut u8) {
    #[cfg(any(target_os = "macos", windows))]
    unsafe {
        path_fix_case(text);
    }
    #[cfg(not(any(target_os = "macos", windows)))]
    let _ = text;
}

pub(super) unsafe extern "C" fn reovim_file_edit_last_position(buffer: *mut c_void) -> Position {
    unsafe { *buflist_findfmark(buffer) }
}

pub(super) unsafe extern "C-unwind" fn reovim_file_edit_autocmd_retval(
    event: i32,
    buffer: *mut c_void,
    result: *mut i32,
) {
    unsafe {
        apply_autocmds_retval(
            event,
            ptr::null_mut(),
            ptr::null_mut(),
            false,
            buffer,
            result,
        );
    }
}

pub(super) unsafe extern "C-unwind" fn reovim_buffer_check_timestamp(buf: *mut c_void) -> i32 {
    unsafe { buf_check_timestamp(buf) }
}

pub(super) unsafe extern "C" fn reovim_buffer_full_name(
    fname: *const u8,
    buf: *mut u8,
    len: usize,
    force: bool,
) -> i32 {
    unsafe { vim_FullName(fname.cast(), buf.cast(), len, force) }
}

// ============================================================================
// Exported host tables.
// ============================================================================

// SAFETY: these host tables are immutable and their pointers name process-lifetime objects.
unsafe impl Sync for PrintingHost {}
unsafe impl Sync for WriteHost {}

/// Former `SubstitutionHost` fields, read directly from the Native globals they named.
pub(crate) mod substitution_native {
    use super::*;
    pub(crate) fn range() -> *const RangeHost {
        &raw const reovim_ex_range_host
    }
    pub(crate) fn replacement() -> *mut Replacement {
        &raw mut old_sub
    }
    pub(crate) fn previous() -> *mut *mut u8 {
        &raw mut prevcmd
    }
    pub(crate) fn global_default() -> *const i32 {
        (&raw const crate::startup::globals_retired::p_gd).cast::<i32>()
    }
    pub(crate) fn ids() -> *const i32 {
        (&raw const reovim_substitution_ids).cast()
    }
    pub(crate) fn shell() -> *const *mut u8 {
        (&raw const crate::startup::globals_retired::p_sh).cast::<*mut u8>()
    }
    pub(crate) fn shell_quote() -> *const *mut u8 {
        (&raw const crate::startup::globals_retired::p_shq).cast::<*mut u8>()
    }
    pub(crate) fn shell_redir() -> *const *mut u8 {
        (&raw const crate::startup::globals_retired::p_srr).cast::<*mut u8>()
    }
}

pub(super) unsafe extern "C" fn reovim_linetabsize_str(s: *mut u8) -> i32 {
    unsafe { crate::upcalls_l5_cursor::reovim_upcall_l5c_linetabsize_col(0, s) }
}

pub static reovim_printing_host: PrintingHost = PrintingHost(0);

impl PrintingHost {
    #[inline(always)]
    pub(crate) fn range(&self) -> *const RangeHost {
        &raw const reovim_ex_range_host
    }
    #[inline(always)]
    pub(crate) fn operations(&self) -> *const OperationHost {
        &raw const reovim_ex_operation_host
    }
    #[inline(always)]
    pub(crate) fn navigation(&self) -> *const NavigationHost {
        &raw const reovim_ex_navigation_host
    }
    #[inline(always)]
    pub(crate) fn services(&self) -> *const ServiceHost {
        &raw const reovim_ex_service_host
    }
    #[inline(always)]
    pub(crate) fn offsets(&self) -> *const usize {
        (&raw const reovim_printing_offsets).cast()
    }
    #[inline(always)]
    pub(crate) fn ids(&self) -> *const i32 {
        (&raw const reovim_printing_ids).cast()
    }
    #[inline(always)]
    pub(crate) fn silent(&self) -> *mut bool {
        (&raw mut crate::startup::globals_retired::silent_mode).cast::<bool>()
    }
    #[inline(always)]
    pub(crate) fn info(&self) -> *mut bool {
        (&raw mut crate::startup::globals_retired::info_message).cast::<bool>()
    }
    #[inline(always)]
    pub(crate) fn busy(&self) -> *mut i32 {
        (&raw mut crate::startup::globals_retired::global_busy).cast::<i32>()
    }
    #[inline(always)]
    pub(crate) fn need_kind(&self) -> *mut bool {
        &raw mut global_need_msg_kind
    }
    #[inline(always)]
    pub(crate) fn need_begin(&self) -> *mut i32 {
        &raw mut global_need_beginline
    }
    #[inline(always)]
    pub(crate) fn did_out(&self) -> *mut bool {
        (&raw mut crate::startup::globals_retired::msg_didout).cast::<bool>()
    }
    #[inline(always)]
    pub(crate) fn message_col(&self) -> *const i32 {
        (&raw const crate::startup::globals_retired::msg_col).cast::<i32>()
    }
    #[inline(always)]
    pub(crate) fn scrolled(&self) -> *const i32 {
        (&raw const crate::startup::globals_retired::msg_scrolled).cast::<i32>()
    }
    #[inline(always)]
    pub(crate) fn report(&self) -> *const i64 {
        (&raw const crate::startup::globals_retired::p_report).cast::<i64>()
    }
    #[inline(always)]
    pub(crate) fn key_typed(&self) -> *const bool {
        (&raw const crate::startup::globals_retired::KeyTyped).cast::<bool>()
    }
    #[inline(always)]
    pub(crate) fn interrupted(&self) -> *const bool {
        (&raw const crate::startup::globals_retired::got_int).cast::<bool>()
    }
    #[inline(always)]
    pub(crate) fn substitutions(&self) -> *mut i32 {
        (&raw mut crate::startup::globals_retired::sub_nsubs).cast::<i32>()
    }
    #[inline(always)]
    pub(crate) fn sub_lines(&self) -> *mut i32 {
        (&raw mut crate::startup::globals_retired::sub_nlines).cast::<i32>()
    }
    #[inline(always)]
    pub(crate) fn message_buffer(&self) -> *mut u8 {
        (&raw mut crate::startup::globals_retired::msg_buf).cast::<u8>()
    }
    #[inline(always)]
    pub(crate) fn rows(&self) -> *const i32 {
        (&raw const crate::startup::globals_retired::Rows).cast::<i32>()
    }
    #[inline(always)]
    pub(crate) fn columns(&self) -> *const i32 {
        (&raw const crate::startup::globals_retired::Columns).cast::<i32>()
    }
    #[inline(always)]
    pub(crate) fn window_height(&self) -> *mut i64 {
        (&raw mut crate::startup::globals_retired::p_window).cast::<i64>()
    }
    #[inline(always)]
    pub(crate) fn modifier_flags(&self) -> *const i32 {
        ((&raw const crate::startup::globals_retired::cmdmod).cast::<NativeModifiers>())
            .wrapping_byte_add(CMOD_FLAGS)
            .cast()
    }
    #[inline(always)]
    pub(crate) fn visual_active(&self) -> *const bool {
        (&raw const crate::startup::globals_retired::VIsual_active).cast::<bool>()
    }
    #[inline(always)]
    pub(crate) fn visual(&self) -> *mut Position {
        (&raw mut crate::startup::globals_retired::VIsual).cast::<Position>()
    }
    #[inline(always)]
    pub(crate) fn locale_sort(&self) -> *const bool {
        &raw const sort_lc
    }
    #[inline(always)]
    pub(crate) fn ignore_case_sort(&self) -> *const bool {
        &raw const sort_ic
    }
    #[inline(always)]
    pub(crate) fn append_indent(&self) -> *mut i32 {
        &raw mut append_indent
    }
}

#[unsafe(no_mangle)]
pub static reovim_write_host: WriteHost = WriteHost(0);

impl WriteHost {
    #[inline(always)]
    pub(crate) fn range(&self) -> *const RangeHost {
        &raw const reovim_ex_range_host
    }
    #[inline(always)]
    pub(crate) fn buffers(&self) -> *const BufferCommandHost {
        &raw const reovim_buffer_command_host
    }
    #[inline(always)]
    pub(crate) fn operations(&self) -> *const OperationHost {
        &raw const reovim_ex_operation_host
    }
    #[inline(always)]
    pub(crate) fn offsets(&self) -> *const usize {
        (&raw const reovim_write_offsets).cast()
    }
    #[inline(always)]
    pub(crate) fn ids(&self) -> *const i32 {
        (&raw const reovim_write_ids).cast()
    }
    #[inline(always)]
    pub(crate) fn secure(&self) -> *mut i32 {
        (&raw mut crate::startup::globals_retired::secure).cast::<i32>()
    }
    #[inline(always)]
    pub(crate) fn sandbox(&self) -> *const i32 {
        (&raw const crate::startup::globals_retired::sandbox).cast::<i32>()
    }
    #[inline(always)]
    pub(crate) fn new_buffer(&self) -> *mut BufferReference {
        (&raw mut crate::startup::globals_retired::au_new_curbuf).cast::<BufferReference>()
    }
    #[inline(always)]
    pub(crate) fn redraw_tabline(&self) -> *mut bool {
        (&raw mut crate::startup::globals_retired::redraw_tabline).cast::<bool>()
    }
}

/// Former `WriteControllerHost` fields, read directly from the Native globals they named.
pub(crate) mod write_controller_native {
    use super::*;
    pub(crate) fn write() -> *const WriteHost {
        &raw const reovim_write_host
    }
    pub(crate) fn display() -> *const DisplayHost {
        &raw const reovim_ex_display_host
    }
    pub(crate) fn offsets() -> *const usize {
        (&raw const reovim_write_controller_offsets).cast()
    }
    pub(crate) fn ids() -> *const i32 {
        (&raw const reovim_write_controller_ids).cast()
    }
    pub(crate) fn write_any() -> *const i32 {
        (&raw const crate::startup::globals_retired::p_wa).cast::<i32>()
    }
    pub(crate) fn cpoptions() -> *const *mut u8 {
        (&raw const crate::startup::globals_retired::p_cpo).cast::<*mut u8>()
    }
    pub(crate) fn directory() -> *const *mut u8 {
        (&raw const crate::startup::globals_retired::p_dir).cast::<*mut u8>()
    }
    pub(crate) fn error_silent() -> *const i32 {
        (&raw const crate::startup::globals_retired::emsg_silent).cast::<i32>()
    }
    pub(crate) const PATH_SIZE: usize = MAXPATHL;
}

/// Former `ShellControllerHost` fields, read directly from the Native globals they named.
pub(crate) mod shell_native {
    use super::*;
    pub(crate) fn printing() -> *const PrintingHost {
        &raw const reovim_printing_host
    }
    pub(crate) fn modifiers() -> *mut NativeModifiers {
        (&raw mut crate::startup::globals_retired::cmdmod).cast::<NativeModifiers>()
    }
    pub(crate) fn offsets() -> *const usize {
        (&raw const reovim_shell_controller_offsets).cast()
    }
    pub(crate) fn ids() -> *const i32 {
        (&raw const reovim_shell_controller_ids).cast()
    }
    pub(crate) fn bang_redo() -> *mut bool {
        (&raw mut crate::startup::globals_retired::bangredo).cast::<bool>()
    }
    pub(crate) fn warning() -> *const i32 {
        (&raw const crate::startup::globals_retired::p_warn).cast::<i32>()
    }
    pub(crate) fn autocmd_busy() -> *const bool {
        (&raw const crate::startup::globals_retired::autocmd_busy).cast::<bool>()
    }
    pub(crate) fn message_silent() -> *const i32 {
        (&raw const crate::startup::globals_retired::msg_silent).cast::<i32>()
    }
    pub(crate) fn message_row() -> *mut i32 {
        (&raw mut crate::startup::globals_retired::msg_row).cast::<i32>()
    }
    pub(crate) fn message_col() -> *mut i32 {
        (&raw mut crate::startup::globals_retired::msg_col).cast::<i32>()
    }
    pub(crate) fn did_timestamps() -> *mut bool {
        (&raw mut crate::startup::globals_retired::did_check_timestamps).cast::<bool>()
    }
    pub(crate) fn need_timestamps() -> *mut bool {
        (&raw mut crate::startup::globals_retired::need_check_timestamps).cast::<bool>()
    }
    pub(crate) fn temp_files() -> *const i32 {
        (&raw const crate::startup::globals_retired::p_stmp).cast::<i32>()
    }
}

/// Former `FileEditHost` fields, read directly from the Native globals they named.
pub(crate) mod file_edit_native {
    use super::*;
    pub(crate) const INSENSITIVE: bool = cfg!(any(target_os = "macos", windows));
    #[inline]
    pub(crate) fn offset(index: usize) -> usize {
        reovim_file_edit_offsets[index]
    }
    #[inline]
    pub(crate) fn id(index: usize) -> i32 {
        reovim_file_edit_ids[index]
    }
    #[inline]
    pub(crate) fn scrolloff() -> *mut i64 {
        (&raw mut crate::startup::globals_retired::p_so).cast::<i64>()
    }
    #[inline]
    pub(crate) fn startofline() -> *const i32 {
        (&raw const crate::startup::globals_retired::p_sol).cast::<i32>()
    }
    #[inline]
    pub(crate) fn undo_reload() -> *const i64 {
        (&raw const crate::startup::globals_retired::p_ur).cast::<i64>()
    }
    #[inline]
    pub(crate) fn keep_help() -> *const bool {
        (&raw const crate::startup::globals_retired::keep_help_flag).cast::<bool>()
    }
    #[inline]
    pub(crate) fn swap_action() -> *mut i32 {
        (&raw mut crate::startup::globals_retired::swap_exists_action).cast::<i32>()
    }
    #[inline]
    pub(crate) fn skip_redraw() -> *const bool {
        (&raw const crate::startup::globals_retired::skip_redraw).cast::<bool>()
    }
    #[inline]
    pub(crate) fn message_scrolled_ignore() -> *mut bool {
        (&raw mut crate::startup::globals_retired::msg_scrolled_ign).cast::<bool>()
    }
    #[inline]
    pub(crate) fn command_window_type() -> *mut i32 {
        (&raw mut crate::startup::globals_retired::cmdwin_type).cast::<i32>()
    }
    #[inline]
    pub(crate) fn command_window_buffer() -> *const *mut c_void {
        (&raw const crate::startup::globals_retired::cmdwin_buf).cast::<*mut c_void>()
    }
    #[inline]
    pub(crate) fn command_window() -> *mut *mut c_void {
        (&raw mut crate::startup::globals_retired::cmdwin_win).cast::<*mut c_void>()
    }
    #[inline]
    pub(crate) fn command_window_old() -> *mut *mut c_void {
        (&raw mut crate::startup::globals_retired::cmdwin_old_curwin).cast::<*mut c_void>()
    }
    #[inline]
    pub(crate) fn new_autocmd_buffer() -> *mut BufferReference {
        (&raw mut crate::startup::globals_retired::au_new_curbuf).cast::<BufferReference>()
    }
}

#[unsafe(no_mangle)]
pub static reovim_buffer_command_host: BufferCommandHost = BufferCommandHost(0);

// ============================================================================
// Exported C entry points from `ex_cmds.c` (37 functions).
// ============================================================================

/// # Safety
/// Called from Neovim C command dispatch on the editor thread.
#[unsafe(export_name = "do_ascii")]
pub unsafe extern "C-unwind" fn retired_do_ascii(_eap: *mut Exarg) {
    unsafe { reovim_do_ascii() }
}

/// # Safety
/// `eap` is a live Ex command argument.
#[unsafe(export_name = "ex_align")]
pub unsafe extern "C-unwind" fn retired_ex_align(eap: *mut Exarg) {
    unsafe { reovim_ex_align(eap, &raw const reovim_printing_host) }
}

/// # Safety
/// `eap` is a live Ex command argument.
#[unsafe(export_name = "ex_sort")]
pub unsafe extern "C-unwind" fn retired_ex_sort(eap: *mut Exarg) {
    unsafe { reovim_ex_sort(eap) }
}

/// # Safety
/// `eap` is a live Ex command argument.
#[unsafe(export_name = "ex_uniq")]
pub unsafe extern "C-unwind" fn retired_ex_uniq(eap: *mut Exarg) {
    unsafe { reovim_ex_uniq(eap) }
}

/// # Safety
/// Called on the editor thread with valid line numbers for the current buffer.
pub unsafe extern "C-unwind" fn retired_do_move(line1: i32, line2: i32, dest: i32) -> i32 {
    unsafe { reovim_do_move(line1, line2, dest) }
}

/// # Safety
/// Called on the editor thread with valid line numbers for the current buffer.
#[unsafe(export_name = "ex_copy")]
pub unsafe extern "C-unwind" fn retired_ex_copy(line1: i32, line2: i32, n: i32) {
    unsafe { reovim_ex_copy(line1, line2, n, &raw const reovim_printing_host) }
}

/// # Safety
/// `eap` is a live Ex command argument.
pub unsafe extern "C-unwind" fn retired_do_bang(
    addr_count: i32,
    eap: *mut Exarg,
    forceit: bool,
    do_in: bool,
    do_out: bool,
) {
    unsafe { reovim_do_bang(addr_count, eap, forceit, do_in, do_out) }
}

/// # Safety
/// `cmd` is null or a NUL-terminated command string.
pub unsafe extern "C-unwind" fn retired_do_shell(cmd: *mut u8, flags: i32) {
    unsafe { reovim_do_shell(cmd, flags) }
}

/// # Safety
/// Pointers follow the C contract of `make_filter_cmd`.
pub unsafe extern "C" fn retired_make_filter_cmd(
    cmd: *mut u8,
    itmp: *mut u8,
    otmp: *mut u8,
    do_in: bool,
) -> *mut u8 {
    unsafe { reovim_filter_command(cmd, itmp, otmp, do_in) }
}

/// # Safety
/// `buf` has capacity `buflen`; `opt` and `fname` are NUL-terminated.
pub unsafe extern "C" fn retired_append_redir(
    buf: *mut u8,
    buflen: usize,
    opt: *const u8,
    fname: *const u8,
) {
    unsafe { reovim_filter_append_redir(buf, buflen, opt, fname) }
}

/// # Safety
/// Called on the editor thread with a valid line number.
pub unsafe extern "C-unwind" fn retired_print_line_no_prefix(
    lnum: i32,
    use_number: bool,
    list: bool,
) {
    unsafe { reovim_print_line_body(lnum, use_number, list, &raw const reovim_printing_host) }
}

/// # Safety
/// Called on the editor thread with a valid line number.
pub unsafe extern "C-unwind" fn retired_print_line(
    lnum: i32,
    use_number: bool,
    list: bool,
    first: bool,
) {
    unsafe {
        reovim_print_line(
            lnum,
            use_number,
            list,
            first,
            &raw const reovim_printing_host,
        )
    }
}

/// # Safety
/// `new_fname` is null or NUL-terminated.
pub unsafe extern "C-unwind" fn retired_rename_buffer(new_fname: *mut u8) -> i32 {
    unsafe { reovim_write_rename(new_fname, &raw const reovim_write_host) }
}

/// # Safety
/// `eap` is a live Ex command argument.
#[unsafe(export_name = "ex_file")]
pub unsafe extern "C-unwind" fn retired_ex_file(eap: *mut Exarg) {
    unsafe { reovim_ex_file(eap, &raw const reovim_write_host) }
}

/// # Safety
/// `eap` is a live Ex command argument.
#[unsafe(export_name = "ex_update")]
pub unsafe extern "C-unwind" fn retired_ex_update(eap: *mut Exarg) {
    unsafe { reovim_ex_update(eap, &raw const reovim_write_host) }
}

/// # Safety
/// `eap` is a live Ex command argument.
#[unsafe(export_name = "ex_write")]
pub unsafe extern "C-unwind" fn retired_ex_write(eap: *mut Exarg) {
    unsafe { reovim_ex_write(eap, &raw const reovim_write_host) }
}

/// # Safety
/// `eap` is a live Ex command argument.
pub unsafe extern "C-unwind" fn retired_do_write(eap: *mut Exarg) -> i32 {
    unsafe { reovim_do_write(eap) }
}

/// # Safety
/// Arguments follow the C contract of `check_overwrite`.
pub unsafe extern "C-unwind" fn retired_check_overwrite(
    eap: *mut Exarg,
    buf: *mut c_void,
    fname: *mut u8,
    ffname: *mut u8,
    other: bool,
) -> i32 {
    unsafe { reovim_check_overwrite(eap, buf, fname, ffname, other) }
}

/// # Safety
/// `eap` is a live Ex command argument.
#[unsafe(export_name = "ex_wnext")]
pub unsafe extern "C-unwind" fn retired_ex_wnext(eap: *mut Exarg) {
    unsafe { reovim_ex_wnext(eap, &raw const reovim_write_host) }
}

/// # Safety
/// `eap` is a live Ex command argument.
#[unsafe(export_name = "do_wqall")]
pub unsafe extern "C-unwind" fn retired_do_wqall(eap: *mut Exarg) {
    unsafe { reovim_do_wqall(eap) }
}

/// # Safety
/// Arguments follow the C contract of `getfile`.
pub unsafe extern "C-unwind" fn retired_getfile(
    fnum: i32,
    ffname_arg: *mut u8,
    sfname_arg: *mut u8,
    setpm: bool,
    lnum: i32,
    forceit: bool,
) -> i32 {
    unsafe {
        reovim_write_getfile(
            fnum,
            ffname_arg,
            sfname_arg,
            setpm,
            lnum,
            forceit,
            &raw const reovim_write_host,
        )
    }
}

/// # Safety
/// `command` is null or NUL-terminated.
pub unsafe extern "C" fn retired_set_swapcommand(command: *mut u8, newlnum: i32) -> bool {
    unsafe { reovim_set_swapcommand(command, newlnum, &raw const reovim_printing_host) }
}

/// # Safety
/// Arguments follow the C contract of `do_ecmd`.
pub unsafe extern "C-unwind" fn retired_do_ecmd(
    fnum: i32,
    ffname: *mut u8,
    sfname: *mut u8,
    eap: *mut Exarg,
    newlnum: i32,
    flags: i32,
    oldwin: *mut c_void,
) -> i32 {
    unsafe { reovim_do_ecmd(fnum, ffname, sfname, eap, newlnum, flags, oldwin) }
}

/// # Safety
/// `eap` is a live Ex command argument.
#[unsafe(export_name = "ex_append")]
pub unsafe extern "C-unwind" fn retired_ex_append(eap: *mut Exarg) {
    unsafe { reovim_ex_append(eap) }
}

/// # Safety
/// `eap` is a live Ex command argument.
#[unsafe(export_name = "ex_change")]
pub unsafe extern "C-unwind" fn retired_ex_change(eap: *mut Exarg) {
    unsafe { reovim_ex_change(eap, &raw const reovim_printing_host) }
}

/// # Safety
/// `eap` is a live Ex command argument.
#[unsafe(export_name = "ex_z")]
pub unsafe extern "C-unwind" fn retired_ex_z(eap: *mut Exarg) {
    unsafe { reovim_ex_z(eap, &raw const reovim_printing_host) }
}

/// # Safety
/// Called on the editor thread.
pub unsafe extern "C-unwind" fn retired_check_secure() -> bool {
    unsafe { reovim_write_secure(&raw const reovim_write_host) }
}

/// # Safety
/// `ret_sub` is a valid writable `SubReplacementString`.
pub unsafe extern "C" fn retired_sub_get_replacement(ret_sub: *mut Replacement) {
    unsafe { reovim_sub_get(ret_sub) }
}

/// # Safety
/// `sub` follows the ownership contract of `sub_set_replacement`.
pub unsafe extern "C" fn retired_sub_set_replacement(sub: Replacement) {
    unsafe { reovim_sub_set(sub) }
}

/// # Safety
/// Called on the editor thread.
pub unsafe extern "C-unwind" fn retired_do_sub_msg(count_only: bool) -> bool {
    unsafe { reovim_sub_message(count_only, &raw const reovim_printing_host) }
}

/// # Safety
/// `eap` is a live Ex command argument.
#[unsafe(export_name = "ex_global")]
pub unsafe extern "C-unwind" fn retired_ex_global(eap: *mut Exarg) {
    unsafe { reovim_ex_global(eap) }
}

/// # Safety
/// `cmd` is a NUL-terminated command string.
pub unsafe extern "C-unwind" fn retired_global_exe(cmd: *mut u8) {
    unsafe { reovim_global_execute(cmd, &raw const reovim_printing_host) }
}

/// # Safety
/// Called on the editor thread.
pub unsafe extern "C-unwind" fn retired_prepare_tagpreview(undo_sync: bool) -> bool {
    unsafe { reovim_tag_prepare_preview(undo_sync, &raw const reovim_printing_host) }
}

/// # Safety
/// `eap` is a live Ex command argument.
#[unsafe(export_name = "ex_substitute")]
pub unsafe extern "C-unwind" fn retired_ex_substitute(eap: *mut Exarg) {
    unsafe { reovim_ex_substitute_entry(eap) }
}

/// # Safety
/// `eap` is a live Ex command argument.
#[unsafe(export_name = "ex_substitute_preview")]
pub unsafe extern "C-unwind" fn retired_ex_substitute_preview(
    eap: *mut Exarg,
    cmdpreview_ns: i32,
    cmdpreview_bufnr: i32,
) -> i32 {
    unsafe { reovim_ex_substitute_preview_entry(eap, cmdpreview_ns, cmdpreview_bufnr) }
}

/// # Safety
/// Arguments follow the C contract of `skip_vimgrep_pat`.
pub unsafe extern "C" fn retired_skip_vimgrep_pat(
    p: *mut u8,
    s_out: *mut *mut u8,
    flags: *mut i32,
) -> *mut u8 {
    unsafe { reovim_vimgrep_pattern(p, s_out, flags) }
}

/// # Safety
/// `eap` is a live Ex command argument.
#[unsafe(export_name = "ex_oldfiles")]
pub unsafe extern "C-unwind" fn retired_ex_oldfiles(eap: *mut Exarg) {
    unsafe { reovim_ex_oldfiles(eap) }
}

// ============================================================================
// Exported C entry points from `ex_cmds2.c` (22 functions).
// ============================================================================

/// # Safety
/// `eap` is a live Ex command argument.
#[unsafe(export_name = "ex_ruby")]
pub unsafe extern "C-unwind" fn retired_ex_ruby(eap: *mut Exarg) {
    unsafe { reovim_script_host_execute(s(c"ruby"), eap, &raw const reovim_buffer_command_host) }
}

/// # Safety
/// `eap` is a live Ex command argument.
#[unsafe(export_name = "ex_rubyfile")]
pub unsafe extern "C-unwind" fn retired_ex_rubyfile(eap: *mut Exarg) {
    unsafe { reovim_script_host_file(s(c"ruby"), eap, &raw const reovim_buffer_command_host) }
}

/// # Safety
/// `eap` is a live Ex command argument.
#[unsafe(export_name = "ex_rubydo")]
pub unsafe extern "C-unwind" fn retired_ex_rubydo(eap: *mut Exarg) {
    unsafe { reovim_script_host_range(s(c"ruby"), eap, &raw const reovim_buffer_command_host) }
}

/// # Safety
/// `eap` is a live Ex command argument.
#[unsafe(export_name = "ex_python3")]
pub unsafe extern "C-unwind" fn retired_ex_python3(eap: *mut Exarg) {
    unsafe { reovim_script_host_execute(s(c"python3"), eap, &raw const reovim_buffer_command_host) }
}

/// # Safety
/// `eap` is a live Ex command argument.
#[unsafe(export_name = "ex_py3file")]
pub unsafe extern "C-unwind" fn retired_ex_py3file(eap: *mut Exarg) {
    unsafe { reovim_script_host_file(s(c"python3"), eap, &raw const reovim_buffer_command_host) }
}

/// # Safety
/// `eap` is a live Ex command argument.
#[unsafe(export_name = "ex_pydo3")]
pub unsafe extern "C-unwind" fn retired_ex_pydo3(eap: *mut Exarg) {
    unsafe { reovim_script_host_range(s(c"python3"), eap, &raw const reovim_buffer_command_host) }
}

/// # Safety
/// `eap` is a live Ex command argument.
#[unsafe(export_name = "ex_perl")]
pub unsafe extern "C-unwind" fn retired_ex_perl(eap: *mut Exarg) {
    unsafe { reovim_script_host_execute(s(c"perl"), eap, &raw const reovim_buffer_command_host) }
}

/// # Safety
/// `eap` is a live Ex command argument.
#[unsafe(export_name = "ex_perlfile")]
pub unsafe extern "C-unwind" fn retired_ex_perlfile(eap: *mut Exarg) {
    unsafe { reovim_script_host_file(s(c"perl"), eap, &raw const reovim_buffer_command_host) }
}

/// # Safety
/// `eap` is a live Ex command argument.
#[unsafe(export_name = "ex_perldo")]
pub unsafe extern "C-unwind" fn retired_ex_perldo(eap: *mut Exarg) {
    unsafe { reovim_script_host_range(s(c"perl"), eap, &raw const reovim_buffer_command_host) }
}

/// # Safety
/// `buf` is a live Neovim buffer.
#[unsafe(export_name = "autowrite")]
pub unsafe extern "C-unwind" fn retired_autowrite(buf: *mut c_void, forceit: bool) -> i32 {
    unsafe { reovim_cmd_autowrite(buf, forceit, &raw const reovim_buffer_command_host) }
}

/// # Safety
/// Called on the editor thread.
pub unsafe extern "C-unwind" fn retired_autowrite_all() {
    unsafe { reovim_cmd_autowrite_all(&raw const reovim_buffer_command_host) }
}

/// # Safety
/// `buf` is a live Neovim buffer.
pub unsafe extern "C-unwind" fn retired_check_changed(buf: *mut c_void, flags: i32) -> bool {
    unsafe { reovim_cmd_check_changed(buf, flags, &raw const reovim_buffer_command_host) }
}

/// # Safety
/// `buf` is a live Neovim buffer.
pub unsafe extern "C-unwind" fn retired_dialog_changed(buf: *mut c_void, checkall: bool) {
    unsafe { reovim_cmd_dialog_changed(buf, checkall, &raw const reovim_buffer_command_host) }
}

/// # Safety
/// `buf` is a live Neovim terminal buffer.
pub unsafe extern "C-unwind" fn retired_dialog_close_terminal(buf: *mut c_void) -> bool {
    unsafe { reovim_cmd_close_terminal(buf, &raw const reovim_buffer_command_host) }
}

/// # Safety
/// `buf` is a live Neovim buffer.
pub unsafe extern "C-unwind" fn retired_can_abandon(buf: *mut c_void, forceit: bool) -> bool {
    unsafe { reovim_cmd_can_abandon(buf, forceit, &raw const reovim_buffer_command_host) }
}

/// # Safety
/// Called on the editor thread.
pub unsafe extern "C-unwind" fn retired_check_changed_any(hidden: bool, unload: bool) -> bool {
    unsafe { reovim_cmd_changed_any(hidden, unload, &raw const reovim_buffer_command_host) }
}

/// # Safety
/// Called on the editor thread.
pub unsafe extern "C-unwind" fn retired_check_fname() -> i32 {
    unsafe { reovim_cmd_check_filename(&raw const reovim_buffer_command_host) }
}

/// # Safety
/// `buf` is a live Neovim buffer.
pub unsafe extern "C-unwind" fn retired_buf_write_all(buf: *mut c_void, forceit: bool) -> i32 {
    unsafe { reovim_cmd_write_all(buf, forceit, &raw const reovim_buffer_command_host) }
}

/// # Safety
/// `eap` is a live Ex command argument.
#[unsafe(export_name = "ex_listdo")]
pub unsafe extern "C-unwind" fn retired_ex_listdo(eap: *mut Exarg) {
    unsafe { reovim_ex_listdo(eap, &raw const reovim_buffer_command_host) }
}

/// # Safety
/// `eap` is a live Ex command argument.
#[unsafe(export_name = "ex_compiler")]
pub unsafe extern "C-unwind" fn retired_ex_compiler(eap: *mut Exarg) {
    unsafe { reovim_ex_compiler(eap, &raw const reovim_buffer_command_host) }
}

/// # Safety
/// `eap` is a live Ex command argument.
#[unsafe(export_name = "ex_checktime")]
pub unsafe extern "C-unwind" fn retired_ex_checktime(eap: *mut Exarg) {
    unsafe { reovim_ex_checktime(eap, &raw const reovim_buffer_command_host) }
}

/// # Safety
/// `eap` is a live Ex command argument.
#[unsafe(export_name = "ex_drop")]
pub unsafe extern "C-unwind" fn retired_ex_drop(eap: *mut Exarg) {
    unsafe { reovim_ex_drop(eap, &raw const reovim_buffer_command_host) }
}
