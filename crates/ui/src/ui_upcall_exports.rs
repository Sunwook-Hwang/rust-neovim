//! L6 (`ui` and `ui_client`) link-time downcall shims for L1–L5 (`upcalls_l6_ui.rs`).
use crate::script::api_object::{ApiArray, ApiObject, ApiString, HlAttrs};
use crate::ui as u;
use crate::ui::retired as ur;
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
macro_rules! e {
    // Any caller may call it with any values: the types are plain scalars, and `$body` is safe code.
    (safe $name:ident, ($($arg:ident : $ty:ty),* $(,)?) $(-> $ret:ty)?, $body:expr) => {
        #[unsafe(export_name = stringify!($name))]
        pub extern "C-unwind" fn $name($($arg: $ty),*) $(-> $ret)? {
            $body
        }
        const _: () = {
            $(reovim_command::assert_scalar::<$ty>();)*
            $(reovim_command::assert_scalar::<$ret>();)?
        };
    };
    // `$body` is safe code, but the signature carries a pointer, or an API value that holds one.
    (raw $name:ident, ($($arg:ident : $ty:ty),* $(,)?) $(-> $ret:ty)?, $body:expr) => {
        #[unsafe(export_name = stringify!($name))]
        pub unsafe extern "C-unwind" fn $name($($arg: $ty),*) $(-> $ret)? {
            $body
        }
    };
    ($name:ident, ($($arg:ident : $ty:ty),* $(,)?) -> $ret:ty, $body:expr) => {
        #[unsafe(export_name = stringify!($name))]
        #[allow(clippy::too_many_arguments)]
        pub unsafe extern "C-unwind" fn $name($($arg: $ty),*) -> $ret {
            // SAFETY: Caller obeys target L6 ui/ui_client ABI contract; static host is a singleton.
            unsafe { $body }
        }
    };
    ($name:ident, ($($arg:ident : $ty:ty),* $(,)?), $body:expr) => {
        #[unsafe(export_name = stringify!($name))]
        #[allow(clippy::too_many_arguments)]
        pub unsafe extern "C-unwind" fn $name($($arg: $ty),*) {
            // SAFETY: Caller obeys target L6 ui/ui_client ABI contract; static host is a singleton.
            unsafe { $body }
        }
    };
}
e!(safe reovim_upcall_l6u_init, (), u::init());
e!(
    safe reovim_upcall_l6u_do_autocmd_uienter_all,
    (),
    u::do_autocmd_uienter_all()
);
e!(safe reovim_upcall_l6u_flush, (), u::flush());
e!(safe reovim_upcall_l6u_has, (ext: N) -> B, ur::ui_has(ext));
e!(raw reovim_upcall_l6u_ext, () -> *mut B, ur::ui_ext_ptr());
e!(raw reovim_upcall_l6u_count, () -> *mut usize, ur::ui_count_ptr());
e!(safe reovim_upcall_l6u_cursor_shape, (), u::ui_cursor_shape());
e!(
    safe reovim_upcall_l6u_cursor_shape_no_check_conceal,
    (),
    u::reovim_ui_cursor_shape_no_check_conceal()
);
e!(safe reovim_upcall_l6u_cursor_goto, (row: N, col: N), ur::ui_cursor_goto(row, col));
e!(safe reovim_upcall_l6u_grid_cursor_goto, (grid: N, row: N, col: N), u::reovim_ui_grid_cursor_goto(grid, row, col));
e!(safe reovim_upcall_l6u_check_cursor_grid, (grid: N), u::reovim_ui_check_cursor_grid(grid));
e!(safe reovim_upcall_l6u_current_row, () -> N, ur::ui_current_row());
e!(safe reovim_upcall_l6u_current_col, () -> N, ur::ui_current_col());
e!(safe reovim_upcall_l6u_busy_start, (), u::ui_busy_start());
e!(safe reovim_upcall_l6u_busy_stop, (), u::ui_busy_stop());
e!(
    safe reovim_upcall_l6u_mode_info_set,
    (),
    u::reovim_ui_mode_info_set()
);
e!(
    safe reovim_upcall_l6u_check_mouse,
    (),
    u::reovim_ui_check_mouse()
);
e!(safe reovim_upcall_l6u_mouse_has, (mode: N) -> B, u::reovim_ui_mouse_has(mode));
e!(
    safe reovim_upcall_l6u_default_colors_set,
    (),
    u::reovim_ui_default_colors_set()
);
e!(safe reovim_upcall_l6u_refresh, (), u::reovim_ui_refresh());
e!(safe reovim_upcall_l6u_rgb_attached, () -> B, ur::ui_rgb_attached());
e!(safe reovim_upcall_l6u_gui_attached, () -> B, ur::ui_gui_attached());
e!(safe reovim_upcall_l6u_active, () -> usize, ur::ui_active());
e!(safe reovim_upcall_l6u_vim_beep, (val: u32), ur::vim_beep(val));
e!(safe reovim_upcall_l6u_any_ui_has_hlstate, () -> B, ur::any_ui_has_hlstate());
e!(reovim_upcall_l6u_remote_ui_has_hlstate, (ui: CV) -> B, (*ui.cast::<u::RemoteUi>()).extensions[7]);
e!(reovim_upcall_l6u_line, (g: G, r: N, inv: B, s: N, e: N, cl: N, attr: N, wrap: B), u::reovim_ui_line(g.cast(), r, inv, s, e, cl, attr, wrap));
e!(raw reovim_upcall_l6u_c_chdir, (p: S), ur::ui_call_chdir(p));
e!(raw reovim_upcall_l6u_c_cmdline_block_append, (l: A), ur::ui_call_cmdline_block_append(l));
e!(raw reovim_upcall_l6u_c_cmdline_block_show, (l: A), ur::ui_call_cmdline_block_show(l));
e!(safe reovim_upcall_l6u_c_cmdline_pos, (pos: I, lv: I), ur::ui_call_cmdline_pos(pos, lv));
e!(raw reovim_upcall_l6u_c_cmdline_show, (c: A, pos: I, fc: S, pr: S, ind: I, lv: I, hl: I), ur::ui_call_cmdline_show(c, pos, fc, pr, ind, lv, hl));
e!(safe reovim_upcall_l6u_c_error_exit, (st: I), ur::ui_call_error_exit(st));
e!(safe reovim_upcall_l6u_c_grid_destroy, (g: I), ur::ui_call_grid_destroy(g));
e!(safe reovim_upcall_l6u_c_grid_resize, (g: I, w: I, h: I), ur::ui_call_grid_resize(g, w, h));
e!(safe reovim_upcall_l6u_c_grid_scroll, (g: I, t: I, b: I, l: I, r: I, rows: I, cols: I), ur::ui_call_grid_scroll(g, t, b, l, r, rows, cols));
e!(raw reovim_upcall_l6u_c_hl_attr_define, (id: I, rgb: HlAttrs, ct: HlAttrs, info: A), ur::ui_call_hl_attr_define(id, rgb, ct, info));
e!(raw reovim_upcall_l6u_c_msg_showcmd, (c: A), ur::ui_call_msg_showcmd(c));
e!(raw reovim_upcall_l6u_c_option_set, (n: S, v: O), ur::ui_call_option_set(n, v));
e!(raw reovim_upcall_l6u_c_restart, (addr: S), ur::ui_call_restart(addr));
e!(raw reovim_upcall_l6u_c_set_title, (t: S), ur::ui_call_set_title(t));
e!(safe reovim_upcall_l6u_c_stop, (), ur::ui_call_stop());
e!(safe reovim_upcall_l6u_c_suspend, (), ur::ui_call_suspend());
e!(safe reovim_upcall_l6u_c_win_close, (g: I), ur::ui_call_win_close(g));
e!(safe reovim_upcall_l6u_c_win_hide, (g: I), ur::ui_call_win_hide(g));
e!(
    safe reovim_upcall_l6u_c_cmdline_block_hide,
    (),
    ur::ui_call_cmdline_block_hide()
);
e!(safe reovim_upcall_l6u_c_cmdline_hide, (lv: I, ab: B), ur::ui_call_cmdline_hide(lv, ab));
e!(raw reovim_upcall_l6u_c_cmdline_special_char, (c: S, sh: B, lv: I), ur::ui_call_cmdline_special_char(c, sh, lv));
e!(raw reovim_upcall_l6u_c_set_icon, (ic: S), ur::ui_call_set_icon(ic));
e!(raw reovim_upcall_l6u_c_msg_history_show, (e: A, pc: B), ur::ui_call_msg_history_show(e, pc));
e!(raw reovim_upcall_l6u_c_msg_set_pos, (g: I, r: I, sc: B, sep: S, z: I, ci: I), ur::ui_call_msg_set_pos(g, r, sc, sep, z, ci));
e!(raw reovim_upcall_l6u_c_msg_show, (k: S, c: A, rl: B, h: B, ap: B, id: O, tr: S), ur::ui_call_msg_show(k, c, rl, h, ap, id, tr));
e!(raw reovim_upcall_l6u_c_msg_showmode, (c: A), ur::ui_call_msg_showmode(c));
e!(safe reovim_upcall_l6u_c_win_external_pos, (g: I, w: N), ur::ui_call_win_external_pos(g, w));
e!(raw reovim_upcall_l6u_c_win_float_pos, (g: I, w: N, a: S, ag: I, ar: f64, ac: f64, me: B, z: I, ci: I, sr: I, sc: I), ur::ui_call_win_float_pos(ur::WinFloatPosArgs { grid: g, win: w, anchor: a, anchor_grid: ag, anchor_row: ar, anchor_col: ac, mouse_enabled: me, zindex: z, compindex: ci, screen_row: sr, screen_col: sc }));
e!(safe reovim_upcall_l6u_c_win_pos, (g: I, w: N, sr: I, sc: I, wd: I, ht: I), ur::ui_call_win_pos(g, w, sr, sc, wd, ht));
e!(safe reovim_upcall_l6u_c_win_viewport, (g: I, w: N, tl: I, bl: I, cl: I, cc: I, lc: I, sd: I), ur::ui_call_win_viewport(ur::WinViewportArgs { grid: g, win: w, topline: tl, botline: bl, curline: cl, curcol: cc, line_count: lc, scroll_delta: sd }));
e!(safe reovim_upcall_l6u_c_win_viewport_margins, (g: I, w: N, t: I, b: I, l: I, r: I), ur::ui_call_win_viewport_margins(g, w, t, b, l, r));
e!(
    safe reovim_upcall_l6u_free_all_mem,
    (),
    u::reovim_ui_free_all_mem()
);

