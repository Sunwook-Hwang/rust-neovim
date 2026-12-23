//! Retired `ex_cmds.c` and `ex_cmds2.c` (REOVIM_RUST_CORE): all 37 C entry points and 11 host
//! tables from `ex_cmds.c`, plus all 22 C entry points and `reovim_buffer_command_host` from
//! `ex_cmds2.c`, along with their file-scope state, offset/id tables, and static C callbacks.
#![allow(unused_imports, non_upper_case_globals, non_snake_case)]

use crate::command::{
    buffer_commands::BufferReference, dispatch::NativeModifiers, line_editing::reovim_do_ascii,
    ranges::Exarg, substitution::Replacement,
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
    cell::{Cell, UnsafeCell},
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
use crate::filesystem::operations::os_file_mkdir;
pub(crate) use crate::filesystem::operations::reovim_os_remove as os_remove;
pub(super) use crate::fold::retired::entry_foldMoveRange as foldMoveRange;
pub(super) use crate::fold::retired::entry_foldUpdate as foldUpdate;
pub(super) use crate::fold::retired::entry_foldUpdateAll as foldUpdateAll;
pub(super) use crate::fold::retired::entry_hasAnyFolding as hasAnyFolding;
pub(super) use crate::options::option_retired::c_buf_copy_options as buf_copy_options;
pub(super) use crate::options::option_retired::c_get_fileformat as get_fileformat;
pub(super) use crate::options::option_retired::c_shortmess as shortmess;
pub(super) use crate::paths::retired::entry_invocation_path_tail as invocation_path_tail;
use crate::paths::retired::entry_vim_full_name;
pub(super) use crate::storage::buffer_retired::bt_dontwrite_msg;
pub(super) use crate::storage::buffer_retired::buflist_findname;
pub(super) use crate::storage::buffer_retired::fileinfo;
pub(super) use crate::storage::buffer_retired::fname_expand;
pub(super) use crate::storage::buffer_retired::otherfile;
pub(super) use crate::storage::undo::retired::entry_bufIsChanged as bufIsChanged;
pub(super) use crate::upcalls_edit::reovim_upcall_l5c_changed_line_abv_curs as changed_line_abv_curs;
pub(super) use crate::upcalls_edit::reovim_upcall_l5c_do_check_cursorbind as do_check_cursorbind;
pub(super) use crate::upcalls_edit::reovim_upcall_l5c_scrolldown_clamp as scrolldown_clamp;
pub(super) use crate::upcalls_edit::reovim_upcall_l5c_scrollup_clamp as scrollup_clamp;
pub(super) use crate::upcalls_edit::reovim_upcall_l5e_i_get_indent as get_indent;
pub(super) use crate::upcalls_edit::reovim_upcall_l5e_i_get_indent_lnum as get_indent_lnum;
pub(super) use crate::upcalls_edit::reovim_upcall_l5e_m_adjust as mark_adjust;
pub(super) use crate::upcalls_edit::reovim_upcall_l5e_m_adjust_nofold as mark_adjust_nofold;
pub(super) use crate::upcalls_edit::reovim_upcall_l5e_m_setpcmark as setpcmark;
pub(super) use crate::upcalls_edit::reovim_upcall_l5i_nm_reset_visual as reset_VIsual;
pub(super) use crate::upcalls_l5_cursor::reovim_upcall_l5c_changed_window_setting as changed_window_setting;
pub(super) use crate::upcalls_l5_cursor::reovim_upcall_l5c_check_cursor as check_cursor;
pub(super) use crate::upcalls_l5_cursor::reovim_upcall_l5c_check_cursor_col as check_cursor_col;
pub(super) use crate::upcalls_l5_cursor::reovim_upcall_l5c_check_cursor_lnum as check_cursor_lnum;
pub(super) use crate::upcalls_l5_cursor::reovim_upcall_l5c_check_pos as check_pos;
pub(super) use crate::upcalls_l5_cursor::reovim_upcall_l5c_get_cursor_line_ptr as get_cursor_line_ptr;
pub(super) use crate::upcalls_l5_cursor::reovim_upcall_l5c_get_cursor_pos_ptr as get_cursor_pos_ptr;
pub(super) use crate::upcalls_l5_cursor::reovim_upcall_l5c_getvcol as getvcol;
pub(super) use crate::upcalls_l5_cursor::reovim_upcall_l5c_invalidate_botline_win as invalidate_botline_win;
pub(super) use crate::upcalls_l5_cursor::reovim_upcall_l5c_plines_m_win_fill as plines_m_win_fill;
pub(super) use crate::upcalls_l5_edit::reovim_upcall_l5e_i_set_indent as set_indent;
pub(super) use crate::upcalls_l5_input::reovim_upcall_l5i_buf_append_redobuff as AppendToRedobuff;
pub(super) use crate::upcalls_l5_input::reovim_upcall_l5i_buf_append_redobuff_lit as AppendToRedobuffLit;
pub(super) use crate::upcalls_ui::reovim_upcall_l6u_cursor_goto as ui_cursor_goto;
pub(super) use crate::value::expression::text::retired::entry_rem_backslash as rem_backslash;
pub(super) use crate::value::expression::text::retired::entry_transchar_nonprint as transchar_nonprint;
pub(super) use crate::value::expression::text::retired::entry_vim_is_idc as vim_isIDc;
pub(super) use crate::value::expression::text::retired::entry_vim_isprintc as vim_isprintc;
#[inline]
pub(super) fn add_win_cmd_modifiers(
    buf: *mut u8,
    cmod: *const NativeModifiers,
    multi_mods: *mut bool,
) -> usize {
    // SAFETY: `buf`, `cmod`, and `multi_mods` are valid main-thread pointers.
    unsafe {
        crate::completion::user_context::usercmd_retired::add_win_cmd_modifiers(
            buf,
            cmod.cast(),
            multi_mods,
        )
    }
}
pub(super) use crate::command::help::retired::prepare_help_buffer;
pub(super) use crate::storage::buffer_retired::bt_dontwrite;
pub(super) use crate::storage::buffer_retired::buf_clear_file;
pub(super) use crate::storage::buffer_retired::buf_hide;
pub(super) use crate::storage::buffer_retired::buf_valid;
pub(super) use crate::storage::buffer_retired::buflist_altfpos;
pub(super) use crate::storage::buffer_retired::buflist_findnr;
pub(super) use crate::storage::buffer_retired::bufref_valid;
pub(super) use crate::storage::buffer_retired::get_winopts;
pub(super) use crate::storage::buffer_retired::set_bufref;
pub(super) use crate::upcalls_l4_display::reovim_upcall_l4d_diff_buf_add as diff_buf_add;
pub(super) use crate::upcalls_l4_display::reovim_upcall_l4d_diff_invalidate as diff_invalidate;
pub(super) use crate::upcalls_l6_grid::reovim_upcall_l6g_terminal_check_size as terminal_check_size;
pub(super) use crate::value::window::retired::check_lnums;
pub(super) use crate::value::window::retired::curwin_init;
pub(super) use crate::value::window::retired::win_valid_any_tab;
#[inline]
pub(super) fn buf_spname(buf: *mut c_void) -> *const u8 {
    // SAFETY: Caller passes a valid `buf_T*` on the editor main thread.
    unsafe {
        (crate::storage::buffer_retired::buf_spname(buf))
            .cast_const()
            .cast()
    }
}
pub(super) use crate::arglist::retired::editing_arg_idx;
pub(super) use crate::completion::ex_getln_retired::c_gotocmdline as gotocmdline;
pub(super) use crate::regex::entry_re_multiline as re_multiline;
pub(super) use crate::regex::entry_vim_regfree as vim_regfree;
pub(super) use crate::upcalls_edit::reovim_upcall_l5i_os_fast_breakcheck as fast_breakcheck;
pub(super) use crate::value::mbyte::retired::utf_iscomposing_first;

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
pub(super) fn set_option_direct(
    option: i32,
    value: super::sub_preview::OptVal,
    flags: i32,
    sid: i32,
) {
    let value = crate::options::OptionValue {
        kind: value.kind,
        data: crate::options::OptionData {
            string: crate::options::OptionString {
                data: value.data.data.cast(),
                size: value.data.size,
            },
        },
    };
    // SAFETY: Main-thread option update with valid option ID and value payload.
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
pub(super) use crate::upcalls_features::reovim_upcall_feat_qf_ex_cc as ex_cc;
pub(super) use crate::upcalls_features::reovim_upcall_feat_qf_ex_cnext as ex_cnext;
pub(super) use crate::upcalls_l5_input::reovim_upcall_l5i_dig_keymap_init as keymap_init;
pub(super) use crate::upcalls_l5_input::reovim_upcall_l5i_prompt_for_input as prompt_for_input;
pub(super) use crate::value::window::retired::check_can_set_curbuf_forceit;

pub(super) use crate::completion::ex_getln_retired::c_getcmdline_prompt as getcmdline_prompt;
pub(super) use crate::value::window::frame::buf_write_entry as buf_write;

// ============================================================================
// Thread-local mutable state previously in `ex_cmds.c`.
// ============================================================================

pub(super) struct ExCmdsRuntimeState {
    sort_lc: Cell<bool>,
    sort_ic: Cell<bool>,
    prevcmd: Cell<*mut u8>,
    global_need_msg_kind: Cell<bool>,
    append_indent: Cell<Option<i32>>,
    old_sub: UnsafeCell<Replacement>,
    global_need_beginline: Cell<bool>,
}

impl ExCmdsRuntimeState {
    const fn new() -> Self {
        Self {
            sort_lc: Cell::new(false),
            sort_ic: Cell::new(false),
            prevcmd: Cell::new(ptr::null_mut()),
            global_need_msg_kind: Cell::new(false),
            append_indent: Cell::new(Some(0)),
            old_sub: UnsafeCell::new(Replacement {
                sub: ptr::null_mut(),
                timestamp: 0,
                additional_data: ptr::null_mut(),
            }),
            global_need_beginline: Cell::new(false),
        }
    }
}

std::thread_local! {
    static EX_CMDS_STATE: ExCmdsRuntimeState = const { ExCmdsRuntimeState::new() };
}

impl ExCmdsRuntimeState {
    /// Forgets the `i` and `l` flags of the last `:sort` or `:uniq`.
    pub(super) fn reset_sort_mode() {
        EX_CMDS_STATE.with(|s| {
            s.sort_ic.set(false);
            s.sort_lc.set(false);
        });
    }
    pub(super) fn set_sort_ignore_case() {
        EX_CMDS_STATE.with(|s| s.sort_ic.set(true));
    }
    pub(super) fn set_sort_locale() {
        EX_CMDS_STATE.with(|s| s.sort_lc.set(true));
    }
}

#[inline]
fn prevcmd_ptr() -> *mut *mut u8 {
    EX_CMDS_STATE.with(|s| s.prevcmd.as_ptr())
}

#[cfg(feature = "exitfree")]
pub(crate) fn free_prev_shellcmd() {
    // SAFETY: `prevcmd_ptr()` points to the thread-local previous shell command allocation.
    unsafe { crate::allocation::xfree((*prevcmd_ptr()).cast()) }
}

/// Takes the indent `:change` left for the first line `:append` reads, if any.
pub(super) fn take_append_indent() -> Option<i32> {
    EX_CMDS_STATE.with(|s| s.append_indent.replace(None))
}

pub(super) fn set_append_indent(indent: i32) {
    EX_CMDS_STATE.with(|s| s.append_indent.set(Some(indent)));
}

#[inline]
fn old_sub_ptr() -> *mut Replacement {
    EX_CMDS_STATE.with(|s| s.old_sub.get())
}

// ============================================================================
// Verified offset and id tables (probed against build/reovim headers).
// ============================================================================

static reovim_substitution_ids: [i32; 4] = [2, 1, 2, 4];

pub(super) static reovim_printing_ids: [i32; 16] =
    [373, 229, 63, 2, 1, 2048, 5, 13, 102, -6, 49, 2, 1, 1, 4, 1];

pub(super) static reovim_write_ids: [i32; 14] = [2, 387, 5, 4, 8, 256, 70, 1, 2, 0, -1, 6, 1, 8];

static reovim_write_controller_ids: [i32; 13] = [128, 2, 8, 16, 79, 64, 387, 65, 5, 4, 0, 538, 533];

static reovim_shell_controller_ids: [i32; 13] =
    [100, 101, 2048, 4, 16, 32, 10, 1, 2, 512, 82, 0, 5];

static reovim_file_edit_ids: [i32; 21] = [
    256, 130, 1, 2, 7, 1, 2, 4, 32, 1, 128, 2, 8, 3, 16, 6, 5, 79, 70, 40, 49,
];

pub(super) static reovim_buffer_command_ids: [i32; 23] = [
    128, 26, 2, 0, 528, 455, 10, 40, 62, 228, 66, 234, 512, 1, 3, 4096, 1, 49, 1, 404, 161, 1, 110,
];

// ============================================================================
// Static C callbacks previously in `ex_cmds.c` and `ex_cmds2.c`.
// ============================================================================

pub(super) use super::write_commands::reovim_write_deleted as delbuf_msg;

pub(super) extern "C" fn reovim_file_edit_case(text: *mut u8) {
    #[cfg(any(target_os = "macos", windows))]
    // SAFETY: Caller passes a valid writable NUL-terminated path buffer.
    unsafe {
        path_fix_case(text);
    }
    #[cfg(not(any(target_os = "macos", windows)))]
    let _ = text;
}

pub(super) extern "C-unwind" fn reovim_file_edit_autocmd_retval(
    event: i32,
    buffer: *mut c_void,
    result: *mut i32,
) {
    // SAFETY: Caller passes a valid `buf_T*` and writable `result` pointer on the editor thread.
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

pub(super) use crate::fileio::retired::c_buf_check_timestamp as reovim_buffer_check_timestamp;

pub(super) use crate::paths::retired::entry_vim_full_name as reovim_buffer_full_name;

// ============================================================================
// Exported host tables.
// ============================================================================

// SAFETY: these host tables are immutable and their pointers name process-lifetime objects.

/// Former `SubstitutionHost` fields, read directly from the Native globals they named.
pub(crate) mod substitution_native {
    use super::*;
    pub(crate) fn replacement() -> *mut Replacement {
        old_sub_ptr()
    }
    pub(crate) fn previous() -> *mut *mut u8 {
        prevcmd_ptr()
    }
    pub(crate) fn global_default() -> i32 {
        crate::startup::globals_retired::p_gd.int(0)
    }
    pub(crate) fn ids() -> *const i32 {
        (&raw const reovim_substitution_ids).cast()
    }
    pub(crate) fn id(i: usize) -> i32 {
        reovim_substitution_ids[i]
    }
    pub(crate) fn shell() -> *const *mut u8 {
        crate::startup::globals_retired::p_sh
            .get()
            .cast_const()
            .cast::<*mut u8>()
    }
    pub(crate) fn shell_quote() -> *const *mut u8 {
        crate::startup::globals_retired::p_shq
            .get()
            .cast_const()
            .cast::<*mut u8>()
    }
    pub(crate) fn shell_redir() -> *const *mut u8 {
        crate::startup::globals_retired::p_srr
            .get()
            .cast_const()
            .cast::<*mut u8>()
    }
}

pub(super) extern "C" fn reovim_linetabsize_str(s: *mut u8) -> i32 {
    // SAFETY: Caller passes a valid NUL-terminated string on the editor main thread.
    unsafe { crate::upcalls_l5_cursor::reovim_upcall_l5c_linetabsize_col(0, s) }
}

pub(crate) mod printing_native {
    use super::*;

    #[inline(always)]
    pub(crate) fn ids() -> *const i32 {
        (&raw const reovim_printing_ids).cast()
    }
    pub(crate) fn need_kind() -> bool {
        EX_CMDS_STATE.with(|s| s.global_need_msg_kind.get())
    }
    pub(crate) fn set_need_kind(needed: bool) {
        EX_CMDS_STATE.with(|s| s.global_need_msg_kind.set(needed));
    }
    pub(crate) fn need_begin() -> bool {
        EX_CMDS_STATE.with(|s| s.global_need_beginline.get())
    }
    pub(crate) fn set_need_begin(needed: bool) {
        EX_CMDS_STATE.with(|s| s.global_need_beginline.set(needed));
    }
    #[inline(always)]
    pub(crate) fn report() -> i64 {
        crate::startup::globals_retired::p_report.long(0)
    }
    #[inline(always)]
    pub(crate) fn message_buffer() -> *mut u8 {
        crate::startup::globals_retired::msg_buf.get().cast::<u8>()
    }
    #[inline(always)]
    pub(crate) fn rows() -> i32 {
        crate::startup::globals_retired::Rows.int(0)
    }
    #[inline(always)]
    pub(crate) fn columns() -> i32 {
        crate::startup::globals_retired::Columns.int(0)
    }
    #[inline(always)]
    pub(crate) fn window_height() -> i64 {
        crate::startup::globals_retired::p_window.long(0)
    }
    #[inline(always)]
    pub(crate) fn set_window_height(value: i64) {
        crate::startup::globals_retired::p_window.set_long(0, value);
    }
    #[inline(always)]
    pub(crate) fn modifier_flags() -> i32 {
        crate::startup::globals_retired::cmdmod.int(core::mem::offset_of!(
            crate::command::dispatch::NativeModifiers,
            flags
        ))
    }
    pub(crate) fn locale_sort() -> bool {
        EX_CMDS_STATE.with(|s| s.sort_lc.get())
    }
    pub(crate) fn ignore_case_sort() -> bool {
        EX_CMDS_STATE.with(|s| s.sort_ic.get())
    }
}

pub(crate) mod write_native {
    use super::*;

    #[inline(always)]
    pub(crate) fn ids() -> *const i32 {
        (&raw const reovim_write_ids).cast()
    }
    #[inline(always)]
    pub(crate) fn new_buffer() -> *mut BufferReference {
        crate::startup::globals_retired::au_new_curbuf
            .get()
            .cast::<BufferReference>()
    }
}

/// Former `WriteControllerHost` fields, read directly from the Native globals they named.
pub(crate) mod write_controller_native {
    use super::*;

    pub(crate) fn ids() -> *const i32 {
        (&raw const reovim_write_controller_ids).cast()
    }
    pub(crate) fn id(i: usize) -> i32 {
        reovim_write_controller_ids[i]
    }
    pub(crate) fn write_any() -> i32 {
        crate::startup::globals_retired::p_wa.int(0)
    }
    pub(crate) fn cpoptions() -> *const *mut u8 {
        crate::startup::globals_retired::p_cpo
            .get()
            .cast_const()
            .cast::<*mut u8>()
    }
    pub(crate) fn directory() -> *const *mut u8 {
        crate::startup::globals_retired::p_dir
            .get()
            .cast_const()
            .cast::<*mut u8>()
    }
    pub(crate) const PATH_SIZE: usize = MAXPATHL;
}

/// Former `ShellControllerHost` fields, read directly from the Native globals they named.
pub(crate) mod shell_native {
    use super::*;
    pub(crate) fn modifiers() -> *mut NativeModifiers {
        crate::startup::globals_retired::cmdmod
            .get()
            .cast::<NativeModifiers>()
    }
    pub(crate) fn ids() -> *const i32 {
        (&raw const reovim_shell_controller_ids).cast()
    }
    pub(crate) fn id(i: usize) -> i32 {
        reovim_shell_controller_ids[i]
    }
    pub(crate) fn warning() -> i32 {
        crate::startup::globals_retired::p_warn.int(0)
    }
    pub(crate) fn temp_files() -> i32 {
        crate::startup::globals_retired::p_stmp.int(0)
    }
}

/// Former `FileEditHost` fields, read directly from the Native globals they named.
pub(crate) mod file_edit_native {
    use super::*;
    pub(crate) const INSENSITIVE: bool = cfg!(any(target_os = "macos", windows));
    #[inline]
    pub(crate) fn id(index: usize) -> i32 {
        reovim_file_edit_ids[index]
    }
    #[inline]
    pub(crate) fn scrolloff() -> i64 {
        crate::startup::globals_retired::p_so.long(0)
    }
    #[inline(always)]
    pub(crate) fn set_scrolloff(value: i64) {
        crate::startup::globals_retired::p_so.set_long(0, value);
    }
    #[inline]
    pub(crate) fn startofline() -> i32 {
        crate::startup::globals_retired::p_sol.int(0)
    }
    #[inline]
    pub(crate) fn undo_reload() -> i64 {
        crate::startup::globals_retired::p_ur.long(0)
    }
    #[inline]
    pub(crate) fn command_window_buffer() -> *const *mut c_void {
        crate::startup::globals_retired::cmdwin_buf
            .get()
            .cast_const()
            .cast::<*mut c_void>()
    }
    #[inline]
    pub(crate) fn command_window() -> *mut *mut c_void {
        crate::startup::globals_retired::cmdwin_win
            .get()
            .cast::<*mut c_void>()
    }
    #[inline]
    pub(crate) fn command_window_old() -> *mut *mut c_void {
        crate::startup::globals_retired::cmdwin_old_curwin
            .get()
            .cast::<*mut c_void>()
    }
    #[inline]
    pub(crate) fn new_autocmd_buffer() -> *mut BufferReference {
        crate::startup::globals_retired::au_new_curbuf
            .get()
            .cast::<BufferReference>()
    }
}

// ============================================================================
// Exported C entry points from `ex_cmds.c` (37 functions).
// ============================================================================

/// # Safety
/// Called from Neovim C command dispatch on the editor thread.
#[unsafe(export_name = "do_ascii")]
pub unsafe extern "C-unwind" fn retired_do_ascii(_eap: *mut Exarg) {
    reovim_do_ascii();
}

crate::ex_cmd!(ex_align, super::printing::reovim_ex_align);
crate::ex_cmd!(ex_sort, super::sorting::reovim_ex_sort);
crate::ex_cmd!(ex_uniq, super::sorting::reovim_ex_uniq);
pub use crate::command::buffer_commands::reovim_cmd_check_filename as retired_check_fname;
pub(crate) use crate::command::buffer_commands::{
    reovim_cmd_autowrite as retired_autowrite, reovim_cmd_check_changed as retired_check_changed,
};
pub use crate::command::file_edit::reovim_do_ecmd as retired_do_ecmd;
pub(crate) use crate::command::line_editing::reovim_do_move as retired_do_move;
pub use crate::command::printing::reovim_tag_prepare_preview as retired_prepare_tagpreview;
pub(crate) use crate::command::printing::{
    reovim_ex_copy as retired_ex_copy, reovim_global_execute as retired_global_exe,
    reovim_print_line as retired_print_line,
    reovim_print_line_body as retired_print_line_no_prefix,
    reovim_set_swapcommand as retired_set_swapcommand,
};
pub(crate) use crate::command::shell_controller::reovim_do_bang as retired_do_bang;
pub use crate::command::substitution::reovim_sub_get as retired_sub_get_replacement;
pub(crate) use crate::command::substitution::{
    reovim_sub_set as retired_sub_set_replacement,
    reovim_vimgrep_pattern as retired_skip_vimgrep_pat,
};
pub(crate) use crate::command::write_commands::reovim_write_getfile as retired_getfile;
pub use crate::command::write_commands::reovim_write_secure as retired_check_secure;
pub(crate) use crate::command::write_controller::reovim_do_write as retired_do_write;

crate::ex_cmd!(ex_file, super::write_commands::reovim_ex_file);
crate::ex_cmd!(ex_update, super::write_commands::reovim_ex_update);
crate::ex_cmd!(ex_write, super::write_commands::reovim_ex_write);
crate::ex_cmd!(ex_wnext, super::write_commands::reovim_ex_wnext);
crate::ex_cmd!(do_wqall, super::write_controller::reovim_do_wqall);
crate::ex_cmd!(ex_append, super::line_editing::reovim_ex_append);
crate::ex_cmd!(ex_change, super::printing::reovim_ex_change);
crate::ex_cmd!(ex_z, super::printing::reovim_ex_z);
crate::ex_cmd!(ex_global, super::global::reovim_ex_global);
crate::ex_cmd!(ex_substitute, super::global::reovim_ex_substitute_entry);
crate::ex_cmd!(
    ex_substitute_preview,
    super::global::reovim_ex_substitute_preview_entry,
    (namespace: i32, buffer: i32) -> i32
);

crate::ex_cmd!(ex_oldfiles, super::global::reovim_ex_oldfiles);
// ============================================================================
// Exported C entry points from `ex_cmds2.c` (22 functions).
// ============================================================================

crate::ex_cmd!(ex_ruby, super::buffer_commands::reovim_ex_ruby);
crate::ex_cmd!(ex_rubyfile, super::buffer_commands::reovim_ex_rubyfile);
crate::ex_cmd!(ex_rubydo, super::buffer_commands::reovim_ex_rubydo);
crate::ex_cmd!(ex_python3, super::buffer_commands::reovim_ex_python3);
crate::ex_cmd!(ex_py3file, super::buffer_commands::reovim_ex_py3file);
crate::ex_cmd!(ex_pydo3, super::buffer_commands::reovim_ex_pydo3);
crate::ex_cmd!(ex_perl, super::buffer_commands::reovim_ex_perl);
crate::ex_cmd!(ex_perlfile, super::buffer_commands::reovim_ex_perlfile);
crate::ex_cmd!(ex_perldo, super::buffer_commands::reovim_ex_perldo);
crate::ex_cmd!(ex_listdo, super::buffer_commands::reovim_ex_listdo);
crate::ex_cmd!(ex_compiler, super::buffer_commands::reovim_ex_compiler);
crate::ex_cmd!(ex_checktime, super::buffer_commands::reovim_ex_checktime);
crate::ex_cmd!(ex_drop, super::buffer_commands::reovim_ex_drop);
