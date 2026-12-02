//! Retired `eval/funcs.c` (REOVIM_RUST_CORE): the builtin function table (embedded by
//! `build.rs` from `funcs.generated.h`), its lookup and call entry points, and the table
//! wrappers whose host is defined outside `eval/funcs.c`. The wrappers and host tables that
//! belong to one builtin module live in that module's `*_funcs_retired.rs` child.
#![allow(non_upper_case_globals)]
use super::*;
use core::ffi::{CStr, c_void};

/// `EvalFuncData`: a union of pointers, passed by value to every builtin.
pub use crate::value::abi_types::EvalFuncData as Data;

/// `VimLFunc`.
pub type Function = unsafe extern "C" fn(*mut Value, *mut Value, Data);

/// `EvalFuncDef` (`eval/funcs.h`); `function` is NULL only in the sentinel entry.
#[repr(C)]
pub struct Def {
    name: *const u8,
    min_argc: u8,
    max_argc: u8,
    base_arg: u8,
    fast: bool,
    function: Option<Function>,
    data: Data,
}

#[repr(transparent)]
pub(super) struct Functions<const N: usize>([Def; N]);
// SAFETY: the table and the strings and functions it names are never written.
unsafe impl<const N: usize> Sync for Functions<N> {}

const MAX_FUNC_ARGS: u8 = 20;
const NULL_DATA: Data = Data { null: ptr::null() };
const SENTINEL: Def = Def {
    name: ptr::null(),
    min_argc: 0,
    max_argc: 0,
    base_arg: 0,
    fast: false,
    function: None,
    data: NULL_DATA,
};

// Without `REOVIM_EVAL_FUNCS` (plain `cargo`), the generated table is only the sentinel.
#[allow(dead_code, unused_mut, clippy::let_and_return)]
mod table {
    use super::*;
    /// `MsgpackRpcRequestHandler` (`api/private/dispatch.h`); only its size is used, to address
    /// `method_handlers[i]`.
    #[repr(C)]
    struct RequestHandler {
        name: *const u8,
        function: *const c_void,
        fast: bool,
        ret_alloc: bool,
    }

    const fn def(name: &CStr, min: u8, max: u8, base: u8, fast: bool, f: Function, d: Data) -> Def {
        Def {
            name: name.as_ptr().cast(),
            min_argc: min,
            max_argc: max,
            base_arg: base,
            fast,
            function: Some(f),
            data: d,
        }
    }
    /// `{ .api_handler = &method_handlers[index] }`.
    const fn api(index: usize) -> Data {
        Data {
            api_handler: (&raw const method_handlers)
                .cast::<RequestHandler>()
                .wrapping_add(index)
                .cast(),
        }
    }
    include!(concat!(env!("OUT_DIR"), "/eval_funcs.rs"));
    pub(super) fn positions() -> &'static [u8] {
        &POSITIONS
    }
    pub(super) fn ranges() -> *const u16 {
        RANGES.as_ptr().cast()
    }
    /// Link stub for `cargo test -p reovim-state`: the real table lives in `reovim-ui`.
    #[cfg(test)]
    #[unsafe(export_name = "method_handlers")]
    static METHOD_HANDLERS_TEST_STUB: [usize; 1] = [0];
    // Link stubs for `cargo test -p reovim-state`: these table entries now live in upper crates.
    #[cfg(test)]
    mod link_test_stubs {
        #[allow(unused_imports)]
        use super::*;
        crate::upcall_link_test_stubs! {
            f_assert_beeps(*mut Value, *mut Value, Data);
            f_assert_equal(*mut Value, *mut Value, Data);
            f_assert_equalfile(*mut Value, *mut Value, Data);
            f_assert_exception(*mut Value, *mut Value, Data);
            f_assert_fails(*mut Value, *mut Value, Data);
            f_assert_false(*mut Value, *mut Value, Data);
            f_assert_inrange(*mut Value, *mut Value, Data);
            f_assert_match(*mut Value, *mut Value, Data);
            f_assert_nobeep(*mut Value, *mut Value, Data);
            f_assert_notequal(*mut Value, *mut Value, Data);
            f_assert_notmatch(*mut Value, *mut Value, Data);
            f_assert_report(*mut Value, *mut Value, Data);
            f_assert_true(*mut Value, *mut Value, Data);
            f_cindent(*mut Value, *mut Value, Data);
            f_complete(*mut Value, *mut Value, Data);
            f_complete_add(*mut Value, *mut Value, Data);
            f_complete_check(*mut Value, *mut Value, Data);
            f_complete_info(*mut Value, *mut Value, Data);
            f_digraph_get(*mut Value, *mut Value, Data);
            f_digraph_getlist(*mut Value, *mut Value, Data);
            f_digraph_set(*mut Value, *mut Value, Data);
            f_digraph_setlist(*mut Value, *mut Value, Data);
            f_getchar(*mut Value, *mut Value, Data);
            f_getcharmod(*mut Value, *mut Value, Data);
            f_getcharstr(*mut Value, *mut Value, Data);
            f_getmousepos(*mut Value, *mut Value, Data);
            f_hasmapto(*mut Value, *mut Value, Data);
            f_histadd(*mut Value, *mut Value, Data);
            f_histdel(*mut Value, *mut Value, Data);
            f_histget(*mut Value, *mut Value, Data);
            f_histnr(*mut Value, *mut Value, Data);
            f_indent(*mut Value, *mut Value, Data);
            f_last_buffer_nr(*mut Value, *mut Value, Data);
            f_lispindent(*mut Value, *mut Value, Data);
            f_maparg(*mut Value, *mut Value, Data);
            f_mapcheck(*mut Value, *mut Value, Data);
            f_maplist(*mut Value, *mut Value, Data);
            f_mapset(*mut Value, *mut Value, Data);
            f_preinserted(*mut Value, *mut Value, Data);
            f_rpcstart(*mut Value, *mut Value, Data);
            f_rpcstop(*mut Value, *mut Value, Data);
            f_screenpos(*mut Value, *mut Value, Data);
            f_termopen(*mut Value, *mut Value, Data);
            f_test_garbagecollect_now(*mut Value, *mut Value, Data);
            f_test_write_list_log(*mut Value, *mut Value, Data);
            f_virtcol2col(*mut Value, *mut Value, Data);
        }
    }
}

/// `functions`, the builtin table `reovim_remaining_builtin_host` names.
pub(crate) const BUILTIN_FUNCTIONS: *const Builtin = (&raw const table::FUNCTIONS).cast();

/// `kRetObject`, `kRetNilBool` (`LuaRetMode`), `kObjectTypeBoolean`.
pub(crate) const K_RET_OBJECT: i32 = 0;
pub(crate) const K_RET_NIL_BOOL: i32 = 1;
pub(crate) const K_OBJECT_TYPE_BOOLEAN: i32 = 1;

