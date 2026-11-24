//! Retired `optionstr.c` (REOVIM_RUST_CORE): its C entry points (the `did_set_*`,
//! `expand_set_*` option callbacks the generated option table names, plus the string-option
//! helpers other C files call), its file-scope state and tables, the former `static` host
//! helpers, and the `reovim_option_host` / `reovim_option_string_host` tables. Every entry
//! point calls the Rust implementation with the host table the C wrapper passed. Offsets,
//! enum values and sizes are the values the C initializers evaluated to;
//! `tests/options_retired_optionstr_verify.py` checks them against the original C
//! expressions.
#![allow(non_upper_case_globals, non_snake_case)]
use super::strings::StringHost;
use super::*;
use crate::completion::{CommandContextRule, CommandKeyRule};
use crate::decoration::{ApiArray, ApiData, ApiError, ApiObject, ApiString};
use crate::decoration_provider::SyncWrap;
use crate::message::FormatArg::{self, Signed, Str};
use crate::message::{semsg_fmt, smsg_fmt};

// The C globals and functions the tables and helpers name. Other modules declare some of
// them with other pointee types.
#[allow(clashing_extern_declarations)]
unsafe extern "C" {
    static mut allbuf_lock: i32;
    static mut allow_keys: i32;
    static mut bkc_flags: u32;
    static mut breakat_flags: u8;
    static cia_flags: u8;
    static mut cmd_silent: bool;
    static cmdline_star: i32;
    static mut cmdline_was_last_drawn: bool;
    static mut cmdmod: u8;
    static cmdmsg_rl: bool;
    static cmdpreview: bool;
    static mut cmdwin_level: i32;
    static mut cmdwin_type: i32;
    static cot_flags: u32;
    static mut current_sctx: u8;
    static mut default_gridview: u8;
    static mut did_emsg: i32;
    static mut didset_vim: bool;
    static mut didset_vimruntime: bool;
    static mut empty_string_option: u8;
    static mut emsg_off: i32;
    static mut emsg_on_display: bool;
    static mut emsg_silent: u8;
    static mut escape_chars: *mut u8;
    static mut ex_normal_busy: i32;
    static mut exec_from_reg: bool;
    static mut exmode_active: bool;
    static mut global_busy: i32;
    static mut got_int: bool;
    static mut highlight_match: u8;
    static mut info_message: bool;
    static mut IObuff: u8;
    static KeyStuffed: i32;
    static mut KeyTyped: u8;
    static mut km_startsel: bool;
    static mut km_stopsel: bool;
    static mut lines_left: i32;
    static mut magic_overruled: i32;
    static mut mod_mask: i32;
    static mut msg_didany: bool;
    static mut msg_didout: bool;
    static mut msg_grid_adj: u8;
    static mut msg_no_more: bool;
    static mut msg_silent: u8;
    static mut NameBuff: u8;
    static mut need_maketitle: u8;
    static mut new_last_cmdline: *mut u8;
    static mut no_abbr: bool;
    static mut no_hlsearch: bool;
    static mut no_mapping: i32;
    static mut opt_bh_values: *const u8;
    static mut opt_bkc_values: *const u8;
    static mut opt_bt_values: *const u8;
    static mut opt_cot_values: *const u8;
    static mut opt_dip_algorithm_values: *const u8;
    static mut opt_dip_inline_values: *const u8;
    static mut opt_ff_values: *const u8;
    static mut opt_scl_values: *const u8;
    static mut opt_spo_values: *const u8;
    static mut opt_ssop_values: *const u8;
    static mut opt_tc_values: *const u8;
    static mut opt_ve_values: *const u8;
    static mut p_ari: i32;
    static p_arshape: i32;
    static mut p_bdir: u8;
    static mut p_bex: *mut u8;
    static mut p_bg: *mut u8;
    static mut p_bin: i32;
    static mut p_bkc: *mut u8;
    static mut p_breakat: *mut u8;
    static mut p_bs: *mut u8;
    static p_cdpath: *mut u8;
    static mut p_cedit: *mut u8;
    static p_chi: i64;
    static mut p_cia: *mut u8;
    static mut p_columns: i64;
    static mut p_cot: *mut u8;
    static p_cwh: i64;
    static mut p_deco: u8;
    static mut p_dir: *mut u8;
    static mut p_ea: i32;
    static mut p_ei: u8;
    static mut p_enc: *mut u8;
    static mut p_ep: *mut u8;
    static mut p_fcs: *mut u8;
    static mut p_fenc: *mut u8;
    static mut p_ff: *mut u8;
    static mut p_ffs: *const u8;
    static mut p_ffu: *mut u8;
    static p_fic: i32;
    static mut p_flp: *mut u8;
    static mut p_ft: u8;
    static p_hh: i64;
    static p_hlg: *mut u8;
    static p_hls: i32;
    static mut p_ic: i32;
    static p_icm: *mut u8;
    static mut p_iminsert: i64;
    static mut p_imsearch: i64;
    static mut p_is: i32;
    static mut p_isk: *mut u8;
    static mut p_keymap: u8;
    static mut p_km: *mut u8;
    static mut p_kp: *mut u8;
    static mut p_lcs: *mut u8;
    static mut p_lines: i64;
    static mut p_ma: i32;
    static mut p_magic: i32;
    static mut p_mle: i32;
    static p_mouse: *mut u8;
    static mut p_mousescroll: *mut u8;
    static p_mousescroll_hor: i64;
    static p_mousescroll_vert: i64;
    static mut p_paste: u8;
    static p_path: *mut u8;
    static mut p_pm: *mut u8;
    static p_pp: *mut u8;
    static mut p_pumborder: *mut u8;
    static mut p_ri: u8;
    static p_rtp: *mut u8;
    static mut p_ru: i32;
    static p_ruf: u8;
    static mut p_sbr: *mut u8;
    static mut p_scs: i32;
    static mut p_shada: *mut u8;
    static mut p_shm: *mut u8;
    static p_sj: i64;
    static mut p_sm: u8;
    static mut p_so: i64;
    static p_sps: *mut u8;
    static mut p_ssop: *mut u8;
    static mut p_sta: i32;
    static mut p_syn: u8;
    static p_tags: *mut u8;
    static p_tal: u8;
    static p_tbidi: i32;
    static mut p_tc: *mut u8;
    static mut p_titlelen: i64;
    static mut p_ts: i64;
    static mut p_uc: i64;
    static mut p_udf: i32;
    static p_ul: i64;
    static p_vdir: *const u8;
    static mut p_ve: *mut u8;
    static mut p_verbose: i64;
    static p_vfile: *const u8;
    static mut p_vts: *mut u8;
    static mut p_wbr: *mut u8;
    static mut p_wc: i64;
    static mut p_wcm: i64;
    static p_wh: i64;
    static p_wic: i32;
    static mut p_wim: *mut u8;
    static mut p_winborder: *mut u8;
    static mut p_window: i64;
    static p_wiw: i64;
    static mut p_wmh: i64;
    static mut p_wmnu: i32;
    static mut p_wmw: i64;
    static mut pum_want: u8;
    static mut quit_more: bool;
    static mut readonlymode: bool;
    static mut redir_off: bool;
    static mut redraw_tabline: u8;
    static mut redrawing_cmdline: bool;
    static reovim_decor_provider_host: u8;
    static reovim_evaluator_host: u8;
    static reovim_expression_host: u8;
    static reovim_highlight_group_host: crate::highlight_group::GroupHost;
    static reovim_key_host: crate::keycodes::KeyHost;
    static mut reovim_mbyte_host: u8;
    static reovim_option_lifecycle_host: u8;
    static reovim_regex_host: u8;
    static reovim_screen_host: u8;
    static reovim_search_host: crate::search::patterns::SearchHost;
    static reovim_syntax_host: u8;
    static mut reovim_window_host: u8;
    static mut Rows: u8;
    static mut ru_wid: i32;
    static mut sandbox: i32;
    static mut save_p_ls: i32;
    static mut save_p_wmh: i32;
    static mut script_items: crate::garray::GArray;
    static search_last_line: i32;
    static mut search_match_endcol: i32;
    static mut search_match_lines: i32;
    static mut secure: i32;
    static mut silent_mode: u8;
    static skip_redraw: bool;
    static mut spo_flags: u32;
    static ssop_flags: u32;
    static mut starting: i32;
    static mut State: u8;
    static mut stl_syntax: i32;
    static mut t_colors: i32;
    static tc_flags: u32;
    static mut textlock: u8;
    static typebuf: u8;
    static updating_screen: bool;
    static mut ve_flags: u32;
    static mut VIsual_active: bool;
    static wild_menu_showing: u8;
    static mut wim_flags: u8;
    static mut wop_flags: u32;
    static mut exestack: crate::garray::GArray;
    fn aborting() -> bool;
    fn backslash_halve_save(a0: *const u8) -> *mut u8;
    fn call_func_retlist(a0: *const u8, a1: i32, a2: *mut crate::value::Value) -> *mut c_void;
    fn call_func_retstr(a0: *const u8, a1: i32, a2: *mut crate::value::Value) -> *mut c_void;
    fn check_ei(a0: *mut u8) -> i32;
    fn cleanup_help_tags(a0: i32, a1: *mut *mut u8);
    fn csh_like_shell() -> i32;
    fn diff_buf_adjust(a0: *mut c_void);
    fn diffanchors_changed(a0: bool) -> i32;
    fn diffopt_changed() -> i32;
    fn do_filetype_autocmd(a0: *mut c_void, a1: bool) -> bool;
    fn eval_expr(arg: *mut u8, eap: *mut c_void) -> *mut crate::value::Value;
    fn eval_has_provider(name: *const u8, fast: bool) -> bool;
    fn excmd_get_argt(a0: i32) -> u32;
    fn excmd_get_cmdidx(a0: *const u8, a1: usize) -> i32;
    fn execute_cmd(a0: *mut c_void, a1: *mut c_void, a2: bool) -> i32;
    fn expand_argopt(
        a0: *mut u8,
        a1: *mut c_void,
        a2: *mut crate::regex::Match,
        a3: *mut *mut *mut u8,
        a4: *mut i32,
    ) -> i32;
    fn expand_env_save_opt(a0: *mut u8, a1: bool) -> *mut u8;
    fn expand_findfunc(a0: *mut u8, a1: *mut *mut *mut u8, a2: *mut i32) -> i32;
    fn expand_runtime_cmd(a0: *mut u8, a1: *mut i32, a2: *mut *mut *mut u8) -> i32;
    fn expand_tags(a0: bool, a1: *mut u8, a2: *mut i32, a3: *mut *mut *mut u8) -> i32;
    fn expand_wildcards_eval(a0: *mut *mut u8, a1: *mut i32, a2: *mut *mut *mut u8, a3: i32)
    -> i32;
    fn ExpandPackAddDir(a0: *mut u8, a1: *mut i32, a2: *mut *mut *mut u8) -> i32;
    fn ExpandRTDir(
        a0: *mut u8,
        a1: i32,
        a2: *mut i32,
        a3: *mut *mut *mut u8,
        a4: *mut *mut u8,
    ) -> i32;
    fn find_help_tags(a0: *const u8, a1: *mut i32, a2: *mut *mut *mut u8, a3: bool) -> i32;
    fn find_option_len(a0: *const u8, a1: usize) -> i32;
    fn get_echo_hl_id() -> i32;
    fn get_option(a0: i32) -> *mut c_void;
    fn get_shada_parameter(a0: i32) -> i32;
    fn last_search_pattern() -> *mut u8;
    fn last_search_pattern_len() -> usize;
    fn last_set_msg(a0: OptionContext);
    fn match_user(a0: *mut u8) -> i32;
    fn nlua_exec(
        text: ApiString,
        chunkname: *const u8,
        args: ApiArray,
        mode: i32,
        arena: *mut c_void,
        error: *mut ApiError,
    ) -> ApiObject;
    fn on_scrollback_option_changed(a0: *mut c_void);
    fn ptr2cells(a0: *const u8) -> i32;
    fn pum_display(a0: *mut PopupItem, a1: i32, a2: i32, a3: bool, a4: i32);
    fn pum_redraw();
    fn rem_backslash(a0: *const u8) -> bool;
    fn reovim_buffer_option_callback(a0: i32, a1: *mut c_void);
    fn reovim_buffer_option_operations(a0: *mut usize) -> *const BufferOptionOperation;
    fn reovim_dependent_option_fields(a0: i32) -> *const DependentOptionField;
    fn reovim_dependent_option_indices(a0: i32) -> *mut i32;
    fn reovim_option_completion_state() -> *const OptionCompletionState;
    fn reovim_option_terminal_name(a0: i32) -> *mut *mut u8;
    fn reovim_paste_strings(a0: i32) -> *mut *mut u8;
    fn reovim_spell_compile_cap_direct(a0: *mut c_void) -> *const u8;
    fn sb_text_start_cmdline();
    fn set_context_for_expression(a0: *mut c_void, a1: *const u8, a2: i32);
    fn set_context_in_autocmd(a0: *mut c_void, a1: *mut u8, a2: bool) -> *mut u8;
    fn set_context_in_runtime_cmd(a0: *mut c_void, a1: *const u8);
    fn skip_cmd_arg(a0: *mut u8, a1: bool) -> *mut u8;
    fn source_runtime_vim_lua(name: *mut u8, flags: i32) -> i32;
    fn terminal_notify_theme(a0: *mut c_void, a1: bool);
    fn transchar(a0: i32) -> *mut u8;
    fn u_undo_and_forget(a0: i32, a1: bool) -> bool;
    fn ui_call_cmdline_block_append(a0: crate::decoration::ApiArray);
    fn ui_call_cmdline_block_show(a0: crate::decoration::ApiArray);
    fn ui_call_cmdline_show(
        a0: crate::decoration::ApiArray,
        a1: i64,
        a2: crate::decoration::ApiString,
        a3: crate::decoration::ApiString,
        a4: i64,
        a5: i64,
        a6: i64,
    );
    fn undo_cmdmod(a0: *mut c_void);
    fn utf8proc_grapheme_break_stateful(a0: i32, a1: i32, a2: *mut i32) -> bool;
    fn vim_getenv(a0: *const u8) -> *mut u8;
    fn vim_isprintc(a0: i32) -> bool;
    fn vim_iswordc(a0: i32) -> bool;
    fn vim_strsize(a0: *const u8) -> i32;
    fn vim_unsetenv_ext(a0: *const u8);
    fn viml_parser_destroy(a0: *mut c_void);
    fn viml_pexpr_free_ast(a0: crate::completion::CommandExprAst);
    fn viml_pexpr_parse(a0: *mut c_void, a1: i32) -> crate::completion::CommandExprAst;
    fn xmalloc(a0: usize) -> *mut u8;
}

// `path.c`'s retired entry point is declared `C-unwind` by the other Rust users.
unsafe extern "C-unwind" {
    fn expand_wildcards(
        num_pat: i32,
        pat: *mut *mut u8,
        num_file: *mut i32,
        file: *mut *mut *mut u8,
        flags: i32,
    ) -> i32;
}
type ExpandWildcards =
    unsafe extern "C" fn(i32, *mut *mut u8, *mut i32, *mut *mut *mut u8, i32) -> i32;

fn option_host() -> *const OptionHost {
    &raw const REOVIM_OPTION_HOST.0
}
fn string_host() -> *const StringHost {
    &raw const REOVIM_OPTION_STRING_HOST.0
}

// File-scope state of the retired file.

/// `static char *set_opt_callback_orig_option = NULL;`
static mut set_opt_callback_orig_option: *mut u8 = ptr::null_mut();
/// `static char *((*set_opt_callback_func)(expand_T *, int));`
static mut set_opt_callback_func: Option<OptionGetter> = None;
/// `static bool expand_eiw = false;`
static mut expand_eiw: bool = false;
/// `static int reovim_option_syntax_recursion;`
static mut reovim_option_syntax_recursion: i32 = 0;
/// `static char reovim_status_option_error[ERR_BUFLEN];`
static mut STATUS_OPTION_ERROR: [u8; 80] = [0; 80];
/// `static char reovim_option_set_value_error[IOSIZE], reovim_option_set_direct_error[IOSIZE],
/// reovim_option_set_tty_error[IOSIZE];`
static mut SET_VALUE_ERROR: [u8; 1025] = [0; 1025];
static mut SET_DIRECT_ERROR: [u8; 1025] = [0; 1025];
static mut SET_TTY_ERROR: [u8; 1025] = [0; 1025];
/// `static char SHM_ALL[]`: every 'shortmess' flag (the letters before the NUL are removed
/// flags that are ignored).
static mut SHM_ALL: [u8; 23] = *b"rmlwaWtToOsAIcCqFSnfxi\x00";

