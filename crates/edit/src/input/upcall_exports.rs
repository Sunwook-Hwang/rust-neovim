//! L5 (`value::normal_mode` and `input`) link-time downcall shims.
use crate::input as inp;
use crate::input::buffer as ib;
use crate::input::buffer::retired as ibr;
use crate::input::clipboard as icb;
use crate::input::os as ios;
use crate::input::os::retired as iosr;
use crate::input::state as ist;
use crate::value::abi_types::OperatorArguments;
use crate::value::normal_mode as nm;
use crate::value::normal_mode::retired as nmr;
use core::ffi::{c_char, c_void};
use reovim_base::typed_refs::{LiveWindow, LiveWindowMut};
type B = bool;
type N = i32;
type V = *mut c_void;
type U = *const u8;
macro_rules! e {
    // For a definition that is itself a safe `fn` over scalars: a caller has nothing to uphold.
    (safe $n:ident, ($($a:ident : $t:ty),* $(,)?) $(-> $r:ty)?, $b:expr) => {
        #[unsafe(export_name = stringify!($n))]
        pub extern "C-unwind" fn $n($($a: $t),*) $(-> $r)? {
            $b
        }
    };
    ($n:ident, ($($a:ident : $t:ty),* $(,)?) -> $r:ty, $b:expr) => {
        #[unsafe(export_name = stringify!($n))]
        #[allow(clippy::too_many_arguments)]
        pub unsafe extern "C-unwind" fn $n($($a: $t),*) -> $r {
            // SAFETY: Caller obeys target L5 normal_mode/input ABI contract; static host is a singleton.
            unsafe { $b }
        }
    };
    ($n:ident, ($($a:ident : $t:ty),* $(,)?), $b:expr) => {
        #[unsafe(export_name = stringify!($n))]
        #[allow(clippy::too_many_arguments)]
        pub unsafe extern "C-unwind" fn $n($($a: $t),*) {
            // SAFETY: Caller obeys target L5 normal_mode/input ABI contract; static host is a singleton.
            unsafe { $b }
        }
    };
}
e!(
    safe reovim_upcall_l5i_nm_init_normal_cmds,
    (),
    nmr::entry_init_normal_cmds()
);
e!(safe reovim_upcall_l5i_nm_normal_enter, (a: B, b: B), nmr::entry_normal_enter(a, b));
e!(
    safe reovim_upcall_l5i_nm_end_visual_mode,
    (),
    nmr::entry_end_visual_mode()
);
e!(
    safe reovim_upcall_l5i_nm_reset_visual_and_resel,
    (),
    nmr::entry_reset_VIsual_and_resel()
);
e!(
    safe reovim_upcall_l5i_nm_reset_visual,
    (),
    nmr::entry_reset_VIsual()
);
e!(reovim_upcall_l5i_nm_find_ident_under_cursor, (a: *mut *mut c_char, b: N, c: *mut N) -> usize, nmr::entry_find_ident_under_cursor(a, b, c));
e!(safe reovim_upcall_l5i_nm_get_vtopline, (window: LiveWindow<'_>) -> N, nm::scrollbind::reovim_get_vtopline(window));
e!(safe reovim_upcall_l5i_nm_do_check_scrollbind, (a: B), nmr::entry_do_check_scrollbind(a));
e!(safe reovim_upcall_l5i_nm_check_scrollbind, (a: N, b: N), nm::scrollbind::direct::check_scrollbind(a, b));
e!(reovim_upcall_l5i_nm_find_decl, (a: *mut c_char, b: usize, c: B, d: B, e: N) -> B, nmr::entry_find_decl(a, b, c, d, e));
e!(reovim_upcall_l5i_nm_get_visual_text, (a: V, b: *mut *mut c_char, c: *mut usize) -> B, nmr::entry_get_visual_text(a, b, c));
e!(safe reovim_upcall_l5i_nm_may_start_select, (a: N), nmr::entry_may_start_select(a));
e!(reovim_upcall_l5i_nm_unadjust_for_sel_inner, (a: V) -> B, nmr::entry_unadjust_for_sel_inner(a.cast()));
e!(
    safe reovim_upcall_l5i_nm_set_cursor_for_append,
    (),
    nmr::entry_set_cursor_for_append_to_line()
);
e!(safe reovim_upcall_l5i_nm_normal_cmd, (operator: &mut OperatorArguments, b: B), nm::state::reovim_normal_cmd(operator, b));
e!(
    safe reovim_upcall_l5i_nm_clear_showcmd,
    (),
    nm::showcmd::reovim_clear_showcmd()
);
e!(safe reovim_upcall_l5i_nm_add_to_showcmd, (a: N) -> B, nm::showcmd::reovim_add_to_showcmd(a));
e!(reovim_upcall_l5i_nm_check_text_or_curbuf_locked, (a: V) -> B, nm::state::reovim_check_text_or_curbuf_locked(a.cast::<crate::input::buffer::OperatorArguments>().as_mut()));
e!(safe reovim_upcall_l5i_nm_do_nv_ident, (a: N, b: N), nm::ident::reovim_do_nv_ident(a, b));
e!(safe reovim_upcall_l5i_nm_cursor_line_len, () -> N, nmr::get_cursor_line_len());
e!(safe reovim_upcall_l5i_buf_beep_flush, (), ibr::beep_flush());
e!(safe reovim_upcall_l5i_buf_stuff_empty, () -> B, ibr::stuff_empty());
e!(safe reovim_upcall_l5i_buf_stuffchar_readbuff, (a: N), ib::reovim_stuff_char(a));
e!(safe reovim_upcall_l5i_buf_ins_char_typebuf, (a: N, b: N, c: B) -> N, ib::reovim_ins_char_typebuf(a, b, c));
e!(safe reovim_upcall_l5i_buf_typebuf_typed, () -> N, ibr::typebuf_typed());
e!(safe reovim_upcall_l5i_buf_vpeekc, () -> N, ibr::vpeekc());
e!(safe reovim_upcall_l5i_buf_vpeekc_any, () -> N, ib::reovim_vpeekc_any());
e!(safe reovim_upcall_l5i_buf_vungetc, (a: N), ib::reovim_vungetc(a));
e!(safe reovim_upcall_l5i_buf_vgetc, () -> N, ib::reovim_vgetc());
e!(safe reovim_upcall_l5i_buf_safe_vgetc, () -> N, ib::reovim_safe_vgetc());
e!(safe reovim_upcall_l5i_buf_plain_vgetc, () -> N, ib::plain_vgetc());
e!(safe reovim_upcall_l5i_buf_char_avail, () -> B, ib::reovim_char_avail());
e!(safe reovim_upcall_l5i_buf_flush_buffers, (a: N), ib::reovim_flush_buffers(a));
e!(safe reovim_upcall_l5i_buf_typeahead_noflush, (a: N), ib::reovim_typeahead_noflush(a));
e!(safe reovim_upcall_l5i_buf_map_execute_lua, (a: B, b: B) -> B, ib::reovim_map_execute_lua(a, b));
e!(safe reovim_upcall_l5i_os_breakcheck, (), ios::os_breakcheck());
e!(
    safe reovim_upcall_l5i_os_line_breakcheck,
    (),
    iosr::line_breakcheck()
);
e!(
    safe reovim_upcall_l5i_os_fast_breakcheck,
    (),
    iosr::fast_breakcheck()
);
e!(safe reovim_upcall_l5i_os_input_blocking, () -> B, iosr::input_blocking());
e!(safe reovim_upcall_l5i_os_input_available, () -> usize, ios::reovim_input_available());
e!(reovim_upcall_l5i_st_enter, (a: V), ist::reovim_state_enter(&mut *a.cast()));
e!(safe reovim_upcall_l5i_st_may_trigger_safestate, (a: B), ist::reovim_may_trigger_safestate(a));
e!(
    safe reovim_upcall_l5i_st_handle_k_event,
    (),
    ist::reovim_state_handle_k_event()
);
e!(
    safe reovim_upcall_l5i_st_may_trigger_modechanged,
    (),
    ist::reovim_may_trigger_modechanged()
);
e!(
    safe reovim_upcall_l5i_cb_start_batch,
    (),
    icb::start_batch_changes()
);
e!(safe reovim_upcall_l5i_cb_end_batch, (), icb::end_batch_changes());
e!(safe reovim_upcall_l5i_cb_save, () -> N, icb::reovim_clipboard_save());
e!(safe reovim_upcall_l5i_cb_restore, (a: N), icb::reovim_clipboard_restore(a));
e!(reovim_upcall_l5i_h_add, (a: N, b: U, c: usize, d: B, e: N), inp::reovim_add_to_history(a, b, c, d, e));
e!(safe reovim_upcall_l5i_h_len, () -> N, inp::reovim_history_length());
e!(safe reovim_upcall_l5i_h_idx_ptr, (a: N) -> *mut N, inp::reovim_history_index_pointer(a));
e!(safe reovim_upcall_l5i_h_table, (a: N) -> V, inp::reovim_history_table(a).cast());
e!(safe reovim_upcall_l5i_h_init, (), super::init_history());
e!(safe reovim_upcall_l5i_h_char2type, (a: N) -> N, inp::reovim_hist_char2type(a));
e!(reovim_upcall_l5i_os_input_ready, (a: V) -> B, ios::reovim_os_input_ready(a));
e!(
    safe reovim_upcall_l5i_os_veryfast_breakcheck,
    (),
    ios::reovim_veryfast_breakcheck()
);
e!(safe reovim_upcall_l5i_os_isatty, (a: N) -> B, iosr::os_isatty(a));
e!(safe reovim_upcall_l5i_os_char_avail, () -> B, iosr::os_char_avail());
e!(safe reovim_upcall_l5i_buf_using_script, () -> N, ibr::using_script());
e!(safe reovim_upcall_l5i_buf_typebuf_maplen, () -> N, ibr::typebuf_maplen());
e!(safe reovim_upcall_l5i_st_get_real_state, () -> N, ist::reovim_get_real_state());
e!(safe reovim_upcall_l5i_os_stop, (), ios::stop());
e!(
    safe reovim_upcall_l5i_buf_reset_redobuff,
    (),
    ib::reovim_reset_redobuff()
);
e!(safe reovim_upcall_l5i_buf_append_char_redobuff, (a: N), ib::reovim_append_char_to_redobuff(a));

use super::complete::{self as ic, retired as icr};
use super::digraph::{self as id, retired as idr};
use super::edit::{self as ie, retired as ier};
use super::mapping::{self as im, retired as imr};
use super::prompt::{self as ip, retired as ipr};
use super::register::{self as ir, retired as irr};
type CV = *const c_void;
e!(safe reovim_upcall_l5i_compl_active, () -> B, icr::ins_compl_active());
e!(safe reovim_upcall_l5i_compl_ctrl_x_mode, () -> N, ic::current_ctrl_x_mode());
e!(reovim_upcall_l5i_compl_find_line_end, (a: *mut u8) -> *mut u8, ic::reovim_find_line_end(a));
e!(reovim_upcall_l5i_compl_find_word_start, (a: *mut u8) -> *mut u8, ic::reovim_find_word_start(a));
e!(reovim_upcall_l5i_compl_find_word_end, (a: *mut u8) -> *mut u8, ic::reovim_find_word_end(a));
e!(safe reovim_upcall_l5i_compl_set_cpt_callbacks, (flags: N) -> N, ic::reovim_set_cpt_callbacks(flags));
e!(reovim_upcall_l5i_compl_set_buflocal_cpt, (a: V), icr::set_buflocal_cpt_callbacks(a));
e!(reovim_upcall_l5i_compl_set_buflocal_cfu, (a: V), icr::set_buflocal_cfu_callback(a));
e!(reovim_upcall_l5i_compl_set_buflocal_ofu, (a: V), icr::set_buflocal_ofu_callback(a));
e!(safe reovim_upcall_l5i_compl_status_sol, () -> B, icr::compl_status_sol());
e!(safe reovim_upcall_l5i_compl_len, () -> N, icr::ins_compl_len());
e!(safe reovim_upcall_l5i_compl_status_adding, () -> B, icr::compl_status_adding());
e!(safe reovim_upcall_l5i_compl_interrupted, () -> B, icr::ins_compl_interrupted());
e!(safe reovim_upcall_l5i_compl_ctrl_x_not_default, () -> B, icr::ctrl_x_mode_not_default());
e!(reovim_upcall_l5i_compl_add_infercase, (a: *mut u8, b: N, c: B, d: *mut u8, e: N, f: B, g: N) -> N, icr::ins_compl_add_infercase(a, b, c, d, e, f, g));
e!(safe reovim_upcall_l5i_compl_check_keys, (a: N, b: B), icr::ins_compl_check_keys(a, b));
e!(
    safe reovim_upcall_l5i_compl_free_stuff,
    (),
    ic::tail::reovim_free_insexpand_stuff()
);
e!(reovim_upcall_l5i_compl_set_ref_cpt, (a: V, b: N, c: N) -> B, icr::set_ref_in_cpt_callbacks(a.cast(), b, c));
e!(safe reovim_upcall_l5i_compl_set_ref_funcs, (a: N) -> B, icr::set_ref_in_insexpand_funcs(a));
e!(reovim_upcall_l5i_compl_clear_cpt, (a: V, b: N), ic::reovim_clear_cpt_callbacks(a.cast(), b));
e!(safe reovim_upcall_l5i_dig_get_for_char, (a: N) -> *mut u8, idr::get_digraph_for_char(a));
e!(safe reovim_upcall_l5i_dig_keymap_init, () -> *mut u8, idr::keymap_init());
e!(safe reovim_upcall_l5i_dig_list, (a: B), idr::listdigraphs(a));
#[unsafe(no_mangle)]
pub fn reovim_upcall_l5i_dig_put(definitions: &[u8]) {
    crate::input::digraph::reovim_putdigraph(definitions);
}
e!(safe reovim_upcall_l5i_dig_do, (a: N) -> N, id::reovim_do_digraph(a));
e!(safe reovim_upcall_l5i_dig_get, (a: B) -> N, id::reovim_get_digraph(a));
e!(reovim_upcall_l5i_dig_keymap_ga_clear, (a: V), id::reovim_keymap_ga_clear(&mut *a.cast()));
e!(reovim_upcall_l5i_prompt_for_input, (a: *mut u8, b: N, c: B, d: *mut B) -> N, ipr::prompt_for_input(a, b, c, d));
e!(reovim_upcall_l5i_prompt_ask_yesno, (a: U) -> N, ipr::ask_yesno(a));
e!(safe reovim_upcall_l5i_prompt_get_keystroke, (a: V) -> N, ip::reovim_get_keystroke(a));
/// Sets what the argument of the mapping command `command` completes to.
#[unsafe(no_mangle)]
pub fn reovim_upcall_l5i_map_set_context(
    xp: &reovim_base::expand::Expand,
    command: &core::ffi::CStr,
    argument: &core::ffi::CStr,
    force: B,
    abbreviation: B,
    unmap: B,
    command_index: N,
) {
    inp::mapping::set_context_in_map_cmd(
        xp,
        command,
        argument,
        force,
        abbreviation,
        unmap,
        command_index,
    );
}
e!(reovim_upcall_l5i_map_makemap, (a: V, b: V) -> N, imr::makemap(a, b));
e!(reovim_upcall_l5i_map_put_escstr, (a: V, b: U, c: N) -> N, imr::put_escstr(a, b, c));
pub use im::reovim_expand_mappings as reovim_upcall_l5i_map_expand;
e!(reovim_upcall_l5i_map_check_abbr, (a: N, b: *mut u8, c: N, d: N) -> B, imr::check_abbr(a, b, c, d));
e!(reovim_upcall_l5i_map_to_exists_mode, (a: U, b: N, c: B) -> B, imr::map_to_exists_mode(a, b, c));
e!(reovim_upcall_l5i_map_add, (a: *mut u8, b: *mut u8, c: N, d: B), im::entry::reovim_mapping_add(a, b, c, d));
e!(safe reovim_upcall_l5i_map_langmap_init, (), imr::langmap_init());
e!(reovim_upcall_l5i_map_clear_mode, (a: V, b: N, c: B, d: B), imr::map_clear_mode(a, b, c, d));
e!(safe reovim_upcall_l5i_map_langmap_adjust_mb, (a: N) -> N, imr::langmap_adjust_mb(a));
e!(safe reovim_upcall_l5i_reg_do_execreg, (a: N, b: N, c: N, d: N) -> N, irr::entry_do_execreg(a, b, c, d));
e!(reovim_upcall_l5i_reg_do_put, (a: N, b: V, c: N, d: N, e: N), irr::entry_do_put(a, b.cast(), c, d, e));
e!(safe reovim_upcall_l5i_reg_op_yank, (operator: &mut OperatorArguments, b: B) -> B, inp::register::op_yank(operator, b));
e!(reovim_upcall_l5i_reg_set_expr_line, (a: *mut u8), irr::entry_set_expr_line(a));
e!(safe reovim_upcall_l5i_reg_valid_yank, (a: N, b: B) -> B, irr::entry_valid_yank_reg(a, b));
e!(reovim_upcall_l5i_reg_write_contents, (a: N, b: U, c: isize, d: N), irr::entry_write_reg_contents(a, b, c, d));
e!(reovim_upcall_l5i_reg_write_contents_ex, (a: N, b: U, c: isize, d: B, e: N, f: N), irr::entry_write_reg_contents_ex(a, b, c, d, e, f));
e!(reovim_upcall_l5i_reg_write_contents_lst, (a: N, b: *mut *mut u8, c: B, d: N, e: N), irr::entry_write_reg_contents_lst(a, b, c, d, e));
e!(reovim_upcall_l5i_reg_get_spec, (a: N, b: *mut *mut u8, c: *mut B, d: B) -> B, irr::entry_get_spec_reg(a, b, c, d));
e!(safe reovim_upcall_l5i_reg_cmdline_paste, (a: N, b: B, c: B) -> B, irr::entry_cmdline_paste_reg(a, b, c));
e!(safe reovim_upcall_l5i_reg_get_expr, () -> N, irr::entry_get_expr_register());
e!(safe reovim_upcall_l5i_reg_get_expr_line, () -> *mut u8, irr::entry_get_expr_line());
e!(safe reovim_upcall_l5i_reg_default_name, () -> N, ir::get_default_register_name());
e!(
    safe reovim_upcall_l5i_reg_clear,
    (),
    ir::clear_registers()
);
e!(reovim_upcall_l5i_reg_format_type, (a: N, b: N, c: *mut u8, d: usize), irr::entry_format_reg_type(a, b, c, d));
e!(safe reovim_upcall_l5i_reg_get_contents, (a: N, b: N) -> V, irr::entry_get_reg_contents(a, b));
e!(reovim_upcall_l5i_reg_get_type, (a: N, b: *mut N) -> N, irr::entry_get_reg_type(a, b));
e!(safe reovim_upcall_l5i_reg_get_unname, () -> N, irr::entry_get_unname_register());
e!(safe reovim_upcall_l5i_reg_get_yank, (a: N, b: N) -> V, irr::entry_get_yank_register(a, b).cast());
e!(safe reovim_upcall_l5i_reg_op_set_previous, (a: i8) -> B, irr::entry_op_reg_set_previous(a as c_char));
e!(safe reovim_upcall_l5i_edit_beginline, (a: N), crate::input::edit::motion::reovim_beginline(a));
e!(safe reovim_upcall_l5i_edit_get_literal, (a: B) -> N, ier::entry_get_literal(a));
e!(safe reovim_upcall_l5i_edit_has_event, (a: N) -> B, ie::text::has_event(a));
e!(safe
    reovim_upcall_l5i_edit_free_last_insert,
    (),
    ier::entry_free_last_insert()
);
e!(safe reovim_upcall_l5i_edit_prompt_text, () -> *mut u8, ier::entry_prompt_text());
e!(reovim_upcall_l5i_edit_replace_push, (a: *mut u8, b: usize), ier::entry_replace_push(a, b));
e!(safe
    reovim_upcall_l5i_edit_replace_push_nul,
    (),
    ier::entry_replace_push_nul()
);
e!(reovim_upcall_l5i_edit_buf_prompt_text, (a: CV) -> *mut u8, ier::entry_buf_prompt_text(a));
e!(reovim_upcall_l5i_edit_cursor_down_inner, (a: V, b: N, c: B), ie::motion::move_down(LiveWindowMut::from_raw(a).expect("live window"), b, c));
e!(reovim_upcall_l5i_edit_cursor_up_inner, (a: V, b: N, c: B), ie::motion::move_up(LiveWindowMut::from_raw(a).expect("live window"), b, c));
e!(reovim_upcall_l5i_buf_open_scriptin, (a: *mut u8) -> B, ib::reovim_open_scriptin(core::ffi::CStr::from_ptr(a.cast())));
e!(
    safe reovim_upcall_l5i_buf_close_all_scripts,
    (),
    ib::reovim_close_all_scripts()
);
e!(safe reovim_upcall_l5i_os_input_start, (), ios::input_start());
#[unsafe(export_name = "reovim_upcall_l5i_buf_command_key_line")]
pub fn reovim_upcall_l5i_buf_command_key_line() -> Option<reovim_base::line_source::SourceLine> {
    ib::command_key_line()
}
#[unsafe(export_name = "reovim_upcall_l5i_buf_insert_typeahead")]
pub fn reovim_upcall_l5i_buf_insert_typeahead(
    keys: &[u8],
    noremap: i32,
    offset: usize,
    not_typed: bool,
    silent: bool,
) -> bool {
    ib::insert_typeahead(keys, noremap, offset, not_typed, silent)
}
