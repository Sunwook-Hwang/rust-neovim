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
    commandline::CommandlineHost,
    dispatch::NativeModifiers,
    display::DisplayHost,
    editing::EditingHost,
    file_edit::{FileEditHost, reovim_do_ecmd},
    global::{
        reovim_ex_global, reovim_ex_oldfiles, reovim_ex_substitute_entry,
        reovim_ex_substitute_preview_entry,
    },
    help::HelpHost,
    line_editing::{reovim_do_ascii, reovim_do_move, reovim_ex_append},
    navigation::NavigationHost,
    normal::NormalCommandHost,
    operations::OperationHost,
    printing::{
        PrintingHost, reovim_ex_align, reovim_ex_change, reovim_ex_copy, reovim_ex_z,
        reovim_global_execute, reovim_print_line, reovim_print_line_body, reovim_set_swapcommand,
        reovim_sub_message, reovim_tag_prepare_preview,
    },
    ranges::{Exarg, RangeHost},
    services::ServiceHost,
    settings::SettingHost,
    shell_controller::{ShellControllerHost, reovim_do_bang, reovim_do_shell},
    sorting::{reovim_ex_sort, reovim_ex_uniq},
    substitution::{
        Replacement, SubstitutionHost, reovim_filter_append_redir, reovim_filter_command,
        reovim_sub_get, reovim_sub_set, reovim_vimgrep_pattern,
    },
    write_commands::{
        WriteHost, reovim_ex_file, reovim_ex_update, reovim_ex_wnext, reovim_ex_write,
        reovim_write_deleted, reovim_write_getfile, reovim_write_rename, reovim_write_secure,
    },
    write_controller::{
        WriteControllerHost, reovim_check_overwrite, reovim_do_wqall, reovim_do_write,
    },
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

const MSG_BUF_LEN: usize = 480;
const MAXPATHL: usize = 4096;
const CMOD_FLAGS: usize = 0;
const CMOD_TAB: usize = 8;

#[inline(always)]
fn s(text: &CStr) -> *const u8 {
    text.as_ptr().cast()
}