// `chars_tab` tables of 'listchars' / 'fillchars' (`fcs_chars_T` / `lcs_chars_T` are arrays of
// `schar_T`).
static LCS_TAB: SyncWrap<[CharEntry; 12]> = SyncWrap([
    CharEntry {
        character: (&raw mut lcs_chars).cast::<u32>().wrapping_add(0),
        name: OptionString {
            data: c"eol".as_ptr().cast_mut().cast(),
            size: 3,
        },
        default: ptr::null(),
        fallback: ptr::null(),
    },
    CharEntry {
        character: (&raw mut lcs_chars).cast::<u32>().wrapping_add(1),
        name: OptionString {
            data: c"extends".as_ptr().cast_mut().cast(),
            size: 7,
        },
        default: ptr::null(),
        fallback: ptr::null(),
    },
    CharEntry {
        character: (&raw mut lcs_chars).cast::<u32>().wrapping_add(3),
        name: OptionString {
            data: c"nbsp".as_ptr().cast_mut().cast(),
            size: 4,
        },
        default: ptr::null(),
        fallback: ptr::null(),
    },
    CharEntry {
        character: (&raw mut lcs_chars).cast::<u32>().wrapping_add(2),
        name: OptionString {
            data: c"precedes".as_ptr().cast_mut().cast(),
            size: 8,
        },
        default: ptr::null(),
        fallback: ptr::null(),
    },
    CharEntry {
        character: (&raw mut lcs_chars).cast::<u32>().wrapping_add(4),
        name: OptionString {
            data: c"space".as_ptr().cast_mut().cast(),
            size: 5,
        },
        default: ptr::null(),
        fallback: ptr::null(),
    },
    CharEntry {
        character: (&raw mut lcs_chars).cast::<u32>().wrapping_add(6),
        name: OptionString {
            data: c"tab".as_ptr().cast_mut().cast(),
            size: 3,
        },
        default: ptr::null(),
        fallback: ptr::null(),
    },
    CharEntry {
        character: (&raw mut lcs_chars).cast::<u32>().wrapping_add(9),
        name: OptionString {
            data: c"leadtab".as_ptr().cast_mut().cast(),
            size: 7,
        },
        default: ptr::null(),
        fallback: ptr::null(),
    },
    CharEntry {
        character: (&raw mut lcs_chars).cast::<u32>().wrapping_add(11),
        name: OptionString {
            data: c"lead".as_ptr().cast_mut().cast(),
            size: 4,
        },
        default: ptr::null(),
        fallback: ptr::null(),
    },
    CharEntry {
        character: (&raw mut lcs_chars).cast::<u32>().wrapping_add(12),
        name: OptionString {
            data: c"trail".as_ptr().cast_mut().cast(),
            size: 5,
        },
        default: ptr::null(),
        fallback: ptr::null(),
    },
    CharEntry {
        character: (&raw mut lcs_chars).cast::<u32>().wrapping_add(18),
        name: OptionString {
            data: c"conceal".as_ptr().cast_mut().cast(),
            size: 7,
        },
        default: ptr::null(),
        fallback: ptr::null(),
    },
    CharEntry {
        character: ptr::null_mut(),
        name: OptionString {
            data: c"multispace".as_ptr().cast_mut().cast(),
            size: 10,
        },
        default: ptr::null(),
        fallback: ptr::null(),
    },
    CharEntry {
        character: ptr::null_mut(),
        name: OptionString {
            data: c"leadmultispace".as_ptr().cast_mut().cast(),
            size: 14,
        },
        default: ptr::null(),
        fallback: ptr::null(),
    },
]);
/// `static lcs_chars_T lcs_chars;`
static mut lcs_chars: [u32; 20] = [0; 20];
static FCS_TAB: SyncWrap<[CharEntry; 21]> = SyncWrap([
    CharEntry {
        character: (&raw mut fcs_chars).cast::<u32>().wrapping_add(0),
        name: OptionString {
            data: c"stl".as_ptr().cast_mut().cast(),
            size: 3,
        },
        default: c" ".as_ptr().cast(),
        fallback: ptr::null(),
    },
    CharEntry {
        character: (&raw mut fcs_chars).cast::<u32>().wrapping_add(1),
        name: OptionString {
            data: c"stlnc".as_ptr().cast_mut().cast(),
            size: 5,
        },
        default: c" ".as_ptr().cast(),
        fallback: ptr::null(),
    },
    CharEntry {
        character: (&raw mut fcs_chars).cast::<u32>().wrapping_add(2),
        name: OptionString {
            data: c"wbr".as_ptr().cast_mut().cast(),
            size: 3,
        },
        default: c" ".as_ptr().cast(),
        fallback: ptr::null(),
    },
    CharEntry {
        character: (&raw mut fcs_chars).cast::<u32>().wrapping_add(3),
        name: OptionString {
            data: c"horiz".as_ptr().cast_mut().cast(),
            size: 5,
        },
        default: c"\xe2\x94\x80".as_ptr().cast(),
        fallback: c"-".as_ptr().cast(),
    },
    CharEntry {
        character: (&raw mut fcs_chars).cast::<u32>().wrapping_add(4),
        name: OptionString {
            data: c"horizup".as_ptr().cast_mut().cast(),
            size: 7,
        },
        default: c"\xe2\x94\xb4".as_ptr().cast(),
        fallback: c"-".as_ptr().cast(),
    },
    CharEntry {
        character: (&raw mut fcs_chars).cast::<u32>().wrapping_add(5),
        name: OptionString {
            data: c"horizdown".as_ptr().cast_mut().cast(),
            size: 9,
        },
        default: c"\xe2\x94\xac".as_ptr().cast(),
        fallback: c"-".as_ptr().cast(),
    },
    CharEntry {
        character: (&raw mut fcs_chars).cast::<u32>().wrapping_add(6),
        name: OptionString {
            data: c"vert".as_ptr().cast_mut().cast(),
            size: 4,
        },
        default: c"\xe2\x94\x82".as_ptr().cast(),
        fallback: c"|".as_ptr().cast(),
    },
    CharEntry {
        character: (&raw mut fcs_chars).cast::<u32>().wrapping_add(7),
        name: OptionString {
            data: c"vertleft".as_ptr().cast_mut().cast(),
            size: 8,
        },
        default: c"\xe2\x94\xa4".as_ptr().cast(),
        fallback: c"|".as_ptr().cast(),
    },
    CharEntry {
        character: (&raw mut fcs_chars).cast::<u32>().wrapping_add(8),
        name: OptionString {
            data: c"vertright".as_ptr().cast_mut().cast(),
            size: 9,
        },
        default: c"\xe2\x94\x9c".as_ptr().cast(),
        fallback: c"|".as_ptr().cast(),
    },
    CharEntry {
        character: (&raw mut fcs_chars).cast::<u32>().wrapping_add(9),
        name: OptionString {
            data: c"verthoriz".as_ptr().cast_mut().cast(),
            size: 9,
        },
        default: c"\xe2\x94\xbc".as_ptr().cast(),
        fallback: c"+".as_ptr().cast(),
    },
    CharEntry {
        character: (&raw mut fcs_chars).cast::<u32>().wrapping_add(10),
        name: OptionString {
            data: c"fold".as_ptr().cast_mut().cast(),
            size: 4,
        },
        default: c"\xc2\xb7".as_ptr().cast(),
        fallback: c"-".as_ptr().cast(),
    },
    CharEntry {
        character: (&raw mut fcs_chars).cast::<u32>().wrapping_add(11),
        name: OptionString {
            data: c"foldopen".as_ptr().cast_mut().cast(),
            size: 8,
        },
        default: c"-".as_ptr().cast(),
        fallback: ptr::null(),
    },
    CharEntry {
        character: (&raw mut fcs_chars).cast::<u32>().wrapping_add(12),
        name: OptionString {
            data: c"foldclose".as_ptr().cast_mut().cast(),
            size: 9,
        },
        default: c"+".as_ptr().cast(),
        fallback: ptr::null(),
    },
    CharEntry {
        character: (&raw mut fcs_chars).cast::<u32>().wrapping_add(13),
        name: OptionString {
            data: c"foldsep".as_ptr().cast_mut().cast(),
            size: 7,
        },
        default: c"\xe2\x94\x82".as_ptr().cast(),
        fallback: c"|".as_ptr().cast(),
    },
    CharEntry {
        character: (&raw mut fcs_chars).cast::<u32>().wrapping_add(14),
        name: OptionString {
            data: c"foldinner".as_ptr().cast_mut().cast(),
            size: 9,
        },
        default: ptr::null(),
        fallback: ptr::null(),
    },
    CharEntry {
        character: (&raw mut fcs_chars).cast::<u32>().wrapping_add(15),
        name: OptionString {
            data: c"diff".as_ptr().cast_mut().cast(),
            size: 4,
        },
        default: c"-".as_ptr().cast(),
        fallback: ptr::null(),
    },
    CharEntry {
        character: (&raw mut fcs_chars).cast::<u32>().wrapping_add(16),
        name: OptionString {
            data: c"msgsep".as_ptr().cast_mut().cast(),
            size: 6,
        },
        default: c" ".as_ptr().cast(),
        fallback: ptr::null(),
    },
    CharEntry {
        character: (&raw mut fcs_chars).cast::<u32>().wrapping_add(17),
        name: OptionString {
            data: c"eob".as_ptr().cast_mut().cast(),
            size: 3,
        },
        default: c"~".as_ptr().cast(),
        fallback: ptr::null(),
    },
    CharEntry {
        character: (&raw mut fcs_chars).cast::<u32>().wrapping_add(18),
        name: OptionString {
            data: c"lastline".as_ptr().cast_mut().cast(),
            size: 8,
        },
        default: c"@".as_ptr().cast(),
        fallback: ptr::null(),
    },
    CharEntry {
        character: (&raw mut fcs_chars).cast::<u32>().wrapping_add(19),
        name: OptionString {
            data: c"trunc".as_ptr().cast_mut().cast(),
            size: 5,
        },
        default: c">".as_ptr().cast(),
        fallback: ptr::null(),
    },
    CharEntry {
        character: (&raw mut fcs_chars).cast::<u32>().wrapping_add(20),
        name: OptionString {
            data: c"truncrl".as_ptr().cast_mut().cast(),
            size: 7,
        },
        default: c"<".as_ptr().cast(),
        fallback: ptr::null(),
    },
]);
/// `static fcs_chars_T fcs_chars;`
static mut fcs_chars: [u32; 21] = [0; 21];

/// `static int *const reovim_paste_globals[]`: &p_sm, &p_sta, &p_ru, &p_ri, &p_paste.
static PASTE_GLOBALS: SyncWrap<[*mut i32; 5]> = SyncWrap([
    (&raw mut p_sm).cast(),
    &raw mut p_sta,
    &raw mut p_ru,
    (&raw mut p_ri).cast(),
    (&raw mut p_paste).cast(),
]);
/// `static const void *const reovim_option_completion_variables[]`: &p_syn, &p_ft, &p_keymap,
/// &p_bdir, &p_dir, &p_path, &p_pp, &p_rtp, &p_cdpath, &p_vdir, &p_tags, &p_sps.
static COMPLETION_VARIABLES: SyncWrap<[*const c_void; 12]> = SyncWrap([
    (&raw mut p_syn).cast_const().cast(),
    (&raw mut p_ft).cast_const().cast(),
    (&raw mut p_keymap).cast_const().cast(),
    (&raw mut p_bdir).cast_const().cast(),
    (&raw mut p_dir).cast_const().cast(),
    (&raw const p_path).cast(),
    (&raw const p_pp).cast(),
    (&raw const p_rtp).cast(),
    (&raw const p_cdpath).cast(),
    (&raw const p_vdir).cast(),
    (&raw const p_tags).cast(),
    (&raw const p_sps).cast(),
]);