/// # Safety
/// Link-time L3->L6 downcall for `clear_matches`.
#[unsafe(export_name = "reovim_upcall_l3_match_clear_matches")]
pub unsafe extern "C-unwind" fn reovim_upcall_l3_match_clear_matches(wp: *mut c_void) {
    // SAFETY: caller upholds a valid, unaliased window pointer for `clear_matches`.
    if let Some(mut win) = unsafe { reovim_state::typed_refs::LiveWindowMut::from_raw(wp) } {
        crate::matches::abi::reovim_match_clear_matches(&mut win);
    }
}

macro_rules! syn_upcall {
    (safe $name:ident, ($($arg:ident : $ty:ty),* $(,)?) $(-> $ret:ty)?, $body:expr) => {
        /// # Safety
        /// Link-time downcall into L6 `reovim-ui::syntax`.
        #[unsafe(export_name = stringify!($name))]
        pub unsafe extern "C-unwind" fn $name($($arg: $ty),*) $(-> $ret)? {
            $body
        }
    };
    ($name:ident, ($($arg:ident : $ty:ty),* $(,)?) $(-> $ret:ty)?, $body:expr) => {
        /// # Safety
        /// Link-time downcall into L6 `reovim-ui::syntax`.
        #[unsafe(export_name = stringify!($name))]
        pub unsafe extern "C-unwind" fn $name($($arg: $ty),*) $(-> $ret)? {
            // SAFETY: caller upholds `syntax` FFI preconditions.
            unsafe { $body }
        }
    };
}
syn_upcall!(reovim_upcall_l3_syn_get_foldlevel, (window: *mut c_void, line: i32) -> i32, crate::syntax::entry_syn_get_foldlevel(window, line));
syn_upcall!(
    safe reovim_upcall_l3_reset_expand_highlight,
    (),
    crate::syntax::reovim_reset_expand_highlight()
);
syn_upcall!(reovim_upcall_l3_reset_synblock, (window: *mut c_void), crate::syntax::reovim_reset_synblock(window));
syn_upcall!(reovim_upcall_l3_syntax_clear, (block: *mut c_void), crate::syntax::reovim_syntax_clear(block.cast()));
syn_upcall!(reovim_upcall_l6u_syn_set_context_echohl, (xp: *mut c_void, arg: *const u8), crate::syntax::reovim_set_context_in_echohl_cmd(xp, arg));
syn_upcall!(reovim_upcall_l6u_syn_set_context_syntax, (xp: *mut c_void, arg: *const u8), crate::syntax::reovim_set_context_in_syntax_cmd(xp, arg));
syn_upcall!(reovim_upcall_l6u_syn_get_info, (a0: *mut i32) -> i32, crate::syntax::entry_get_syntax_info(a0));
syn_upcall!(reovim_upcall_l6u_syn_get_id, (w: *mut c_void, lnum: i32, col: i32, trans: i32, spellp: *mut bool, keep_state: i32) -> i32, crate::syntax::entry_syn_get_id(w, lnum, col, trans, spellp, keep_state));
syn_upcall!(safe reovim_upcall_l6u_syn_get_stack_item, (a0: i32) -> i32, crate::syntax::reovim_syn_get_stack_item(a0));
syn_upcall!(safe reovim_upcall_l6u_syn_get_sub_char, () -> i32, crate::syntax::reovim_syn_get_sub_char());
syn_upcall!(reovim_upcall_l6u_syn_present, (w: *mut c_void) -> bool, crate::syntax::entry_syntax_present(w));
syn_upcall!(reovim_upcall_l6u_syn_get_syntax_name, (xp: *mut c_void, idx: i32) -> *mut u8, crate::syntax::entry_get_syntax_name(xp, idx));
syn_upcall!(safe reovim_upcall_l6u_syn_get_syntime_arg, (xp: *mut c_void, idx: i32) -> *mut u8, crate::syntax::reovim_get_syntime_arg(xp, idx));
syn_upcall!(
    safe reovim_upcall_l6u_syn_maybe_enable,
    (),
    crate::syntax::reovim_syn_maybe_enable()
);
syn_upcall!(reovim_upcall_l6u_syn_stack_free_all, (block: *mut c_void), crate::syntax::entry_syn_stack_free_all(block.cast()));