/// The constants the ported `eval/funcs.c` callbacks and wrappers use, in the order the
/// verification test names them.
pub static reovim_funcs_native_constants: [i64; 18] = [
    K_RET_OBJECT as i64,
    K_RET_NIL_BOOL as i64,
    K_OBJECT_TYPE_BOOLEAN as i64,
    MAX_FUNC_ARGS as i64,
    size_of::<Def>() as i64,
    search_builtins::search_builtins_funcs_retired::K_OPT_CPOPTIONS as i64,
    search_builtins::search_builtins_funcs_retired::K_OPT_VAL_TYPE_STRING as i64,
    job_environment::job_environment_funcs_retired::VV_SEND_SERVER as i64,
    remaining_builtins::remaining_builtins_funcs_retired::EXPAND_SIZE as i64,
    capture::capture_funcs_retired::LIST_FLAGS as i64,
    channel_builtins::channel_builtins_funcs_retired::PROC_STATUS as i64,
    channel_builtins::channel_builtins_funcs_retired::PROC_STOPPED_TIME as i64,
    crate::value::builtin::builtin_funcs_retired::SIGINT as i64,
    input_builtins::input_builtins_funcs_retired::K_UI_MESSAGES as i64,
    registers::registers_funcs_retired::YREG_YANK as i64,
    registers::registers_funcs_retired::DELETION_REGISTER as i64,
    registers::registers_funcs_retired::STAR_REGISTER as i64,
    registers::registers_funcs_retired::PLUS_REGISTER as i64,
];

