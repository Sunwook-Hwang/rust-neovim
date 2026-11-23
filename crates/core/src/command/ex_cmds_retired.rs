//! Retired `ex_cmds.c` and `ex_cmds2.c` (REOVIM_RUST_CORE): all 37 C entry points and 11 host
//! tables from `ex_cmds.c`, plus all 22 C entry points and `reovim_buffer_command_host` from
//! `ex_cmds2.c`, along with their file-scope state, offset/id tables, and static C callbacks.
#![allow(non_upper_case_globals, non_snake_case)]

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
    dispatch::{DispatchHost, NativeModifiers},
    display::DisplayHost,
    editing::EditingHost,
    file_edit::{FileEditHost, reovim_do_ecmd},
    filename::FilenameHost,
    global::{
        GlobalHost, reovim_ex_global, reovim_ex_oldfiles, reovim_ex_substitute_entry,
        reovim_ex_substitute_preview_entry,
    },
    help::HelpHost,
    line_editing::{LineEditingHost, reovim_do_ascii, reovim_do_move, reovim_ex_append},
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
    sorting::{SortingHost, reovim_ex_sort, reovim_ex_uniq},
    sub_preview::PreviewHost,
    substitute_controller::{SubstituteHost, reovim_do_sub},
    substitution::{
        Flags, Replacement, SubstitutionHost, reovim_filter_append_redir, reovim_filter_command,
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
use crate::decoration::ApiString;
use crate::decoration_retired::reovim_decoration_host;
use crate::garray::string_len;
use crate::regex::{MultiMatch, Prog, RegexHost};
use crate::value::{Value, mbyte::Position};
use core::{
    ffi::{CStr, c_void},
    ptr,
};

/// `OptVal` holding a `String` (`CSTR_AS_OPTVAL` / `STATIC_CSTR_AS_OPTVAL`).
#[repr(C)]
struct OptVal {
    kind: i32,
    data: ApiString,
}

/// `Callback` (`eval/typval_defs.h`), 16 bytes, 8-byte aligned.
#[repr(C)]
struct Callback {
    data: *mut c_void,
    kind: i32,
}

const CALLBACK_NONE: Callback = Callback {
    data: ptr::null_mut(),
    kind: 0,
};

const IOSIZE: usize = 1025;
const MSG_BUF_LEN: usize = 480;
const MAXPATHL: usize = 4096;
const CMOD_FLAGS: usize = 0;
const CMOD_TAB: usize = 8;
const OPT_VAL_STRING: i32 = 2;
const OPT_SHORTMESS: i32 = 267;
const OPT_INCCOMMAND: i32 = 144;
const SID_NONE: i32 = -6;
const EXPAND_NOTHING: i32 = 0;
const HLF_R: i32 = 18;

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

#[allow(clashing_extern_declarations)]
unsafe extern "C" {
    // External host tables still defined in C.
    static reovim_ex_range_host: RangeHost;
    static reovim_ex_operation_host: OperationHost;
    static reovim_ex_navigation_host: NavigationHost;
    static reovim_ex_setting_host: SettingHost;
    static reovim_ex_service_host: ServiceHost;
    static reovim_help_host: HelpHost;
    static reovim_filename_host: FilenameHost;
    static reovim_dispatch_host: DispatchHost;
    static reovim_normal_command_host: NormalCommandHost;
    static reovim_ex_display_host: DisplayHost;
    static reovim_editing_host: EditingHost;
    static reovim_commandline_host: CommandlineHost;
    static reovim_regex_host: RegexHost;

    // C globals referenced by the 12 host tables.
    static p_gd: i32;
    static p_sh: *mut u8;
    static p_shq: *mut u8;
    static p_srr: *mut u8;
    static mut silent_mode: bool;
    static mut info_message: bool;
    static mut global_busy: i32;
    static mut msg_didout: bool;
    static mut msg_col: i32;
    static msg_scrolled: i32;
    static p_report: i64;
    static KeyTyped: bool;
    static got_int: bool;
    static mut sub_nsubs: i32;
    static mut sub_nlines: i32;
    static mut msg_buf: u8;
    static Rows: i32;
    static Columns: i32;
    static mut p_window: i64;
    static mut cmdmod: NativeModifiers;
    static VIsual_active: bool;
    static mut VIsual: Position;
    static mut secure: i32;
    static sandbox: i32;
    static mut au_new_curbuf: BufferReference;
    static mut redraw_tabline: bool;
    static mut msg_scroll: i32;
    static mut quit_more: bool;
    static p_rdt: i64;
    static p_ic: i32;
    static mut IObuff: u8;
    static mut disable_fold_update: i32;
    static mut need_wait_return: bool;
    static mut lines_left: i32;
    static p_wa: i32;
    static p_cpo: *mut u8;
    static p_dir: *mut u8;
    static emsg_silent: i32;
    static mut bangredo: bool;
    static p_warn: i32;
    static autocmd_busy: bool;
    static msg_silent: i32;
    static mut msg_row: i32;
    static mut did_check_timestamps: bool;
    static mut need_check_timestamps: bool;
    static p_stmp: i32;
    static p_shm: *mut u8;
    static p_icm: *mut u8;
    static mut p_so: i64;
    static p_sol: i32;
    static p_ur: i64;
    static keep_help_flag: bool;
    static mut swap_exists_action: i32;
    static skip_redraw: bool;
    static mut msg_scrolled_ign: bool;
    static mut cmdwin_type: i32;
    static cmdwin_buf: *mut c_void;
    static mut cmdwin_win: *mut c_void;
    static mut cmdwin_old_curwin: *mut c_void;
    static mut no_u_sync: i32;
    static mut p_lz: i32;
    static mut search_match_lines: i32;
    static mut search_match_endcol: i32;
    static mut highlight_match: bool;
    static p_ch: i64;
    static p_cwh: i64;
    static p_aw: i32;
    static p_awa: i32;
    static p_write: i32;
    static p_confirm: i32;
    static mut exiting: bool;
    static vgetc_busy: i32;
    static cmdline_row: i32;
    static msg_didany: bool;
    static mut no_wait_return: i32;
    static mut listcmd_busy: bool;
    static mut msg_listdo_overwrite: i32;
    static prevwin: *mut c_void;
    static mut no_check_timestamps: i32;
    static mut emsg_off: i32;

    // C functions referenced by the 12 host tables and static callbacks.
    fn vim_isIDc(c: i32) -> bool;
    fn rem_backslash(str: *const u8) -> bool;
    fn invocation_path_tail(invocation: *mut u8, len: *mut usize) -> *mut u8;
    fn get_cursor_line_ptr() -> *mut u8;
    fn get_indent() -> i32;
    fn set_indent(size: i32, flags: i32) -> bool;
    fn check_pos(buf: *mut c_void, pos: *mut Position);
    fn check_cursor(win: *mut c_void);
    fn changed_line_abv_curs();
    fn get_vim_var_str(index: i32) -> *mut u8;
    fn get_indent_lnum(lnum: i32) -> i32;
    fn check_cursor_lnum(win: *mut c_void);
    fn save_re_pat(idx: i32, pat: *mut u8, patlen: usize, magic: i32);
    fn add_to_history(histype: i32, new_entry: *const u8, len: usize, in_map: bool, sep: i32);
    fn os_file_mkdir(path: *mut u8, mode: i32) -> i32;
    fn shortmess(x: i32) -> bool;
    fn fileinfo(fullname: i32, shorthelp: i32, forceit: bool);
    fn fname_expand(buf: *mut c_void, ffname: *mut *mut u8, sfname: *mut *mut u8);
    fn otherfile(ffname: *mut u8) -> bool;
    fn vim_regfree(prog: *mut Prog);
    fn tv_get_string(varp: *const Value) -> *const u8;
    fn fast_breakcheck();
    fn last_search_pat() -> *mut u8;
    fn get_cursor_pos_ptr() -> *mut u8;
    fn get_fileformat(buf: *const c_void) -> i32;
    fn vim_isprintc(c: i32) -> bool;
    fn transchar_nonprint(buf: *const c_void, charbuf: *mut u8, c: i32);
    fn get_digraph_for_char(val: i32) -> *mut u8;
    fn utf_iscomposing_first(c: i32) -> bool;
    fn dialog_msg(buff: *mut u8, format: *mut u8, fname: *mut u8);
    fn fix_fname(fname: *const u8) -> *mut u8;
    fn buflist_findname(ffname: *mut u8) -> *mut c_void;
    fn makeswapname(
        fname: *mut u8,
        ffname: *mut u8,
        buf: *mut c_void,
        dir_name: *mut u8,
    ) -> *mut u8;
    fn augroup_exists(name: *const u8) -> bool;
    fn ui_cursor_goto(row: i32, col: i32);
    fn AppendToRedobuffLit(s: *const u8, len: i32);
    fn AppendToRedobuff(s: *const u8);
    fn vim_tempname() -> *mut u8;
    fn invalidate_botline_win(wp: *mut c_void);
    fn write_lnum_adjust(offset: i32);
    fn os_remove(path: *const u8) -> i32;
    fn add_win_cmd_modifiers(
        buf: *mut u8,
        cmod: *const NativeModifiers,
        multi_mods: *mut bool,
    ) -> usize;
    fn shell_build_argv(cmd: *const u8, extra_args: *const u8) -> *mut *mut u8;
    fn shell_free_argv(args: *mut *mut u8);
    fn set_option_direct(option: i32, value: OptVal, flags: i32, sid: i32);
    #[cfg(any(target_os = "macos", windows))]
    fn path_fix_case(name: *mut u8);
    fn win_valid_any_tab(win: *mut c_void) -> bool;
    fn buf_valid(buf: *mut c_void) -> bool;
    fn buflist_altfpos(win: *mut c_void);
    fn buflist_findfmark(buf: *mut c_void) -> *mut Position;
    fn buf_copy_options(buf: *mut c_void, flags: i32);
    fn terminal_running(buf: *const c_void) -> bool;
    fn set_file_options(set_options: bool, eap: *mut Exarg);
    fn set_forced_fenc(eap: *mut Exarg);
    fn get_winopts(buf: *mut c_void);
    fn prepare_help_buffer();
    fn bt_help(buf: *const c_void) -> bool;
    fn buf_clear_file(buf: *mut c_void);
    fn curwin_init();
    fn foldUpdateAll(win: *mut c_void);
    fn diff_buf_add(buf: *mut c_void);
    fn diff_invalidate(buf: *mut c_void);
    fn check_cursor_col(win: *mut c_void);
    fn check_lnums(do_curwin: bool);
    fn plines_m_win_fill(wp: *mut c_void, first: i32, last: i32) -> i32;
    fn terminal_check_size(buf: *mut c_void);
    fn re_multiline(prog: *const Prog) -> i32;
    fn do_check_cursorbind();
    fn getvcol(
        wp: *mut c_void,
        pos: *mut Position,
        start: *mut i32,
        cursor: *mut i32,
        end: *mut i32,
    );
    fn gotocmdline(clr: bool);
    fn scrollup_clamp();
    fn scrolldown_clamp();
    fn coladvance(wp: *mut c_void, wcol: i32) -> i32;
    fn hasAnyFolding(win: *mut c_void) -> i32;
    fn changed_window_setting(wp: *mut c_void);
    fn get_search_pat() -> *mut u8;
    fn set_bufref(bufref: *mut BufferReference, buf: *mut c_void);
    fn bufref_valid(bufref: *mut BufferReference) -> bool;
    fn bufIsChanged(buf: *mut c_void) -> bool;
    fn bt_dontwrite(buf: *mut c_void) -> bool;
    fn buf_hide(buf: *mut c_void) -> bool;
    fn buflist_findnr(nr: i32) -> *mut c_void;
    fn buf_spname(buf: *mut c_void) -> *const u8;
    fn setpcmark();
    fn editing_arg_idx(win: *mut c_void) -> bool;
    fn buf_check_timestamp(buf: *mut c_void) -> i32;
    fn set_vim_var_string(nr: i32, val: *const u8, len: isize);
    fn vim_FullName(
        fname: *const core::ffi::c_char,
        buf: *mut core::ffi::c_char,
        len: usize,
        force: bool,
    ) -> i32;
}

#[allow(clashing_extern_declarations)]
unsafe extern "C-unwind" {
    fn check_can_set_curbuf_forceit(forceit: i32) -> bool;
    fn curbuf_locked() -> bool;
    fn search_regcomp(
        pat: *mut u8,
        patlen: usize,
        used_pat: *mut *mut u8,
        pat_save: i32,
        pat_use: i32,
        options: i32,
        regmatch: *mut MultiMatch,
    ) -> i32;
    fn mark_adjust(line1: i32, line2: i32, amount: i32, amount_after: i32, set_op: i32);
    fn mark_adjust_nofold(line1: i32, line2: i32, amount: i32, amount_after: i32, set_op: i32);
    fn foldMoveRange(wp: *mut c_void, gap: *mut c_void, line1: i32, line2: i32, dest: i32);
    fn setaltfname(ffname: *mut u8, sfname: *mut u8, lnum: i32) -> *mut c_void;
    fn bt_dontwrite_msg(buf: *const c_void) -> bool;
    fn buf_name_changed(buf: *mut c_void);
    fn do_doautocmd(arg: *mut u8, do_msg: bool, did_something: *mut bool) -> i32;
    fn no_write_message_buf(buf: *mut c_void);
    fn readfile(
        fname: *mut u8,
        sfname: *mut u8,
        from: i32,
        lines_to_skip: i32,
        lines_to_read: i32,
        eap: *mut Exarg,
        flags: i32,
        silent: bool,
    ) -> i32;
    fn foldUpdate(wp: *mut c_void, top: i32, bot: i32);
    fn buf_ensure_loaded(buf: *mut c_void) -> bool;
    fn reset_VIsual();
    fn close_buffer(
        win: *mut c_void,
        buf: *mut c_void,
        action: i32,
        abort_if_last: bool,
        ignore_abort: bool,
    ) -> bool;
    fn buf_freeall(buf: *mut c_void, flags: i32);
    fn apply_autocmds_retval(
        event: i32,
        fname: *mut u8,
        fname_io: *mut u8,
        force: bool,
        buf: *mut c_void,
        retval: *mut i32,
    ) -> bool;
    fn parse_spelllang(wp: *mut c_void) -> *mut u8;
    #[link_name = "fileinfo"]
    fn fileinfo_unwind(fullname: i32, shorthelp: i32, forceit: bool);
    fn keymap_init() -> *mut u8;
    fn getcmdline_prompt(
        firstc: i32,
        prompt: *mut u8,
        hl_id: i32,
        xp_context: i32,
        xp_arg: *mut u8,
        highlight_callback: Callback,
        one_key: bool,
        mouse_used: *mut bool,
    ) -> *mut u8;
    fn prompt_for_input(
        prompt: *mut u8,
        hl_id: i32,
        cancel_on_ctrl_c: bool,
        mouse_used: *mut bool,
    ) -> i32;
    fn buf_write(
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
    fn no_write_message();
    fn do_argfile(eap: *mut Exarg, argn: i32);
    fn ex_cc(eap: *mut Exarg);
    fn ex_cnext(eap: *mut Exarg);
    fn set_arglist(str: *mut u8);
    fn ex_all(eap: *mut Exarg);
    fn ex_rewind(eap: *mut Exarg);
    fn check_timestamps(focus: i32) -> i32;
}

// ============================================================================
// File-scope mutable state previously in `ex_cmds.c`.
// ============================================================================

static mut sortbuf1: *mut u8 = ptr::null_mut();
static mut sortbuf2: *mut u8 = ptr::null_mut();
static mut sort_lc: bool = false;
static mut sort_ic: bool = false;
static mut sort_nr: bool = false;
static mut sort_rx: bool = false;
static mut sort_flt: bool = false;
static mut sort_abort: bool = false;
static mut prevcmd: *mut u8 = ptr::null_mut();
static mut global_need_msg_kind: bool = false;
static mut append_indent: i32 = 0;
static mut old_sub: Replacement = Replacement {
    sub: ptr::null_mut(),
    timestamp: 0,
    additional_data: ptr::null_mut(),
};
static mut global_need_beginline: i32 = 0;
static mut reovim_substitute_flags: Flags = Flags {
    do_all: false,
    do_ask: false,
    do_count: false,
    do_error: true,
    do_print: false,
    do_list: false,
    do_number: false,
    do_ic: 0, // kSubHonorOptions
};
static mut reovim_substitute_highlight: i32 = 0;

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

static reovim_global_ids: [i32; 7] = [2, 1, 0, 2, 32, 64, 133];

static reovim_line_sorting_ids: [i32; 8] = [1, 2, 4, 128, 1, 0, 1, 5];

static reovim_line_editing_offsets: [usize; 8] = [40, 8, 640, 7704, 7728, 40, 10108, 7840];
static reovim_line_editing_ids: [i32; 14] = [0, 1, 2048, 1, 1, 43, 0, 16, 1, 32, 8, 1, 6, 2];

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

static reovim_substitute_offsets: [usize; 9] = [148, 608, 10584, 1136, 952, 856, 7704, 7728, 12720];
static reovim_substitute_ids: [i32; 14] = [
    4096, 555, 2, 1, 0, 2147483647, 32, 117, 35, 2147483647, 0, 1, 2048, 5,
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

unsafe extern "C-unwind" fn do_sub(
    eap: *mut Exarg,
    tm: u64,
    cmdpreview_ns: i32,
    cmdpreview_bufnr: i32,
) -> i32 {
    unsafe {
        reovim_do_sub(
            eap,
            tm,
            cmdpreview_ns,
            cmdpreview_bufnr,
            &raw const reovim_substitute_controller_host,
        )
    }
}

unsafe extern "C-unwind" fn delbuf_msg(name: *mut u8) {
    unsafe { reovim_write_deleted(name, &raw const reovim_write_host) }
}

unsafe extern "C" fn reovim_command_preview_shortmess(text: *const u8) {
    unsafe {
        set_option_direct(
            OPT_SHORTMESS,
            OptVal {
                kind: OPT_VAL_STRING,
                data: borrowed(text),
            },
            0,
            SID_NONE,
        );
    }
}

unsafe extern "C" fn reovim_file_edit_case(text: *mut u8) {
    #[cfg(any(target_os = "macos", windows))]
    unsafe {
        path_fix_case(text);
    }
    #[cfg(not(any(target_os = "macos", windows)))]
    let _ = text;
}

unsafe extern "C" fn reovim_file_edit_last_position(buffer: *mut c_void) -> Position {
    unsafe { *buflist_findfmark(buffer) }
}

unsafe extern "C-unwind" fn reovim_file_edit_autocmd_retval(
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

unsafe extern "C-unwind" fn reovim_substitute_command_prompt(prompt: *mut u8) -> *mut u8 {
    unsafe {
        getcmdline_prompt(
            -1,
            prompt,
            0,
            EXPAND_NOTHING,
            ptr::null_mut(),
            CALLBACK_NONE,
            false,
            ptr::null_mut(),
        )
    }
}

unsafe extern "C-unwind" fn reovim_substitute_prompt(prompt: *mut u8) -> i32 {
    unsafe { prompt_for_input(prompt, HLF_R, true, ptr::null_mut()) }
}

unsafe extern "C" fn reovim_substitute_has_folds(window: *mut c_void) -> bool {
    unsafe { hasAnyFolding(window) != 0 }
}

unsafe extern "C" fn reovim_substitute_disable_preview() {
    unsafe {
        set_option_direct(
            OPT_INCCOMMAND,
            OptVal {
                kind: OPT_VAL_STRING,
                data: ApiString {
                    data: s(c"").cast_mut(),
                    size: 0,
                },
            },
            0,
            SID_NONE,
        );
    }
}

unsafe extern "C" fn reovim_substitute_mark_adjust(
    line1: i32,
    line2: i32,
    amount: i32,
    amount_after: i32,
    set_op: i32,
) {
    unsafe { mark_adjust(line1, line2, amount, amount_after, set_op) }
}

unsafe extern "C-unwind" fn reovim_buffer_check_timestamp(buf: *mut c_void) -> i32 {
    unsafe { buf_check_timestamp(buf) }
}

unsafe extern "C" fn reovim_buffer_full_name(
    fname: *const u8,
    buf: *mut u8,
    len: usize,
    force: bool,
) -> i32 {
    unsafe { vim_FullName(fname.cast(), buf.cast(), len, force) }
}

// ============================================================================
// Exported host tables (11 from `ex_cmds.c` + 1 from `ex_cmds2.c`).
// ============================================================================

// SAFETY: these host tables are immutable and their pointers name process-lifetime objects.
unsafe impl Sync for SubstitutionHost {}
unsafe impl Sync for PrintingHost {}
unsafe impl Sync for WriteHost {}
unsafe impl Sync for GlobalHost {}
unsafe impl Sync for SortingHost {}
unsafe impl Sync for LineEditingHost {}
unsafe impl Sync for WriteControllerHost {}
unsafe impl Sync for ShellControllerHost {}
unsafe impl Sync for PreviewHost {}
unsafe impl Sync for FileEditHost {}
unsafe impl Sync for SubstituteHost {}
unsafe impl Sync for BufferCommandHost {}

#[unsafe(no_mangle)]
pub static reovim_substitution_host: SubstitutionHost = SubstitutionHost {
    range: &raw const reovim_ex_range_host,
    replacement: &raw mut old_sub,
    previous: &raw mut prevcmd,
    global_default: &raw const p_gd,
    ids: (&raw const reovim_substitution_ids).cast(),
    shell: &raw const p_sh,
    shell_quote: &raw const p_shq,
    shell_redir: &raw const p_srr,
    unix: cfg!(unix),
    identifier: vim_isIDc,
    rem_backslash,
    invocation: invocation_path_tail,
};

unsafe extern "C" fn reovim_linetabsize_str(s: *mut u8) -> i32 {
    unsafe { crate::cursor::plines::retired::entry_linetabsize_col(0, s) }
}

#[unsafe(no_mangle)]
pub static reovim_printing_host: PrintingHost = PrintingHost {
    range: &raw const reovim_ex_range_host,
    operations: &raw const reovim_ex_operation_host,
    navigation: &raw const reovim_ex_navigation_host,
    help: &raw const reovim_help_host,
    services: &raw const reovim_ex_service_host,
    offsets: (&raw const reovim_printing_offsets).cast(),
    ids: (&raw const reovim_printing_ids).cast(),
    silent: &raw mut silent_mode,
    info: &raw mut info_message,
    busy: &raw mut global_busy,
    need_kind: &raw mut global_need_msg_kind,
    need_begin: &raw mut global_need_beginline,
    did_out: &raw mut msg_didout,
    message_col: &raw const msg_col,
    scrolled: &raw const msg_scrolled,
    report: &raw const p_report,
    key_typed: &raw const KeyTyped,
    interrupted: &raw const got_int,
    substitutions: &raw mut sub_nsubs,
    sub_lines: &raw mut sub_nlines,
    message_buffer: &raw mut msg_buf,
    message_capacity: MSG_BUF_LEN,
    rows: &raw const Rows,
    columns: &raw const Columns,
    window_height: &raw mut p_window,
    modifier_flags: (&raw const cmdmod).wrapping_byte_add(CMOD_FLAGS).cast(),
    visual_active: &raw const VIsual_active,
    visual: &raw mut VIsual,
    locale_sort: &raw const sort_lc,
    ignore_case_sort: &raw const sort_ic,
    cursor_line: get_cursor_line_ptr,
    line_width: reovim_linetabsize_str,
    indent: get_indent,
    set_indent,
    check_position: check_pos,
    check_cursor,
    changed_above: changed_line_abv_curs,
    variable: get_vim_var_str,
    append_indent: &raw mut append_indent,
    indent_line: get_indent_lnum,
    check_cursor_line: check_cursor_lnum,
    append_command: retired_ex_append,
    save_pattern: save_re_pat,
    history: add_to_history,
};

#[unsafe(no_mangle)]
pub static reovim_write_host: WriteHost = WriteHost {
    range: &raw const reovim_ex_range_host,
    buffers: &raw const reovim_buffer_command_host,
    operations: &raw const reovim_ex_operation_host,
    offsets: (&raw const reovim_write_offsets).cast(),
    ids: (&raw const reovim_write_ids).cast(),
    secure: &raw mut secure,
    sandbox: &raw const sandbox,
    new_buffer: &raw mut au_new_curbuf,
    redraw_tabline: &raw mut redraw_tabline,
    mkdir: os_file_mkdir,
    short_message: shortmess,
    file_info: fileinfo,
    can_set: check_can_set_curbuf_forceit,
    buffer_locked: curbuf_locked,
    expand: fname_expand,
    other_file: otherfile,
    check_cursor: check_cursor_lnum,
};

#[unsafe(no_mangle)]
pub static reovim_global_host: GlobalHost = GlobalHost {
    range: &raw const reovim_ex_range_host,
    printing: &raw const reovim_printing_host,
    filename: &raw const reovim_filename_host,
    dispatch: &raw const reovim_dispatch_host,
    ids: (&raw const reovim_global_ids).cast(),
    scroll: &raw mut msg_scroll,
    quit_more: &raw mut quit_more,
    redraw_timeout: &raw const p_rdt,
    compile: search_regcomp,
    free_regexp: vim_regfree,
    string: tv_get_string,
    substitute: do_sub,
};

#[unsafe(no_mangle)]
pub static reovim_line_sorting_host: SortingHost = SortingHost {
    printing: &raw const reovim_printing_host,
    first: &raw mut sortbuf1,
    second: &raw mut sortbuf2,
    locale: &raw mut sort_lc,
    ignore_case: &raw mut sort_ic,
    numeric: &raw mut sort_nr,
    regex_key: &raw mut sort_rx,
    float: &raw mut sort_flt,
    aborted: &raw mut sort_abort,
    regexp_ignore: &raw const p_ic,
    ids: (&raw const reovim_line_sorting_ids).cast(),
    breakcheck: fast_breakcheck,
    last_pattern: last_search_pat,
    free_regexp: vim_regfree,
    adjust: mark_adjust,
};

#[unsafe(no_mangle)]
pub static reovim_line_editing_host: LineEditingHost = LineEditingHost {
    printing: &raw const reovim_printing_host,
    normal: &raw const reovim_normal_command_host,
    offsets: (&raw const reovim_line_editing_offsets).cast(),
    ids: (&raw const reovim_line_editing_ids).cast(),
    io: &raw mut IObuff,
    io_size: IOSIZE,
    disable_fold: &raw mut disable_fold_update,
    append_indent: &raw mut append_indent,
    wait_return: &raw mut need_wait_return,
    lines_left: &raw mut lines_left,
    adjust_nofold: mark_adjust_nofold,
    fold_move: foldMoveRange,
    indent: get_indent_lnum,
    check_cursor_line: check_cursor_lnum,
    cursor_data: get_cursor_pos_ptr,
    fileformat: get_fileformat,
    printable: vim_isprintc,
    nonprint: transchar_nonprint,
    digraph: get_digraph_for_char,
    composing: utf_iscomposing_first,
};

#[unsafe(no_mangle)]
pub static reovim_write_controller_host: WriteControllerHost = WriteControllerHost {
    write: &raw const reovim_write_host,
    normal: &raw const reovim_normal_command_host,
    display: &raw const reovim_ex_display_host,
    offsets: (&raw const reovim_write_controller_offsets).cast(),
    ids: (&raw const reovim_write_controller_ids).cast(),
    unix: cfg!(unix),
    write_any: &raw const p_wa,
    cpoptions: &raw const p_cpo,
    directory: &raw const p_dir,
    error_silent: &raw const emsg_silent,
    path_size: MAXPATHL,
    format_prompt: dialog_msg,
    fix_name: fix_fname,
    alternate: setaltfname,
    find_name: buflist_findname,
    dontwrite_message: bt_dontwrite_msg,
    swap_name: makeswapname,
    name_changed: buf_name_changed,
    group_exists: augroup_exists,
    do_autocmd: do_doautocmd,
    no_write_buffer: no_write_message_buf,
};

#[unsafe(no_mangle)]
pub static reovim_shell_controller_host: ShellControllerHost = ShellControllerHost {
    write: &raw const reovim_write_controller_host,
    printing: &raw const reovim_printing_host,
    substitution: &raw const reovim_substitution_host,
    modifiers: &raw mut cmdmod,
    offsets: (&raw const reovim_shell_controller_offsets).cast(),
    ids: (&raw const reovim_shell_controller_ids).cast(),
    bang_redo: &raw mut bangredo,
    warning: &raw const p_warn,
    autocmd_busy: &raw const autocmd_busy,
    message_silent: &raw const msg_silent,
    message_row: &raw mut msg_row,
    message_col: &raw mut msg_col,
    did_timestamps: &raw mut did_check_timestamps,
    need_timestamps: &raw mut need_check_timestamps,
    temp_files: &raw const p_stmp,
    cursor_goto: ui_cursor_goto,
    redo_literal: AppendToRedobuffLit,
    redo: AppendToRedobuff,
    tempname: vim_tempname,
    invalidate_bottom: invalidate_botline_win,
    readfile,
    adjust: mark_adjust,
    write_adjust: write_lnum_adjust,
    fold_update: foldUpdate,
    remove: os_remove,
    window_modifiers: add_win_cmd_modifiers,
    shell_argv: shell_build_argv,
    free_argv: shell_free_argv,
};

#[unsafe(no_mangle)]
pub static reovim_command_preview_host: PreviewHost = PreviewHost {
    range: &raw const reovim_ex_range_host,
    operations: &raw const reovim_ex_operation_host,
    decoration: &raw const reovim_decoration_host,
    shortmess: &raw const p_shm,
    inccommand: &raw const p_icm,
    set_shortmess: reovim_command_preview_shortmess,
    ensure_loaded: buf_ensure_loaded,
};

#[unsafe(no_mangle)]
pub static reovim_file_edit_host: FileEditHost = FileEditHost {
    editing: &raw const reovim_editing_host,
    write: &raw const reovim_write_controller_host,
    commandline: &raw const reovim_commandline_host,
    offsets: (&raw const reovim_file_edit_offsets).cast(),
    ids: (&raw const reovim_file_edit_ids).cast(),
    insensitive: cfg!(any(target_os = "macos", windows)),
    scrolloff: &raw mut p_so,
    startofline: &raw const p_sol,
    undo_reload: &raw const p_ur,
    keep_help: &raw const keep_help_flag,
    swap_action: &raw mut swap_exists_action,
    skip_redraw: &raw const skip_redraw,
    message_scrolled_ignore: &raw mut msg_scrolled_ign,
    command_window_type: &raw mut cmdwin_type,
    command_window_buffer: &raw const cmdwin_buf,
    command_window: &raw mut cmdwin_win,
    command_window_old: &raw mut cmdwin_old_curwin,
    new_autocmd_buffer: &raw mut au_new_curbuf,
    fix_case: reovim_file_edit_case,
    reset_visual: reset_VIsual,
    valid_any_window: win_valid_any_tab,
    valid_buffer: buf_valid,
    alternate_position: buflist_altfpos,
    last_position: reovim_file_edit_last_position,
    deleted_message: delbuf_msg,
    copy_options: buf_copy_options,
    close: close_buffer,
    terminal_running,
    file_options: set_file_options,
    force_encoding: set_forced_fenc,
    window_options: get_winopts,
    prepare_help: prepare_help_buffer,
    is_help: bt_help,
    free_buffer: buf_freeall,
    clear_file: buf_clear_file,
    window_init: curwin_init,
    update_folds: foldUpdateAll,
    autocmd_retval: reovim_file_edit_autocmd_retval,
    cursor_line: get_cursor_line_ptr,
    changed_above: changed_line_abv_curs,
    diff_add: diff_buf_add,
    diff_invalidate,
    parse_spell: parse_spelllang,
    check_line: check_cursor_lnum,
    check_column: check_cursor_col,
    check_lines: check_lnums,
    shortmess,
    fileinfo: fileinfo_unwind,
    keymap_init,
    filled_lines: plines_m_win_fill,
    terminal_size: terminal_check_size,
};

#[unsafe(no_mangle)]
pub static reovim_substitute_controller_host: SubstituteHost = SubstituteHost {
    global: &raw const reovim_global_host,
    normal: &raw const reovim_normal_command_host,
    display: &raw const reovim_ex_display_host,
    substitution: &raw const reovim_substitution_host,
    preview: &raw const reovim_command_preview_host,
    regex: &raw const reovim_regex_host,
    offsets: (&raw const reovim_substitute_offsets).cast(),
    ids: (&raw const reovim_substitute_ids).cast(),
    flags: &raw mut reovim_substitute_flags,
    preview_highlight: &raw mut reovim_substitute_highlight,
    no_undo_sync: &raw mut no_u_sync,
    lazy: &raw mut p_lz,
    search_lines: &raw mut search_match_lines,
    search_endcol: &raw mut search_match_endcol,
    highlight: &raw mut highlight_match,
    command_height: &raw const p_ch,
    command_window_height: &raw const p_cwh,
    need_wait: &raw mut need_wait_return,
    multiline: re_multiline,
    free_regex: vim_regfree,
    cursor_bind: do_check_cursorbind,
    vcol: getvcol,
    command_prompt: reovim_substitute_command_prompt,
    prompt: reovim_substitute_prompt,
    commandline: gotocmdline,
    scroll_up: scrollup_clamp,
    scroll_down: scrolldown_clamp,
    mark_adjust: reovim_substitute_mark_adjust,
    advance: coladvance,
    has_folds: reovim_substitute_has_folds,
    changed_window: changed_window_setting,
    disable_preview: reovim_substitute_disable_preview,
    search_pattern: get_search_pat,
};

#[unsafe(no_mangle)]
pub static reovim_buffer_command_host: BufferCommandHost = BufferCommandHost {
    range: &raw const reovim_ex_range_host,
    navigation: &raw const reovim_ex_navigation_host,
    settings: &raw const reovim_ex_setting_host,
    services: &raw const reovim_ex_service_host,
    offsets: (&raw const reovim_buffer_command_offsets).cast(),
    ids: (&raw const reovim_buffer_command_ids).cast(),
    autowrite: &raw const p_aw,
    autowrite_all: &raw const p_awa,
    write: &raw const p_write,
    confirm: &raw const p_confirm,
    modifier_flags: (&raw const cmdmod).wrapping_byte_add(CMOD_FLAGS).cast(),
    modifier_tab: (&raw mut cmdmod).wrapping_byte_add(CMOD_TAB).cast(),
    exiting: &raw mut exiting,
    get_busy: &raw const vgetc_busy,
    message_row: &raw mut msg_row,
    command_row: &raw const cmdline_row,
    message_col: &raw mut msg_col,
    message_out: &raw mut msg_didout,
    message_any: &raw const msg_didany,
    no_wait: &raw mut no_wait_return,
    list_busy: &raw mut listcmd_busy,
    interrupted: &raw const got_int,
    overwrite: &raw mut msg_listdo_overwrite,
    previous_window: &raw const prevwin,
    no_check: &raw mut no_check_timestamps,
    emsg_off: &raw mut emsg_off,
    set_ref: set_bufref,
    valid_ref: bufref_valid,
    changed: bufIsChanged,
    dontwrite: bt_dontwrite,
    hide: buf_hide,
    write_buffer: buf_write,
    check_overwrite: retired_check_overwrite,
    no_write: no_write_message,
    find_buffer: buflist_findnr,
    special_name: buf_spname,
    mark: setpcmark,
    editing_argument: editing_arg_idx,
    argument_file: do_argfile,
    quickfix_first: ex_cc,
    quickfix_next: ex_cnext,
    argument_list: set_arglist,
    all: ex_all,
    rewind: ex_rewind,
    timestamp: reovim_buffer_check_timestamp,
    timestamps: check_timestamps,
    swap_command: retired_set_swapcommand,
    variable_string: set_vim_var_string,
    full_name: reovim_buffer_full_name,
};

// ============================================================================
// Exported C entry points from `ex_cmds.c` (37 functions).
// ============================================================================

/// # Safety
/// Called from Neovim C command dispatch on the editor thread.
#[unsafe(export_name = "do_ascii")]
pub unsafe extern "C-unwind" fn retired_do_ascii(_eap: *mut Exarg) {
    unsafe { reovim_do_ascii(&raw const reovim_line_editing_host) }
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
    unsafe { reovim_ex_sort(eap, &raw const reovim_line_sorting_host) }
}

/// # Safety
/// `eap` is a live Ex command argument.
#[unsafe(export_name = "ex_uniq")]
pub unsafe extern "C-unwind" fn retired_ex_uniq(eap: *mut Exarg) {
    unsafe { reovim_ex_uniq(eap, &raw const reovim_line_sorting_host) }
}

/// # Safety
/// Called on the editor thread with valid line numbers for the current buffer.
#[unsafe(export_name = "do_move")]
pub unsafe extern "C-unwind" fn retired_do_move(line1: i32, line2: i32, dest: i32) -> i32 {
    unsafe { reovim_do_move(line1, line2, dest, &raw const reovim_line_editing_host) }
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
    unsafe { reovim_ex_append(eap, &raw const reovim_line_editing_host) }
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
    unsafe { reovim_ex_global(eap, &raw const reovim_global_host) }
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
    unsafe { reovim_ex_substitute_entry(eap, &raw const reovim_global_host) }
}

/// # Safety
/// `eap` is a live Ex command argument.
#[unsafe(export_name = "ex_substitute_preview")]
pub unsafe extern "C-unwind" fn retired_ex_substitute_preview(
    eap: *mut Exarg,
    cmdpreview_ns: i32,
    cmdpreview_bufnr: i32,
) -> i32 {
    unsafe {
        reovim_ex_substitute_preview_entry(
            eap,
            cmdpreview_ns,
            cmdpreview_bufnr,
            &raw const reovim_global_host,
        )
    }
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
    unsafe { reovim_ex_oldfiles(eap, &raw const reovim_global_host) }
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
