//! Compile-time signature verification for all L6 `ui`/`ui_client` downcalls (`R1b`).
use crate::script::api_object::{ApiArray, ApiError, ApiObject, ApiString, HlAttrs};
use crate::ui::upcall_exports as defs;
use crate::upcalls_l6_ui as decls;
use crate::value::abi_types::{ScreenGrid, UiClientHandler};
use core::ffi::c_void;
type S = ApiString;
type A = ApiArray;
type O = ApiObject;
type G = *mut ScreenGrid;
type CV = *const c_void;
type V = *mut c_void;
type E = *mut ApiError;
type U = *const u8;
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
c!(reovim_upcall_l6u_cl_free_all_mem, ());
c!(reovim_upcall_l6u_cl_ascii_runs_negotiated, () -> B);
c!(reovim_upcall_l6u_cl_attach_to_restarted_server, ());
c!(reovim_upcall_l6u_cl_get_redraw_handler, (U, usize, E) -> UiClientHandler);
c!(reovim_upcall_l6u_cl_stop, ());
c!(reovim_upcall_l6u_cl_run, () -> !);
c!(reovim_upcall_l6u_cl_start_server, (U, usize, *const U) -> u64);
c!(reovim_upcall_l6u_cl_event_raw_line, (V));
c!(reovim_upcall_l6u_is_grid_line_handler, (CV) -> B);
c!(reovim_upcall_l6u_is_redraw_handler, (CV) -> B);
