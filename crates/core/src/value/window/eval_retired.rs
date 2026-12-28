//! Retired `eval/window.c` (REOVIM_RUST_CORE): the `reovim_window_host` table, the 74 static
//! C callbacks it named (ported below in source order), and the 42 window builtins and helpers
//! the file exported, which now call the Rust kernels directly with this host.
#![allow(non_upper_case_globals, non_snake_case, clippy::missing_safety_doc)]

use super::{List, Value};
pub use crate::ffi::libc_ext::time;
pub use crate::maps::Map;
pub use crate::upcalls_features::{
    reovim_upcall_feat_qf_copy_loclist_stack as copy_loclist_stack,
    reovim_upcall_feat_qf_free_window as qf_free_window,
};
pub use crate::upcalls_l6_ui::{
    WinFloatPos, reovim_upcall_l6u_c_win_external_pos as ui_call_win_external_pos,
    reovim_upcall_l6u_c_win_float_pos as ui_call_win_float_pos,
    reovim_upcall_l6u_c_win_hide as ui_call_win_hide,
    reovim_upcall_l6u_c_win_pos as ui_call_win_pos,
    reovim_upcall_l6u_c_win_viewport as ui_call_win_viewport,
    reovim_upcall_l6u_c_win_viewport_margins as ui_call_win_viewport_margins,
};
use core::ffi::c_void;
use reovim_base::typed_refs::{LiveBufferMut, LiveWindow, buf, win};

/// `kUIMessages`, `kUIMultigrid` (ui_defs.h).
const UI_MESSAGES: i32 = 4;
const UI_MULTIGRID: i32 = 6;
/// `EVENT_WINRESIZED`, `EVENT_WINSCROLLED` are the host's `event_winresized/_winscrolled`.
/// `kCdScopeWindow/Tabpage/Global`, `kCdCauseWindow`, `kCdCauseAuto` (vim_defs.h).
const CD_SCOPE_WINDOW: i32 = 0;
const CD_SCOPE_TABPAGE: i32 = 1;
const CD_SCOPE_GLOBAL: i32 = 2;
const CD_CAUSE_WINDOW: i32 = 1;
const CD_CAUSE_AUTO: i32 = 2;
/// `READ_BUFFER` (fileio.h).
const READ_BUFFER: i32 = 0x08;
/// `HAVE_XATTR` (config.h): only probed on Linux.
pub(crate) const HAS_FILE_XATTR: bool = cfg!(target_os = "linux");
/// `O_APPEND`, `O_CREAT`, `O_TRUNC`, `O_EXCL`, `O_NOFOLLOW` of the target C library and
/// `UV_ENOTSUP`.
#[cfg(any(target_os = "macos", target_os = "ios", target_os = "freebsd"))]
mod open_flags {
    pub const O_APPEND: i32 = 0x8;
    pub const O_CREAT: i32 = 0x200;
    pub const O_TRUNC: i32 = 0x400;
    pub const O_EXCL: i32 = 0x800;
    pub const O_NOFOLLOW: i32 = 0x100;
    pub const UV_ENOTSUP: i32 = -45;
}
#[cfg(any(target_os = "linux", target_os = "android"))]
mod open_flags {
    pub const O_APPEND: i32 = 0o2000;
    pub const O_CREAT: i32 = 0o100;
    pub const O_TRUNC: i32 = 0o1000;
    pub const O_EXCL: i32 = 0o200;
    #[cfg(any(target_arch = "aarch64", target_arch = "arm"))]
    pub const O_NOFOLLOW: i32 = 0o100000;
    #[cfg(not(any(target_arch = "aarch64", target_arch = "arm")))]
    pub const O_NOFOLLOW: i32 = 0o400000;
    pub const UV_ENOTSUP: i32 = -95;
}
pub(crate) use open_flags::{O_APPEND, O_CREAT, O_EXCL, O_NOFOLLOW, O_TRUNC, UV_ENOTSUP};
/// `O_WRONLY`.
const O_WRONLY: i32 = 1;
/// `O_CREAT|O_WRONLY|O_EXCL|O_NOFOLLOW` and `O_CREAT|O_EXCL|O_NOFOLLOW`.
pub(crate) const BACKUP_PROBE_OPEN_FLAGS: i32 = O_CREAT | O_WRONLY | O_EXCL | O_NOFOLLOW;
pub(crate) const PATCH_OPEN_FLAGS: i32 = O_CREAT | O_EXCL | O_NOFOLLOW;

