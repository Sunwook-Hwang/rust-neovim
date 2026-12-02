//! Link-time downcalls from L1–L5 into L6 (`ui` and `ui_client`).
//!
//! Per R1b: direct link-time `extern "C-unwind"` symbols (inlined under fat LTO, hidden from
//! final binary dynamic exports by `_reovim_*` / `reovim_*` unexport lists). Zero runtime hook
//! tables. Every declaration is type-checked at compile time in `crate::upcall_checks_l6_ui`.
use crate::script::api_object::{ApiArray, ApiError, ApiObject, ApiString, HlAttrs};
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
#[allow(clashing_extern_declarations, dead_code)]
unsafe extern "C-unwind" {
    pub(crate) fn reovim_upcall_l6u_init();
    pub(crate) fn reovim_upcall_l6u_do_autocmd_uienter_all();
    pub(crate) fn reovim_upcall_l6u_flush();
    pub(crate) fn reovim_upcall_l6u_has(a: N) -> B;
    pub(crate) fn reovim_upcall_l6u_ext() -> *mut B;
    pub(crate) fn reovim_upcall_l6u_count() -> *mut usize;
    pub(crate) fn reovim_upcall_l6u_cursor_shape();
    pub(crate) fn reovim_upcall_l6u_cursor_shape_no_check_conceal();
    pub(crate) fn reovim_upcall_l6u_cursor_goto(a: N, b: N);
    pub(crate) fn reovim_upcall_l6u_grid_cursor_goto(a: N, b: N, c: N);
    pub(crate) fn reovim_upcall_l6u_check_cursor_grid(a: N);
    pub(crate) fn reovim_upcall_l6u_current_row() -> N;
    pub(crate) fn reovim_upcall_l6u_current_col() -> N;
    pub(crate) fn reovim_upcall_l6u_busy_start();
    pub(crate) fn reovim_upcall_l6u_busy_stop();
    pub(crate) fn reovim_upcall_l6u_mode_info_set();
    pub(crate) fn reovim_upcall_l6u_check_mouse();
    pub(crate) fn reovim_upcall_l6u_mouse_has(a: N) -> B;
    pub(crate) fn reovim_upcall_l6u_default_colors_set();
    pub(crate) fn reovim_upcall_l6u_refresh();
    pub(crate) fn reovim_upcall_l6u_rgb_attached() -> B;
    pub(crate) fn reovim_upcall_l6u_gui_attached() -> B;
    pub(crate) fn reovim_upcall_l6u_active() -> usize;
    pub(crate) fn reovim_upcall_l6u_vim_beep(a: u32);
    pub(crate) fn reovim_upcall_l6u_any_ui_has_hlstate() -> B;
    pub(crate) fn reovim_upcall_l6u_remote_ui_has_hlstate(a: CV) -> B;
    pub(crate) fn reovim_upcall_l6u_line(a: G, b: N, c: B, d: N, e: N, f: N, g: N, h: B);
    pub(crate) fn reovim_upcall_l6u_c_chdir(a: S);
    pub(crate) fn reovim_upcall_l6u_c_cmdline_block_append(a: A);
    pub(crate) fn reovim_upcall_l6u_c_cmdline_block_show(a: A);
    pub(crate) fn reovim_upcall_l6u_c_cmdline_pos(a: I, b: I);
    pub(crate) fn reovim_upcall_l6u_c_cmdline_show(a: A, b: I, c: S, d: S, e: I, f: I, g: I);
    pub(crate) fn reovim_upcall_l6u_c_error_exit(a: I);
    pub(crate) fn reovim_upcall_l6u_c_grid_destroy(a: I);
    pub(crate) fn reovim_upcall_l6u_c_grid_resize(a: I, b: I, c: I);
    pub(crate) fn reovim_upcall_l6u_c_grid_scroll(a: I, b: I, c: I, d: I, e: I, f: I, g: I);
    pub(crate) fn reovim_upcall_l6u_c_hl_attr_define(a: I, b: HlAttrs, c: HlAttrs, d: A);
    pub(crate) fn reovim_upcall_l6u_c_msg_showcmd(a: A);
    pub(crate) fn reovim_upcall_l6u_c_option_set(a: S, b: O);
    pub(crate) fn reovim_upcall_l6u_c_restart(a: S);
    pub(crate) fn reovim_upcall_l6u_c_set_title(a: S);
    pub(crate) fn reovim_upcall_l6u_c_stop();
    pub(crate) fn reovim_upcall_l6u_c_suspend();
    pub(crate) fn reovim_upcall_l6u_c_update_menu();
    pub(crate) fn reovim_upcall_l6u_c_win_close(a: I);
    pub(crate) fn reovim_upcall_l6u_c_win_hide(a: I);
    pub(crate) fn reovim_upcall_l6u_c_cmdline_block_hide();
    pub(crate) fn reovim_upcall_l6u_c_cmdline_hide(a: I, b: B);
    pub(crate) fn reovim_upcall_l6u_c_cmdline_special_char(a: S, b: B, c: I);
    pub(crate) fn reovim_upcall_l6u_c_set_icon(a: S);
    pub(crate) fn reovim_upcall_l6u_c_msg_history_show(a: A, b: B);
    pub(crate) fn reovim_upcall_l6u_c_msg_set_pos(a: I, b: I, c: B, d: S, e: I, f: I);
    pub(crate) fn reovim_upcall_l6u_c_msg_show(a: S, b: A, c: B, d: B, e: B, f: O, g: S);
    pub(crate) fn reovim_upcall_l6u_c_msg_showmode(a: A);
    pub(crate) fn reovim_upcall_l6u_c_win_external_pos(a: I, b: N);
    pub(crate) fn reovim_upcall_l6u_c_win_float_pos(
        a: I,
        b: N,
        c: S,
        d: I,
        e: f64,
        f: f64,
        g: B,
        h: I,
        i: I,
        j: I,
        k: I,
    );
    pub(crate) fn reovim_upcall_l6u_c_win_pos(a: I, b: N, c: I, d: I, e: I, f: I);
    pub(crate) fn reovim_upcall_l6u_c_win_viewport(a: I, b: N, c: I, d: I, e: I, f: I, g: I, h: I);
    pub(crate) fn reovim_upcall_l6u_c_win_viewport_margins(a: I, b: N, c: I, d: I, e: I, f: I);
    pub(crate) fn reovim_upcall_l6u_free_all_mem();
    #[cfg(not(test))]
    pub fn reovim_upcall_l6u_cl_free_all_mem();
    #[cfg(not(test))]
    pub fn reovim_upcall_l6u_cl_ascii_runs_negotiated() -> B;
    #[cfg(not(test))]
    pub fn reovim_upcall_l6u_cl_attach_to_restarted_server();
    #[cfg(not(test))]
    pub fn reovim_upcall_l6u_cl_get_redraw_handler(a: U, b: usize, c: E) -> UiClientHandler;
    #[cfg(not(test))]
    pub fn reovim_upcall_l6u_cl_stop();
    #[cfg(not(test))]
    pub fn reovim_upcall_l6u_cl_run() -> !;
    #[cfg(not(test))]
    pub fn reovim_upcall_l6u_cl_start_server(a: U, b: usize, c: *const U) -> u64;
    #[cfg(not(test))]
    pub fn reovim_upcall_l6u_cl_event_raw_line(a: V);
    #[cfg(not(test))]
    pub fn reovim_upcall_l6u_is_grid_line_handler(a: CV) -> B;
    #[cfg(not(test))]
    pub fn reovim_upcall_l6u_is_redraw_handler(a: CV) -> B;
    #[cfg(not(test))]
    pub fn reovim_upcall_l6u_handle_ui_client_redraw(a: u64, b: A, c: V, d: E) -> O;
}

