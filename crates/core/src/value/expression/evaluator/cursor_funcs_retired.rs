//! Retired `eval/funcs.c` (REOVIM_RUST_CORE): `reovim_cursor_builtin_host`, its static
//! callback, `get_optional_window()` and the cursor/position builtin table wrappers.
#![allow(non_upper_case_globals)]
use super::*;

use crate::value::expression::evaluator::funcs_retired::native::*;

/// `setmark_pos(name, position, number, NULL)`.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_cursor_set_mark(
    name: i32,
    position: *mut Position,
    number: i32,
) -> i32 {
    unsafe { setmark_pos(name, position, number, ptr::null_mut()) }
}

// SAFETY: the host only names immutable tables, C globals and C services.
unsafe impl Sync for CursorHost {}

#[unsafe(no_mangle)]
pub static reovim_cursor_builtin_host: CursorHost = CursorHost {
    viewport: &raw const reovim_viewport_host,
    evaluator: &raw const reovim_evaluator_host,
    position: &raw const reovim_position_host,
    current: (&raw const curwin).cast(),
    // offsetof(win_T, w_cursor / w_curswant / w_set_curswant / w_virtcol / w_valid)
    offsets: [136, 148, 152, 596, 540],
    // VALID_VIRTCOL
    virtual_valid: 4,
    find_window: find_win_by_nr_or_id,
    set_mark: reovim_cursor_set_mark,
    current_buffer: &raw const curbuf,
    adjust_cursor: mb_adjust_cursor,
    id_window: win_id2wp_tp,
    // SAFETY: only the window pointer's pointee type differs.
    virtual_active: unsafe {
        core::mem::transmute::<
            unsafe extern "C" fn(*mut c_void) -> bool,
            unsafe extern "C" fn(*mut u8) -> bool,
        >(virtual_active)
    },
    character_len: utfc_ptr2len,
    // offsetof(buf_T, b_fnum), offsetof(win_T, w_p_diff)
    buffer_number: 0,
    window_diff: 824,
    split_keep: &raw const p_spk,
    skip_top: &raw mut skip_update_topline,
    line_or_offset: ml_find_line_or_offset,
    tag_get: get_tagstack,
    tag_set: set_tagstack,
    current_tab: &raw const curtab,
    first_window: &raw const firstwin,
    // offsetof(tabpage_T, tp_firstwin), offsetof(win_T, w_next)
    list_offsets: [40, 112],
    // offsetof(buf_T, b_visual_mode_eval)
    visual_mode: 1456,
    shiftwidth: get_sw_value,
    shiftwidth_col: get_sw_value_col,
};

/// # Safety
/// As the C function.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn get_optional_window(argvars: *mut Value, idx: i32) -> *mut u8 {
    unsafe { super::reovim_get_optional_window(&reovim_cursor_builtin_host, argvars, idx) }
}

funcs_retired::builtin_wrappers!(&raw const reovim_cursor_builtin_host;
    f_byte2line => super::reovim_f_byte2line,
    f_charcol => super::reovim_f_charcol,
    f_col => super::reovim_f_col,
    f_cursor => super::reovim_f_cursor,
    f_getcharpos => super::reovim_f_getcharpos,
    f_getcurpos => super::reovim_f_getcurpos,
    f_getcursorcharpos => super::reovim_f_getcursorcharpos,
    f_getpos => super::reovim_f_getpos,
    f_gettagstack => super::reovim_f_gettagstack,
    f_line => super::reovim_f_line,
    f_line2byte => super::reovim_f_line2byte,
    f_nextnonblank => super::reovim_f_nextnonblank,
    f_prevnonblank => super::reovim_f_prevnonblank,
    f_setcharpos => super::reovim_f_setcharpos,
    f_setcursorcharpos => super::reovim_f_setcursorcharpos,
    f_setpos => super::reovim_f_setpos,
    f_settagstack => super::reovim_f_settagstack,
    f_shiftwidth => super::reovim_f_shiftwidth,
    f_tabpagebuflist => super::reovim_f_tabpagebuflist,
    f_visualmode => super::reovim_f_visualmode,
);
