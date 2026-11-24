//! Retired `eval/funcs.c` (REOVIM_RUST_CORE): `reovim_syntax_builtin_host`, its static
//! callback, and the syntax builtin table wrappers.
#![allow(non_upper_case_globals)]
use super::*;

use crate::value::expression::evaluator::funcs_retired::native::*;

/// `get_highlight_name_ext(NULL, id, false)`.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_syntax_builtin_name(id: i32) -> *const u8 {
    unsafe { get_highlight_name_ext(ptr::null_mut(), id, false) }
}

// SAFETY: the host only names immutable tables, C globals and C services.
unsafe impl Sync for SyntaxBuiltinHost {}

#[unsafe(no_mangle)]
pub static reovim_syntax_builtin_host: SyntaxBuiltinHost = SyntaxBuiltinHost {
    evaluator: &raw const reovim_evaluator_host,
    window: (&raw const curwin).cast(),
    buffer: (&raw const curbuf).cast(),
    // offsetof(buf_T, b_ml.ml_line_count), offsetof(win_T, w_p_cole),
    // offsetof(win_T, w_p_lcs_chars.conceal)
    offsets: [8, 1128, 272],
    // HL_BLINK, HL_BOLD, HL_CONCEALED, HL_DIM, HL_OVERLINE, HL_INVERSE, HL_ITALIC,
    // HL_NOCOMBINE, HL_STRIKETHROUGH, HL_STANDOUT, HL_UNDERLINE, HL_UNDERCURL,
    // HL_UNDERDASHED, HL_UNDERDOUBLE, HL_UNDERDOTTED
    attributes: [
        0x8000, 0x02, 0x10000, 0x200, 0x20000, 0x01, 0x04, 0x400, 0x80, 0x40, 0x08, 0x10, 0x28,
        0x18, 0x20,
    ],
    // HL_CONCEAL
    conceal: 0x20000,
    line_length: ml_get_len,
    id: syn_get_id,
    info: get_syntax_info,
    sub_char: syn_get_sub_char,
    from_char: schar_from_char,
    decode: schar_get,
    stack: syn_get_stack_item,
    final_id: syn_get_final_id,
    rgb: ui_rgb_attached,
    color: highlight_color,
    attribute: highlight_has_attr,
    name: reovim_syntax_builtin_name,
};

funcs_retired::builtin_wrappers!(&raw const reovim_syntax_builtin_host;
    f_synID => super::reovim_f_synID,
    f_synIDattr => super::reovim_f_synIDattr,
    f_synIDtrans => super::reovim_f_synIDtrans,
    f_synconcealed => super::reovim_f_synconcealed,
    f_synstack => super::reovim_f_synstack,
);