/// `reovim_buffer_skip_help_commands`: `CMD_bnext, CMD_sbnext, CMD_bNext, CMD_bprevious,
/// CMD_sbNext, CMD_sbprevious`.
pub(crate) static SKIP_HELP_COMMANDS: [i32; 6] = [30, 394, 21, 32, 389, 395];

#[inline]
fn window_resize_event_id(resize: bool) -> i32 {
    if resize {
        super::EVENT_WINRESIZED
    } else {
        super::EVENT_WINSCROLLED
    }
}

#[inline]
fn dirchanged_scope(scope: i32) -> i32 {
    match scope {
        0 => CD_SCOPE_WINDOW,
        1 => CD_SCOPE_TABPAGE,
        _ => CD_SCOPE_GLOBAL,
    }
}

#[inline]
fn langmap_key_in_ascii_table(key: i32) -> Option<usize> {
    (0..256).contains(&key).then_some(key as usize)
}

// The 72 static callbacks of eval/window.c, in source order.

pub use crate::autocmd::retired::is_aucmd_win as reovim_window_aucmd;
pub extern "C" fn reovim_window_block(block: bool) {
    if block {
        block_autocmds();
    } else {
        unblock_autocmds();
    }
}
pub fn reovim_window_redraw_level(window: Option<LiveWindow<'_>>, level: i32) {
    match window {
        None => redraw_all_later(level),
        Some(win) => redraw_later(win, level),
    }
}
pub(crate) fn reovim_window_event_ignored(live_win: LiveWindow<'_>, resize: bool) -> bool {
    live_win
        .read_cstr(win::P_EIW)
        .is_some_and(|ignored| event_ignored(window_resize_event_id(resize), &ignored))
}
pub use crate::upcalls_l6_grid::reovim_upcall_l6g_terminal_check_size as reovim_window_terminal_size;
pub(crate) fn reovim_window_viewport_margins(live_win: LiveWindow<'_>) {
    if ui_has(UI_MULTIGRID) {
        let adj = live_win.read(win::BORDER_ADJ);
        ui_call_win_viewport_margins(
            i64::from(live_win.grid().handle.get()),
            live_win.read(win::HANDLE),
            i64::from(live_win.read(win::ROW_OFFSET)),
            i64::from(adj[2]),
            i64::from(live_win.read(win::COL_OFFSET)),
            i64::from(adj[1]),
        );
    }
}
pub(crate) use redrawWinline as reovim_window_redraw_line;
pub(crate) extern "C" fn reovim_window_hide_grid(grid: i32) {
    ui_call_win_hide(i64::from(grid))
}
pub use crate::autocmd::retired::has_event as reovim_window_has_event;
pub use crate::upcalls_l2_storage::reovim_upcall_l2s_buf_is_changed as reovim_window_buffer_changed;
pub(crate) use copy_loclist_stack as reovim_window_copy_loclist;
pub(crate) fn reovim_window_dirchanged(dir: &core::ffi::CStr, scope: i32, pre: bool) {
    let scope = dirchanged_scope(scope);
    do_autocmd_dirchanged(dir, scope, CD_CAUSE_WINDOW, pre);
}
pub extern "C" fn reovim_window_shorten_names() {
    shorten_fnames(1)
}
pub(crate) use crate::upcalls_l5_input::reovim_upcall_l5i_st_virtual_active as reovim_window_virtual_active;
pub(crate) use qf_free_window as reovim_window_free_quickfix;
pub(crate) extern "C" fn reovim_window_clear_command_area() {
    let cmd_row = reovim_base::editor_globals::cmdline_row();
    let rows = super::host::rows_val();
    let columns = super::host::columns_val();
    let view = if ui_has(UI_MESSAGES) {
        reovim_base::screen_grid::default_view()
    } else {
        msg_grid_validate();
        reovim_base::screen_grid::message_view()
    };
    grid_clear(view, cmd_row, rows, 0, columns, 0);
}
#[allow(clippy::too_many_arguments)]
pub(crate) extern "C" fn reovim_window_send_viewport(
    grid: i32,
    win: i32,
    top: i32,
    bottom: i32,
    line: i32,
    col: i32,
    count: i32,
    delta: i64,
) {
    ui_call_win_viewport(
        i64::from(grid),
        win,
        i64::from(top),
        i64::from(bottom),
        i64::from(line),
        i64::from(col),
        i64::from(count),
        delta,
    )
}
pub(crate) fn reovim_window_send_position(live_win: LiveWindow<'_>) {
    ui_call_win_pos(
        i64::from(live_win.grid().handle.get()),
        live_win.read(win::HANDLE),
        i64::from(live_win.read(win::ROW)),
        i64::from(live_win.read(win::COL)),
        i64::from(live_win.read(win::WIDTH)),
        i64::from(live_win.read(win::HEIGHT)),
    );
}
pub(crate) fn reovim_window_send_float_position(
    live_win: LiveWindow<'_>,
    config: &reovim_base::float_config::FloatConfig,
    grid_ref: &reovim_base::screen_grid::ScreenGrid,
    row: f64,
    col: f64,
) {
    ui_call_win_float_pos(&WinFloatPos {
        grid: i64::from(live_win.grid().handle.get()),
        win: live_win.read(win::HANDLE),
        anchor: config.anchor.as_cstr(),
        anchor_grid: i64::from(grid_ref.handle.get()),
        anchor_row: row,
        anchor_col: col,
        mouse_enabled: config.mouse,
        zindex: i64::from(live_win.grid().zindex.get()),
        compindex: i64::from(live_win.grid().comp_index.get() as i32),
        screen_row: i64::from(live_win.read(win::ROW)),
        screen_col: i64::from(live_win.read(win::COL)),
    });
}
pub(crate) extern "C" fn reovim_window_send_external_position(grid: i32, win: i32) {
    ui_call_win_external_pos(i64::from(grid), win)
}
pub(crate) extern "C" fn reovim_window_langmap_key(mut key: i32) -> i32 {
    // LANGMAP_ADJUST(key, true)
    if reovim_base::option_values::LANGMAP.first_byte() != 0
        && (reovim_base::option_values::LANGREMAP.get()
            || if reovim_base::editor_globals::vgetc_busy() != 0 {
                typebuf_maplen() == 0
            } else {
                reovim_base::editor_globals::key_typed()
            })
        && !reovim_base::editor_globals::key_stuffed()
        && key >= 0
    {
        key = if let Some(idx) = langmap_key_in_ascii_table(key) {
            i32::from(reovim_base::editor_globals::langmap_mapchar(idx as u8))
        } else {
            langmap_adjust_mb(key)
        };
    }
    key
}
pub(crate) extern "C" fn reovim_window_view_quickfix() {
    qf_view_result(true)
}
pub(crate) fn reovim_buffer_terminal_close(live_buf: &mut LiveBufferMut<'_>) {
    if let Some(terminal) = live_buf.read(buf::TERMINAL) {
        terminal_close(terminal, -1);
    }
}
pub(crate) fn reovim_buffer_chdir_file(name: &core::ffi::CStr) -> i32 {
    crate::paths::file_search::vim_chdirfile(name, CD_CAUSE_AUTO)
}
pub use crate::upcalls_l2_storage::reovim_upcall_l2s_ml_get_buf as reovim_buffer_get_line;
pub use crate::upcalls_l2_storage::reovim_upcall_l2s_ml_get_buf_len as reovim_buffer_get_line_len;
pub(crate) use check_arg_idx as reovim_buffer_check_arg_index;
pub(crate) fn reovim_buffer_read_file(
    full: Option<&core::ffi::CStr>,
    name: Option<&core::ffi::CStr>,
    lines: i32,
    args: Option<&crate::value::abi_types::Exarg>,
    flags: i32,
    silent: bool,
) -> i32 {
    crate::upcalls_l2::reovim_upcall_l2_readfile(
        full,
        name,
        crate::value::abi_types::LinesToRead::all(lines),
        args,
        flags | READ_BUFFER,
        silent,
    )
}
pub(crate) use aubuflocal_remove as reovim_buffer_remove_local_autocommands;
/// nvim's `path_fix_case()` where names are found whatever their case is: `name` as the directory has it.
pub(crate) fn reovim_buffer_fix_filename_case(name: std::ffi::CString) -> std::ffi::CString {
    #[cfg(any(target_os = "macos", windows))]
    if let Some(fixed) = crate::paths::identity::fix_case(&name) {
        return fixed;
    }
    name
}
pub(crate) use buf_check_timestamp as reovim_buffer_check_timestamp;
pub(crate) use keymap_init as reovim_buffer_keymap_init;
pub(crate) use parse_spelllang as reovim_buffer_parse_spell_language;
pub extern "C" fn reovim_buffer_current_time() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| d.as_secs() as i64)
}
pub(crate) extern "C" fn reovim_buffer_recover() {
    ml_recover(false)
}
pub use crate::upcalls_l2_storage::reovim_upcall_l2s_ml_open as reovim_buffer_open_memline;
pub(crate) use prep_exarg as reovim_buffer_prepare_read_arguments;
pub(crate) extern "C" fn reovim_buffer_allocation_error(fatal: bool) {
    if fatal {
        crate::message::emsg_cstr(c"E82: Cannot allocate any buffer, exiting...");
        reovim_base::editor_globals::set_v_dying(2);
        getout(2)
    } else {
        crate::message::emsg_cstr(c"E83: Cannot allocate buffer, using other one...");
    }
}
pub fn reovim_buffer_autowrite(buffer: reovim_base::typed_refs::LiveBuffer<'_>) -> i32 {
    autowrite(buffer, false)
}
pub use crate::upcalls_l6_grid::reovim_upcall_l6g_terminal_running as reovim_buffer_terminal_running;
pub use crate::upcalls_l6_ui::ui_has_messages as reovim_buffer_messages_ui;
pub(crate) fn reovim_buffer_list_format_time(text: &mut [u8], used: i64) {
    reovim_storage::undo::report::format_time_slice(text, used)
}
pub(crate) fn reovim_write_busy_message(
    live_buf: reovim_base::typed_refs::LiveBuffer<'_>,
    name: &core::ffi::CStr,
) {
    crate::upcalls_l2::reovim_upcall_l2_filemess(Some(live_buf), Some(name), c"");
}