/// The C globals and functions the retired `eval/funcs.c` hosts and callbacks name.
pub mod native {
    #![allow(non_upper_case_globals, non_snake_case)]
    use super::*;
    use crate::allocation::Arena;
    pub(crate) use crate::command::ex_docmd_retired::do_cmdline_cmd;
    pub(crate) use crate::command::ex_docmd_retired::eval_vars;
    pub(crate) use crate::completion::ex_getln_retired::c_text_locked as text_locked;
    pub(crate) use crate::completion::ex_getln_retired::c_text_locked_msg as text_locked_msg;
    pub(crate) use crate::completion::retired::ExpandCleanup;
    pub(crate) use crate::completion::retired::ExpandInit;
    pub(crate) use crate::completion::retired::ExpandOne;
    use crate::decoration::{ApiDict, ApiError};
    pub(crate) use crate::event::channel::reovim_channel_close_native;
    pub(crate) use crate::event::channel::reovim_channel_find_native;
    pub(crate) use crate::event::channel::reovim_channel_from_stdio_native;
    pub(crate) use crate::event::channel::reovim_channel_send_native;
    pub(crate) use crate::event::channel::retired::channel_connect;
    pub(crate) use crate::event::rpc_channel::retired::get_client_info;
    pub(crate) use crate::event::rpc_channel::retired::rpc_send_call;
    pub(crate) use crate::event::rpc_channel::retired::rpc_send_event;
    pub(crate) use crate::event::watchers::time_watcher_init;
    pub(crate) use crate::event::watchers::time_watcher_start;
    pub(crate) use crate::event::watchers::time_watcher_stop;
    pub(crate) use crate::ffi::libc_ext::atoi;
    pub(crate) use crate::ffi::libc_ext::{mktime, strftime, strtoul, time};
    #[cfg(windows)]
    pub(crate) use crate::ffi::win32::{CloseHandle, DebugBreakProcess, OpenProcess};
    pub(crate) use crate::foundations::memory_retired::reovim_allocation_host;
    pub(crate) use crate::highlight_group::boundary::syn_name2id;
    pub(crate) use crate::highlight_group::retired::get_highlight_name_ext;
    pub(crate) use crate::highlight_group::retired::highlight_color;
    pub(crate) use crate::highlight_group::retired::highlight_exists;
    pub(crate) use crate::highlight_group::retired::highlight_has_attr;
    pub(crate) use crate::highlight_group::retired::syn_get_final_id;
    pub(crate) use crate::upcalls_l5_input::reovim_upcall_l5i_st_get_mode as get_mode;
    pub(crate) use crate::upcalls_l5_input::reovim_upcall_l5i_st_get_was_safe_state as get_was_safe_state;
    pub(crate) use crate::upcalls_l5_input::reovim_upcall_l5i_st_virtual_active as virtual_active;
    pub(crate) use crate::upcalls_l5_input::{
        reovim_upcall_l5i_compl_active as ins_compl_active,
        reovim_upcall_l5i_reg_format_type as format_reg_type,
        reovim_upcall_l5i_reg_get_contents as get_reg_contents,
        reovim_upcall_l5i_reg_get_type as get_reg_type,
        reovim_upcall_l5i_reg_get_unname as get_unname_register,
        reovim_upcall_l5i_reg_op_set_previous as op_reg_set_previous,
        reovim_upcall_l5i_reg_write_contents_ex as write_reg_contents_ex,
        reovim_upcall_l5i_reg_write_contents_lst as write_reg_contents_lst,
    };
    pub(crate) unsafe extern "C-unwind" fn get_yank_register(
        regname: i32,
        mode: i32,
    ) -> *mut crate::value::abi_types::YankRegister {
        // SAFETY: link-time L5 register lookup returning YankRegister pointer.
        unsafe { crate::upcalls_l5_input::reovim_upcall_l5i_reg_get_yank(regname, mode).cast() }
    }
    pub(crate) use crate::keycodes::retired::entry_vim_strsave_escape_ks as vim_strsave_escape_ks;
    pub(crate) use crate::menu::retired::get_menu_cmd_modes;
    pub(crate) use crate::menu::retired::menu_get;
    pub(crate) use crate::message::msg_putchar;
    pub(crate) use crate::options::strings::free_string_option;
    pub(crate) use crate::os_time::entry_os_hrtime as os_hrtime;
    pub(crate) use crate::paths::retired::entry_concat_fnames_realloc as concat_fnames_realloc;
    pub(crate) use crate::paths::retired::entry_vim_full_name as vim_FullName;
    pub(crate) use crate::profile_retired::{profile_end, profile_start};
    pub(crate) use crate::search::patterns::retired::entry_last_csearch as last_csearch;
    pub(crate) use crate::search::patterns::retired::entry_last_csearch_forward as last_csearch_forward;
    pub(crate) use crate::search::patterns::retired::entry_last_csearch_until as last_csearch_until;
    pub(crate) use crate::search::patterns::retired::reovim_search_host;
    pub(crate) use crate::spell::incoming::reovim_spell_soundfold_direct;
    pub(crate) use crate::spell::retired::entry_spell_suggest_list as spell_suggest_list;
    pub(crate) use crate::startup::globals_retired::IObuff;
    pub(crate) use crate::startup::globals_retired::NameBuff;
    pub(crate) use crate::startup::globals_retired::Rows;
    pub(crate) use crate::startup::globals_retired::called_emsg;
    pub(crate) use crate::startup::globals_retired::capture_ga;
    pub(crate) use crate::startup::globals_retired::cmdline_row;
    pub(crate) use crate::startup::globals_retired::cmdline_star;
    pub(crate) use crate::startup::globals_retired::curtab;
    pub(crate) use crate::startup::globals_retired::did_emsg;
    pub(crate) use crate::startup::globals_retired::e_api_error;
    pub(crate) use crate::startup::globals_retired::e_buffer_is_not_loaded;
    pub(crate) use crate::startup::globals_retired::e_invalid_column_number_nr;
    pub(crate) use crate::startup::globals_retired::e_invalid_line_number_nr;
    pub(crate) use crate::startup::globals_retired::e_invarg2;
    pub(crate) use crate::startup::globals_retired::e_invargNval;
    pub(crate) use crate::startup::globals_retired::e_invargval;
    pub(crate) use crate::startup::globals_retired::empty_string_option;
    pub(crate) use crate::startup::globals_retired::emsg_noredir;
    pub(crate) use crate::startup::globals_retired::emsg_silent;
    pub(crate) use crate::startup::globals_retired::firstwin;
    pub(crate) use crate::startup::globals_retired::got_int;
    pub(crate) use crate::startup::globals_retired::lastbuf;
    pub(crate) use crate::startup::globals_retired::lines_left;
    pub(crate) use crate::startup::globals_retired::main_loop;
    pub(crate) use crate::startup::globals_retired::mouse_row;
    pub(crate) use crate::startup::globals_retired::msg_col;
    pub(crate) use crate::startup::globals_retired::msg_row;
    pub(crate) use crate::startup::globals_retired::msg_scroll;
    pub(crate) use crate::startup::globals_retired::msg_silent;
    pub(crate) use crate::startup::globals_retired::on_print;
    pub(crate) use crate::startup::globals_retired::p_cpo;
    pub(crate) use crate::startup::globals_retired::p_magic;
    pub(crate) use crate::startup::globals_retired::p_sel;
    pub(crate) use crate::startup::globals_retired::p_spk;
    pub(crate) use crate::startup::globals_retired::p_tgc;
    pub(crate) use crate::startup::globals_retired::p_verbose;
    pub(crate) use crate::startup::globals_retired::p_wic;
    pub(crate) use crate::startup::globals_retired::p_ws;
    pub(crate) use crate::startup::globals_retired::redir_off;
    pub(crate) use crate::startup::globals_retired::reg_executing;
    pub(crate) use crate::startup::globals_retired::reg_recorded;
    pub(crate) use crate::startup::globals_retired::reg_recording;
    pub(crate) use crate::startup::globals_retired::skip_update_topline;
    pub(crate) use crate::startup::globals_retired::starting;
    pub(crate) use crate::startup::globals_retired::stdin_isatty;
    pub(crate) use crate::startup::globals_retired::stdout_isatty;
    pub(crate) use crate::startup::globals_retired::virtual_op;
    pub(crate) use crate::startup::globals_retired::windowsVersion;
    pub(crate) use crate::storage::buffer_retired::buflist_findnr;
    pub(crate) use crate::storage::buffer_retired::buflist_findpat;
    pub(crate) use crate::storage::memline::native::ml_find_line_or_offset;
    pub(crate) use crate::storage::memline::native::ml_get;
    pub(crate) use crate::storage::memline::native::ml_get_len;
    pub(crate) use crate::storage::memline::native::ml_get_pos;
    pub(crate) use crate::storage::memline::native::recover_names;
    pub(crate) use crate::storage::memline::native::swapfile_dict;
    pub(crate) use crate::tag::retired::get_tags;
    pub(crate) use crate::text::case_compare::strcasecmp;
    pub(crate) use crate::text::case_compare::strncasecmp;
    pub(crate) use crate::text::strings_retired::strcase_save;
    pub(crate) use crate::text::strings_retired::vim_strsave_shellescape;
    pub(crate) use crate::upcalls_l5_edit::reovim_upcall_l5e_i_get_sw_value as get_sw_value;
    pub(crate) use crate::upcalls_l5_edit::reovim_upcall_l5e_i_get_sw_value_col as get_sw_value_col;
    pub(crate) use crate::upcalls_l5_edit::reovim_upcall_l5e_m_setpcmark as setpcmark;
    pub(crate) use crate::upcalls_l5_edit::reovim_upcall_l5e_op_reset_lbr as reset_lbr;
    pub(crate) use crate::upcalls_l5_edit::reovim_upcall_l5e_op_restore_lbr as restore_lbr;
    pub(crate) use crate::upcalls_l5_input::reovim_upcall_l5i_buf_using_script as using_script;
    pub(crate) use crate::upcalls_l5_input::reovim_upcall_l5i_buf_vgetc as vgetc;
    pub(crate) use crate::upcalls_l6_api::reovim_upcall_l6a_reovim_api_api_clear_error_native as reovim_api_api_clear_error_native;
    pub(crate) use crate::upcalls_l6_api::reovim_upcall_l6a_reovim_api_api_free_object_native as reovim_api_api_free_object_native;
    pub(crate) use crate::upcalls_l6_api::reovim_upcall_l6a_reovim_api_api_metadata_native as reovim_api_api_metadata_native;
    pub(crate) use crate::upcalls_l6_api::reovim_upcall_l6a_reovim_api_indirect_reovim_evaluator_input_feed as reovim_api_indirect_reovim_evaluator_input_feed;
    pub(crate) use crate::upcalls_l6_api::reovim_upcall_l6a_reovim_api_indirect_reovim_job_set_variable as reovim_api_indirect_reovim_job_set_variable;
    pub(crate) use crate::upcalls_l6_api::reovim_upcall_l6a_reovim_api_object_to_vim_native as reovim_api_object_to_vim_native;
    pub(crate) use crate::upcalls_l6_api::reovim_upcall_l6a_reovim_api_object_to_vim_take_luaref_native as reovim_api_object_to_vim_take_luaref_native;
    pub(crate) use crate::upcalls_l6_api::reovim_upcall_l6a_reovim_api_vim_to_object_native as reovim_api_vim_to_object_native;
    pub(crate) use crate::upcalls_l6_grid::reovim_upcall_l6g_grid_getchar as grid_getchar;
    pub(crate) use crate::upcalls_l6_grid::reovim_upcall_l6g_pum_set_event_info as pum_set_event_info;
    pub(crate) use crate::upcalls_l6_grid::reovim_upcall_l6g_pum_visible as pum_visible;
    pub(crate) use crate::upcalls_l6_grid::reovim_upcall_l6g_schar_from_char as schar_from_char;
    pub(crate) use crate::upcalls_l6_grid::reovim_upcall_l6g_schar_get as schar_get;
    pub(crate) use crate::upcalls_l6_grid::reovim_upcall_l6g_ui_comp_get_grid_at_coord as ui_comp_get_grid_at_coord;
    pub(crate) use crate::upcalls_l6_ui::reovim_upcall_l6u_busy_start as ui_busy_start;
    pub(crate) use crate::upcalls_l6_ui::reovim_upcall_l6u_busy_stop as ui_busy_stop;
    pub(crate) use crate::upcalls_l6_ui::reovim_upcall_l6u_current_col as ui_current_col;
    pub(crate) use crate::upcalls_l6_ui::reovim_upcall_l6u_current_row as ui_current_row;
    pub(crate) use crate::upcalls_l6_ui::reovim_upcall_l6u_flush as ui_flush;
    pub(crate) use crate::upcalls_l6_ui::reovim_upcall_l6u_gui_attached as ui_gui_attached;
    pub(crate) use crate::upcalls_l6_ui::reovim_upcall_l6u_has as ui_has;
    pub(crate) use crate::upcalls_l6_ui::reovim_upcall_l6u_rgb_attached as ui_rgb_attached;
    use crate::value::abi_types::{BlockDefinition, OperatorArguments};
    pub(crate) use crate::value::builtin::builtin_funcs_retired::reovim_builtin_host;
    pub(crate) use crate::value::context::ctx_size;
    pub(crate) use crate::value::context::kCtxAll;
    pub(crate) use crate::value::expression::evaluator::retired::hosts::reovim_gc_host;
    pub(crate) use crate::value::expression::evaluator::retired::hosts::reovim_lvalue_host;
    pub(crate) use crate::value::expression::evaluator::retired::hosts::reovim_position_host;
    pub(crate) use crate::value::expression::evaluator::retired::hosts::reovim_prompt_host;
    pub use crate::value::expression::evaluator::retired::hosts::reovim_provider_host;
    pub(crate) use crate::value::expression::evaluator::retired::hosts::reovim_system_host;
    pub(crate) use crate::value::expression::evaluator::retired::hosts::reovim_timer_host;
    pub(crate) use crate::value::expression::evaluator::userfunc::retired::reovim_user_function_host;
    pub(crate) use crate::value::expression::evaluator::vars::retired::entry_get_vim_var_str as get_vim_var_str;
    pub(crate) use crate::value::expression::evaluator::vars::retired::reovim_evaluator_host;
    pub(crate) use crate::value::expression::text::retired::reovim_text_host;
    pub(crate) use crate::value::mbyte::retired::mb_adjust_cursor;
    pub(crate) use crate::value::mbyte::retired::reovim_mbyte_host;
    pub(crate) use crate::value::mbyte::retired::utfc_ptr2len;
    pub(crate) use crate::value::typval_retired::entry_tv_dict_get_string as tv_dict_get_string;
    pub(crate) use crate::value::typval_retired::entry_tv_get_string as tv_get_string;
    pub(crate) use crate::value::typval_retired::entry_tv_get_string_chk as tv_get_string_chk;
    pub(crate) use crate::value::typval_retired::reovim_value_control_host;
    pub(crate) use crate::value::typval_retired::reovim_value_host;
    use context_builtins::Context;
    use remaining_builtins::TagCursor;
    use search_builtins::Arguments;