/// # Safety
/// Queries syntax spell-check eligibility for `(w, lnum, col)`.
#[unsafe(export_name = "reovim_upcall_l3_syn_can_spell")]
pub unsafe extern "C-unwind" fn reovim_upcall_l3_syn_can_spell(
    w: *mut c_void,
    lnum: i32,
    col: i32,
) -> bool {
    // SAFETY: caller guarantees `w` is a live window pointer.
    unsafe {
        let mut can = false;
        crate::syntax::reovim_syn_get_id(w, lnum, col, 0, &mut can, 0);
        can
    }
}

/// # Safety
/// Sets completion context for `:sign` command arguments.
#[unsafe(export_name = "reovim_upcall_l2_sign_set_context_in_sign_cmd")]
pub unsafe extern "C-unwind" fn reovim_upcall_l2_sign_set_context_in_sign_cmd(
    xp: *mut c_void,
    arg: *mut u8,
) {
    // SAFETY: caller guarantees `xp` and `arg` are valid pointers.
    unsafe { crate::signs::abi::reovim_sign_set_context_in_sign_cmd(xp, arg) }
}

/// # Safety
/// Reports whether buffer `buf` currently has any signs placed.
#[unsafe(export_name = "reovim_upcall_l2_buf_has_signs")]
pub unsafe extern "C-unwind" fn reovim_upcall_l2_buf_has_signs(buf: *mut c_void) -> bool {
    // SAFETY: caller guarantees `buf` is a live buffer pointer.
    unsafe { crate::signs::retired::buf_has_signs(buf) }
}