pub(super) use crate::command::ex_docmd_retired::dialog_msg;
use crate::command::ex_docmd_retired::reovim_commandline_host;
pub(super) use crate::command::ex_docmd_retired::reovim_dispatch_host;
use crate::command::ex_docmd_retired::reovim_editing_host;
pub(super) use crate::command::ex_docmd_retired::reovim_ex_display_host;
use crate::command::ex_docmd_retired::reovim_ex_navigation_host;
pub(super) use crate::command::ex_docmd_retired::reovim_ex_operation_host;
pub(super) use crate::command::ex_docmd_retired::reovim_ex_range_host;
use crate::command::ex_docmd_retired::reovim_ex_service_host;
use crate::command::ex_docmd_retired::reovim_ex_setting_host;
pub(super) use crate::command::ex_docmd_retired::reovim_filename_host;
pub(super) use crate::command::ex_docmd_retired::reovim_normal_command_host;
use crate::command::help::retired::reovim_help_host;
use crate::cursor::plines::retired::entry_getvcol as dn_getvcol;
pub(super) use crate::cursor::plines::retired::entry_plines_m_win_fill as plines_m_win_fill;
use crate::cursor::retired::entry_check_cursor as dn_check_cursor;
use crate::cursor::retired::entry_check_cursor_col as dn_check_cursor_col;
use crate::cursor::retired::entry_check_cursor_lnum as dn_check_cursor_lnum;
use crate::cursor::retired::entry_check_pos as dn_check_pos;
pub(super) use crate::cursor::retired::entry_get_cursor_line_ptr as get_cursor_line_ptr;
pub(super) use crate::cursor::retired::entry_get_cursor_pos_ptr as get_cursor_pos_ptr;
use crate::cursor::viewport::retired::entry_changed_line_abv_curs as dn_changed_line_abv_curs;
use crate::cursor::viewport::retired::entry_changed_window_setting as dn_changed_window_setting;
use crate::cursor::viewport::retired::entry_do_check_cursorbind as dn_do_check_cursorbind;
use crate::cursor::viewport::retired::entry_invalidate_botline_win as dn_invalidate_botline_win;
use crate::cursor::viewport::retired::entry_scrolldown_clamp as dn_scrolldown_clamp;
use crate::cursor::viewport::retired::entry_scrollup_clamp as dn_scrollup_clamp;
use crate::filesystem::operations::os_file_mkdir;
use crate::fold::retired::entry_foldMoveRange as dn_foldMoveRange;
use crate::fold::retired::entry_foldUpdate as dn_foldUpdate;
use crate::fold::retired::entry_foldUpdateAll as dn_foldUpdateAll;
pub(super) use crate::fold::retired::entry_hasAnyFolding as hasAnyFolding;
use crate::paths::retired::entry_invocation_path_tail as dn_invocation_path_tail;
use crate::paths::retired::entry_vim_full_name as dn_vim_FullName;
use crate::storage::buffer_retired::bt_dontwrite_msg as dn_bt_dontwrite_msg;
pub(super) use crate::storage::undo::retired::entry_bufIsChanged as bufIsChanged;
pub(super) use crate::value::expression::text::retired::entry_rem_backslash as rem_backslash;
use crate::value::expression::text::retired::entry_transchar_nonprint as dn_transchar_nonprint;
pub(super) use crate::value::expression::text::retired::entry_vim_is_idc as vim_isIDc;
pub(super) use crate::value::expression::text::retired::entry_vim_isprintc as vim_isprintc;
pub(super) use crate::value::indent::retired::entry_set_indent as set_indent;
use crate::value::marks::retired::entry_mark_adjust as dn_mark_adjust;
use crate::value::marks::retired::entry_mark_adjust_nofold as dn_mark_adjust_nofold;
use crate::value::marks::retired::entry_setpcmark as dn_setpcmark;
use crate::value::normal_mode::retired::entry_reset_VIsual as dn_reset_VIsual;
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
pub(super) use crate::input::buffer::retired::AppendToRedobuff;
pub(super) use crate::input::buffer::retired::AppendToRedobuffLit;
pub(super) use crate::options::option_retired::c_buf_copy_options as buf_copy_options;
pub(super) use crate::options::option_retired::c_get_fileformat as get_fileformat;
pub(super) use crate::options::option_retired::c_shortmess as shortmess;
pub(super) use crate::regex::reovim_regex_host;
pub(super) use crate::storage::buffer_retired::buflist_findname;
pub(super) use crate::storage::buffer_retired::fileinfo;
pub(super) use crate::storage::buffer_retired::fname_expand;
pub(super) use crate::storage::buffer_retired::otherfile;
pub(super) use crate::ui::retired::ui_cursor_goto;
pub(super) use crate::value::indent_options::get_indent;
pub(super) use crate::value::indent_options::get_indent_lnum;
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
    unsafe { crate::terminal::retired::c_terminal_running(buf.cast_mut().cast()) }
}
pub(super) use crate::command::help::retired::prepare_help_buffer;
pub(super) use crate::diff::retired::diff_buf_add;
pub(super) use crate::diff::retired::diff_invalidate;
pub(super) use crate::storage::buffer_retired::buf_clear_file;
pub(super) use crate::storage::buffer_retired::get_winopts;
pub(super) use crate::value::window::retired::check_lnums;
pub(super) use crate::value::window::retired::curwin_init;
#[inline]
pub(super) unsafe fn terminal_check_size(buf: *mut c_void) {
    unsafe { crate::terminal::retired::c_terminal_check_size(buf.cast()) }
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
pub(super) use crate::input::os::retired::fast_breakcheck;
pub(super) use crate::value::mbyte::retired::utf_iscomposing_first;
#[inline]
pub(super) unsafe fn re_multiline(prog: *const crate::regex::Prog) -> i32 {
    unsafe { crate::regex::entry_re_multiline(prog.cast()) }
}
pub(super) use crate::completion::ex_getln_retired::c_gotocmdline as gotocmdline;

#[allow(clashing_extern_declarations)]
unsafe extern "C" {
    // C functions referenced by the host tables and static callbacks.
    pub(super) fn get_vim_var_str(index: i32) -> *mut u8;
    pub(super) fn save_re_pat(idx: i32, pat: *mut u8, patlen: usize, magic: i32);
    pub(super) fn add_to_history(
        histype: i32,
        new_entry: *const u8,
        len: usize,
        in_map: bool,
        sep: i32,
    );
    pub(super) fn makeswapname(
        fname: *mut u8,
        ffname: *mut u8,
        buf: *mut c_void,
        dir_name: *mut u8,
    ) -> *mut u8;
    pub(super) fn augroup_exists(name: *const u8) -> bool;
    pub(super) fn shell_build_argv(cmd: *const u8, extra_args: *const u8) -> *mut *mut u8;
    #[cfg(any(target_os = "macos", windows))]
    fn path_fix_case(name: *mut u8);
    pub(super) fn bt_help(buf: *const c_void) -> bool;
    pub(super) fn set_vim_var_string(nr: i32, val: *const u8, len: isize);
    pub(super) fn tv_get_string(varp: *const crate::value::Value) -> *const u8;
    pub(super) fn get_digraph_for_char(val: i32) -> *mut u8;
    pub(super) fn last_search_pat() -> *mut u8;
    pub(super) fn strtod(p: *const u8, end: *mut *mut u8) -> f64;
    pub(super) fn set_option_direct(
        option: i32,
        value: super::sub_preview::OptVal,
        flags: i32,
        sid: i32,
    );
    pub(super) fn coladvance(wp: *mut c_void, wcol: i32) -> i32;
    pub(super) fn get_search_pat() -> *mut u8;
}

pub(super) use crate::completion::ex_getln_retired::c_curbuf_locked as curbuf_locked;
pub(super) use crate::quickfix::retired::ex_cc;
pub(super) use crate::quickfix::retired::ex_cnext;
pub(super) use crate::spell::retired::entry_parse_spelllang as parse_spelllang;
pub(super) use crate::storage::buffer_retired::buf_ensure_loaded;
pub(super) use crate::storage::buffer_retired::buf_freeall;
pub(super) use crate::storage::buffer_retired::buf_name_changed;
pub(super) use crate::storage::buffer_retired::close_buffer;
pub(super) use crate::storage::buffer_retired::no_write_message;
pub(super) use crate::storage::buffer_retired::no_write_message_buf;
pub(super) use crate::storage::buffer_retired::setaltfname;
pub(super) use crate::value::window::retired::check_can_set_curbuf_forceit;

#[allow(clashing_extern_declarations)]
unsafe extern "C-unwind" {
    pub(super) fn search_regcomp(
        pat: *mut u8,
        patlen: usize,
        used_pat: *mut *mut u8,
        pat_save: i32,
        pat_use: i32,
        options: i32,
        regmatch: *mut crate::regex::MultiMatch,
    ) -> i32;
    pub(super) fn getcmdline_prompt(
        firstc: i32,
        prompt: *mut u8,
        hl_id: i32,
        xp_context: i32,
        xp_arg: *mut u8,
        highlight_callback: super::substitute_controller::Callback,
        one_key: bool,
        mouse_used: *mut bool,
    ) -> *mut u8;
    pub(super) fn do_doautocmd(arg: *mut u8, do_msg: bool, did_something: *mut bool) -> i32;
    fn apply_autocmds_retval(
        event: i32,
        fname: *mut u8,
        fname_io: *mut u8,
        force: bool,
        buf: *mut c_void,
        retval: *mut i32,
    ) -> bool;
    #[link_name = "fileinfo"]
    pub(super) fn fileinfo_unwind(fullname: i32, shorthelp: i32, forceit: bool);
    pub(super) fn keymap_init() -> *mut u8;
    pub(super) fn buf_write(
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
    ) -> i32;
    pub(super) fn do_argfile(eap: *mut Exarg, argn: i32);
    pub(super) fn set_arglist(str: *mut u8);
    pub(super) fn ex_all(eap: *mut Exarg);
    pub(super) fn ex_rewind(eap: *mut Exarg);
    pub(super) fn prompt_for_input(
        prompt: *mut u8,
        hl_id: i32,
        cancel_on_ctrl_c: bool,
        mouse_used: *mut bool,
    ) -> i32;
}

// ============================================================================
// File-scope mutable state previously in `ex_cmds.c`.
// ============================================================================

pub(super) static mut sort_lc: bool = false;
pub(super) static mut sort_ic: bool = false;
static mut prevcmd: *mut u8 = ptr::null_mut();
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

static reovim_buffer_command_offsets: [usize; 25] = [
    10616, 160, 176, 136, 168, 12480, 10176, 8, 40, 984, 10417, 10894, 10473, 140, 784, 1096, 776,
    0, 16, 8, 16, 10172, 10688, 10848, 40,
];
static reovim_buffer_command_ids: [i32; 23] = [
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
unsafe impl Sync for SubstitutionHost {}
unsafe impl Sync for PrintingHost {}
unsafe impl Sync for WriteHost {}
unsafe impl Sync for WriteControllerHost {}
unsafe impl Sync for ShellControllerHost {}
unsafe impl Sync for FileEditHost {}
unsafe impl Sync for BufferCommandHost {}

pub static reovim_substitution_host: SubstitutionHost = SubstitutionHost {
    range: &raw const reovim_ex_range_host,
    replacement: &raw mut old_sub,
    previous: &raw mut prevcmd,
    global_default: (&raw const crate::startup::globals_retired::p_gd).cast::<i32>(),
    ids: (&raw const reovim_substitution_ids).cast(),
    shell: (&raw const crate::startup::globals_retired::p_sh).cast::<*mut u8>(),
    shell_quote: (&raw const crate::startup::globals_retired::p_shq).cast::<*mut u8>(),
    shell_redir: (&raw const crate::startup::globals_retired::p_srr).cast::<*mut u8>(),
    unix: cfg!(unix),
};

pub(super) unsafe extern "C" fn reovim_linetabsize_str(s: *mut u8) -> i32 {
    unsafe { crate::cursor::plines::retired::entry_linetabsize_col(0, s) }
}

pub static reovim_printing_host: PrintingHost = PrintingHost {
    range: &raw const reovim_ex_range_host,
    operations: &raw const reovim_ex_operation_host,
    navigation: &raw const reovim_ex_navigation_host,
    help: &raw const reovim_help_host,
    services: &raw const reovim_ex_service_host,
    offsets: (&raw const reovim_printing_offsets).cast(),
    ids: (&raw const reovim_printing_ids).cast(),
    silent: (&raw mut crate::startup::globals_retired::silent_mode).cast::<bool>(),
    info: (&raw mut crate::startup::globals_retired::info_message).cast::<bool>(),
    busy: (&raw mut crate::startup::globals_retired::global_busy).cast::<i32>(),
    need_kind: &raw mut global_need_msg_kind,
    need_begin: &raw mut global_need_beginline,
    did_out: (&raw mut crate::startup::globals_retired::msg_didout).cast::<bool>(),
    message_col: (&raw const crate::startup::globals_retired::msg_col).cast::<i32>(),
    scrolled: (&raw const crate::startup::globals_retired::msg_scrolled).cast::<i32>(),
    report: (&raw const crate::startup::globals_retired::p_report).cast::<i64>(),
    key_typed: (&raw const crate::startup::globals_retired::KeyTyped).cast::<bool>(),
    interrupted: (&raw const crate::startup::globals_retired::got_int).cast::<bool>(),
    substitutions: (&raw mut crate::startup::globals_retired::sub_nsubs).cast::<i32>(),
    sub_lines: (&raw mut crate::startup::globals_retired::sub_nlines).cast::<i32>(),
    message_buffer: (&raw mut crate::startup::globals_retired::msg_buf).cast::<u8>(),
    message_capacity: MSG_BUF_LEN,
    rows: (&raw const crate::startup::globals_retired::Rows).cast::<i32>(),
    columns: (&raw const crate::startup::globals_retired::Columns).cast::<i32>(),
    window_height: (&raw mut crate::startup::globals_retired::p_window).cast::<i64>(),
    modifier_flags: ((&raw const crate::startup::globals_retired::cmdmod)
        .cast::<NativeModifiers>())
    .wrapping_byte_add(CMOD_FLAGS)
    .cast(),
    visual_active: (&raw const crate::startup::globals_retired::VIsual_active).cast::<bool>(),
    visual: (&raw mut crate::startup::globals_retired::VIsual).cast::<Position>(),
    locale_sort: &raw const sort_lc,
    ignore_case_sort: &raw const sort_ic,
    append_indent: &raw mut append_indent,
};

#[unsafe(no_mangle)]
pub static reovim_write_host: WriteHost = WriteHost {
    range: &raw const reovim_ex_range_host,
    buffers: &raw const reovim_buffer_command_host,
    operations: &raw const reovim_ex_operation_host,
    offsets: (&raw const reovim_write_offsets).cast(),
    ids: (&raw const reovim_write_ids).cast(),
    secure: (&raw mut crate::startup::globals_retired::secure).cast::<i32>(),
    sandbox: (&raw const crate::startup::globals_retired::sandbox).cast::<i32>(),
    new_buffer: (&raw mut crate::startup::globals_retired::au_new_curbuf).cast::<BufferReference>(),
    redraw_tabline: (&raw mut crate::startup::globals_retired::redraw_tabline).cast::<bool>(),
    mkdir: os_file_mkdir,
    other_file: otherfile,
};

pub static reovim_write_controller_host: WriteControllerHost = WriteControllerHost {
    write: &raw const reovim_write_host,
    normal: &raw const reovim_normal_command_host,
    display: &raw const reovim_ex_display_host,
    offsets: (&raw const reovim_write_controller_offsets).cast(),
    ids: (&raw const reovim_write_controller_ids).cast(),
    unix: cfg!(unix),
    write_any: (&raw const crate::startup::globals_retired::p_wa).cast::<i32>(),
    cpoptions: (&raw const crate::startup::globals_retired::p_cpo).cast::<*mut u8>(),
    directory: (&raw const crate::startup::globals_retired::p_dir).cast::<*mut u8>(),
    error_silent: (&raw const crate::startup::globals_retired::emsg_silent).cast::<i32>(),
    path_size: MAXPATHL,
};

pub static reovim_shell_controller_host: ShellControllerHost = ShellControllerHost {
    write: &raw const reovim_write_controller_host,
    printing: &raw const reovim_printing_host,
    substitution: &raw const reovim_substitution_host,
    modifiers: (&raw mut crate::startup::globals_retired::cmdmod).cast::<NativeModifiers>(),
    offsets: (&raw const reovim_shell_controller_offsets).cast(),
    ids: (&raw const reovim_shell_controller_ids).cast(),
    bang_redo: (&raw mut crate::startup::globals_retired::bangredo).cast::<bool>(),
    warning: (&raw const crate::startup::globals_retired::p_warn).cast::<i32>(),
    autocmd_busy: (&raw const crate::startup::globals_retired::autocmd_busy).cast::<bool>(),
    message_silent: (&raw const crate::startup::globals_retired::msg_silent).cast::<i32>(),
    message_row: (&raw mut crate::startup::globals_retired::msg_row).cast::<i32>(),
    message_col: (&raw mut crate::startup::globals_retired::msg_col).cast::<i32>(),
    did_timestamps: (&raw mut crate::startup::globals_retired::did_check_timestamps).cast::<bool>(),
    need_timestamps: (&raw mut crate::startup::globals_retired::need_check_timestamps)
        .cast::<bool>(),
    temp_files: (&raw const crate::startup::globals_retired::p_stmp).cast::<i32>(),
};

pub static reovim_file_edit_host: FileEditHost = FileEditHost {
    editing: &raw const reovim_editing_host,
    write: &raw const reovim_write_controller_host,
    commandline: &raw const reovim_commandline_host,
    offsets: (&raw const reovim_file_edit_offsets).cast(),
    ids: (&raw const reovim_file_edit_ids).cast(),
    insensitive: cfg!(any(target_os = "macos", windows)),
    scrolloff: (&raw mut crate::startup::globals_retired::p_so).cast::<i64>(),
    startofline: (&raw const crate::startup::globals_retired::p_sol).cast::<i32>(),
    undo_reload: (&raw const crate::startup::globals_retired::p_ur).cast::<i64>(),
    keep_help: (&raw const crate::startup::globals_retired::keep_help_flag).cast::<bool>(),
    swap_action: (&raw mut crate::startup::globals_retired::swap_exists_action).cast::<i32>(),
    skip_redraw: (&raw const crate::startup::globals_retired::skip_redraw).cast::<bool>(),
    message_scrolled_ignore: (&raw mut crate::startup::globals_retired::msg_scrolled_ign)
        .cast::<bool>(),
    command_window_type: (&raw mut crate::startup::globals_retired::cmdwin_type).cast::<i32>(),
    command_window_buffer: (&raw const crate::startup::globals_retired::cmdwin_buf)
        .cast::<*mut c_void>(),
    command_window: (&raw mut crate::startup::globals_retired::cmdwin_win).cast::<*mut c_void>(),
    command_window_old: (&raw mut crate::startup::globals_retired::cmdwin_old_curwin)
        .cast::<*mut c_void>(),
    new_autocmd_buffer: (&raw mut crate::startup::globals_retired::au_new_curbuf)
        .cast::<BufferReference>(),
};

#[unsafe(no_mangle)]
pub static reovim_buffer_command_host: BufferCommandHost = BufferCommandHost {
    range: &raw const reovim_ex_range_host,
    navigation: &raw const reovim_ex_navigation_host,
    settings: &raw const reovim_ex_setting_host,
    services: &raw const reovim_ex_service_host,
    offsets: (&raw const reovim_buffer_command_offsets).cast(),
    ids: (&raw const reovim_buffer_command_ids).cast(),
    autowrite: (&raw const crate::startup::globals_retired::p_aw).cast::<i32>(),
    autowrite_all: (&raw const crate::startup::globals_retired::p_awa).cast::<i32>(),
    write: (&raw const crate::startup::globals_retired::p_write).cast::<i32>(),
    confirm: (&raw const crate::startup::globals_retired::p_confirm).cast::<i32>(),
    modifier_flags: ((&raw const crate::startup::globals_retired::cmdmod)
        .cast::<NativeModifiers>())
    .wrapping_byte_add(CMOD_FLAGS)
    .cast(),
    modifier_tab: ((&raw mut crate::startup::globals_retired::cmdmod).cast::<NativeModifiers>())
        .wrapping_byte_add(CMOD_TAB)
        .cast(),
    exiting: (&raw mut crate::startup::globals_retired::exiting).cast::<bool>(),
    get_busy: (&raw const crate::startup::globals_retired::vgetc_busy).cast::<i32>(),
    message_row: (&raw mut crate::startup::globals_retired::msg_row).cast::<i32>(),
    command_row: (&raw const crate::startup::globals_retired::cmdline_row).cast::<i32>(),
    message_col: (&raw mut crate::startup::globals_retired::msg_col).cast::<i32>(),
    message_out: (&raw mut crate::startup::globals_retired::msg_didout).cast::<bool>(),
    message_any: (&raw const crate::startup::globals_retired::msg_didany).cast::<bool>(),
    no_wait: (&raw mut crate::startup::globals_retired::no_wait_return).cast::<i32>(),
    list_busy: (&raw mut crate::startup::globals_retired::listcmd_busy).cast::<bool>(),
    interrupted: (&raw const crate::startup::globals_retired::got_int).cast::<bool>(),
    overwrite: (&raw mut crate::startup::globals_retired::msg_listdo_overwrite).cast::<i32>(),
    previous_window: (&raw const crate::startup::globals_retired::prevwin).cast::<*mut c_void>(),
    no_check: (&raw mut crate::startup::globals_retired::no_check_timestamps).cast::<i32>(),
    emsg_off: (&raw mut crate::startup::globals_retired::emsg_off).cast::<i32>(),
};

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
#[unsafe(export_name = "do_move")]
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
#[unsafe(export_name = "do_bang")]
pub unsafe extern "C-unwind" fn retired_do_bang(
    addr_count: i32,
    eap: *mut Exarg,
    forceit: bool,
    do_in: bool,
    do_out: bool,
) {
    unsafe {
        reovim_do_bang(
            addr_count,
            eap,
            forceit,
            do_in,
            do_out,
            &raw const reovim_shell_controller_host,
        )
    }
}

/// # Safety
/// `cmd` is null or a NUL-terminated command string.
#[unsafe(export_name = "do_shell")]
pub unsafe extern "C-unwind" fn retired_do_shell(cmd: *mut u8, flags: i32) {
    unsafe { reovim_do_shell(cmd, flags, &raw const reovim_shell_controller_host) }
}

/// # Safety
/// Pointers follow the C contract of `make_filter_cmd`.
#[unsafe(export_name = "make_filter_cmd")]
pub unsafe extern "C" fn retired_make_filter_cmd(
    cmd: *mut u8,
    itmp: *mut u8,
    otmp: *mut u8,
    do_in: bool,
) -> *mut u8 {
    unsafe { reovim_filter_command(cmd, itmp, otmp, do_in, &raw const reovim_substitution_host) }
}

/// # Safety
/// `buf` has capacity `buflen`; `opt` and `fname` are NUL-terminated.
#[unsafe(export_name = "append_redir")]
pub unsafe extern "C" fn retired_append_redir(
    buf: *mut u8,
    buflen: usize,
    opt: *const u8,
    fname: *const u8,
) {
    unsafe {
        reovim_filter_append_redir(buf, buflen, opt, fname, &raw const reovim_substitution_host)
    }
}

/// # Safety
/// Called on the editor thread with a valid line number.
#[unsafe(export_name = "print_line_no_prefix")]
pub unsafe extern "C-unwind" fn retired_print_line_no_prefix(
    lnum: i32,
    use_number: bool,
    list: bool,
) {
    unsafe { reovim_print_line_body(lnum, use_number, list, &raw const reovim_printing_host) }
}

/// # Safety
/// Called on the editor thread with a valid line number.
#[unsafe(export_name = "print_line")]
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
#[unsafe(export_name = "rename_buffer")]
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
#[unsafe(export_name = "do_write")]
pub unsafe extern "C-unwind" fn retired_do_write(eap: *mut Exarg) -> i32 {
    unsafe { reovim_do_write(eap, &raw const reovim_write_controller_host) }
}

/// # Safety
/// Arguments follow the C contract of `check_overwrite`.
#[unsafe(export_name = "check_overwrite")]
pub unsafe extern "C-unwind" fn retired_check_overwrite(
    eap: *mut Exarg,
    buf: *mut c_void,
    fname: *mut u8,
    ffname: *mut u8,
    other: bool,
) -> i32 {
    unsafe {
        reovim_check_overwrite(
            eap,
            buf,
            fname,
            ffname,
            other,
            &raw const reovim_write_controller_host,
        )
    }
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
    unsafe { reovim_do_wqall(eap, &raw const reovim_write_controller_host) }
}

/// # Safety
/// Arguments follow the C contract of `getfile`.
#[unsafe(export_name = "getfile")]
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
#[unsafe(export_name = "set_swapcommand")]
pub unsafe extern "C" fn retired_set_swapcommand(command: *mut u8, newlnum: i32) -> bool {
    unsafe { reovim_set_swapcommand(command, newlnum, &raw const reovim_printing_host) }
}

/// # Safety
/// Arguments follow the C contract of `do_ecmd`.
#[unsafe(export_name = "do_ecmd")]
pub unsafe extern "C-unwind" fn retired_do_ecmd(
    fnum: i32,
    ffname: *mut u8,
    sfname: *mut u8,
    eap: *mut Exarg,
    newlnum: i32,
    flags: i32,
    oldwin: *mut c_void,
) -> i32 {
    unsafe {
        reovim_do_ecmd(
            fnum,
            ffname,
            sfname,
            eap,
            newlnum,
            flags,
            oldwin,
            &raw const reovim_file_edit_host,
        )
    }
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
#[unsafe(export_name = "check_secure")]
pub unsafe extern "C-unwind" fn retired_check_secure() -> bool {
    unsafe { reovim_write_secure(&raw const reovim_write_host) }
}

/// # Safety
/// `ret_sub` is a valid writable `SubReplacementString`.
#[unsafe(export_name = "sub_get_replacement")]
pub unsafe extern "C" fn retired_sub_get_replacement(ret_sub: *mut Replacement) {
    unsafe { reovim_sub_get(ret_sub, &raw const reovim_substitution_host) }
}

/// # Safety
/// `sub` follows the ownership contract of `sub_set_replacement`.
#[unsafe(export_name = "sub_set_replacement")]
pub unsafe extern "C" fn retired_sub_set_replacement(sub: Replacement) {
    unsafe { reovim_sub_set(sub, &raw const reovim_substitution_host) }
}

/// # Safety
/// Called on the editor thread.
#[unsafe(export_name = "do_sub_msg")]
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
#[unsafe(export_name = "global_exe")]
pub unsafe extern "C-unwind" fn retired_global_exe(cmd: *mut u8) {
    unsafe { reovim_global_execute(cmd, &raw const reovim_printing_host) }
}

/// # Safety
/// Called on the editor thread.
#[unsafe(export_name = "prepare_tagpreview")]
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
#[unsafe(export_name = "skip_vimgrep_pat")]
pub unsafe extern "C" fn retired_skip_vimgrep_pat(
    p: *mut u8,
    s_out: *mut *mut u8,
    flags: *mut i32,
) -> *mut u8 {
    unsafe { reovim_vimgrep_pattern(p, s_out, flags, &raw const reovim_substitution_host) }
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
#[unsafe(export_name = "autowrite_all")]
pub unsafe extern "C-unwind" fn retired_autowrite_all() {
    unsafe { reovim_cmd_autowrite_all(&raw const reovim_buffer_command_host) }
}

/// # Safety
/// `buf` is a live Neovim buffer.
#[unsafe(export_name = "check_changed")]
pub unsafe extern "C-unwind" fn retired_check_changed(buf: *mut c_void, flags: i32) -> bool {
    unsafe { reovim_cmd_check_changed(buf, flags, &raw const reovim_buffer_command_host) }
}

/// # Safety
/// `buf` is a live Neovim buffer.
#[unsafe(export_name = "dialog_changed")]
pub unsafe extern "C-unwind" fn retired_dialog_changed(buf: *mut c_void, checkall: bool) {
    unsafe { reovim_cmd_dialog_changed(buf, checkall, &raw const reovim_buffer_command_host) }
}

/// # Safety
/// `buf` is a live Neovim terminal buffer.
#[unsafe(export_name = "dialog_close_terminal")]
pub unsafe extern "C-unwind" fn retired_dialog_close_terminal(buf: *mut c_void) -> bool {
    unsafe { reovim_cmd_close_terminal(buf, &raw const reovim_buffer_command_host) }
}

/// # Safety
/// `buf` is a live Neovim buffer.
#[unsafe(export_name = "can_abandon")]
pub unsafe extern "C-unwind" fn retired_can_abandon(buf: *mut c_void, forceit: bool) -> bool {
    unsafe { reovim_cmd_can_abandon(buf, forceit, &raw const reovim_buffer_command_host) }
}

/// # Safety
/// Called on the editor thread.
#[unsafe(export_name = "check_changed_any")]
pub unsafe extern "C-unwind" fn retired_check_changed_any(hidden: bool, unload: bool) -> bool {
    unsafe { reovim_cmd_changed_any(hidden, unload, &raw const reovim_buffer_command_host) }
}

/// # Safety
/// Called on the editor thread.
#[unsafe(export_name = "check_fname")]
pub unsafe extern "C-unwind" fn retired_check_fname() -> i32 {
    unsafe { reovim_cmd_check_filename(&raw const reovim_buffer_command_host) }
}

/// # Safety
/// `buf` is a live Neovim buffer.
#[unsafe(export_name = "buf_write_all")]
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