    #[inline]
    pub(crate) unsafe fn apply_autocmds(
        event: i32,
        fname: *mut u8,
        fname_io: *mut u8,
        force: bool,
        buf: *mut u8,
    ) -> bool {
        unsafe {
            crate::autocmd::apply_autocmds(event, fname.cast(), fname_io.cast(), force, buf.cast())
        }
    }
    #[inline]
    pub(crate) unsafe fn block_prep(
        oap: *mut OperatorArguments,
        bdp: *mut BlockDefinition,
        lnum: i32,
        is_del: bool,
    ) {
        unsafe {
            crate::upcalls_l5_edit::reovim_upcall_l5e_op_block_prep(
                oap.cast(),
                bdp.cast(),
                lnum,
                is_del,
            )
        }
    }
    #[inline]
    pub(crate) unsafe fn charwise_block_prep(
        start: crate::value::mbyte::Position,
        end: crate::value::mbyte::Position,
        bdp: *mut BlockDefinition,
        lnum: i32,
        inclusive: bool,
    ) {
        unsafe {
            crate::upcalls_l5_edit::reovim_upcall_l5e_op_charwise_block_prep(
                start,
                end,
                bdp.cast(),
                lnum,
                inclusive,
            )
        }
    }
    #[inline]
    pub(crate) unsafe fn buf_close_terminal(buf: *mut u8) {
        unsafe { crate::storage::buffer_retired::buf_close_terminal(buf.cast()) }
    }
    #[inline]
    pub(crate) unsafe fn check_cursor(wp: *mut u8) {
        unsafe { crate::upcalls_l5_cursor::reovim_upcall_l5c_check_cursor(wp.cast()) }
    }
    #[inline]
    pub(crate) unsafe fn ctx_free(ctx: *mut Context) {
        unsafe { crate::value::context::ctx_free(ctx.cast()) }
    }
    #[inline]
    pub(crate) unsafe fn ctx_from_dict(
        dict: ApiDict,
        ctx: *mut Context,
        err: *mut ApiError,
    ) -> i32 {
        unsafe { crate::value::context::ctx_from_dict(dict, ctx.cast(), err) }
    }
    #[inline]
    pub(crate) unsafe fn ctx_get(index: usize) -> *mut Context {
        unsafe { crate::value::context::ctx_get(index).cast() }
    }
    #[inline]
    pub(crate) unsafe fn ctx_restore(ctx: *mut Context, flags: i32) -> bool {
        unsafe { crate::value::context::ctx_restore(ctx.cast(), flags) }
    }
    #[inline]
    pub(crate) unsafe fn ctx_save(ctx: *mut Context, flags: i32) {
        unsafe { crate::value::context::ctx_save(ctx.cast(), flags) }
    }
    #[inline]
    pub(crate) unsafe fn ctx_to_dict(ctx: *mut Context, arena: *mut Arena) -> ApiDict {
        unsafe { crate::value::context::ctx_to_dict(ctx.cast(), arena) }
    }
    #[inline]
    pub(crate) unsafe fn decl(lp: *mut Position) -> i32 {
        unsafe { crate::storage::memline::native::decl(lp.cast()) }
    }
    #[inline]
    pub(crate) unsafe fn incl(lp: *mut Position) -> i32 {
        unsafe { crate::storage::memline::native::incl(lp.cast()) }
    }
    #[inline]
    pub(crate) unsafe fn do_cmdline(
        cmdline: *mut u8,
        fgetline: unsafe extern "C" fn(i32, *mut c_void, i32, bool) -> *mut u8,
        cookie: *mut c_void,
        flags: i32,
    ) -> i32 {
        unsafe {
            let f: unsafe extern "C-unwind" fn(i32, *mut c_void, i32, bool) -> *mut u8 =
                core::mem::transmute(fgetline);
            crate::command::ex_docmd_retired::do_cmdline(cmdline, Some(f), cookie, flags)
        }
    }
    #[inline]
    pub(crate) unsafe fn expand_filename(
        eap: *mut userfunc::ExCommand,
        cmdlinep: *mut *mut u8,
        errormsgp: *mut *const u8,
    ) -> i32 {
        unsafe {
            crate::command::ex_docmd_retired::expand_filename(eap.cast(), cmdlinep, errormsgp)
        }
    }
    #[inline]
    pub(crate) unsafe fn get_tagfname(tnp: *mut TagCursor, first: i32, buf: *mut u8) -> i32 {
        unsafe { crate::tag::retired::get_tagfname(tnp.cast(), first, buf) }
    }
    #[inline]
    pub(crate) unsafe fn tagname_free(tnp: *mut TagCursor) {
        unsafe { crate::tag::retired::tagname_free(tnp.cast()) }
    }
    #[inline]
    pub(crate) unsafe fn get_tagstack(wp: *mut u8, retdict: *mut Dict) {
        unsafe { crate::tag::retired::get_tagstack(wp.cast(), retdict) }
    }
    #[inline]
    pub(crate) unsafe fn set_tagstack(wp: *mut u8, dict: *const Dict, action: i32) -> i32 {
        unsafe { crate::tag::retired::set_tagstack(wp.cast(), dict, action) }
    }
    #[inline]
    pub(crate) unsafe fn getvvcol(
        wp: *mut u8,
        pos: *mut crate::value::mbyte::Position,
        start: *mut i32,
        cursor: *mut i32,
        end: *mut i32,
    ) {
        unsafe {
            crate::upcalls_l5_cursor::reovim_upcall_l5c_getvvcol(wp.cast(), pos, start, cursor, end)
        }
    }
    #[inline]
    pub(crate) unsafe fn ml_get_buf_len(buf: *mut u8, lnum: i32) -> i32 {
        unsafe { crate::storage::memline::native::ml_get_buf_len(buf.cast(), lnum) }
    }
    #[inline]
    pub(crate) unsafe fn ml_open(buf: *mut u8) -> i32 {
        unsafe { crate::storage::memline::native::ml_open(buf.cast()) }
    }
    #[inline]
    pub(crate) unsafe fn multiqueue_free(queue: *mut c_void) {
        unsafe { crate::event::multiqueue::entry_multiqueue_free(queue.cast()) }
    }
    #[inline]
    pub(crate) unsafe fn multiqueue_new(
        on_put: unsafe extern "C" fn(*mut c_void, *mut c_void),
        data: *mut c_void,
    ) -> *mut c_void {
        unsafe {
            let f: unsafe extern "C" fn(*mut crate::event::multiqueue::Queue, *mut c_void) =
                core::mem::transmute(on_put);
            crate::event::multiqueue::entry_multiqueue_new(Some(f), data).cast()
        }
    }
    #[inline]
    pub(crate) unsafe fn multiqueue_process_events(queue: *mut c_void) {
        unsafe { crate::event::multiqueue::entry_multiqueue_process_events(queue.cast()) }
    }
    #[inline]
    pub(crate) unsafe fn multiqueue_replace_parent(queue: *mut c_void, new_parent: *mut c_void) {
        unsafe {
            crate::event::multiqueue::entry_multiqueue_replace_parent(
                queue.cast(),
                new_parent.cast(),
            )
        }
    }
    #[inline]
    pub(crate) unsafe fn reovim_channel_create_event_native(channel: *mut u8, source: *const u8) {
        unsafe { crate::event::channel::reovim_channel_create_event_native(channel.cast(), source) }
    }
    #[inline]
    #[allow(clippy::too_many_arguments)]
    pub(crate) unsafe fn reovim_channel_job_start_native(
        argv: *mut *mut u8,
        exepath: *const u8,
        on_stdout: CallbackReader,
        on_stderr: CallbackReader,
        on_exit: Callback,
        pty: bool,
        rpc: bool,
        overlapped: bool,
        detach: bool,
        stdin_mode: i32,
        cwd: *const u8,
        pty_width: u16,
        pty_height: u16,
        env: *mut Dict,
        status_out: *mut i64,
    ) -> *mut u8 {
        unsafe {
            crate::event::channel::reovim_channel_job_start_native(
                argv, exepath, on_stdout, on_stderr, on_exit, pty, rpc, overlapped, detach,
                stdin_mode, cwd, pty_width, pty_height, env, status_out,
            )
            .cast()
        }
    }
    #[inline]
    pub(crate) unsafe fn reovim_channel_incref_native(channel: *mut u8) {
        unsafe { crate::event::channel::reovim_channel_incref_native(channel.cast()) }
    }
    #[inline]
    pub(crate) unsafe fn reovim_channel_decref_native(channel: *mut u8) {
        unsafe { crate::event::channel::reovim_channel_decref_native(channel.cast()) }
    }
    #[inline]
    pub(crate) unsafe fn reovim_channel_terminal_alloc_native(buf: *mut u8, channel: *mut u8) {
        unsafe {
            crate::event::channel::reovim_channel_terminal_alloc_native(buf.cast(), channel.cast())
        }
    }
    #[inline]
    pub(crate) unsafe fn reovim_spell_language_parse_direct(wp: *mut u8) -> *mut u8 {
        unsafe { crate::spell::language::reovim_spell_language_parse_direct(wp.cast()) }
    }
    #[inline]
    #[allow(clippy::too_many_arguments)]
    pub(crate) unsafe fn searchit(
        win: *mut u8,
        buf: *mut c_void,
        pos: *mut Position,
        end_pos: *mut Position,
        dir: i32,
        pat: *mut u8,
        patlen: usize,
        count: i64,
        options: i32,
        pat_use: i32,
        extra_arg: *mut Arguments,
    ) -> i32 {
        unsafe {
            crate::search::patterns::retired::entry_searchit(
                win.cast(),
                buf,
                pos.cast(),
                end_pos.cast(),
                dir,
                pat,
                patlen,
                count as i32,
                options,
                pat_use,
                extra_arg.cast(),
            )
        }
    }
    #[inline]
    pub(crate) unsafe fn setfname(
        buf: *mut u8,
        ffname: *mut u8,
        sfname: *mut u8,
        message: bool,
    ) -> i32 {
        unsafe { crate::storage::buffer_retired::setfname(buf.cast(), ffname, sfname, message) }
    }
    #[inline]
    pub(crate) unsafe fn setmark_pos(
        c: i32,
        pos: *mut Position,
        fnum: i32,
        fpos: *mut c_void,
    ) -> i32 {
        unsafe {
            crate::upcalls_l5_edit::reovim_upcall_l5e_m_setmark_pos(
                c,
                pos.cast(),
                fnum,
                fpos.cast(),
            )
        }
    }
    #[inline]
    pub(crate) unsafe fn win_col_off(wp: *mut u8) -> i32 {
        unsafe { crate::upcalls_l5_cursor::reovim_upcall_l5c_win_col_off(wp.cast()) }
    }
    #[inline]
    pub(crate) unsafe fn cursor_pos_info(dict: *mut Dict) {
        unsafe { crate::upcalls_l5_edit::reovim_upcall_l5e_op_cursor_pos_info(dict.cast()) }
    }
    #[inline]
    pub(crate) unsafe fn multiqueue_empty(queue: *mut c_void) -> bool {
        unsafe { crate::event::multiqueue::entry_multiqueue_empty(queue.cast()) }
    }
    #[inline]
    pub(crate) unsafe fn reovim_spell_navigation_move_direct(
        wp: *mut u8,
        dir: i32,
        allwords: i32,
        curline: bool,
        attrp: *mut i32,
    ) -> usize {
        unsafe {
            crate::spell::incoming::reovim_spell_navigation_move_direct(
                wp.cast(),
                dir,
                allwords,
                curline,
                attrp,
            )
        }
    }
    #[inline]
    pub(crate) unsafe fn reovim_spell_lookup_check_direct(
        wp: *mut u8,
        ptr: *mut u8,
        attrp: *mut i32,
        capcol: *mut i32,
        docount: bool,
    ) -> usize {
        unsafe {
            crate::spell::incoming::reovim_spell_lookup_check_direct(
                wp.cast(),
                ptr,
                attrp,
                capcol,
                docount,
            )
        }
    }
    #[inline]
    pub(crate) unsafe fn time_watcher_close(
        watcher: *mut c_void,
        cb: unsafe extern "C" fn(*mut c_void, *mut c_void),
    ) {
        unsafe { crate::event::watchers::time_watcher_close(watcher, Some(cb)) }
    }
    pub(crate) use crate::decoration_provider::reovim_message_core_host;
    pub(crate) use crate::message::retired::msg::{
        do_dialog, msg_clr_eos, msg_ext_set_kind, msg_puts, msg_scroll_flush, msg_start,
        str2special_save, verb_msg,
    };
    pub use crate::options::retired::REOVIM_OPTION_HOST as reovim_option_host;
    #[cfg(unix)]
    pub(crate) use crate::os_pty::pty_proc_resize;
    #[cfg(windows)]
    pub(crate) use crate::os_win_pty::pty_proc_resize;
    pub(crate) use crate::startup::globals_retired::State;
    pub(crate) use crate::startup::globals_retired::autocmd_busy;
    pub(crate) use crate::startup::globals_retired::curbuf;
    pub(crate) use crate::startup::globals_retired::curwin;
    pub(crate) use crate::startup::globals_retired::e_invarg;
    pub(crate) use crate::startup::globals_retired::emsg_off;
    pub(crate) use crate::startup::globals_retired::msg_scrolled;
    #[cfg(windows)]
    pub(crate) use crate::startup::globals_retired::p_csl;
    pub(crate) use crate::startup::globals_retired::typebuf;
    pub(crate) use crate::startup::globals_retired::vgetc_busy;
    pub(crate) use crate::startup::globals_retired::vim_ignored;
    pub(crate) use crate::startup::globals_retired::wild_menu_showing;
    pub(crate) use crate::upcalls_l5_input::reovim_upcall_l5i_prompt_for_input as prompt_for_input;
    /// `STRICMP(a, b)` (`vim_stricmp`, BACKSLASH_IN_FILENAME builds).
    #[cfg(windows)]
    pub(crate) unsafe fn vim_stricmp(a: *const u8, b: *const u8) -> i32 {
        unsafe { crate::text::reovim_vim_strnicmp(a, b, usize::MAX) }
    }
    #[cfg(windows)]
    pub(crate) use crate::text::reovim_vim_strnicmp as vim_strnicmp;
    pub(crate) unsafe extern "C" fn find_win_by_nr_or_id(a0: *mut Value) -> *mut u8 {
        unsafe { crate::value::window::eval_retired::find_win_by_nr_or_id(a0).cast() }
    }
    pub(crate) unsafe extern "C" fn win_id2wp_tp(a0: i32, a1: *mut *mut c_void) -> *mut u8 {
        unsafe { crate::value::window::eval_retired::win_id2wp_tp(a0, a1).cast() }
    }
    pub(crate) unsafe extern "C" fn get_syntax_info(a0: *mut i32) -> i32 {
        unsafe { crate::syntax::entry_get_syntax_info(a0) }
    }
    pub(crate) unsafe extern "C" fn loop_on_put(a0: *mut c_void, a1: *mut c_void) {
        unsafe { crate::event::loop_state::entry_loop_on_put(a0.cast(), a1) }
    }
    pub(crate) unsafe extern "C" fn loop_poll_events(a0: *mut c_void, a1: i64) -> bool {
        unsafe { crate::event::loop_state::entry_loop_poll_events(a0, a1) }
    }
    pub(crate) unsafe extern "C" fn proc_stop(a0: *mut c_void) {
        unsafe { crate::event::proc::entry_proc_stop(a0) }
    }
    pub(crate) unsafe extern "C" fn proc_wait(a0: *mut c_void, a1: i32, a2: *mut c_void) -> i32 {
        unsafe { crate::event::proc::entry_proc_wait(a0, a1, a2.cast()) }
    }
    pub(crate) unsafe extern "C" fn server_address_list(a0: *mut usize) -> *mut *mut u8 {
        unsafe { crate::event::server::entry_server_address_list(a0) }
    }
    pub(crate) unsafe extern "C" fn syn_get_id(
        a0: *mut u8,
        a1: i32,
        a2: i32,
        a3: i32,
        a4: *mut bool,
        a5: i32,
    ) -> i32 {
        unsafe { crate::syntax::entry_syn_get_id(a0.cast(), a1, a2, a3, a4, a5) }
    }
    pub(crate) unsafe extern "C" fn syn_get_stack_item(a0: i32) -> i32 {
        unsafe { crate::syntax::entry_syn_get_stack_item(a0) }
    }
    pub(crate) unsafe extern "C" fn syn_get_sub_char() -> i32 {
        unsafe { crate::syntax::entry_syn_get_sub_char() }
    }
    pub(crate) unsafe extern "C" fn syntax_present(a0: *mut c_void) -> bool {
        unsafe { crate::syntax::entry_syntax_present(a0) }
    }
    pub(crate) unsafe extern "C" fn find_decl(
        a0: *mut u8,
        a1: usize,
        a2: bool,
        a3: bool,
        a4: i32,
    ) -> bool {
        unsafe {
            crate::upcalls_l5_input::reovim_upcall_l5i_nm_find_decl(a0.cast(), a1, a2, a3, a4)
        }
    }
    pub(crate) unsafe extern "C" fn profile_msg(a0: u64) -> *const u8 {
        unsafe { crate::profile_retired::profile_msg(a0) }
    }
    pub(crate) unsafe extern "C" fn terminal_buf(a0: *const u8) -> i32 {
        unsafe { crate::upcalls_l6_grid::reovim_upcall_l6g_terminal_buf(a0.cast_mut().cast()) }
    }
    pub(crate) unsafe extern "C" fn terminal_open(a0: *mut *mut u8, a1: *mut u8) {
        unsafe { crate::upcalls_l6_grid::reovim_upcall_l6g_terminal_open(a0.cast(), a1.cast()) }
    }
    pub(crate) unsafe extern "C" fn terminal_running(a0: *const u8) -> bool {
        unsafe { crate::upcalls_l6_grid::reovim_upcall_l6g_terminal_running(a0.cast_mut().cast()) }
    }
    pub(crate) unsafe extern "C" fn unadjust_for_sel_inner(
        a0: *mut crate::value::mbyte::Position,
    ) -> bool {
        unsafe { crate::upcalls_l5_input::reovim_upcall_l5i_nm_unadjust_for_sel_inner(a0.cast()) }
    }
    pub(crate) use crate::environment::stdpaths::entry_get_appname as get_appname;
    pub(crate) use crate::environment::stdpaths::entry_get_xdg_home as get_xdg_home;
    pub(crate) use crate::value::buffer::retired::entry_find_buffer as find_buffer;
    pub(crate) unsafe extern "C" fn has_nvim_version(a0: *const u8) -> bool {
        unsafe { crate::version::retired::has_nvim_version(a0.cast()) }
    }
    pub(crate) use crate::version::retired::has_vim_patch;
    pub(crate) unsafe extern "C" fn home_replace(
        a0: *const u8,
        a1: *const u8,
        a2: *mut u8,
        a3: usize,
        a4: bool,
    ) -> usize {
        unsafe { crate::environment::home::home_replace_c(a0.cast(), a1, a2, a3, a4) }
    }
    pub(crate) use crate::environment::access::reovim_os_getenv as os_getenv;
    pub(crate) use crate::environment::identity::os_get_hostname;
    pub(crate) use crate::environment::identity::reovim_os_get_pid as os_get_pid;
    pub(crate) use crate::environment::reovim_os_copy_fullenv as os_copy_fullenv;
    pub(crate) use crate::environment::reovim_os_free_fullenv as os_free_fullenv;
    pub(crate) use crate::environment::reovim_os_get_fullenv_size as os_get_fullenv_size;
    pub(crate) use crate::filesystem::reovim_os_isdir as os_isdir;
    pub(crate) use crate::os_libcall::entry_os_libcall as os_libcall;
    pub(crate) unsafe extern "C" fn os_localtime_r(a0: *const i64, a1: *mut c_void) -> *mut c_void {
        unsafe { crate::os_time::entry_os_localtime_r(a0.cast(), a1) }
    }
    pub(crate) use crate::environment::stdpaths::entry_stdpaths_get_xdg_var as stdpaths_get_xdg_var;
    pub(crate) use crate::filesystem::operations::reovim_os_setperm as os_setperm;
    pub(crate) use crate::options::option_retired::c_set_option_value_give_err as set_option_value_give_err;
    pub(crate) use crate::os_shell::argv::entry_shell_free_argv as shell_free_argv;
    pub(crate) use crate::os_time::entry_os_strptime as os_strptime;
    pub(crate) unsafe extern "C" fn vim_env_iter(
        a0: i8,
        a1: *const u8,
        a2: *const c_void,
        a3: *mut *const u8,
        a4: *mut usize,
    ) -> *const c_void {
        unsafe {
            crate::environment::reovim_vim_env_iter(a0 as core::ffi::c_char, a1, a2.cast(), a3, a4)
                .cast()
        }
    }
    pub(crate) use crate::environment::access::reovim_vim_setenv_ext as vim_setenv_ext;
    pub(crate) use crate::environment::access::reovim_vim_unsetenv_ext as vim_unsetenv_ext;
}
use native::*;

