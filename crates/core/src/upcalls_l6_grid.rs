//! Link-time downcalls from L1–L5 into L6 (`grid`, `compositor`, `statusline`, `popupmenu`,
//! `terminal`, `tui`).
//!
//! Per R1b: direct link-time `extern "C-unwind"` symbols (inlined under fat LTO, hidden from
//! final binary dynamic exports by `_reovim_*` / `reovim_*` unexport lists). Zero runtime hook
//! tables. Every declaration is type-checked at compile time in `crate::upcall_checks_l6_grid`.
use crate::script::api_object::ApiString;
use crate::value::Dict;
use crate::value::abi_types::{ClickDefinition, GridView, ScreenGrid, TerminalOptions};
use core::ffi::c_void;
type V = *mut c_void;
type G = *mut ScreenGrid;
type W = *mut GridView;
#[allow(clashing_extern_declarations, dead_code)]
unsafe extern "C-unwind" {
    pub(crate) fn reovim_upcall_l6g_grid_free(p0: G);
    pub(crate) fn reovim_upcall_l6g_grid_alloc(p0: G, p1: i32, p2: i32, p3: bool, p4: bool);
    pub(crate) fn reovim_upcall_l6g_grid_clear(p0: W, p1: i32, p2: i32, p3: i32, p4: i32, p5: i32);
    pub(crate) fn reovim_upcall_l6g_grid_clear_line(p0: G, p1: usize, p2: i32, p3: bool);
    pub(crate) fn reovim_upcall_l6g_grid_del_lines(
        p0: G,
        p1: i32,
        p2: i32,
        p3: i32,
        p4: i32,
        p5: i32,
    );
    pub(crate) fn reovim_upcall_l6g_grid_ins_lines(
        p0: G,
        p1: i32,
        p2: i32,
        p3: i32,
        p4: i32,
        p5: i32,
    );
    pub(crate) fn reovim_upcall_l6g_grid_line_start(p0: W, p1: i32);
    pub(crate) fn reovim_upcall_l6g_grid_line_flush();
    pub(crate) fn reovim_upcall_l6g_grid_line_flush_if_valid_row();
    pub(crate) fn reovim_upcall_l6g_grid_line_fill(p0: i32, p1: i32, p2: u32, p3: i32) -> i32;
    pub(crate) fn reovim_upcall_l6g_grid_line_put_schar(p0: i32, p1: u32, p2: i32);
    pub(crate) fn reovim_upcall_l6g_grid_line_puts(p0: i32, p1: *const u8, p2: i32, p3: i32)
    -> i32;
    pub(crate) fn reovim_upcall_l6g_grid_line_getchar(p0: i32, p1: *mut i32) -> u32;
    pub(crate) fn reovim_upcall_l6g_grid_line_mirror(p0: i32);
    pub(crate) fn reovim_upcall_l6g_grid_line_cursor_goto(p0: i32);
    pub(crate) fn reovim_upcall_l6g_grid_getchar(p0: G, p1: i32, p2: i32, p3: *mut i32) -> u32;
    pub(crate) fn reovim_upcall_l6g_grid_adjust(p0: W, p1: *mut i32, p2: *mut i32) -> G;
    pub(crate) fn reovim_upcall_l6g_grid_assign_handle(p0: G);
    pub(crate) fn reovim_upcall_l6g_win_grid_alloc(p0: V);
    pub(crate) fn reovim_upcall_l6g_get_win_by_grid_handle(p0: i32) -> V;
    pub(crate) fn reovim_upcall_l6g_schar_from_char(p0: i32) -> u32;
    pub(crate) fn reovim_upcall_l6g_schar_from_str(p0: *const u8) -> u32;
    pub(crate) fn reovim_upcall_l6g_schar_from_buf(p0: *const u8, p1: usize) -> u32;
    pub(crate) fn reovim_upcall_l6g_schar_get(p0: *mut u8, p1: u32) -> usize;
    pub(crate) fn reovim_upcall_l6g_schar_high(p0: u32) -> bool;
    pub(crate) fn reovim_upcall_l6g_schar_get_first_codepoint(p0: u32) -> i32;
    pub(crate) fn reovim_upcall_l6g_ui_comp_remove_grid(p0: G);
    pub(crate) fn reovim_upcall_l6g_ui_comp_put_grid(
        p0: G,
        p1: i32,
        p2: i32,
        p3: i32,
        p4: i32,
        p5: bool,
        p6: bool,
    ) -> bool;
    pub(crate) fn reovim_upcall_l6g_ui_comp_layers_adjust(p0: usize, p1: bool);
    pub(crate) fn reovim_upcall_l6g_ui_comp_mouse_focus(p0: i32, p1: i32) -> G;
    pub(crate) fn reovim_upcall_l6g_ui_comp_get_grid_at_coord(p0: i32, p1: i32) -> G;
    pub(crate) fn reovim_upcall_l6g_stl_string_width(p0: *const u8) -> i32;
    pub(crate) fn reovim_upcall_l6g_stl_connected(p0: V) -> bool;
    pub(crate) fn reovim_upcall_l6g_stl_fillchar_status(p0: *mut i32, p1: V) -> u32;
    pub(crate) fn reovim_upcall_l6g_stl_win_redr_status(p0: V);
    pub(crate) fn reovim_upcall_l6g_stl_draw_tabline();
    pub(crate) fn reovim_upcall_l6g_stl_get_trans_bufname(p0: V);
    pub(crate) fn reovim_upcall_l6g_stl_clear_click_defs(p0: *mut ClickDefinition, p1: usize);
    pub(crate) fn reovim_upcall_l6g_stl_global_attribute(p0: i32) -> i32;
    pub(crate) fn reovim_upcall_l6g_stl_build_stl_str_hl(
        p0: V,
        p1: *mut u8,
        p2: usize,
        p3: *mut u8,
        p4: i32,
        p5: i32,
        p6: u32,
        p7: i32,
        p8: V,
        p9: *mut usize,
        p10: V,
        p11: V,
    ) -> i32;
    pub(crate) fn reovim_upcall_l6g_pum_visible() -> bool;
    pub(crate) fn reovim_upcall_l6g_pum_drawn() -> bool;
    pub(crate) fn reovim_upcall_l6g_pum_get_height() -> i32;
    pub(crate) fn reovim_upcall_l6g_pum_clear();
    pub(crate) fn reovim_upcall_l6g_pum_check_clear();
    pub(crate) fn reovim_upcall_l6g_pum_undisplay(p0: bool);
    pub(crate) fn reovim_upcall_l6g_pum_ui_flush();
    pub(crate) fn reovim_upcall_l6g_pum_redraw();
    pub(crate) fn reovim_upcall_l6g_pum_display(p0: V, p1: i32, p2: i32, p3: bool, p4: i32);
    pub(crate) fn reovim_upcall_l6g_pum_set_event_info(p0: *mut Dict);
    pub(crate) fn reovim_upcall_l6g_pum_make_popup(p0: *const u8, p1: i32);
    pub(crate) fn reovim_upcall_l6g_pum_show_popupmenu(p0: V);
    pub(crate) fn reovim_upcall_l6g_dump_pum_width_stats();
    pub(crate) fn reovim_upcall_l6g_terminal_running(p0: V) -> bool;
    pub(crate) fn reovim_upcall_l6g_terminal_check_size(p0: V);
    pub(crate) fn reovim_upcall_l6g_terminal_close(p0: *mut V, p1: i32);
    pub(crate) fn reovim_upcall_l6g_terminal_destroy(p0: *mut V);
    pub(crate) fn reovim_upcall_l6g_terminal_alloc(p0: V, p1: TerminalOptions) -> V;
    pub(crate) fn reovim_upcall_l6g_terminal_enter() -> bool;
    pub(crate) fn reovim_upcall_l6g_terminal_paste(p0: i32, p1: *const ApiString, p2: usize);
    pub(crate) fn reovim_upcall_l6g_on_scrollback_option_changed(p0: V);
    pub(crate) fn reovim_upcall_l6g_terminal_notify_theme(p0: V, p1: bool);
    pub(crate) fn reovim_upcall_l6g_terminal_buf(p0: V) -> i32;
    pub(crate) fn reovim_upcall_l6g_terminal_open(p0: *mut V, p1: V);
    pub(crate) fn reovim_upcall_l6g_terminal_check_refresh();
    #[cfg(not(test))]
    pub fn reovim_upcall_l6g_tui_tinput_layout() -> *const c_void;
    #[cfg(not(test))]
    pub fn reovim_upcall_l6g_tui_enable_extended_underline(p0: V);
    #[cfg(not(test))]
    pub fn reovim_upcall_l6g_tui_handle_term_mode(p0: V, p1: i32, p2: i32);
    #[cfg(not(test))]
    pub fn reovim_upcall_l6g_tui_query_bg_color(p0: V);
    #[cfg(not(test))]
    pub fn reovim_upcall_l6g_tui_set_size(p0: V, p1: i32, p2: i32);
    #[cfg(not(test))]
    pub fn reovim_upcall_l6g_tui_startup_timeout(p0: V);
}

#[cfg(test)]
pub use tui_test_stubs::*;

#[cfg(test)]
#[allow(dead_code, unused_variables, clippy::missing_safety_doc)]
mod tui_test_stubs {
    use super::*;
    pub unsafe extern "C-unwind" fn reovim_upcall_l6g_tui_tinput_layout() -> *const c_void {
        core::ptr::null()
    }
    pub unsafe extern "C-unwind" fn reovim_upcall_l6g_tui_enable_extended_underline(_: V) {}
    pub unsafe extern "C-unwind" fn reovim_upcall_l6g_tui_handle_term_mode(_: V, _: i32, _: i32) {}
    pub unsafe extern "C-unwind" fn reovim_upcall_l6g_tui_query_bg_color(_: V) {}
    pub unsafe extern "C-unwind" fn reovim_upcall_l6g_tui_set_size(_: V, _: i32, _: i32) {}
    pub unsafe extern "C-unwind" fn reovim_upcall_l6g_tui_startup_timeout(_: V) {}
}
