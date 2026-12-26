//! Link-time downcalls from L1–L5 into L6 (`grid`, `compositor`, `statusline`, `popupmenu`,
//! `terminal`, `tui`).
//!
//! Per R1b: direct link-time `extern "C-unwind"` symbols (inlined under fat LTO, hidden from
//! final binary dynamic exports by `_reovim_*` / `reovim_*` unexport lists). Zero runtime hook
//! tables. Every declaration is type-checked at compile time in `crate::upcall_checks_l6_grid`.
use crate::script::api_object::ApiString;
use crate::value::Dict;
use crate::value::abi_types::{GridView, ScreenGrid, TerminalOptions};
use core::ffi::c_void;
use reovim_base::{menu_items::MenuItems, typed_refs::LiveWindow};
use std::rc::Rc;
type V = *mut c_void;
type G = *mut ScreenGrid;
type W = *mut GridView;
// Rust values are lent here, so the Rust ABI is used; the definitions are in `reovim_ui`.
#[cfg(not(test))]
unsafe extern "Rust" {
    /// Puts the place and the size of the popup menu in `dict`, when it is shown.
    pub safe fn reovim_upcall_l6g_pum_set_event_info(dict: Option<&mut Dict>);
    /// Starts to draw screen line `row` of `win`.
    pub safe fn reovim_upcall_l6g_window_line_start(win: LiveWindow<'_>, row: i32);
    /// The character and the attribute that column `col` of the line in work shows now.
    pub safe fn reovim_upcall_l6g_grid_line_cell(col: i32) -> (u32, i32);
    /// Puts `text` at column `col` of the line in work and returns its width.
    pub safe fn reovim_upcall_l6g_grid_line_text(col: i32, text: &[u8], attr: i32) -> i32;
    /// Shows the menu `items` with line `selected` marked. `changed` says that they are not the
    /// items shown before; a menu of the command line starts at column `start`.
    pub safe fn reovim_upcall_l6g_pum_display(
        items: Rc<MenuItems>,
        selected: i32,
        changed: bool,
        start: i32,
    );
}
#[allow(clashing_extern_declarations, dead_code)]
unsafe extern "C-unwind" {
    pub fn reovim_upcall_l6g_grid_free(p0: G);
    pub fn reovim_upcall_l6g_grid_alloc(p0: G, p1: i32, p2: i32, p3: bool, p4: bool);
    pub fn reovim_upcall_l6g_grid_clear(p0: W, p1: i32, p2: i32, p3: i32, p4: i32, p5: i32);
    pub fn reovim_upcall_l6g_grid_clear_line(p0: G, p1: usize, p2: i32, p3: bool);
    pub fn reovim_upcall_l6g_grid_del_lines(p0: G, p1: i32, p2: i32, p3: i32, p4: i32, p5: i32);
    pub fn reovim_upcall_l6g_grid_ins_lines(p0: G, p1: i32, p2: i32, p3: i32, p4: i32, p5: i32);
    pub fn reovim_upcall_l6g_grid_line_start(p0: W, p1: i32);
    pub safe fn reovim_upcall_l6g_grid_line_flush();
    pub safe fn reovim_upcall_l6g_grid_line_flush_if_valid_row();
    pub safe fn reovim_upcall_l6g_grid_line_fill(p0: i32, p1: i32, p2: u32, p3: i32) -> i32;
    pub safe fn reovim_upcall_l6g_grid_line_put_schar(p0: i32, p1: u32, p2: i32);
    pub fn reovim_upcall_l6g_grid_line_puts(p0: i32, p1: *const u8, p2: i32, p3: i32) -> i32;
    pub safe fn reovim_upcall_l6g_grid_line_mirror(p0: i32);
    pub safe fn reovim_upcall_l6g_grid_line_cursor_goto(p0: i32);
    pub fn reovim_upcall_l6g_grid_getchar(p0: G, p1: i32, p2: i32, p3: *mut i32) -> u32;
    pub fn reovim_upcall_l6g_grid_adjust(p0: W, p1: *mut i32, p2: *mut i32) -> G;
    pub fn reovim_upcall_l6g_grid_assign_handle(p0: G);
    pub fn reovim_upcall_l6g_win_grid_alloc(p0: V);
    pub fn reovim_upcall_l6g_get_win_by_grid_handle(p0: i32) -> V;
    pub safe fn reovim_upcall_l6g_schar_from_char(p0: i32) -> u32;
    pub fn reovim_upcall_l6g_schar_from_str(p0: *const u8) -> u32;
    pub fn reovim_upcall_l6g_schar_from_buf(p0: *const u8, p1: usize) -> u32;
    pub fn reovim_upcall_l6g_schar_get(p0: *mut u8, p1: u32) -> usize;
    pub safe fn reovim_upcall_l6g_schar_high(p0: u32) -> bool;
    pub safe fn reovim_upcall_l6g_schar_get_first_codepoint(p0: u32) -> i32;
    pub fn reovim_upcall_l6g_ui_comp_remove_grid(p0: G);
    pub fn reovim_upcall_l6g_ui_comp_put_grid(
        p0: G,
        p1: i32,
        p2: i32,
        p3: i32,
        p4: i32,
        p5: bool,
        p6: bool,
    ) -> bool;
    pub safe fn reovim_upcall_l6g_ui_comp_layers_adjust(p0: usize, p1: bool);
    pub fn reovim_upcall_l6g_ui_comp_mouse_focus(p0: i32, p1: i32) -> G;
    pub fn reovim_upcall_l6g_ui_comp_get_grid_at_coord(p0: i32, p1: i32) -> G;
    pub fn reovim_upcall_l6g_stl_string_width(p0: *const u8) -> i32;
    pub fn reovim_upcall_l6g_stl_connected(p0: V) -> bool;
    pub fn reovim_upcall_l6g_stl_fillchar_status(p0: *mut i32, p1: V) -> u32;
    pub fn reovim_upcall_l6g_stl_win_redr_status(p0: V);
    pub fn reovim_upcall_l6g_stl_draw_tabline();
    pub fn reovim_upcall_l6g_stl_get_trans_bufname(p0: V);
    pub fn reovim_upcall_l6g_stl_global_attribute(p0: i32) -> i32;
    pub fn reovim_upcall_l6g_stl_build_stl_str_hl(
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
    pub safe fn reovim_upcall_l6g_pum_visible() -> bool;
    pub safe fn reovim_upcall_l6g_pum_drawn() -> bool;
    pub safe fn reovim_upcall_l6g_pum_get_height() -> i32;
    pub safe fn reovim_upcall_l6g_pum_clear();
    pub safe fn reovim_upcall_l6g_pum_check_clear();
    pub safe fn reovim_upcall_l6g_pum_undisplay(p0: bool);
    pub safe fn reovim_upcall_l6g_pum_ui_flush();
    pub safe fn reovim_upcall_l6g_pum_redraw();
    pub fn reovim_upcall_l6g_pum_make_popup(p0: *const u8, p1: i32);
    pub safe fn reovim_upcall_l6g_dump_pum_width_stats();
    pub fn reovim_upcall_l6g_terminal_running(p0: V) -> bool;
    pub fn reovim_upcall_l6g_terminal_check_size(p0: V);
    pub fn reovim_upcall_l6g_terminal_close(p0: *mut V, p1: i32);
    pub fn reovim_upcall_l6g_terminal_destroy(p0: *mut V);
    pub fn reovim_upcall_l6g_terminal_alloc(p0: V, p1: TerminalOptions) -> V;
    pub fn reovim_upcall_l6g_terminal_enter() -> bool;
    pub fn reovim_upcall_l6g_terminal_paste(p0: i32, p1: *const ApiString, p2: usize);
    pub fn reovim_upcall_l6g_on_scrollback_option_changed(p0: V);
    pub fn reovim_upcall_l6g_terminal_notify_theme(p0: V, p1: bool);
    pub fn reovim_upcall_l6g_terminal_buf(p0: V) -> i32;
    pub fn reovim_upcall_l6g_terminal_open(p0: *mut V, p1: V);
    pub fn reovim_upcall_l6g_terminal_check_refresh();
    #[cfg(not(test))]
    pub safe fn reovim_upcall_l6g_tui_tinput_layout() -> *const c_void;
    #[cfg(not(test))]
    pub fn reovim_upcall_l6g_tui_enable_extended_underline(p0: V);
    #[cfg(not(test))]
    pub fn reovim_upcall_l6g_tui_handle_term_mode(p0: V, p1: i32, p2: i32);
    #[cfg(not(test))]
    pub fn reovim_upcall_l6g_tui_query_bg_color(p0: V);
    #[cfg(not(test))]
    pub fn reovim_upcall_l6g_tui_set_size(p0: V, p1: i32, p2: i32);
    #[cfg(not(test))]
    pub safe fn reovim_upcall_l6g_tui_startup_timeout(p0: V);
    #[cfg(not(test))]
    pub safe fn reovim_upcall_l6g_comp_syn_init();
    #[cfg(not(test))]
    pub fn reovim_upcall_l6g_terminal_init();
    #[cfg(not(test))]
    pub fn reovim_upcall_l6g_terminal_teardown();
    #[cfg(not(test))]
    pub fn reovim_upcall_l6g_terminal_receive(p0: V, p1: *const u8, p2: usize);
    #[cfg(not(test))]
    pub fn reovim_upcall_l6g_terminal_set_state(p0: V, p1: bool);
}

#[cfg(test)]
pub use tui_test_stubs::*;

#[cfg(test)]
#[allow(dead_code, unused_variables, clippy::missing_safety_doc)]
mod tui_test_stubs {
    use super::*;
    pub fn reovim_upcall_l6g_pum_set_event_info(_: Option<&mut Dict>) {}
    pub fn reovim_upcall_l6g_window_line_start(_: LiveWindow<'_>, _: i32) {}
    pub fn reovim_upcall_l6g_pum_display(_: Rc<MenuItems>, _: i32, _: bool, _: i32) {}
    pub fn reovim_upcall_l6g_grid_line_cell(_: i32) -> (u32, i32) {
        (0, 0)
    }
    pub fn reovim_upcall_l6g_grid_line_text(_: i32, _: &[u8], _: i32) -> i32 {
        0
    }
    pub extern "C-unwind" fn reovim_upcall_l6g_tui_tinput_layout() -> *const c_void {
        core::ptr::null()
    }
    pub unsafe extern "C-unwind" fn reovim_upcall_l6g_tui_enable_extended_underline(_: V) {}
    pub unsafe extern "C-unwind" fn reovim_upcall_l6g_tui_handle_term_mode(_: V, _: i32, _: i32) {}
    pub unsafe extern "C-unwind" fn reovim_upcall_l6g_tui_query_bg_color(_: V) {}
    pub unsafe extern "C-unwind" fn reovim_upcall_l6g_tui_set_size(_: V, _: i32, _: i32) {}
    pub extern "C-unwind" fn reovim_upcall_l6g_tui_startup_timeout(_: V) {}
    pub extern "C-unwind" fn reovim_upcall_l6g_comp_syn_init() {}
    pub unsafe extern "C-unwind" fn reovim_upcall_l6g_terminal_init() {}
    pub unsafe extern "C-unwind" fn reovim_upcall_l6g_terminal_teardown() {}
    pub unsafe extern "C-unwind" fn reovim_upcall_l6g_terminal_receive(
        _: V,
        _: *const u8,
        _: usize,
    ) {
    }
    pub unsafe extern "C-unwind" fn reovim_upcall_l6g_terminal_set_state(_: V, _: bool) {}
}

/// Link stubs for `cargo test -p reovim-state`: the real definitions live in upper crates.
#[cfg(test)]
mod link_test_stubs {
    #[allow(unused_imports)]
    use super::*;
    crate::upcall_link_test_stubs! {
        reovim_upcall_l6g_dump_pum_width_stats();
        reovim_upcall_l6g_get_win_by_grid_handle(i32) -> V;
        reovim_upcall_l6g_grid_adjust(W, *mut i32, *mut i32) -> G;
        reovim_upcall_l6g_grid_alloc(G, i32, i32, bool, bool);
        reovim_upcall_l6g_grid_assign_handle(G);
        reovim_upcall_l6g_grid_clear(W, i32, i32, i32, i32, i32);
        reovim_upcall_l6g_grid_clear_line(G, usize, i32, bool);
        reovim_upcall_l6g_grid_del_lines(G, i32, i32, i32, i32, i32);
        reovim_upcall_l6g_grid_free(G);
        reovim_upcall_l6g_grid_getchar(G, i32, i32, *mut i32) -> u32;
        reovim_upcall_l6g_grid_ins_lines(G, i32, i32, i32, i32, i32);
        reovim_upcall_l6g_grid_line_cursor_goto(i32);
        reovim_upcall_l6g_grid_line_fill(i32, i32, u32, i32) -> i32;
        reovim_upcall_l6g_grid_line_flush();
        reovim_upcall_l6g_grid_line_flush_if_valid_row();
        reovim_upcall_l6g_grid_line_mirror(i32);
        reovim_upcall_l6g_grid_line_put_schar(i32, u32, i32);
        reovim_upcall_l6g_grid_line_puts(i32, *const u8, i32, i32) -> i32;
        reovim_upcall_l6g_grid_line_start(W, i32);
        reovim_upcall_l6g_on_scrollback_option_changed(V);
        reovim_upcall_l6g_pum_check_clear();
        reovim_upcall_l6g_pum_clear();
        reovim_upcall_l6g_pum_drawn() -> bool;
        reovim_upcall_l6g_pum_get_height() -> i32;
        reovim_upcall_l6g_pum_make_popup(*const u8, i32);
        reovim_upcall_l6g_pum_redraw();
        reovim_upcall_l6g_pum_undisplay(bool);
        reovim_upcall_l6g_pum_visible() -> bool;
        reovim_upcall_l6g_schar_from_buf(*const u8, usize) -> u32;
        reovim_upcall_l6g_schar_from_char(i32) -> u32;
        reovim_upcall_l6g_schar_from_str(*const u8) -> u32;
        reovim_upcall_l6g_schar_get(*mut u8, u32) -> usize;
        reovim_upcall_l6g_stl_build_stl_str_hl(V, *mut u8, usize, *mut u8, i32, i32, u32, i32, V, *mut usize, V, V) -> i32;
        reovim_upcall_l6g_stl_connected(V) -> bool;
        reovim_upcall_l6g_stl_draw_tabline();
        reovim_upcall_l6g_stl_fillchar_status(*mut i32, V) -> u32;
        reovim_upcall_l6g_stl_get_trans_bufname(V);
        reovim_upcall_l6g_stl_global_attribute(i32) -> i32;
        reovim_upcall_l6g_stl_string_width(*const u8) -> i32;
        reovim_upcall_l6g_stl_win_redr_status(V);
        reovim_upcall_l6g_terminal_alloc(V, TerminalOptions) -> V;
        reovim_upcall_l6g_terminal_buf(V) -> i32;
        reovim_upcall_l6g_terminal_check_refresh();
        reovim_upcall_l6g_terminal_check_size(V);
        reovim_upcall_l6g_terminal_close(*mut V, i32);
        reovim_upcall_l6g_terminal_destroy(*mut V);
        reovim_upcall_l6g_terminal_enter() -> bool;
        reovim_upcall_l6g_terminal_notify_theme(V, bool);
        reovim_upcall_l6g_terminal_open(*mut V, V);
        reovim_upcall_l6g_terminal_paste(i32, *const ApiString, usize);
        reovim_upcall_l6g_terminal_running(V) -> bool;
        reovim_upcall_l6g_ui_comp_get_grid_at_coord(i32, i32) -> G;
        reovim_upcall_l6g_ui_comp_mouse_focus(i32, i32) -> G;
        reovim_upcall_l6g_ui_comp_put_grid(G, i32, i32, i32, i32, bool, bool) -> bool;
        reovim_upcall_l6g_ui_comp_remove_grid(G);
    }
}