/// Defines the `eval/funcs.c` table wrappers `f_X(argvars, rettv, fptr)` that forward to
/// `target(host, argvars, rettv)` (or, after `@last`, `target(argvars, rettv, host)`).
macro_rules! builtin_wrappers {
    (@nohost; $($c:ident => $target:path),* $(,)?) => {$(
        /// # Safety
        /// The retired `eval/funcs.c` table wrapper; arguments as for every builtin.
        #[unsafe(no_mangle)]
        pub unsafe extern "C" fn $c(
            args: *mut $crate::value::Value,
            ret: *mut $crate::value::Value,
            _: $crate::value::expression::evaluator::funcs_retired::Data,
        ) {
            unsafe { $target(args, ret) }
        }
    )*};
    ($host:expr; $($c:ident => $target:path),* $(,)?) => {$(
        /// # Safety
        /// The retired `eval/funcs.c` table wrapper; arguments as for every builtin.
        #[unsafe(no_mangle)]
        pub unsafe extern "C" fn $c(
            args: *mut $crate::value::Value,
            ret: *mut $crate::value::Value,
            _: $crate::value::expression::evaluator::funcs_retired::Data,
        ) {
            unsafe { $target($host, args, ret) }
        }
    )*};
    (@last $host:expr; $($c:ident => $target:path),* $(,)?) => {$(
        /// # Safety
        /// The retired `eval/funcs.c` table wrapper; arguments as for every builtin.
        #[unsafe(no_mangle)]
        pub unsafe extern "C" fn $c(
            args: *mut $crate::value::Value,
            ret: *mut $crate::value::Value,
            _: $crate::value::expression::evaluator::funcs_retired::Data,
        ) {
            unsafe { $target(args, ret, $host) }
        }
    )*};
}
pub(crate) use builtin_wrappers;

