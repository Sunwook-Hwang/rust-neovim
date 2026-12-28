//! Compile-time signature verification for all L6 `grid`/`compositor`/`statusline`/`popupmenu`/
//! `terminal`/`tui` downcalls (`R1b`).
use crate::grid::upcall_exports as defs;
use crate::upcalls_l6_grid as decls;
use crate::value::abi_types::{GridView, ScreenGrid, TerminalOptions};
use reovim_base::{
    menu_items::MenuItems,
    terminal_id::TerminalId,
    typed_refs::{LiveBufferMut, LiveWindow, LiveWindowMut},
};
use std::rc::Rc;
type G<'a> = &'a ScreenGrid;
macro_rules! check_upcall_l6g {
    ($name:ident, unsafe rust ($($arg:ty),* $(,)?) -> $ret:ty) => {
        const _: () = {
            let _: unsafe fn($($arg),*) -> $ret = decls::$name;
            let _: unsafe fn($($arg),*) -> $ret = defs::$name;
        };
    };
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
check_upcall_l6g!(
    reovim_upcall_l6g_grid_alloc,
    rust(G<'_>, i32, i32, bool, bool) -> ()
);
check_upcall_l6g!(reovim_upcall_l6g_grid_clear, rust (GridView, i32, i32, i32, i32, i32) -> ());
check_upcall_l6g!(
    reovim_upcall_l6g_grid_clear_line,
    rust(G<'_>, usize, i32, bool) -> ()
);
check_upcall_l6g!(
    reovim_upcall_l6g_grid_del_lines,
    rust(G<'_>, i32, i32, i32, i32, i32) -> ()
);
check_upcall_l6g!(
    reovim_upcall_l6g_grid_ins_lines,
    rust(G<'_>, i32, i32, i32, i32, i32) -> ()
);
check_upcall_l6g!(reovim_upcall_l6g_grid_line_start, rust (GridView, i32) -> ());
check_upcall_l6g!(reovim_upcall_l6g_grid_line_flush, ());
check_upcall_l6g!(reovim_upcall_l6g_grid_line_flush_if_valid_row, ());
check_upcall_l6g!(reovim_upcall_l6g_grid_line_fill, (i32, i32, u32, i32) -> i32);
check_upcall_l6g!(reovim_upcall_l6g_grid_line_put_schar, (i32, u32, i32));
check_upcall_l6g!(reovim_upcall_l6g_grid_line_puts, (i32, *const u8, i32, i32) -> i32);
check_upcall_l6g!(reovim_upcall_l6g_grid_line_mirror, (i32));
check_upcall_l6g!(reovim_upcall_l6g_grid_line_cursor_goto, (i32));
check_upcall_l6g!(
    reovim_upcall_l6g_win_grid_alloc,
    rust(&mut LiveWindowMut<'_>) -> ()
);
check_upcall_l6g!(reovim_upcall_l6g_schar_from_char, (i32) -> u32);
check_upcall_l6g!(reovim_upcall_l6g_schar_from_str, (*const u8) -> u32);
check_upcall_l6g!(reovim_upcall_l6g_schar_from_buf, (*const u8, usize) -> u32);
check_upcall_l6g!(reovim_upcall_l6g_schar_text, rust (u32, &mut [u8; 32]) -> usize);
check_upcall_l6g!(reovim_upcall_l6g_schar_high, (u32) -> bool);
check_upcall_l6g!(reovim_upcall_l6g_schar_get_first_codepoint, (u32) -> i32);
check_upcall_l6g!(
    reovim_upcall_l6g_ui_comp_remove_grid,
    rust(G<'static>) -> ()
);
check_upcall_l6g!(
    reovim_upcall_l6g_ui_comp_put_grid,
    rust(G<'static>, i32, i32, i32, i32, bool, bool) -> bool
);
check_upcall_l6g!(reovim_upcall_l6g_ui_comp_layers_adjust, (usize, bool));
check_upcall_l6g!(reovim_upcall_l6g_ui_comp_get_grid_at_coord, rust (i32, i32) -> G<'static>);
check_upcall_l6g!(reovim_upcall_l6g_ui_comp_mouse_focus, rust (i32, i32) -> Option<G<'static>>);
check_upcall_l6g!(reovim_upcall_l6g_stl_string_width, rust(&[u8]) -> i32);
check_upcall_l6g!(
    reovim_upcall_l6g_stl_connected,
    rust(LiveWindow<'_>) -> bool
);
check_upcall_l6g!(
    reovim_upcall_l6g_stl_fillchar_status,
    rust(&mut i32, LiveWindow<'_>) -> u32
);
check_upcall_l6g!(
    reovim_upcall_l6g_stl_win_redr_status,
    rust(LiveWindow<'_>) -> ()
);
check_upcall_l6g!(reovim_upcall_l6g_stl_draw_tabline, rust() -> ());
check_upcall_l6g!(
    reovim_upcall_l6g_trans_bufname,
    rust(reovim_base::typed_refs::LiveBuffer<'_>, &mut [u8; 4096]) -> ()
);
check_upcall_l6g!(reovim_upcall_l6g_stl_global_attribute, (i32) -> i32);
check_upcall_l6g!(
    reovim_upcall_l6g_stl_build_title,
    rust(LiveWindow<'_>, &mut [u8], &core::ffi::CStr, i32, i32) -> ()
);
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
    rust(Option<&mut crate::value::Dict>) -> ()
);
check_upcall_l6g!(reovim_upcall_l6g_pum_make_popup, rust (&core::ffi::CStr, i32) -> ());
check_upcall_l6g!(reovim_upcall_l6g_dump_pum_width_stats, ());
check_upcall_l6g!(reovim_upcall_l6g_terminal_running, rust(TerminalId) -> bool);
check_upcall_l6g!(reovim_upcall_l6g_terminal_check_size, rust(TerminalId) -> ());
check_upcall_l6g!(reovim_upcall_l6g_terminal_close, rust(TerminalId, i32) -> ());
check_upcall_l6g!(reovim_upcall_l6g_terminal_destroy, rust(TerminalId) -> bool);
check_upcall_l6g!(reovim_upcall_l6g_on_scrollback_option_changed, rust(TerminalId) -> ());
check_upcall_l6g!(reovim_upcall_l6g_terminal_notify_theme, rust(TerminalId, bool) -> ());
check_upcall_l6g!(reovim_upcall_l6g_terminal_buf, rust(TerminalId) -> i32);
check_upcall_l6g!(reovim_upcall_l6g_terminal_open, rust(TerminalId) -> ());
check_upcall_l6g!(reovim_upcall_l6g_terminal_receive, rust(TerminalId, &[u8]) -> ());
check_upcall_l6g!(reovim_upcall_l6g_terminal_set_state, rust(TerminalId, bool) -> ());
check_upcall_l6g!(
    reovim_upcall_l6g_terminal_alloc,
    unsafe rust(LiveBufferMut<'_>, TerminalOptions) -> TerminalId
);
check_upcall_l6g!(reovim_upcall_l6g_terminal_enter, () -> bool);
check_upcall_l6g!(reovim_upcall_l6g_terminal_paste, rust (i32, &[&[u8]]) -> ());
check_upcall_l6g!(reovim_upcall_l6g_terminal_check_refresh, ());
check_upcall_l6g!(
    reovim_upcall_l6g_window_line_start,
    rust(LiveWindow<'_>, i32) -> ()
);
check_upcall_l6g!(reovim_upcall_l6g_grid_line_cell, rust (i32) -> (u32, i32));
check_upcall_l6g!(reovim_upcall_l6g_grid_line_text, rust (i32, &[u8], i32) -> i32);
