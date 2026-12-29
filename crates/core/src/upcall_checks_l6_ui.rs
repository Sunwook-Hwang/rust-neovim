//! Compile-time signature verification for all L6 `ui`/`ui_client` downcalls (`R1b`).
use crate::message::{ExtChunk, HistoryEntry, ShownMessage};
use crate::script::api_object::HlAttrs;
use crate::ui::upcall_exports as defs;
use crate::upcalls_l6_ui as decls;
use crate::value::abi_types::ScreenGrid;
use reovim_base::screen_grid::LineSpan;
type B = bool;
type I = i64;
type N = i32;
macro_rules! c {
    ($name:ident, ($($arg:ty),* $(,)?) -> $ret:ty) => {
        c!("C-unwind" $name, ($($arg),*) -> $ret);
    };
    ($abi:tt $name:ident, ($($arg:ty),* $(,)?) -> $ret:ty) => {
        const _: () = {
            let _: unsafe extern $abi fn($($arg),*) -> $ret = decls::$name;
            let _: unsafe extern $abi fn($($arg),*) -> $ret = defs::$name;
        };
    };
    ($name:ident, ($($arg:ty),* $(,)?)) => {
        const _: () = {
            let _: unsafe extern "C-unwind" fn($($arg),*) = decls::$name;
            let _: unsafe extern "C-unwind" fn($($arg),*) = defs::$name;
        };
    };
}
/// A downcall both sides declare as a safe Rust function.
macro_rules! r {
    ($name:ident, ($($arg:ty),* $(,)?) $(-> $ret:ty)?) => {
        const _: () = {
            let _: fn($($arg),*) $(-> $ret)? = decls::$name;
            let _: fn($($arg),*) $(-> $ret)? = defs::$name;
        };
    };
}
c!(reovim_upcall_l6u_init, ());
c!(reovim_upcall_l6u_do_autocmd_uienter_all, ());
c!(reovim_upcall_l6u_flush, ());
c!(reovim_upcall_l6u_has, (N) -> B);
c!(reovim_upcall_l6u_count, () -> usize);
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
r!(reovim_upcall_l6u_line, (&ScreenGrid, N, B, LineSpan, N, B));
r!(reovim_upcall_l6u_c_chdir, (&core::ffi::CStr));
r!(reovim_upcall_l6u_c_cmdline_block_append, (&[u8]));
r!(reovim_upcall_l6u_c_cmdline_block_show, (&[Vec<u8>]));
c!(reovim_upcall_l6u_c_cmdline_pos, (I, I));
r!(
    reovim_upcall_l6u_c_cmdline_show,
    (
        &[reovim_state::upcalls_l6_ui::CmdlineChunk<'_>],
        I,
        &[u8],
        &[u8],
        I,
        I,
        I
    )
);
c!(reovim_upcall_l6u_c_error_exit, (I));
c!(reovim_upcall_l6u_c_grid_destroy, (I));
c!(reovim_upcall_l6u_c_grid_resize, (I, I, I));
c!(reovim_upcall_l6u_c_grid_scroll, (I, I, I, I, I, I, I));
r!(reovim_upcall_l6u_c_hl_attr_define, (N, HlAttrs));
r!(reovim_upcall_l6u_c_msg_showcmd, (&core::ffi::CStr));
r!(
    reovim_upcall_l6u_c_option_set,
    (&core::ffi::CStr, reovim_base::options_consts::HeldValue)
);
r!(reovim_upcall_l6u_c_restart, (&core::ffi::CStr));
r!(reovim_upcall_l6u_c_set_title, (Option<&core::ffi::CStr>));
c!(reovim_upcall_l6u_c_stop, ());
c!(reovim_upcall_l6u_c_suspend, ());
c!(reovim_upcall_l6u_c_win_close, (I));
c!(reovim_upcall_l6u_c_win_hide, (I));
c!(reovim_upcall_l6u_c_cmdline_block_hide, ());
c!(reovim_upcall_l6u_c_cmdline_hide, (I, B));
r!(reovim_upcall_l6u_c_cmdline_special_char, (&[u8], B, I));
r!(reovim_upcall_l6u_c_set_icon, (Option<&core::ffi::CStr>));
r!(reovim_upcall_l6u_msg_history_show, (&[HistoryEntry], B));
c!(reovim_upcall_l6u_c_msg_set_pos, (I, I, B, u32, I, I));
r!(reovim_upcall_l6u_msg_show, (&ShownMessage<'_>));
r!(reovim_upcall_l6u_msg_showmode, (&[ExtChunk]));
c!(reovim_upcall_l6u_c_win_external_pos, (I, N));
r!(
    reovim_upcall_l6u_c_win_float_pos,
    (&reovim_state::upcalls_l6_ui::WinFloatPos<'_>)
);
c!(reovim_upcall_l6u_c_win_pos, (I, N, I, I, I, I));
c!(reovim_upcall_l6u_c_win_viewport, (I, N, I, I, I, I, I, I));
c!(reovim_upcall_l6u_c_win_viewport_margins, (I, N, I, I, I, I));
c!(reovim_upcall_l6u_free_all_mem, ());

const _: extern "C-unwind" fn(&mut reovim_base::typed_refs::LiveWindowMut<'_>) =
    reovim_state::upcalls_l3::reovim_upcall_l3_match_clear_matches;
const _: extern "C-unwind" fn(&mut reovim_base::typed_refs::LiveWindowMut<'_>) =
    reovim_ui::ui::upcall_exports::reovim_upcall_l3_match_clear_matches;

const _: unsafe extern "C-unwind" fn() =
    reovim_state::upcalls_l3::reovim_upcall_l3_reset_expand_highlight;
const _: unsafe extern "C-unwind" fn() =
    reovim_ui::ui::upcall_exports::reovim_upcall_l3_reset_expand_highlight;
const _: extern "C-unwind" fn(&mut reovim_base::typed_refs::LiveWindowMut<'_>) =
    reovim_state::upcalls_l3::reovim_upcall_l3_reset_synblock;
const _: extern "C-unwind" fn(&mut reovim_base::typed_refs::LiveWindowMut<'_>) =
    reovim_ui::ui::upcall_exports::reovim_upcall_l3_reset_synblock;
r!(
    reovim_upcall_l6u_syn_set_context_echohl,
    (&reovim_base::expand::Expand, &core::ffi::CStr)
);
r!(
    reovim_upcall_l6u_syn_set_context_syntax,
    (&reovim_base::expand::Expand, &core::ffi::CStr)
);
r!(reovim_upcall_l6u_syn_get_info, () -> (i32, i32));
r!(
    reovim_upcall_l6u_syn_get_id,
    (reovim_base::typed_refs::LiveWindow<'_>, i32, i32, bool, bool) -> i32
);
r!(reovim_upcall_l6u_syn_fold_level, (reovim_base::typed_refs::LiveWindow<'_>, i32) -> i32);
r!(reovim_upcall_l6u_syn_match_again, ());
r!(
    reovim_upcall_l6u_syn_forget,
    (reovim_base::typed_refs::LiveBuffer<'_>)
);
c!(reovim_upcall_l6u_syn_get_stack_item, (i32) -> i32);
c!(reovim_upcall_l6u_syn_get_sub_char, () -> i32);
r!(reovim_upcall_l6u_syn_present, (reovim_base::typed_refs::LiveWindow<'_>) -> bool);
r!(reovim_upcall_l6u_syn_get_syntax_name, (&reovim_base::expand::Expand, i32, &mut reovim_base::expand::TakeName<'_>) -> bool);
r!(reovim_upcall_l6u_syn_get_syntime_arg, (&reovim_base::expand::Expand, i32, &mut reovim_base::expand::TakeName<'_>) -> bool);
c!(reovim_upcall_l6u_syn_maybe_enable, ());
const _: extern "C-unwind" fn(reovim_base::typed_refs::LiveWindow<'_>, i32, i32) -> bool =
    reovim_text::upcalls::reovim_upcall_l3_syn_can_spell;
const _: extern "C-unwind" fn(reovim_base::typed_refs::LiveWindow<'_>, i32, i32) -> bool =
    reovim_ui::ui::upcall_exports::reovim_upcall_l3_syn_can_spell;

const _: fn(&reovim_base::expand::Expand, &core::ffi::CStr) =
    reovim_state::upcalls_l2::reovim_upcall_l2_sign_set_context_in_sign_cmd;
const _: fn(&reovim_base::expand::Expand, &core::ffi::CStr) =
    reovim_ui::ui::upcall_exports::reovim_upcall_l2_sign_set_context_in_sign_cmd;
const _: fn(reovim_base::typed_refs::LiveBuffer<'_>) -> bool =
    reovim_state::upcalls_l2::reovim_upcall_l2_buf_has_signs;
const _: fn(reovim_base::typed_refs::LiveBuffer<'_>) -> bool =
    reovim_ui::ui::upcall_exports::reovim_upcall_l2_buf_has_signs;
const _: fn(reovim_base::typed_refs::LiveBuffer<'_>) -> Option<crate::value::ListMut<'static>> =
    reovim_state::upcalls_l2::reovim_upcall_l2_get_buffer_signs;
const _: fn(reovim_base::typed_refs::LiveBuffer<'_>) -> Option<crate::value::ListMut<'static>> =
    reovim_ui::ui::upcall_exports::reovim_upcall_l2_get_buffer_signs;
r!(reovim_upcall_l6u_sign_describe_text, (&mut [u8], &[u32; 2]) -> usize);
r!(reovim_upcall_l6u_sign_get_name, (&reovim_base::expand::Expand, i32, &mut reovim_base::expand::TakeName<'_>) -> bool);
c!(reovim_upcall_l6u_sign_free_all, ());

c!(reovim_upcall_l6u_menu_show_popupmenu, (N, B, B, B));
r!(reovim_upcall_l6u_menu_get_name, (&reovim_base::expand::Expand, i32, &mut reovim_base::expand::TakeName<'_>) -> bool);
r!(reovim_upcall_l6u_menu_get_names, (&reovim_base::expand::Expand, i32, &mut reovim_base::expand::TakeName<'_>) -> bool);
r!(
    reovim_upcall_l6u_menu_set_context,
    (
        &reovim_base::expand::Expand,
        &core::ffi::CStr,
        &core::ffi::CStr,
        B
    )
);
r!(reovim_upcall_l6u_menu_get_cmd_modes, (&core::ffi::CStr, B) -> N);
r!(reovim_upcall_l6u_menu_get, (&core::ffi::CStr, N, &mut crate::value::List) -> B);
