//! Compile-time signature verification for all L6 `grid`/`compositor`/`statusline`/`popupmenu`/
//! `terminal`/`tui` downcalls (`R1b`).
use crate::grid::upcall_exports as defs;
use crate::script::api_object::ApiString;
use crate::upcalls_l6_grid as decls;
use crate::value::Dict;
use crate::value::abi_types::{GridView, ScreenGrid, TerminalOptions};
use core::ffi::c_void;
use reovim_base::{menu_items::MenuItems, typed_refs::LiveWindow};
use std::rc::Rc;
type V = *mut c_void;
type G = *mut ScreenGrid;
type W = *mut GridView;
macro_rules! check_upcall_l6g {
    ($name:ident, rust ($($arg:ty),* $(,)?) -> $ret:ty) => {
        const _: () = {
            let _: fn($($arg),*) -> $ret = decls::$name;
            let _: fn($($arg),*) -> $ret = defs::$name;
        };
    };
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
check_upcall_l6g!(reovim_upcall_l6g_grid_free, (G));
check_upcall_l6g!(reovim_upcall_l6g_grid_alloc, (G, i32, i32, bool, bool));
check_upcall_l6g!(reovim_upcall_l6g_grid_clear, (W, i32, i32, i32, i32, i32));
check_upcall_l6g!(reovim_upcall_l6g_grid_clear_line, (G, usize, i32, bool));
check_upcall_l6g!(
    reovim_upcall_l6g_grid_del_lines,
    (G, i32, i32, i32, i32, i32)
);
check_upcall_l6g!(
    reovim_upcall_l6g_grid_ins_lines,
    (G, i32, i32, i32, i32, i32)
);
check_upcall_l6g!(reovim_upcall_l6g_grid_line_start, (W, i32));
check_upcall_l6g!(reovim_upcall_l6g_grid_line_flush, ());
check_upcall_l6g!(reovim_upcall_l6g_grid_line_flush_if_valid_row, ());
check_upcall_l6g!(reovim_upcall_l6g_grid_line_fill, (i32, i32, u32, i32) -> i32);
check_upcall_l6g!(reovim_upcall_l6g_grid_line_put_schar, (i32, u32, i32));
check_upcall_l6g!(reovim_upcall_l6g_grid_line_puts, (i32, *const u8, i32, i32) -> i32);
check_upcall_l6g!(reovim_upcall_l6g_grid_line_mirror, (i32));
check_upcall_l6g!(reovim_upcall_l6g_grid_line_cursor_goto, (i32));
check_upcall_l6g!(reovim_upcall_l6g_grid_getchar, (G, i32, i32, *mut i32) -> u32);
check_upcall_l6g!(reovim_upcall_l6g_grid_adjust, (W, *mut i32, *mut i32) -> G);
check_upcall_l6g!(reovim_upcall_l6g_grid_assign_handle, (G));
check_upcall_l6g!(reovim_upcall_l6g_win_grid_alloc, (V));
check_upcall_l6g!(reovim_upcall_l6g_get_win_by_grid_handle, (i32) -> V);
check_upcall_l6g!(reovim_upcall_l6g_schar_from_char, (i32) -> u32);
check_upcall_l6g!(reovim_upcall_l6g_schar_from_str, (*const u8) -> u32);
check_upcall_l6g!(reovim_upcall_l6g_schar_from_buf, (*const u8, usize) -> u32);
check_upcall_l6g!(reovim_upcall_l6g_schar_get, (*mut u8, u32) -> usize);
check_upcall_l6g!(reovim_upcall_l6g_schar_high, (u32) -> bool);
check_upcall_l6g!(reovim_upcall_l6g_schar_get_first_codepoint, (u32) -> i32);
check_upcall_l6g!(reovim_upcall_l6g_ui_comp_remove_grid, (G));
check_upcall_l6g!(reovim_upcall_l6g_ui_comp_put_grid, (G, i32, i32, i32, i32, bool, bool) -> bool);
check_upcall_l6g!(reovim_upcall_l6g_ui_comp_layers_adjust, (usize, bool));
check_upcall_l6g!(reovim_upcall_l6g_ui_comp_mouse_focus, (i32, i32) -> G);
check_upcall_l6g!(reovim_upcall_l6g_ui_comp_get_grid_at_coord, (i32, i32) -> G);
check_upcall_l6g!(reovim_upcall_l6g_stl_string_width, (*const u8) -> i32);
check_upcall_l6g!(reovim_upcall_l6g_stl_connected, (V) -> bool);
check_upcall_l6g!(reovim_upcall_l6g_stl_fillchar_status, (*mut i32, V) -> u32);
check_upcall_l6g!(reovim_upcall_l6g_stl_win_redr_status, (V));
check_upcall_l6g!(reovim_upcall_l6g_stl_draw_tabline, ());
check_upcall_l6g!(reovim_upcall_l6g_stl_get_trans_bufname, (V));
check_upcall_l6g!(reovim_upcall_l6g_stl_global_attribute, (i32) -> i32);
check_upcall_l6g!(reovim_upcall_l6g_stl_build_stl_str_hl, (V, *mut u8, usize, *mut u8, i32, i32, u32, i32, V, *mut usize, V, V) -> i32);
check_upcall_l6g!(reovim_upcall_l6g_pum_visible, () -> bool);
check_upcall_l6g!(reovim_upcall_l6g_pum_drawn, () -> bool);
check_upcall_l6g!(reovim_upcall_l6g_pum_get_height, () -> i32);
check_upcall_l6g!(reovim_upcall_l6g_pum_clear, ());
check_upcall_l6g!(reovim_upcall_l6g_pum_check_clear, ());
check_upcall_l6g!(reovim_upcall_l6g_pum_undisplay, (bool));
check_upcall_l6g!(reovim_upcall_l6g_pum_ui_flush, ());
check_upcall_l6g!(reovim_upcall_l6g_pum_redraw, ());
check_upcall_l6g!(
    reovim_upcall_l6g_pum_display,
    rust(Rc<MenuItems>, i32, bool, i32) -> ()
);
check_upcall_l6g!(
    reovim_upcall_l6g_pum_set_event_info,
    rust(Option<&mut Dict>) -> ()
);
check_upcall_l6g!(reovim_upcall_l6g_pum_make_popup, (*const u8, i32));
check_upcall_l6g!(reovim_upcall_l6g_dump_pum_width_stats, ());
check_upcall_l6g!(reovim_upcall_l6g_terminal_running, (V) -> bool);
check_upcall_l6g!(reovim_upcall_l6g_terminal_check_size, (V));
check_upcall_l6g!(reovim_upcall_l6g_terminal_close, (*mut V, i32));
check_upcall_l6g!(reovim_upcall_l6g_terminal_destroy, (*mut V));
check_upcall_l6g!(reovim_upcall_l6g_terminal_alloc, (V, TerminalOptions) -> V);
check_upcall_l6g!(reovim_upcall_l6g_terminal_enter, () -> bool);
check_upcall_l6g!(
    reovim_upcall_l6g_terminal_paste,
    (i32, *const ApiString, usize)
);
check_upcall_l6g!(reovim_upcall_l6g_on_scrollback_option_changed, (V));
check_upcall_l6g!(reovim_upcall_l6g_terminal_notify_theme, (V, bool));
check_upcall_l6g!(reovim_upcall_l6g_terminal_buf, (V) -> i32);
check_upcall_l6g!(reovim_upcall_l6g_terminal_open, (*mut V, V));
check_upcall_l6g!(reovim_upcall_l6g_terminal_check_refresh, ());
check_upcall_l6g!(
    reovim_upcall_l6g_window_line_start,
    rust(LiveWindow<'_>, i32) -> ()
);
check_upcall_l6g!(reovim_upcall_l6g_grid_line_cell, rust (i32) -> (u32, i32));
check_upcall_l6g!(reovim_upcall_l6g_grid_line_text, rust (i32, &[u8], i32) -> i32);
