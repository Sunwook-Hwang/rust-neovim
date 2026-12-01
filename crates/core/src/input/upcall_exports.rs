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
use core::ffi::c_void;
type B = bool;
type N = i32;
type V = *mut c_void;
type U = *const u8;
macro_rules! e {
    ($n:ident, ($($a:ident : $t:ty),* $(,)?) -> $r:ty, $b:expr) => {
        #[unsafe(export_name = stringify!($n))]
        #[allow(unused_unsafe, clippy::too_many_arguments)]
        pub(crate) unsafe extern "C-unwind" fn $n($($a: $t),*) -> $r {
            // SAFETY: Caller obeys target L5 normal_mode/input ABI contract; static host is a singleton.
            unsafe { $b }
        }
    };
    ($n:ident, ($($a:ident : $t:ty),* $(,)?), $b:expr) => {
        #[unsafe(export_name = stringify!($n))]
        #[allow(unused_unsafe, clippy::too_many_arguments)]
        pub(crate) unsafe extern "C-unwind" fn $n($($a: $t),*) {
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
e!(reovim_upcall_l5i_nm_find_ident_under_cursor, (a: *mut *mut i8, b: N, c: *mut N) -> usize, nmr::entry_find_ident_under_cursor(a, b, c));
e!(reovim_upcall_l5i_nm_get_vtopline, (a: V) -> N, nmr::entry_get_vtopline(a));
e!(reovim_upcall_l5i_nm_do_check_scrollbind, (a: B), nmr::entry_do_check_scrollbind(a));
e!(reovim_upcall_l5i_nm_check_scrollbind, (a: N, b: N), nm::scrollbind::direct::check_scrollbind(a, b));
e!(reovim_upcall_l5i_nm_find_decl, (a: *mut i8, b: usize, c: B, d: B, e: N) -> B, nmr::entry_find_decl(a, b, c, d, e));
e!(reovim_upcall_l5i_nm_get_visual_text, (a: V, b: *mut *mut i8, c: *mut usize) -> B, nmr::entry_get_visual_text(a, b, c));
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
e!(reovim_upcall_l5i_os_breakcheck, (), iosr::os_breakcheck());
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
e!(
    reovim_upcall_l5i_h_init,
    (),
    inp::reovim_init_history(&raw const crate::foundations::cmdhist_retired::reovim_input_host)
);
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
