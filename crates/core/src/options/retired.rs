#![allow(dead_code)]
//! Retired `optionstr.c` (REOVIM_RUST_CORE): its C entry points (the `did_set_*`,
//! `expand_set_*` option callbacks the generated option table names, plus the string-option
//! helpers other C files call), its file-scope state and tables, the former `static` host
//! helpers, and the `reovim_option_host` / `reovim_option_string_host` tables. Every entry
//! point calls the Rust implementation with the host table the C wrapper passed. Offsets,
//! enum values and sizes are the values the C initializers evaluated to;
//! `tests/options_retired_optionstr_verify.py` checks them against the original C
//! expressions.
#![allow(non_upper_case_globals, non_snake_case)]
use super::*;
use crate::completion::{CommandContextRule, CommandKeyRule};
use crate::decoration_provider::SyncWrap;
pub(crate) use crate::grapheme::utf8proc_grapheme_break_stateful;
use crate::message::FormatArg::{self, Signed, Str};
use crate::message::{semsg_fmt, smsg_fmt};
use crate::script::api_object::{ApiArray, ApiData, ApiError, ApiObject, ApiString};

// The C globals and functions the tables and helpers name. Other modules declare some of
// them with other pointee types.
use crate::highlight_group::retired::reovim_highlight_group_host;
use crate::keycodes::retired::reovim_key_host;
pub(crate) use crate::options::option_retired::p_vfile;
use crate::runtime::retired::exestack;
use crate::runtime::retired::script_items;
use crate::screen::retired::reovim_screen_host;
use crate::search::patterns::retired::reovim_search_host;
use crate::startup::globals_retired::IObuff;
use crate::startup::globals_retired::KeyStuffed;
use crate::startup::globals_retired::KeyTyped;
use crate::startup::globals_retired::NameBuff;
pub(crate) use crate::startup::globals_retired::Rows;
use crate::startup::globals_retired::State;
pub(crate) use crate::startup::globals_retired::VIsual_active;
use crate::startup::globals_retired::allbuf_lock;
use crate::startup::globals_retired::allow_keys;
pub(crate) use crate::startup::globals_retired::bkc_flags;
use crate::startup::globals_retired::breakat_flags;
pub(crate) use crate::startup::globals_retired::cia_flags;
use crate::startup::globals_retired::cmd_silent;
use crate::startup::globals_retired::cmdline_star;
use crate::startup::globals_retired::cmdline_was_last_drawn;
pub(crate) use crate::startup::globals_retired::cmdmod;
use crate::startup::globals_retired::cmdmsg_rl;
use crate::startup::globals_retired::cmdpreview;
use crate::startup::globals_retired::cmdwin_level;
use crate::startup::globals_retired::cmdwin_type;
pub(crate) use crate::startup::globals_retired::cot_flags;
use crate::startup::globals_retired::current_sctx;
use crate::startup::globals_retired::default_gridview;
use crate::startup::globals_retired::did_emsg;
pub(crate) use crate::startup::globals_retired::didset_vim;
pub(crate) use crate::startup::globals_retired::didset_vimruntime;
use crate::startup::globals_retired::empty_string_option;
use crate::startup::globals_retired::emsg_off;
use crate::startup::globals_retired::emsg_on_display;
use crate::startup::globals_retired::emsg_silent;
pub(crate) use crate::startup::globals_retired::escape_chars;
use crate::startup::globals_retired::ex_normal_busy;
use crate::startup::globals_retired::exec_from_reg;
use crate::startup::globals_retired::exmode_active;
use crate::startup::globals_retired::global_busy;
use crate::startup::globals_retired::got_int;
use crate::startup::globals_retired::highlight_match;
pub(crate) use crate::startup::globals_retired::info_message;
use crate::startup::globals_retired::km_startsel;
pub(crate) use crate::startup::globals_retired::km_stopsel;
use crate::startup::globals_retired::lines_left;
use crate::startup::globals_retired::magic_overruled;
use crate::startup::globals_retired::mod_mask;
use crate::startup::globals_retired::msg_didany;
use crate::startup::globals_retired::msg_didout;
use crate::startup::globals_retired::msg_grid_adj;
use crate::startup::globals_retired::msg_no_more;
use crate::startup::globals_retired::msg_silent;
pub(crate) use crate::startup::globals_retired::need_maketitle;
use crate::startup::globals_retired::new_last_cmdline;
use crate::startup::globals_retired::no_abbr;
use crate::startup::globals_retired::no_hlsearch;
use crate::startup::globals_retired::no_mapping;
pub(crate) use crate::startup::globals_retired::opt_bkc_values;
pub(crate) use crate::startup::globals_retired::opt_bt_values;
pub(crate) use crate::startup::globals_retired::opt_cot_values;
pub(crate) use crate::startup::globals_retired::opt_dip_algorithm_values;
pub(crate) use crate::startup::globals_retired::opt_dip_inline_values;
pub(crate) use crate::startup::globals_retired::opt_scl_values;
pub(crate) use crate::startup::globals_retired::opt_spo_values;
pub(crate) use crate::startup::globals_retired::opt_ssop_values;
pub(crate) use crate::startup::globals_retired::opt_tc_values;
pub(crate) use crate::startup::globals_retired::opt_ve_values;
use crate::startup::globals_retired::p_ari;
use crate::startup::globals_retired::p_arshape;
use crate::startup::globals_retired::p_bdir;
pub(crate) use crate::startup::globals_retired::p_bex;
pub(crate) use crate::startup::globals_retired::p_bg;
pub(crate) use crate::startup::globals_retired::p_bin;
pub(crate) use crate::startup::globals_retired::p_bkc;
pub(crate) use crate::startup::globals_retired::p_breakat;
pub(crate) use crate::startup::globals_retired::p_bs;
use crate::startup::globals_retired::p_cdpath;
pub(crate) use crate::startup::globals_retired::p_cedit;
pub(crate) use crate::startup::globals_retired::p_chi;
pub(crate) use crate::startup::globals_retired::p_cia;
pub(crate) use crate::startup::globals_retired::p_columns;
pub(crate) use crate::startup::globals_retired::p_cot;
use crate::startup::globals_retired::p_cwh;
pub(crate) use crate::startup::globals_retired::p_deco;
use crate::startup::globals_retired::p_dir;
pub(crate) use crate::startup::globals_retired::p_ea;
pub(crate) use crate::startup::globals_retired::p_enc;
pub(crate) use crate::startup::globals_retired::p_ep;
pub(crate) use crate::startup::globals_retired::p_fcs;
pub(crate) use crate::startup::globals_retired::p_fenc;
pub(crate) use crate::startup::globals_retired::p_ff;
use crate::startup::globals_retired::p_ffs;
pub(crate) use crate::startup::globals_retired::p_ffu;
use crate::startup::globals_retired::p_fic;
pub(crate) use crate::startup::globals_retired::p_flp;
use crate::startup::globals_retired::p_ft;
pub(crate) use crate::startup::globals_retired::p_hh;
pub(crate) use crate::startup::globals_retired::p_hlg;
pub(crate) use crate::startup::globals_retired::p_hls;
use crate::startup::globals_retired::p_ic;
use crate::startup::globals_retired::p_icm;
use crate::startup::globals_retired::p_iminsert;
use crate::startup::globals_retired::p_imsearch;
use crate::startup::globals_retired::p_is;
pub(crate) use crate::startup::globals_retired::p_isk;
use crate::startup::globals_retired::p_keymap;
pub(crate) use crate::startup::globals_retired::p_km;
pub(crate) use crate::startup::globals_retired::p_kp;
pub(crate) use crate::startup::globals_retired::p_lcs;
pub(crate) use crate::startup::globals_retired::p_lines;
pub(crate) use crate::startup::globals_retired::p_ma;
pub(crate) use crate::startup::globals_retired::p_magic;
pub(crate) use crate::startup::globals_retired::p_mle;
pub(crate) use crate::startup::globals_retired::p_mouse;
pub(crate) use crate::startup::globals_retired::p_mousescroll;
pub(crate) use crate::startup::globals_retired::p_mousescroll_hor;
pub(crate) use crate::startup::globals_retired::p_mousescroll_vert;
use crate::startup::globals_retired::p_paste;
pub(crate) use crate::startup::globals_retired::p_path;
pub(crate) use crate::startup::globals_retired::p_pm;
use crate::startup::globals_retired::p_pp;
use crate::startup::globals_retired::p_pumborder;
use crate::startup::globals_retired::p_ri;
use crate::startup::globals_retired::p_rtp;
use crate::startup::globals_retired::p_ru;
pub(crate) use crate::startup::globals_retired::p_ruf;
pub(crate) use crate::startup::globals_retired::p_sbr;
use crate::startup::globals_retired::p_scs;
pub(crate) use crate::startup::globals_retired::p_shada;
pub(crate) use crate::startup::globals_retired::p_shm;
pub(crate) use crate::startup::globals_retired::p_sj;
use crate::startup::globals_retired::p_sm;
use crate::startup::globals_retired::p_so;
pub(crate) use crate::startup::globals_retired::p_sps;
use crate::startup::globals_retired::p_sta;
use crate::startup::globals_retired::p_syn;
pub(crate) use crate::startup::globals_retired::p_tags;
use crate::startup::globals_retired::p_tal;
use crate::startup::globals_retired::p_tbidi;
pub(crate) use crate::startup::globals_retired::p_tc;
pub(crate) use crate::startup::globals_retired::p_titlelen;
pub(crate) use crate::startup::globals_retired::p_ts;
pub(crate) use crate::startup::globals_retired::p_uc;
pub(crate) use crate::startup::globals_retired::p_udf;
pub(crate) use crate::startup::globals_retired::p_ul;
use crate::startup::globals_retired::p_vdir;
pub(crate) use crate::startup::globals_retired::p_ve;
pub(crate) use crate::startup::globals_retired::p_verbose;
pub(crate) use crate::startup::globals_retired::p_vts;
use crate::startup::globals_retired::p_wbr;
use crate::startup::globals_retired::p_wc;
use crate::startup::globals_retired::p_wcm;
pub(crate) use crate::startup::globals_retired::p_wh;
use crate::startup::globals_retired::p_wic;
use crate::startup::globals_retired::p_wim;
use crate::startup::globals_retired::p_winborder;
pub(crate) use crate::startup::globals_retired::p_window;
pub(crate) use crate::startup::globals_retired::p_wiw;
pub(crate) use crate::startup::globals_retired::p_wmh;
use crate::startup::globals_retired::p_wmnu;
pub(crate) use crate::startup::globals_retired::p_wmw;
use crate::startup::globals_retired::pum_want;
use crate::startup::globals_retired::quit_more;
pub(crate) use crate::startup::globals_retired::readonlymode;
use crate::startup::globals_retired::redir_off;
use crate::startup::globals_retired::redraw_tabline;
use crate::startup::globals_retired::redrawing_cmdline;
pub(crate) use crate::startup::globals_retired::ru_wid;
pub(crate) use crate::startup::globals_retired::sandbox;
use crate::startup::globals_retired::save_p_ls;
use crate::startup::globals_retired::save_p_wmh;
use crate::startup::globals_retired::search_last_line;
use crate::startup::globals_retired::search_match_endcol;
use crate::startup::globals_retired::search_match_lines;
pub(crate) use crate::startup::globals_retired::secure;
pub(crate) use crate::startup::globals_retired::silent_mode;
use crate::startup::globals_retired::skip_redraw;
pub(crate) use crate::startup::globals_retired::spo_flags;
pub(crate) use crate::startup::globals_retired::ssop_flags;
pub(crate) use crate::startup::globals_retired::starting;
pub(crate) use crate::startup::globals_retired::stl_syntax;
pub(crate) use crate::startup::globals_retired::t_colors;
pub(crate) use crate::startup::globals_retired::tc_flags;
use crate::startup::globals_retired::textlock;
use crate::startup::globals_retired::typebuf;
pub(crate) use crate::startup::globals_retired::updating_screen;
pub(crate) use crate::startup::globals_retired::ve_flags;
use crate::startup::globals_retired::wild_menu_showing;
use crate::startup::globals_retired::wim_flags;
use crate::startup::globals_retired::wop_flags;
use crate::syntax::reovim_syntax_host;
use crate::value::expression::evaluator::retired::hosts::reovim_expression_host;
use crate::value::expression::evaluator::vars::retired::reovim_evaluator_host;
use crate::value::mbyte::retired::reovim_mbyte_host;
use crate::value::window::eval_retired::REOVIM_WINDOW_HOST;
pub(crate) unsafe extern "C" fn last_set_msg(a0: OptionContext) {
    unsafe {
        crate::value::expression::evaluator::retired::last_set_msg(core::mem::transmute::<
            OptionContext,
            crate::value::expression::evaluator::parser::ScriptContext,
        >(a0))
    }
}
unsafe extern "C-unwind" fn nlua_exec(
    text: ApiString,
    chunkname: *const u8,
    args: ApiArray,
    mode: i32,
    arena: *mut c_void,
    error: *mut ApiError,
) -> ApiObject {
    unsafe {
        crate::lua::converter::executor::retired::nlua_exec(
            text,
            chunkname,
            args,
            mode,
            arena.cast(),
            error.cast(),
        )
    }
}
pub(crate) unsafe extern "C" fn pum_display(
    a0: *mut PopupItem,
    a1: i32,
    a2: i32,
    a3: bool,
    a4: i32,
) {
    unsafe { crate::popupmenu::retired::pum_display(a0.cast(), a1, a2, a3, a4) }
}
pub(crate) unsafe extern "C" fn sb_text_start_cmdline() {
    unsafe {
        crate::message::reovim_sb_text_start_cmdline(
            &raw const crate::decoration_provider::reovim_message_core_host,
        );
    }
}
pub(crate) use crate::popupmenu::retired::pum_redraw;
pub(super) use crate::spell::incoming::reovim_spell_compile_cap_direct;
pub(crate) unsafe extern "C" fn viml_pexpr_free_ast(a0: crate::completion::CommandExprAst) {
    unsafe {
        crate::viml::expressions::retired::viml_pexpr_free_ast(core::mem::transmute::<
            crate::completion::CommandExprAst,
            crate::viml::expressions::Ast,
        >(a0))
    }
}
pub(crate) unsafe extern "C" fn viml_pexpr_parse(
    a0: *mut c_void,
    a1: i32,
) -> crate::completion::CommandExprAst {
    unsafe {
        core::mem::transmute::<crate::viml::expressions::Ast, crate::completion::CommandExprAst>(
            crate::viml::expressions::retired::viml_pexpr_parse(a0.cast(), a1),
        )
    }
}
pub(crate) unsafe extern "C" fn set_context_in_autocmd(
    a0: *mut c_void,
    a1: *mut u8,
    a2: bool,
) -> *mut u8 {
    unsafe { crate::autocmd::retired::set_context_in_autocmd(a0, a1, a2) }
}
pub(crate) unsafe extern "C" fn xmalloc(a0: usize) -> *mut u8 {
    unsafe { crate::allocation::xmalloc(a0).cast() }
}
pub(crate) unsafe extern "C" fn last_search_pattern() -> *mut u8 {
    unsafe { crate::search::patterns::retired::entry_last_search_pattern() }
}
pub(crate) unsafe extern "C" fn last_search_pattern_len() -> usize {
    unsafe { crate::search::patterns::retired::entry_last_search_pattern_len() }
}
pub(crate) unsafe extern "C" fn backslash_halve_save(a0: *const u8) -> *mut u8 {
    unsafe { crate::value::expression::text::retired::entry_backslash_halve_save(a0) }
}
pub(crate) unsafe extern "C" fn call_func_retlist(
    a0: *const u8,
    a1: i32,
    a2: *mut crate::value::Value,
) -> *mut c_void {
    unsafe {
        crate::value::expression::evaluator::retired::call_func_retlist(a0.cast(), a1, a2.cast())
    }
}
pub(crate) unsafe extern "C" fn call_func_retstr(
    a0: *const u8,
    a1: i32,
    a2: *mut crate::value::Value,
) -> *mut c_void {
    unsafe {
        crate::value::expression::evaluator::retired::call_func_retstr(a0.cast(), a1, a2.cast())
    }
}
pub(crate) unsafe extern "C" fn check_ei(a0: *mut u8) -> i32 {
    unsafe { crate::autocmd::retired::check_ei(a0) }
}
pub(crate) unsafe extern "C" fn do_filetype_autocmd(a0: *mut c_void, a1: bool) -> bool {
    unsafe { crate::autocmd::retired::do_filetype_autocmd(a0, a1) }
}
unsafe extern "C" fn eval_expr(a0: *mut u8, a1: *mut c_void) -> *mut crate::value::Value {
    unsafe { crate::value::expression::evaluator::retired::eval_expr(a0.cast(), a1).cast() }
}
unsafe extern "C" fn eval_has_provider(a0: *const u8, a1: bool) -> bool {
    unsafe { crate::value::expression::evaluator::retired::eval_has_provider(a0.cast(), a1) }
}
pub(crate) unsafe extern "C" fn expand_wildcards_eval(
    a0: *mut *mut u8,
    a1: *mut i32,
    a2: *mut *mut *mut u8,
    a3: i32,
) -> i32 {
    unsafe { crate::paths::retired::entry_expand_wildcards_eval(a0, a1, a2, a3) }
}
pub(crate) unsafe extern "C" fn get_echo_hl_id() -> i32 {
    unsafe { crate::value::expression::evaluator::retired::get_echo_hl_id() }
}
pub(crate) use crate::terminal::retired::c_on_scrollback_option_changed as on_scrollback_option_changed;
pub(crate) unsafe extern "C" fn ptr2cells(a0: *const u8) -> i32 {
    unsafe { crate::value::expression::text::retired::entry_ptr2cells(a0) }
}
pub(crate) unsafe extern "C" fn rem_backslash(a0: *const u8) -> bool {
    unsafe { crate::value::expression::text::retired::entry_rem_backslash(a0) }
}
pub(crate) unsafe extern "C" fn set_context_for_expression(
    a0: *mut c_void,
    a1: *const u8,
    a2: i32,
) {
    unsafe {
        crate::value::expression::evaluator::retired::set_context_for_expression(
            a0,
            a1.cast_mut().cast(),
            a2,
        )
    }
}
pub(crate) use crate::terminal::retired::c_terminal_notify_theme as terminal_notify_theme;
pub(crate) unsafe extern "C" fn transchar(a0: i32) -> *mut u8 {
    unsafe { crate::value::expression::text::retired::entry_transchar(a0) }
}
pub(crate) unsafe extern "C" fn u_undo_and_forget(a0: i32, a1: bool) -> bool {
    unsafe { crate::storage::undo::retired::entry_u_undo_and_forget(a0, a1) }
}
pub(crate) unsafe extern "C" fn vim_isprintc(a0: i32) -> bool {
    unsafe { crate::value::expression::text::retired::entry_vim_isprintc(a0) }
}
pub(crate) unsafe extern "C" fn vim_iswordc(a0: i32) -> bool {
    unsafe { crate::value::expression::text::retired::entry_vim_iswordc(a0) }
}
pub(crate) unsafe extern "C" fn vim_strsize(a0: *const u8) -> i32 {
    unsafe { crate::value::expression::text::retired::entry_vim_strsize(a0) }
}
pub(crate) unsafe extern "C" fn aborting() -> bool {
    unsafe { crate::ex_eval::retired::c_aborting() }
}
pub(crate) use crate::command::help::retired::cleanup_help_tags;
pub(crate) use crate::diff::retired::diff_buf_adjust;
pub(crate) use crate::diff::retired::diffanchors_changed;
pub(crate) use crate::options::option_retired::c_csh_like_shell as csh_like_shell;
pub(crate) unsafe extern "C" fn excmd_get_argt(a0: i32) -> u32 {
    unsafe { crate::command::ex_docmd_retired::excmd_get_argt(a0) }
}
pub(crate) unsafe extern "C" fn excmd_get_cmdidx(a0: *const u8, a1: usize) -> i32 {
    unsafe { crate::command::ex_docmd_retired::excmd_get_cmdidx(a0, a1) }
}
pub(crate) unsafe extern "C" fn execute_cmd(a0: *mut c_void, a1: *mut c_void, a2: bool) -> i32 {
    unsafe { crate::command::ex_docmd_retired::execute_cmd(a0.cast(), a1, a2) }
}
pub(crate) unsafe extern "C" fn expand_argopt(
    a0: *mut u8,
    a1: *mut c_void,
    a2: *mut crate::regex::Match,
    a3: *mut *mut *mut u8,
    a4: *mut i32,
) -> i32 {
    unsafe { crate::command::ex_docmd_retired::expand_argopt(a0, a1, a2.cast(), a3, a4) }
}
pub(crate) unsafe extern "C" fn expand_env_save_opt(a0: *mut u8, a1: bool) -> *mut u8 {
    unsafe { crate::environment::expand::expand_env_save_opt_c(a0.cast_const().cast(), a1) }
}
pub(crate) unsafe extern "C" fn expand_findfunc(
    a0: *mut u8,
    a1: *mut *mut *mut u8,
    a2: *mut i32,
) -> i32 {
    unsafe { crate::command::ex_docmd_retired::expand_findfunc(a0, a1, a2) }
}
pub(crate) use crate::runtime::retired::c_expand_runtime_cmd as expand_runtime_cmd;
pub(crate) unsafe extern "C" fn expand_tags(
    a0: bool,
    a1: *mut u8,
    a2: *mut i32,
    a3: *mut *mut *mut u8,
) -> i32 {
    unsafe { crate::tag::retired::expand_tags(a0, a1, a2, a3) }
}
pub(crate) use crate::runtime::retired::c_expand_packadd_dir as ExpandPackAddDir;
pub(crate) use crate::runtime::retired::c_expand_rt_dir as ExpandRTDir;
pub(crate) unsafe extern "C" fn find_help_tags(
    a0: *const u8,
    a1: *mut i32,
    a2: *mut *mut *mut u8,
    a3: bool,
) -> i32 {
    unsafe { crate::command::help::retired::find_help_tags(a0, a1, a2, a3) }
}
pub(crate) use crate::options::option_retired::c_find_option_len as find_option_len;
pub(crate) use crate::options::option_retired::c_get_option as get_option;
pub(crate) use crate::shada::retired::c_get_shada_parameter as get_shada_parameter;
pub(crate) unsafe extern "C" fn match_user(a0: *mut u8) -> i32 {
    unsafe { crate::environment::users::entry_match_user(a0.cast_const().cast()) }
}
pub(crate) use crate::options::option_retired::c_reovim_buffer_option_callback as reovim_buffer_option_callback;
pub(crate) use crate::options::option_retired::c_reovim_buffer_option_operations as reovim_buffer_option_operations;
pub(crate) use crate::options::option_retired::c_reovim_dependent_option_fields as reovim_dependent_option_fields;
pub(crate) use crate::options::option_retired::c_reovim_dependent_option_indices as reovim_dependent_option_indices;
pub(crate) use crate::options::option_retired::c_reovim_option_completion_state as reovim_option_completion_state;
pub(crate) use crate::options::option_retired::c_reovim_option_terminal_name as reovim_option_terminal_name;
pub(crate) use crate::options::option_retired::c_reovim_paste_strings as reovim_paste_strings;
pub(crate) use crate::runtime::retired::c_set_context_in_runtime_cmd as set_context_in_runtime_cmd;
pub(crate) unsafe extern "C" fn skip_cmd_arg(a0: *mut u8, a1: bool) -> *mut u8 {
    unsafe { crate::command::ex_docmd_retired::skip_cmd_arg(a0, a1) }
}
use crate::runtime::retired::c_source_runtime_vim_lua as source_runtime_vim_lua;
pub(crate) use crate::ui::retired::ui_call_cmdline_block_append;
pub(crate) use crate::ui::retired::ui_call_cmdline_block_show;
pub(crate) use crate::ui::retired::ui_call_cmdline_show;
pub(crate) unsafe extern "C" fn undo_cmdmod(a0: *mut c_void) {
    unsafe { crate::command::ex_docmd_retired::undo_cmdmod(a0.cast()) }
}
pub(crate) use crate::environment::access::reovim_vim_unsetenv_ext as vim_unsetenv_ext;
pub(crate) use crate::environment::runtime::reovim_vim_getenv as vim_getenv;
pub(crate) unsafe extern "C" fn viml_parser_destroy(a0: *mut c_void) {
    unsafe { crate::viml::retired::viml_parser_destroy(a0.cast()) }
}