/// # Safety
/// Returns the Vimscript list of signs placed in buffer `buf`.
#[unsafe(export_name = "reovim_upcall_l2_get_buffer_signs")]
pub unsafe extern "C-unwind" fn reovim_upcall_l2_get_buffer_signs(
    buf: *mut c_void,
) -> *mut crate::value::List {
    // SAFETY: caller guarantees `buf` is a live buffer pointer.
    unsafe { crate::signs::retired::get_buffer_signs(buf) }
}

/// # Safety
/// Describes sign text cells from `text` into `buf`.
#[unsafe(export_name = "reovim_upcall_l6u_sign_describe_text")]
pub unsafe extern "C-unwind" fn reovim_upcall_l6u_sign_describe_text(buf: *mut u8, text: *mut u32) {
    // SAFETY: caller guarantees `buf` and `text` are valid pointers.
    unsafe {
        let _ = crate::signs::abi::reovim_sign_describe_sign_text(buf, text);
    }
}

/// # Safety
/// Returns the `idx`-th defined sign name for command-line completion.
#[unsafe(export_name = "reovim_upcall_l6u_sign_get_name")]
pub unsafe extern "C-unwind" fn reovim_upcall_l6u_sign_get_name(
    xp: *mut c_void,
    idx: i32,
) -> *mut u8 {
    // SAFETY: caller guarantees `xp` is a valid expand context pointer.
    unsafe { crate::signs::retired::get_sign_name(xp, idx) }
}