// The functions eval/window.c exported, bound to this host.

pub fn win_id2wp(id: i32) -> *mut c_void {
    super::reovim_win_id2wp(id)
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn win_findbuf(args: Option<&Value>, list: *mut List) {
    // SAFETY: C caller passes null or a valid live `List` on the editor main thread.
    if let Some(list) = unsafe { list.as_mut() } {
        super::win_findbuf_live(
            args.map(super::ValueRef::from_value),
            &mut super::ListMut::from_mut(list),
        );
    }
}

#[unsafe(no_mangle)]
pub extern "C" fn find_win_by_nr_or_id(arg: Option<&Value>) -> *mut c_void {
    super::find_win_by_nr_or_id_live(arg.map(super::ValueRef::from_value))
        .map_or(core::ptr::null_mut(), |w| w.as_ptr())
}

#[unsafe(no_mangle)]
pub extern "C" fn find_tabwin(w: Option<&Value>, t: Option<&Value>) -> *mut c_void {
    super::find_tabwin_live(
        w.map(super::ValueRef::from_value),
        t.map(super::ValueRef::from_value),
    )
    .map_or(core::ptr::null_mut(), |win| win.as_ptr())
}

pub use crate::allocation::{xfree, xrealloc};
pub use crate::autocmd::retired::{
    aubuflocal_remove, block_autocmds, event_ignored, unblock_autocmds,
};
use crate::message::reovim_msg_grid_validate as msg_grid_validate;
pub use crate::message::reovim_msg_start as msg_start;
pub(crate) use crate::paths::file_search::grab_file_name;
use crate::paths::file_search::reovim_file_search_cd_event as do_autocmd_dirchanged;
use crate::startup::globals_retired::empty_string_option;
use crate::startup::main_retired::getout;
pub use crate::upcalls_features::reovim_upcall_feat_cmp_text_locked_msg as text_locked_msg;
pub use crate::upcalls_features::reovim_upcall_feat_fold_has_folding as has_folding;
pub use crate::upcalls_features::reovim_upcall_feat_qf_view_result as qf_view_result;
pub use crate::upcalls_l2::{
    reovim_upcall_l2_buf_check_timestamp as buf_check_timestamp,
    reovim_upcall_l2_shorten_fnames as shorten_fnames,
};
pub(crate) use crate::upcalls_l2::{
    reovim_upcall_l2_diffopt_closeoff as diffopt_closeoff,
    reovim_upcall_l2_diffopt_hiddenoff as diffopt_hiddenoff,
};
pub use crate::upcalls_l2_storage::reovim_upcall_l2s_ml_recover as ml_recover;
pub use crate::upcalls_l3::reovim_upcall_l3_parse_spelllang as parse_spelllang;
pub use crate::upcalls_l4_eval::{
    reovim_upcall_l4e_autowrite as autowrite, reovim_upcall_l4e_check_arg_idx as check_arg_idx,
};
pub(crate) use crate::upcalls_l4_eval::{
    reovim_upcall_l4e_e_execute as execute,
    reovim_upcall_l4e_get_local_additions as get_local_additions,
};
pub use crate::upcalls_l5_input::{
    reovim_upcall_l5i_buf_typebuf_maplen as typebuf_maplen,
    reovim_upcall_l5i_dig_keymap_init as keymap_init,
    reovim_upcall_l5i_map_langmap_adjust_mb as langmap_adjust_mb,
};
pub use crate::upcalls_l5_input::{
    reovim_upcall_l5i_nm_end_visual_mode as end_visual_mode,
    reovim_upcall_l5i_nm_reset_visual_and_resel as reset_VIsual_and_resel,
};
pub(crate) use crate::upcalls_l6_api::reovim_upcall_l6a_reovim_api_indirect_reovim_window_find_api_window as reovim_api_indirect_reovim_window_find_api_window;
pub use crate::upcalls_l6_screen::{
    reovim_upcall_l6s_redraw_all_later as redraw_all_later,
    reovim_upcall_l6s_redraw_later as redraw_later,
    reovim_upcall_l6s_redraw_winline as redrawWinline,
};
use crate::upcalls_l6_ui::reovim_upcall_l6u_has as ui_has;

pub use crate::upcalls_l2::reovim_upcall_l2_prep_exarg as prep_exarg;
pub(crate) use crate::upcalls_l6_api::{
    reovim_upcall_l6a_reovim_api_indirect_reovim_window_create_preview_buffer as reovim_api_indirect_reovim_window_create_preview_buffer,
    reovim_upcall_l6a_reovim_api_indirect_reovim_window_find_for_float as reovim_api_indirect_reovim_window_find_for_float,
    reovim_upcall_l6a_reovim_api_indirect_reovim_window_find_preview_buffer as reovim_api_indirect_reovim_window_find_preview_buffer,
    reovim_upcall_l6a_reovim_api_indirect_reovim_window_float_error as reovim_api_indirect_reovim_window_float_error,
};
use crate::upcalls_l6_grid::reovim_upcall_l6g_grid_clear as grid_clear;
use crate::upcalls_l6_grid::reovim_upcall_l6g_terminal_close as terminal_close;

pub mod host_fns {
    #[inline(always)]
    pub const fn win_cursor() -> usize {
        crate::value::window::WIN_CURSOR
    }
    #[inline(always)]
    pub fn split_modifiers() -> *const i32 {
        reovim_base::globals_retired::cmdmod
            .get()
            .cast_const()
            .wrapping_byte_add(reovim_base::globals_retired::CMDMOD_SPLIT)
            .cast()
    }
    #[inline(always)]
    pub fn tab_modifier() -> *mut i32 {
        reovim_base::globals_retired::cmdmod
            .get()
            .wrapping_byte_add(reovim_base::globals_retired::CMDMOD_TAB)
            .cast()
    }
    #[inline(always)]
    pub fn empty_option() -> *mut u8 {
        super::empty_string_option.get().cast()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn window_event_and_dirchanged_scope_helpers() {
        assert_eq!(window_resize_event_id(true), super::super::EVENT_WINRESIZED);
        assert_eq!(
            window_resize_event_id(false),
            super::super::EVENT_WINSCROLLED
        );
        assert_eq!(dirchanged_scope(0), CD_SCOPE_WINDOW);
        assert_eq!(dirchanged_scope(1), CD_SCOPE_TABPAGE);
        assert_eq!(dirchanged_scope(2), CD_SCOPE_GLOBAL);
        assert_eq!(dirchanged_scope(-1), CD_SCOPE_GLOBAL);
    }

    #[test]
    fn langmap_helpers() {
        assert_eq!(langmap_key_in_ascii_table(-1), None);
        assert_eq!(langmap_key_in_ascii_table(0), Some(0));
        assert_eq!(langmap_key_in_ascii_table(255), Some(255));
        assert_eq!(langmap_key_in_ascii_table(256), None);
    }
}