#[cfg(test)]
pub use ui_client_test_stubs::*;

#[cfg(test)]
#[allow(dead_code, unused_variables, clippy::missing_safety_doc)]
mod ui_client_test_stubs {
    use super::*;
    pub unsafe extern "C-unwind" fn reovim_upcall_l6u_cl_free_all_mem() {}
    pub unsafe extern "C-unwind" fn reovim_upcall_l6u_cl_ascii_runs_negotiated() -> B {
        false
    }
    pub unsafe extern "C-unwind" fn reovim_upcall_l6u_cl_attach_to_restarted_server() {}
    pub unsafe extern "C-unwind" fn reovim_upcall_l6u_cl_get_redraw_handler(
        _: U,
        _: usize,
        _: E,
    ) -> UiClientHandler {
        unreachable!("reovim-ui not linked in reovim-state --lib unit tests")
    }
    pub unsafe extern "C-unwind" fn reovim_upcall_l6u_cl_stop() {}
    pub unsafe extern "C-unwind" fn reovim_upcall_l6u_cl_run() -> ! {
        unreachable!("reovim-ui not linked in reovim-state --lib unit tests")
    }
    pub unsafe extern "C-unwind" fn reovim_upcall_l6u_cl_start_server(
        _: U,
        _: usize,
        _: *const U,
    ) -> u64 {
        0
    }
    pub unsafe extern "C-unwind" fn reovim_upcall_l6u_cl_event_raw_line(_: V) {}
    pub unsafe extern "C-unwind" fn reovim_upcall_l6u_is_grid_line_handler(_: CV) -> B {
        false
    }
    pub unsafe extern "C-unwind" fn reovim_upcall_l6u_is_redraw_handler(_: CV) -> B {
        false
    }
    pub unsafe extern "C-unwind" fn reovim_upcall_l6u_handle_ui_client_redraw(
        _: u64,
        _: A,
        _: V,
        _: E,
    ) -> O {
        unreachable!("reovim-ui not linked in reovim-state --lib unit tests")
    }
}