/// `semsg_multiline(kind, format, ...)`, formatting through the Rust message formatter.
pub(crate) unsafe fn semsg_multiline(
    kind: &CStr,
    format: &CStr,
    args: &[crate::message::FormatArg],
) -> bool {
    unsafe {
        let h = &raw const reovim_message_core_host;
        if crate::message::reovim_emsg_not_now(h) != 0 {
            return true;
        }
        crate::message::format_to_buf(
            (*h).multiline_buffer(),
            (*h).multiline_capacity(),
            format.as_ptr().cast(),
            args,
        );
        crate::message::reovim_semsg_multiline(kind.as_ptr().cast(), h)
    }
}

/// `get_list_line()`: the `getline` callback `execute()` runs a List through.
pub(crate) unsafe extern "C" fn get_list_line(
    c: i32,
    cookie: *mut c_void,
    indent: i32,
    concat: bool,
) -> *mut u8 {
    unsafe { reovim_get_list_line(&raw const reovim_evaluator_host, c, cookie, indent, concat) }
}

// Exported entry points (funcs.c's non-static functions).

/// # Safety
/// As the C function: `name` is NUL terminated.
pub unsafe extern "C" fn find_internal_func(name: *const u8) -> *const Def {
    let positions = table::positions();
    unsafe {
        remaining_builtins::reovim_remaining_find_internal(
            name,
            BUILTIN_FUNCTIONS,
            positions.as_ptr(),
            positions.len(),
            table::ranges(),
        )
        .cast()
    }
}

