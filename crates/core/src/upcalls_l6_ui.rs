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

/// UI capability index for `kUIMessages`.
pub const K_UI_MESSAGES: i32 = 4;

/// Queries whether the active UI handles `kUIMessages` externally.
///
/// # Safety
/// Must be called on the editor main thread with initialized UI capabilities.
pub unsafe extern "C" fn ui_has_messages() -> bool {
    // SAFETY: Caller upholds main-thread UI initialization invariant.
    unsafe { reovim_upcall_l6u_has(K_UI_MESSAGES) }
}
#[allow(clashing_extern_declarations, dead_code)]
unsafe extern "C-unwind" {
    pub fn reovim_upcall_l6u_init();
    pub fn reovim_upcall_l6u_do_autocmd_uienter_all();
    pub fn reovim_upcall_l6u_flush();
    pub fn reovim_upcall_l6u_has(a: N) -> B;
    pub fn reovim_upcall_l6u_ext() -> *mut B;
    pub fn reovim_upcall_l6u_count() -> *mut usize;
    pub fn reovim_upcall_l6u_cursor_shape();
    pub fn reovim_upcall_l6u_cursor_shape_no_check_conceal();
    pub fn reovim_upcall_l6u_cursor_goto(a: N, b: N);
    pub fn reovim_upcall_l6u_grid_cursor_goto(a: N, b: N, c: N);
    pub fn reovim_upcall_l6u_check_cursor_grid(a: N);
    pub fn reovim_upcall_l6u_current_row() -> N;
    pub fn reovim_upcall_l6u_current_col() -> N;
    pub fn reovim_upcall_l6u_busy_start();
    pub fn reovim_upcall_l6u_busy_stop();
    pub fn reovim_upcall_l6u_mode_info_set();
    pub fn reovim_upcall_l6u_check_mouse();
    pub fn reovim_upcall_l6u_mouse_has(a: N) -> B;
    pub fn reovim_upcall_l6u_default_colors_set();
    pub fn reovim_upcall_l6u_refresh();
    pub fn reovim_upcall_l6u_rgb_attached() -> B;
    pub fn reovim_upcall_l6u_gui_attached() -> B;
    pub fn reovim_upcall_l6u_active() -> usize;
    pub fn reovim_upcall_l6u_vim_beep(a: u32);
    pub fn reovim_upcall_l6u_any_ui_has_hlstate() -> B;
    pub fn reovim_upcall_l6u_remote_ui_has_hlstate(a: CV) -> B;
    pub fn reovim_upcall_l6u_line(a: G, b: N, c: B, d: N, e: N, f: N, g: N, h: B);
    pub fn reovim_upcall_l6u_c_chdir(a: S);
    pub fn reovim_upcall_l6u_c_cmdline_block_append(a: A);
    pub fn reovim_upcall_l6u_c_cmdline_block_show(a: A);
    pub fn reovim_upcall_l6u_c_cmdline_pos(a: I, b: I);
    pub fn reovim_upcall_l6u_c_cmdline_show(a: A, b: I, c: S, d: S, e: I, f: I, g: I);
    pub fn reovim_upcall_l6u_c_error_exit(a: I);
    pub fn reovim_upcall_l6u_c_grid_destroy(a: I);
    pub fn reovim_upcall_l6u_c_grid_resize(a: I, b: I, c: I);
    pub fn reovim_upcall_l6u_c_grid_scroll(a: I, b: I, c: I, d: I, e: I, f: I, g: I);
    pub fn reovim_upcall_l6u_c_hl_attr_define(a: I, b: HlAttrs, c: HlAttrs, d: A);
    pub fn reovim_upcall_l6u_c_msg_showcmd(a: A);
    pub fn reovim_upcall_l6u_c_option_set(a: S, b: O);
    pub fn reovim_upcall_l6u_c_restart(a: S);
    pub fn reovim_upcall_l6u_c_set_title(a: S);
    pub fn reovim_upcall_l6u_c_stop();
    pub fn reovim_upcall_l6u_c_suspend();
    pub fn reovim_upcall_l6u_c_update_menu();
    pub fn reovim_upcall_l6u_c_win_close(a: I);
    pub fn reovim_upcall_l6u_c_win_hide(a: I);
    pub fn reovim_upcall_l6u_c_cmdline_block_hide();
    pub fn reovim_upcall_l6u_c_cmdline_hide(a: I, b: B);
    pub fn reovim_upcall_l6u_c_cmdline_special_char(a: S, b: B, c: I);
    pub fn reovim_upcall_l6u_c_set_icon(a: S);
    pub fn reovim_upcall_l6u_c_msg_history_show(a: A, b: B);
    pub fn reovim_upcall_l6u_c_msg_set_pos(a: I, b: I, c: B, d: S, e: I, f: I);
    pub fn reovim_upcall_l6u_c_msg_show(a: S, b: A, c: B, d: B, e: B, f: O, g: S);
    pub fn reovim_upcall_l6u_c_msg_showmode(a: A);
    pub fn reovim_upcall_l6u_c_win_external_pos(a: I, b: N);
    pub fn reovim_upcall_l6u_c_win_float_pos(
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
    pub fn reovim_upcall_l6u_c_win_pos(a: I, b: N, c: I, d: I, e: I, f: I);
    pub fn reovim_upcall_l6u_c_win_viewport(a: I, b: N, c: I, d: I, e: I, f: I, g: I, h: I);
    pub fn reovim_upcall_l6u_c_win_viewport_margins(a: I, b: N, c: I, d: I, e: I, f: I);
    pub fn reovim_upcall_l6u_free_all_mem();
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
    #[cfg(not(test))]
    pub fn reovim_upcall_l6u_c_hl_group_set(a: S, b: I);
    pub fn reovim_upcall_l6u_syn_set_context_echohl(xp: *mut c_void, arg: *const u8);
    pub fn reovim_upcall_l6u_syn_set_context_syntax(xp: *mut c_void, arg: *const u8);
    pub fn reovim_upcall_l6u_syn_get_info(a0: *mut i32) -> i32;
    pub fn reovim_upcall_l6u_syn_get_id(
        w: *mut c_void,
        lnum: i32,
        col: i32,
        trans: i32,
        spellp: *mut bool,
        keep_state: i32,
    ) -> i32;
    pub fn reovim_upcall_l6u_syn_get_stack_item(a0: i32) -> i32;
    pub fn reovim_upcall_l6u_syn_get_sub_char() -> i32;
    pub fn reovim_upcall_l6u_syn_present(w: *mut c_void) -> bool;
    pub fn reovim_upcall_l6u_syn_get_syntax_name(xp: *mut c_void, idx: i32) -> *mut u8;
    pub fn reovim_upcall_l6u_syn_get_syntime_arg(xp: *mut c_void, idx: i32) -> *mut u8;
    pub fn reovim_upcall_l6u_syn_maybe_enable();
    pub fn reovim_upcall_l6u_syn_stack_free_all(block: *mut c_void);
    pub fn reovim_upcall_l6u_sign_describe_text(buf: *mut u8, text: *mut u32);
    pub fn reovim_upcall_l6u_sign_get_name(xp: *mut c_void, idx: i32) -> *mut u8;
    pub fn reovim_upcall_l6u_sign_free_all();
    pub fn reovim_upcall_l6u_menu_is_separator(name: *const u8) -> bool;
    pub fn reovim_upcall_l6u_menu_show_popupmenu(
        state: i32,
        visual_active: bool,
        visual_select: bool,
        finish_op: bool,
    );
    pub fn reovim_upcall_l6u_menu_get_name(xp: *mut c_void, idx: i32) -> *mut u8;
    pub fn reovim_upcall_l6u_menu_get_names(xp: *mut c_void, idx: i32) -> *mut u8;
    pub fn reovim_upcall_l6u_menu_set_context(
        xp: *mut c_void,
        cmd: *const u8,
        arg: *mut u8,
        forceit: bool,
    ) -> *mut u8;
    pub fn reovim_upcall_l6u_menu_get_cmd_modes(
        cmd: *const u8,
        forceit: bool,
        noremap: *mut i32,
        unmenu: *mut bool,
    ) -> i32;
    pub fn reovim_upcall_l6u_menu_ex_menu(eap: *const c_void);
    pub fn reovim_upcall_l6u_menu_ex_emenu(eap: *const c_void);
    pub fn reovim_upcall_l6u_menu_f_menu_info(
        argvars: *mut crate::value::Value,
        rettv: *mut crate::value::Value,
    );
    pub fn reovim_upcall_l6u_menu_get(
        path_name: *mut u8,
        modes: i32,
        list: *mut crate::value::List,
    ) -> bool;
}

/// # Safety
/// Forwards `:menu` Ex command dispatch to `reovim-ui`.
pub unsafe extern "C" fn ex_menu(eap: *const c_void) {
    // SAFETY: `eap` is a live Ex command argument passed by `ex_docmd`.
    unsafe { reovim_upcall_l6u_menu_ex_menu(eap) }
}

/// # Safety
/// Forwards `:emenu` Ex command dispatch to `reovim-ui`.
pub unsafe extern "C" fn ex_emenu(eap: *const c_void) {
    // SAFETY: `eap` is a live Ex command argument passed by `ex_docmd`.
    unsafe { reovim_upcall_l6u_menu_ex_emenu(eap) }
}

/// # Safety
/// Forwards `menu_info()` builtin dispatch to `reovim-ui`.
use crate::value::Value;
use crate::value::abi_types::EvalFuncData as Data;
pub unsafe extern "C" fn f_menu_info(a: *mut Value, r: *mut Value, _d: Data) {
    // SAFETY: `argvars` and `rettv` follow the Vimscript builtin contract.
    unsafe { reovim_upcall_l6u_menu_f_menu_info(a, r) }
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
    pub unsafe extern "C-unwind" fn reovim_upcall_l6u_c_hl_group_set(_: S, _: I) {}
}

/// Link stubs for `cargo test -p reovim-state`: the real definitions live in upper crates.
#[cfg(test)]
mod link_test_stubs {
    #[allow(unused_imports)]
    use super::*;
    crate::upcall_link_test_stubs! {
        singleton reovim_upcall_l6u_count() -> *mut usize;
        reovim_upcall_l6u_ext() -> *mut B;
    }
    crate::upcall_link_test_stubs! {
        reovim_upcall_l6u_active() -> usize;
        reovim_upcall_l6u_any_ui_has_hlstate() -> B;
        reovim_upcall_l6u_busy_start();
        reovim_upcall_l6u_busy_stop();
        reovim_upcall_l6u_c_chdir(S);
        reovim_upcall_l6u_c_cmdline_block_append(A);
        reovim_upcall_l6u_c_cmdline_block_hide();
        reovim_upcall_l6u_c_cmdline_block_show(A);
        reovim_upcall_l6u_c_cmdline_hide(I, B);
        reovim_upcall_l6u_c_cmdline_pos(I, I);
        reovim_upcall_l6u_c_cmdline_show(A, I, S, S, I, I, I);
        reovim_upcall_l6u_c_cmdline_special_char(S, B, I);
        reovim_upcall_l6u_c_error_exit(I);
        reovim_upcall_l6u_c_grid_destroy(I);
        reovim_upcall_l6u_c_grid_resize(I, I, I);
        reovim_upcall_l6u_c_grid_scroll(I, I, I, I, I, I, I);
        reovim_upcall_l6u_c_hl_attr_define(I, HlAttrs, HlAttrs, A);
        reovim_upcall_l6u_c_msg_history_show(A, B);
        reovim_upcall_l6u_c_msg_set_pos(I, I, B, S, I, I);
        reovim_upcall_l6u_c_msg_show(S, A, B, B, B, O, S);
        reovim_upcall_l6u_c_msg_showcmd(A);
        reovim_upcall_l6u_c_option_set(S, O);
        reovim_upcall_l6u_c_restart(S);
        reovim_upcall_l6u_c_set_icon(S);
        reovim_upcall_l6u_c_set_title(S);
        reovim_upcall_l6u_c_stop();
        reovim_upcall_l6u_c_suspend();
        reovim_upcall_l6u_c_update_menu();
        reovim_upcall_l6u_c_win_close(I);
        reovim_upcall_l6u_c_win_hide(I);
        reovim_upcall_l6u_c_win_viewport_margins(I, N, I, I, I, I);
        reovim_upcall_l6u_check_mouse();
        reovim_upcall_l6u_current_col() -> N;
        reovim_upcall_l6u_current_row() -> N;
        reovim_upcall_l6u_cursor_goto(N, N);
        reovim_upcall_l6u_cursor_shape();
        reovim_upcall_l6u_cursor_shape_no_check_conceal();
        reovim_upcall_l6u_default_colors_set();
        reovim_upcall_l6u_flush();
        reovim_upcall_l6u_grid_cursor_goto(N, N, N);
        reovim_upcall_l6u_gui_attached() -> B;
        reovim_upcall_l6u_has(N) -> B;
        reovim_upcall_l6u_line(G, N, B, N, N, N, N, B);
        reovim_upcall_l6u_mode_info_set();
        reovim_upcall_l6u_mouse_has(N) -> B;
        reovim_upcall_l6u_refresh();
        reovim_upcall_l6u_rgb_attached() -> B;
        reovim_upcall_l6u_vim_beep(u32);
        reovim_upcall_l6u_syn_set_context_echohl(V, U);
        reovim_upcall_l6u_syn_set_context_syntax(V, U);
        reovim_upcall_l6u_syn_get_info(*mut N) -> N;
        reovim_upcall_l6u_syn_get_id(V, N, N, N, *mut B, N) -> N;
        reovim_upcall_l6u_syn_get_stack_item(N) -> N;
        reovim_upcall_l6u_syn_get_sub_char() -> N;
        reovim_upcall_l6u_syn_present(V) -> B;
        reovim_upcall_l6u_syn_get_syntax_name(V, N) -> *mut u8;
        reovim_upcall_l6u_syn_get_syntime_arg(V, N) -> *mut u8;
        reovim_upcall_l6u_syn_maybe_enable();
        reovim_upcall_l6u_syn_stack_free_all(V);
        reovim_upcall_l6u_sign_describe_text(*mut u8, *mut u32);
        reovim_upcall_l6u_sign_get_name(V, N) -> *mut u8;
        reovim_upcall_l6u_sign_free_all();
        reovim_upcall_l6u_menu_is_separator(U) -> B;
        reovim_upcall_l6u_menu_show_popupmenu(N, B, B, B);
        reovim_upcall_l6u_menu_get_name(V, N) -> *mut u8;
        reovim_upcall_l6u_menu_get_names(V, N) -> *mut u8;
        reovim_upcall_l6u_menu_set_context(V, U, *mut u8, B) -> *mut u8;
        reovim_upcall_l6u_menu_get_cmd_modes(U, B, *mut N, *mut B) -> N;
        reovim_upcall_l6u_menu_get(*mut u8, N, *mut crate::value::List) -> B;
        reovim_upcall_l6u_menu_ex_menu(CV);
        reovim_upcall_l6u_menu_ex_emenu(CV);
        reovim_upcall_l6u_menu_f_menu_info(*mut crate::value::Value, *mut crate::value::Value);
        ex_menutranslate(V);
        ex_match(V);
        ex_ownsyntax(V);
        ex_sign(V);
        ex_syntax(V);
        ex_syntime(V);
        f_clearmatches(V, V);
        f_getmatches(V, V);
        f_matchadd(V, V);
        f_matchaddpos(V, V);
        f_matcharg(V, V);
        f_matchdelete(V, V);
        f_setmatches(V, V);
        f_sign_define(V, V);
        f_sign_getdefined(V, V);
        f_sign_getplaced(V, V);
        f_sign_jump(V, V);
        f_sign_place(V, V);
        f_sign_placelist(V, V);
        f_sign_undefine(V, V);
        f_sign_unplace(V, V);
        f_sign_unplacelist(V, V);
        reovim_upcall_l2_buf_has_signs(V) -> B;
        reovim_upcall_l2_get_buffer_signs(V) -> V;
        reovim_upcall_l2_get_shada_parameter(N) -> N;
        reovim_upcall_l2_shada_write_file(*const core::ffi::c_char, B) -> N;
        reovim_upcall_l8_shada_check_marks_read();
        reovim_upcall_l8_shada_encode_buflist() -> S;
        reovim_upcall_l8_shada_encode_gvars() -> S;
        reovim_upcall_l8_shada_encode_jumps() -> S;
        reovim_upcall_l8_shada_encode_regs() -> S;
        reovim_upcall_l8_shada_read_everything(*const u8, B, B) -> N;
        reovim_upcall_l8_shada_read_string(S, N);
        reovim_upcall_l2_sign_set_context_in_sign_cmd(V, *mut u8);
        reovim_upcall_l3_match_clear_matches(V);
        reovim_upcall_l3_reset_expand_highlight();
        reovim_upcall_l3_reset_synblock(V);
        reovim_upcall_l3_syn_can_spell(V, N, N) -> B;
        reovim_upcall_l3_syn_get_foldlevel(V, N) -> N;
        reovim_upcall_l3_syntax_clear(V);
        reovim_upcall_l3_syntax_present(V) -> B;
    }
}
