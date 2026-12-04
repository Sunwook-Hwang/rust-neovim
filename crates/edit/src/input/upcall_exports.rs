//! L5 (`value::normal_mode` and `input`) link-time downcall shims.
use crate::input as inp;
use crate::input::buffer as ib;
use crate::input::buffer::retired as ibr;
use crate::input::clipboard as icb;
use crate::input::os as ios;
use crate::input::os::retired as iosr;
use crate::input::state as ist;
use crate::value::normal_mode as nm;
use crate::value::normal_mode::retired as nmr;
use core::ffi::{c_char, c_void};
type B = bool;
type N = i32;
type V = *mut c_void;
type U = *const u8;
macro_rules! e {
    ($n:ident, ($($a:ident : $t:ty),* $(,)?) -> $r:ty, $b:expr) => {
        #[unsafe(export_name = stringify!($n))]
        #[allow(unused_unsafe, clippy::too_many_arguments)]
        pub unsafe extern "C-unwind" fn $n($($a: $t),*) -> $r {
            // SAFETY: Caller obeys target L5 normal_mode/input ABI contract; static host is a singleton.
            unsafe { $b }
        }
    };
    ($n:ident, ($($a:ident : $t:ty),* $(,)?), $b:expr) => {
        #[unsafe(export_name = stringify!($n))]
        #[allow(unused_unsafe, clippy::too_many_arguments)]
        pub unsafe extern "C-unwind" fn $n($($a: $t),*) {
            // SAFETY: Caller obeys target L5 normal_mode/input ABI contract; static host is a singleton.
            unsafe { $b }
        }
    };
}
e!(
    reovim_upcall_l5i_nm_init_normal_cmds,
    (),
    nmr::entry_init_normal_cmds()
);
e!(reovim_upcall_l5i_nm_normal_enter, (a: B, b: B), nmr::entry_normal_enter(a, b));
e!(
    reovim_upcall_l5i_nm_end_visual_mode,
    (),
    nmr::entry_end_visual_mode()
);
e!(
    reovim_upcall_l5i_nm_reset_visual_and_resel,
    (),
    nmr::entry_reset_VIsual_and_resel()
);
e!(
    reovim_upcall_l5i_nm_reset_visual,
    (),
    nmr::entry_reset_VIsual()
);
e!(reovim_upcall_l5i_nm_find_ident_under_cursor, (a: *mut *mut c_char, b: N, c: *mut N) -> usize, nmr::entry_find_ident_under_cursor(a, b, c));
e!(reovim_upcall_l5i_nm_get_vtopline, (a: V) -> N, nmr::entry_get_vtopline(a));
e!(reovim_upcall_l5i_nm_do_check_scrollbind, (a: B), nmr::entry_do_check_scrollbind(a));
e!(reovim_upcall_l5i_nm_check_scrollbind, (a: N, b: N), nm::scrollbind::direct::check_scrollbind(a, b));
e!(reovim_upcall_l5i_nm_find_decl, (a: *mut c_char, b: usize, c: B, d: B, e: N) -> B, nmr::entry_find_decl(a, b, c, d, e));
e!(reovim_upcall_l5i_nm_get_visual_text, (a: V, b: *mut *mut c_char, c: *mut usize) -> B, nmr::entry_get_visual_text(a, b, c));
e!(reovim_upcall_l5i_nm_may_start_select, (a: N), nmr::entry_may_start_select(a));
e!(reovim_upcall_l5i_nm_unadjust_for_sel_inner, (a: V) -> B, nmr::entry_unadjust_for_sel_inner(a.cast()));
e!(
    reovim_upcall_l5i_nm_set_cursor_for_append,
    (),
    nmr::entry_set_cursor_for_append_to_line()
);
e!(reovim_upcall_l5i_nm_normal_cmd, (a: V, b: B), nmr::entry_normal_cmd(a, b));
e!(
    reovim_upcall_l5i_nm_clear_showcmd,
    (),
    nm::showcmd::reovim_clear_showcmd(&raw const nmr::reovim_normal_mode_host)
);
e!(reovim_upcall_l5i_nm_add_to_showcmd, (a: N) -> B, nm::showcmd::reovim_add_to_showcmd(a, &raw const nmr::reovim_normal_mode_host));
e!(reovim_upcall_l5i_nm_check_text_or_curbuf_locked, (a: V) -> B, nm::state::reovim_check_text_or_curbuf_locked(a, &raw const nmr::reovim_normal_mode_host));
e!(reovim_upcall_l5i_nm_do_nv_ident, (a: N, b: N), nm::ident::reovim_do_nv_ident(a, b, &raw const nmr::reovim_normal_mode_host));
e!(reovim_upcall_l5i_nm_cursor_line_len, () -> N, nmr::get_cursor_line_len());
e!(reovim_upcall_l5i_nm_cursor_line_ptr, () -> *mut u8, nmr::get_cursor_line_ptr().cast());
e!(reovim_upcall_l5i_buf_beep_flush, (), ibr::beep_flush());
e!(reovim_upcall_l5i_buf_stuff_empty, () -> B, ibr::stuff_empty());
e!(reovim_upcall_l5i_buf_save_redobuff, (a: V), ibr::saveRedobuff(a.cast()));
e!(reovim_upcall_l5i_buf_restore_redobuff, (a: V), ibr::restoreRedobuff(a.cast()));
e!(reovim_upcall_l5i_buf_append_redobuff, (a: U), ibr::AppendToRedobuff(a));
e!(reovim_upcall_l5i_buf_append_redobuff_lit, (a: U, b: N), ibr::AppendToRedobuffLit(a, b));
e!(reovim_upcall_l5i_buf_stuff_readbuff, (a: U), ibr::stuffReadbuff(a));
e!(reovim_upcall_l5i_buf_stuff_readbuff_spec, (a: U), ib::reovim_stuffReadbuffSpec(a, &raw const ibr::reovim_input_buffer_host));
e!(reovim_upcall_l5i_buf_stuffchar_readbuff, (a: N), ib::reovim_stuffcharReadbuff(a, &raw const ibr::reovim_input_buffer_host));
e!(reovim_upcall_l5i_buf_ins_typebuf, (a: *mut u8, b: N, c: N, d: B, e: B) -> N, ibr::ins_typebuf(a, b, c, d, e));
e!(reovim_upcall_l5i_buf_ins_char_typebuf, (a: N, b: N, c: B) -> N, ib::reovim_ins_char_typebuf(a, b, c, &raw const ibr::reovim_input_buffer_host));
e!(reovim_upcall_l5i_buf_typebuf_typed, () -> N, ibr::typebuf_typed());
e!(reovim_upcall_l5i_buf_save_typeahead, (a: V), ibr::save_typeahead(a.cast()));
e!(reovim_upcall_l5i_buf_restore_typeahead, (a: V), ibr::restore_typeahead(a.cast()));
e!(reovim_upcall_l5i_buf_vpeekc, () -> N, ibr::vpeekc());
e!(reovim_upcall_l5i_buf_vpeekc_any, () -> N, ib::reovim_vpeekc_any(&raw const ibr::reovim_input_buffer_host));
e!(reovim_upcall_l5i_buf_vungetc, (a: N), ib::reovim_vungetc(a, &raw const ibr::reovim_input_buffer_host));
e!(reovim_upcall_l5i_buf_vgetc, () -> N, ib::reovim_vgetc(&raw const ibr::reovim_input_buffer_host));
e!(reovim_upcall_l5i_buf_safe_vgetc, () -> N, ib::reovim_safe_vgetc(&raw const ibr::reovim_input_buffer_host));
e!(reovim_upcall_l5i_buf_plain_vgetc, () -> N, ib::plain_vgetc());
e!(reovim_upcall_l5i_buf_char_avail, () -> B, ib::reovim_char_avail(&raw const ibr::reovim_input_buffer_host));
e!(reovim_upcall_l5i_buf_flush_buffers, (a: N), ib::reovim_flush_buffers(a, &raw const ibr::reovim_input_buffer_host));
e!(reovim_upcall_l5i_buf_typeahead_noflush, (a: N), ib::reovim_typeahead_noflush(a, &raw const ibr::reovim_input_buffer_host));
e!(reovim_upcall_l5i_buf_getcmdkeycmd, (a: N, b: V, c: N, d: B) -> *mut u8, ibr::getcmdkeycmd(a, b, c, d));
e!(reovim_upcall_l5i_buf_map_execute_lua, (a: B, b: B) -> B, ib::reovim_map_execute_lua(a, b, &raw const ibr::reovim_input_buffer_host));
e!(reovim_upcall_l5i_os_breakcheck, (), ios::os_breakcheck());
e!(
    reovim_upcall_l5i_os_line_breakcheck,
    (),
    iosr::line_breakcheck()
);
e!(
    reovim_upcall_l5i_os_fast_breakcheck,
    (),
    iosr::fast_breakcheck()
);
e!(reovim_upcall_l5i_os_input_blocking, () -> B, iosr::input_blocking());
e!(reovim_upcall_l5i_os_input_available, () -> usize, ios::reovim_input_available(&raw const iosr::reovim_os_input_host));
e!(reovim_upcall_l5i_st_enter, (a: V), ist::state_enter(a.cast()));
e!(reovim_upcall_l5i_st_may_trigger_safestate, (a: B), ist::reovim_may_trigger_safestate(a, &raw const crate::foundations::state_retired::reovim_state_host));
e!(
    reovim_upcall_l5i_st_handle_k_event,
    (),
    ist::reovim_state_handle_k_event(
        &raw const crate::foundations::state_retired::reovim_state_host
    )
);
e!(
    reovim_upcall_l5i_st_may_trigger_modechanged,
    (),
    ist::reovim_may_trigger_modechanged(
        &raw const crate::foundations::state_retired::reovim_state_host
    )
);
e!(
    reovim_upcall_l5i_cb_start_batch,
    (),
    icb::start_batch_changes()
);
e!(reovim_upcall_l5i_cb_end_batch, (), icb::end_batch_changes());
e!(reovim_upcall_l5i_cb_save, () -> N, icb::reovim_clipboard_save());
e!(reovim_upcall_l5i_cb_restore, (a: N), icb::reovim_clipboard_restore(a));
e!(reovim_upcall_l5i_h_add, (a: N, b: U, c: usize, d: B, e: N), inp::reovim_add_to_history(a, b, c, d, e, &raw const crate::foundations::cmdhist_retired::reovim_input_host));
e!(reovim_upcall_l5i_h_len, () -> N, inp::reovim_history_length(&raw const crate::foundations::cmdhist_retired::reovim_input_host));
e!(reovim_upcall_l5i_h_idx_ptr, (a: N) -> *mut N, inp::reovim_history_index_pointer(a, &raw const crate::foundations::cmdhist_retired::reovim_input_host));
e!(reovim_upcall_l5i_h_table, (a: N) -> V, inp::reovim_history_table(a, &raw const crate::foundations::cmdhist_retired::reovim_input_host).cast());
e!(reovim_upcall_l5i_h_init, (), super::init_history());
e!(reovim_upcall_l5i_h_char2type, (a: N) -> N, inp::reovim_hist_char2type(a, &raw const crate::foundations::cmdhist_retired::reovim_input_host));
e!(reovim_upcall_l5i_os_input_ready, (a: V) -> B, ios::reovim_os_input_ready(a, &raw const iosr::reovim_os_input_host));
e!(
    reovim_upcall_l5i_os_veryfast_breakcheck,
    (),
    ios::reovim_veryfast_breakcheck(&raw const iosr::reovim_os_input_host)
);
e!(reovim_upcall_l5i_os_isatty, (a: N) -> B, iosr::os_isatty(a));
e!(reovim_upcall_l5i_os_char_avail, () -> B, iosr::os_char_avail());
e!(reovim_upcall_l5i_buf_openscript, (a: *mut u8, b: B), ib::reovim_openscript(a, b, &raw const ibr::reovim_input_buffer_host));
e!(reovim_upcall_l5i_buf_using_script, () -> N, ibr::using_script());
e!(reovim_upcall_l5i_buf_typebuf_maplen, () -> N, ibr::typebuf_maplen());
e!(reovim_upcall_l5i_st_get_real_state, () -> N, ist::reovim_get_real_state(&raw const crate::foundations::state_retired::reovim_state_host));
e!(reovim_upcall_l5i_os_stop, (), ios::stop());
e!(
    reovim_upcall_l5i_buf_reset_redobuff,
    (),
    ib::reovim_ResetRedobuff(&raw const ibr::reovim_input_buffer_host)
);
e!(reovim_upcall_l5i_buf_append_char_redobuff, (a: N), ib::reovim_AppendCharToRedobuff(a, &raw const ibr::reovim_input_buffer_host));

