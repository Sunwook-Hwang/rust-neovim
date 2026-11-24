//! Retired `eval/funcs.c` (REOVIM_RUST_CORE): `reovim_region_builtin_host`, its static
//! callbacks, and the `getregion()`/`getregionpos()` table wrappers.
#![allow(non_upper_case_globals)]
use super::*;
use crate::message::FormatArg;

use crate::value::expression::evaluator::funcs_retired::native::*;

/// Reports an invalid `getregion()` argument.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_region_diagnostic(kind: i32, number: i32, text: *const u8) {
    unsafe {
        match kind {
            0 => {
                crate::message::emsg(&raw const e_buffer_is_not_loaded);
            }
            1 => {
                let n = FormatArg::Signed(i64::from(number));
                crate::message::semsg_fmt(&raw const e_invalid_line_number_nr, &[n]);
            }
            2 => {
                let n = FormatArg::Signed(i64::from(number));
                crate::message::semsg_fmt(&raw const e_invalid_column_number_nr, &[n]);
            }
            _ => {
                let args = [
                    FormatArg::Str(c"type".as_ptr().cast()),
                    FormatArg::Str(text),
                ];
                crate::message::semsg_fmt(&raw const e_invargNval, &args);
            }
        }
    }
}
/// `assert(condition)`.
#[unsafe(no_mangle)]
pub extern "C" fn reovim_region_assert(condition: bool) {
    debug_assert!(condition);
}

// SAFETY: the host only names immutable tables, C globals and C services.
unsafe impl Sync for Host {}

#[unsafe(no_mangle)]
pub static reovim_region_builtin_host: Host = Host {
    evaluator: &raw const reovim_evaluator_host,
    builtins: &raw const reovim_builtin_host,
    text: &raw const reovim_text_host,
    mbyte: &raw const reovim_mbyte_host,
    buffer: (&raw mut curbuf).cast(),
    window: (&raw const curwin).cast(),
    virtual_mode: &raw mut virtual_op,
    selection: &raw const p_sel,
    // offsetof(buf_T, b_ml.ml_mfp / b_ml.ml_line_count), offsetof(win_T, w_buffer)
    offsets: [16, 8, 8],
    dict_string: tv_dict_get_string,
    // SAFETY: only pointee types of the pointer arguments differ.
    find_buffer: unsafe {
        core::mem::transmute::<
            unsafe extern "C" fn(i32) -> *mut c_void,
            unsafe extern "C" fn(i32) -> *mut u8,
        >(buflist_findnr)
    },
    line_length: ml_get_buf_len,
    // SAFETY: only the window pointer's pointee type differs.
    virtual_active: unsafe {
        core::mem::transmute::<
            unsafe extern "C" fn(*mut c_void) -> bool,
            unsafe extern "C" fn(*mut u8) -> bool,
        >(virtual_active)
    },
    unadjust: unadjust_for_sel_inner,
    position_text: ml_get_pos,
    reset_break: reset_lbr,
    restore_break: restore_lbr,
    columns: getvvcol,
    block: block_prep,
    character_block: charwise_block_prep,
    line: ml_get,
    current_line_length: ml_get_len,
    diagnostic: reovim_region_diagnostic,
    assertion: reovim_region_assert,
};

funcs_retired::builtin_wrappers!(@last &raw const reovim_region_builtin_host;
    f_getregion => super::reovim_region_strings,
    f_getregionpos => super::reovim_region_ranges,
);