/// # Safety
/// As the C function: `fdef` is an entry of the builtin table.
pub unsafe extern "C" fn check_internal_func(fdef: *const Def, argcount: i32) -> i32 {
    unsafe { reovim_check_internal_func(&raw const reovim_evaluator_host, fdef.cast(), argcount) }
}

/// # Safety
/// As the C function.
pub unsafe extern "C" fn call_internal_func(
    fname: *const u8,
    argcount: i32,
    argvars: *mut Value,
    rettv: *mut Value,
) -> i32 {
    unsafe {
        reovim_call_internal_func(
            &raw const reovim_evaluator_host,
            fname,
            argcount,
            argvars,
            rettv,
        )
    }
}

/// # Safety
/// As the C function.
pub unsafe extern "C" fn call_internal_method(
    fname: *const u8,
    argcount: i32,
    argvars: *mut Value,
    rettv: *mut Value,
    basetv: *mut Value,
) -> i32 {
    unsafe {
        reovim_call_internal_method(
            &raw const reovim_evaluator_host,
            fname,
            argcount,
            argvars,
            rettv,
            basetv,
        )
    }
}

/// # Safety
/// As the C function: `xp` is the live completion context.
pub unsafe extern "C" fn get_expr_name(xp: *mut c_void, idx: i32) -> *mut u8 {
    unsafe { reovim_get_expr_name(&raw const reovim_evaluator_host, xp, idx) }
}