use super::complete::{self as ic, retired as icr};
use super::digraph::{self as id, retired as idr};
use super::edit::{self as ie, retired as ier};
use super::mapping::{self as im, retired as imr};
use super::prompt::{self as ip, retired as ipr};
use super::register::{self as ir, retired as irr};
type CV = *const c_void;
e!(reovim_upcall_l5i_compl_active, () -> B, icr::ins_compl_active());
e!(reovim_upcall_l5i_compl_ctrl_x_mode, () -> N, *icr::reovim_complete_host.mode());
e!(reovim_upcall_l5i_compl_find_line_end, (a: *mut u8) -> *mut u8, ic::reovim_find_line_end(a, &raw const icr::reovim_complete_host));
e!(reovim_upcall_l5i_compl_find_word_start, (a: *mut u8) -> *mut u8, ic::reovim_find_word_start(a, &raw const icr::reovim_complete_host));
e!(reovim_upcall_l5i_compl_find_word_end, (a: *mut u8) -> *mut u8, ic::reovim_find_word_end(a, &raw const icr::reovim_complete_host));
e!(reovim_upcall_l5i_compl_set_cpt_callbacks, (a: V) -> N, ic::reovim_set_cpt_callbacks(a.cast(), &raw const icr::reovim_complete_host));
e!(reovim_upcall_l5i_compl_set_buflocal_cpt, (a: V), icr::set_buflocal_cpt_callbacks(a));
e!(reovim_upcall_l5i_compl_set_buflocal_cfu, (a: V), icr::set_buflocal_cfu_callback(a));
e!(reovim_upcall_l5i_compl_set_buflocal_ofu, (a: V), icr::set_buflocal_ofu_callback(a));
e!(reovim_upcall_l5i_compl_status_sol, () -> B, icr::compl_status_sol());
e!(reovim_upcall_l5i_compl_len, () -> N, icr::ins_compl_len());
e!(reovim_upcall_l5i_compl_status_adding, () -> B, icr::compl_status_adding());
e!(reovim_upcall_l5i_compl_interrupted, () -> B, icr::ins_compl_interrupted());
e!(reovim_upcall_l5i_compl_ctrl_x_not_default, () -> B, icr::ctrl_x_mode_not_default());
e!(reovim_upcall_l5i_compl_add_infercase, (a: *mut u8, b: N, c: B, d: *mut u8, e: N, f: B, g: N) -> N, icr::ins_compl_add_infercase(a, b, c, d, e, f, g));
e!(reovim_upcall_l5i_compl_check_keys, (a: N, b: B), icr::ins_compl_check_keys(a, b));
e!(
    reovim_upcall_l5i_compl_free_stuff,
    (),
    ic::tail::reovim_free_insexpand_stuff(&raw const icr::reovim_complete_host)
);
e!(reovim_upcall_l5i_compl_set_ref_cpt, (a: V, b: N, c: N) -> B, icr::set_ref_in_cpt_callbacks(a.cast(), b, c));
e!(reovim_upcall_l5i_compl_set_ref_funcs, (a: N) -> B, icr::set_ref_in_insexpand_funcs(a));
e!(reovim_upcall_l5i_compl_clear_cpt, (a: V, b: N), ic::reovim_clear_cpt_callbacks(a.cast(), b, &raw const icr::reovim_complete_host));
e!(reovim_upcall_l5i_dig_get_for_char, (a: N) -> *mut u8, idr::get_digraph_for_char(a));
e!(reovim_upcall_l5i_dig_keymap_init, () -> *mut u8, idr::keymap_init());
e!(reovim_upcall_l5i_dig_list, (a: B), idr::listdigraphs(a));
e!(reovim_upcall_l5i_dig_put, (a: *mut u8), idr::putdigraph(a));
e!(reovim_upcall_l5i_dig_do, (a: N) -> N, id::reovim_do_digraph(a));
e!(reovim_upcall_l5i_dig_get, (a: B) -> N, id::reovim_get_digraph(a));
e!(reovim_upcall_l5i_dig_keymap_ga_clear, (a: V), id::reovim_keymap_ga_clear(a.cast()));
e!(reovim_upcall_l5i_prompt_for_input, (a: *mut u8, b: N, c: B, d: *mut B) -> N, ipr::prompt_for_input(a, b, c, d));
e!(reovim_upcall_l5i_prompt_ask_yesno, (a: U) -> N, ipr::ask_yesno(a));
e!(reovim_upcall_l5i_prompt_get_keystroke, (a: V) -> N, ip::reovim_get_keystroke(a, &raw const ipr::reovim_prompt_input_host));
e!(reovim_upcall_l5i_map_ex_abbreviate, (a: V), imr::ex_abbreviate(a));
e!(reovim_upcall_l5i_map_ex_abclear, (a: V), imr::ex_abclear(a));
e!(reovim_upcall_l5i_map_ex_map, (a: V), imr::ex_map(a));
e!(reovim_upcall_l5i_map_ex_mapclear, (a: V), imr::ex_mapclear(a));
e!(reovim_upcall_l5i_map_ex_unmap, (a: V), imr::ex_unmap(a));
e!(reovim_upcall_l5i_map_set_context, (a: V, b: *mut u8, c: *mut u8, d: B, e: B, f: B, g: N) -> *mut u8, imr::set_context_in_map_cmd(a, b, c, d, e, f, g));
e!(reovim_upcall_l5i_map_makemap, (a: V, b: V) -> N, imr::makemap(a, b));
e!(reovim_upcall_l5i_map_put_escstr, (a: V, b: U, c: N) -> N, imr::put_escstr(a, b, c));
e!(reovim_upcall_l5i_map_expand, (a: *mut u8, b: V, c: *mut N, d: *mut *mut *mut u8) -> N, imr::ExpandMappings(a, b.cast(), c, d));
e!(reovim_upcall_l5i_map_check_abbr, (a: N, b: *mut u8, c: N, d: N) -> B, imr::check_abbr(a, b, c, d));
e!(reovim_upcall_l5i_map_to_exists_mode, (a: U, b: N, c: B) -> B, imr::map_to_exists_mode(a, b, c));
e!(reovim_upcall_l5i_map_add, (a: *mut u8, b: *mut u8, c: N, d: B), im::entry::reovim_mapping_add(a, b, c, d, &raw const idr::reovim_mapping_host));
e!(reovim_upcall_l5i_map_langmap_init, (), imr::langmap_init());
e!(reovim_upcall_l5i_map_clear_mode, (a: V, b: N, c: B, d: B), imr::map_clear_mode(a, b, c, d));
e!(reovim_upcall_l5i_map_langmap_adjust_mb, (a: N) -> N, imr::langmap_adjust_mb(a));
e!(reovim_upcall_l5i_reg_do_execreg, (a: N, b: N, c: N, d: N) -> N, irr::entry_do_execreg(a, b, c, d));
e!(reovim_upcall_l5i_reg_do_put, (a: N, b: V, c: N, d: N, e: N), irr::entry_do_put(a, b.cast(), c, d, e));
e!(reovim_upcall_l5i_reg_op_yank, (a: V, b: B) -> B, irr::entry_op_yank(a, b));
e!(reovim_upcall_l5i_reg_set_expr_line, (a: *mut u8), irr::entry_set_expr_line(a));
e!(reovim_upcall_l5i_reg_valid_yank, (a: N, b: B) -> B, irr::entry_valid_yank_reg(a, b));
e!(reovim_upcall_l5i_reg_write_contents, (a: N, b: U, c: isize, d: N), irr::entry_write_reg_contents(a, b, c, d));
e!(reovim_upcall_l5i_reg_write_contents_ex, (a: N, b: U, c: isize, d: B, e: N, f: N), irr::entry_write_reg_contents_ex(a, b, c, d, e, f));
e!(reovim_upcall_l5i_reg_write_contents_lst, (a: N, b: *mut *mut u8, c: B, d: N, e: N), irr::entry_write_reg_contents_lst(a, b, c, d, e));
e!(reovim_upcall_l5i_reg_get_spec, (a: N, b: *mut *mut u8, c: *mut B, d: B) -> B, irr::entry_get_spec_reg(a, b, c, d));
e!(reovim_upcall_l5i_reg_cmdline_paste, (a: N, b: B, c: B) -> B, irr::entry_cmdline_paste_reg(a, b, c));
e!(reovim_upcall_l5i_reg_get_expr, () -> N, irr::entry_get_expr_register());
e!(reovim_upcall_l5i_reg_get_expr_line, () -> *mut u8, irr::entry_get_expr_line());
e!(reovim_upcall_l5i_reg_op_get, (a: i8) -> CV, ir::op_reg_get(a).cast());
e!(reovim_upcall_l5i_reg_op_set, (a: i8, b: crate::value::abi_types::YankRegister, c: B) -> B, ir::op_reg_set(a, b, c));
e!(reovim_upcall_l5i_reg_op_global_iter, (a: CV, b: *mut u8, c: V, d: *mut B) -> CV, ir::op_global_reg_iter(a, b, c.cast(), d));
e!(reovim_upcall_l5i_reg_default_name, () -> N, ir::get_default_register_name());
e!(
    reovim_upcall_l5i_reg_clear,
    (),
    irr::entry_clear_registers()
);
e!(reovim_upcall_l5i_reg_format_type, (a: N, b: N, c: *mut u8, d: usize), irr::entry_format_reg_type(a, b, c, d));
e!(reovim_upcall_l5i_reg_get_contents, (a: N, b: N) -> V, irr::entry_get_reg_contents(a, b));
e!(reovim_upcall_l5i_reg_get_type, (a: N, b: *mut N) -> N, irr::entry_get_reg_type(a, b));
e!(reovim_upcall_l5i_reg_get_unname, () -> N, irr::entry_get_unname_register());
e!(reovim_upcall_l5i_reg_get_yank, (a: N, b: N) -> V, irr::entry_get_yank_register(a, b).cast());
e!(reovim_upcall_l5i_reg_op_set_previous, (a: i8) -> B, irr::entry_op_reg_set_previous(a as c_char));
e!(reovim_upcall_l5i_edit_beginline, (a: N), ier::entry_beginline(a));
e!(reovim_upcall_l5i_edit_get_literal, (a: B) -> N, ier::entry_get_literal(a));
e!(reovim_upcall_l5i_edit_has_event, (a: N) -> B, ie::text::has_event(a));
e!(
    reovim_upcall_l5i_edit_free_last_insert,
    (),
    ier::entry_free_last_insert()
);
e!(reovim_upcall_l5i_edit_prompt_text, () -> *mut u8, ier::entry_prompt_text());
e!(reovim_upcall_l5i_edit_replace_push, (a: *mut u8, b: usize), ier::entry_replace_push(a, b));
e!(
    reovim_upcall_l5i_edit_replace_push_nul,
    (),
    ier::entry_replace_push_nul()
);
e!(reovim_upcall_l5i_edit_buf_prompt_text, (a: CV) -> *mut u8, ier::entry_buf_prompt_text(a));
e!(reovim_upcall_l5i_edit_cursor_down_inner, (a: V, b: N, c: B), ie::motion::reovim_cursor_down_inner(a, b, c, &raw const ier::reovim_insert_motion_host));
e!(reovim_upcall_l5i_edit_cursor_up_inner, (a: V, b: N, c: B), ie::motion::reovim_cursor_up_inner(a, b, c, &raw const ier::reovim_insert_motion_host));
e!(reovim_upcall_l5i_h_iter, (a: CV, b: u8, c: B, d: V) -> CV, super::reovim_hist_iter(a, b, c, d.cast(), &raw const crate::foundations::cmdhist_retired::reovim_input_host));
e!(reovim_upcall_l5i_h_clr, (a: N) -> N, super::clr_history(a));
e!(reovim_upcall_l5i_h_get_array, (a: u8, b: *mut *mut N, c: *mut *mut N) -> V, super::hist_get_array(a, b, c).cast());
e!(reovim_upcall_l5i_buf_open_scriptin, (a: *mut u8) -> B, ib::open_scriptin(a));
e!(
    reovim_upcall_l5i_buf_close_all_scripts,
    (),
    ib::reovim_close_all_scripts(&raw const ibr::reovim_input_buffer_host)
);
e!(reovim_upcall_l5i_os_input_start, (), ios::input_start());