/// # Safety
/// Frees all sign definitions during shutdown.
#[unsafe(export_name = "reovim_upcall_l6u_sign_free_all")]
pub unsafe extern "C-unwind" fn reovim_upcall_l6u_sign_free_all() {
    // SAFETY: invoked during shutdown on the main thread.
    unsafe { crate::signs::retired::free_signs() }
}

/// # Safety
/// Shows the popup menu for the current mouse/editor state.
#[unsafe(export_name = "reovim_upcall_l6u_menu_show_popupmenu")]
pub unsafe extern "C-unwind" fn reovim_upcall_l6u_menu_show_popupmenu(
    state: i32,
    visual_active: bool,
    visual_select: bool,
    finish_op: bool,
) {
    crate::menu::execution::reovim_show_popupmenu(state, visual_active, visual_select, finish_op);
}

/// # Safety
/// Returns the `idx`-th menu name for command-line completion.
#[unsafe(export_name = "reovim_upcall_l6u_menu_get_name")]
pub unsafe extern "C-unwind" fn reovim_upcall_l6u_menu_get_name(
    xp: *mut c_void,
    idx: i32,
) -> *mut u8 {
    crate::menu::retired::get_menu_name(xp, idx)
}

/// # Safety
/// Returns the `idx`-th menu entry name for command-line completion.
#[unsafe(export_name = "reovim_upcall_l6u_menu_get_names")]
pub unsafe extern "C-unwind" fn reovim_upcall_l6u_menu_get_names(
    xp: *mut c_void,
    idx: i32,
) -> *mut u8 {
    crate::menu::retired::get_menu_names(xp, idx)
}