// `path.c`'s retired entry point is declared `C-unwind` by the other Rust users.
pub(crate) unsafe extern "C-unwind" fn expand_wildcards(
    a0: i32,
    a1: *mut *mut u8,
    a2: *mut i32,
    a3: *mut *mut *mut u8,
    a4: i32,
) -> i32 {
    unsafe { crate::paths::retired::entry_expand_wildcards(a0, a1, a2, a3, a4) }
}
fn option_host() -> *const OptionHost {
    &raw const REOVIM_OPTION_HOST.0
}

// File-scope state of the retired file.

/// `static char *set_opt_callback_orig_option = NULL;`
pub(crate) static mut set_opt_callback_orig_option: *mut u8 = ptr::null_mut();
/// `static char *((*set_opt_callback_func)(expand_T *, int));`
pub(crate) static mut set_opt_callback_func: Option<OptionGetter> = None;
/// `static bool expand_eiw = false;`
pub(crate) static mut expand_eiw: bool = false;
/// `static int reovim_option_syntax_recursion;`
pub(crate) static mut reovim_option_syntax_recursion: i32 = 0;
/// `static char reovim_status_option_error[ERR_BUFLEN];`
pub(crate) static mut STATUS_OPTION_ERROR: [u8; STATUS_ERROR_CAPACITY] = [0; STATUS_ERROR_CAPACITY];
/// `static char reovim_option_set_value_error[IOSIZE], reovim_option_set_direct_error[IOSIZE],
/// reovim_option_set_tty_error[IOSIZE];`
pub(crate) static mut SET_VALUE_ERROR: [u8; 1025] = [0; 1025];
pub(crate) static mut SET_DIRECT_ERROR: [u8; 1025] = [0; 1025];
pub(crate) static mut SET_TTY_ERROR: [u8; 1025] = [0; 1025];
/// `static char SHM_ALL[]`: every 'shortmess' flag (the letters before the NUL are removed
/// flags that are ignored).
pub(super) static mut SHM_ALL: [u8; 23] = *b"rmlwaWtToOsAIcCqFSnfxi\x00";