// Immutable tables (values of the C initializers; `kOptCount` = 374,
// `CMD_SIZE` = 557).
const OPTION_COUNT: usize = 374;
const COMMAND_COUNT: usize = 557;
const NO_LOCAL_OPTION_FIELD: LocalOptionField = local(0, 0, 0);
const NO_NUMBER_RULE: NumberRule = number(0, 0, 0);
const NO_COMMAND_CONTEXT_RULE: CommandContextRule = context(0, 0);
const fn local(owner: u8, condition: u8, offset: usize) -> LocalOptionField {
    LocalOptionField {
        owner,
        condition,
        offset,
    }
}
const fn number(kind: u8, minimum: i64, maximum: i64) -> NumberRule {
    NumberRule {
        kind,
        minimum,
        maximum,
    }
}
const fn context(action: i32, context: i32) -> CommandContextRule {
    CommandContextRule { action, context }
}
const fn copy(offset: usize, size: usize, kind: u8) -> OptionCopyField {
    OptionCopyField { offset, size, kind }
}
const fn fold(index: i32, offset: usize) -> OptionFoldField {
    OptionFoldField { index, offset }
}
const fn key(key: i32, action: i32) -> CommandKeyRule {
    CommandKeyRule { key, action }
}
/// `reovim_string_option_indices`: kOptCasemap, kOptBackupcopy, kOptBelloff, kOptCompleteopt,
/// kOptSessionoptions, kOptViewoptions, kOptFoldopen, kOptDisplay, kOptJumpoptions,
/// kOptRedrawdebug, kOptTagcase, kOptTermpastefilter, kOptVirtualedit, kOptSwitchbuf,
/// kOptTabclose, kOptWildoptions, kOptClipboard
static STRING_OPTION_INDICES: [i32; 17] = [
    31, 16, 20, 54, 253, 342, 112, 76, 157, 231, 306, 315, 343, 298, 301, 353, 43,
];
/// `reovim_buffer_strings_before_cino`: offsetof(buf_T,b_p_bh), offsetof(buf_T,b_p_bt),
/// offsetof(buf_T,b_p_fenc), offsetof(buf_T,b_p_ff), offsetof(buf_T,b_p_def),
/// offsetof(buf_T,b_p_inc), offsetof(buf_T,b_p_inex), offsetof(buf_T,b_p_inde),
/// offsetof(buf_T,b_p_indk), offsetof(buf_T,b_p_fp), offsetof(buf_T,b_p_fex),
/// offsetof(buf_T,b_p_kp), offsetof(buf_T,b_p_mps), offsetof(buf_T,b_p_fo),
/// offsetof(buf_T,b_p_flp), offsetof(buf_T,b_p_isk), offsetof(buf_T,b_p_com),
/// offsetof(buf_T,b_p_cms), offsetof(buf_T,b_p_nf), offsetof(buf_T,b_p_qe),
/// offsetof(buf_T,b_p_syn), offsetof(buf_T,b_s.b_syn_isk), offsetof(buf_T,b_s.b_p_spc),
/// offsetof(buf_T,b_s.b_p_spf), offsetof(buf_T,b_s.b_p_spl), offsetof(buf_T,b_s.b_p_spo),
/// offsetof(buf_T,b_p_sua), offsetof(buf_T,b_p_cink), offsetof(buf_T,b_p_cino)
static BUFFER_STRINGS_BEFORE_CINO: [usize; 29] = [
    10144, 10152, 10400, 10408, 10456, 10464, 10472, 10488, 10504, 10512, 10520, 10536, 10568,
    10424, 10432, 10448, 10224, 10232, 10592, 10608, 10688, 12424, 12344, 12360, 12368, 12376,
    10664, 10200, 10192,
];
/// `reovim_buffer_strings_after_cino`: offsetof(buf_T,b_p_lop), offsetof(buf_T,b_p_ft),
/// offsetof(buf_T,b_p_cinw), offsetof(buf_T,b_p_cinsd), offsetof(buf_T,b_p_cot),
/// offsetof(buf_T,b_p_cpt), offsetof(buf_T,b_p_cfu), offsetof(buf_T,b_p_ofu),
/// offsetof(buf_T,b_p_keymap), offsetof(buf_T,b_p_gefm), offsetof(buf_T,b_p_gp),
/// offsetof(buf_T,b_p_mp), offsetof(buf_T,b_p_efm), offsetof(buf_T,b_p_ep),
/// offsetof(buf_T,b_p_path), offsetof(buf_T,b_p_tags), offsetof(buf_T,b_p_ffu),
/// offsetof(buf_T,b_p_tfu), offsetof(buf_T,b_p_tc), offsetof(buf_T,b_p_dict),
/// offsetof(buf_T,b_p_dia), offsetof(buf_T,b_p_tsr), offsetof(buf_T,b_p_tsrfu),
/// offsetof(buf_T,b_p_lw), offsetof(buf_T,b_p_bkc), offsetof(buf_T,b_p_menc),
/// offsetof(buf_T,b_p_vsts), offsetof(buf_T,b_p_vts)
static BUFFER_STRINGS_AFTER_CINO: [usize; 28] = [
    10552, 10416, 10208, 10216, 10240, 10256, 10280, 10304, 10792, 10800, 10808, 10816, 10824,
    10832, 10840, 10856, 10352, 10328, 10864, 10880, 10888, 10896, 10904, 10944, 10120, 10560,
    10752, 10776,
];
/// `reovim_window_option_string_fields`: offsetof(winopt_T,wo_fdc),
/// offsetof(winopt_T,wo_fdc_save), offsetof(winopt_T,wo_fdi), offsetof(winopt_T,wo_fdm),
/// offsetof(winopt_T,wo_fdm_save), offsetof(winopt_T,wo_fde), offsetof(winopt_T,wo_fdt),
/// offsetof(winopt_T,wo_fmr), offsetof(winopt_T,wo_eiw), offsetof(winopt_T,wo_scl),
/// offsetof(winopt_T,wo_rlc), offsetof(winopt_T,wo_sbr), offsetof(winopt_T,wo_stl),
/// offsetof(winopt_T,wo_culopt), offsetof(winopt_T,wo_cc), offsetof(winopt_T,wo_cocu),
/// offsetof(winopt_T,wo_briopt), offsetof(winopt_T,wo_winhl), offsetof(winopt_T,wo_lcs),
/// offsetof(winopt_T,wo_fcs), offsetof(winopt_T,wo_ve), offsetof(winopt_T,wo_wbr),
/// offsetof(winopt_T,wo_stc)
static WINDOW_OPTION_STRING_FIELDS: [usize; 23] = [
    24, 40, 56, 80, 88, 112, 120, 128, 32, 336, 208, 256, 272, 240, 248, 312, 8, 360, 368, 376,
    152, 280, 264,
];
/// `reovim_fuzzy_blocked_contexts`: EXPAND_BOOL_SETTINGS, EXPAND_COLORS, EXPAND_COMPILER,
/// EXPAND_DIRECTORIES, EXPAND_DIRS_IN_CDPATH, EXPAND_FILES, EXPAND_FILES_IN_PATH,
/// EXPAND_FILETYPE, EXPAND_FILETYPECMD, EXPAND_FINDFUNC, EXPAND_HELP, EXPAND_KEYMAP,
/// EXPAND_LUA, EXPAND_OLD_SETTING, EXPAND_STRING_SETTING, EXPAND_SETTING_SUBTRACT,
/// EXPAND_OWNSYNTAX, EXPAND_PACKADD, EXPAND_RUNTIME, EXPAND_SHELLCMD, EXPAND_SHELLCMDLINE,
/// EXPAND_TAGS, EXPAND_TAGS_LISTFILES, EXPAND_USER_LIST, EXPAND_USER_LUA
static FUZZY_BLOCKED_CONTEXTS: [i32; 25] = [
    5, 28, 29, 3, 56, 2, 37, 36, 59, 58, 8, 55, 63, 7, 52, 53, 38, 44, 51, 33, 57, 6, 17, 31, 32,
];
/// `reovim_completion_contexts`: EXPAND_HELP, EXPAND_PATTERN_IN_BUF, EXPAND_MENUS,
/// EXPAND_MENUNAMES, EXPAND_FILES, EXPAND_SHELLCMD, EXPAND_DIRECTORIES, EXPAND_FILETYPECMD,
/// EXPAND_BREAKPOINT, EXPAND_NOTHING, EXPAND_USER_FUNC, EXPAND_EXPRESSION, EXPAND_LANGUAGE,
/// EXPAND_LOCALES, EXPAND_ARGOPT, EXPAND_USER_VARS, EXPAND_ENV_VARS, EXPAND_SCRIPTNAMES,
/// EXPAND_BUFFERS, EXPAND_FILES_IN_PATH, EXPAND_DIRS_IN_CDPATH, EXPAND_TAGS, EXPAND_SETTINGS,
/// EXPAND_BOOL_SETTINGS, EXPAND_OWNSYNTAX, EXPAND_FILETYPE, EXPAND_KEYMAP,
/// EXPAND_SETTING_SUBTRACT, EXPAND_STRING_SETTING, EXPAND_OLD_SETTING, EXPAND_FUNCTIONS,
/// EXPAND_SHELLCMDLINE, EXPAND_USER_DEFINED, EXPAND_USER_LIST, EXPAND_USER,
/// EXPAND_TAGS_LISTFILES
static COMPLETION_CONTEXTS: [i32; 36] = [
    8, 60, 11, 21, 2, 33, 3, 59, 49, 0, 19, 20, 27, 39, 54, 15, 26, 50, 9, 37, 56, 6, 4, 5, 38, 36,
    55, 53, 52, 7, 18, 57, 30, 31, 41, 17,
];
/// `reovim_completion_commands`: CMD_breakadd, CMD_breakdel
static COMPLETION_COMMANDS: [i32; 2] = [35, 36];
/// `reovim_cmdline_offsets`: offsetof(CmdlineInfo,cmdbuff), offsetof(CmdlineInfo,cmdbufflen),
/// offsetof(CmdlineInfo,cmdlen), offsetof(CmdlineInfo,cmdpos), offsetof(CmdlineInfo,cmdspos),
/// offsetof(CmdlineInfo,cmdfirstc), offsetof(CmdlineInfo,cmdindent),
/// offsetof(CmdlineInfo,cmdprompt), offsetof(CmdlineInfo,hl_id),
/// offsetof(CmdlineInfo,overstrike), offsetof(CmdlineInfo,xpc),
/// offsetof(CmdlineInfo,xp_context), offsetof(CmdlineInfo,xp_arg),
/// offsetof(CmdlineInfo,input_fn), offsetof(CmdlineInfo,cmdbuff_replaced),
/// offsetof(CmdlineInfo,prompt_id), offsetof(CmdlineInfo,highlight_callback),
/// offsetof(CmdlineInfo,last_colors), offsetof(CmdlineInfo,level),
/// offsetof(CmdlineInfo,prev_ccline), offsetof(CmdlineInfo,special_char),
/// offsetof(CmdlineInfo,special_shift), offsetof(CmdlineInfo,redraw_state),
/// offsetof(CmdlineInfo,one_key), offsetof(CmdlineInfo,mouse_used)
static CMDLINE_OFFSETS: [usize; 25] = [
    0, 8, 12, 16, 20, 24, 28, 32, 40, 44, 48, 56, 64, 72, 76, 80, 88, 104, 144, 152, 160, 161, 164,
    168, 176,
];
/// `reovim_star_literal_contexts`: EXPAND_FINDFUNC, EXPAND_HELP, EXPAND_COLORS,
/// EXPAND_COMPILER, EXPAND_OWNSYNTAX, EXPAND_FILETYPE, EXPAND_KEYMAP, EXPAND_PACKADD,
/// EXPAND_RUNTIME, EXPAND_CHECKHEALTH, EXPAND_LSP, EXPAND_LUA
static STAR_LITERAL_CONTEXTS: [i32; 12] = [58, 8, 28, 29, 38, 36, 55, 44, 51, 62, 64, 63];
/// `reovim_completion_special_contexts`: EXPAND_DIFF_BUFFERS, EXPAND_COLORS, EXPAND_COMPILER,
/// EXPAND_USER_LUA, EXPAND_PACKADD, EXPAND_RUNTIME, EXPAND_LUA, EXPAND_MAPPINGS
static COMPLETION_SPECIAL_CONTEXTS: [i32; 8] = [48, 28, 29, 32, 44, 51, 63, 16];
/// `reovim_cmdline_wildmode_values`: kOptWimFlagLongest, kOptWimFlagFull, kOptWimFlagList,
/// kOptWimFlagLastused, kOptWimFlagNoselect
static CMDLINE_WILDMODE_VALUES: [u8; 5] = [2, 1, 4, 8, 16];
/// `reovim_completion_command_ids`: CMD_k, CMD_SIZE, CMD_substitute
static COMPLETION_COMMAND_IDS: [i32; 3] = [205, 557, 382];
/// `reovim_search_address_offsets`: offsetof(exarg_T,line1), offsetof(exarg_T,line2),
/// offsetof(exarg_T,addr_count)
static SEARCH_ADDRESS_OFFSETS: [usize; 3] = [84, 88, 80];
/// `reovim_cmdline_trigger_key`: K_SPECIAL, KS_EXTRA, KE_WILD, 0
static CMDLINE_TRIGGER_KEY: [u8; 4] = [128, 253, 108, 0];
/// `reovim_option_guard_indices`: kOptSyntax, kOptFiletype
static OPTION_GUARD_INDICES: [i32; 2] = [300, 97];
/// `reovim_buffer_help_contexts`: offsetof(buf_T,b_p_script_ctx[kBufOptIskeyword]),
/// offsetof(buf_T,b_p_script_ctx[kBufOptTabstop]),
/// offsetof(buf_T,b_p_script_ctx[kBufOptVartabstop]),
/// offsetof(buf_T,b_p_script_ctx[kBufOptModifiable])
static BUFFER_HELP_CONTEXTS: [usize; 4] = [9096, 9816, 10056, 9336];
/// `reovim_buffer_help_indices`: kOptIskeyword, kOptTabstop, kOptVartabstop, kOptModifiable
static BUFFER_HELP_INDICES: [i32; 4] = [154, 304, 338, 194];
/// `reovim_command_mouse_release_keys`: K_LEFTRELEASE, K_RIGHTRELEASE
static COMMAND_MOUSE_RELEASE_KEYS: [i32; 2] = [-12029, -13565];
/// `reovim_cmdline_history_layout`: sizeof(histentry_T), offsetof(histentry_T,hisstr),
/// offsetof(histentry_T,hisstrlen)
static CMDLINE_HISTORY_LAYOUT: [usize; 3] = [40, 8, 16];
/// `reovim_cmdline_history_keys`: K_UP, K_DOWN, K_S_DOWN, K_PAGEDOWN, K_KPAGEDOWN
static CMDLINE_HISTORY_KEYS: [i32; 5] = [-30059, -25707, -1533, -20075, -13643];
/// `reovim_cmdline_delete_keys`: K_DEL, K_KDEL, K_BS
static CMDLINE_DELETE_KEYS: [i32; 3] = [-17515, -20733, -25195];
/// `reovim_completion_argument_flags`: EX_ARGOPT, EX_CMDARG, EX_TRLBAR, EX_NOTRLCOM, EX_EXTRA,
/// EX_XFILE
static COMPLETION_ARGUMENT_FLAGS: [u32; 6] = [131072, 16384, 256, 2048, 4, 8];
/// `reovim_completion_argument_commands`: CMD_write, CMD_update, CMD_read, CMD_lshift,
/// CMD_rshift, CMD_redir
static COMPLETION_ARGUMENT_COMMANDS: [i32; 6] = [522, 503, 360, 551, 553, 363];
/// `reovim_completion_context_user_commands`: CMD_USER, CMD_USER_BUF
static COMPLETION_CONTEXT_USER_COMMANDS: [i32; 2] = [-1, -2];
/// `reovim_cmdline_execute_keys`: K_IGNORE, K_NOP, K_EVENT, K_COMMAND, K_LUA, K_RIGHT, K_LEFT,
/// K_S_RIGHT, K_S_LEFT, K_C_RIGHT, K_C_LEFT, K_S_DOWN, K_S_UP, K_DOWN, K_UP, K_PAGEDOWN,
/// K_PAGEUP, K_KPAGEDOWN, K_KPAGEUP, K_S_TAB, K_CMDWIN, K_KENTER, K_ZERO
static CMDLINE_EXECUTE_KEYS: [i32; 23] = [
    -13821, -25085, -26365, -26877, -26621, -29291, -27755, -26917, -13347, -22269, -22013, -1533,
    -1277, -25707, -30059, -20075, -20587, -13643, -13131, -17003, -21757, -16715, -22783,
];
/// `reovim_cmdline_enter_constants`: HIST_INVALID, HIST_SEARCH, B_IMODE_USE_INSERT,
/// B_IMODE_LMAP
static CMDLINE_ENTER_CONSTANTS: [i32; 4] = [-1, 1, -1, 1];
/// `reovim_cmdwin_constants`: kOptBufhidden, kOptFiletype, HIST_CMD, HIST_DEBUG, K_XF1, K_XF2,
/// MODE_INSERT, MODE_NORMAL
static CMDWIN_CONSTANTS: [i32; 8] = [27, 97, 0, 4, -14845, -15101, 16, 1];
static LOCAL_OPTION_FIELDS: [LocalOptionField; OPTION_COUNT] = {
    let mut t = [NO_LOCAL_OPTION_FIELD; OPTION_COUNT];
    t[3] = local(2, 0, 808); // kOptArabic
    t[6] = local(1, 2, 10104); // kOptAutocomplete
    t[9] = local(1, 0, 10108); // kOptAutoindent
    t[10] = local(1, 2, 10848); // kOptAutoread
    t[16] = local(1, 1, 10120); // kOptBackupcopy
    t[21] = local(1, 0, 10136); // kOptBinary
    t[22] = local(1, 0, 10140); // kOptBomb
    t[24] = local(2, 0, 812); // kOptBreakindent
    t[25] = local(2, 0, 816); // kOptBreakindentopt
    t[27] = local(1, 0, 10144); // kOptBufhidden
    t[28] = local(1, 0, 10172); // kOptBuflisted
    t[29] = local(1, 0, 10152); // kOptBuftype
    t[30] = local(1, 0, 10160); // kOptBusy
    t[35] = local(1, 0, 10176); // kOptChannel
    t[38] = local(1, 0, 10184); // kOptCindent
    t[39] = local(1, 0, 10200); // kOptCinkeys
    t[40] = local(1, 0, 10192); // kOptCinoptions
    t[41] = local(1, 0, 10216); // kOptCinscopedecls
    t[42] = local(1, 0, 10208); // kOptCinwords
    t[46] = local(2, 0, 1056); // kOptColorcolumn
    t[48] = local(1, 0, 10224); // kOptComments
    t[49] = local(1, 0, 10232); // kOptCommentstring
    t[51] = local(1, 0, 10256); // kOptComplete
    t[52] = local(1, 0, 10280); // kOptCompletefunc
    t[54] = local(1, 1, 10240); // kOptCompleteopt
    t[57] = local(2, 0, 1120); // kOptConcealcursor
    t[58] = local(2, 0, 1128); // kOptConceallevel
    t[60] = local(1, 0, 10132); // kOptCopyindent
    t[62] = local(2, 0, 1136); // kOptCursorbind
    t[63] = local(2, 0, 1040); // kOptCursorcolumn
    t[64] = local(2, 0, 1044); // kOptCursorline
    t[65] = local(2, 0, 1048); // kOptCursorlineopt
    t[67] = local(1, 1, 10456); // kOptDefine
    t[69] = local(1, 1, 10880); // kOptDictionary
    t[70] = local(2, 0, 824); // kOptDiff
    t[71] = local(1, 1, 10888); // kOptDiffanchors
    t[81] = local(1, 0, 10376); // kOptEndoffile
    t[82] = local(1, 0, 10380); // kOptEndofline
    t[84] = local(1, 1, 10832); // kOptEqualprg
    t[87] = local(1, 1, 10824); // kOptErrorformat
    t[89] = local(2, 0, 840); // kOptEventignorewin
    t[90] = local(1, 0, 10388); // kOptExpandtab
    t[92] = local(1, 0, 10400); // kOptFileencoding
    t[94] = local(1, 0, 10408); // kOptFileformat
    t[97] = local(1, 0, 10416); // kOptFiletype
    t[98] = local(2, 1, 1184); // kOptFillchars
    t[99] = local(1, 1, 10352); // kOptFindfunc
    t[100] = local(1, 0, 10384); // kOptFixendofline
    t[102] = local(2, 0, 832); // kOptFoldcolumn
    t[103] = local(2, 0, 856); // kOptFoldenable
    t[104] = local(2, 0, 920); // kOptFoldexpr
    t[105] = local(2, 0, 864); // kOptFoldignore
    t[106] = local(2, 0, 872); // kOptFoldlevel
    t[108] = local(2, 0, 936); // kOptFoldmarker
    t[109] = local(2, 0, 888); // kOptFoldmethod
    t[110] = local(2, 0, 904); // kOptFoldminlines
    t[111] = local(2, 0, 912); // kOptFoldnestmax
    t[113] = local(2, 0, 928); // kOptFoldtext
    t[114] = local(1, 0, 10520); // kOptFormatexpr
    t[115] = local(1, 0, 10432); // kOptFormatlistpat
    t[116] = local(1, 0, 10424); // kOptFormatoptions
    t[117] = local(1, 1, 10512); // kOptFormatprg
    t[118] = local(1, 2, 10532); // kOptFsync
    t[120] = local(1, 1, 10800); // kOptGrepformat
    t[121] = local(1, 1, 10808); // kOptGrepprg
    t[142] = local(1, 0, 7840); // kOptIminsert
    t[143] = local(1, 0, 7848); // kOptImsearch
    t[145] = local(1, 1, 10464); // kOptInclude
    t[146] = local(1, 0, 10472); // kOptIncludeexpr
    t[148] = local(1, 0, 10488); // kOptIndentexpr
    t[149] = local(1, 0, 10504); // kOptIndentkeys
    t[150] = local(1, 0, 10440); // kOptInfercase
    t[154] = local(1, 0, 10448); // kOptIskeyword
    t[158] = local(1, 0, 10792); // kOptKeymap
    t[160] = local(1, 1, 10536); // kOptKeywordprg
    t[167] = local(2, 0, 1000); // kOptLhistory
    t[168] = local(2, 0, 944); // kOptLinebreak
    t[171] = local(1, 0, 10544); // kOptLisp
    t[172] = local(1, 0, 10552); // kOptLispoptions
    t[173] = local(1, 1, 10944); // kOptLispwords
    t[174] = local(2, 0, 948); // kOptList
    t[175] = local(2, 1, 1176); // kOptListchars
    t[179] = local(1, 1, 10560); // kOptMakeencoding
    t[180] = local(1, 1, 10816); // kOptMakeprg
    t[181] = local(1, 0, 10568); // kOptMatchpairs
    t[191] = local(1, 0, 10576); // kOptModeline
    t[194] = local(1, 0, 10584); // kOptModifiable
    t[195] = local(1, 0, 208); // kOptModified
    t[205] = local(1, 0, 10592); // kOptNrformats
    t[206] = local(2, 0, 952); // kOptNumber
    t[207] = local(2, 0, 976); // kOptNumberwidth
    t[208] = local(1, 0, 10304); // kOptOmnifunc
    t[217] = local(1, 1, 10840); // kOptPath
    t[218] = local(1, 0, 10600); // kOptPreserveindent
    t[220] = local(2, 0, 996); // kOptPreviewwindow
    t[229] = local(1, 0, 10608); // kOptQuoteescape
    t[230] = local(1, 0, 10616); // kOptReadonly
    t[234] = local(2, 0, 956); // kOptRelativenumber
    t[238] = local(2, 0, 1008); // kOptRightleft
    t[239] = local(2, 0, 1016); // kOptRightleftcmd
    t[243] = local(2, 0, 1024); // kOptScroll
    t[244] = local(1, 0, 10632); // kOptScrollback
    t[245] = local(2, 0, 1096); // kOptScrollbind
    t[247] = local(2, 3, 1160); // kOptScrolloff
    t[266] = local(1, 0, 10624); // kOptShiftwidth
    t[268] = local(2, 1, 1064); // kOptShowbreak
    t[276] = local(2, 3, 1152); // kOptSidescrolloff
    t[277] = local(2, 0, 1144); // kOptSigncolumn
    t[279] = local(1, 0, 10640); // kOptSmartindent
    t[281] = local(2, 0, 1032); // kOptSmoothscroll
    t[282] = local(1, 0, 10648); // kOptSofttabstop
    t[283] = local(2, 0, 1036); // kOptSpell
    t[284] = local(3, 0, 1080); // kOptSpellcapcheck
    t[285] = local(3, 0, 1096); // kOptSpellfile
    t[286] = local(3, 0, 1104); // kOptSpelllang
    t[287] = local(3, 0, 1112); // kOptSpelloptions
    t[293] = local(2, 0, 1072); // kOptStatuscolumn
    t[294] = local(2, 1, 1080); // kOptStatusline
    t[296] = local(1, 0, 10664); // kOptSuffixesadd
    t[297] = local(1, 0, 10672); // kOptSwapfile
    t[299] = local(1, 0, 10680); // kOptSynmaxcol
    t[300] = local(1, 0, 10688); // kOptSyntax
    t[304] = local(1, 0, 10696); // kOptTabstop
    t[306] = local(1, 1, 10864); // kOptTagcase
    t[307] = local(1, 0, 10328); // kOptTagfunc
    t[310] = local(1, 1, 10856); // kOptTags
    t[318] = local(1, 0, 10704); // kOptTextwidth
    t[319] = local(1, 1, 10896); // kOptThesaurus
    t[320] = local(1, 1, 10904); // kOptThesaurusfunc
    t[332] = local(1, 0, 10936); // kOptUndofile
    t[333] = local(1, 4, 10928); // kOptUndolevels
    t[337] = local(1, 0, 10752); // kOptVarsofttabstop
    t[338] = local(1, 0, 10776); // kOptVartabstop
    t[343] = local(2, 1, 960); // kOptVirtualedit
    t[355] = local(2, 1, 1088); // kOptWinbar
    t[356] = local(2, 0, 1192); // kOptWinblend
    t[359] = local(2, 0, 984); // kOptWinfixbuf
    t[360] = local(2, 0, 988); // kOptWinfixheight
    t[361] = local(2, 0, 992); // kOptWinfixwidth
    t[363] = local(2, 0, 1168); // kOptWinhighlight
    t[367] = local(2, 0, 1108); // kOptWrap
    t[368] = local(1, 0, 10728); // kOptWrapmargin
    t
};
static FORCED_LOCAL_OPTION_FIELDS: [LocalOptionField; OPTION_COUNT] = {
    let mut t = [NO_LOCAL_OPTION_FIELD; OPTION_COUNT];
    t[6] = local(1, 0, 10104); // kOptAutocomplete
    t[10] = local(1, 0, 10848); // kOptAutoread
    t[16] = local(1, 0, 10120); // kOptBackupcopy
    t[54] = local(1, 0, 10240); // kOptCompleteopt
    t[67] = local(1, 0, 10456); // kOptDefine
    t[69] = local(1, 0, 10880); // kOptDictionary
    t[71] = local(1, 0, 10888); // kOptDiffanchors
    t[84] = local(1, 0, 10832); // kOptEqualprg
    t[87] = local(1, 0, 10824); // kOptErrorformat
    t[98] = local(2, 0, 1184); // kOptFillchars
    t[99] = local(1, 0, 10352); // kOptFindfunc
    t[117] = local(1, 0, 10512); // kOptFormatprg
    t[118] = local(1, 0, 10532); // kOptFsync
    t[120] = local(1, 0, 10800); // kOptGrepformat
    t[121] = local(1, 0, 10808); // kOptGrepprg
    t[145] = local(1, 0, 10464); // kOptInclude
    t[160] = local(1, 0, 10536); // kOptKeywordprg
    t[173] = local(1, 0, 10944); // kOptLispwords
    t[175] = local(2, 0, 1176); // kOptListchars
    t[179] = local(1, 0, 10560); // kOptMakeencoding
    t[180] = local(1, 0, 10816); // kOptMakeprg
    t[217] = local(1, 0, 10840); // kOptPath
    t[247] = local(2, 0, 1160); // kOptScrolloff
    t[268] = local(2, 0, 1064); // kOptShowbreak
    t[276] = local(2, 0, 1152); // kOptSidescrolloff
    t[294] = local(2, 0, 1080); // kOptStatusline
    t[306] = local(1, 0, 10864); // kOptTagcase
    t[307] = local(1, 0, 10328); // kOptTagfunc
    t[310] = local(1, 0, 10856); // kOptTags
    t[319] = local(1, 0, 10896); // kOptThesaurus
    t[320] = local(1, 0, 10904); // kOptThesaurusfunc
    t[333] = local(1, 0, 10928); // kOptUndolevels
    t[343] = local(2, 0, 960); // kOptVirtualedit
    t[355] = local(2, 0, 1088); // kOptWinbar
    t
};
static INSECURE_LOCAL_FIELDS: [LocalOptionField; OPTION_COUNT] = {
    let mut t = [NO_LOCAL_OPTION_FIELD; OPTION_COUNT];
    t[104] = local(2, 0, 1212); // kOptFoldexpr
    t[113] = local(2, 0, 1216); // kOptFoldtext
    t[114] = local(1, 0, 10528); // kOptFormatexpr
    t[146] = local(1, 0, 10480); // kOptIncludeexpr
    t[148] = local(1, 0, 10496); // kOptIndentexpr
    t[294] = local(2, 0, 1204); // kOptStatusline
    t[355] = local(2, 0, 1208); // kOptWinbar
    t[367] = local(2, 0, 1200); // kOptWrap
    t
};
static INSECURE_GLOBAL_FIELDS: [LocalOptionField; OPTION_COUNT] = {
    let mut t = [NO_LOCAL_OPTION_FIELD; OPTION_COUNT];
    t[104] = local(2, 0, 2852); // kOptFoldexpr
    t[113] = local(2, 0, 2856); // kOptFoldtext
    t[367] = local(2, 0, 2840); // kOptWrap
    t
};
static OPTION_NUMBER_RULES: [NumberRule; OPTION_COUNT] = {
    let mut t = [NO_NUMBER_RULE; OPTION_COUNT];
    t[35] = number(3, 0, 2147483647); // kOptChannel
    t[37] = number(7, 1, 100); // kOptChistory
    t[44] = number(1, 0, 2147483647); // kOptCmdheight
    t[45] = number(1, 1, 2147483647); // kOptCmdwinheight
    t[58] = number(1, 0, 3); // kOptConceallevel
    t[106] = number(1, 0, 2147483647); // kOptFoldlevel
    t[129] = number(1, 0, 2147483647); // kOptHelpheight
    t[133] = number(1, 0, 10000); // kOptHistory
    t[142] = number(2, 0, 1); // kOptIminsert
    t[143] = number(2, -1, 1); // kOptImsearch
    t[167] = number(7, 1, 100); // kOptLhistory
    t[183] = number(4, 6, 2147483647); // kOptMaxcombine
    t[187] = number(1, 1, 9999); // kOptMaxsearchcount
    t[207] = number(1, 1, 20); // kOptNumberwidth
    t[227] = number(5, 0, 2147483647); // kOptPyxversion
    t[233] = number(2, 0, 2); // kOptRegexpengine
    t[236] = number(1, 0, 2147483647); // kOptReport
    t[244] = number(2, -1, 1000000); // kOptScrollback
    t[247] = number(6, 0, 2147483647); // kOptScrolloff
    t[266] = number(1, 0, 2147483647); // kOptShiftwidth
    t[275] = number(1, 0, 2147483647); // kOptSidescroll
    t[276] = number(6, 0, 2147483647); // kOptSidescrolloff
    t[304] = number(1, 1, 9999); // kOptTabstop
    t[318] = number(1, 0, 2147483647); // kOptTextwidth
    t[323] = number(1, 0, 2147483647); // kOptTimeoutlen
    t[325] = number(1, 0, 2147483647); // kOptTitlelen
    t[335] = number(1, 0, 2147483647); // kOptUpdatecount
    t[336] = number(1, 0, 2147483647); // kOptUpdatetime
    t[362] = number(8, 1, 2147483647); // kOptWinheight
    t[364] = number(9, 0, 2147483647); // kOptWinminheight
    t[365] = number(11, 0, 2147483647); // kOptWinminwidth
    t[366] = number(10, 1, 2147483647); // kOptWinwidth
    t[373] = number(1, 0, 2147483647); // kOptWritedelay
    t
};
static COMPLETION_CONTEXT_RULES: [CommandContextRule; COMMAND_COUNT] = {
    let mut t = [NO_COMMAND_CONTEXT_RULE; COMMAND_COUNT];
    t[1] = context(22, 2); // CMD_abbreviate
    t[3] = context(5, 0); // CMD_aboveleft
    t[5] = context(23, 0); // CMD_amenu
    t[6] = context(23, 0); // CMD_anoremenu
    t[9] = context(21, 47); // CMD_argdelete
    t[10] = context(5, 0); // CMD_argdo
    t[17] = context(12, 0); // CMD_autocmd
    t[18] = context(1, 14); // CMD_augroup
    t[19] = context(23, 0); // CMD_aunmenu
    t[20] = context(1, 9); // CMD_buffer
    t[25] = context(21, 9); // CMD_bdelete
    t[26] = context(5, 0); // CMD_belowright
    t[31] = context(5, 0); // CMD_botright
    t[35] = context(27, 0); // CMD_breakadd
    t[36] = context(27, 0); // CMD_breakdel
    t[38] = context(5, 0); // CMD_browse
    t[40] = context(5, 0); // CMD_bufdo
    t[41] = context(21, 9); // CMD_bunload
    t[42] = context(21, 9); // CMD_bwipeout
    t[46] = context(22, 2); // CMD_cabbrev
    t[50] = context(16, 0); // CMD_caddexpr
    t[53] = context(16, 0); // CMD_call
    t[61] = context(4, 0); // CMD_cd
    t[62] = context(5, 0); // CMD_cdo
    t[64] = context(16, 0); // CMD_cexpr
    t[66] = context(5, 0); // CMD_cfdo
    t[70] = context(16, 0); // CMD_cgetexpr
    t[71] = context(4, 0); // CMD_chdir
    t[73] = context(2, 62); // CMD_checkhealth
    t[75] = context(1, 9); // CMD_checktime
    t[81] = context(22, 0); // CMD_cmap
    t[82] = context(1, 46); // CMD_cmapclear
    t[83] = context(23, 0); // CMD_cmenu
    t[87] = context(22, 0); // CMD_cnoremap
    t[88] = context(22, 2); // CMD_cnoreabbrev
    t[89] = context(23, 0); // CMD_cnoremenu
    t[92] = context(1, 28); // CMD_colorscheme
    t[93] = context(8, 0); // CMD_command
    t[95] = context(1, 29); // CMD_compiler
    t[97] = context(5, 0); // CMD_confirm
    t[99] = context(16, 0); // CMD_const
    t[105] = context(22, 1); // CMD_cunmap
    t[106] = context(22, 3); // CMD_cunabbrev
    t[107] = context(23, 0); // CMD_cunmenu
    t[111] = context(5, 0); // CMD_debug
    t[114] = context(1, 22); // CMD_delcommand
    t[115] = context(1, 19); // CMD_delfunction
    t[119] = context(1, 48); // CMD_diffget
    t[122] = context(1, 48); // CMD_diffput
    t[126] = context(11, 0); // CMD_djump
    t[127] = context(11, 0); // CMD_dlist
    t[128] = context(12, 1); // CMD_doautocmd
    t[129] = context(12, 1); // CMD_doautoall
    t[131] = context(11, 0); // CMD_dsearch
    t[132] = context(11, 0); // CMD_dsplit
    t[135] = context(16, 0); // CMD_echo
    t[136] = context(16, 0); // CMD_echoerr
    t[137] = context(18, 0); // CMD_echohl
    t[138] = context(16, 0); // CMD_echomsg
    t[139] = context(16, 0); // CMD_echon
    t[141] = context(16, 0); // CMD_elseif
    t[142] = context(23, 0); // CMD_emenu
    t[151] = context(16, 0); // CMD_execute
    t[156] = context(29, 0); // CMD_filetype
    t[157] = context(6, 0); // CMD_filter
    t[158] = context(3, 0); // CMD_find
    t[164] = context(5, 0); // CMD_folddoopen
    t[165] = context(5, 0); // CMD_folddoclosed
    t[167] = context(16, 0); // CMD_for
    t[168] = context(1, 19); // CMD_function
    t[170] = context(9, 0); // CMD_global
    t[176] = context(1, 8); // CMD_help
    t[180] = context(19, 0); // CMD_highlight
    t[181] = context(5, 0); // CMD_hide
    t[182] = context(1, 40); // CMD_history
    t[183] = context(5, 0); // CMD_horizontal
    t[185] = context(22, 2); // CMD_iabbrev
    t[187] = context(16, 0); // CMD_if
    t[188] = context(11, 0); // CMD_ijump
    t[189] = context(11, 0); // CMD_ilist
    t[190] = context(22, 0); // CMD_imap
    t[191] = context(1, 46); // CMD_imapclear
    t[192] = context(23, 0); // CMD_imenu
    t[193] = context(22, 0); // CMD_inoremap
    t[194] = context(22, 2); // CMD_inoreabbrev
    t[195] = context(23, 0); // CMD_inoremenu
    t[198] = context(11, 0); // CMD_isearch
    t[199] = context(11, 0); // CMD_isplit
    t[200] = context(22, 1); // CMD_iunmap
    t[201] = context(22, 3); // CMD_iunabbrev
    t[202] = context(23, 0); // CMD_iunmenu
    t[206] = context(5, 0); // CMD_keepmarks
    t[207] = context(5, 0); // CMD_keepjumps
    t[208] = context(5, 0); // CMD_keeppatterns
    t[209] = context(5, 0); // CMD_keepalt
    t[215] = context(25, 0); // CMD_language
    t[216] = context(16, 0); // CMD_laddexpr
    t[225] = context(4, 0); // CMD_lcd
    t[226] = context(4, 0); // CMD_lchdir
    t[228] = context(5, 0); // CMD_ldo
    t[230] = context(5, 0); // CMD_leftabove
    t[231] = context(16, 0); // CMD_let
    t[232] = context(16, 0); // CMD_lexpr
    t[234] = context(5, 0); // CMD_lfdo
    t[238] = context(16, 0); // CMD_lgetexpr
    t[246] = context(22, 0); // CMD_lmap
    t[247] = context(1, 46); // CMD_lmapclear
    t[249] = context(22, 0); // CMD_lnoremap
    t[255] = context(5, 0); // CMD_lockmarks
    t[262] = context(14, 0); // CMD_ltag
    t[263] = context(22, 1); // CMD_lunmap
    t[264] = context(2, 63); // CMD_lua
    t[271] = context(2, 64); // CMD_lsp
    t[275] = context(22, 0); // CMD_map
    t[276] = context(1, 46); // CMD_mapclear
    t[278] = context(7, 0); // CMD_match
    t[279] = context(23, 0); // CMD_menu
    t[281] = context(1, 45); // CMD_messages
    t[292] = context(22, 0); // CMD_nmap
    t[293] = context(1, 46); // CMD_nmapclear
    t[294] = context(23, 0); // CMD_nmenu
    t[295] = context(22, 0); // CMD_nnoremap
    t[296] = context(23, 0); // CMD_nnoremenu
    t[297] = context(22, 0); // CMD_noremap
    t[298] = context(5, 0); // CMD_noautocmd
    t[300] = context(22, 2); // CMD_noreabbrev
    t[301] = context(23, 0); // CMD_noremenu
    t[302] = context(5, 0); // CMD_noswapfile
    t[305] = context(22, 1); // CMD_nunmap
    t[306] = context(23, 0); // CMD_nunmenu
    t[308] = context(22, 0); // CMD_omap
    t[309] = context(1, 46); // CMD_omapclear
    t[310] = context(23, 0); // CMD_omenu
    t[312] = context(22, 0); // CMD_onoremap
    t[313] = context(23, 0); // CMD_onoremenu
    t[315] = context(22, 1); // CMD_ounmap
    t[316] = context(23, 0); // CMD_ounmenu
    t[317] = context(1, 38); // CMD_ownsyntax
    t[319] = context(1, 44); // CMD_packadd
    t[321] = context(1, 9); // CMD_pbuffer
    t[328] = context(23, 0); // CMD_popup
    t[332] = context(26, 0); // CMD_profile
    t[333] = context(27, 0); // CMD_profdel
    t[334] = context(11, 0); // CMD_psearch
    t[335] = context(14, 0); // CMD_ptag
    t[338] = context(14, 0); // CMD_ptjump
    t[343] = context(14, 0); // CMD_ptselect
    t[369] = context(5, 0); // CMD_restart
    t[370] = context(1, 61); // CMD_retab
    t[371] = context(16, 0); // CMD_return
    t[374] = context(5, 0); // CMD_rightbelow
    t[376] = context(24, 0); // CMD_runtime
    t[382] = context(10, 0); // CMD_substitute
    t[386] = context(5, 0); // CMD_sandbox
    t[388] = context(1, 9); // CMD_sbuffer
    t[397] = context(28, 0); // CMD_scriptnames
    t[399] = context(13, 0); // CMD_set
    t[400] = context(1, 36); // CMD_setfiletype
    t[401] = context(13, 1); // CMD_setglobal
    t[402] = context(13, 2); // CMD_setlocal
    t[403] = context(3, 0); // CMD_sfind
    t[406] = context(20, 0); // CMD_sign
    t[407] = context(5, 0); // CMD_silent
    t[411] = context(22, 0); // CMD_smap
    t[412] = context(1, 46); // CMD_smapclear
    t[416] = context(22, 0); // CMD_snoremap
    t[431] = context(14, 0); // CMD_stag
    t[436] = context(14, 0); // CMD_stjump
    t[437] = context(14, 0); // CMD_stselect
    t[439] = context(22, 1); // CMD_sunmap
    t[444] = context(15, 0); // CMD_syntax
    t[445] = context(1, 42); // CMD_syntime
    t[448] = context(4, 0); // CMD_tcd
    t[449] = context(4, 0); // CMD_tchdir
    t[451] = context(14, 0); // CMD_tag
    t[453] = context(5, 0); // CMD_tab
    t[455] = context(5, 0); // CMD_tabdo
    t[457] = context(3, 0); // CMD_tabfind
    t[474] = context(14, 0); // CMD_tjump
    t[476] = context(23, 0); // CMD_tlmenu
    t[477] = context(23, 0); // CMD_tlnoremenu
    t[478] = context(23, 0); // CMD_tlunmenu
    t[479] = context(23, 0); // CMD_tmenu
    t[484] = context(5, 0); // CMD_topleft
    t[489] = context(14, 0); // CMD_tselect
    t[490] = context(23, 0); // CMD_tunmenu
    t[495] = context(22, 3); // CMD_unabbreviate
    t[498] = context(17, 0); // CMD_unlet
    t[500] = context(22, 1); // CMD_unmap
    t[501] = context(23, 0); // CMD_unmenu
    t[502] = context(5, 0); // CMD_unsilent
    t[504] = context(9, 0); // CMD_vglobal
    t[506] = context(5, 0); // CMD_verbose
    t[507] = context(5, 0); // CMD_vertical
    t[513] = context(22, 0); // CMD_vmap
    t[514] = context(1, 46); // CMD_vmapclear
    t[515] = context(23, 0); // CMD_vmenu
    t[516] = context(22, 0); // CMD_vnoremap
    t[518] = context(23, 0); // CMD_vnoremenu
    t[520] = context(22, 1); // CMD_vunmap
    t[521] = context(23, 0); // CMD_vunmenu
    t[525] = context(16, 0); // CMD_while
    t[528] = context(5, 0); // CMD_windo
    t[539] = context(22, 0); // CMD_xmap
    t[540] = context(1, 46); // CMD_xmapclear
    t[542] = context(22, 0); // CMD_xnoremap
    t[544] = context(22, 1); // CMD_xunmap
    t[550] = context(10, 0); // CMD_and
    t[552] = context(2, 63); // CMD_equal
    t
};
static WINDOW_OPTION_COPY_FIELDS: [OptionCopyField; 61] = [
    copy(0, 4, 0),
    copy(140, 4, 0),
    copy(368, 8, 1),
    copy(376, 8, 1),
    copy(144, 4, 0),
    copy(148, 4, 0),
    copy(152, 8, 1),
    copy(160, 4, 0),
    copy(168, 8, 0),
    copy(200, 4, 0),
    copy(208, 8, 1),
    copy(256, 8, 1),
    copy(272, 8, 1),
    copy(280, 8, 1),
    copy(300, 4, 0),
    copy(304, 4, 0),
    copy(136, 4, 0),
    copy(4, 4, 0),
    copy(8, 8, 1),
    copy(288, 4, 0),
    copy(296, 4, 0),
    copy(224, 4, 0),
    copy(328, 4, 0),
    copy(332, 4, 0),
    copy(344, 8, 0),
    copy(352, 8, 0),
    copy(228, 4, 0),
    copy(232, 4, 0),
    copy(236, 4, 0),
    copy(240, 8, 1),
    copy(248, 8, 1),
    copy(16, 4, 0),
    copy(292, 4, 0),
    copy(32, 8, 1),
    copy(312, 8, 1),
    copy(320, 8, 0),
    copy(24, 8, 1),
    copy(40, 8, 2),
    copy(48, 4, 0),
    copy(52, 4, 0),
    copy(56, 8, 1),
    copy(96, 8, 0),
    copy(64, 8, 0),
    copy(72, 8, 0),
    copy(80, 8, 1),
    copy(88, 8, 2),
    copy(104, 8, 0),
    copy(112, 8, 1),
    copy(120, 8, 1),
    copy(128, 8, 1),
    copy(336, 8, 1),
    copy(192, 8, 0),
    copy(360, 8, 1),
    copy(384, 8, 0),
    copy(264, 8, 1),
    copy(392, 4, 0),
    copy(396, 4, 0),
    copy(400, 4, 0),
    copy(404, 4, 0),
    copy(408, 4, 0),
    copy(416, 1224, 0),
];
static OPTION_FOLD_FIELDS: [OptionFoldField; 8] = [
    fold(109, 888),
    fold(104, 920),
    fold(108, 936),
    fold(105, 864),
    fold(106, 872),
    fold(110, 904),
    fold(111, 912),
    fold(103, 856),
];
static CMDLINE_KEY_RULES: [CommandKeyRule; 70] = [
    key(-25195, 1),
    key(8, 1),
    key(-17515, 1),
    key(-20733, 1),
    key(23, 1),
    key(-18795, 2),
    key(-20477, 2),
    key(30, 3),
    key(21, 4),
    key(27, 5),
    key(3, 5),
    key(18, 6),
    key(4, 7),
    key(-29291, 8),
    key(-26917, 8),
    key(-22269, 8),
    key(-27755, 9),
    key(-13347, 9),
    key(-22013, 9),
    key(-13821, 10),
    key(-12541, 10),
    key(-12797, 10),
    key(-19453, 10),
    key(-19709, 10),
    key(-19965, 10),
    key(-20221, 10),
    key(-23037, 10),
    key(-23293, 10),
    key(-23549, 10),
    key(-23805, 10),
    key(-24061, 10),
    key(-24317, 10),
    key(-25853, 10),
    key(-22773, 10),
    key(-12285, 11),
    key(-11773, 12),
    key(-12029, 12),
    key(-13309, 12),
    key(-13565, 12),
    key(-11517, 13),
    key(-13053, 14),
    key(2, 15),
    key(-26731, 15),
    key(-12619, 15),
    key(-12835, 15),
    key(-22525, 15),
    key(5, 16),
    key(-14144, 16),
    key(-13387, 16),
    key(-14122, 16),
    key(-22781, 16),
    key(1, 17),
    key(12, 18),
    key(14, 19),
    key(16, 19),
    key(-30059, 20),
    key(-25707, 20),
    key(-1277, 20),
    key(-1533, 20),
    key(-20587, 20),
    key(-13131, 20),
    key(-20075, 20),
    key(-13643, 20),
    key(7, 21),
    key(20, 21),
    key(22, 22),
    key(17, 22),
    key(11, 23),
    key(31, 24),
    key(113, 25),
];
static E_BACKUPEXT_AND_PATCHMODE_ARE_EQUAL: &CStr = c"E589: 'backupext' and 'patchmode' are equal";
static E_COMMA_REQUIRED: &CStr = c"E536: Comma required";
static E_CONFLICTS_WITH_VALUE_OF_FILLCHARS: &CStr = c"E835: Conflicts with value of 'fillchars'";
static E_CONFLICTS_WITH_VALUE_OF_LISTCHARS: &CStr = c"E834: Conflicts with value of 'listchars'";
static E_SHOWBREAK_CONTAINS_UNPRINTABLE_OR_WIDE_CHARACTER: &CStr =
    c"E595: 'showbreak' contains unprintable or wide character";
