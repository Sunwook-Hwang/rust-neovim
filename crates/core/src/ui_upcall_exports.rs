//! L6 (`ui` and `ui_client`) link-time downcall shims for L1–L5 (`upcalls_l6_ui.rs`).
use crate::script::api_object::{ApiArray, ApiError, ApiObject, ApiString, HlAttrs};
use crate::ui as u;
use crate::ui::retired as ur;
use crate::ui::retired::reovim_ui_host as UH;
use crate::ui_client as uc;
use crate::ui_client::retired as ucr;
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
macro_rules! e {
    ($name:ident, ($($arg:ident : $ty:ty),* $(,)?) -> $ret:ty, $body:expr) => {
        #[unsafe(export_name = stringify!($name))]
        #[allow(unused_unsafe, clippy::too_many_arguments)]
        pub(crate) unsafe extern "C-unwind" fn $name($($arg: $ty),*) -> $ret {
            // SAFETY: Caller obeys target L6 ui/ui_client ABI contract; static host is a singleton.
            unsafe { $body }
        }
    };
    ($name:ident, ($($arg:ident : $ty:ty),* $(,)?), $body:expr) => {
        #[unsafe(export_name = stringify!($name))]
        #[allow(unused_unsafe, clippy::too_many_arguments)]
        pub(crate) unsafe extern "C-unwind" fn $name($($arg: $ty),*) {
            // SAFETY: Caller obeys target L6 ui/ui_client ABI contract; static host is a singleton.
            unsafe { $body }
        }
    };
}
e!(reovim_upcall_l6u_init, (), u::init());
e!(
    reovim_upcall_l6u_do_autocmd_uienter_all,
    (),
    u::do_autocmd_uienter_all()
);
e!(reovim_upcall_l6u_flush, (), u::flush());
e!(reovim_upcall_l6u_has, (ext: N) -> B, ur::ui_has(ext));
e!(reovim_upcall_l6u_ext, () -> *mut B, (&raw mut ur::ui_ext).cast());
e!(reovim_upcall_l6u_count, () -> *mut usize, (&raw mut ur::ui_count).cast());
e!(reovim_upcall_l6u_cursor_shape, (), u::ui_cursor_shape());
e!(
    reovim_upcall_l6u_cursor_shape_no_check_conceal,
    (),
    u::reovim_ui_cursor_shape_no_check_conceal(&raw const UH)
);
e!(reovim_upcall_l6u_cursor_goto, (row: N, col: N), ur::ui_cursor_goto(row, col));
e!(reovim_upcall_l6u_grid_cursor_goto, (grid: N, row: N, col: N), u::reovim_ui_grid_cursor_goto(grid, row, col, &raw const UH));
e!(reovim_upcall_l6u_check_cursor_grid, (grid: N), u::reovim_ui_check_cursor_grid(grid, &raw const UH));
e!(reovim_upcall_l6u_current_row, () -> N, ur::ui_current_row());
e!(reovim_upcall_l6u_current_col, () -> N, ur::ui_current_col());
e!(reovim_upcall_l6u_busy_start, (), u::ui_busy_start());
e!(reovim_upcall_l6u_busy_stop, (), u::ui_busy_stop());
e!(
    reovim_upcall_l6u_mode_info_set,
    (),
    u::reovim_ui_mode_info_set(&raw const UH)
);
e!(
    reovim_upcall_l6u_check_mouse,
    (),
    u::reovim_ui_check_mouse(&raw const UH)
);
e!(reovim_upcall_l6u_mouse_has, (mode: N) -> B, u::reovim_ui_mouse_has(mode, &raw const UH));
e!(
    reovim_upcall_l6u_default_colors_set,
    (),
    u::reovim_ui_default_colors_set(&raw const UH)
);
e!(
    reovim_upcall_l6u_refresh,
    (),
    u::reovim_ui_refresh(&raw const UH)
);
e!(reovim_upcall_l6u_rgb_attached, () -> B, ur::ui_rgb_attached());
e!(reovim_upcall_l6u_gui_attached, () -> B, ur::ui_gui_attached());
e!(reovim_upcall_l6u_active, () -> usize, ur::ui_active());
e!(reovim_upcall_l6u_vim_beep, (val: u32), ur::vim_beep(val));
e!(reovim_upcall_l6u_any_ui_has_hlstate, () -> B, ur::any_ui_has_hlstate());
e!(reovim_upcall_l6u_remote_ui_has_hlstate, (ui: CV) -> B, (*ui.cast::<u::RemoteUi>()).extensions[7]);
e!(reovim_upcall_l6u_line, (g: G, r: N, inv: B, s: N, e: N, cl: N, attr: N, wrap: B), u::reovim_ui_line(g.cast(), r, inv, s, e, cl, attr, wrap, &raw const UH));
e!(reovim_upcall_l6u_c_chdir, (p: S), ur::ui_call_chdir(p));
e!(reovim_upcall_l6u_c_cmdline_block_append, (l: A), ur::ui_call_cmdline_block_append(l));
e!(reovim_upcall_l6u_c_cmdline_block_show, (l: A), ur::ui_call_cmdline_block_show(l));
e!(reovim_upcall_l6u_c_cmdline_pos, (pos: I, lv: I), ur::ui_call_cmdline_pos(pos, lv));
e!(reovim_upcall_l6u_c_cmdline_show, (c: A, pos: I, fc: S, pr: S, ind: I, lv: I, hl: I), ur::ui_call_cmdline_show(c, pos, fc, pr, ind, lv, hl));
e!(reovim_upcall_l6u_c_error_exit, (st: I), ur::ui_call_error_exit(st));
e!(reovim_upcall_l6u_c_grid_destroy, (g: I), ur::ui_call_grid_destroy(g));
e!(reovim_upcall_l6u_c_grid_resize, (g: I, w: I, h: I), ur::ui_call_grid_resize(g, w, h));
e!(reovim_upcall_l6u_c_grid_scroll, (g: I, t: I, b: I, l: I, r: I, rows: I, cols: I), ur::ui_call_grid_scroll(g, t, b, l, r, rows, cols));
e!(reovim_upcall_l6u_c_hl_attr_define, (id: I, rgb: HlAttrs, ct: HlAttrs, info: A), ur::ui_call_hl_attr_define(id, rgb, ct, info));
e!(reovim_upcall_l6u_c_msg_showcmd, (c: A), ur::ui_call_msg_showcmd(c));
e!(reovim_upcall_l6u_c_option_set, (n: S, v: O), ur::ui_call_option_set(n, v));
e!(reovim_upcall_l6u_c_restart, (addr: S), ur::ui_call_restart(addr));
e!(reovim_upcall_l6u_c_set_title, (t: S), ur::ui_call_set_title(t));
e!(reovim_upcall_l6u_c_stop, (), ur::ui_call_stop());
e!(reovim_upcall_l6u_c_suspend, (), ur::ui_call_suspend());
e!(
    reovim_upcall_l6u_c_update_menu,
    (),
    ur::ui_call_update_menu()
);
e!(reovim_upcall_l6u_c_win_close, (g: I), ur::ui_call_win_close(g));
e!(reovim_upcall_l6u_c_win_hide, (g: I), ur::ui_call_win_hide(g));
e!(
    reovim_upcall_l6u_c_cmdline_block_hide,
    (),
    ur::ui_call_cmdline_block_hide()
);
e!(reovim_upcall_l6u_c_cmdline_hide, (lv: I, ab: B), ur::ui_call_cmdline_hide(lv, ab));
e!(reovim_upcall_l6u_c_cmdline_special_char, (c: S, sh: B, lv: I), ur::ui_call_cmdline_special_char(c, sh, lv));
e!(reovim_upcall_l6u_c_set_icon, (ic: S), ur::ui_call_set_icon(ic));
e!(reovim_upcall_l6u_c_msg_history_show, (e: A, pc: B), ur::ui_call_msg_history_show(e, pc));
e!(reovim_upcall_l6u_c_msg_set_pos, (g: I, r: I, sc: B, sep: S, z: I, ci: I), ur::ui_call_msg_set_pos(g, r, sc, sep, z, ci));
e!(reovim_upcall_l6u_c_msg_show, (k: S, c: A, rl: B, h: B, ap: B, id: O, tr: S), ur::ui_call_msg_show(k, c, rl, h, ap, id, tr));
e!(reovim_upcall_l6u_c_msg_showmode, (c: A), ur::ui_call_msg_showmode(c));
e!(reovim_upcall_l6u_c_win_external_pos, (g: I, w: N), ur::ui_call_win_external_pos(g, w));
e!(reovim_upcall_l6u_c_win_float_pos, (g: I, w: N, a: S, ag: I, ar: f64, ac: f64, me: B, z: I, ci: I, sr: I, sc: I), ur::ui_call_win_float_pos(g, w, a, ag, ar, ac, me, z, ci, sr, sc));
e!(reovim_upcall_l6u_c_win_pos, (g: I, w: N, sr: I, sc: I, wd: I, ht: I), ur::ui_call_win_pos(g, w, sr, sc, wd, ht));
e!(reovim_upcall_l6u_c_win_viewport, (g: I, w: N, tl: I, bl: I, cl: I, cc: I, lc: I, sd: I), ur::ui_call_win_viewport(g, w, tl, bl, cl, cc, lc, sd));
e!(reovim_upcall_l6u_c_win_viewport_margins, (g: I, w: N, t: I, b: I, l: I, r: I), ur::ui_call_win_viewport_margins(g, w, t, b, l, r));
e!(
    reovim_upcall_l6u_free_all_mem,
    (),
    u::reovim_ui_free_all_mem(&raw const UH)
);
e!(
    reovim_upcall_l6u_cl_free_all_mem,
    (),
    uc::reovim_ui_client_free_all_mem(&raw const ucr::reovim_ui_client_host)
);
e!(reovim_upcall_l6u_cl_ascii_runs_negotiated, () -> B, uc::ascii_runs_negotiated());
e!(
    reovim_upcall_l6u_cl_attach_to_restarted_server,
    (),
    ucr::ui_client_attach_to_restarted_server()
);
e!(reovim_upcall_l6u_cl_get_redraw_handler, (a: U, b: usize, c: E) -> UiClientHandler, ucr::ui_client_get_redraw_handler(a, b, c));
e!(reovim_upcall_l6u_cl_stop, (), ucr::ui_client_stop());
e!(reovim_upcall_l6u_cl_run, () -> !, ucr::ui_client_run());
e!(reovim_upcall_l6u_cl_start_server, (a: U, b: usize, c: *const U) -> u64, ucr::ui_client_start_server(a, b, c));
e!(reovim_upcall_l6u_cl_event_raw_line, (a: V), ucr::ui_client_event_raw_line(a.cast()));
e!(reovim_upcall_l6u_is_grid_line_handler, (a: CV) -> B, core::ptr::eq(a, ucr::ui_client_event_grid_line as *const () as CV));
e!(reovim_upcall_l6u_is_redraw_handler, (a: CV) -> B, core::ptr::eq(a, ucr::handle_ui_client_redraw as *const () as CV));