/// # Safety
/// Sets completion context for `:menu` command arguments.
#[unsafe(export_name = "reovim_upcall_l6u_menu_set_context")]
pub unsafe extern "C-unwind" fn reovim_upcall_l6u_menu_set_context(
    xp: *mut c_void,
    cmd: *const u8,
    arg: *mut u8,
    forceit: bool,
) -> *mut u8 {
    // SAFETY: caller guarantees `xp`, `cmd`, and `arg` are valid pointers.
    unsafe { crate::menu::retired::set_context_in_menu_cmd(xp, cmd, arg, forceit) }
}

/// # Safety
/// Parses menu command mode prefix flags.
#[unsafe(export_name = "reovim_upcall_l6u_menu_get_cmd_modes")]
pub unsafe extern "C-unwind" fn reovim_upcall_l6u_menu_get_cmd_modes(
    cmd: *const u8,
    forceit: bool,
    noremap: *mut i32,
    unmenu: *mut bool,
) -> i32 {
    // SAFETY: caller guarantees `cmd`, `noremap`, and `unmenu` are valid pointers.
    unsafe { crate::menu::retired::get_menu_cmd_modes(cmd, forceit, noremap, unmenu) }
}

/// # Safety
/// Populates `list` with menu entries matching `path_name` and `modes`.
#[unsafe(export_name = "reovim_upcall_l6u_menu_get")]
pub unsafe extern "C-unwind" fn reovim_upcall_l6u_menu_get(
    path_name: *mut u8,
    modes: i32,
    list: *mut crate::value::List,
) -> bool {
    // SAFETY: caller guarantees `path_name` is a valid NUL-terminated string and `list` is a live mutable `List`.
    let (path, list_ref) = unsafe { (core::ffi::CStr::from_ptr(path_name.cast()), &mut *list) };
    crate::menu::retired::menu_get(path, modes, list_ref)
}

/// # Safety
/// Executes `:menu` command dispatch in `reovim-ui`.
#[unsafe(export_name = "reovim_upcall_l6u_menu_ex_menu")]
pub unsafe extern "C-unwind" fn reovim_upcall_l6u_menu_ex_menu(eap: *const c_void) {
    // SAFETY: `eap` is a live Ex command argument.
    unsafe { crate::menu::retired::ex_menu(eap) }
}

/// # Safety
/// Executes `:emenu` command dispatch in `reovim-ui`.
#[unsafe(export_name = "reovim_upcall_l6u_menu_ex_emenu")]
pub unsafe extern "C-unwind" fn reovim_upcall_l6u_menu_ex_emenu(eap: *const c_void) {
    // SAFETY: `eap` is a live Ex command argument.
    unsafe { crate::menu::retired::ex_emenu(eap) }
}

/// # Safety
/// Executes `menu_info()` builtin dispatch in `reovim-ui`.
#[unsafe(export_name = "reovim_upcall_l6u_menu_f_menu_info")]
pub unsafe extern "C-unwind" fn reovim_upcall_l6u_menu_f_menu_info(
    argvars: *mut crate::value::Value,
    rettv: *mut crate::value::Value,
) {
    // SAFETY: `argvars` and `rettv` follow the Vimscript builtin contract.
    unsafe {
        crate::menu::retired::f_menu_info(
            argvars,
            rettv,
            crate::value::expression::evaluator::funcs_retired::Data {
                null: core::ptr::null_mut(),
            },
        )
    }
}

/// `reovim-command` declares these services as safe. A definition that is an `unsafe fn`, or that
/// has another signature, is not one of these function pointers.
mod safe_service_checks {
    use super::*;
    use crate::screen::upcall_exports::*;

    macro_rules! check_definitions {
        ($($name:ident($($arg:ident: $ty:ty),*) $(-> $ret:ty)?, $declared:ident;)*) => {
            $(const _: extern "C-unwind" fn($($ty),*) $(-> $ret)? = $name;)*
        };
    }
    reovim_command::safe_ui_services!(check_definitions);
}