static E_UNBALANCED_GROUPS: &CStr = c"E542: Unbalanced groups";
static E_UNCLOSED_EXPRESSION_SEQUENCE: &CStr = c"E540: Unclosed expression sequence";
static E_WRONG_CHARACTER_WIDTH_FOR_FIELD_STR: &CStr =
    c"E1512: Wrong character width for field \"%s\"";
static E_WRONG_NUMBER_OF_CHARACTERS_FOR_FIELD_STR: &CStr =
    c"E1511: Wrong number of characters for field \"%s\"";

// Former `static` helpers the host names.

/// `*(WinConfig *)config = WIN_CONFIG_INIT;`: zero except `bufpos.lnum = -1`, `focusable`,
/// `mouse`, `zindex = kZIndexFloatDefault` and `_cmdline_offset = INT_MAX`.
unsafe extern "C" fn init_window_config(config: *mut c_void) {
    unsafe {
        let base = config.cast::<u8>();
        ptr::write_bytes(base, 0, 480);
        base.add(4).cast::<i32>().write(-1);
        base.add(49).cast::<bool>().write(true);
        base.add(50).cast::<bool>().write(true);
        base.add(56).cast::<i32>().write(50);
        base.add(472).cast::<i32>().write(i32::MAX);
    }
}
/// `expand_env_esc(source, out, (int)capacity, escape, one, (char *)start)`
unsafe extern "C" fn expand_environment(
    source: *const u8,
    out: *mut u8,
    capacity: usize,
    escape: bool,
    one: bool,
    start: *const u8,
) {
    unsafe {
        crate::environment::expand::reovim_expand_env_esc(
            source,
            out,
            capacity as i32,
            escape,
            one,
            start,
        );
    }
}
/// `_(text)`: the build has no libintl, so `_()` is the identity.
unsafe extern "C" fn translate(text: *const u8) -> *const u8 {
    text
}
/// `SOURCING_LNUM`: `es_lnum` (offset 0 of the 32-byte `estack_T`) of the top
/// `exestack` entry.
unsafe extern "C" fn sourcing_line() -> i32 {
    unsafe {
        exestack
            .data
            .add((exestack.len - 1) as usize * 32)
            .cast::<i32>()
            .read()
    }
}
/// `source_runtime_vim_lua(name, DIP_ALL)`
unsafe extern "C" fn source_runtime(name: *mut u8) {
    unsafe {
        source_runtime_vim_lua(name, 1);
    }
}
/// `emsg(_(message))`
unsafe extern "C" fn error_message(message: *const u8) {
    unsafe {
        crate::message::emsg(message);
    }
}
/// `eval_expr(expression, NULL)`
unsafe extern "C" fn eval_expression(expression: *mut u8) -> *mut crate::value::Value {
    unsafe { eval_expr(expression, ptr::null_mut()) }
}
/// `vim_beep(kOptBoFlagWildmode)`
unsafe extern "C" fn completion_beep() {
    unsafe { crate::ui::retired::vim_beep(524288) }
}
/// `vim_beep(kOptBoFlagError)`
unsafe extern "C" fn cmdline_error_beep() {
    unsafe { crate::ui::retired::vim_beep(64) }
}
/// `ui_has(kUICmdline)`
unsafe extern "C" fn cmdline_external_ui() -> bool {
    unsafe { crate::ui::retired::ui_has(0) }
}
/// `ui_has(kUIWildmenu)`
unsafe extern "C" fn completion_external_wildmenu() -> bool {
    unsafe { crate::ui::retired::ui_has(3) }
}
/// `ui_call_cmdline_pos(position, level)`
unsafe extern "C" fn cmdline_ui_position(position: i32, level: i32) {
    unsafe { crate::ui::retired::ui_call_cmdline_pos(i64::from(position), i64::from(level)) }
}
/// `semsg(_(e_nomatch2), pattern)`
unsafe extern "C" fn completion_no_match(pattern: *const u8) {
    unsafe {
        semsg_fmt(c"E480: No match: %s".as_ptr().cast(), &[Str(pattern)]);
    }
}
/// `semsg(_(e_invarg2), type)`
unsafe extern "C" fn completion_type_error(kind: *const u8) {
    unsafe {
        semsg_fmt(c"E475: Invalid argument: %s".as_ptr().cast(), &[Str(kind)]);
    }
}
/// `eval_has_provider("clipboard", false)`
unsafe extern "C" fn cmdline_clipboard_provider() -> bool {
    unsafe { eval_has_provider(c"clipboard".as_ptr().cast(), false) }
}
/// `viml_parser_init(state, parser_simple_get_line, cookie, colors)` (an inline wrapper of
/// `reovim_viml_init`).
unsafe extern "C" fn cmdline_expression_parser_init(
    state: *mut c_void,
    cookie: *mut c_void,
    colors: *mut c_void,
) {
    unsafe {
        crate::viml::reovim_viml_init(
            state.cast(),
            crate::viml::retired::parser_simple_get_line,
            cookie,
            colors.cast(),
        )
    }
}
/// `NLUA_EXEC_STATIC("return vim.health._complete()", ...)` for kind 0, otherwise
/// `require'vim._core.ex_cmd'.lsp_complete(line)`; `kRetObject`, no arena.
unsafe extern "C" fn completion_lua_names(
    kind: i32,
    line: *const u8,
    error: *mut ApiError,
) -> ApiObject {
    let mut argument = ApiObject {
        kind: 4, // kObjectTypeString
        data: ApiData {
            string: ApiString {
                data: line.cast_mut(),
                size: if line.is_null() {
                    0
                } else {
                    unsafe { bytes(line) }.len()
                },
            },
        },
    };
    let (code, arguments): (&CStr, ApiArray) = if kind == 0 {
        (
            c"return vim.health._complete()",
            ApiArray {
                size: 0,
                capacity: 0,
                items: ptr::null_mut(),
            },
        )
    } else {
        (
            c"return require'vim._core.ex_cmd'.lsp_complete(...)",
            ApiArray {
                size: 1,
                capacity: 1,
                items: &raw mut argument,
            },
        )
    };
    let text = ApiString {
        data: code.as_ptr().cast_mut().cast(),
        size: code.to_bytes().len(),
    };
    unsafe { nlua_exec(text, ptr::null(), arguments, 0, ptr::null_mut(), error) }
}
/// The `g:Nvim_color_cmdline` callback errors (`smsg(HLF_E, ...)`).
unsafe extern "C" fn cmdline_color_error(
    kind: i32,
    index: i32,
    start: i64,
    end: i64,
    previous: i64,
    length: i32,
    message: *const u8,
) {
    const HLF_E: i32 = 6;
    let (format, args): (&CStr, &[FormatArg]) = match kind {
        0 => (
            c"%s",
            &[Str(c"E5400: Callback should return list".as_ptr().cast())],
        ),
        1 => (
            c"E5401: List item %i is not a List",
            &[Signed(index.into())],
        ),
        2 => (
            c"E5402: List item %i has incorrect length: %d /= 3",
            &[Signed(index.into()), Signed(length.into())],
        ),
        3 => (
            c"E5403: Chunk %i start %lld not in range [%lld, %i)",
            &[
                Signed(index.into()),
                Signed(start),
                Signed(previous),
                Signed(length.into()),
            ],
        ),
        4 => (
            c"E5404: Chunk %i end %lld not in range (%lld, %i]",
            &[
                Signed(index.into()),
                Signed(end),
                Signed(start),
                Signed(length.into()),
            ],
        ),
        5 => (
            c"E5405: Chunk %i start %lld splits multibyte character",
            &[Signed(index.into()), Signed(start)],
        ),
        6 => (
            c"E5406: Chunk %i end %lld splits multibyte character",
            &[Signed(index.into()), Signed(end)],
        ),
        7 => (
            c"E5407: Callback has thrown an exception: %s",
            &[Str(message)],
        ),
        8 => (
            c"E5408: Unable to get g:Nvim_color_cmdline callback: %s",
            &[Str(message)],
        ),
        _ => (c"E685: Internal error: %s", &[Str(message)]),
    };
    unsafe {
        smsg_fmt(HLF_E, format.as_ptr().cast(), args);
    }
}

