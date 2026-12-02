//! Compile-time signature verification for all L6 `ui`/`ui_client` downcalls (`R1b`).
use crate::script::api_object::{ApiArray, ApiObject, ApiString, HlAttrs};
use crate::ui::upcall_exports as defs;
use crate::upcalls_l6_ui as decls;
use crate::value::abi_types::ScreenGrid;
use core::ffi::c_void;
type S = ApiString;
type A = ApiArray;
type O = ApiObject;
type G = *mut ScreenGrid;
type CV = *const c_void;
type B = bool;
type I = i64;
type N = i32;
macro_rules! c {
    ($name:ident, ($($arg:ty),* $(,)?) -> $ret:ty) => {
        const _: () = {
            let _: unsafe extern "C-unwind" fn($($arg),*) -> $ret = decls::$name;
            let _: unsafe extern "C-unwind" fn($($arg),*) -> $ret = defs::$name;
        };
    };
    ($name:ident, ($($arg:ty),* $(,)?)) => {
        const _: () = {
            let _: unsafe extern "C-unwind" fn($($arg),*) = decls::$name;
            let _: unsafe extern "C-unwind" fn($($arg),*) = defs::$name;
        };
    };
}
c!(reovim_upcall_l6u_init, ());
c!(reovim_upcall_l6u_do_autocmd_uienter_all, ());
c!(reovim_upcall_l6u_flush, ());
c!(reovim_upcall_l6u_has, (N) -> B);
c!(reovim_upcall_l6u_ext, () -> *mut B);
c!(reovim_upcall_l6u_count, () -> *mut usize);
c!(reovim_upcall_l6u_cursor_shape, ());
c!(reovim_upcall_l6u_cursor_shape_no_check_conceal, ());
c!(reovim_upcall_l6u_cursor_goto, (N, N));
c!(reovim_upcall_l6u_grid_cursor_goto, (N, N, N));
c!(reovim_upcall_l6u_check_cursor_grid, (N));
c!(reovim_upcall_l6u_current_row, () -> N);
c!(reovim_upcall_l6u_current_col, () -> N);
c!(reovim_upcall_l6u_busy_start, ());
c!(reovim_upcall_l6u_busy_stop, ());
c!(reovim_upcall_l6u_mode_info_set, ());
c!(reovim_upcall_l6u_check_mouse, ());
c!(reovim_upcall_l6u_mouse_has, (N) -> B);
c!(reovim_upcall_l6u_default_colors_set, ());
c!(reovim_upcall_l6u_refresh, ());
c!(reovim_upcall_l6u_rgb_attached, () -> B);
c!(reovim_upcall_l6u_gui_attached, () -> B);
c!(reovim_upcall_l6u_active, () -> usize);
c!(reovim_upcall_l6u_vim_beep, (u32));
c!(reovim_upcall_l6u_any_ui_has_hlstate, () -> B);
c!(reovim_upcall_l6u_remote_ui_has_hlstate, (CV) -> B);
c!(reovim_upcall_l6u_line, (G, N, B, N, N, N, N, B));
c!(reovim_upcall_l6u_c_chdir, (S));
c!(reovim_upcall_l6u_c_cmdline_block_append, (A));
c!(reovim_upcall_l6u_c_cmdline_block_show, (A));
c!(reovim_upcall_l6u_c_cmdline_pos, (I, I));
c!(reovim_upcall_l6u_c_cmdline_show, (A, I, S, S, I, I, I));
c!(reovim_upcall_l6u_c_error_exit, (I));
c!(reovim_upcall_l6u_c_grid_destroy, (I));
c!(reovim_upcall_l6u_c_grid_resize, (I, I, I));
c!(reovim_upcall_l6u_c_grid_scroll, (I, I, I, I, I, I, I));
c!(reovim_upcall_l6u_c_hl_attr_define, (I, HlAttrs, HlAttrs, A));
c!(reovim_upcall_l6u_c_msg_showcmd, (A));
c!(reovim_upcall_l6u_c_option_set, (S, O));
c!(reovim_upcall_l6u_c_restart, (S));
c!(reovim_upcall_l6u_c_set_title, (S));
c!(reovim_upcall_l6u_c_stop, ());
c!(reovim_upcall_l6u_c_suspend, ());
c!(reovim_upcall_l6u_c_update_menu, ());
c!(reovim_upcall_l6u_c_win_close, (I));
c!(reovim_upcall_l6u_c_win_hide, (I));
c!(reovim_upcall_l6u_c_cmdline_block_hide, ());
c!(reovim_upcall_l6u_c_cmdline_hide, (I, B));
c!(reovim_upcall_l6u_c_cmdline_special_char, (S, B, I));
c!(reovim_upcall_l6u_c_set_icon, (S));
c!(reovim_upcall_l6u_c_msg_history_show, (A, B));
c!(reovim_upcall_l6u_c_msg_set_pos, (I, I, B, S, I, I));
c!(reovim_upcall_l6u_c_msg_show, (S, A, B, B, B, O, S));
c!(reovim_upcall_l6u_c_msg_showmode, (A));
c!(reovim_upcall_l6u_c_win_external_pos, (I, N));
c!(
    reovim_upcall_l6u_c_win_float_pos,
    (I, N, S, I, f64, f64, B, I, I, I, I)
);
c!(reovim_upcall_l6u_c_win_pos, (I, N, I, I, I, I));
c!(reovim_upcall_l6u_c_win_viewport, (I, N, I, I, I, I, I, I));
c!(reovim_upcall_l6u_c_win_viewport_margins, (I, N, I, I, I, I));
c!(reovim_upcall_l6u_free_all_mem, ());

const _: unsafe extern "C-unwind" fn(*mut c_void) =
    reovim_state::upcalls_l3::reovim_upcall_l3_match_clear_matches;