// `chars_tab` tables of 'listchars' / 'fillchars' (`fcs_chars_T` / `lcs_chars_T` are arrays of
// `schar_T`).
pub(crate) static LCS_TAB: SyncWrap<[CharEntry; LIST_CHAR_TABLE_COUNT]> = SyncWrap([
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
/// `static lcs_chars_T lcs_chars;` Typed as `ListChars`: a `[u32; 20]` left the alignment
/// its pointer fields need to the linker's placement of the static.
// SAFETY: all-zero bytes are a valid `ListChars` (integers and null pointers).
pub(crate) static mut lcs_chars: crate::options::ListChars = unsafe { core::mem::zeroed() };
pub(crate) static FCS_TAB: SyncWrap<[CharEntry; FILL_CHAR_TABLE_COUNT]> = SyncWrap([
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
pub(crate) static mut fcs_chars: [u32; 21] = [0; 21];

/// `static int *const reovim_paste_globals[]`: &p_sm, &p_sta, &p_ru, &p_ri, &p_paste.
pub(crate) static PASTE_GLOBALS: SyncWrap<[*mut i32; 5]> = SyncWrap([
    (&raw mut p_sm).cast(),
    (&raw mut p_sta).cast(),
    (&raw mut p_ru).cast(),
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
const COMMAND_COUNT: usize = crate::EX_COMMAND_COUNT as usize;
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
pub(crate) static STRING_OPTION_INDICES: [i32; STRING_OPTION_COUNT] = [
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
pub(crate) static BUFFER_STRINGS_BEFORE_CINO: [usize; BUFFER_STRINGS_BEFORE_CINO_COUNT] = [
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
pub(crate) static BUFFER_STRINGS_AFTER_CINO: [usize; BUFFER_STRINGS_AFTER_CINO_COUNT] = [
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
pub(crate) static WINDOW_OPTION_STRING_FIELDS: [usize; WINDOW_STRING_COUNT] = [
    24, 40, 56, 80, 88, 112, 120, 128, 32, 336, 208, 256, 272, 240, 248, 312, 8, 360, 368, 376,
    152, 280, 264,
];
/// `reovim_fuzzy_blocked_contexts`: EXPAND_BOOL_SETTINGS, EXPAND_COLORS, EXPAND_COMPILER,
/// EXPAND_DIRECTORIES, EXPAND_DIRS_IN_CDPATH, EXPAND_FILES, EXPAND_FILES_IN_PATH,
/// EXPAND_FILETYPE, EXPAND_FILETYPECMD, EXPAND_FINDFUNC, EXPAND_HELP, EXPAND_KEYMAP,
/// EXPAND_LUA, EXPAND_OLD_SETTING, EXPAND_STRING_SETTING, EXPAND_SETTING_SUBTRACT,
/// EXPAND_OWNSYNTAX, EXPAND_PACKADD, EXPAND_RUNTIME, EXPAND_SHELLCMD, EXPAND_SHELLCMDLINE,
/// EXPAND_TAGS, EXPAND_TAGS_LISTFILES, EXPAND_USER_LIST, EXPAND_USER_LUA
static FUZZY_BLOCKED_CONTEXTS: [i32; FUZZY_BLOCKED_COUNT] = [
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
pub(crate) static COMPLETION_CONTEXTS: [i32; 36] = [
    8, 60, 11, 21, 2, 33, 3, 59, 49, 0, 19, 20, 27, 39, 54, 15, 26, 50, 9, 37, 56, 6, 4, 5, 38, 36,
    55, 53, 52, 7, 18, 57, 30, 31, 41, 17,
];
/// `reovim_completion_commands`: CMD_breakadd, CMD_breakdel
pub(crate) static COMPLETION_COMMANDS: [i32; 2] = [35, 36];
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
static STAR_LITERAL_CONTEXTS: [i32; STAR_LITERAL_COUNT] =
    [58, 8, 28, 29, 38, 36, 55, 44, 51, 62, 64, 63];
/// `reovim_completion_special_contexts`: EXPAND_DIFF_BUFFERS, EXPAND_COLORS, EXPAND_COMPILER,
/// EXPAND_USER_LUA, EXPAND_PACKADD, EXPAND_RUNTIME, EXPAND_LUA, EXPAND_MAPPINGS
static COMPLETION_SPECIAL_CONTEXTS: [i32; 8] = [48, 28, 29, 32, 44, 51, 63, 16];
/// `reovim_cmdline_wildmode_values`: kOptWimFlagLongest, kOptWimFlagFull, kOptWimFlagList,
/// kOptWimFlagLastused, kOptWimFlagNoselect
static CMDLINE_WILDMODE_VALUES: [u8; 5] = [2, 1, 4, 8, 16];
/// `reovim_completion_command_ids`: CMD_k, CMD_SIZE, CMD_substitute
static COMPLETION_COMMAND_IDS: [i32; 3] = [205, crate::EX_COMMAND_COUNT, 382];
/// `reovim_search_address_offsets`: offsetof(exarg_T,line1), offsetof(exarg_T,line2),
/// offsetof(exarg_T,addr_count)
static SEARCH_ADDRESS_OFFSETS: [usize; 3] = [84, 88, 80];
/// `reovim_cmdline_trigger_key`: K_SPECIAL, KS_EXTRA, KE_WILD, 0
static CMDLINE_TRIGGER_KEY: [u8; 4] = [128, 253, 108, 0];
/// `reovim_option_guard_indices`: kOptSyntax, kOptFiletype
pub(crate) static OPTION_GUARD_INDICES: [i32; 2] = [300, 97];
/// `reovim_buffer_help_contexts`: offsetof(buf_T,b_p_script_ctx[kBufOptIskeyword]),
/// offsetof(buf_T,b_p_script_ctx[kBufOptTabstop]),
/// offsetof(buf_T,b_p_script_ctx[kBufOptVartabstop]),
/// offsetof(buf_T,b_p_script_ctx[kBufOptModifiable])
pub(crate) static BUFFER_HELP_CONTEXTS: [usize; 4] = [9096, 9816, 10056, 9336];
/// `reovim_buffer_help_indices`: kOptIskeyword, kOptTabstop, kOptVartabstop, kOptModifiable
pub(crate) static BUFFER_HELP_INDICES: [i32; 4] = [154, 304, 338, 194];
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
pub(crate) static COMPLETION_CONTEXT_USER_COMMANDS: [i32; 2] = [-1, -2];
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
pub(crate) static LOCAL_OPTION_FIELDS: [LocalOptionField; OPTION_COUNT] = {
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
pub(crate) static FORCED_LOCAL_OPTION_FIELDS: [LocalOptionField; OPTION_COUNT] = {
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
pub(crate) static INSECURE_LOCAL_FIELDS: [LocalOptionField; OPTION_COUNT] = {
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
pub(crate) static INSECURE_GLOBAL_FIELDS: [LocalOptionField; OPTION_COUNT] = {
    let mut t = [NO_LOCAL_OPTION_FIELD; OPTION_COUNT];
    t[104] = local(2, 0, 2852); // kOptFoldexpr
    t[113] = local(2, 0, 2856); // kOptFoldtext
    t[367] = local(2, 0, 2840); // kOptWrap
    t
};
pub(crate) static OPTION_NUMBER_RULES: [NumberRule; OPTION_COUNT] = {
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
pub(crate) static COMPLETION_CONTEXT_RULES: [CommandContextRule; COMMAND_COUNT] = {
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
pub(crate) static WINDOW_OPTION_COPY_FIELDS: [OptionCopyField; WINDOW_COPY_COUNT] = [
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
pub(crate) static OPTION_FOLD_FIELDS: [OptionFoldField; 8] = [
    fold(109, 888),
    fold(104, 920),
    fold(108, 936),
    fold(105, 864),
    fold(106, 872),
    fold(110, 904),
    fold(111, 912),
    fold(103, 856),
];
static CMDLINE_KEY_RULES: [CommandKeyRule; CMDLINE_KEY_RULE_COUNT] = [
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
pub(crate) static E_BACKUPEXT_AND_PATCHMODE_ARE_EQUAL: &CStr =
    c"E589: 'backupext' and 'patchmode' are equal";
pub(crate) static E_COMMA_REQUIRED: &CStr = c"E536: Comma required";
pub(crate) static E_CONFLICTS_WITH_VALUE_OF_FILLCHARS: &CStr =
    c"E835: Conflicts with value of 'fillchars'";
pub(crate) static E_CONFLICTS_WITH_VALUE_OF_LISTCHARS: &CStr =
    c"E834: Conflicts with value of 'listchars'";
pub(crate) static E_SHOWBREAK_CONTAINS_UNPRINTABLE_OR_WIDE_CHARACTER: &CStr =
    c"E595: 'showbreak' contains unprintable or wide character";
pub(crate) static E_UNBALANCED_GROUPS: &CStr = c"E542: Unbalanced groups";
pub(crate) static E_UNCLOSED_EXPRESSION_SEQUENCE: &CStr = c"E540: Unclosed expression sequence";
pub(crate) static E_WRONG_CHARACTER_WIDTH_FOR_FIELD_STR: &CStr =
    c"E1512: Wrong character width for field \"%s\"";
pub(crate) static E_WRONG_NUMBER_OF_CHARACTERS_FOR_FIELD_STR: &CStr =
    c"E1511: Wrong number of characters for field \"%s\"";

// Former `static` helpers the host names.

/// `*(WinConfig *)config = WIN_CONFIG_INIT;`: zero except `bufpos.lnum = -1`, `focusable`,
/// `mouse`, `zindex = kZIndexFloatDefault` and `_cmdline_offset = INT_MAX`.
pub(crate) unsafe extern "C" fn init_window_config(config: *mut c_void) {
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
pub(crate) unsafe extern "C" fn expand_environment(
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
pub(crate) unsafe extern "C" fn translate(text: *const u8) -> *const u8 {
    text
}
/// `SOURCING_LNUM`: `es_lnum` (offset 0 of the 32-byte `estack_T`) of the top
/// `exestack` entry.
pub(crate) unsafe extern "C" fn sourcing_line() -> i32 {
    unsafe {
        exestack
            .data
            .add((exestack.len - 1) as usize * 32)
            .cast::<i32>()
            .read()
    }
}
/// `source_runtime_vim_lua(name, DIP_ALL)`
pub(crate) unsafe extern "C" fn source_runtime(name: *mut u8) {
    unsafe {
        source_runtime_vim_lua(name, 1);
    }
}
/// `emsg(_(message))`
pub(crate) unsafe extern "C" fn error_message(message: *const u8) {
    unsafe {
        crate::message::emsg(message);
    }
}
/// `eval_expr(expression, NULL)`
pub(crate) unsafe extern "C" fn eval_expression(expression: *mut u8) -> *mut crate::value::Value {
    unsafe { eval_expr(expression, ptr::null_mut()) }
}
/// `vim_beep(kOptBoFlagWildmode)`
pub(crate) unsafe extern "C" fn completion_beep() {
    unsafe { crate::ui::retired::vim_beep(524288) }
}
/// `vim_beep(kOptBoFlagError)`
pub(crate) unsafe extern "C" fn cmdline_error_beep() {
    unsafe { crate::ui::retired::vim_beep(64) }
}
/// `ui_has(kUICmdline)`
pub(crate) unsafe extern "C" fn cmdline_external_ui() -> bool {
    unsafe { crate::ui::retired::ui_has(0) }
}
/// `ui_has(kUIWildmenu)`
pub(crate) unsafe extern "C" fn completion_external_wildmenu() -> bool {
    unsafe { crate::ui::retired::ui_has(3) }
}
/// `ui_call_cmdline_pos(position, level)`
pub(crate) unsafe extern "C" fn cmdline_ui_position(position: i32, level: i32) {
    unsafe { crate::ui::retired::ui_call_cmdline_pos(i64::from(position), i64::from(level)) }
}
/// `semsg(_(e_nomatch2), pattern)`
pub(crate) unsafe extern "C" fn completion_no_match(pattern: *const u8) {
    unsafe {
        semsg_fmt(c"E480: No match: %s".as_ptr().cast(), &[Str(pattern)]);
    }
}
/// `semsg(_(e_invarg2), type)`
pub(crate) unsafe extern "C" fn completion_type_error(kind: *const u8) {
    unsafe {
        semsg_fmt(c"E475: Invalid argument: %s".as_ptr().cast(), &[Str(kind)]);
    }
}
/// `eval_has_provider("clipboard", false)`
pub(crate) unsafe extern "C" fn cmdline_clipboard_provider() -> bool {
    unsafe { eval_has_provider(c"clipboard".as_ptr().cast(), false) }
}
/// `viml_parser_init(state, parser_simple_get_line, cookie, colors)` (an inline wrapper of
/// `reovim_viml_init`).
pub(crate) unsafe extern "C" fn cmdline_expression_parser_init(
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
fn strings_to_api_object(items: Vec<String>) -> ApiObject {
    let count = items.len();
    if count == 0 {
        return ApiObject {
            kind: 5, // kObjectTypeArray
            data: ApiData {
                array: ApiArray {
                    size: 0,
                    capacity: 0,
                    items: ptr::null_mut(),
                },
            },
        };
    }
    // SAFETY: Matches `api_free_object`'s `xfree` contract for kObjectTypeArray/String.
    unsafe {
        let buf = crate::allocation::xcalloc(count, core::mem::size_of::<ApiObject>())
            .cast::<ApiObject>();
        for (i, s) in items.iter().enumerate() {
            let dup = crate::allocation::xmemdupz(s.as_ptr().cast(), s.len()).cast::<u8>();
            *buf.add(i) = ApiObject {
                kind: 4, // kObjectTypeString
                data: ApiData {
                    string: ApiString {
                        data: dup,
                        size: s.len(),
                    },
                },
            };
        }
        ApiObject {
            kind: 5, // kObjectTypeArray
            data: ApiData {
                array: ApiArray {
                    size: count,
                    capacity: count,
                    items: buf,
                },
            },
        }
    }
}

/// `NLUA_EXEC_STATIC("return vim.health._complete()", ...)` for kind 0, otherwise
/// `require'vim._core.ex_cmd'.lsp_complete(line)`; `kRetObject`, no arena.
pub(crate) unsafe extern "C" fn completion_lua_names(
    kind: i32,
    line: *const u8,
    error: *mut ApiError,
) -> ApiObject {
    if crate::runtime::steel_loader::is_steel_startup_mode() {
        let names = if kind == 0 {
            crate::runtime_rs::health::complete_names()
        } else {
            let line_str = if line.is_null() {
                ""
            } else {
                // SAFETY: `line` is a non-null NUL-terminated command-line buffer from ex completion.
                let raw = unsafe { bytes(line) };
                core::str::from_utf8(raw).unwrap_or("")
            };
            crate::runtime_rs::lsp::ex_cmd::lsp_complete(line_str)
        };
        return strings_to_api_object(names);
    }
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
pub(crate) unsafe extern "C" fn cmdline_color_error(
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
/// `void free_string_option(char *p)`
unsafe extern "C" fn free_string_option(value: *mut u8) {
    unsafe { super::strings::reovim_free_string_option(value) }
}
/// `void check_string_option(char **pp)`
unsafe extern "C" fn check_string_option(slot: *mut *mut u8) {
    unsafe { super::strings::reovim_check_string_option(slot) }
}
/// `int expand_set_str_generic(optexpand_T *args, int *numMatches, char ***matches)`
pub(crate) unsafe extern "C" fn expand_set_str_generic(
    args: *mut c_void,
    count: *mut i32,
    matches: *mut *mut *mut u8,
) -> i32 {
    unsafe { super::strings::reovim_expand_set_str_generic(args.cast(), count, matches) }
}
/// `const char *did_set_str_generic(optset_T *args)`
pub(crate) unsafe extern "C" fn did_set_str_generic(args: *mut OptionSet) -> *const u8 {
    unsafe { super::reovim_did_set_str_generic(args, option_host()) }
}
/// `static char *expand_set_opt_callback(expand_T *xp, int idx)`
pub(crate) unsafe extern "C" fn expand_set_opt_callback(
    context: *mut c_void,
    index: i32,
) -> *mut u8 {
    unsafe { super::reovim_expand_set_opt_callback(context, index, option_host()) }
}
/// `const char *did_set_ambiwidth(optset_T *args)`
pub(crate) unsafe extern "C" fn did_set_ambiwidth(args: *mut OptionSet) -> *const u8 {
    unsafe { super::reovim_did_set_ambiwidth(args, option_host()) }
}
/// `const char *did_set_emoji(optset_T *args)`
pub(crate) unsafe extern "C" fn did_set_emoji(_args: *mut OptionSet) -> *const u8 {
    unsafe { super::reovim_did_set_emoji(_args, option_host()) }
}
/// `const char *did_set_background(optset_T *args)`
pub(crate) unsafe extern "C" fn did_set_background(args: *mut OptionSet) -> *const u8 {
    unsafe { super::reovim_did_set_background(args, option_host()) }
}
/// `const char *did_set_backspace(optset_T *args)`
pub(crate) unsafe extern "C" fn did_set_backspace(args: *mut OptionSet) -> *const u8 {
    unsafe { super::reovim_did_set_backspace(args, option_host()) }
}
/// `const char *did_set_backupcopy(optset_T *args)`
pub(crate) unsafe extern "C" fn did_set_backupcopy(args: *mut OptionSet) -> *const u8 {
    unsafe { super::reovim_did_set_backupcopy(args, option_host()) }
}
/// `const char *did_set_backupext_or_patchmode(optset_T *args)`
pub(crate) unsafe extern "C" fn did_set_backupext_or_patchmode(_args: *mut OptionSet) -> *const u8 {
    unsafe { super::reovim_did_set_backupext_or_patchmode(_args, option_host()) }
}
/// `const char *did_set_breakat(optset_T *args)`
pub(crate) unsafe extern "C" fn did_set_breakat(_args: *mut OptionSet) -> *const u8 {
    unsafe { super::reovim_did_set_breakat(_args, option_host()) }
}
/// `const char *did_set_breakindentopt(optset_T *args)`
pub(crate) unsafe extern "C" fn did_set_breakindentopt(args: *mut OptionSet) -> *const u8 {
    unsafe { super::reovim_did_set_breakindentopt(args, option_host()) }
}
/// `const char *did_set_bufhidden(optset_T *args)`
pub(crate) unsafe extern "C" fn did_set_bufhidden(args: *mut OptionSet) -> *const u8 {
    unsafe { super::strings::reovim_did_set_bufhidden(args) }
}
/// `const char *did_set_buftype(optset_T *args)`
pub(crate) unsafe extern "C" fn did_set_buftype(args: *mut OptionSet) -> *const u8 {
    unsafe { super::reovim_did_set_buftype(args, option_host()) }
}
/// `const char *did_set_chars_option(optset_T *args)`
pub(crate) unsafe extern "C" fn did_set_chars_option(args: *mut OptionSet) -> *const u8 {
    unsafe { super::reovim_did_set_chars_option(args, option_host()) }
}
/// `int expand_set_chars_option(optexpand_T *args, int *numMatches, char ***matches)`
pub(crate) unsafe extern "C" fn expand_set_chars_option(
    args: *mut c_void,
    matches_count: *mut i32,
    matches: *mut *mut *mut u8,
) -> i32 {
    unsafe {
        super::reovim_expand_set_chars_option(args.cast(), matches_count, matches, option_host())
    }
}
/// `const char *did_set_cinoptions(optset_T *args)`
pub(crate) unsafe extern "C" fn did_set_cinoptions(args: *mut OptionSet) -> *const u8 {
    unsafe { super::strings::reovim_did_set_cinoptions(args) }
}
/// `const char *did_set_colorcolumn(optset_T *args)`
pub(crate) unsafe extern "C" fn did_set_colorcolumn(args: *mut OptionSet) -> *const u8 {
    unsafe { super::strings::reovim_did_set_colorcolumn(args) }
}
/// `const char *did_set_comments(optset_T *args)`
pub(crate) unsafe extern "C" fn did_set_comments(args: *mut OptionSet) -> *const u8 {
    unsafe { super::reovim_did_set_comments(args, option_host()) }
}
/// `const char *did_set_commentstring(optset_T *args)`
pub(crate) unsafe extern "C" fn did_set_commentstring(args: *mut OptionSet) -> *const u8 {
    unsafe { super::reovim_did_set_commentstring(args, option_host()) }
}
/// `const char *did_set_complete(optset_T *args)`
pub(crate) unsafe extern "C" fn did_set_complete(args: *mut OptionSet) -> *const u8 {
    unsafe { super::reovim_did_set_complete(args, option_host()) }
}
/// `const char *did_set_completeitemalign(optset_T *args)`
pub(crate) unsafe extern "C" fn did_set_completeitemalign(_args: *mut OptionSet) -> *const u8 {
    unsafe { super::reovim_did_set_completeitemalign(_args, option_host()) }
}
/// `const char *did_set_completeopt(optset_T *args)`
pub(crate) unsafe extern "C" fn did_set_completeopt(args: *mut OptionSet) -> *const u8 {
    unsafe { super::reovim_did_set_completeopt(args, option_host()) }
}
/// `const char *did_set_concealcursor(optset_T *args)`
pub(crate) unsafe extern "C" fn did_set_concealcursor(args: *mut OptionSet) -> *const u8 {
    unsafe { super::strings::reovim_did_set_concealcursor(args) }
}
/// `int expand_set_concealcursor(optexpand_T *args, int *numMatches, char ***matches)`
pub(crate) unsafe extern "C" fn expand_set_concealcursor(
    args: *mut c_void,
    count: *mut i32,
    matches: *mut *mut *mut u8,
) -> i32 {
    unsafe { super::strings::reovim_expand_set_concealcursor(args.cast(), count, matches) }
}
/// `const char *did_set_cpoptions(optset_T *args)`
pub(crate) unsafe extern "C" fn did_set_cpoptions(args: *mut OptionSet) -> *const u8 {
    unsafe { super::strings::reovim_did_set_cpoptions(args) }
}
/// `int expand_set_cpoptions(optexpand_T *args, int *numMatches, char ***matches)`
pub(crate) unsafe extern "C" fn expand_set_cpoptions(
    args: *mut c_void,
    count: *mut i32,
    matches: *mut *mut *mut u8,
) -> i32 {
    unsafe { super::strings::reovim_expand_set_cpoptions(args.cast(), count, matches) }
}
/// `const char *did_set_cursorlineopt(optset_T *args)`
pub(crate) unsafe extern "C" fn did_set_cursorlineopt(args: *mut OptionSet) -> *const u8 {
    unsafe { super::reovim_did_set_cursorlineopt(args, option_host()) }
}
/// `const char *did_set_diffanchors(optset_T *args)`
pub(crate) unsafe extern "C" fn did_set_diffanchors(args: *mut OptionSet) -> *const u8 {
    unsafe { super::reovim_did_set_diffanchors(args, option_host()) }
}
/// `const char *did_set_diffopt(optset_T *args)`
pub(crate) unsafe extern "C" fn did_set_diffopt(args: *mut OptionSet) -> *const u8 {
    unsafe { super::strings::reovim_did_set_diffopt(args) }
}
/// `int expand_set_diffopt(optexpand_T *args, int *numMatches, char ***matches)`
pub(crate) unsafe extern "C" fn expand_set_diffopt(
    args: *mut c_void,
    matches_count: *mut i32,
    matches: *mut *mut *mut u8,
) -> i32 {
    unsafe { super::reovim_expand_set_diffopt(args.cast(), matches_count, matches, option_host()) }
}
/// `const char *did_set_display(optset_T *args)`
pub(crate) unsafe extern "C" fn did_set_display(args: *mut OptionSet) -> *const u8 {
    unsafe { super::reovim_did_set_display(args, option_host()) }
}
/// `const char *did_set_encoding(optset_T *args)`
pub(crate) unsafe extern "C" fn did_set_encoding(args: *mut OptionSet) -> *const u8 {
    unsafe { super::reovim_did_set_encoding(args, option_host()) }
}
/// `int expand_set_encoding(optexpand_T *args, int *numMatches, char ***matches)`
pub(crate) unsafe extern "C" fn expand_set_encoding(
    args: *mut c_void,
    count: *mut i32,
    matches: *mut *mut *mut u8,
) -> i32 {
    unsafe { super::strings::reovim_expand_set_encoding(args.cast(), count, matches) }
}
/// `const char *did_set_eventignore(optset_T *args)`
pub(crate) unsafe extern "C" fn did_set_eventignore(args: *mut OptionSet) -> *const u8 {
    unsafe { super::reovim_did_set_eventignore(args, option_host()) }
}
/// `static char *get_eventignore_name(expand_T *xp, int idx)`
pub(super) unsafe extern "C" fn get_eventignore_name(context: *mut c_void, index: i32) -> *mut u8 {
    unsafe { super::reovim_get_eventignore_name(context, index, option_host()) }
}
/// `int expand_set_eventignore(optexpand_T *args, int *numMatches, char ***matches)`
pub(crate) unsafe extern "C" fn expand_set_eventignore(
    args: *mut c_void,
    count: *mut i32,
    matches: *mut *mut *mut u8,
) -> i32 {
    unsafe { super::strings::reovim_expand_set_eventignore(args.cast(), count, matches) }
}
/// `const char *did_set_fileformat(optset_T *args)`
pub(crate) unsafe extern "C" fn did_set_fileformat(args: *mut OptionSet) -> *const u8 {
    unsafe { super::reovim_did_set_fileformat(args, option_host()) }
}
/// `char *get_fileformat_name(expand_T *xp, int idx)`
#[unsafe(no_mangle)]
pub(crate) unsafe extern "C" fn get_fileformat_name(context: *mut c_void, index: i32) -> *mut u8 {
    unsafe { super::strings::reovim_get_fileformat_name(context, index) }
}
/// `const char *did_set_filetype_or_syntax(optset_T *args)`
pub(crate) unsafe extern "C" fn did_set_filetype_or_syntax(args: *mut OptionSet) -> *const u8 {
    unsafe { super::reovim_did_set_filetype_or_syntax(args, option_host()) }
}
/// `const char *did_set_foldexpr(optset_T *args)`
pub(crate) unsafe extern "C" fn did_set_foldexpr(args: *mut OptionSet) -> *const u8 {
    unsafe { super::reovim_did_set_foldexpr(args, option_host()) }
}
/// `const char *did_set_foldignore(optset_T *args)`
pub(crate) unsafe extern "C" fn did_set_foldignore(args: *mut OptionSet) -> *const u8 {
    unsafe { super::reovim_did_set_foldignore(args, option_host()) }
}
/// `const char *did_set_foldmarker(optset_T *args)`
pub(crate) unsafe extern "C" fn did_set_foldmarker(args: *mut OptionSet) -> *const u8 {
    unsafe { super::reovim_did_set_foldmarker(args, option_host()) }
}
/// `const char *did_set_foldmethod(optset_T *args)`
pub(crate) unsafe extern "C" fn did_set_foldmethod(args: *mut OptionSet) -> *const u8 {
    unsafe { super::reovim_did_set_foldmethod(args, option_host()) }
}
/// `const char *did_set_formatoptions(optset_T *args)`
pub(crate) unsafe extern "C" fn did_set_formatoptions(args: *mut OptionSet) -> *const u8 {
    unsafe { super::strings::reovim_did_set_formatoptions(args) }
}
/// `int expand_set_formatoptions(optexpand_T *args, int *numMatches, char ***matches)`
pub(crate) unsafe extern "C" fn expand_set_formatoptions(
    args: *mut c_void,
    count: *mut i32,
    matches: *mut *mut *mut u8,
) -> i32 {
    unsafe { super::strings::reovim_expand_set_formatoptions(args.cast(), count, matches) }
}
/// `const char *did_set_guicursor(optset_T *args)`
pub(crate) unsafe extern "C" fn did_set_guicursor(_args: *mut OptionSet) -> *const u8 {
    unsafe { super::reovim_did_set_guicursor(_args, option_host()) }
}
/// `const char *did_set_helpfile(optset_T *args)`
pub(crate) unsafe extern "C" fn did_set_helpfile(_args: *mut OptionSet) -> *const u8 {
    unsafe { super::reovim_did_set_helpfile(_args, option_host()) }
}
/// `const char *did_set_helplang(optset_T *args)`
pub(crate) unsafe extern "C" fn did_set_helplang(_args: *mut OptionSet) -> *const u8 {
    unsafe { super::reovim_did_set_helplang(_args, option_host()) }
}
/// `const char *did_set_highlight(optset_T *args)`
pub(crate) unsafe extern "C" fn did_set_highlight(args: *mut OptionSet) -> *const u8 {
    unsafe { super::reovim_did_set_highlight(args, option_host()) }
}
/// `const char *did_set_iconstring(optset_T *args)`
pub(crate) unsafe extern "C" fn did_set_iconstring(args: *mut OptionSet) -> *const u8 {
    unsafe { super::strings::reovim_did_set_iconstring(args) }
}
/// `const char *did_set_inccommand(optset_T *args)`
pub(crate) unsafe extern "C" fn did_set_inccommand(args: *mut OptionSet) -> *const u8 {
    unsafe { super::reovim_did_set_inccommand(args, option_host()) }
}
/// `const char *did_set_iskeyword(optset_T *args)`
pub(crate) unsafe extern "C" fn did_set_iskeyword(args: *mut OptionSet) -> *const u8 {
    unsafe { super::reovim_did_set_iskeyword(args, option_host()) }
}
/// `const char *did_set_isopt(optset_T *args)`
pub(crate) unsafe extern "C" fn did_set_isopt(args: *mut OptionSet) -> *const u8 {
    unsafe { super::reovim_did_set_isopt(args, option_host()) }
}
/// `const char *did_set_keymap(optset_T *args)`
pub(crate) unsafe extern "C" fn did_set_keymap(args: *mut OptionSet) -> *const u8 {
    unsafe { super::reovim_did_set_keymap(args, option_host()) }
}
/// `const char *did_set_keymodel(optset_T *args)`
pub(crate) unsafe extern "C" fn did_set_keymodel(args: *mut OptionSet) -> *const u8 {
    unsafe { super::reovim_did_set_keymodel(args, option_host()) }
}
/// `const char *did_set_lispoptions(optset_T *args)`
pub(crate) unsafe extern "C" fn did_set_lispoptions(args: *mut OptionSet) -> *const u8 {
    unsafe { super::reovim_did_set_lispoptions(args, option_host()) }
}
/// `const char *did_set_matchpairs(optset_T *args)`
pub(crate) unsafe extern "C" fn did_set_matchpairs(args: *mut OptionSet) -> *const u8 {
    unsafe { super::reovim_did_set_matchpairs(args, option_host()) }
}
/// `const char *did_set_messagesopt(optset_T *args)`
pub(crate) unsafe extern "C" fn did_set_messagesopt(_args: *mut OptionSet) -> *const u8 {
    unsafe { super::reovim_did_set_messagesopt(_args, option_host()) }
}
/// `const char *did_set_mkspellmem(optset_T *args)`
pub(crate) unsafe extern "C" fn did_set_mkspellmem(_args: *mut OptionSet) -> *const u8 {
    unsafe { super::reovim_did_set_mkspellmem(_args, option_host()) }
}
/// `const char *did_set_mouse(optset_T *args)`
pub(crate) unsafe extern "C" fn did_set_mouse(args: *mut OptionSet) -> *const u8 {
    unsafe { super::strings::reovim_did_set_mouse(args) }
}
/// `int expand_set_mouse(optexpand_T *args, int *numMatches, char ***matches)`
pub(crate) unsafe extern "C" fn expand_set_mouse(
    args: *mut c_void,
    count: *mut i32,
    matches: *mut *mut *mut u8,
) -> i32 {
    unsafe { super::strings::reovim_expand_set_mouse(args.cast(), count, matches) }
}
/// `const char *did_set_mousescroll(optset_T *args)`
pub(crate) unsafe extern "C" fn did_set_mousescroll(_args: *mut OptionSet) -> *const u8 {
    unsafe { super::reovim_did_set_mousescroll(_args, option_host()) }
}
/// `const char *did_set_optexpr(optset_T *args)`
pub(crate) unsafe extern "C" fn did_set_optexpr(args: *mut OptionSet) -> *const u8 {
    unsafe { super::reovim_did_set_optexpr(args, option_host()) }
}
/// `const char *did_set_rulerformat(optset_T *args)`
pub(crate) unsafe extern "C" fn did_set_rulerformat(args: *mut OptionSet) -> *const u8 {
    unsafe { super::strings::reovim_did_set_rulerformat(args) }
}
/// `const char *did_set_selection(optset_T *args)`
pub(crate) unsafe extern "C" fn did_set_selection(args: *mut OptionSet) -> *const u8 {
    unsafe { super::reovim_did_set_selection(args, option_host()) }
}
/// `const char *did_set_sessionoptions(optset_T *args)`
pub(crate) unsafe extern "C" fn did_set_sessionoptions(args: *mut OptionSet) -> *const u8 {
    unsafe { super::reovim_did_set_sessionoptions(args, option_host()) }
}
/// `const char *did_set_shada(optset_T *args)`
pub(crate) unsafe extern "C" fn did_set_shada(args: *mut OptionSet) -> *const u8 {
    unsafe { super::reovim_did_set_shada(args, option_host()) }
}
/// `const char *did_set_shellpipe_redir(optset_T *args)`
pub(crate) unsafe extern "C" fn did_set_shellpipe_redir(args: *mut OptionSet) -> *const u8 {
    unsafe { super::reovim_did_set_shellpipe_redir(args, option_host()) }
}
/// `const char *did_set_shortmess(optset_T *args)`
pub(crate) unsafe extern "C" fn did_set_shortmess(args: *mut OptionSet) -> *const u8 {
    unsafe { super::strings::reovim_did_set_shortmess(args) }
}
/// `int expand_set_shortmess(optexpand_T *args, int *numMatches, char ***matches)`
pub(crate) unsafe extern "C" fn expand_set_shortmess(
    args: *mut c_void,
    count: *mut i32,
    matches: *mut *mut *mut u8,
) -> i32 {
    unsafe { super::strings::reovim_expand_set_shortmess(args.cast(), count, matches) }
}
/// `const char *did_set_showbreak(optset_T *args)`
pub(crate) unsafe extern "C" fn did_set_showbreak(args: *mut OptionSet) -> *const u8 {
    unsafe { super::reovim_did_set_showbreak(args, option_host()) }
}
/// `const char *did_set_showcmdloc(optset_T *args)`
pub(crate) unsafe extern "C" fn did_set_showcmdloc(args: *mut OptionSet) -> *const u8 {
    unsafe { super::reovim_did_set_showcmdloc(args, option_host()) }
}
/// `const char *did_set_signcolumn(optset_T *args)`
pub(crate) unsafe extern "C" fn did_set_signcolumn(args: *mut OptionSet) -> *const u8 {
    unsafe { super::reovim_did_set_signcolumn(args, option_host()) }
}
/// `const char *did_set_spellcapcheck(optset_T *args)`
pub(crate) unsafe extern "C" fn did_set_spellcapcheck(args: *mut OptionSet) -> *const u8 {
    unsafe { super::strings::reovim_did_set_spellcapcheck(args) }
}
/// `const char *did_set_spellfile(optset_T *args)`
pub(crate) unsafe extern "C" fn did_set_spellfile(args: *mut OptionSet) -> *const u8 {
    unsafe { super::reovim_did_set_spellfile(args, option_host()) }
}
/// `const char *did_set_spelllang(optset_T *args)`
pub(crate) unsafe extern "C" fn did_set_spelllang(args: *mut OptionSet) -> *const u8 {
    unsafe { super::reovim_did_set_spelllang(args, option_host()) }
}
/// `const char *did_set_spelloptions(optset_T *args)`
pub(crate) unsafe extern "C" fn did_set_spelloptions(args: *mut OptionSet) -> *const u8 {
    unsafe { super::reovim_did_set_spelloptions(args, option_host()) }
}
/// `const char *did_set_spellsuggest(optset_T *args)`
pub(crate) unsafe extern "C" fn did_set_spellsuggest(_args: *mut OptionSet) -> *const u8 {
    unsafe { super::reovim_did_set_spellsuggest(_args, option_host()) }
}
/// `const char *did_set_statuscolumn(optset_T *args)`
pub(crate) unsafe extern "C" fn did_set_statuscolumn(args: *mut OptionSet) -> *const u8 {
    unsafe { super::strings::reovim_did_set_statuscolumn(args) }
}
/// `const char *did_set_statusline(optset_T *args)`
pub(crate) unsafe extern "C" fn did_set_statusline(args: *mut OptionSet) -> *const u8 {
    unsafe { super::strings::reovim_did_set_statusline(args) }
}
/// `const char *did_set_tabline(optset_T *args)`
pub(crate) unsafe extern "C" fn did_set_tabline(args: *mut OptionSet) -> *const u8 {
    unsafe { super::strings::reovim_did_set_tabline(args) }
}
/// `const char *did_set_tagcase(optset_T *args)`
pub(crate) unsafe extern "C" fn did_set_tagcase(args: *mut OptionSet) -> *const u8 {
    unsafe { super::reovim_did_set_tagcase(args, option_host()) }
}
/// `const char *did_set_titlestring(optset_T *args)`
pub(crate) unsafe extern "C" fn did_set_titlestring(args: *mut OptionSet) -> *const u8 {
    unsafe { super::strings::reovim_did_set_titlestring(args) }
}
/// `const char *did_set_varsofttabstop(optset_T *args)`
pub(crate) unsafe extern "C" fn did_set_varsofttabstop(args: *mut OptionSet) -> *const u8 {
    unsafe { super::reovim_did_set_varsofttabstop(args, option_host()) }
}
/// `const char *did_set_vartabstop(optset_T *args)`
pub(crate) unsafe extern "C" fn did_set_vartabstop(args: *mut OptionSet) -> *const u8 {
    unsafe { super::reovim_did_set_vartabstop(args, option_host()) }
}
/// `const char *did_set_verbosefile(optset_T *args)`
pub(crate) unsafe extern "C" fn did_set_verbosefile(_args: *mut OptionSet) -> *const u8 {
    unsafe { super::reovim_did_set_verbosefile(_args, option_host()) }
}
/// `const char *did_set_virtualedit(optset_T *args)`
pub(crate) unsafe extern "C" fn did_set_virtualedit(args: *mut OptionSet) -> *const u8 {
    unsafe { super::reovim_did_set_virtualedit(args, option_host()) }
}
/// `const char *did_set_whichwrap(optset_T *args)`
pub(crate) unsafe extern "C" fn did_set_whichwrap(args: *mut OptionSet) -> *const u8 {
    unsafe { super::strings::reovim_did_set_whichwrap(args) }
}
/// `int expand_set_whichwrap(optexpand_T *args, int *numMatches, char ***matches)`
pub(crate) unsafe extern "C" fn expand_set_whichwrap(
    args: *mut c_void,
    count: *mut i32,
    matches: *mut *mut *mut u8,
) -> i32 {
    unsafe { super::strings::reovim_expand_set_whichwrap(args.cast(), count, matches) }
}
/// `const char *did_set_wildmode(optset_T *args)`
pub(crate) unsafe extern "C" fn did_set_wildmode(_args: *mut OptionSet) -> *const u8 {
    unsafe { super::reovim_did_set_wildmode(_args, option_host()) }
}
/// `const char *did_set_winbar(optset_T *args)`
pub(crate) unsafe extern "C" fn did_set_winbar(args: *mut OptionSet) -> *const u8 {
    unsafe { super::strings::reovim_did_set_winbar(args) }
}
/// `const char *did_set_winborder(optset_T *args)`
pub(crate) unsafe extern "C" fn did_set_winborder(_args: *mut OptionSet) -> *const u8 {
    unsafe { super::reovim_did_set_winborder(_args, option_host()) }
}
/// `const char *did_set_pumborder(optset_T *args)`
pub(crate) unsafe extern "C" fn did_set_pumborder(_args: *mut OptionSet) -> *const u8 {
    unsafe { super::reovim_did_set_pumborder(_args, option_host()) }
}
/// `const char *did_set_winhighlight(optset_T *args)`
pub(crate) unsafe extern "C" fn did_set_winhighlight(args: *mut OptionSet) -> *const u8 {
    unsafe { super::reovim_did_set_winhighlight(args, option_host()) }
}
/// `int expand_set_winhighlight(optexpand_T *args, int *numMatches, char ***matches)`
pub(crate) unsafe extern "C" fn expand_set_winhighlight(
    args: *mut c_void,
    count: *mut i32,
    matches: *mut *mut *mut u8,
) -> i32 {
    unsafe { super::strings::reovim_expand_set_winhighlight(args.cast(), count, matches) }
}
/// `int check_ff_value(char *p)`
pub(crate) unsafe extern "C" fn check_ff_value(value: *mut u8) -> i32 {
    unsafe { super::strings::reovim_check_ff_value(value) }
}
/// `char *get_fillchars_name(expand_T *xp, int idx)`
pub(crate) unsafe extern "C" fn get_fillchars_name(context: *mut c_void, index: i32) -> *mut u8 {
    unsafe { super::strings::reovim_get_fillchars_name(context, index) }
}
/// `char *get_listchars_name(expand_T *xp, int idx)`
pub(crate) unsafe extern "C" fn get_listchars_name(context: *mut c_void, index: i32) -> *mut u8 {
    unsafe { super::strings::reovim_get_listchars_name(context, index) }
}

// Host tables.

impl OptionHost {
    #[inline(always)]
    pub(crate) fn windows(&self) -> *const crate::value::window::WindowHost {
        (&raw const REOVIM_WINDOW_HOST).cast()
    }
    #[inline(always)]
    pub(crate) fn empty(&self) -> *mut u8 {
        (&raw mut empty_string_option).cast()
    }
    #[inline(always)]
    pub(crate) fn invalid_argument(&self) -> *const u8 {
        c"E474: Invalid argument".as_ptr().cast()
    }
    #[inline(always)]
    pub(crate) fn status_keys(&self) -> *const u8 {
        c"fFtcvVlLnkoObBrRhHyYwWmMqpPaNSCs{=<*#$TX@TX@"
            .as_ptr()
            .cast()
    }
    #[inline(always)]
    pub(crate) fn breakat_flags(&self) -> *mut u8 {
        (&raw mut breakat_flags).cast()
    }
    #[inline(always)]
    pub(crate) fn keymodel_start(&self) -> *mut bool {
        (&raw mut km_startsel).cast()
    }
    #[inline(always)]
    pub(crate) fn preview_active(&self) -> *const bool {
        (&raw const cmdpreview).cast()
    }
    #[inline(always)]
    pub(crate) fn highlight_initial(&self) -> *const u8 {
        c"8:SpecialKey,~:EndOfBuffer,z:TermCursor,@:NonText,d:Directory,e:ErrorMsg,i:IncSearch,l:Search,y:CurSearch,m:MoreMsg,M:ModeMsg,n:LineNr,a:LineNrAbove,b:LineNrBelow,N:CursorLineNr,G:CursorLineSign,O:CursorLineFold,r:Question,s:StatusLine,S:StatusLineNC,c:VertSplit,t:Title,v:Visual,V:VisualNOS,w:WarningMsg,W:WildMenu,f:Folded,F:FoldColumn,A:DiffAdd,C:DiffChange,D:DiffDelete,T:DiffText,E:DiffTextAdd,>:SignColumn,-:Conceal,B:SpellBad,P:SpellCap,R:SpellRare,L:SpellLocal,+:Pmenu,=:PmenuSel,k:PmenuMatch,<:PmenuMatchSel,[:PmenuKind,]:PmenuKindSel,{:PmenuExtra,}:PmenuExtraSel,x:PmenuSbar,X:PmenuThumb,*:TabLine,#:TabLineSel,_:TabLineFill,!:CursorColumn,.:CursorLine,o:ColorColumn,q:QuickFixLine,z:StatusLineTerm,Z:StatusLineTermNC,g:MsgArea,h:ComplMatchIns,0:Whitespace,I:PreInsert".as_ptr().cast()
    }
    #[inline(always)]
    pub(crate) fn unsupported_option(&self) -> *const u8 {
        c"E519: Option not supported".as_ptr().cast()
    }
    #[inline(always)]
    pub(crate) fn percent_error(&self) -> *const u8 {
        c"E1577: Invalid format string, only one \"%s\" is allowed"
            .as_ptr()
            .cast()
    }
    #[inline(always)]
    pub(crate) fn fileformats(&self) -> *mut *mut u8 {
        (&raw mut p_ffs).cast()
    }
    #[inline(always)]
    pub(crate) fn magic_override(&self) -> *const i32 {
        ((&raw mut magic_overruled).cast_const()).cast()
    }
    #[inline(always)]
    pub(crate) fn state(&self) -> *const i32 {
        (&raw mut State).cast_const().cast()
    }
    #[inline(always)]
    pub(crate) fn global_scrolloff(&self) -> *const i64 {
        ((&raw mut p_so).cast_const()).cast()
    }
    #[inline(always)]
    pub(crate) fn tabline_redraw(&self) -> *mut bool {
        (&raw mut redraw_tabline).cast()
    }
    #[inline(always)]
    pub(crate) fn modifiable_error(&self) -> *const u8 {
        c"E21: Cannot make changes, 'modifiable' is off"
            .as_ptr()
            .cast()
    }
    #[inline(always)]
    pub(crate) fn leadtab_error(&self) -> *const u8 {
        c"E1572: 'listchars' field \"leadtab\" requires \"tab\" to be specified"
            .as_ptr()
            .cast()
    }
    #[inline(always)]
    pub(crate) fn name_buffer(&self) -> *mut u8 {
        (&raw mut NameBuff).cast()
    }
    #[inline(always)]
    pub(crate) fn insert_mode_global(&self) -> *mut i64 {
        (&raw mut p_iminsert).cast()
    }
    #[inline(always)]
    pub(crate) fn search_mode_global(&self) -> *mut i64 {
        (&raw mut p_imsearch).cast()
    }
    #[inline(always)]
    pub(crate) fn io_buffer(&self) -> *mut u8 {
        (&raw mut IObuff).cast()
    }
    #[inline(always)]
    pub(crate) fn window_border(&self) -> *mut *mut u8 {
        (&raw mut p_winborder).cast()
    }
    #[inline(always)]
    pub(crate) fn popup_border(&self) -> *mut *mut u8 {
        (&raw mut p_pumborder).cast()
    }
    #[inline(always)]
    pub(crate) fn sandbox_error(&self) -> *const u8 {
        c"E48: Not allowed in sandbox".as_ptr().cast()
    }
    #[inline(always)]
    pub(crate) fn highlight_groups(&self) -> *const crate::highlight_group::GroupHost {
        &raw const reovim_highlight_group_host
    }
    #[inline(always)]
    pub(crate) fn positive_error(&self) -> *const u8 {
        c"E487: Argument must be positive".as_ptr().cast()
    }
    #[inline(always)]
    pub(crate) fn height_error(&self) -> *const u8 {
        c"E591: 'winheight' cannot be smaller than 'winminheight'"
            .as_ptr()
            .cast()
    }
    #[inline(always)]
    pub(crate) fn width_error(&self) -> *const u8 {
        c"E592: 'winwidth' cannot be smaller than 'winminwidth'"
            .as_ptr()
            .cast()
    }
    #[inline(always)]
    pub(crate) fn scroll_error(&self) -> *const u8 {
        c"E49: Invalid scroll size".as_ptr().cast()
    }
    #[inline(always)]
    pub(crate) fn keys(&self) -> *const crate::keycodes::KeyHost {
        &raw const reovim_key_host
    }
    #[inline(always)]
    pub(crate) fn wild_character(&self) -> *mut i64 {
        (&raw mut p_wc).cast()
    }
    #[inline(always)]
    pub(crate) fn wild_character_mapping(&self) -> *mut i64 {
        (&raw mut p_wcm).cast()
    }
    #[inline(always)]
    pub(crate) fn winbar_global(&self) -> *mut *mut u8 {
        (&raw mut p_wbr).cast()
    }
    #[inline(always)]
    pub(crate) fn secure_error(&self) -> *const u8 {
        c"E523: Not allowed here".as_ptr().cast()
    }
    #[inline(always)]
    pub(crate) fn unknown_option_error(&self) -> *const u8 {
        c"E518: Unknown option".as_ptr().cast()
    }
    #[inline(always)]
    pub(crate) fn current_context(&self) -> *const OptionContext {
        (&raw mut current_sctx).cast_const().cast()
    }
    #[inline(always)]
    pub(crate) fn arabic_shape(&self) -> *const i32 {
        (&raw const p_arshape).cast()
    }
    #[inline(always)]
    pub(crate) fn terminal_bidi(&self) -> *const i32 {
        (&raw const p_tbidi).cast()
    }
    #[inline(always)]
    pub(crate) fn short_message_abbreviations(&self) -> *const u8 {
        c"rmlw".as_ptr().cast()
    }
    #[inline(always)]
    pub(crate) fn wildoption_flags(&self) -> *const u32 {
        ((&raw mut wop_flags).cast_const()).cast()
    }
    #[inline(always)]
    pub(crate) fn fuzzy_blocked_contexts(&self) -> *const i32 {
        FUZZY_BLOCKED_CONTEXTS.as_ptr()
    }
    #[inline(always)]
    pub(crate) fn completion_contexts(&self) -> *const i32 {
        COMPLETION_CONTEXTS.as_ptr()
    }
    #[inline(always)]
    pub(crate) fn completion_commands(&self) -> *const i32 {
        COMPLETION_COMMANDS.as_ptr()
    }
    #[inline(always)]
    pub(crate) fn file_ignore_case(&self) -> *const i32 {
        (&raw const p_fic).cast()
    }
    #[inline(always)]
    pub(crate) fn mbyte(&self) -> *const crate::value::mbyte::MbyteHost {
        (&raw const reovim_mbyte_host).cast()
    }
    #[inline(always)]
    pub(crate) fn cmdline_offsets(&self) -> *const usize {
        CMDLINE_OFFSETS.as_ptr()
    }
    #[inline(always)]
    pub(crate) fn cmdline_stars(&self) -> *const i32 {
        (&raw const cmdline_star).cast()
    }
    #[inline(always)]
    pub(crate) fn cmdline_silent(&self) -> *const bool {
        ((&raw mut cmd_silent).cast_const()).cast()
    }
    #[inline(always)]
    pub(crate) fn cmdline_window_type(&self) -> *const i32 {
        ((&raw mut cmdwin_type).cast_const()).cast()
    }
    #[inline(always)]
    pub(crate) fn cmdline_window_level(&self) -> *const i32 {
        ((&raw mut cmdwin_level).cast_const()).cast()
    }
    #[inline(always)]
    pub(crate) fn text_lock(&self) -> *const i32 {
        (&raw mut textlock).cast_const().cast()
    }
    #[inline(always)]
    pub(crate) fn all_buffer_lock(&self) -> *const i32 {
        ((&raw mut allbuf_lock).cast_const()).cast()
    }
    #[inline(always)]
    pub(crate) fn locked_buffer_error(&self) -> *const u8 {
        c"E788: Not allowed to edit another buffer now"
            .as_ptr()
            .cast()
    }
    #[inline(always)]
    pub(crate) fn locked_all_buffer_error(&self) -> *const u8 {
        c"E811: Not allowed to change buffer information now"
            .as_ptr()
            .cast()
    }
    #[inline(always)]
    pub(crate) fn key_typed(&self) -> *const bool {
        (&raw mut KeyTyped).cast_const().cast()
    }
    #[inline(always)]
    pub(crate) fn exmode_active(&self) -> *const bool {
        ((&raw mut exmode_active).cast_const()).cast()
    }
    #[inline(always)]
    pub(crate) fn message_lines_left(&self) -> *mut i32 {
        (&raw mut lines_left).cast()
    }
    #[inline(always)]
    pub(crate) fn message_no_more(&self) -> *mut bool {
        (&raw mut msg_no_more).cast()
    }
    #[inline(always)]
    pub(crate) fn skip_redraw(&self) -> *mut bool {
        ((&raw const skip_redraw).cast_mut()).cast()
    }
    #[inline(always)]
    pub(crate) fn cmdline_redrawing(&self) -> *mut bool {
        (&raw mut redrawing_cmdline).cast()
    }
    #[inline(always)]
    pub(crate) fn cmdline_was_drawn(&self) -> *mut bool {
        (&raw mut cmdline_was_last_drawn).cast()
    }
    #[cfg(not(test))]
    #[inline(always)]
    pub(crate) fn unicode_property(&self) -> crate::unicode::Property {
        crate::value::mbyte::retired::reovim_unicode_property
    }
    #[cfg(test)]
    #[inline(always)]
    pub(crate) fn unicode_property(&self) -> crate::unicode::Property {
        unsafe extern "C" fn test_prop(_c: i32) -> u32 {
            0
        }
        test_prop
    }
    #[inline(always)]
    pub(crate) fn option_completion_variables(&self) -> *const *const c_void {
        COMPLETION_VARIABLES.0.as_ptr()
    }
    #[inline(always)]
    pub(crate) fn option_trailing_error(&self) -> *const u8 {
        c"E488: Trailing characters".as_ptr().cast()
    }
    #[inline(always)]
    pub(crate) fn wildmenu_enabled(&self) -> *const i32 {
        ((&raw mut p_wmnu).cast_const()).cast()
    }
    #[inline(always)]
    pub(crate) fn wild_ignore_case(&self) -> *const i32 {
        (&raw const p_wic).cast()
    }
    #[inline(always)]
    pub(crate) fn completion_too_many(&self) -> *const u8 {
        c"E77: Too many file names".as_ptr().cast()
    }
    #[inline(always)]
    pub(crate) fn wildmenu_showing(&self) -> *mut i32 {
        (&raw const wild_menu_showing).cast_mut().cast()
    }
    #[inline(always)]
    pub(crate) fn wildmenu_saved_status(&self) -> *mut i32 {
        (&raw mut save_p_ls).cast()
    }
    #[inline(always)]
    pub(crate) fn wildmenu_saved_height(&self) -> *const i32 {
        ((&raw mut save_p_wmh).cast_const()).cast()
    }
    #[inline(always)]
    pub(crate) fn star_literal_contexts(&self) -> *const i32 {
        STAR_LITERAL_CONTEXTS.as_ptr()
    }
    #[inline(always)]
    pub(crate) fn screen(&self) -> *const crate::screen::ScreenHost {
        (&raw const reovim_screen_host).cast()
    }
    #[inline(always)]
    pub(crate) fn completion_syntax(&self) -> *const crate::syntax::SyntaxHost {
        (&raw const reovim_syntax_host).cast()
    }
    #[inline(always)]
    pub(crate) fn completion_error_off(&self) -> *mut i32 {
        (&raw mut emsg_off).cast()
    }
    #[inline(always)]
    pub(crate) fn completion_message_silent(&self) -> *mut i32 {
        (&raw mut msg_silent).cast()
    }
    #[inline(always)]
    pub(crate) fn completion_ignore_case(&self) -> *const i32 {
        ((&raw mut p_ic).cast_const()).cast()
    }
    #[inline(always)]
    pub(crate) fn completion_smart_case(&self) -> *const i32 {
        ((&raw mut p_scs).cast_const()).cast()
    }
    #[inline(always)]
    pub(crate) fn completion_search(&self) -> *const crate::search::patterns::SearchHost {
        &raw const reovim_search_host
    }
    #[inline(always)]
    pub(crate) fn completion_special_contexts(&self) -> *const i32 {
        COMPLETION_SPECIAL_CONTEXTS.as_ptr()
    }
    #[inline(always)]
    pub(crate) fn completion_search_last(&self) -> *const i32 {
        (&raw const search_last_line).cast()
    }
    #[inline(always)]
    pub(crate) fn completion_interrupt(&self) -> *mut bool {
        (&raw mut got_int).cast()
    }
    #[inline(always)]
    pub(crate) fn cmdline_paste_mode(&self) -> *const i32 {
        (&raw mut p_paste).cast_const().cast()
    }
    #[inline(always)]
    pub(crate) fn cmdline_no_abbreviation(&self) -> *const bool {
        ((&raw mut no_abbr).cast_const()).cast()
    }
    #[inline(always)]
    pub(crate) fn cmdline_wildmode(&self) -> *const *mut u8 {
        ((&raw mut p_wim).cast_const()).cast()
    }
    #[inline(always)]
    pub(crate) fn cmdline_wildmode_flags(&self) -> *mut u8 {
        (&raw mut wim_flags).cast()
    }
    #[inline(always)]
    pub(crate) fn cmdline_wildmode_values(&self) -> *const u8 {
        CMDLINE_WILDMODE_VALUES.as_ptr()
    }
    #[inline(always)]
    pub(crate) fn completion_command_ids(&self) -> *const i32 {
        COMPLETION_COMMAND_IDS.as_ptr()
    }
    #[inline(always)]
    pub(crate) fn completion_message_didany(&self) -> *mut bool {
        (&raw mut msg_didany).cast()
    }
    #[inline(always)]
    pub(crate) fn search_address_offsets(&self) -> *const usize {
        SEARCH_ADDRESS_OFFSETS.as_ptr()
    }
    #[inline(always)]
    pub(crate) fn search_incremental(&self) -> *const i32 {
        ((&raw mut p_is).cast_const()).cast()
    }
    #[inline(always)]
    pub(crate) fn search_match_lines(&self) -> *const i32 {
        ((&raw mut search_match_lines).cast_const()).cast()
    }
    #[inline(always)]
    pub(crate) fn search_match_end(&self) -> *const i32 {
        ((&raw mut search_match_endcol).cast_const()).cast()
    }
    #[inline(always)]
    pub(crate) fn search_highlight_match(&self) -> *mut bool {
        (&raw mut highlight_match).cast()
    }
    #[inline(always)]
    pub(crate) fn search_highlight_option(&self) -> *const i32 {
        (&raw const p_hls).cast()
    }
    #[inline(always)]
    pub(crate) fn search_highlight_disabled(&self) -> *const bool {
        ((&raw mut no_hlsearch).cast_const()).cast()
    }
    #[inline(always)]
    pub(crate) fn completion_expression(&self) -> *const crate::value::expression::ExpressionHost {
        (&raw const reovim_expression_host).cast()
    }
    #[inline(always)]
    pub(crate) fn cmdline_trigger_key(&self) -> *const u8 {
        CMDLINE_TRIGGER_KEY.as_ptr()
    }
    #[inline(always)]
    pub(crate) fn command_normal_busy(&self) -> *const i32 {
        ((&raw mut ex_normal_busy).cast_const()).cast()
    }
    #[inline(always)]
    pub(crate) fn command_typeahead_length(&self) -> *const i32 {
        ((&raw const typebuf).cast_mut()).wrapping_add(24).cast()
    }
    #[inline(always)]
    pub(crate) fn command_redirect_off(&self) -> *mut bool {
        (&raw mut redir_off).cast()
    }
    #[inline(always)]
    pub(crate) fn command_quit_more(&self) -> *mut bool {
        (&raw mut quit_more).cast()
    }
    #[inline(always)]
    pub(crate) fn command_did_error(&self) -> *mut i32 {
        (&raw mut did_emsg).cast()
    }
    #[inline(always)]
    pub(crate) fn command_mouse_release_keys(&self) -> *const i32 {
        COMMAND_MOUSE_RELEASE_KEYS.as_ptr()
    }
    #[inline(always)]
    pub(crate) fn command_preview_option(&self) -> *const *mut u8 {
        (&raw const p_icm).cast()
    }
    #[inline(always)]
    pub(crate) fn command_evaluator(
        &self,
    ) -> *const crate::value::expression::evaluator::EvaluatorHost {
        (&raw const reovim_evaluator_host).cast()
    }
    #[inline(always)]
    pub(crate) fn cmdline_history_layout(&self) -> *const usize {
        CMDLINE_HISTORY_LAYOUT.as_ptr()
    }
    #[inline(always)]
    pub(crate) fn cmdline_history_keys(&self) -> *const i32 {
        CMDLINE_HISTORY_KEYS.as_ptr()
    }
    #[inline(always)]
    pub(crate) fn cmdline_no_mapping(&self) -> *mut i32 {
        (&raw mut no_mapping).cast()
    }
    #[inline(always)]
    pub(crate) fn cmdline_allow_keys(&self) -> *mut i32 {
        (&raw mut allow_keys).cast()
    }
    #[inline(always)]
    pub(crate) fn cmdline_error_displayed(&self) -> *mut bool {
        (&raw mut emsg_on_display).cast()
    }
    #[inline(always)]
    pub(crate) fn cmdline_delete_keys(&self) -> *const i32 {
        CMDLINE_DELETE_KEYS.as_ptr()
    }
    #[inline(always)]
    pub(crate) fn cmdpreview_height(&self) -> *const i64 {
        (&raw const p_cwh).cast()
    }
    #[inline(always)]
    pub(crate) fn cmdpreview_modifiers(&self) -> *mut c_void {
        (&raw mut cmdmod).cast()
    }
    #[inline(always)]
    pub(crate) fn cmdpreview_errors_off(&self) -> *mut i32 {
        (&raw mut emsg_off).cast()
    }
    #[inline(always)]
    pub(crate) fn cmdpreview_errors_silent(&self) -> *mut i32 {
        (&raw mut emsg_silent).cast()
    }
    #[inline(always)]
    pub(crate) fn cmdline_color_utf8_lengths(&self) -> *const u8 {
        (&raw const crate::value::mbyte::retired::utf8len_tab_zero).cast()
    }
    #[inline(always)]
    pub(crate) fn completion_argument_flags(&self) -> *const u32 {
        COMPLETION_ARGUMENT_FLAGS.as_ptr()
    }
    #[inline(always)]
    pub(crate) fn completion_argument_commands(&self) -> *const i32 {
        COMPLETION_ARGUMENT_COMMANDS.as_ptr()
    }
    #[inline(always)]
    pub(crate) fn completion_status(&self) -> *const crate::statusline::StatusHost {
        (&raw const crate::statusline::retired::reovim_status_host).cast()
    }
    #[inline(always)]
    pub(crate) fn completion_message_grid_view(&self) -> *mut c_void {
        (&raw mut msg_grid_adj).cast()
    }
    #[inline(always)]
    pub(crate) fn completion_default_grid_view(&self) -> *mut c_void {
        (&raw mut default_gridview).cast()
    }
    #[inline(always)]
    pub(crate) fn cmdline_register_executing(&self) -> *const bool {
        ((&raw mut exec_from_reg).cast_const()).cast()
    }
    #[inline(always)]
    pub(crate) fn cmdline_message_didout(&self) -> *mut bool {
        (&raw mut msg_didout).cast()
    }
    #[inline(always)]
    pub(crate) fn cmdline_input_options_error(&self) -> *const u8 {
        c"E5050: {opts} must be the only argument".as_ptr().cast()
    }
    #[inline(always)]
    pub(crate) fn completion_scripts(&self) -> *const crate::garray::GArray {
        (&raw mut script_items).cast_const()
    }
    #[inline(always)]
    pub(crate) fn completion_context_rules(&self) -> *const crate::completion::CommandContextRule {
        COMPLETION_CONTEXT_RULES.as_ptr()
    }
    #[inline(always)]
    pub(crate) fn completion_context_user_commands(&self) -> *const i32 {
        COMPLETION_CONTEXT_USER_COMMANDS.as_ptr()
    }
    #[inline(always)]
    pub(crate) fn cmdline_execute_keys(&self) -> *const i32 {
        CMDLINE_EXECUTE_KEYS.as_ptr()
    }
    #[inline(always)]
    pub(crate) fn cmdline_key_stuffed(&self) -> *const i32 {
        (&raw const KeyStuffed).cast()
    }
    #[inline(always)]
    pub(crate) fn cmdline_global_busy(&self) -> *const i32 {
        ((&raw mut global_busy).cast_const()).cast()
    }
    #[inline(always)]
    pub(crate) fn cmdline_popup_finish(&self) -> *const bool {
        (&raw mut pum_want).wrapping_byte_add(9).cast()
    }
    #[inline(always)]
    pub(crate) fn cmdline_escape_option(&self) -> u8 {
        120
    }
    #[inline(always)]
    pub(crate) fn cmdline_rtl(&self) -> *const bool {
        (&raw const cmdmsg_rl).cast()
    }
    #[inline(always)]
    pub(crate) fn cmdline_key_rules(&self) -> *const crate::completion::CommandKeyRule {
        CMDLINE_KEY_RULES.as_ptr()
    }
    #[inline(always)]
    pub(crate) fn cmdline_modifier_mask(&self) -> *mut i32 {
        (&raw mut mod_mask).cast()
    }
    #[inline(always)]
    pub(crate) fn cmdline_allow_reverse(&self) -> *const i32 {
        ((&raw mut p_ari).cast_const()).cast()
    }
    #[inline(always)]
    pub(crate) fn cmdline_recursion_error(&self) -> *const u8 {
        c"E169: Command too recursive".as_ptr().cast()
    }
    #[inline(always)]
    pub(crate) fn cmdline_enter_constants(&self) -> *const i32 {
        CMDLINE_ENTER_CONSTANTS.as_ptr()
    }
    #[inline(always)]
    pub(crate) fn cmdline_last_command(&self) -> *mut *mut u8 {
        (&raw mut new_last_cmdline).cast()
    }
    #[inline(always)]
    pub(crate) fn cmdline_tabline(&self) -> *const *mut u8 {
        (&raw const p_tal).cast()
    }
    #[inline(always)]
    pub(crate) fn cmdline_shell_backslashes(&self) -> bool {
        false
    }
    #[inline(always)]
    pub(crate) fn cmdwin_height(&self) -> *const i64 {
        (&raw const p_cwh).cast()
    }
    #[inline(always)]
    pub(crate) fn cmdwin_constants(&self) -> *const i32 {
        CMDWIN_CONSTANTS.as_ptr()
    }
}

pub static REOVIM_OPTION_HOST: SyncWrap<OptionHost> = SyncWrap(OptionHost(0));

#[cfg(test)]
mod storage_alignment_tests {
    fn layout_of<T>(_: *const T) -> (usize, usize) {
        (core::mem::align_of::<T>(), core::mem::size_of::<T>())
    }

    /// `lcs_chars` is accessed as `ListChars` (through `LIST_CHAR_STATE`), whose pointer
    /// fields need pointer alignment; its storage must guarantee it, not leave it to the
    /// linker's placement.
    #[test]
    fn lcs_chars_storage_is_aligned_for_list_chars() {
        let (align, size) = layout_of(&raw const super::lcs_chars);
        assert!(align >= core::mem::align_of::<crate::options::ListChars>());
        assert_eq!(size, core::mem::size_of::<crate::options::ListChars>());
    }
}