// C entry points of the retired file.

/// `void didset_string_options(void)`
#[unsafe(no_mangle)]
unsafe extern "C" fn didset_string_options() {
    unsafe { super::reovim_didset_string_options(option_host()) }
}
/// `char *illegal_char(char *errbuf, size_t errbuflen, int c)`
#[unsafe(no_mangle)]
unsafe extern "C" fn illegal_char(buffer: *mut u8, capacity: usize, character: i32) -> *mut u8 {
    unsafe { super::reovim_illegal_char(buffer, capacity, character, option_host()) }
}
/// `void check_buf_options(buf_T *buf)`
#[unsafe(no_mangle)]
unsafe extern "C" fn check_buf_options(buffer: *mut c_void) {
    unsafe { super::reovim_check_buf_options(buffer, option_host()) }
}
/// `void free_string_option(char *p)`
#[unsafe(no_mangle)]
unsafe extern "C" fn free_string_option(value: *mut u8) {
    unsafe { super::strings::reovim_free_string_option(value, string_host()) }
}
/// `void clear_string_option(char **pp)`
#[unsafe(no_mangle)]
unsafe extern "C" fn clear_string_option(value: *mut *mut u8) {
    unsafe { super::reovim_clear_string_option(value, option_host()) }
}
/// `void check_string_option(char **pp)`
#[unsafe(no_mangle)]
unsafe extern "C" fn check_string_option(slot: *mut *mut u8) {
    unsafe { super::strings::reovim_check_string_option(slot, string_host()) }
}
/// `int check_signcolumn(char *scl, win_T *wp)`
#[unsafe(no_mangle)]
unsafe extern "C" fn check_signcolumn(value: *mut u8, window: *mut c_void) -> i32 {
    unsafe { super::reovim_check_signcolumn(value, window, option_host()) }
}
/// `const char *check_stl_option(char *s)`
#[unsafe(no_mangle)]
unsafe extern "C" fn check_stl_option(value: *const u8) -> *const u8 {
    unsafe { super::reovim_check_stl_option(value, option_host()) }
}
/// `bool check_illegal_path_names(char *val, uint32_t flags)`
#[unsafe(no_mangle)]
unsafe extern "C" fn check_illegal_path_names(value: *const u8, flags: u32) -> bool {
    unsafe { super::reovim_check_illegal_path_names(value, flags, option_host()) }
}
/// `int expand_set_str_generic(optexpand_T *args, int *numMatches, char ***matches)`
#[unsafe(no_mangle)]
unsafe extern "C" fn expand_set_str_generic(
    args: *mut OptionExpand,
    count: *mut i32,
    matches: *mut *mut *mut u8,
) -> i32 {
    unsafe { super::strings::reovim_expand_set_str_generic(args, count, matches, string_host()) }
}
/// `const char *did_set_str_generic(optset_T *args)`
#[unsafe(no_mangle)]
unsafe extern "C" fn did_set_str_generic(args: *mut OptionSet) -> *const u8 {
    unsafe { super::reovim_did_set_str_generic(args, option_host()) }
}
/// `static char *expand_set_opt_callback(expand_T *xp, int idx)`
unsafe extern "C" fn expand_set_opt_callback(context: *mut c_void, index: i32) -> *mut u8 {
    unsafe { super::reovim_expand_set_opt_callback(context, index, option_host()) }
}
/// `const char *did_set_ambiwidth(optset_T *args)`
#[unsafe(no_mangle)]
unsafe extern "C" fn did_set_ambiwidth(args: *mut OptionSet) -> *const u8 {
    unsafe { super::reovim_did_set_ambiwidth(args, option_host()) }
}
/// `const char *did_set_emoji(optset_T *args)`
#[unsafe(no_mangle)]
unsafe extern "C" fn did_set_emoji(_args: *mut OptionSet) -> *const u8 {
    unsafe { super::reovim_did_set_emoji(_args, option_host()) }
}
/// `const char *did_set_background(optset_T *args)`
#[unsafe(no_mangle)]
unsafe extern "C" fn did_set_background(args: *mut OptionSet) -> *const u8 {
    unsafe { super::reovim_did_set_background(args, option_host()) }
}
/// `const char *did_set_backspace(optset_T *args)`
#[unsafe(no_mangle)]
unsafe extern "C" fn did_set_backspace(args: *mut OptionSet) -> *const u8 {
    unsafe { super::reovim_did_set_backspace(args, option_host()) }
}
/// `const char *did_set_backupcopy(optset_T *args)`
#[unsafe(no_mangle)]
unsafe extern "C" fn did_set_backupcopy(args: *mut OptionSet) -> *const u8 {
    unsafe { super::reovim_did_set_backupcopy(args, option_host()) }
}
/// `const char *did_set_backupext_or_patchmode(optset_T *args)`
#[unsafe(no_mangle)]
unsafe extern "C" fn did_set_backupext_or_patchmode(_args: *mut OptionSet) -> *const u8 {
    unsafe { super::reovim_did_set_backupext_or_patchmode(_args, option_host()) }
}
/// `const char *did_set_breakat(optset_T *args)`
#[unsafe(no_mangle)]
unsafe extern "C" fn did_set_breakat(_args: *mut OptionSet) -> *const u8 {
    unsafe { super::reovim_did_set_breakat(_args, option_host()) }
}
/// `const char *did_set_breakindentopt(optset_T *args)`
#[unsafe(no_mangle)]
unsafe extern "C" fn did_set_breakindentopt(args: *mut OptionSet) -> *const u8 {
    unsafe { super::reovim_did_set_breakindentopt(args, option_host()) }
}
/// `const char *did_set_bufhidden(optset_T *args)`
#[unsafe(no_mangle)]
unsafe extern "C" fn did_set_bufhidden(args: *mut OptionSet) -> *const u8 {
    unsafe { super::strings::reovim_did_set_bufhidden(args, string_host()) }
}
/// `const char *did_set_buftype(optset_T *args)`
#[unsafe(no_mangle)]
unsafe extern "C" fn did_set_buftype(args: *mut OptionSet) -> *const u8 {
    unsafe { super::reovim_did_set_buftype(args, option_host()) }
}
/// `const char *did_set_chars_option(optset_T *args)`
#[unsafe(no_mangle)]
unsafe extern "C" fn did_set_chars_option(args: *mut OptionSet) -> *const u8 {
    unsafe { super::reovim_did_set_chars_option(args, option_host()) }
}
/// `int expand_set_chars_option(optexpand_T *args, int *numMatches, char ***matches)`
#[unsafe(no_mangle)]
unsafe extern "C" fn expand_set_chars_option(
    args: *mut OptionExpand,
    matches_count: *mut i32,
    matches: *mut *mut *mut u8,
) -> i32 {
    unsafe { super::reovim_expand_set_chars_option(args, matches_count, matches, option_host()) }
}
/// `const char *did_set_cinoptions(optset_T *args)`
#[unsafe(no_mangle)]
unsafe extern "C" fn did_set_cinoptions(args: *mut OptionSet) -> *const u8 {
    unsafe { super::strings::reovim_did_set_cinoptions(args, string_host()) }
}
/// `const char *did_set_colorcolumn(optset_T *args)`
#[unsafe(no_mangle)]
unsafe extern "C" fn did_set_colorcolumn(args: *mut OptionSet) -> *const u8 {
    unsafe { super::strings::reovim_did_set_colorcolumn(args, string_host()) }
}
/// `const char *did_set_comments(optset_T *args)`
#[unsafe(no_mangle)]
unsafe extern "C" fn did_set_comments(args: *mut OptionSet) -> *const u8 {
    unsafe { super::reovim_did_set_comments(args, option_host()) }
}
/// `const char *did_set_commentstring(optset_T *args)`
#[unsafe(no_mangle)]
unsafe extern "C" fn did_set_commentstring(args: *mut OptionSet) -> *const u8 {
    unsafe { super::reovim_did_set_commentstring(args, option_host()) }
}
/// `const char *did_set_complete(optset_T *args)`
#[unsafe(no_mangle)]
unsafe extern "C" fn did_set_complete(args: *mut OptionSet) -> *const u8 {
    unsafe { super::reovim_did_set_complete(args, option_host()) }
}
/// `const char *did_set_completeitemalign(optset_T *args)`
#[unsafe(no_mangle)]
unsafe extern "C" fn did_set_completeitemalign(_args: *mut OptionSet) -> *const u8 {
    unsafe { super::reovim_did_set_completeitemalign(_args, option_host()) }
}
/// `const char *did_set_completeopt(optset_T *args)`
#[unsafe(no_mangle)]
unsafe extern "C" fn did_set_completeopt(args: *mut OptionSet) -> *const u8 {
    unsafe { super::reovim_did_set_completeopt(args, option_host()) }
}
/// `const char *did_set_concealcursor(optset_T *args)`
#[unsafe(no_mangle)]
unsafe extern "C" fn did_set_concealcursor(args: *mut OptionSet) -> *const u8 {
    unsafe { super::strings::reovim_did_set_concealcursor(args, string_host()) }
}
/// `int expand_set_concealcursor(optexpand_T *args, int *numMatches, char ***matches)`
#[unsafe(no_mangle)]
unsafe extern "C" fn expand_set_concealcursor(
    args: *mut OptionExpand,
    count: *mut i32,
    matches: *mut *mut *mut u8,
) -> i32 {
    unsafe { super::strings::reovim_expand_set_concealcursor(args, count, matches, string_host()) }
}
/// `const char *did_set_cpoptions(optset_T *args)`
#[unsafe(no_mangle)]
unsafe extern "C" fn did_set_cpoptions(args: *mut OptionSet) -> *const u8 {
    unsafe { super::strings::reovim_did_set_cpoptions(args, string_host()) }
}
/// `int expand_set_cpoptions(optexpand_T *args, int *numMatches, char ***matches)`
#[unsafe(no_mangle)]
unsafe extern "C" fn expand_set_cpoptions(
    args: *mut OptionExpand,
    count: *mut i32,
    matches: *mut *mut *mut u8,
) -> i32 {
    unsafe { super::strings::reovim_expand_set_cpoptions(args, count, matches, string_host()) }
}
/// `const char *did_set_cursorlineopt(optset_T *args)`
#[unsafe(no_mangle)]
unsafe extern "C" fn did_set_cursorlineopt(args: *mut OptionSet) -> *const u8 {
    unsafe { super::reovim_did_set_cursorlineopt(args, option_host()) }
}
/// `const char *did_set_diffanchors(optset_T *args)`
#[unsafe(no_mangle)]
unsafe extern "C" fn did_set_diffanchors(args: *mut OptionSet) -> *const u8 {
    unsafe { super::reovim_did_set_diffanchors(args, option_host()) }
}
/// `const char *did_set_diffopt(optset_T *args)`
#[unsafe(no_mangle)]
unsafe extern "C" fn did_set_diffopt(args: *mut OptionSet) -> *const u8 {
    unsafe { super::strings::reovim_did_set_diffopt(args, string_host()) }
}
/// `int expand_set_diffopt(optexpand_T *args, int *numMatches, char ***matches)`
#[unsafe(no_mangle)]
unsafe extern "C" fn expand_set_diffopt(
    args: *mut OptionExpand,
    matches_count: *mut i32,
    matches: *mut *mut *mut u8,
) -> i32 {
    unsafe { super::reovim_expand_set_diffopt(args, matches_count, matches, option_host()) }
}
/// `const char *did_set_display(optset_T *args)`
#[unsafe(no_mangle)]
unsafe extern "C" fn did_set_display(args: *mut OptionSet) -> *const u8 {
    unsafe { super::reovim_did_set_display(args, option_host()) }
}
/// `const char *did_set_encoding(optset_T *args)`
#[unsafe(no_mangle)]
unsafe extern "C" fn did_set_encoding(args: *mut OptionSet) -> *const u8 {
    unsafe { super::reovim_did_set_encoding(args, option_host()) }
}
/// `int expand_set_encoding(optexpand_T *args, int *numMatches, char ***matches)`
#[unsafe(no_mangle)]
unsafe extern "C" fn expand_set_encoding(
    args: *mut OptionExpand,
    count: *mut i32,
    matches: *mut *mut *mut u8,
) -> i32 {
    unsafe { super::strings::reovim_expand_set_encoding(args, count, matches, string_host()) }
}
/// `const char *did_set_eventignore(optset_T *args)`
#[unsafe(no_mangle)]
unsafe extern "C" fn did_set_eventignore(args: *mut OptionSet) -> *const u8 {
    unsafe { super::reovim_did_set_eventignore(args, option_host()) }
}
/// `static char *get_eventignore_name(expand_T *xp, int idx)`
unsafe extern "C" fn get_eventignore_name(context: *mut c_void, index: i32) -> *mut u8 {
    unsafe { super::reovim_get_eventignore_name(context, index, option_host()) }
}
/// `int expand_set_eventignore(optexpand_T *args, int *numMatches, char ***matches)`
#[unsafe(no_mangle)]
unsafe extern "C" fn expand_set_eventignore(
    args: *mut OptionExpand,
    count: *mut i32,
    matches: *mut *mut *mut u8,
) -> i32 {
    unsafe { super::strings::reovim_expand_set_eventignore(args, count, matches, string_host()) }
}
/// `const char *did_set_fileformat(optset_T *args)`
#[unsafe(no_mangle)]
unsafe extern "C" fn did_set_fileformat(args: *mut OptionSet) -> *const u8 {
    unsafe { super::reovim_did_set_fileformat(args, option_host()) }
}
/// `char *get_fileformat_name(expand_T *xp, int idx)`
#[unsafe(no_mangle)]
unsafe extern "C" fn get_fileformat_name(context: *mut c_void, index: i32) -> *mut u8 {
    unsafe { super::strings::reovim_get_fileformat_name(context, index, string_host()) }
}
/// `const char *did_set_filetype_or_syntax(optset_T *args)`
#[unsafe(no_mangle)]
unsafe extern "C" fn did_set_filetype_or_syntax(args: *mut OptionSet) -> *const u8 {
    unsafe { super::reovim_did_set_filetype_or_syntax(args, option_host()) }
}
/// `const char *did_set_foldexpr(optset_T *args)`
#[unsafe(no_mangle)]
unsafe extern "C" fn did_set_foldexpr(args: *mut OptionSet) -> *const u8 {
    unsafe { super::reovim_did_set_foldexpr(args, option_host()) }
}
/// `const char *did_set_foldignore(optset_T *args)`
#[unsafe(no_mangle)]
unsafe extern "C" fn did_set_foldignore(args: *mut OptionSet) -> *const u8 {
    unsafe { super::reovim_did_set_foldignore(args, option_host()) }
}
/// `const char *did_set_foldmarker(optset_T *args)`
#[unsafe(no_mangle)]
unsafe extern "C" fn did_set_foldmarker(args: *mut OptionSet) -> *const u8 {
    unsafe { super::reovim_did_set_foldmarker(args, option_host()) }
}
/// `const char *did_set_foldmethod(optset_T *args)`
#[unsafe(no_mangle)]
unsafe extern "C" fn did_set_foldmethod(args: *mut OptionSet) -> *const u8 {
    unsafe { super::reovim_did_set_foldmethod(args, option_host()) }
}
/// `const char *did_set_formatoptions(optset_T *args)`
#[unsafe(no_mangle)]
unsafe extern "C" fn did_set_formatoptions(args: *mut OptionSet) -> *const u8 {
    unsafe { super::strings::reovim_did_set_formatoptions(args, string_host()) }
}
/// `int expand_set_formatoptions(optexpand_T *args, int *numMatches, char ***matches)`
#[unsafe(no_mangle)]
unsafe extern "C" fn expand_set_formatoptions(
    args: *mut OptionExpand,
    count: *mut i32,
    matches: *mut *mut *mut u8,
) -> i32 {
    unsafe { super::strings::reovim_expand_set_formatoptions(args, count, matches, string_host()) }
}
/// `const char *did_set_guicursor(optset_T *args)`
#[unsafe(no_mangle)]
unsafe extern "C" fn did_set_guicursor(_args: *mut OptionSet) -> *const u8 {
    unsafe { super::reovim_did_set_guicursor(_args, option_host()) }
}
/// `const char *did_set_helpfile(optset_T *args)`
#[unsafe(no_mangle)]
unsafe extern "C" fn did_set_helpfile(_args: *mut OptionSet) -> *const u8 {
    unsafe { super::reovim_did_set_helpfile(_args, option_host()) }
}
/// `const char *did_set_helplang(optset_T *args)`
#[unsafe(no_mangle)]
unsafe extern "C" fn did_set_helplang(_args: *mut OptionSet) -> *const u8 {
    unsafe { super::reovim_did_set_helplang(_args, option_host()) }
}
/// `const char *did_set_highlight(optset_T *args)`
#[unsafe(no_mangle)]
unsafe extern "C" fn did_set_highlight(args: *mut OptionSet) -> *const u8 {
    unsafe { super::reovim_did_set_highlight(args, option_host()) }
}
/// `const char *did_set_iconstring(optset_T *args)`
#[unsafe(no_mangle)]
unsafe extern "C" fn did_set_iconstring(args: *mut OptionSet) -> *const u8 {
    unsafe { super::strings::reovim_did_set_iconstring(args, string_host()) }
}
/// `const char *did_set_inccommand(optset_T *args)`
#[unsafe(no_mangle)]
unsafe extern "C" fn did_set_inccommand(args: *mut OptionSet) -> *const u8 {
    unsafe { super::reovim_did_set_inccommand(args, option_host()) }
}
/// `const char *did_set_iskeyword(optset_T *args)`
#[unsafe(no_mangle)]
unsafe extern "C" fn did_set_iskeyword(args: *mut OptionSet) -> *const u8 {
    unsafe { super::reovim_did_set_iskeyword(args, option_host()) }
}
/// `const char *did_set_isopt(optset_T *args)`
#[unsafe(no_mangle)]
unsafe extern "C" fn did_set_isopt(args: *mut OptionSet) -> *const u8 {
    unsafe { super::reovim_did_set_isopt(args, option_host()) }
}
/// `const char *did_set_keymap(optset_T *args)`
#[unsafe(no_mangle)]
unsafe extern "C" fn did_set_keymap(args: *mut OptionSet) -> *const u8 {
    unsafe { super::reovim_did_set_keymap(args, option_host()) }
}
/// `const char *did_set_keymodel(optset_T *args)`
#[unsafe(no_mangle)]
unsafe extern "C" fn did_set_keymodel(args: *mut OptionSet) -> *const u8 {
    unsafe { super::reovim_did_set_keymodel(args, option_host()) }
}
/// `const char *did_set_lispoptions(optset_T *args)`
#[unsafe(no_mangle)]
unsafe extern "C" fn did_set_lispoptions(args: *mut OptionSet) -> *const u8 {
    unsafe { super::reovim_did_set_lispoptions(args, option_host()) }
}
/// `const char *did_set_matchpairs(optset_T *args)`
#[unsafe(no_mangle)]
unsafe extern "C" fn did_set_matchpairs(args: *mut OptionSet) -> *const u8 {
    unsafe { super::reovim_did_set_matchpairs(args, option_host()) }
}
/// `const char *did_set_messagesopt(optset_T *args)`
#[unsafe(no_mangle)]
unsafe extern "C" fn did_set_messagesopt(_args: *mut OptionSet) -> *const u8 {
    unsafe { super::reovim_did_set_messagesopt(_args, option_host()) }
}
/// `const char *did_set_mkspellmem(optset_T *args)`
#[unsafe(no_mangle)]
unsafe extern "C" fn did_set_mkspellmem(_args: *mut OptionSet) -> *const u8 {
    unsafe { super::reovim_did_set_mkspellmem(_args, option_host()) }
}
/// `const char *did_set_mouse(optset_T *args)`
#[unsafe(no_mangle)]
unsafe extern "C" fn did_set_mouse(args: *mut OptionSet) -> *const u8 {
    unsafe { super::strings::reovim_did_set_mouse(args, string_host()) }
}
/// `int expand_set_mouse(optexpand_T *args, int *numMatches, char ***matches)`
#[unsafe(no_mangle)]
unsafe extern "C" fn expand_set_mouse(
    args: *mut OptionExpand,
    count: *mut i32,
    matches: *mut *mut *mut u8,
) -> i32 {
    unsafe { super::strings::reovim_expand_set_mouse(args, count, matches, string_host()) }
}
/// `const char *did_set_mousescroll(optset_T *args)`
#[unsafe(no_mangle)]
unsafe extern "C" fn did_set_mousescroll(_args: *mut OptionSet) -> *const u8 {
    unsafe { super::reovim_did_set_mousescroll(_args, option_host()) }
}
/// `const char *did_set_optexpr(optset_T *args)`
#[unsafe(no_mangle)]
unsafe extern "C" fn did_set_optexpr(args: *mut OptionSet) -> *const u8 {
    unsafe { super::reovim_did_set_optexpr(args, option_host()) }
}
/// `const char *did_set_rulerformat(optset_T *args)`
#[unsafe(no_mangle)]
unsafe extern "C" fn did_set_rulerformat(args: *mut OptionSet) -> *const u8 {
    unsafe { super::strings::reovim_did_set_rulerformat(args, string_host()) }
}
/// `const char *did_set_selection(optset_T *args)`
#[unsafe(no_mangle)]
unsafe extern "C" fn did_set_selection(args: *mut OptionSet) -> *const u8 {
    unsafe { super::reovim_did_set_selection(args, option_host()) }
}
/// `const char *did_set_sessionoptions(optset_T *args)`
#[unsafe(no_mangle)]
unsafe extern "C" fn did_set_sessionoptions(args: *mut OptionSet) -> *const u8 {
    unsafe { super::reovim_did_set_sessionoptions(args, option_host()) }
}
/// `const char *did_set_shada(optset_T *args)`
#[unsafe(no_mangle)]
unsafe extern "C" fn did_set_shada(args: *mut OptionSet) -> *const u8 {
    unsafe { super::reovim_did_set_shada(args, option_host()) }
}
/// `const char *did_set_shellpipe_redir(optset_T *args)`
#[unsafe(no_mangle)]
unsafe extern "C" fn did_set_shellpipe_redir(args: *mut OptionSet) -> *const u8 {
    unsafe { super::reovim_did_set_shellpipe_redir(args, option_host()) }
}
/// `const char *did_set_shortmess(optset_T *args)`
#[unsafe(no_mangle)]
unsafe extern "C" fn did_set_shortmess(args: *mut OptionSet) -> *const u8 {
    unsafe { super::strings::reovim_did_set_shortmess(args, string_host()) }
}
/// `int expand_set_shortmess(optexpand_T *args, int *numMatches, char ***matches)`
#[unsafe(no_mangle)]
unsafe extern "C" fn expand_set_shortmess(
    args: *mut OptionExpand,
    count: *mut i32,
    matches: *mut *mut *mut u8,
) -> i32 {
    unsafe { super::strings::reovim_expand_set_shortmess(args, count, matches, string_host()) }
}
/// `const char *did_set_showbreak(optset_T *args)`
#[unsafe(no_mangle)]
unsafe extern "C" fn did_set_showbreak(args: *mut OptionSet) -> *const u8 {
    unsafe { super::reovim_did_set_showbreak(args, option_host()) }
}
/// `const char *did_set_showcmdloc(optset_T *args)`
#[unsafe(no_mangle)]
unsafe extern "C" fn did_set_showcmdloc(args: *mut OptionSet) -> *const u8 {
    unsafe { super::reovim_did_set_showcmdloc(args, option_host()) }
}
/// `const char *did_set_signcolumn(optset_T *args)`
#[unsafe(no_mangle)]
unsafe extern "C" fn did_set_signcolumn(args: *mut OptionSet) -> *const u8 {
    unsafe { super::reovim_did_set_signcolumn(args, option_host()) }
}
/// `const char *did_set_spellcapcheck(optset_T *args)`
#[unsafe(no_mangle)]
unsafe extern "C" fn did_set_spellcapcheck(args: *mut OptionSet) -> *const u8 {
    unsafe { super::strings::reovim_did_set_spellcapcheck(args, string_host()) }
}
/// `const char *did_set_spellfile(optset_T *args)`
#[unsafe(no_mangle)]
unsafe extern "C" fn did_set_spellfile(args: *mut OptionSet) -> *const u8 {
    unsafe { super::reovim_did_set_spellfile(args, option_host()) }
}
/// `const char *did_set_spelllang(optset_T *args)`
#[unsafe(no_mangle)]
unsafe extern "C" fn did_set_spelllang(args: *mut OptionSet) -> *const u8 {
    unsafe { super::reovim_did_set_spelllang(args, option_host()) }
}
/// `const char *did_set_spelloptions(optset_T *args)`
#[unsafe(no_mangle)]
unsafe extern "C" fn did_set_spelloptions(args: *mut OptionSet) -> *const u8 {
    unsafe { super::reovim_did_set_spelloptions(args, option_host()) }
}
/// `const char *did_set_spellsuggest(optset_T *args)`
#[unsafe(no_mangle)]
unsafe extern "C" fn did_set_spellsuggest(_args: *mut OptionSet) -> *const u8 {
    unsafe { super::reovim_did_set_spellsuggest(_args, option_host()) }
}
/// `const char *did_set_statuscolumn(optset_T *args)`
#[unsafe(no_mangle)]
unsafe extern "C" fn did_set_statuscolumn(args: *mut OptionSet) -> *const u8 {
    unsafe { super::strings::reovim_did_set_statuscolumn(args, string_host()) }
}
/// `const char *did_set_statusline(optset_T *args)`
#[unsafe(no_mangle)]
unsafe extern "C" fn did_set_statusline(args: *mut OptionSet) -> *const u8 {
    unsafe { super::strings::reovim_did_set_statusline(args, string_host()) }
}
/// `const char *did_set_tabline(optset_T *args)`
#[unsafe(no_mangle)]
unsafe extern "C" fn did_set_tabline(args: *mut OptionSet) -> *const u8 {
    unsafe { super::strings::reovim_did_set_tabline(args, string_host()) }
}
/// `const char *did_set_tagcase(optset_T *args)`
#[unsafe(no_mangle)]
unsafe extern "C" fn did_set_tagcase(args: *mut OptionSet) -> *const u8 {
    unsafe { super::reovim_did_set_tagcase(args, option_host()) }
}
/// `const char *did_set_titlestring(optset_T *args)`
#[unsafe(no_mangle)]
unsafe extern "C" fn did_set_titlestring(args: *mut OptionSet) -> *const u8 {
    unsafe { super::strings::reovim_did_set_titlestring(args, string_host()) }
}
/// `const char *did_set_varsofttabstop(optset_T *args)`
#[unsafe(no_mangle)]
unsafe extern "C" fn did_set_varsofttabstop(args: *mut OptionSet) -> *const u8 {
    unsafe { super::reovim_did_set_varsofttabstop(args, option_host()) }
}
/// `const char *did_set_vartabstop(optset_T *args)`
#[unsafe(no_mangle)]
unsafe extern "C" fn did_set_vartabstop(args: *mut OptionSet) -> *const u8 {
    unsafe { super::reovim_did_set_vartabstop(args, option_host()) }
}
/// `const char *did_set_verbosefile(optset_T *args)`
#[unsafe(no_mangle)]
unsafe extern "C" fn did_set_verbosefile(_args: *mut OptionSet) -> *const u8 {
    unsafe { super::reovim_did_set_verbosefile(_args, option_host()) }
}
/// `const char *did_set_virtualedit(optset_T *args)`
#[unsafe(no_mangle)]
unsafe extern "C" fn did_set_virtualedit(args: *mut OptionSet) -> *const u8 {
    unsafe { super::reovim_did_set_virtualedit(args, option_host()) }
}
/// `const char *did_set_whichwrap(optset_T *args)`
#[unsafe(no_mangle)]
unsafe extern "C" fn did_set_whichwrap(args: *mut OptionSet) -> *const u8 {
    unsafe { super::strings::reovim_did_set_whichwrap(args, string_host()) }
}
/// `int expand_set_whichwrap(optexpand_T *args, int *numMatches, char ***matches)`
#[unsafe(no_mangle)]
unsafe extern "C" fn expand_set_whichwrap(
    args: *mut OptionExpand,
    count: *mut i32,
    matches: *mut *mut *mut u8,
) -> i32 {
    unsafe { super::strings::reovim_expand_set_whichwrap(args, count, matches, string_host()) }
}
/// `const char *did_set_wildmode(optset_T *args)`
#[unsafe(no_mangle)]
unsafe extern "C" fn did_set_wildmode(_args: *mut OptionSet) -> *const u8 {
    unsafe { super::reovim_did_set_wildmode(_args, option_host()) }
}
/// `const char *did_set_winbar(optset_T *args)`
#[unsafe(no_mangle)]
unsafe extern "C" fn did_set_winbar(args: *mut OptionSet) -> *const u8 {
    unsafe { super::strings::reovim_did_set_winbar(args, string_host()) }
}
/// `const char *did_set_winborder(optset_T *args)`
#[unsafe(no_mangle)]
unsafe extern "C" fn did_set_winborder(_args: *mut OptionSet) -> *const u8 {
    unsafe { super::reovim_did_set_winborder(_args, option_host()) }
}
/// `const char *did_set_pumborder(optset_T *args)`
#[unsafe(no_mangle)]
unsafe extern "C" fn did_set_pumborder(_args: *mut OptionSet) -> *const u8 {
    unsafe { super::reovim_did_set_pumborder(_args, option_host()) }
}
/// `const char *did_set_winhighlight(optset_T *args)`
#[unsafe(no_mangle)]
unsafe extern "C" fn did_set_winhighlight(args: *mut OptionSet) -> *const u8 {
    unsafe { super::reovim_did_set_winhighlight(args, option_host()) }
}
/// `int expand_set_winhighlight(optexpand_T *args, int *numMatches, char ***matches)`
#[unsafe(no_mangle)]
unsafe extern "C" fn expand_set_winhighlight(
    args: *mut OptionExpand,
    count: *mut i32,
    matches: *mut *mut *mut u8,
) -> i32 {
    unsafe { super::strings::reovim_expand_set_winhighlight(args, count, matches, string_host()) }
}
/// `int check_ff_value(char *p)`
#[unsafe(no_mangle)]
unsafe extern "C" fn check_ff_value(value: *mut u8) -> i32 {
    unsafe { super::strings::reovim_check_ff_value(value, string_host()) }
}
/// `const char *set_chars_option(win_T *wp, const char *value, CharsOption what, bool apply, char *errbuf, size_t errbuflen)`
#[unsafe(no_mangle)]
unsafe extern "C" fn set_chars_option(
    window: *mut c_void,
    value: *const u8,
    what: i32,
    apply: bool,
    error: *mut u8,
    capacity: usize,
) -> *const u8 {
    unsafe {
        super::reovim_set_chars_option(window, value, what, apply, error, capacity, option_host())
    }
}
/// `char *get_fillchars_name(expand_T *xp, int idx)`
#[unsafe(no_mangle)]
unsafe extern "C" fn get_fillchars_name(context: *mut c_void, index: i32) -> *mut u8 {
    unsafe { super::strings::reovim_get_fillchars_name(context, index, string_host()) }
}
/// `char *get_listchars_name(expand_T *xp, int idx)`
#[unsafe(no_mangle)]
unsafe extern "C" fn get_listchars_name(context: *mut c_void, index: i32) -> *mut u8 {
    unsafe { super::strings::reovim_get_listchars_name(context, index, string_host()) }
}
/// `const char *check_chars_options(void)`
#[unsafe(no_mangle)]
unsafe extern "C" fn check_chars_options() -> *const u8 {
    unsafe { super::reovim_check_chars_options(option_host()) }
}