const _: unsafe extern "C-unwind" fn(*mut c_void) =
    reovim_ui::ui::upcall_exports::reovim_upcall_l3_match_clear_matches;

const _: unsafe extern "C-unwind" fn(*mut c_void, i32) -> i32 =
    reovim_state::upcalls_l3::reovim_upcall_l3_syn_get_foldlevel;
const _: unsafe extern "C-unwind" fn(*mut c_void, i32) -> i32 =
    reovim_ui::ui::upcall_exports::reovim_upcall_l3_syn_get_foldlevel;
const _: unsafe extern "C-unwind" fn() =
    reovim_state::upcalls_l3::reovim_upcall_l3_reset_expand_highlight;
const _: unsafe extern "C-unwind" fn() =
    reovim_ui::ui::upcall_exports::reovim_upcall_l3_reset_expand_highlight;
const _: unsafe extern "C-unwind" fn(*mut c_void) =
    reovim_state::upcalls_l3::reovim_upcall_l3_reset_synblock;
const _: unsafe extern "C-unwind" fn(*mut c_void) =
    reovim_ui::ui::upcall_exports::reovim_upcall_l3_reset_synblock;
const _: unsafe extern "C-unwind" fn(*mut c_void) =
    reovim_state::upcalls_l3::reovim_upcall_l3_syntax_clear;
const _: unsafe extern "C-unwind" fn(*mut c_void) =
    reovim_ui::ui::upcall_exports::reovim_upcall_l3_syntax_clear;
c!(
    reovim_upcall_l6u_syn_set_context_echohl,
    (*mut c_void, *const u8)
);
c!(
    reovim_upcall_l6u_syn_set_context_syntax,
    (*mut c_void, *const u8)
);
c!(reovim_upcall_l6u_syn_get_info, (*mut i32) -> i32);
c!(reovim_upcall_l6u_syn_get_id, (*mut c_void, i32, i32, i32, *mut bool, i32) -> i32);
c!(reovim_upcall_l6u_syn_get_stack_item, (i32) -> i32);
c!(reovim_upcall_l6u_syn_get_sub_char, () -> i32);
c!(reovim_upcall_l6u_syn_present, (*mut c_void) -> bool);
c!(reovim_upcall_l6u_syn_get_syntax_name, (*mut c_void, i32) -> *mut u8);
c!(reovim_upcall_l6u_syn_get_syntime_arg, (*mut c_void, i32) -> *mut u8);
c!(reovim_upcall_l6u_syn_maybe_enable, ());
c!(reovim_upcall_l6u_syn_stack_free_all, (*mut c_void));
const _: unsafe extern "C-unwind" fn(*mut c_void, i32, i32) -> bool =
    reovim_text::upcalls::reovim_upcall_l3_syn_can_spell;
const _: unsafe extern "C-unwind" fn(*mut c_void, i32, i32) -> bool =
    reovim_ui::ui::upcall_exports::reovim_upcall_l3_syn_can_spell;
const _: unsafe extern "C-unwind" fn(*mut c_void) -> bool =
    reovim_text::upcalls::reovim_upcall_l3_syntax_present;
const _: unsafe extern "C-unwind" fn(*mut c_void) -> bool =
    reovim_ui::ui::upcall_exports::reovim_upcall_l3_syntax_present;

const _: unsafe extern "C-unwind" fn(*mut c_void, *mut u8) =
    reovim_state::upcalls_l2::reovim_upcall_l2_sign_set_context_in_sign_cmd;
const _: unsafe extern "C-unwind" fn(*mut c_void, *mut u8) =
    reovim_ui::ui::upcall_exports::reovim_upcall_l2_sign_set_context_in_sign_cmd;
const _: unsafe extern "C-unwind" fn(*mut c_void) -> bool =
    reovim_state::upcalls_l2::reovim_upcall_l2_buf_has_signs;
const _: unsafe extern "C-unwind" fn(*mut c_void) -> bool =
    reovim_ui::ui::upcall_exports::reovim_upcall_l2_buf_has_signs;
const _: unsafe extern "C-unwind" fn(*mut c_void) -> *mut crate::value::List =
    reovim_state::upcalls_l2::reovim_upcall_l2_get_buffer_signs;
const _: unsafe extern "C-unwind" fn(*mut c_void) -> *mut crate::value::List =
    reovim_ui::ui::upcall_exports::reovim_upcall_l2_get_buffer_signs;
c!(reovim_upcall_l6u_sign_describe_text, (*mut u8, *mut u32));
c!(reovim_upcall_l6u_sign_get_name, (*mut c_void, N) -> *mut u8);
c!(reovim_upcall_l6u_sign_free_all, ());

c!(reovim_upcall_l6u_menu_is_separator, (*const u8) -> B);
c!(reovim_upcall_l6u_menu_show_popupmenu, (N, B, B, B));
c!(reovim_upcall_l6u_menu_get_name, (*mut c_void, N) -> *mut u8);
c!(reovim_upcall_l6u_menu_get_names, (*mut c_void, N) -> *mut u8);
c!(reovim_upcall_l6u_menu_set_context, (*mut c_void, *const u8, *mut u8, B) -> *mut u8);
c!(reovim_upcall_l6u_menu_get_cmd_modes, (*const u8, B, *mut N, *mut B) -> N);
c!(reovim_upcall_l6u_menu_get, (*mut u8, N, *mut crate::value::List) -> B);
c!(reovim_upcall_l6u_menu_ex_menu, (CV));
c!(reovim_upcall_l6u_menu_ex_emenu, (CV));
c!(
    reovim_upcall_l6u_menu_f_menu_info,
    (*mut crate::value::Value, *mut crate::value::Value)
);