/// `float_op_wrapper()`: the table entry of every `float_func` builtin.
///
/// # Safety
/// `fptr.float_func` is the entry's math function.
pub unsafe extern "C" fn float_op_wrapper(args: *mut Value, ret: *mut Value, fptr: Data) {
    unsafe {
        crate::value::expression::reovim_float_op_wrapper(
            &raw const reovim_expression_host,
            args,
            ret,
            fptr.float_func,
        )
    }
}

/// `"setcharsearch()"` function.
///
/// # Safety
/// As every builtin.
pub unsafe extern "C" fn f_setcharsearch(args: *mut Value, _: *mut Value, _: Data) {
    unsafe { crate::search::patterns::reovim_f_setcharsearch(args, &raw const reovim_search_host) }
}

builtin_wrappers!(&raw const reovim_evaluator_host;
    f_call => reovim_f_call,
    f_char2nr => reovim_f_char2nr,
    f_copy => builtins::reovim_f_copy,
    f_dictwatcheradd => reovim_f_dictwatcheradd,
    f_dictwatcherdel => reovim_f_dictwatcherdel,
    f_escape => reovim_f_escape,
    f_eval => reovim_f_eval,
    f_exists => reovim_f_exists,
    f_flatten => builtins::reovim_f_flatten,
    f_flattennew => builtins::reovim_f_flattennew,
    f_funcref => builtins::reovim_f_funcref,
    f_function => builtins::reovim_f_function,
    f_get => reovim_f_get,
    f_id => builtins::reovim_f_id,
    f_json_decode => reovim_f_json_decode,
    f_json_encode => builtins::reovim_f_json_encode,
    f_luaeval => reovim_f_luaeval,
    f_matchbufline => reovim_f_matchbufline,
    f_match => builtins::reovim_f_match,
    f_matchend => builtins::reovim_f_matchend,
    f_matchlist => builtins::reovim_f_matchlist,
    f_matchstr => builtins::reovim_f_matchstr,
    f_matchstrlist => reovim_f_matchstrlist,
    f_matchstrpos => builtins::reovim_f_matchstrpos,
    f_max => builtins::reovim_f_max,
    f_min => builtins::reovim_f_min,
    f_msgpackdump => reovim_f_msgpackdump,
    f_msgpackparse => reovim_f_msgpackparse,
    f_printf => reovim_f_printf,
    f_rand => reovim_f_rand,
    f_split => reovim_f_split,
    f_str2float => reovim_f_str2float,
    f_submatch => reovim_f_submatch,
    f_substitute => reovim_f_substitute,
);

builtin_wrappers!(&raw const reovim_expression_host;
    f_abs => crate::value::expression::reovim_f_abs,
    f_and => crate::value::expression::reovim_f_and,
    f_atan2 => crate::value::expression::reovim_f_atan2,
    f_deepcopy => crate::value::expression::reovim_f_deepcopy,
    f_empty => crate::value::expression::reovim_f_empty,
    f_float2nr => crate::value::expression::reovim_f_float2nr,
    f_fmod => crate::value::expression::reovim_f_fmod,
    f_index => crate::value::expression::reovim_f_index,
    f_indexof => crate::value::expression::reovim_f_indexof,
    f_invert => crate::value::expression::reovim_f_invert,
    f_isinf => crate::value::expression::reovim_f_isinf,
    f_isnan => crate::value::expression::reovim_f_isnan,
    f_len => crate::value::expression::reovim_f_len,
    f_nr2char => crate::value::expression::reovim_f_nr2char,
    f_or => crate::value::expression::reovim_f_or,
    f_pow => crate::value::expression::reovim_f_pow,
    f_srand => crate::value::expression::reovim_f_srand,
    f_range => crate::value::expression::reovim_f_range,
    f_repeat => crate::value::expression::reovim_f_repeat,
    f_reduce => crate::value::expression::reovim_f_reduce,
    f_type => crate::value::expression::reovim_f_type,
    f_xor => crate::value::expression::reovim_f_xor,
);

builtin_wrappers!(&raw const reovim_gc_host; f_garbagecollect => gc::reovim_f_garbagecollect);
builtin_wrappers!(&raw const reovim_lvalue_host; f_islocked => lvalue::reovim_f_islocked);
builtin_wrappers!(&raw const reovim_provider_host;
    f_py3eval => provider::reovim_f_py3eval,
    f_perleval => provider::reovim_f_perleval,
    f_rubyeval => provider::reovim_f_rubyeval,
);
builtin_wrappers!(&raw const reovim_timer_host;
    f_timer_info => timer::reovim_f_timer_info,
    f_timer_pause => timer::reovim_f_timer_pause,
    f_timer_start => timer::reovim_f_timer_start,
    f_timer_stop => timer::reovim_f_timer_stop,
    f_timer_stopall => timer::reovim_f_timer_stopall,
);
builtin_wrappers!(&raw const reovim_prompt_host;
    f_prompt_getprompt => prompt::reovim_f_prompt_getprompt,
    f_prompt_getinput => prompt::reovim_f_prompt_getinput,
);
