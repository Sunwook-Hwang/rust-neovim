//! Retired `ex_cmds.c` and `ex_cmds2.c` (REOVIM_RUST_CORE): all 37 C entry points and 11 host
//! tables from `ex_cmds.c`, plus all 22 C entry points and `reovim_buffer_command_host` from
//! `ex_cmds2.c`, along with their file-scope state, offset/id tables, and static C callbacks.
#![allow(unused_imports, non_upper_case_globals, non_snake_case)]

use crate::command::{
    buffer_commands::{
        BufferReference, reovim_cmd_autowrite, reovim_cmd_autowrite_all, reovim_cmd_can_abandon,
        reovim_cmd_changed_any, reovim_cmd_check_changed, reovim_cmd_check_filename,
        reovim_cmd_close_terminal, reovim_cmd_dialog_changed, reovim_cmd_write_all,
        reovim_ex_checktime, reovim_ex_compiler, reovim_ex_drop, reovim_ex_listdo,
        reovim_script_host_execute, reovim_script_host_file, reovim_script_host_range,
    },
    dispatch::NativeModifiers,
    file_edit::reovim_do_ecmd,
    global::{
        reovim_ex_global, reovim_ex_oldfiles, reovim_ex_substitute_entry,
        reovim_ex_substitute_preview_entry,
    },
    line_editing::{reovim_do_ascii, reovim_do_move, reovim_ex_append},
    printing::{
        reovim_ex_align, reovim_ex_change, reovim_ex_copy, reovim_ex_z, reovim_global_execute,
        reovim_print_line, reovim_print_line_body, reovim_set_swapcommand, reovim_sub_message,
        reovim_tag_prepare_preview,
    },
    ranges::Exarg,
    shell_controller::{reovim_do_bang, reovim_do_shell},
    sorting::{reovim_ex_sort, reovim_ex_uniq},
    substitution::{
        Replacement, reovim_filter_append_redir, reovim_filter_command, reovim_sub_get,
        reovim_sub_set, reovim_vimgrep_pattern,
    },
    write_commands::{
        reovim_ex_file, reovim_ex_update, reovim_ex_wnext, reovim_ex_write, reovim_write_deleted,
        reovim_write_getfile, reovim_write_rename, reovim_write_secure,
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
use reovim_base::SyncCell;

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
pub(super) use crate::upcalls_l5_cursor::reovim_upcall_l5c_changed_line_abv_curs as changed_line_abv_curs;
pub(super) use crate::upcalls_l5_cursor::reovim_upcall_l5c_changed_window_setting as changed_window_setting;
pub(super) use crate::upcalls_l5_cursor::reovim_upcall_l5c_check_cursor as check_cursor;
pub(super) use crate::upcalls_l5_cursor::reovim_upcall_l5c_check_cursor_col as check_cursor_col;
pub(super) use crate::upcalls_l5_cursor::reovim_upcall_l5c_check_cursor_lnum as check_cursor_lnum;
pub(super) use crate::upcalls_l5_cursor::reovim_upcall_l5c_check_pos as check_pos;
pub(super) use crate::upcalls_l5_cursor::reovim_upcall_l5c_do_check_cursorbind as do_check_cursorbind;
pub(super) use crate::upcalls_l5_cursor::reovim_upcall_l5c_get_cursor_line_ptr as get_cursor_line_ptr;
pub(super) use crate::upcalls_l5_cursor::reovim_upcall_l5c_get_cursor_pos_ptr as get_cursor_pos_ptr;
pub(super) use crate::upcalls_l5_cursor::reovim_upcall_l5c_getvcol as getvcol;
pub(super) use crate::upcalls_l5_cursor::reovim_upcall_l5c_invalidate_botline_win as invalidate_botline_win;
pub(super) use crate::upcalls_l5_cursor::reovim_upcall_l5c_plines_m_win_fill as plines_m_win_fill;
pub(super) use crate::upcalls_l5_cursor::reovim_upcall_l5c_scrolldown_clamp as scrolldown_clamp;
pub(super) use crate::upcalls_l5_cursor::reovim_upcall_l5c_scrollup_clamp as scrollup_clamp;
pub(super) use crate::upcalls_l5_edit::reovim_upcall_l5e_i_get_indent as get_indent;
pub(super) use crate::upcalls_l5_edit::reovim_upcall_l5e_i_get_indent_lnum as get_indent_lnum;
pub(super) use crate::upcalls_l5_edit::reovim_upcall_l5e_i_set_indent as set_indent;
pub(super) use crate::upcalls_l5_edit::reovim_upcall_l5e_m_adjust as mark_adjust;
pub(super) use crate::upcalls_l5_edit::reovim_upcall_l5e_m_adjust_nofold as mark_adjust_nofold;
pub(super) use crate::upcalls_l5_edit::reovim_upcall_l5e_m_setpcmark as setpcmark;
pub(super) use crate::upcalls_l5_input::reovim_upcall_l5i_buf_append_redobuff as AppendToRedobuff;
pub(super) use crate::upcalls_l5_input::reovim_upcall_l5i_buf_append_redobuff_lit as AppendToRedobuffLit;
pub(super) use crate::upcalls_l5_input::reovim_upcall_l5i_nm_reset_visual as reset_VIsual;
pub(super) use crate::upcalls_l6_ui::reovim_upcall_l6u_cursor_goto as ui_cursor_goto;
pub(super) use crate::value::expression::text::retired::entry_rem_backslash as rem_backslash;
pub(super) use crate::value::expression::text::retired::entry_transchar_nonprint as transchar_nonprint;
pub(super) use crate::value::expression::text::retired::entry_vim_is_idc as vim_isIDc;
pub(super) use crate::value::expression::text::retired::entry_vim_isprintc as vim_isprintc;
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

pub(super) static sort_lc: SyncCell<bool> = SyncCell::new(false);
pub(super) static sort_ic: SyncCell<bool> = SyncCell::new(false);
static prevcmd: SyncCell<*mut u8> = SyncCell::new(ptr::null_mut());
#[cfg(feature = "exitfree")]
pub(crate) unsafe fn free_prev_shellcmd() {
    unsafe { crate::allocation::xfree((*prevcmd.get()).cast()) }
}
static global_need_msg_kind: SyncCell<bool> = SyncCell::new(false);
pub(super) static append_indent: SyncCell<i32> = SyncCell::new(0);
static old_sub: SyncCell<Replacement> = SyncCell::new(Replacement {
    sub: ptr::null_mut(),
    timestamp: 0,
    additional_data: ptr::null_mut(),
});
static global_need_beginline: SyncCell<i32> = SyncCell::new(0);

// ============================================================================
// Verified offset and id tables (probed against build/reovim headers).
// ============================================================================

static reovim_substitution_ids: [i32; 4] = [2, 1, 2, 4];

static reovim_printing_offsets: [usize; 16] = [
    952, 1008, 10704, 10728, 504, 7704, 7728, 996, 988, 1096, 1136, 824, 1024, 500, 10108, 40,
];
pub(super) static reovim_printing_ids: [i32; 16] =
    [373, 229, 63, 2, 1, 2048, 5, 13, 102, -6, 49, 2, 1, 1, 4, 1];

static reovim_write_offsets: [usize; 8] = [160, 168, 176, 140, 784, 768, 0, 136];
pub(super) static reovim_write_ids: [i32; 14] = [2, 387, 5, 4, 8, 256, 70, 1, 2, 0, -1, 6, 1, 8];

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

pub(super) use super::write_commands::reovim_write_deleted as delbuf_msg;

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

pub(super) use crate::fileio::retired::c_buf_check_timestamp as reovim_buffer_check_timestamp;

pub(super) unsafe extern "C" fn reovim_buffer_full_name(
    fname: *const u8,
    buf: *mut u8,
    len: usize,
    force: bool,
) -> i32 {
    // SAFETY: Caller passes valid NUL-terminated `fname` and writable `buf` of `len` bytes.
    unsafe { entry_vim_full_name(fname, buf, len, force) }
}

// ============================================================================
// Exported host tables.
// ============================================================================

// SAFETY: these host tables are immutable and their pointers name process-lifetime objects.

/// Former `SubstitutionHost` fields, read directly from the Native globals they named.
pub(crate) mod substitution_native {
    use super::*;
    pub(crate) fn replacement() -> *mut Replacement {
        old_sub.get()
    }
    pub(crate) fn previous() -> *mut *mut u8 {
        prevcmd.get()
    }
    pub(crate) fn global_default() -> *const i32 {
        crate::startup::globals_retired::p_gd
            .get()
            .cast_const()
            .cast::<i32>()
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

pub(super) unsafe extern "C" fn reovim_linetabsize_str(s: *mut u8) -> i32 {
    unsafe { crate::upcalls_l5_cursor::reovim_upcall_l5c_linetabsize_col(0, s) }
}

pub(crate) mod printing_native {
    use super::*;

    #[inline(always)]
    pub(crate) fn offsets() -> *const usize {
        (&raw const reovim_printing_offsets).cast()
    }
    #[inline(always)]
    pub(crate) fn ids() -> *const i32 {
        (&raw const reovim_printing_ids).cast()
    }
    #[inline(always)]
    pub(crate) fn silent() -> *mut bool {
        crate::startup::globals_retired::silent_mode
            .get()
            .cast::<bool>()
    }
    #[inline(always)]
    pub(crate) fn info() -> *mut bool {
        crate::startup::globals_retired::info_message
            .get()
            .cast::<bool>()
    }
    #[inline(always)]
    pub(crate) fn busy() -> *mut i32 {
        crate::startup::globals_retired::global_busy
            .get()
            .cast::<i32>()
    }
    #[inline(always)]
    pub(crate) fn need_kind() -> *mut bool {
        global_need_msg_kind.get()
    }
    #[inline(always)]
    pub(crate) fn need_begin() -> *mut i32 {
        global_need_beginline.get()
    }
    #[inline(always)]
    pub(crate) fn did_out() -> *mut bool {
        crate::startup::globals_retired::msg_didout
            .get()
            .cast::<bool>()
    }
    #[inline(always)]
    pub(crate) fn message_col() -> *const i32 {
        crate::startup::globals_retired::msg_col
            .get()
            .cast_const()
            .cast::<i32>()
    }
    #[inline(always)]
    pub(crate) fn scrolled() -> *const i32 {
        crate::startup::globals_retired::msg_scrolled
            .get()
            .cast_const()
            .cast::<i32>()
    }
    #[inline(always)]
    pub(crate) fn report() -> *const i64 {
        crate::startup::globals_retired::p_report
            .get()
            .cast_const()
            .cast::<i64>()
    }
    #[inline(always)]
    pub(crate) fn key_typed() -> *const bool {
        crate::startup::globals_retired::KeyTyped
            .get()
            .cast_const()
            .cast::<bool>()
    }
    #[inline(always)]
    pub(crate) fn interrupted() -> *const bool {
        crate::startup::globals_retired::got_int
            .get()
            .cast_const()
            .cast::<bool>()
    }
    #[inline(always)]
    pub(crate) fn substitutions() -> *mut i32 {
        crate::startup::globals_retired::sub_nsubs
            .get()
            .cast::<i32>()
    }
    #[inline(always)]
    pub(crate) fn sub_lines() -> *mut i32 {
        crate::startup::globals_retired::sub_nlines
            .get()
            .cast::<i32>()
    }
    #[inline(always)]
    pub(crate) fn message_buffer() -> *mut u8 {
        crate::startup::globals_retired::msg_buf.get().cast::<u8>()
    }
    #[inline(always)]
    pub(crate) fn rows() -> *const i32 {
        crate::startup::globals_retired::Rows
            .get()
            .cast_const()
            .cast::<i32>()
    }
    #[inline(always)]
    pub(crate) fn columns() -> *const i32 {
        crate::startup::globals_retired::Columns
            .get()
            .cast_const()
            .cast::<i32>()
    }
    #[inline(always)]
    pub(crate) fn window_height() -> *mut i64 {
        crate::startup::globals_retired::p_window
            .get()
            .cast::<i64>()
    }
    #[inline(always)]
    pub(crate) fn modifier_flags() -> *const i32 {
        (crate::startup::globals_retired::cmdmod
            .get()
            .cast_const()
            .cast::<NativeModifiers>())
        .wrapping_byte_add(CMOD_FLAGS)
        .cast()
    }
    #[inline(always)]
    pub(crate) fn visual_active() -> *const bool {
        crate::startup::globals_retired::VIsual_active
            .get()
            .cast_const()
            .cast::<bool>()
    }
    #[inline(always)]
    pub(crate) fn visual() -> *mut Position {
        crate::startup::globals_retired::VIsual
            .get()
            .cast::<Position>()
    }
    #[inline(always)]
    pub(crate) fn locale_sort() -> *const bool {
        sort_lc.get().cast_const()
    }
    #[inline(always)]
    pub(crate) fn ignore_case_sort() -> *const bool {
        sort_ic.get().cast_const()
    }
    #[inline(always)]
    pub(crate) fn append_indent() -> *mut i32 {
        super::append_indent.get()
    }
}

pub(crate) mod write_native {
    use super::*;

    #[inline(always)]
    pub(crate) fn offsets() -> *const usize {
        (&raw const reovim_write_offsets).cast()
    }
    #[inline(always)]
    pub(crate) fn ids() -> *const i32 {
        (&raw const reovim_write_ids).cast()
    }
    #[inline(always)]
    pub(crate) fn secure() -> *mut i32 {
        crate::startup::globals_retired::secure.get().cast::<i32>()
    }
    #[inline(always)]
    pub(crate) fn sandbox() -> *const i32 {
        crate::startup::globals_retired::sandbox
            .get()
            .cast_const()
            .cast::<i32>()
    }
    #[inline(always)]
    pub(crate) fn new_buffer() -> *mut BufferReference {
        crate::startup::globals_retired::au_new_curbuf
            .get()
            .cast::<BufferReference>()
    }
    #[inline(always)]
    pub(crate) fn redraw_tabline() -> *mut bool {
        crate::startup::globals_retired::redraw_tabline
            .get()
            .cast::<bool>()
    }
}

/// Former `WriteControllerHost` fields, read directly from the Native globals they named.
pub(crate) mod write_controller_native {
    use super::*;

    pub(crate) fn offsets() -> *const usize {
        (&raw const reovim_write_controller_offsets).cast()
    }
    pub(crate) fn ids() -> *const i32 {
        (&raw const reovim_write_controller_ids).cast()
    }
    pub(crate) fn id(i: usize) -> i32 {
        reovim_write_controller_ids[i]
    }
    pub(crate) fn write_any() -> *const i32 {
        crate::startup::globals_retired::p_wa
            .get()
            .cast_const()
            .cast::<i32>()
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
    pub(crate) fn error_silent() -> *const i32 {
        crate::startup::globals_retired::emsg_silent
            .get()
            .cast_const()
            .cast::<i32>()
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
    pub(crate) fn offsets() -> *const usize {
        (&raw const reovim_shell_controller_offsets).cast()
    }
    pub(crate) fn ids() -> *const i32 {
        (&raw const reovim_shell_controller_ids).cast()
    }
    pub(crate) fn id(i: usize) -> i32 {
        reovim_shell_controller_ids[i]
    }
    pub(crate) fn bang_redo() -> *mut bool {
        crate::startup::globals_retired::bangredo
            .get()
            .cast::<bool>()
    }
    pub(crate) fn warning() -> *const i32 {
        crate::startup::globals_retired::p_warn
            .get()
            .cast_const()
            .cast::<i32>()
    }
    pub(crate) fn autocmd_busy() -> *const bool {
        crate::startup::globals_retired::autocmd_busy
            .get()
            .cast_const()
            .cast::<bool>()
    }
    pub(crate) fn message_silent() -> *const i32 {
        crate::startup::globals_retired::msg_silent
            .get()
            .cast_const()
            .cast::<i32>()
    }
    pub(crate) fn message_row() -> *mut i32 {
        crate::startup::globals_retired::msg_row.get().cast::<i32>()
    }
    pub(crate) fn message_col() -> *mut i32 {
        crate::startup::globals_retired::msg_col.get().cast::<i32>()
    }
    pub(crate) fn did_timestamps() -> *mut bool {
        crate::startup::globals_retired::did_check_timestamps
            .get()
            .cast::<bool>()
    }
    pub(crate) fn need_timestamps() -> *mut bool {
        crate::startup::globals_retired::need_check_timestamps
            .get()
            .cast::<bool>()
    }
    pub(crate) fn temp_files() -> *const i32 {
        crate::startup::globals_retired::p_stmp
            .get()
            .cast_const()
            .cast::<i32>()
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
        crate::startup::globals_retired::p_so.get().cast::<i64>()
    }
    #[inline]
    pub(crate) fn startofline() -> *const i32 {
        crate::startup::globals_retired::p_sol
            .get()
            .cast_const()
            .cast::<i32>()
    }
    #[inline]
    pub(crate) fn undo_reload() -> *const i64 {
        crate::startup::globals_retired::p_ur
            .get()
            .cast_const()
            .cast::<i64>()
    }
    #[inline]
    pub(crate) fn keep_help() -> *const bool {
        crate::startup::globals_retired::keep_help_flag
            .get()
            .cast_const()
            .cast::<bool>()
    }
    #[inline]
    pub(crate) fn swap_action() -> *mut i32 {
        crate::startup::globals_retired::swap_exists_action
            .get()
            .cast::<i32>()
    }
    #[inline]
    pub(crate) fn skip_redraw() -> *const bool {
        crate::startup::globals_retired::skip_redraw
            .get()
            .cast_const()
            .cast::<bool>()
    }
    #[inline]
    pub(crate) fn message_scrolled_ignore() -> *mut bool {
        crate::startup::globals_retired::msg_scrolled_ign
            .get()
            .cast::<bool>()
    }
    #[inline]
    pub(crate) fn command_window_type() -> *mut i32 {
        crate::startup::globals_retired::cmdwin_type
            .get()
            .cast::<i32>()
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
    unsafe { reovim_do_ascii() }
}

/// # Safety
/// `eap` is a live Ex command argument.
#[unsafe(export_name = "ex_align")]
pub unsafe extern "C-unwind" fn retired_ex_align(eap: *mut Exarg) {
    unsafe { reovim_ex_align(eap) }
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
pub(crate) use crate::command::substitution::{
    reovim_sub_get as retired_sub_get_replacement, reovim_sub_set as retired_sub_set_replacement,
    reovim_vimgrep_pattern as retired_skip_vimgrep_pat,
};
pub(crate) use crate::command::write_commands::reovim_write_getfile as retired_getfile;
pub use crate::command::write_commands::reovim_write_secure as retired_check_secure;
pub(crate) use crate::command::write_controller::{
    reovim_check_overwrite as retired_check_overwrite, reovim_do_write as retired_do_write,
};

/// # Safety
/// `eap` is a live Ex command argument.
#[unsafe(export_name = "ex_file")]
pub unsafe extern "C-unwind" fn retired_ex_file(eap: *mut Exarg) {
    // SAFETY: `eap` is a live Ex command argument.
    unsafe { reovim_ex_file(eap) }
}

/// # Safety
/// `eap` is a live Ex command argument.
#[unsafe(export_name = "ex_update")]
pub unsafe extern "C-unwind" fn retired_ex_update(eap: *mut Exarg) {
    // SAFETY: `eap` is a live Ex command argument.
    unsafe { reovim_ex_update(eap) }
}

/// # Safety
/// `eap` is a live Ex command argument.
#[unsafe(export_name = "ex_write")]
pub unsafe extern "C-unwind" fn retired_ex_write(eap: *mut Exarg) {
    // SAFETY: `eap` is a live Ex command argument.
    unsafe { reovim_ex_write(eap) }
}

/// # Safety
/// `eap` is a live Ex command argument.
#[unsafe(export_name = "ex_wnext")]
pub unsafe extern "C-unwind" fn retired_ex_wnext(eap: *mut Exarg) {
    // SAFETY: `eap` is a live Ex command argument.
    unsafe { reovim_ex_wnext(eap) }
}

/// # Safety
/// `eap` is a live Ex command argument.
#[unsafe(export_name = "do_wqall")]
pub unsafe extern "C-unwind" fn retired_do_wqall(eap: *mut Exarg) {
    // SAFETY: `eap` is a live Ex command argument.
    unsafe { reovim_do_wqall(eap) }
}

/// # Safety
/// `eap` is a live Ex command argument.
#[unsafe(export_name = "ex_append")]
pub unsafe extern "C-unwind" fn retired_ex_append(eap: *mut Exarg) {
    // SAFETY: `eap` is a live Ex command argument.
    unsafe { reovim_ex_append(eap) }
}

/// # Safety
/// `eap` is a live Ex command argument.
#[unsafe(export_name = "ex_change")]
pub unsafe extern "C-unwind" fn retired_ex_change(eap: *mut Exarg) {
    // SAFETY: `eap` is a live Ex command argument.
    unsafe { reovim_ex_change(eap) }
}

/// # Safety
/// `eap` is a live Ex command argument.
#[unsafe(export_name = "ex_z")]
pub unsafe extern "C-unwind" fn retired_ex_z(eap: *mut Exarg) {
    // SAFETY: `eap` is a live Ex command argument.
    unsafe { reovim_ex_z(eap) }
}

/// # Safety
/// `eap` is a live Ex command argument.
#[unsafe(export_name = "ex_global")]
pub unsafe extern "C-unwind" fn retired_ex_global(eap: *mut Exarg) {
    // SAFETY: `eap` is a live Ex command argument.
    unsafe { reovim_ex_global(eap) }
}

/// # Safety
/// `eap` is a live Ex command argument.
#[unsafe(export_name = "ex_substitute")]
pub unsafe extern "C-unwind" fn retired_ex_substitute(eap: *mut Exarg) {
    // SAFETY: `eap` is a live Ex command argument.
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
    // SAFETY: `eap` is a live Ex command argument.
    unsafe { reovim_ex_substitute_preview_entry(eap, cmdpreview_ns, cmdpreview_bufnr) }
}

/// # Safety
/// `eap` is a live Ex command argument.
#[unsafe(export_name = "ex_oldfiles")]
pub unsafe extern "C-unwind" fn retired_ex_oldfiles(eap: *mut Exarg) {
    // SAFETY: `eap` is a live Ex command argument.
    unsafe { reovim_ex_oldfiles(eap) }
}

// ============================================================================
// Exported C entry points from `ex_cmds2.c` (22 functions).
// ============================================================================

/// # Safety
/// `eap` is a live Ex command argument.
#[unsafe(export_name = "ex_ruby")]
pub unsafe extern "C-unwind" fn retired_ex_ruby(eap: *mut Exarg) {
    unsafe { reovim_script_host_execute(s(c"ruby"), eap) }
}

/// # Safety
/// `eap` is a live Ex command argument.
#[unsafe(export_name = "ex_rubyfile")]
pub unsafe extern "C-unwind" fn retired_ex_rubyfile(eap: *mut Exarg) {
    unsafe { reovim_script_host_file(s(c"ruby"), eap) }
}

/// # Safety
/// `eap` is a live Ex command argument.
#[unsafe(export_name = "ex_rubydo")]
pub unsafe extern "C-unwind" fn retired_ex_rubydo(eap: *mut Exarg) {
    unsafe { reovim_script_host_range(s(c"ruby"), eap) }
}

/// # Safety
/// `eap` is a live Ex command argument.
#[unsafe(export_name = "ex_python3")]
pub unsafe extern "C-unwind" fn retired_ex_python3(eap: *mut Exarg) {
    unsafe { reovim_script_host_execute(s(c"python3"), eap) }
}

/// # Safety
/// `eap` is a live Ex command argument.
#[unsafe(export_name = "ex_py3file")]
pub unsafe extern "C-unwind" fn retired_ex_py3file(eap: *mut Exarg) {
    unsafe { reovim_script_host_file(s(c"python3"), eap) }
}

/// # Safety
/// `eap` is a live Ex command argument.
#[unsafe(export_name = "ex_pydo3")]
pub unsafe extern "C-unwind" fn retired_ex_pydo3(eap: *mut Exarg) {
    unsafe { reovim_script_host_range(s(c"python3"), eap) }
}

/// # Safety
/// `eap` is a live Ex command argument.
#[unsafe(export_name = "ex_perl")]
pub unsafe extern "C-unwind" fn retired_ex_perl(eap: *mut Exarg) {
    unsafe { reovim_script_host_execute(s(c"perl"), eap) }
}

/// # Safety
/// `eap` is a live Ex command argument.
#[unsafe(export_name = "ex_perlfile")]
pub unsafe extern "C-unwind" fn retired_ex_perlfile(eap: *mut Exarg) {
    unsafe { reovim_script_host_file(s(c"perl"), eap) }
}

/// # Safety
/// `eap` is a live Ex command argument.
#[unsafe(export_name = "ex_perldo")]
pub unsafe extern "C-unwind" fn retired_ex_perldo(eap: *mut Exarg) {
    unsafe { reovim_script_host_range(s(c"perl"), eap) }
}

/// # Safety
/// `eap` is a live Ex command argument.
#[unsafe(export_name = "ex_listdo")]
pub unsafe extern "C-unwind" fn retired_ex_listdo(eap: *mut Exarg) {
    unsafe { reovim_ex_listdo(eap) }
}

/// # Safety
/// `eap` is a live Ex command argument.
#[unsafe(export_name = "ex_compiler")]
pub unsafe extern "C-unwind" fn retired_ex_compiler(eap: *mut Exarg) {
    unsafe { reovim_ex_compiler(eap) }
}

/// # Safety
/// `eap` is a live Ex command argument.
#[unsafe(export_name = "ex_checktime")]
pub unsafe extern "C-unwind" fn retired_ex_checktime(eap: *mut Exarg) {
    unsafe { reovim_ex_checktime(eap) }
}

/// # Safety
/// `eap` is a live Ex command argument.
#[unsafe(export_name = "ex_drop")]
pub unsafe extern "C-unwind" fn retired_ex_drop(eap: *mut Exarg) {
    unsafe { reovim_ex_drop(eap) }
}