// Host tables.

#[unsafe(export_name = "reovim_option_host")]
pub static REOVIM_OPTION_HOST: SyncWrap<OptionHost> = SyncWrap(OptionHost {
    windows: (&raw mut reovim_window_host).cast_const().cast(),
    secure: (&raw mut secure).cast_const(),
    empty: &raw mut empty_string_option,
    invalid_argument: c"E474: Invalid argument".as_ptr().cast(),
    unclosed_expression: E_UNCLOSED_EXPRESSION_SEQUENCE.as_ptr().cast(),
    unbalanced_groups: E_UNBALANCED_GROUPS.as_ptr().cast(),
    status_keys: c"fFtcvVlLnkoObBrRhHyYwWmMqpPaNSCs{=<*#$TX@TX@".as_ptr().cast(),
    status_error: (&raw mut STATUS_OPTION_ERROR).cast(),
    status_error_capacity: 80, // sizeof(reovim_status_option_error)
    sign_values: (&raw mut opt_scl_values).cast_const(),
    window_sign_option: 1144, // offsetof(win_T,w_p_scl)
    window_min_sign_width: 676, // offsetof(win_T,w_minscwidth)
    window_max_sign_width: 680, // offsetof(win_T,w_maxscwidth)
    window_sign_width: 672, // offsetof(win_T,w_scwidth)
    view_index: 342, // kOptViewoptions
    session_index: 253, // kOptSessionoptions
    fileformats_index: 95, // kOptFileformats
    fileformat_index: 94, // kOptFileformat
    option_var: 32, // offsetof(vimoption_T,var)
    option_flags: 16, // offsetof(vimoption_T,flags)
    option_flags_var: 40, // offsetof(vimoption_T,flags_var)
    option_values: 80, // offsetof(vimoption_T,values)
    option_values_len: 88, // offsetof(vimoption_T,values_len)
    option: get_option, // reovim_option_by_index
    string_option_indices: STRING_OPTION_INDICES.as_ptr(),
    string_option_count: 17, // ARRAY_SIZE(reovim_string_option_indices)
    backspace: &raw mut p_bs,
    backup_extension: &raw mut p_bex,
    patch_extension: &raw mut p_pm,
    breakat: &raw mut p_breakat,
    help_language: (&raw const p_hlg).cast_mut(),
    keymodel: &raw mut p_km,
    verbose_file: (&raw const p_vfile).cast_mut().cast(),
    complete_options: &raw mut p_cot,
    breakat_flags: &raw mut breakat_flags,
    keymodel_stop: &raw mut km_stopsel,
    keymodel_start: &raw mut km_startsel,
    visual_active: (&raw mut VIsual_active).cast_const(),
    preview_active: &raw const cmdpreview,
    highlight_initial: c"8:SpecialKey,~:EndOfBuffer,z:TermCursor,@:NonText,d:Directory,e:ErrorMsg,i:IncSearch,l:Search,y:CurSearch,m:MoreMsg,M:ModeMsg,n:LineNr,a:LineNrAbove,b:LineNrBelow,N:CursorLineNr,G:CursorLineSign,O:CursorLineFold,r:Question,s:StatusLine,S:StatusLineNC,c:VertSplit,t:Title,v:Visual,V:VisualNOS,w:WarningMsg,W:WildMenu,f:Folded,F:FoldColumn,A:DiffAdd,C:DiffChange,D:DiffDelete,T:DiffText,E:DiffTextAdd,>:SignColumn,-:Conceal,B:SpellBad,P:SpellCap,R:SpellRare,L:SpellLocal,+:Pmenu,=:PmenuSel,k:PmenuMatch,<:PmenuMatchSel,[:PmenuKind,]:PmenuKindSel,{:PmenuExtra,}:PmenuExtraSel,x:PmenuSbar,X:PmenuThumb,*:TabLine,#:TabLineSel,_:TabLineFill,!:CursorColumn,.:CursorLine,o:ColorColumn,q:QuickFixLine,z:StatusLineTerm,Z:StatusLineTermNC,g:MsgArea,h:ComplMatchIns,0:Whitespace,I:PreInsert".as_ptr().cast(),
    backup_equal_error: E_BACKUPEXT_AND_PATCHMODE_ARE_EQUAL.as_ptr().cast(),
    unsupported_option: c"E519: Option not supported".as_ptr().cast(),
    showbreak_error: E_SHOWBREAK_CONTAINS_UNPRINTABLE_OR_WIDE_CHARACTER.as_ptr().cast(),
    percent_error: c"E1577: Invalid format string, only one \"%s\" is allowed".as_ptr().cast(),
    comma_error: E_COMMA_REQUIRED.as_ptr().cast(),
    complete_values: (&raw mut opt_cot_values).cast_const(),
    complete_flags: (&raw const cot_flags).cast_mut(),
    ambiwidth_index: 2, // kOptAmbiwidth
    window_briopt: 816, // offsetof(win_T,w_p_briopt)
    window_briopt_list: 4112, // offsetof(win_T,w_briopt_list)
    window_nrwidth_lines: 10912, // offsetof(win_T,w_nrwidth_line_count)
    buffer_complete: 10240, // offsetof(buf_T,b_p_cot)
    buffer_complete_flags: 10248, // offsetof(buf_T,b_cot_flags)
    diffanchors: diffanchors_changed,
    check_events: check_ei,
    check_spell_memory: crate::spell::retired::entry_spell_check_msm,
    check_spell_suggestion: crate::spell::retired::entry_spell_check_sps,
    pointer_cells: ptr2cells,
    keyword_global: &raw mut p_isk,
    fileformats: (&raw mut p_ffs).cast(),
    showbreak: &raw mut p_sbr,
    backupcopy: &raw mut p_bkc,
    tagcase: &raw mut p_tc,
    virtualedit: &raw mut p_ve,
    itemalign: &raw mut p_cia,
    sessionoptions: &raw mut p_ssop,
    backup_flags: &raw mut bkc_flags,
    tag_flags: (&raw const tc_flags).cast_mut(),
    virtual_flags: &raw mut ve_flags,
    itemalign_flags: (&raw const cia_flags).cast_mut().cast(),
    session_flags: (&raw const ssop_flags).cast_mut(),
    spell_flags: &raw mut spo_flags,
    backup_values: (&raw mut opt_bkc_values).cast_const(),
    tag_values: (&raw mut opt_tc_values).cast_const(),
    virtual_values: (&raw mut opt_ve_values).cast_const(),
    session_values: (&raw mut opt_ssop_values).cast_const(),
    spell_values: (&raw mut opt_spo_values).cast_const(),
    magic_override: (&raw mut magic_overruled).cast_const(),
    magic: (&raw mut p_magic).cast_const(),
    state: (&raw mut State).cast_const().cast(),
    window_cursorline_option: 1048, // offsetof(win_T,w_p_culopt)
    window_cursorline_flags: 4096, // offsetof(win_T,w_p_culopt_flags)
    window_showbreak: 1064, // offsetof(win_T,w_p_sbr)
    buffer_format: 10408, // offsetof(buf_T,b_p_ff)
    buffer_binary: 10136, // offsetof(buf_T,b_p_bin)
    buffer_terminal: 12480, // offsetof(buf_T,terminal)
    command_force_format: 144, // offsetof(exarg_T,force_ff)
    command_force_binary: 132, // offsetof(exarg_T,force_bin)
    window_scrolloff: 1160, // offsetof(win_T,w_p_so)
    buffer_backupcopy: 10120, // offsetof(buf_T,b_p_bkc)
    buffer_backup_flags: 10128, // offsetof(buf_T,b_bkc_flags)
    buffer_tagcase: 10864, // offsetof(buf_T,b_p_tc)
    buffer_tag_flags: 10872, // offsetof(buf_T,b_tc_flags)
    buffer_soft_tabstops: 10760, // offsetof(buf_T,b_p_vsts_array)
    buffer_tabstops: 10784, // offsetof(buf_T,b_p_vts_array)
    window_virtualedit: 960, // offsetof(win_T,w_p_ve)
    window_virtual_flags: 968, // offsetof(win_T,w_ve_flags)
    window_virtual_column: 596, // offsetof(win_T,w_virtcol)
    syntax_spell_flags: 1120, // offsetof(synblock_T,b_p_spo_flags)
    global_scrolloff: (&raw mut p_so).cast_const(),
    tabline_redraw: (&raw mut redraw_tabline).cast(),
    need_title: (&raw mut need_maketitle).cast(),
    title_syntax: &raw mut stl_syntax,
    indent: (&raw const crate::value::indent::retired::reovim_indent_host).cast(),
    glyph_from_text: crate::value::mbyte::retired::utfc_ptr2schar,
    option_type: 20, // offsetof(vimoption_T,type)
    option_scopes: 24, // offsetof(vimoption_T,scope_flags)
    buffer_changed: 208, // offsetof(buf_T,b_changed)
    equalalways: (&raw mut p_ea).cast_const(),
    highlight_search: &raw const p_hls,
    desired_height: &raw const p_wh,
    desired_width: &raw const p_wiw,
    help_height: &raw const p_hh,
    title_length: (&raw mut p_titlelen).cast_const(),
    window_lines: &raw mut p_window,
    update_count: &raw mut p_uc,
    undo_levels: (&raw const p_ul).cast_mut(),
    screen_rows: (&raw mut Rows).cast_const().cast(),
    startup: (&raw mut starting).cast_const(),
    readonly_mode: &raw mut readonlymode,
    key_enter: -16715, // K_KENTER
    buffer_listed: 10172, // offsetof(buf_T,b_p_bl)
    buffer_modified_was_set: 7741, // offsetof(buf_T,b_modified_was_set)
    buffer_readonly: 10616, // offsetof(buf_T,b_p_ro)
    buffer_warned: 11169, // offsetof(buf_T,b_did_warn)
    buffer_shiftwidth: 10624, // offsetof(buf_T,b_p_sw)
    buffer_swapfile: 10672, // offsetof(buf_T,b_p_swf)
    buffer_undolevels: 10928, // offsetof(buf_T,b_p_ul)
    buffer_help: 11170, // offsetof(buf_T,b_help)
    window_preview: 996, // offsetof(win_T,w_p_pvw)
    window_scrollbind: 1096, // offsetof(win_T,w_p_scb)
    window_scrollbind_pos: 4120, // offsetof(win_T,w_scbind_pos)
    window_smoothscroll: 1032, // offsetof(win_T,w_p_sms)
    window_blend: 1192, // offsetof(win_T,w_p_winbl)
    diff_adjust: diff_buf_adjust, // reovim_option_diff_adjust
    popup_redraw: pum_redraw,
    scrollback_changed: on_scrollback_option_changed, // reovim_option_scrollback_changed
    mouse_scroll: &raw mut p_mousescroll,
    shada: &raw mut p_shada,
    listchars: &raw mut p_lcs,
    fillchars: &raw mut p_fcs,
    mouse_vertical: (&raw const p_mousescroll_vert).cast_mut(),
    mouse_horizontal: (&raw const p_mousescroll_hor).cast_mut(),
    window_listchars: 1176, // offsetof(win_T,w_p_lcs)
    window_fillchars: 1184, // offsetof(win_T,w_p_fcs)
    buffer_modifiable: 10584, // offsetof(buf_T,b_p_ma)
    listchars_conflict: E_CONFLICTS_WITH_VALUE_OF_LISTCHARS.as_ptr().cast(),
    fillchars_conflict: E_CONFLICTS_WITH_VALUE_OF_FILLCHARS.as_ptr().cast(),
    modifiable_error: c"E21: Cannot make changes, 'modifiable' is off".as_ptr().cast(),
    didset_vim: (&raw mut didset_vim).cast_const(),
    didset_runtime: (&raw mut didset_vimruntime).cast_const(),
    shada_parameter: get_shada_parameter,
    unset_environment: vim_unsetenv_ext,
    list_char_table: LCS_TAB.0.as_ptr(),
    list_char_table_count: 12, // ARRAY_SIZE(lcs_tab)
    fill_char_table: FCS_TAB.0.as_ptr(),
    fill_char_table_count: 21, // ARRAY_SIZE(fcs_tab)
    list_char_state: (&raw mut lcs_chars).cast(),
    fill_char_state: (&raw mut fcs_chars).cast(),
    window_list_char_state: 200, // offsetof(win_T,w_p_lcs_chars)
    window_fill_char_state: 280, // offsetof(win_T,w_p_fcs_chars)
    char_count_error: E_WRONG_NUMBER_OF_CHARACTERS_FOR_FIELD_STR.as_ptr().cast(),
    char_width_error: E_WRONG_CHARACTER_WIDTH_FOR_FIELD_STR.as_ptr().cast(),
    leadtab_error: c"E1572: 'listchars' field \"leadtab\" requires \"tab\" to be specified".as_ptr().cast(),
    buffer_strings_before_cino: BUFFER_STRINGS_BEFORE_CINO.as_ptr(),
    buffer_strings_before_cino_count: 29, // ARRAY_SIZE(reovim_buffer_strings_before_cino)
    buffer_strings_after_cino: BUFFER_STRINGS_AFTER_CINO.as_ptr(),
    buffer_strings_after_cino_count: 28, // ARRAY_SIZE(reovim_buffer_strings_after_cino)
    tags_global: (&raw const p_tags).cast_mut(),
    path_global: (&raw const p_path).cast_mut(),
    spell_suggest_global: (&raw const p_sps).cast_mut(),
    option_immutable: 72, // offsetof(vimoption_T,immutable)
    option_default: 112, // offsetof(vimoption_T,def_val)
    name_buffer: &raw mut NameBuff,
    path_capacity: 4096, // MAXPATHL
    expand_environment,
    keyword_program: &raw mut p_kp,
    find_option_name: find_option_len,
    modeline_index: 191, // kOptModeline
    autocomplete_index: 6, // kOptAutocomplete
    autoread_index: 10, // kOptAutoread
    fsync_index: 118, // kOptFsync
    scrolloff_index: 247, // kOptScrolloff
    sidescrolloff_index: 276, // kOptSidescrolloff
    undolevels_index: 333, // kOptUndolevels
    background: &raw mut p_bg,
    file_encoding: &raw mut p_fenc,
    encoding: &raw mut p_enc,
    insert_mode_global: &raw mut p_iminsert,
    search_mode_global: &raw mut p_imsearch,
    buffer_keymap: 10792, // offsetof(buf_T,b_p_keymap)
    buffer_insert_mode: 7840, // offsetof(buf_T,b_p_iminsert)
    buffer_search_mode: 7848, // offsetof(buf_T,b_p_imsearch)
    buffer_type: 10152, // offsetof(buf_T,b_p_bt)
    buffer_prompt_mark: 11224, // offsetof(buf_T,b_prompt_start)
    window_highlight: 1168, // offsetof(win_T,w_p_winhl)
    buffer_type_values: (&raw mut opt_bt_values).cast_const(),
    mark_line: 0, // offsetof(fmark_T,mark.lnum)
    mark_column: 4, // offsetof(fmark_T,mark.col)
    mark_column_add: 8, // offsetof(fmark_T,mark.coladd)
    mark_number: 12, // offsetof(fmark_T,fnum)
    mark_timestamp: 16, // offsetof(fmark_T,timestamp)
    mark_view_top: 24, // offsetof(fmark_T,view.topline_offset)
    mark_view_skip: 28, // offsetof(fmark_T,view.skipcol)
    mark_additional: 32, // offsetof(fmark_T,additional_data)
    max_line: 2147483647, // MAXLNUM
    comments_index: 48, // kOptComments
    no_script_id: -6, // SID_NONE
    terminal_theme: terminal_notify_theme, // reovim_option_terminal_theme
    completion_original: &raw mut set_opt_callback_orig_option,
    completion_getter: &raw mut set_opt_callback_func,
    expand_pattern: 0, // offsetof(expand_T,xp_pattern)
    expand_eiw: &raw const expand_eiw,
    io_buffer: &raw mut IObuff,
    io_capacity: 1025, // IOSIZE
    diff_algorithm_values: (&raw mut opt_dip_algorithm_values).cast_const(),
    diff_algorithm_values_count: 4, // ARRAY_SIZE(opt_dip_algorithm_values)-1
    diff_inline_values: (&raw mut opt_dip_inline_values).cast_const(),
    diff_inline_values_count: 4, // ARRAY_SIZE(opt_dip_inline_values)-1
    ruler_format: (&raw const p_ruf).cast_mut().cast(),
    window_border: &raw mut p_winborder,
    popup_border: &raw mut p_pumborder,
    ruler_width: &raw mut ru_wid,
    statusline_index: 294, // kOptStatusline
    window_config_size: 480, // sizeof(WinConfig)
    completion_callback: expand_set_opt_callback,
    listchars_name: get_listchars_name,
    fillchars_name: get_fillchars_name,
    init_window_config,
    border_parser: (&raw const crate::api::win_config::reovim_api_win_config_host).cast(),
    option_size: 160, // sizeof(vimoption_T)
    option_count: 374, // kOptCount
    local_option_fields: LOCAL_OPTION_FIELDS.as_ptr(),
    forced_local_option_fields: FORCED_LOCAL_OPTION_FIELDS.as_ptr(),
    window_options_size: 1640, // sizeof(winopt_T)
    buffer_wrapmargin: 10728, // offsetof(buf_T,b_p_wm)
    modeline_expression: (&raw mut p_mle).cast_const(),
    sandbox: (&raw mut sandbox).cast_const(),
    sandbox_error: c"E48: Not allowed in sandbox".as_ptr().cast(),
    foldmethod_index: 109, // kOptFoldmethod
    wrap_index: 367, // kOptWrap
    window_diff: 824, // offsetof(win_T,w_p_diff)
    window_grid_blending: 10378, // offsetof(win_T,w_grid_alloc.blending)
    insecure_local_fields: INSECURE_LOCAL_FIELDS.as_ptr(),
    insecure_global_fields: INSECURE_GLOBAL_FIELDS.as_ptr(),
    buffer_soft_tabstop_text: 10752, // offsetof(buf_T,b_p_vsts)
    buffer_tabstop_text: 10776, // offsetof(buf_T,b_p_vts)
    window_highlight_namespace: 24, // offsetof(win_T,w_ns_hl)
    window_winhl_namespace: 28, // offsetof(win_T,w_ns_hl_winhl)
    window_highlight_dirty: 100, // offsetof(win_T,w_hl_needs_update)
    providers: (&raw const reovim_decor_provider_host).cast(),
    highlight_groups: &raw const reovim_highlight_group_host,
    number_rules: OPTION_NUMBER_RULES.as_ptr(),
    min_height: (&raw mut p_wmh).cast_const(),
    min_width: (&raw mut p_wmw).cast_const(),
    positive_error: c"E487: Argument must be positive".as_ptr().cast(),
    height_error: c"E591: 'winheight' cannot be smaller than 'winminheight'".as_ptr().cast(),
    width_error: c"E592: 'winwidth' cannot be smaller than 'winminwidth'".as_ptr().cast(),
    scroll_error: c"E49: Invalid scroll size".as_ptr().cast(),
    lines_index: 169, // kOptLines
    columns_index: 47, // kOptColumns
    pumblend_index: 222, // kOptPumblend
    scrolljump_index: 246, // kOptScrolljump
    scroll_index: 243, // kOptScroll
    min_columns: 12, // MIN_COLUMNS
    keys: &raw const reovim_key_host,
    zero_key: -22783, // K_ZERO
    wild_character: &raw mut p_wc,
    wild_character_mapping: &raw mut p_wcm,
    option_name: 0, // offsetof(vimoption_T,fullname)
    option_set_callback: 96, // offsetof(vimoption_T,opt_did_set_cb)
    option_context: 136, // offsetof(vimoption_T,script_ctx)
    option_scope_indices: 48, // offsetof(vimoption_T,scope_idx)
    buffer_syntax_option: 10688, // offsetof(buf_T,b_p_syn)
    buffer_filetype: 10416, // offsetof(buf_T,b_p_ft)
    buffer_formatlist: 10432, // offsetof(buf_T,b_p_flp)
    buffer_flags: 140, // offsetof(buf_T,b_flags)
    buffer_script_contexts: 7896, // offsetof(buf_T,b_p_script_ctx)
    window_script_contexts: 1224, // offsetof(win_T,w_p_script_ctx)
    window_all_script_contexts: 2864, // offsetof(win_T,w_allbuf_opt.wo_script_ctx)
    window_winbar: 1088, // offsetof(win_T,w_p_wbr)
    mouse_option: (&raw const p_mouse).cast_mut(),
    formatlist_global: &raw mut p_flp,
    winbar_global: &raw mut p_wbr,
    secure_error: c"E523: Not allowed here".as_ptr().cast(),
    unknown_option_error: c"E518: Unknown option".as_ptr().cast(),
    current_context: (&raw mut current_sctx).cast_const().cast(),
    syntax_recursion: &raw mut reovim_option_syntax_recursion,
    syn_set_flag: 512, // BF_SYN_SET
    max_column: 2147483647, // MAXCOL
    syntax_event: 110, // EVENT_SYNTAX
    optionset_event: 85, // EVENT_OPTIONSET
    option_type_var: 67, // VV_OPTION_TYPE
    option_old_var: 63, // VV_OPTION_OLD
    option_new_var: 62, // VV_OPTION_NEW
    option_command_var: 66, // VV_OPTION_COMMAND
    option_old_local_var: 64, // VV_OPTION_OLDLOCAL
    option_old_global_var: 65, // VV_OPTION_OLDGLOBAL
    set_value_error: (&raw mut SET_VALUE_ERROR).cast(),
    set_direct_error: (&raw mut SET_DIRECT_ERROR).cast(),
    set_tty_error: (&raw mut SET_TTY_ERROR).cast(),
    translate,
    sourcing_line,
    filetype_autocommands: do_filetype_autocmd, // reovim_option_filetype_autocommands
    source_runtime,
    error_message,
    window_copy_fields: WINDOW_OPTION_COPY_FIELDS.as_ptr(),
    window_copy_count: 61, // ARRAY_SIZE(reovim_window_option_copy_fields)
    window_string_fields: WINDOW_OPTION_STRING_FIELDS.as_ptr(),
    window_string_count: 23, // ARRAY_SIZE(reovim_window_option_string_fields)
    window_option_diff_saved: 292, // offsetof(winopt_T,wo_diff_saved)
    quickfix_history: (&raw const p_chi).cast_mut(),
    environment_value: vim_getenv,
    full_filename: crate::paths::retired::entry_full_name_save,
    resize_quickfix: crate::quickfix::retired::qf_resize_stack,
    resize_location: crate::quickfix::retired::ll_resize_stack, // reovim_option_resize_location
    eval_expression,
    screen_lines: &raw mut p_lines,
    screen_columns: &raw mut p_columns,
    scroll_jump: (&raw const p_sj).cast_mut(),
    undo_file: (&raw mut p_udf).cast_const(),
    buffer_undo_file: 10936, // offsetof(buf_T,b_p_udf)
    window_index: 358, // kOptWindow
    status_height: 1, // STATUS_HEIGHT
    updating_screen: &raw const updating_screen,
    option_shortname: 8, // offsetof(vimoption_T,shortname)
    completion_state: reovim_option_completion_state,
    option_expand_callback: 104, // offsetof(vimoption_T,opt_expand_cb)
    expand_line: 112, // offsetof(expand_T,xp_line)
    escape_characters: (&raw mut escape_chars).cast_const(),
    arabic_shape: &raw const p_arshape,
    terminal_bidi: &raw const p_tbidi,
    short_message: (&raw mut p_shm).cast_const(),
    short_message_abbreviations: c"rmlw".as_ptr().cast(),
    escape_remove: rem_backslash,
    grapheme_break: utf8proc_grapheme_break_stateful,
    string_allocate: xmalloc, // reovim_option_string_allocate
    trans_character: transchar,
    expand_context: 8, // offsetof(expand_T,xp_context)
    expand_shell: 76, // offsetof(expand_T,xp_shell)
    wildoption_flags: (&raw mut wop_flags).cast_const(),
    wildoption_fuzzy: 1, // kOptWopFlagFuzzy
    fuzzy_blocked_contexts: FUZZY_BLOCKED_CONTEXTS.as_ptr(),
    fuzzy_blocked_count: 25, // sizeof(reovim_fuzzy_blocked_contexts)/sizeof(int)
    completion_contexts: COMPLETION_CONTEXTS.as_ptr(),
    completion_commands: COMPLETION_COMMANDS.as_ptr(),
    completion_selectors: crate::completion::retired::reovim_completion_selector,
    shell_csh: csh_like_shell,
    filename_tail: crate::paths::retired::entry_path_tail,
    regex: (&raw const reovim_regex_host).cast(),
    expand_backslash: 72, // offsetof(expand_T,xp_backslash)
    expand_files: 104, // offsetof(expand_T,xp_files)
    expand_file_count: 80, // offsetof(expand_T,xp_numfiles)
    expand_original: 96, // offsetof(expand_T,xp_orig)
    free_wild: crate::paths::retired::entry_free_wild,
    file_ignore_case: &raw const p_fic,
    wildmode_beep: completion_beep,
    mbyte: (&raw mut reovim_mbyte_host).cast_const().cast(),
    terminal_colors: (&raw mut t_colors).cast_const(),
    arabic_window: 808, // offsetof(win_T,w_p_arab)
    rightleft_window: 1008, // offsetof(win_T,w_p_rl)
    delete_combine: (&raw mut p_deco).cast(),
    keymap_index: 158, // kOptKeymap
    dependent_fields: reovim_dependent_option_fields,
    dependent_indices: reovim_dependent_option_indices,
    binary_global: &raw mut p_bin,
    paste_globals: PASTE_GLOBALS.0.as_ptr(),
    paste_strings: reovim_paste_strings,
    buffer_soft_tabstop_saved: 10768, // offsetof(buf_T,b_p_vsts_nopaste)
    cmdline: crate::completion::ex_getln_retired::c_reovim_cmdline_current,
    cmdline_new_position: crate::completion::ex_getln_retired::c_reovim_cmdline_new_position,
    cmdline_offsets: CMDLINE_OFFSETS.as_ptr(),
    cmdline_color_vector: 120, // offsetof(CmdlineInfo,last_colors.colors)
    command_mode: 8, // MODE_CMDLINE
    cmdline_stars: &raw const cmdline_star,
    cmdline_silent: (&raw mut cmd_silent).cast_const(),
    cmdline_window_type: (&raw mut cmdwin_type).cast_const(),
    cmdline_window_level: (&raw mut cmdwin_level).cast_const(),
    text_lock: (&raw mut textlock).cast_const().cast(),
    all_buffer_lock: (&raw mut allbuf_lock).cast_const(),
    buffer_read_lock: 152, // offsetof(buf_T,b_ro_locked)
    locked_buffer_error: c"E788: Not allowed to edit another buffer now".as_ptr().cast(),
    locked_all_buffer_error: c"E811: Not allowed to change buffer information now".as_ptr().cast(),
    key_typed: (&raw mut KeyTyped).cast_const().cast(),
    exmode_active: (&raw mut exmode_active).cast_const(),
    message_lines_left: &raw mut lines_left,
    message_no_more: &raw mut msg_no_more,
    skip_redraw: (&raw const skip_redraw).cast_mut(),
    cmdline_redrawing: &raw mut redrawing_cmdline,
    cmdline_was_drawn: &raw mut cmdline_was_last_drawn,
    commandline_ui: cmdline_external_ui,
    commandline_ui_position: cmdline_ui_position,
    completion_type_string: crate::completion::user_context::usercmd_retired::cmdcomplete_type_to_str,
    expand_argument: 32, // offsetof(expand_T,xp_arg)
    expand_unsuccessful: -2, // EXPAND_UNSUCCESSFUL
    unicode_width_options: crate::value::mbyte::retired::reovim_width_options,
    unicode_property: crate::value::mbyte::retired::reovim_unicode_property,
    expand_prefix: 24, // offsetof(expand_T,xp_prefix)
    option_completion_variables: COMPLETION_VARIABLES.0.as_ptr(),
    option_silent: (&raw mut silent_mode).cast(),
    option_info_message: &raw mut info_message,
    option_verbose: (&raw mut p_verbose).cast_const(),
    option_trailing_error: c"E488: Trailing characters".as_ptr().cast(),
    last_set_message: last_set_msg,
    ex_command_index: 64, // offsetof(exarg_T,cmdidx)
    ex_force: 76, // offsetof(exarg_T,forceit)
    setlocal_command: 402, // CMD_setlocal
    setglobal_command: 401, // CMD_setglobal
    terminal_names: reovim_option_terminal_name,
    menu_names: crate::menu::retired::get_menu_names,
    completion_runtime: crate::completion::retired::reovim_completion_runtime,
    expand_selected: 88, // offsetof(expand_T,xp_selected)
    expand_pattern_length: 16, // offsetof(expand_T,xp_pattern_len)
    expand_search_direction: 376, // offsetof(expand_T,xp_search_dir)
    expand_column: 84, // offsetof(expand_T,xp_col)
    wildmenu_enabled: (&raw mut p_wmnu).cast_const(),
    wild_ignore_case: &raw const p_wic,
    popup_display: pum_display,
    completion_match_suffix: crate::paths::retired::entry_match_suffix,
    completion_no_match,
    completion_too_many: c"E77: Too many file names".as_ptr().cast(),
    completion_expression_context: set_context_for_expression, // reovim_completion_expression_context
    wildmenu_showing: (&raw const wild_menu_showing).cast_mut().cast(),
    wildmenu_saved_status: &raw mut save_p_ls,
    wildmenu_saved_height: (&raw mut save_p_wmh).cast_const(),
    menu_key_enter: -16715, // K_KENTER
    match_user,
    bang_command: 548, // CMD_bang
    terminal_command: 471, // CMD_terminal
    star_literal_contexts: STAR_LITERAL_CONTEXTS.as_ptr(),
    star_literal_count: 12, // sizeof(reovim_star_literal_contexts)/sizeof(int)
    screen: (&raw const reovim_screen_host).cast(),
    expand_script_context: 48, // offsetof(expand_T,xp_script_ctx)
    call_user_string: call_func_retstr,
    call_user_list: call_func_retlist,
    lua_completion_names: completion_lua_names,
    completion_syntax: (&raw const reovim_syntax_host).cast(),
    completion_skip_vimgrep: crate::command::ex_cmds_retired::retired_skip_vimgrep_pat,
    completion_find_context: 58, // EXPAND_FINDFUNC
    completion_find_files: expand_findfunc,
    completion_wildcards_eval: expand_wildcards_eval,
    completion_exact_text: 8, // kOptWopFlagExacttext
    completion_error_off: &raw mut emsg_off,
    completion_message_silent: (&raw mut msg_silent).cast(),
    completion_ignore_case: (&raw mut p_ic).cast_const(),
    completion_smart_case: (&raw mut p_scs).cast_const(),
    completion_search: &raw const reovim_search_host,
    completion_generics: crate::completion::retired::reovim_completion_generics,
    completion_special_contexts: COMPLETION_SPECIAL_CONTEXTS.as_ptr(),
    completion_help_tags: find_help_tags,
    completion_cleanup_help: cleanup_help_tags,
    completion_tags: expand_tags,
    completion_runtime_dir: ExpandRTDir,
    completion_packadd: ExpandPackAddDir,
    completion_runtime_command: expand_runtime_cmd,
    completion_argopt: expand_argopt,
    completion_search_origin: crate::completion::retired::reovim_completion_search_origin,
    completion_search_last: &raw const search_last_line,
    completion_line_count: 8, // offsetof(buf_T,b_ml.ml_line_count)
    completion_interrupt: &raw mut got_int,
    completion_wildcards: unsafe { core::mem::transmute::<unsafe extern "C-unwind" fn(i32, *mut *mut u8, *mut i32, *mut *mut *mut u8, i32) -> i32, ExpandWildcards>(expand_wildcards) },
    cmdline_paste_mode: (&raw mut p_paste).cast_const().cast(),
    cmdline_no_abbreviation: (&raw mut no_abbr).cast_const(),
    cmdline_wildmode: (&raw mut p_wim).cast_const(),
    cmdline_wildmode_flags: &raw mut wim_flags,
    cmdline_wildmode_values: CMDLINE_WILDMODE_VALUES.as_ptr(),
    cmdline_special_ui: crate::completion::ex_getln_retired::c_reovim_cmdline_special_ui,
    completion_command_ids: COMPLETION_COMMAND_IDS.as_ptr(),
    completion_ex_command: 40, // offsetof(exarg_T,cmd)
    completion_command_lookup: excmd_get_cmdidx,
    completion_user_command: crate::completion::user_context::usercmd_retired::find_ucmd, // reovim_completion_user_command
    completion_directory_highlight: 5, // HLF_D
    completion_title_highlight: 23, // HLF_T
    completion_environment_save: expand_env_save_opt,
    completion_halve_backslash: backslash_halve_save,
    completion_text_width: vim_strsize,
    completion_message_didany: &raw mut msg_didany,
    cmdline_edit_key: crate::completion::ex_getln_retired::c_reovim_cmdline_edit_key,
    cmdline_edit_option: (&raw mut p_cedit).cast_const(),
    cmdline_printable: vim_isprintc,
    search_parse_initialize: crate::completion::ex_getln_retired::c_reovim_search_parse_initialize,
    search_address_offsets: SEARCH_ADDRESS_OFFSETS.as_ptr(),
    search_incstate_offsets: crate::completion::ex_getln_retired::c_reovim_search_incstate_fields,
    search_incremental: (&raw mut p_is).cast_const(),
    search_match_lines: (&raw mut search_match_lines).cast_const(),
    search_match_end: (&raw mut search_match_endcol).cast_const(),
    search_view_offsets: crate::completion::ex_getln_retired::c_reovim_search_view_fields,
    search_highlight_match: (&raw mut highlight_match).cast(),
    search_highlight_option: &raw const p_hls,
    search_highlight_disabled: (&raw mut no_hlsearch).cast_const(),
    search_time_limit: crate::profile_retired::profile_setlimit,
    search_valid_cursor: 544, // offsetof(win_T,w_valid_cursor)
    completion_expression: (&raw const reovim_expression_host).cast(),
    completion_type_context: crate::completion::user_context::usercmd_retired::cmdcomplete_str_to_type,
    completion_type_error,
    completion_menu_context: crate::menu::retired::set_context_in_menu_cmd, // reovim_completion_menu_context
    completion_runtime_context: set_context_in_runtime_cmd, // reovim_completion_runtime_context
    completion_sign_type: 34, // EXPAND_SIGN
    completion_original_line: crate::completion::retired::reovim_completion_original_line,
    script_getline: 168, // offsetof(exarg_T,ea_getline)
    script_skip: 72, // offsetof(exarg_T,skip)
    cmdline_trigger_key: CMDLINE_TRIGGER_KEY.as_ptr(),
    cmdline_remap_none: -1, // REMAP_NONE
    buffer_equal_program: 10832, // offsetof(buf_T,b_p_ep)
    buffer_find_function: 10352, // offsetof(buf_T,b_p_ffu)
    equal_program_global: (&raw mut p_ep).cast_const(),
    find_function_global: (&raw mut p_ffu).cast_const(),
    option_guard_indices: OPTION_GUARD_INDICES.as_ptr(),
    option_fold_fields: OPTION_FOLD_FIELDS.as_ptr(),
    buffer_copy_operations: reovim_buffer_option_operations,
    buffer_copy_callback: reovim_buffer_option_callback,
    buffer_context_bytes: 2208, // sizeof(((buf_T *)0)->b_p_script_ctx)
    buffer_encoding: 10400, // offsetof(buf_T,b_p_fenc)
    buffer_hidden: 10144, // offsetof(buf_T,b_p_bh)
    fileformat_global: (&raw mut p_ff).cast_const(),
    buffer_swap_context: 9744, // offsetof(buf_T,b_p_script_ctx[kBufOptSwapfile])
    buffer_swap_flags: (&raw mut cmdmod).cast(), // &cmdmod.cmod_flags
    buffer_no_swap: 8192, // CMOD_NOSWAPFILE
    buffer_tabstop_global: (&raw mut p_ts).cast_const(),
    buffer_tabstop_value: 10696, // offsetof(buf_T,b_p_ts)
    variable_tabstops_global: (&raw mut p_vts).cast_const(),
    modifiable_global: (&raw mut p_ma).cast_const(),
    buffer_help_contexts: BUFFER_HELP_CONTEXTS.as_ptr(),
    buffer_help_indices: BUFFER_HELP_INDICES.as_ptr(),
    buffer_keyword_option: 10448, // offsetof(buf_T,b_p_isk)
    command_state_offsets: crate::completion::ex_getln_retired::c_reovim_command_state_fields,
    command_normal_busy: (&raw mut ex_normal_busy).cast_const(),
    command_typeahead_length: ((&raw const typebuf).cast_mut()).wrapping_add(24).cast(), // &typebuf.tb_len
    command_redirect_off: &raw mut redir_off,
    command_quit_more: &raw mut quit_more,
    command_did_error: &raw mut did_emsg,
    command_wild_key: -27901, // K_WILD
    command_mouse_release_keys: COMMAND_MOUSE_RELEASE_KEYS.as_ptr(),
    command_cursor_event: 40, // EVENT_CURSORMOVEDC
    command_changed_event: 25, // EVENT_CMDLINECHANGED
    command_preview_option: &raw const p_icm,
    command_evaluator: (&raw const reovim_evaluator_host).cast(),
    command_error_highlight: 6, // HLF_E
    preview_undo_fields: crate::completion::ex_getln_retired::c_reovim_preview_undo_fields,
    cmdline_show_event: ui_call_cmdline_show,
    cmdline_word_character: vim_iswordc,
    cmdline_history_layout: CMDLINE_HISTORY_LAYOUT.as_ptr(),
    cmdline_history_keys: CMDLINE_HISTORY_KEYS.as_ptr(),
    cmdline_no_mapping: &raw mut no_mapping,
    cmdline_allow_keys: &raw mut allow_keys,
    cmdline_aborting: aborting,
    cmdline_error_displayed: &raw mut emsg_on_display,
    cmdline_delete_keys: CMDLINE_DELETE_KEYS.as_ptr(),
    cmdline_word_class: crate::value::mbyte::retired::mb_get_class,
    completion_command_context: 1, // EXPAND_COMMANDS
    completion_presearch_offset: 380, // offsetof(expand_T,xp_pre_incsearch_pos)
    completion_original_slot: crate::completion::retired::reovim_completion_original_slot,
    completion_external_wildmenu,
    cmdpreview_buffer_number: crate::completion::ex_getln_retired::c_reovim_cmdpreview_buffer_number,
    cmdpreview_buffer_handle: 0, // offsetof(buf_T,handle)
    cmdpreview_textwidth: 10704, // offsetof(buf_T,b_p_tw)
    cmdpreview_height: &raw const p_cwh,
    cmdpreview_fold_enabled: 856, // offsetof(win_T,w_p_fen)
    cmdpreview_enter_flags: 24, // 0x18
    cmdpreview_goto_buffer: 0, // DOBUF_GOTO
    cmdpreview_first_buffer: 1, // DOBUF_FIRST
    cmdpreview_state_layout: crate::completion::ex_getln_retired::c_reovim_cmdpreview_state_layout,
    cmdpreview_modifiers: (&raw mut cmdmod).cast(),
    cmdpreview_no_swap: 8192, // CMOD_NOSWAPFILE
    cmdpreview_namespace: crate::completion::ex_getln_retired::c_reovim_cmdpreview_namespace,
    cmdpreview_undo_forget: u_undo_and_forget,
    cmdpreview_undo_next: 0, // offsetof(u_header_T,uh_next.ptr)
    cmdpreview_execute: execute_cmd, // reovim_cmdpreview_execute
    cmdpreview_undo_modifiers: undo_cmdmod, // reovim_cmdpreview_undo_modifiers
    cmdpreview_dispatch_layout: crate::completion::ex_getln_retired::c_reovim_cmdpreview_dispatch_layout,
    cmdpreview_errors_off: &raw mut emsg_off,
    cmdpreview_errors_silent: (&raw mut emsg_silent).cast(),
    cmdpreview_option_index: 144, // kOptInccommand
    cmdpreview_namespace_slot: crate::completion::ex_getln_retired::c_reovim_cmdpreview_namespace_slot,
    cmdpreview_preview_flag: 134217728, // EX_PREVIEW
    cmdpreview_range_flag: 1, // EX_RANGE
    cmdline_structure_size: 184, // sizeof(CmdlineInfo)
    cmdline_prompt_sequence: crate::completion::ex_getln_retired::c_reovim_cmdline_prompt_sequence,
    cmdline_block: crate::completion::ex_getln_retired::c_reovim_cmdline_block,
    cmdline_block_append_event: ui_call_cmdline_block_append,
    cmdline_block_show_event: ui_call_cmdline_block_show,
    cmdline_expression_parser_init,
    cmdline_expression_parse: viml_pexpr_parse, // reovim_cmdline_expression_parse
    cmdline_expression_ast_free: viml_pexpr_free_ast,
    cmdline_expression_parser_destroy: viml_parser_destroy, // reovim_cmdline_expression_parser_destroy
    cmdline_colored_vector: 16, // offsetof(ColoredCmdline,colors)
    cmdline_expression_flags: 2, // kExprFlagsDisallowEOC
    cmdline_color_interrupted: crate::completion::ex_getln_retired::c_reovim_cmdline_color_interrupted,
    cmdline_color_cache_prompt: 0, // offsetof(ColoredCmdline,prompt_id)
    cmdline_color_cache_text: 8, // offsetof(ColoredCmdline,cmdbuff)
    cmdline_color_utf8_lengths: (&raw const crate::value::mbyte::retired::utf8len_tab_zero).cast(),
    cmdline_color_error,
    cmdline_last_pattern: last_search_pattern,
    cmdline_last_pattern_length: last_search_pattern_len,
    cmdline_error_beep,
    completion_argument_flags: COMPLETION_ARGUMENT_FLAGS.as_ptr(),
    completion_argument_commands: COMPLETION_ARGUMENT_COMMANDS.as_ptr(),
    completion_ex_argument_flags: 68, // offsetof(exarg_T,argt)
    completion_command_flags: excmd_get_argt,
    completion_skip_command_arg: skip_cmd_arg,
    completion_status: (&raw const crate::statusline::retired::reovim_status_host).cast(),
    completion_max_character_bytes: 21, // MB_MAXBYTES
    completion_message_grid_view: (&raw mut msg_grid_adj).cast(),
    completion_default_grid_view: (&raw mut default_gridview).cast(),
    completion_selected_highlight: 27, // HLF_WM
    cmdline_register_executing: (&raw mut exec_from_reg).cast_const(),
    cmdline_parse_completion: crate::completion::user_context::usercmd_retired::parse_compl_arg,
    cmdline_echo_highlight: get_echo_hl_id,
    cmdline_message_didout: &raw mut msg_didout,
    cmdline_input_options_error: c"E5050: {opts} must be the only argument".as_ptr().cast(),
    completion_scripts: (&raw mut script_items).cast_const(),
    completion_script_name_offset: 8, // offsetof(scriptitem_T,sn_name)
    completion_context_rules: COMPLETION_CONTEXT_RULES.as_ptr(),
    completion_context_rule_count: 557, // CMD_SIZE
    completion_context_user_commands: COMPLETION_CONTEXT_USER_COMMANDS.as_ptr(),
    completion_tagfile_flag: 2, // kOptWopFlagTagfile
    completion_autocmd_context: set_context_in_autocmd, // reovim_completion_autocmd_context
    completion_user_context: crate::completion::user_context::usercmd_retired::set_context_in_user_cmd, // reovim_completion_user_context
    completion_user_argument_context: crate::completion::user_context::usercmd_retired::set_context_in_user_cmdarg, // reovim_completion_user_argument_context
    completion_profile_context: crate::profile_retired::set_context_in_profile_cmd, // reovim_completion_profile_context
    cmdline_execute_keys: CMDLINE_EXECUTE_KEYS.as_ptr(),
    cmdline_execute_layout: crate::completion::ex_getln_retired::c_reovim_cmdline_execute_layout,
    cmdline_key_stuffed: &raw const KeyStuffed,
    cmdline_global_busy: (&raw mut global_busy).cast_const(),
    cmdline_popup_finish: (&raw mut pum_want).wrapping_add(9).cast(), // &pum_want.finish
    cmdline_execute_command: crate::completion::ex_getln_retired::c_reovim_cmdline_execute_command,
    cmdline_leave_pre: crate::completion::ex_getln_retired::c_reovim_cmdline_leave_pre,
    cmdline_abbreviation_offset: 256, // ABBR_OFF
    cmdline_escape_option: 120, // CPO_ESC
    cmdline_rtl: &raw const cmdmsg_rl,
    cmdline_key_rules: CMDLINE_KEY_RULES.as_ptr(),
    cmdline_key_rule_count: 70, // ARRAY_SIZE(reovim_cmdline_key_rules)
    cmdline_modifier_mask: &raw mut mod_mask,
    cmdline_clipboard_provider,
    cmdline_literal: crate::input::edit::retired::entry_get_literal,
    cmdline_composing_first: crate::value::mbyte::retired::utf_iscomposing_first,
    cmdline_allow_reverse: (&raw mut p_ari).cast_const(),
    cmdline_enter_layout: crate::completion::ex_getln_retired::c_reovim_cmdline_enter_layout,
    cmdline_recursion_error: c"E169: Command too recursive".as_ptr().cast(),
    cmdline_text_start: sb_text_start_cmdline,
    cmdline_enter_constants: CMDLINE_ENTER_CONSTANTS.as_ptr(),
    cmdline_enter_event: 26, // EVENT_CMDLINEENTER
    cmdline_leave_event: 27, // EVENT_CMDLINELEAVE
    cmdline_state_enter: crate::completion::ex_getln_retired::c_reovim_cmdline_state_enter,
    cmdline_last_command: &raw mut new_last_cmdline,
    cmdline_tabline: (&raw const p_tal).cast(),
    cmdline_shell_backslashes: false, // reovim_cmdline_shell_backslashes
    cmdwin_height: &raw const p_cwh,
    cmdwin_constants: CMDWIN_CONSTANTS.as_ptr(),
    cmdwin_trigger_event: crate::completion::ex_getln_retired::c_reovim_cmdwin_trigger_event,
    cmdline_no_script_id: -6, // SID_NONE
    table: (&raw const reovim_option_lifecycle_host).cast(),
});

#[unsafe(export_name = "reovim_option_string_host")]
pub static REOVIM_OPTION_STRING_HOST: SyncWrap<StringHost> = SyncWrap(StringHost {
    base: &raw const REOVIM_OPTION_HOST.0,
    fileformats: (&raw mut opt_ff_values).cast_const(),
    fileformat_count: 4, // ARRAY_SIZE(opt_ff_values)
    hidden_values: (&raw mut opt_bh_values).cast_const(),
    hidden_offset: 10144,     // offsetof(buf_T,b_p_bh)
    colorcolumn_offset: 1056, // offsetof(win_T,w_p_cc)
    slash_values: ptr::null(),
    slash_global: ptr::null_mut(),
    slash_offset: 0,
    short_flags: (&raw mut SHM_ALL).cast(),
    icon_flag: 1,  // STL_IN_ICON
    title_flag: 2, // STL_IN_TITLE
    diff_changed: diffopt_changed,
    compile_cap: reovim_spell_compile_cap_direct,
    encoding_getter: crate::value::mbyte::retired::get_encoding_name,
    highlight_getter: crate::highlight_group::retired::get_highlight_name,
    event_getter: get_eventignore_name,
    event_global: (&raw mut p_ei).cast(),
});
