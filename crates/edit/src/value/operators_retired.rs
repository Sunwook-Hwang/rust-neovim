//! Retired `ops.c` (`REOVIM_RUST_CORE`): all 27 non-static C entry points,
//! `reovim_ops_host`, and the file-scope statics and static callbacks previously owned by `ops.c`.
#![allow(
    non_upper_case_globals,
    non_snake_case,
    clippy::missing_safety_doc,
    clippy::too_many_arguments
)]

use super::{
    BlockDef, RedoVisual, reovim_adjust_cursor_eol, reovim_block_prep, reovim_charwise_block_prep,
    reovim_clear_oparg, reovim_cursor_pos_info, reovim_did_set_operatorfunc, reovim_do_addsub,
    reovim_do_join, reovim_do_pending_operator, reovim_get_extra_op_char, reovim_get_op_char,
    reovim_get_op_type, reovim_get_region_bytecount, reovim_op_addsub, reovim_op_change,
    reovim_op_delete, reovim_op_insert, reovim_op_is_change, reovim_op_on_lines, reovim_op_shift,
    reovim_op_tilde, reovim_reset_lbr, reovim_restore_lbr, reovim_set_ref_in_opfunc,
    reovim_shift_line, reovim_skip_comment, reovim_swapchar,
};
use crate::options::OptionSet;
use crate::value::{Callback, CallbackPayload, mbyte::Position};
use core::{
    ffi::{CStr, c_void},
    mem::{MaybeUninit, size_of},
    ptr,
};
use reovim_base::SyncCell;

use crate::cursor::CharSize;
use crate::input::edit::text::CharacterSizeContext as CharsizeArg;
use crate::render::{CharInfo, StrCharInfo};
const _: () = assert!(size_of::<CharsizeArg>() == 256);

#[repr(C)]
union TypvalPayload {
    v_string: *mut u8,
    _raw: u64,
}

#[repr(C)]
struct Typval {
    v_type: i32,
    v_lock: i32,
    vval: TypvalPayload,
}
const _: () = assert!(size_of::<Typval>() == 16);

use crate::upcalls_l4_display::reovim_upcall_l4d_em_splice_cols as extmark_splice_cols;

#[inline]
fn restart_edit() -> *mut i32 {
    (&raw mut crate::startup::globals_retired::restart_edit).cast()
}
#[inline]
fn finish_op() -> *mut bool {
    (&raw mut crate::startup::globals_retired::finish_op).cast()
}
#[inline]
fn motion_force() -> *mut i32 {
    (&raw mut crate::startup::globals_retired::motion_force).cast()
}
#[inline]
fn disable_fold_update() -> *mut i32 {
    (&raw mut crate::startup::globals_retired::disable_fold_update).cast()
}
#[inline]
fn e_invarg() -> *const u8 {
    (&raw const crate::startup::globals_retired::e_invarg).cast()
}
#[inline]
fn virtual_op() -> *mut i32 {
    (&raw mut crate::startup::globals_retired::virtual_op).cast()
}
#[inline]
fn got_int() -> *mut bool {
    (&raw mut crate::startup::globals_retired::got_int).cast()
}
use crate::cursor::mouse::retired::entry_setmouse as setmouse;
use crate::cursor::plines::retired::entry_charsize_fast as charsize_fast;
use crate::cursor::plines::retired::entry_charsize_regular as charsize_regular;
use crate::cursor::plines::retired::entry_getvcol as getvcol;
use crate::cursor::plines::retired::entry_getvcols as getvcols;
use crate::cursor::plines::retired::entry_getvvcol as getvvcol;
use crate::cursor::plines::retired::entry_init_charsize_arg as init_charsize_arg;
use crate::cursor::plines::retired::entry_linetabsize_col as linetabsize_col;
use crate::cursor::retired::entry_check_cursor as check_cursor;
use crate::cursor::retired::entry_check_cursor_col as check_cursor_col;
use crate::cursor::retired::entry_check_pos as check_pos;
use crate::cursor::retired::entry_coladvance as coladvance;
use crate::cursor::retired::entry_coladvance_force as coladvance_force;
use crate::cursor::retired::entry_dec_cursor as dec_cursor;
use crate::cursor::retired::entry_gchar_cursor as gchar_cursor;
use crate::cursor::retired::entry_get_cursor_line_len as get_cursor_line_len;
use crate::cursor::retired::entry_get_cursor_line_ptr as get_cursor_line_ptr;
use crate::cursor::retired::entry_get_cursor_pos_ptr as get_cursor_pos_ptr;
use crate::cursor::retired::entry_getviscol as getviscol;
use crate::cursor::retired::entry_getviscol2 as getviscol2;
use crate::cursor::retired::entry_getvpos as getvpos;
use crate::cursor::retired::entry_inc_cursor as inc_cursor;
use crate::cursor::viewport::retired::entry_validate_virtcol as validate_virtcol;
use crate::fold::retired::entry_deleteFold as deleteFold;
use crate::fold::retired::entry_foldCreate as foldCreate;
use crate::fold::retired::entry_foldOpenCursor as foldOpenCursor;
use crate::fold::retired::entry_hasFolding as hasFolding;
use crate::fold::retired::entry_opFoldRange as opFoldRange;
use crate::foundations::memory_retired::xfree;
use crate::foundations::memory_retired::xmalloc;
use crate::input::buffer::retired::AppendNumberToRedobuff;
use crate::input::buffer::retired::AppendToRedobuff;
use crate::input::buffer::retired::AppendToRedobuffLit;
use crate::input::buffer::retired::AppendToRedobuffSpec;
use crate::input::buffer::retired::CancelRedo;
use crate::input::buffer::retired::ResetRedobuff;
use crate::input::buffer::retired::beep_flush;
use crate::input::buffer::retired::stuffReadbuff;
use crate::input::buffer::retired::stuffcharReadbuff;
use crate::input::buffer::retired::stuffnumReadbuff;
use crate::input::clipboard::set_clipboard;
use crate::input::edit::retired::entry_beginline as beginline;
use crate::input::edit::retired::entry_display_dollar as display_dollar;
use crate::input::edit::retired::entry_edit as edit;
use crate::input::os::retired::line_breakcheck;
use crate::input::os::retired::os_breakcheck;
use crate::input::register::retired::entry_do_autocmd_textyankpost as do_autocmd_textyankpost;
use crate::input::register::retired::entry_get_y_register as get_y_register;
use crate::input::register::retired::entry_get_yank_register as get_yank_register;
use crate::input::register::retired::entry_op_yank as op_yank;
use crate::input::register::retired::entry_op_yank_reg as op_yank_reg;
use crate::input::register::retired::entry_shift_delete_registers as shift_delete_registers;
use crate::input::register::retired::entry_valid_yank_reg as valid_yank_reg;
use crate::message::retired::msg::emsg;
use crate::message::retired::msg::internal_error;
use crate::message::retired::msg::msg;
use crate::message::retired::msg::msg_keep;
use crate::message::retired::msg::msg_start;
use crate::message::retired::msg::msgmore;
use crate::options::option_retired::c_get_equalprg as get_equalprg;
use crate::options::option_retired::c_get_fileformat as get_fileformat;
use crate::options::option_retired::c_option_set_callback_func as option_set_callback_func;
use crate::storage::buffer_retired::col_print;
use crate::storage::change::retired::appended_lines_mark;
use crate::storage::change::retired::changed_bytes;
use crate::storage::change::retired::changed_lines;
use crate::storage::change::retired::del_bytes;
use crate::storage::change::retired::del_char;
use crate::storage::change::retired::del_lines;
use crate::storage::change::retired::get_last_leader_offset;
use crate::storage::change::retired::get_leader_len;
use crate::storage::change::retired::ins_char;
use crate::storage::change::retired::ins_str;
use crate::storage::change::retired::truncate_line;
use crate::storage::memline::native::dec;
use crate::storage::memline::native::decl;
use crate::storage::memline::native::gchar_pos;
use crate::storage::memline::native::inc;
use crate::storage::memline::native::ml_append;
use crate::storage::memline::native::ml_get;
use crate::storage::memline::native::ml_get_buf_len;
use crate::storage::memline::native::ml_get_buf_mut;
use crate::storage::memline::native::ml_get_len;
use crate::storage::memline::native::ml_get_pos;
use crate::storage::memline::native::ml_get_pos_len;
use crate::storage::memline::native::ml_replace;
use crate::storage::memline::native::ml_replace_len;
use crate::storage::undo::retired::entry_u_clearline as u_clearline;
use crate::storage::undo::retired::entry_u_save as u_save;
use crate::storage::undo::retired::entry_u_save_cursor as u_save_cursor;
use crate::text_unicode::entry_vim_strchr as vim_strchr;
use crate::upcalls_l4_display::reovim_upcall_l4d_em_splice as extmark_splice;
use crate::upcalls_l6_screen::reovim_upcall_l6s_redraw_curbuf_later as redraw_curbuf_later;
use crate::upcalls_l6_screen::reovim_upcall_l6s_update_screen as update_screen;
use crate::upcalls_l6_ui::reovim_upcall_l6u_vim_beep as vim_beep;
use crate::value::cindent::retired::get_c_indent_c as get_c_indent;
use crate::value::expression::entry_callback_free as callback_free;
use crate::value::expression::evaluator::retired::callback_call;
use crate::value::expression::evaluator::retired::set_ref_in_callback;
use crate::value::expression::text::retired::entry_getwhitecols as getwhitecols;
use crate::value::expression::text::retired::entry_getwhitecols_curline as getwhitecols_curline;
use crate::value::expression::text::retired::entry_vim_str2nr as vim_str2nr;
use crate::value::indent::retired::entry_change_indent as change_indent;
use crate::value::indent::retired::entry_fix_indent as fix_indent;
use crate::value::indent::retired::entry_get_expr_indent as get_expr_indent;
use crate::value::indent::retired::entry_get_indent as get_indent;
use crate::value::indent::retired::entry_get_lisp_indent as get_lisp_indent;
use crate::value::indent::retired::entry_get_sw_value_indent as get_sw_value_indent;
use crate::value::indent::retired::entry_inindent as inindent;
use crate::value::indent::retired::entry_may_do_si as may_do_si;
use crate::value::indent::retired::entry_op_reindent as op_reindent;
use crate::value::indent::retired::entry_preprocs_left as preprocs_left;
use crate::value::indent::retired::entry_set_indent as set_indent;
use crate::value::indent::retired::entry_tabstop_fromto as tabstop_fromto;
use crate::value::indent::retired::entry_use_indentexpr_for_lisp as use_indentexpr_for_lisp;
use crate::value::mbyte::retired::bomb_size;
use crate::value::mbyte::retired::mb_islower;
use crate::value::mbyte::retired::mb_isupper;
use crate::value::mbyte::retired::mb_tolower;
use crate::value::mbyte::retired::mb_toupper;
use crate::value::mbyte::retired::utf_char2bytes;
use crate::value::mbyte::retired::utf_char2cells;
use crate::value::mbyte::retired::utf_char2len;
use crate::value::mbyte::retired::utf_eat_space;
use crate::value::mbyte::retired::utf_head_off;
use crate::value::mbyte::retired::utf_ptr2CharInfo_impl;
use crate::value::mbyte::retired::utf_ptr2char;
use crate::value::mbyte::retired::utf_ptr2len;
use crate::value::mbyte::retired::utf8len_tab;
use crate::value::mbyte::retired::utfc_next_impl;
use crate::value::mbyte::retired::utfc_ptr2len;
use crate::value::normal_mode::retired::entry_clearop as clearop;
use crate::value::normal_mode::retired::entry_clearopbeep as clearopbeep;
use crate::value::normal_mode::retired::entry_may_clear_cmdline as may_clear_cmdline;
use crate::value::normal_mode::retired::entry_prep_redo as prep_redo;
use crate::value::normal_mode::retired::entry_prep_redo_num2 as prep_redo_num2;
use crate::value::normal_mode::retired::entry_restore_visual_mode as restore_visual_mode;
use crate::value::normal_mode::retired::entry_unadjust_for_sel as unadjust_for_sel;
use crate::value::textformat::retired::entry_auto_format as auto_format;
use crate::value::textformat::retired::entry_has_format_option as has_format_option;
use crate::value::textformat::retired::entry_op_format as op_format;
use crate::value::textformat::retired::entry_op_formatexpr as op_formatexpr;
use crate::value::typval_retired::entry_tv_clear as tv_clear;
use crate::value::typval_retired::entry_tv_dict_add_nr as tv_dict_add_nr;

// Verified offsets and constants (from C build headers).
const WIN_BUFFER: usize = 8;
const WIN_CURSOR: usize = 136;
const WIN_CURSWANT: usize = 148;
const WIN_VIEW_WIDTH: usize = 504;
const WIN_P_LBR: usize = 944;

const BUF_ML_LINE_COUNT: usize = 8;
const BUF_ML_LINE_TEXTLEN: usize = 44;
const BUF_VISUAL_END: usize = 1436;
const BUF_VISUAL_MODE: usize = 1448;
const BUF_VISUAL_MODE_EVAL: usize = 1456;
const BUF_OP_START: usize = 7704;
const BUF_OP_START_ORIG: usize = 7716;
const BUF_OP_END: usize = 7728;
const BUF_P_ET: usize = 10388;
const BUF_P_FP: usize = 10512;
const BUF_P_NF: usize = 10592;
const BUF_P_SW: usize = 10624;
const BUF_P_TS: usize = 10696;
const BUF_P_VTS_ARRAY: usize = 10784;
const BUF_DELETED_BYTES2: usize = 12720;

const OP_TYPE: usize = 0;
const OP_REGNAME: usize = 4;
const OP_MOTION_TYPE: usize = 8;
const OP_MOTION_FORCE: usize = 12;
const OP_USE_REG_ONE: usize = 16;
const OP_INCLUSIVE: usize = 17;
const OP_END_ADJUSTED: usize = 18;
const OP_START: usize = 20;
const OP_END: usize = 32;
const OP_LINE_COUNT: usize = 56;
const OP_EMPTY: usize = 60;
const OP_IS_VISUAL: usize = 61;
const OP_START_VCOL: usize = 64;
const OP_END_VCOL: usize = 68;
const OP_EXCL_TR_WS: usize = 80;
const OP_SIZE: usize = 84;

const CAP_OAP: usize = 0;
const CAP_CMDCHAR: usize = 12;
const CAP_NCHAR: usize = 16;
const CAP_COUNT0: usize = 64;
const CAP_COUNT1: usize = 68;
const CAP_ARG: usize = 72;
const CAP_RETVAL: usize = 76;
const CAP_SEARCHBUF: usize = 80;

const CMOD_FLAGS: usize = 0;
const CMOD_LOCKMARKS: i32 = 2048;

const BL_WHITE: i32 = 1;
const BL_SOL: i32 = 2;
const BL_FIX: i32 = 4;
const IOSIZE: usize = 1025;
const K_EXTMARK_UNDO: i32 = 1;
const UPD_INVERTED: i32 = 20;
const K_OPT_VE_FLAG_ALL: u32 = 4;
const K_OPT_VE_FLAG_ONEMORE: u32 = 8;
const K_LUA: i32 = -26621;
const K_COMMAND: i32 = -26877;
const CPO_REDO: i32 = 114;
const CPO_FILTER: i32 = 33;
const CPO_JOINCOL: i32 = 113;
const VALID_WROW: i32 = 1;
const VALID_WCOL: i32 = 2;
const VALID_VIRTCOL: i32 = 4;
const K_OPT_BO_FLAG_OPERATOR: u32 = 16384;
const YREG_YANK: i32 = 1;
const K_MT_LINE_WISE: i32 = 1;
const EOL_DOS: i32 = 1;
const K_NONE: i32 = -1;
const MAXCOL: i32 = 2147483647;
const STR2NR_BIN: i32 = 1;
const STR2NR_OCT: i32 = 2;
const STR2NR_HEX: i32 = 4;
const ML_EMPTY: i32 = 1;
const VAR_UNKNOWN: i32 = 0;
const VAR_STRING: i32 = 2;
const INDENT_SET: i32 = 1;
const SIN_CHANGED: i32 = 1;
const CTRL_V: i32 = 22;

const OPF_LINES: u8 = 1;
const OPF_CHANGE: u8 = 2;

const fn s(text: &CStr) -> *const u8 {
    text.as_ptr().cast()
}

#[inline]
unsafe fn field<T>(p: *mut c_void, offset: usize) -> *mut T {
    unsafe { p.cast::<u8>().add(offset).cast() }
}

#[inline]
fn ascii_iswhite(c: i32) -> bool {
    c == b' ' as i32 || c == b'\t' as i32
}

#[inline]
unsafe fn win_charsize(
    cstype: bool,
    vcol: i32,
    p: *mut u8,
    chr: i32,
    csarg: *mut CharsizeArg,
) -> CharSize {
    unsafe {
        if cstype {
            charsize_fast(csarg, p, vcol, chr)
        } else {
            charsize_regular(csarg, p, vcol, chr)
        }
    }
}

#[inline]
unsafe fn utf_ptr2_str_char_info(p: *mut u8) -> StrCharInfo {
    unsafe {
        let first = *p;
        if first < 0x80 {
            StrCharInfo {
                ptr: p,
                chr: CharInfo {
                    value: i32::from(first),
                    len: 1,
                },
            }
        } else {
            let mut len = i32::from(utf8len_tab[first as usize]);
            let code_point = utf_ptr2CharInfo_impl(p, len as usize);
            if code_point < 0 {
                len = 1;
            }
            StrCharInfo {
                ptr: p,
                chr: CharInfo {
                    value: code_point,
                    len,
                },
            }
        }
    }
}

#[inline]
unsafe fn utfc_next(cur: StrCharInfo) -> StrCharInfo {
    unsafe {
        let next = cur.ptr.offset(cur.chr.len as isize);
        let first = *next;
        if first < 0x80 {
            StrCharInfo {
                ptr: next,
                chr: CharInfo {
                    value: i32::from(first),
                    len: 1,
                },
            }
        } else {
            utfc_next_impl(cur)
        }
    }
}

// File-scope statics previously owned by `ops.c`.

static opchars: [[u8; 3]; 30] = [
    [0, 0, 0],                            // OP_NOP
    [b'd', 0, OPF_CHANGE],                // OP_DELETE
    [b'y', 0, 0],                         // OP_YANK
    [b'c', 0, OPF_CHANGE],                // OP_CHANGE
    [b'<', 0, OPF_LINES | OPF_CHANGE],    // OP_LSHIFT
    [b'>', 0, OPF_LINES | OPF_CHANGE],    // OP_RSHIFT
    [b'!', 0, OPF_LINES | OPF_CHANGE],    // OP_FILTER
    [b'g', b'~', OPF_CHANGE],             // OP_TILDE
    [b'=', 0, OPF_LINES | OPF_CHANGE],    // OP_INDENT
    [b'g', b'q', OPF_LINES | OPF_CHANGE], // OP_FORMAT
    [b':', 0, OPF_LINES],                 // OP_COLON
    [b'g', b'U', OPF_CHANGE],             // OP_UPPER
    [b'g', b'u', OPF_CHANGE],             // OP_LOWER
    [b'J', 0, OPF_LINES | OPF_CHANGE],    // DO_JOIN
    [b'g', b'J', OPF_LINES | OPF_CHANGE], // DO_JOIN_NS
    [b'g', b'?', OPF_CHANGE],             // OP_ROT13
    [b'r', 0, OPF_CHANGE],                // OP_REPLACE
    [b'I', 0, OPF_CHANGE],                // OP_INSERT
    [b'A', 0, OPF_CHANGE],                // OP_APPEND
    [b'z', b'f', 0],                      // OP_FOLD
    [b'z', b'o', OPF_LINES],              // OP_FOLDOPEN
    [b'z', b'O', OPF_LINES],              // OP_FOLDOPENREC
    [b'z', b'c', OPF_LINES],              // OP_FOLDCLOSE
    [b'z', b'C', OPF_LINES],              // OP_FOLDCLOSEREC
    [b'z', b'd', OPF_LINES],              // OP_FOLDDEL
    [b'z', b'D', OPF_LINES],              // OP_FOLDDELREC
    [b'g', b'w', OPF_LINES | OPF_CHANGE], // OP_FORMAT2
    [b'g', b'@', OPF_CHANGE],             // OP_FUNCTION
    [1, 0, OPF_CHANGE],                   // OP_NR_ADD (Ctrl_A)
    [24, 0, OPF_CHANGE],                  // OP_NR_SUB (Ctrl_X)
];

static opfunc_cb: SyncCell<Callback> = SyncCell::new(Callback {
    data: CallbackPayload {
        pointer: ptr::null_mut(),
    },
    kind: 0,
});

static reovim_redo_VIsual: SyncCell<RedoVisual> = SyncCell::new(RedoVisual {
    rv_mode: 0,
    rv_line_count: 0,
    rv_vcol: 0,
    rv_count: 0,
    rv_arg: 0,
});

// Static callbacks previously owned by `ops.c`.

unsafe extern "C-unwind" fn reovim_ops_beginline_sol_fix() {
    unsafe { beginline(BL_SOL | BL_FIX) };
}

unsafe extern "C-unwind" fn reovim_ops_shift_message(line_count: i32, right: bool, amount: i32) {
    let op = if right { ">" } else { "<" };
    let lines_word = if line_count == 1 { "line" } else { "lines" };
    let times_word = if amount == 1 { "time" } else { "times" };
    let mut buf = [0u8; 96];
    let n = crate::message::format_into_stack_buf(
        &mut buf,
        format_args!(
            "{} {lines_word} {op}ed {amount} {times_word}",
            i64::from(line_count)
        ),
    );
    unsafe {
        crate::message::copy_bytes_to_buf(
            (&raw mut crate::startup::globals_retired::IObuff).cast::<u8>(),
            IOSIZE,
            &buf[..n],
        );
        msg_keep(
            (&raw const crate::startup::globals_retired::IObuff).cast::<u8>(),
            0,
            true,
            false,
        );
    }
}

unsafe extern "C-unwind" fn reovim_ops_lockmarks() -> bool {
    unsafe {
        (*((&raw const crate::startup::globals_retired::cmdmod).cast::<u8>())
            .add(CMOD_FLAGS)
            .cast::<i32>()
            & CMOD_LOCKMARKS)
            != 0
    }
}

unsafe extern "C-unwind" fn reovim_ops_changed_lines(lnum: i32, lnume: i32) {
    unsafe {
        changed_lines(
            *(&raw mut crate::startup::globals_retired::curbuf).cast::<*mut c_void>(),
            lnum,
            0,
            lnume,
            0,
            true,
        )
    };
}

unsafe extern "C-unwind" fn reovim_ops_sw_value_indent(left: bool) -> i32 {
    unsafe {
        get_sw_value_indent(
            *(&raw mut crate::startup::globals_retired::curbuf).cast::<*mut c_void>(),
            left,
        )
    }
}

unsafe extern "C-unwind" fn reovim_ops_block_prep(
    oap: *mut c_void,
    bdp: *mut BlockDef,
    lnum: i32,
    is_del: bool,
) {
    unsafe { block_prep(oap, bdp, lnum, is_del) };
}

unsafe extern "C-unwind" fn reovim_ops_ptr2len(p: *const u8) -> i32 {
    unsafe { utfc_ptr2len(p) }
}

unsafe extern "C-unwind" fn reovim_ops_white_right(
    textstart: *mut u8,
    vcol: *mut i32,
    total: *mut i32,
) -> *mut u8 {
    unsafe {
        let mut csarg = MaybeUninit::<CharsizeArg>::uninit();
        let lnum = (*reovim_state::typed_refs::WindowRef::from_raw_unchecked(
            *(&raw mut crate::startup::globals_retired::curwin).cast::<*mut c_void>(),
        )
        .field(reovim_state::typed_refs::win::CURSOR))
        .line;
        let cstype = init_charsize_arg(
            csarg.as_mut_ptr(),
            *(&raw mut crate::startup::globals_retired::curwin).cast::<*mut c_void>(),
            lnum,
            textstart,
        ) != 0;
        let mut ci = utf_ptr2_str_char_info(textstart);
        while ascii_iswhite(ci.chr.value) {
            let incr = win_charsize(cstype, *vcol, ci.ptr, ci.chr.value, csarg.as_mut_ptr()).width;
            ci = utfc_next(ci);
            *total += incr;
            *vcol += incr;
        }
        ci.ptr
    }
}

unsafe extern "C-unwind" fn reovim_ops_white_left(
    textstart: *mut u8,
    mut non_white: *mut u8,
    non_white_col: *mut i32,
) -> *mut u8 {
    unsafe {
        let mut csarg = MaybeUninit::<CharsizeArg>::uninit();
        let lnum = (*reovim_state::typed_refs::WindowRef::from_raw_unchecked(
            *(&raw mut crate::startup::globals_retired::curwin).cast::<*mut c_void>(),
        )
        .field(reovim_state::typed_refs::win::CURSOR))
        .line;
        let cstype = init_charsize_arg(
            csarg.as_mut_ptr(),
            *(&raw mut crate::startup::globals_retired::curwin).cast::<*mut c_void>(),
            lnum,
            textstart,
        ) != 0;
        while ascii_iswhite(i32::from(*non_white)) {
            let incr = win_charsize(
                cstype,
                *non_white_col,
                non_white,
                i32::from(*non_white),
                csarg.as_mut_ptr(),
            )
            .width;
            *non_white_col += incr;
            non_white = non_white.add(1);
        }
        non_white
    }
}

unsafe extern "C-unwind" fn reovim_ops_verbatim_end(
    textstart: *mut u8,
    width: *mut i32,
    destination_col: i32,
) -> *mut u8 {
    unsafe {
        let mut csarg = MaybeUninit::<CharsizeArg>::uninit();
        let cstype = init_charsize_arg(
            csarg.as_mut_ptr(),
            *(&raw mut crate::startup::globals_retired::curwin).cast::<*mut c_void>(),
            0,
            textstart,
        ) != 0;
        let mut ci = utf_ptr2_str_char_info(textstart);
        while *width < destination_col {
            let incr = win_charsize(cstype, *width, ci.ptr, ci.chr.value, csarg.as_mut_ptr()).width;
            if *width + incr > destination_col {
                break;
            }
            *width += incr;
            ci = utfc_next(ci);
        }
        ci.ptr
    }
}

unsafe extern "C-unwind" fn reovim_ops_xmalloc(size: usize) -> *mut u8 {
    unsafe { xmalloc(size).cast() }
}

unsafe extern "C-unwind" fn reovim_ops_ml_replace(lnum: i32, line: *mut u8) {
    unsafe {
        ml_replace(lnum, line, false);
    }
}

unsafe extern "C-unwind" fn reovim_ops_splice_cols(row: i32, col: i32, old_col: i32, new_col: i32) {
    unsafe {
        extmark_splice_cols(
            *(&raw mut crate::startup::globals_retired::curbuf).cast::<*mut c_void>(),
            row,
            col,
            old_col,
            new_col,
            K_EXTMARK_UNDO,
        )
    };
}

unsafe extern "C-unwind" fn reovim_ops_line(lnum: i32) -> *mut u8 {
    unsafe { ml_get(lnum) }
}

unsafe extern "C-unwind" fn reovim_ops_line_mut(lnum: i32) -> *mut u8 {
    unsafe {
        ml_get_buf_mut(
            *(&raw mut crate::startup::globals_retired::curbuf).cast::<*mut c_void>(),
            lnum,
        )
    }
}

unsafe extern "C-unwind" fn reovim_ops_splice_pending() -> bool {
    unsafe { *(&raw mut crate::startup::globals_retired::curbuf_splice_pending).cast::<i32>() != 0 }
}

unsafe extern "C-unwind" fn reovim_ops_pos_len(pos: *mut Position) -> i32 {
    unsafe { ml_get_pos_len(pos) }
}

unsafe extern "C-unwind" fn reovim_ops_pos_ptr(pos: *mut Position) -> *mut u8 {
    unsafe { ml_get_pos(pos) }
}

unsafe extern "C-unwind" fn reovim_ops_changed_lines_col(lnum: i32, col: i32, lnume: i32) {
    unsafe {
        changed_lines(
            *(&raw mut crate::startup::globals_retired::curbuf).cast::<*mut c_void>(),
            lnum,
            col,
            lnume,
            0,
            true,
        )
    };
}

unsafe extern "C-unwind" fn reovim_ops_redraw_inverted() {
    unsafe { redraw_curbuf_later(UPD_INVERTED) };
}

unsafe extern "C-unwind" fn reovim_ops_changed_message(line_count: i32) {
    let mut buf = [0u8; 64];
    let word = if line_count == 1 { "line" } else { "lines" };
    let n = crate::message::format_into_stack_buf(
        &mut buf,
        format_args!("{} {word} changed", i64::from(line_count)),
    );
    unsafe {
        crate::message::smsg_bytes(0, &buf[..n]);
    }
}

unsafe extern "C-unwind" fn reovim_ops_del_bytes(count: i32) {
    unsafe {
        del_bytes(count, false, false);
    }
}

unsafe extern "C-unwind" fn reovim_ops_char_len(p: *const u8) -> i32 {
    unsafe { utf_ptr2len(p) }
}

unsafe extern "C-unwind" fn reovim_ops_ve_state() -> u32 {
    unsafe {
        let f = crate::value::mbyte::retired::get_ve_flags(
            *(&raw mut crate::startup::globals_retired::curwin).cast::<*mut c_void>(),
        );
        u32::from((f & K_OPT_VE_FLAG_ONEMORE) != 0)
            | (if (f & K_OPT_VE_FLAG_ALL) != 0 { 2 } else { 0 })
            | (if f == K_OPT_VE_FLAG_ALL { 4 } else { 0 })
    }
}

unsafe extern "C-unwind" fn reovim_ops_is_lua_key(c: i32) -> bool {
    c == K_LUA
}

unsafe extern "C-unwind" fn reovim_ops_redo_append_cmd(p: *mut c_void) {
    unsafe {
        let cmdchar = *field::<i32>(p, CAP_CMDCHAR);
        if cmdchar == i32::from(b'/') || cmdchar == i32::from(b'?') {
            if vim_strchr(
                *(&raw const crate::startup::globals_retired::p_cpo).cast::<*mut u8>(),
                CPO_REDO,
            )
            .is_null()
            {
                AppendToRedobuffLit(*field::<*const u8>(p, CAP_SEARCHBUF), -1);
            }
            AppendToRedobuff(s(c"\n"));
        } else if cmdchar == i32::from(b':') || cmdchar == K_COMMAND {
            if (*(&raw mut crate::startup::globals_retired::repeat_cmdline).cast::<*mut u8>())
                .is_null()
            {
                ResetRedobuff();
            } else {
                if cmdchar == i32::from(b':') {
                    AppendToRedobuffLit(
                        *(&raw mut crate::startup::globals_retired::repeat_cmdline)
                            .cast::<*mut u8>(),
                        -1,
                    );
                } else {
                    AppendToRedobuffSpec(
                        *(&raw mut crate::startup::globals_retired::repeat_cmdline)
                            .cast::<*mut u8>(),
                    );
                }
                AppendToRedobuff(s(c"\n"));
                xfree(
                    (*(&raw mut crate::startup::globals_retired::repeat_cmdline).cast::<*mut u8>())
                        .cast(),
                );
                *(&raw mut crate::startup::globals_retired::repeat_cmdline).cast::<*mut u8>() =
                    ptr::null_mut();
            }
        } else if cmdchar == K_LUA {
            AppendNumberToRedobuff(
                *(&raw const crate::startup::globals_retired::repeat_luaref).cast::<i32>(),
            );
            AppendToRedobuff(s(c"\n"));
        }
    }
}

unsafe extern "C-unwind" fn reovim_ops_validated_virtcol() -> i32 {
    unsafe {
        validate_virtcol(*(&raw mut crate::startup::globals_retired::curwin).cast::<*mut c_void>());
        *reovim_state::typed_refs::WindowRef::from_raw_unchecked(
            *(&raw mut crate::startup::globals_retired::curwin).cast::<*mut c_void>(),
        )
        .field(reovim_state::typed_refs::win::VIRTUAL_COLUMN)
    }
}

unsafe extern "C-unwind" fn reovim_ops_save_visual_for_gv() {
    unsafe {
        *reovim_state::typed_refs::BufferRef::from_raw_unchecked(
            *(&raw mut crate::startup::globals_retired::curbuf).cast::<*mut c_void>(),
        )
        .field(reovim_state::typed_refs::buf::VISUAL)
        .cast::<Position>() =
            *(&raw mut crate::startup::globals_retired::VIsual).cast::<Position>();
        *field::<Position>(
            *(&raw mut crate::startup::globals_retired::curbuf).cast::<*mut c_void>(),
            BUF_VISUAL_END,
        ) = *reovim_state::typed_refs::WindowRef::from_raw_unchecked(
            *(&raw mut crate::startup::globals_retired::curwin).cast::<*mut c_void>(),
        )
        .field(reovim_state::typed_refs::win::CURSOR);
        *field::<i32>(
            *(&raw mut crate::startup::globals_retired::curbuf).cast::<*mut c_void>(),
            BUF_VISUAL_MODE,
        ) = *(&raw mut crate::startup::globals_retired::VIsual_mode).cast::<i32>();
        restore_visual_mode();
        *reovim_state::typed_refs::BufferRef::from_raw_unchecked(
            *(&raw mut crate::startup::globals_retired::curbuf).cast::<*mut c_void>(),
        )
        .field(reovim_state::typed_refs::buf::VISUAL_CURSWANT) =
            *reovim_state::typed_refs::WindowRef::from_raw_unchecked(
                *(&raw mut crate::startup::globals_retired::curwin).cast::<*mut c_void>(),
            )
            .field(reovim_state::typed_refs::win::CURSWANT);
        *field::<i32>(
            *(&raw mut crate::startup::globals_retired::curbuf).cast::<*mut c_void>(),
            BUF_VISUAL_MODE_EVAL,
        ) = *(&raw mut crate::startup::globals_retired::VIsual_mode).cast::<i32>();
    }
}

unsafe extern "C-unwind" fn reovim_ops_has_folding2(
    lnum: i32,
    firstp: *mut i32,
    lastp: *mut i32,
) -> bool {
    unsafe {
        hasFolding(
            *(&raw mut crate::startup::globals_retired::curwin).cast::<*mut c_void>(),
            lnum,
            firstp,
            lastp,
        )
    }
}

unsafe extern "C-unwind" fn reovim_ops_invalidate_virtcol() {
    unsafe {
        *reovim_state::typed_refs::WindowRef::from_raw_unchecked(
            *(&raw mut crate::startup::globals_retired::curwin).cast::<*mut c_void>(),
        )
        .field(reovim_state::typed_refs::win::VALID) &= !VALID_VIRTCOL;
    }
}

unsafe extern "C-unwind" fn reovim_ops_check_pos_curwin_buf(pos: *mut Position) {
    unsafe {
        check_pos(
            *reovim_state::typed_refs::WindowRef::from_raw_unchecked(
                *(&raw mut crate::startup::globals_retired::curwin).cast::<*mut c_void>(),
            )
            .field(reovim_state::typed_refs::win::BUFFER),
            pos,
        )
    };
}

unsafe extern "C-unwind" fn reovim_ops_visual_ended() {
    unsafe {
        setmouse();
        *(&raw mut crate::startup::globals_retired::mouse_dragging).cast::<i32>() = 0;
        may_clear_cmdline();
    }
}

unsafe extern "C-unwind" fn reovim_ops_beep_cancel_redo() {
    unsafe {
        vim_beep(K_OPT_BO_FLAG_OPERATOR);
        CancelRedo();
    }
}

unsafe extern "C-unwind" fn reovim_ops_op_yank(oap: *mut c_void, message: bool) {
    unsafe {
        op_yank(oap, message);
    }
}

unsafe extern "C-unwind" fn reovim_ops_record_changedtick_i() {
    unsafe {
        *reovim_state::typed_refs::BufferRef::from_raw_unchecked(
            *(&raw mut crate::startup::globals_retired::curbuf).cast::<*mut c_void>(),
        )
        .field(reovim_state::typed_refs::buf::LAST_INSERT_TICK) =
            *reovim_state::typed_refs::BufferRef::from_raw_unchecked(
                *(&raw mut crate::startup::globals_retired::curbuf).cast::<*mut c_void>(),
            )
            .field(reovim_state::typed_refs::buf::CHANGEDTICK);
    }
}

unsafe extern "C-unwind" fn reovim_ops_filter_redo() {
    unsafe {
        if !vim_strchr(
            *(&raw const crate::startup::globals_retired::p_cpo).cast::<*mut u8>(),
            CPO_FILTER,
        )
        .is_null()
        {
            AppendToRedobuff(s(c"!\r"));
        } else {
            *(&raw mut crate::startup::globals_retired::bangredo).cast::<bool>() = true;
        }
    }
}

unsafe extern "C-unwind" fn reovim_ops_op_reindent_internal(oap: *mut c_void) {
    unsafe {
        if *reovim_state::typed_refs::BufferRef::from_raw_unchecked(
            *(&raw mut crate::startup::globals_retired::curbuf).cast::<*mut c_void>(),
        )
        .field(reovim_state::typed_refs::buf::LISP)
            != 0
        {
            if use_indentexpr_for_lisp() {
                op_reindent(oap, get_expr_indent);
            } else {
                op_reindent(oap, get_lisp_indent);
            }
            return;
        }
        let inde = *reovim_state::typed_refs::BufferRef::from_raw_unchecked(
            *(&raw mut crate::startup::globals_retired::curbuf).cast::<*mut c_void>(),
        )
        .field(reovim_state::typed_refs::buf::INDENTEXPR)
        .cast::<*const u8>();
        op_reindent(
            oap,
            if *inde != 0 {
                get_expr_indent
            } else {
                get_c_indent
            },
        );
    }
}

unsafe extern "C-unwind" fn reovim_ops_has_formatexpr() -> bool {
    unsafe {
        **reovim_state::typed_refs::BufferRef::from_raw_unchecked(
            *(&raw mut crate::startup::globals_retired::curbuf).cast::<*mut c_void>(),
        )
        .field(reovim_state::typed_refs::buf::FORMATEXPR)
        .cast::<*const u8>()
            != 0
    }
}

unsafe extern "C-unwind" fn reovim_ops_op_formatexpr(oap: *mut c_void) {
    unsafe {
        op_formatexpr(oap);
    }
}

unsafe extern "C-unwind" fn reovim_ops_op_format(oap: *mut c_void, keep_cursor: bool) {
    unsafe { op_format(oap, keep_cursor) };
}

unsafe extern "C-unwind" fn reovim_ops_fold_create(start: *mut Position, end: *mut Position) {
    unsafe {
        foldCreate(
            *(&raw mut crate::startup::globals_retired::curwin).cast::<*mut c_void>(),
            *start,
            *end,
        )
    };
}

unsafe extern "C-unwind" fn reovim_ops_fold_range(
    start: *mut Position,
    end: *mut Position,
    opening: bool,
    recurse: bool,
    had_visual: bool,
) {
    unsafe {
        opFoldRange(
            *start,
            *end,
            i32::from(opening),
            i32::from(recurse),
            had_visual,
        )
    };
}

unsafe extern "C-unwind" fn reovim_ops_fold_delete(
    start: i32,
    end: i32,
    recursive: bool,
    had_visual: bool,
) {
    unsafe {
        deleteFold(
            *(&raw mut crate::startup::globals_retired::curwin).cast::<*mut c_void>(),
            start,
            end,
            i32::from(recursive),
            had_visual,
        )
    };
}

unsafe extern "C-unwind" fn reovim_ops_clearopbeep(oap: *mut c_void) {
    unsafe { clearopbeep(oap) };
}

unsafe extern "C-unwind" fn reovim_ops_clearop(oap: *mut c_void) {
    unsafe { clearop(oap) };
}

unsafe extern "C-unwind" fn reovim_ops_modifiable() -> bool {
    unsafe {
        *reovim_state::typed_refs::BufferRef::from_raw_unchecked(
            *(&raw mut crate::startup::globals_retired::curbuf).cast::<*mut c_void>(),
        )
        .field(reovim_state::typed_refs::buf::MODIFIABLE)
            != 0
    }
}

unsafe extern "C-unwind" fn reovim_ops_emsg_modifiable() {
    unsafe {
        emsg((&raw const crate::startup::globals_retired::e_modifiable).cast::<u8>());
    }
}

unsafe extern "C-unwind" fn reovim_ops_apply_visual_select_reg(p: *mut c_void) {
    unsafe {
        if *(&raw mut crate::startup::globals_retired::VIsual_select).cast::<bool>()
            && *field::<bool>(p, OP_IS_VISUAL)
        {
            *field::<i32>(p, OP_REGNAME) =
                *(&raw const crate::startup::globals_retired::VIsual_select_reg).cast::<i32>();
        }
    }
}

unsafe extern "C-unwind" fn reovim_ops_cpo_has(c: i32) -> bool {
    unsafe {
        !vim_strchr(
            *(&raw const crate::startup::globals_retired::p_cpo).cast::<*mut u8>(),
            c,
        )
        .is_null()
    }
}

unsafe extern "C-unwind" fn reovim_ops_delete_yank(p: *mut c_void) -> bool {
    unsafe {
        let regname = *field::<i32>(p, OP_REGNAME);
        if regname != i32::from(b'_') {
            let mut reg = ptr::null_mut();
            let mut did_yank = false;
            let append = (i32::from(b'A')..=i32::from(b'Z')).contains(&regname);
            if regname != 0 {
                if !valid_yank_reg(regname, true) {
                    beep_flush();
                    return false;
                }
                reg = get_yank_register(regname, YREG_YANK);
                op_yank_reg(p.cast(), false, reg, append);
                did_yank = true;
            }
            let motion_type = *field::<i32>(p, OP_MOTION_TYPE);
            let line_count = *field::<i32>(p, OP_LINE_COUNT);
            let use_reg_one = *field::<bool>(p, OP_USE_REG_ONE);
            if motion_type == K_MT_LINE_WISE || line_count > 1 || use_reg_one {
                shift_delete_registers(append);
                reg = get_y_register(1);
                op_yank_reg(p.cast(), false, reg, false);
                did_yank = true;
            }
            if regname == 0 && motion_type != K_MT_LINE_WISE && line_count == 1 {
                reg = get_yank_register(i32::from(b'-'), YREG_YANK);
                op_yank_reg(p.cast(), false, reg, false);
                did_yank = true;
            }
            if did_yank || regname == 0 {
                if reg.is_null() {
                    std::process::abort();
                }
                set_clipboard(regname, reg);
                do_autocmd_textyankpost(p.cast(), reg);
            }
        }
        true
    }
}

unsafe extern "C-unwind" fn reovim_ops_del_lines_undo(nlines: i32) {
    unsafe {
        del_lines(nlines, true);
    }
}

unsafe extern "C-unwind" fn reovim_ops_beginline_for_change() {
    unsafe {
        if *reovim_state::typed_refs::BufferRef::from_raw_unchecked(
            *(&raw mut crate::startup::globals_retired::curbuf).cast::<*mut c_void>(),
        )
        .field(reovim_state::typed_refs::buf::AUTOINDENT)
            != 0
        {
            beginline(BL_WHITE);
            *(&raw mut crate::startup::globals_retired::did_ai).cast::<bool>() = true;
            *(&raw mut crate::startup::globals_retired::ai_col).cast::<i32>() =
                (*reovim_state::typed_refs::WindowRef::from_raw_unchecked(
                    *(&raw mut crate::startup::globals_retired::curwin).cast::<*mut c_void>(),
                )
                .field(reovim_state::typed_refs::win::CURSOR))
                .col;
        } else {
            beginline(0);
        }
    }
}

unsafe extern "C-unwind" fn reovim_ops_truncate_line(fixpos: bool) {
    unsafe { truncate_line(i32::from(fixpos)) };
}

unsafe extern "C-unwind" fn reovim_ops_u_clearline() {
    unsafe {
        u_clearline(*(&raw mut crate::startup::globals_retired::curbuf).cast::<*mut c_void>())
    };
}

unsafe extern "C-unwind" fn reovim_ops_del_bytes_fix(
    count: i32,
    fixpos: bool,
    use_delcombine: bool,
) {
    unsafe {
        del_bytes(count, fixpos, use_delcombine);
    }
}

unsafe extern "C-unwind" fn reovim_ops_ml_append(lnum: i32, line: *mut u8, len: i32) {
    unsafe {
        ml_append(lnum, line, len, false);
    }
}

unsafe extern "C-unwind" fn reovim_ops_extmark_splice(
    start_row: i32,
    start_col: i32,
    old_row: i32,
    old_col: i32,
    old_byte: i64,
    new_row: i32,
    new_col: i32,
    new_byte: i64,
) {
    unsafe {
        extmark_splice(
            *(&raw mut crate::startup::globals_retired::curbuf).cast::<*mut c_void>(),
            start_row,
            start_col,
            old_row,
            old_col,
            old_byte as isize,
            new_row,
            new_col,
            new_byte as isize,
            K_EXTMARK_UNDO,
        );
    }
}

unsafe extern "C-unwind" fn reovim_ops_update_screen() {
    unsafe { update_screen() };
}

unsafe extern "C-unwind" fn reovim_ops_coladvance_force_ve_all(vcol: i32) {
    unsafe {
        let ve = reovim_state::typed_refs::WindowRef::from_raw_unchecked(
            *(&raw mut crate::startup::globals_retired::curwin).cast::<*mut c_void>(),
        )
        .field(reovim_state::typed_refs::win::VIRTUAL_FLAGS);
        let old_ve_flags = *ve;
        *ve = K_OPT_VE_FLAG_ALL;
        coladvance_force(vcol);
        *ve = old_ve_flags;
    }
}

unsafe extern "C-unwind" fn reovim_ops_whitecols_curline() -> i32 {
    unsafe { getwhitecols_curline() as i32 }
}

unsafe extern "C-unwind" fn reovim_ops_edit_count(count: i32) {
    unsafe {
        edit(0, false, count);
    }
}

unsafe extern "C-unwind" fn reovim_ops_msg_no_lines() {
    unsafe {
        msg(
            (&raw const crate::startup::globals_retired::no_lines_msg).cast::<u8>(),
            0,
        );
    }
}

unsafe extern "C-unwind" fn reovim_ops_fileformat_dos() -> bool {
    unsafe {
        get_fileformat(*(&raw mut crate::startup::globals_retired::curbuf).cast::<*mut c_void>())
            == EOL_DOS
    }
}

unsafe extern "C-unwind" fn reovim_ops_getvcols_no_showbreak(
    min_pos: *mut Position,
    max_pos: *mut Position,
    left: *mut i32,
    right: *mut i32,
) {
    unsafe {
        let saved_sbr = *(&raw mut crate::startup::globals_retired::p_sbr).cast::<*mut u8>();
        let w_sbr = reovim_state::typed_refs::WindowRef::from_raw_unchecked(
            *(&raw mut crate::startup::globals_retired::curwin).cast::<*mut c_void>(),
        )
        .field(reovim_state::typed_refs::win::SHOWBREAK);
        let saved_w_sbr = *w_sbr;
        *(&raw mut crate::startup::globals_retired::p_sbr).cast::<*mut u8>() =
            *(&raw const crate::startup::globals_retired::empty_string_option).cast::<*mut u8>();
        *w_sbr =
            *(&raw const crate::startup::globals_retired::empty_string_option).cast::<*mut u8>();
        getvcols(
            *(&raw mut crate::startup::globals_retired::curwin).cast::<*mut c_void>(),
            min_pos,
            max_pos,
            left,
            right,
        );
        *(&raw mut crate::startup::globals_retired::p_sbr).cast::<*mut u8>() = saved_sbr;
        *w_sbr = saved_w_sbr;
    }
}

unsafe extern "C-unwind" fn reovim_ops_block_prep_virtual(
    oap: *mut c_void,
    bdp: *mut BlockDef,
    lnum: i32,
) {
    unsafe {
        (*virtual_op()) = i32::from(crate::value::mbyte::retired::virtual_active(
            *(&raw mut crate::startup::globals_retired::curwin).cast::<*mut c_void>(),
        ));
        block_prep(oap, bdp, lnum, false);
        (*virtual_op()) = K_NONE;
    }
}

unsafe extern "C-unwind" fn reovim_ops_buf_no_eol() -> bool {
    unsafe {
        *reovim_state::typed_refs::BufferRef::from_raw_unchecked(
            *(&raw mut crate::startup::globals_retired::curbuf).cast::<*mut c_void>(),
        )
        .field(reovim_state::typed_refs::buf::EOL)
            == 0
            && (*reovim_state::typed_refs::BufferRef::from_raw_unchecked(
                *(&raw mut crate::startup::globals_retired::curbuf).cast::<*mut c_void>(),
            )
            .field(reovim_state::typed_refs::buf::BINARY)
                != 0
                || *reovim_state::typed_refs::BufferRef::from_raw_unchecked(
                    *(&raw mut crate::startup::globals_retired::curbuf).cast::<*mut c_void>(),
                )
                .field(reovim_state::typed_refs::buf::FIXEOL)
                    == 0)
    }
}

unsafe extern "C-unwind" fn reovim_ops_bomb_size() -> i32 {
    unsafe { bomb_size() }
}

unsafe extern "C-unwind" fn reovim_ops_pos_info_message(
    l_visual_active: bool,
    l_visual_mode: i32,
    min_pos: *mut Position,
    max_pos: *mut Position,
    oap: *mut c_void,
    line_count_selected: i32,
    counts: *const i64,
) {
    unsafe {
        let mut buf1 = [0u8; 50];
        let mut buf2 = [0u8; 40];
        let word_count_cursor = *counts;
        let word_count = *counts.add(1);
        let char_count_cursor = *counts.add(2);
        let char_count = *counts.add(3);
        let byte_count_cursor = *counts.add(4);
        let byte_count = *counts.add(5);
        let bom_count = *counts.add(6);
        let ml_line_count = *reovim_state::typed_refs::BufferRef::from_raw_unchecked(
            *(&raw mut crate::startup::globals_retired::curbuf).cast::<*mut c_void>(),
        )
        .field(reovim_state::typed_refs::buf::LINES);

        if l_visual_active {
            if l_visual_mode == CTRL_V
                && *reovim_state::typed_refs::WindowRef::from_raw_unchecked(
                    *(&raw mut crate::startup::globals_retired::curwin).cast::<*mut c_void>(),
                )
                .field(reovim_state::typed_refs::win::CURSWANT)
                    < MAXCOL
            {
                getvcols(
                    *(&raw mut crate::startup::globals_retired::curwin).cast::<*mut c_void>(),
                    min_pos,
                    max_pos,
                    &raw mut (*min_pos).col,
                    &raw mut (*max_pos).col,
                );
                let start_vcol = *field::<i32>(oap, OP_START_VCOL);
                let end_vcol = *field::<i32>(oap, OP_END_VCOL);
                let cols = i64::from(end_vcol) + 1 - i64::from(start_vcol);
                let mut col_buf = [0u8; 64];
                let n = crate::message::format_into_stack_buf(
                    &mut col_buf,
                    format_args!("{cols} Cols; "),
                );
                crate::message::copy_bytes_to_buf(buf1.as_mut_ptr(), buf1.len(), &col_buf[..n]);
            } else {
                buf1[0] = 0;
            }
            let b1 = CStr::from_ptr(buf1.as_ptr().cast()).to_string_lossy();
            let msg = if char_count_cursor == byte_count_cursor && char_count == byte_count {
                format!(
                    "Selected {b1}{} of {} Lines; {word_count_cursor} of {word_count} Words; {byte_count_cursor} of {byte_count} Bytes",
                    i64::from(line_count_selected),
                    i64::from(ml_line_count),
                )
            } else {
                format!(
                    "Selected {b1}{} of {} Lines; {word_count_cursor} of {word_count} Words; {char_count_cursor} of {char_count} Chars; {byte_count_cursor} of {byte_count} Bytes",
                    i64::from(line_count_selected),
                    i64::from(ml_line_count),
                )
            };
            crate::message::copy_bytes_to_buf(
                (&raw mut crate::startup::globals_retired::IObuff).cast::<u8>(),
                IOSIZE,
                msg.as_bytes(),
            );
        } else {
            let p = get_cursor_line_ptr();
            validate_virtcol(
                *(&raw mut crate::startup::globals_retired::curwin).cast::<*mut c_void>(),
            );
            let cur = *reovim_state::typed_refs::WindowRef::from_raw_unchecked(
                *(&raw mut crate::startup::globals_retired::curwin).cast::<*mut c_void>(),
            )
            .field(reovim_state::typed_refs::win::CURSOR);
            let virtcol = *reovim_state::typed_refs::WindowRef::from_raw_unchecked(
                *(&raw mut crate::startup::globals_retired::curwin).cast::<*mut c_void>(),
            )
            .field(reovim_state::typed_refs::win::VIRTUAL_COLUMN);
            col_print(buf1.as_mut_ptr(), buf1.len(), cur.col + 1, virtcol + 1);
            col_print(
                buf2.as_mut_ptr(),
                buf2.len(),
                get_cursor_line_len(),
                linetabsize_col(0, p),
            );
            let b1 = CStr::from_ptr(buf1.as_ptr().cast()).to_string_lossy();
            let b2 = CStr::from_ptr(buf2.as_ptr().cast()).to_string_lossy();
            let msg = if char_count_cursor == byte_count_cursor && char_count == byte_count {
                format!(
                    "Col {b1} of {b2}; Line {} of {}; Word {word_count_cursor} of {word_count}; Byte {byte_count_cursor} of {byte_count}",
                    i64::from(cur.line),
                    i64::from(ml_line_count),
                )
            } else {
                format!(
                    "Col {b1} of {b2}; Line {} of {}; Word {word_count_cursor} of {word_count}; Char {char_count_cursor} of {char_count}; Byte {byte_count_cursor} of {byte_count}",
                    i64::from(cur.line),
                    i64::from(ml_line_count),
                )
            };
            crate::message::copy_bytes_to_buf(
                (&raw mut crate::startup::globals_retired::IObuff).cast::<u8>(),
                IOSIZE,
                msg.as_bytes(),
            );
        }
        if bom_count > 0 {
            let mut bom_buf = [0u8; 64];
            let n = crate::message::format_into_stack_buf(
                &mut bom_buf,
                format_args!("(+{bom_count} for BOM)"),
            );
            crate::message::append_bytes_to_buf(
                (&raw mut crate::startup::globals_retired::IObuff).cast::<u8>(),
                IOSIZE,
                &bom_buf[..n],
            );
        }
        let p = *(&raw mut crate::startup::globals_retired::p_shm).cast::<*mut u8>();
        *(&raw mut crate::startup::globals_retired::p_shm).cast::<*mut u8>() = s(c"").cast_mut();
        if *(&raw const crate::startup::globals_retired::p_ch).cast::<i64>() < 1 {
            msg_start();
            *(&raw mut crate::startup::globals_retired::msg_scroll).cast::<bool>() = true;
        }
        msg(
            (&raw const crate::startup::globals_retired::IObuff).cast::<u8>(),
            0,
        );
        *(&raw mut crate::startup::globals_retired::p_shm).cast::<*mut u8>() = p;
    }
}

unsafe extern "C-unwind" fn reovim_ops_pos_info_dict(
    d: *mut c_void,
    l_visual_active: bool,
    counts: *const i64,
) {
    unsafe {
        tv_dict_add_nr(d.cast(), s(c"words"), 5, *counts);
        tv_dict_add_nr(d.cast(), s(c"chars"), 5, *counts.add(1));
        tv_dict_add_nr(d.cast(), s(c"bytes"), 5, *counts.add(2));
        tv_dict_add_nr(
            d.cast(),
            if l_visual_active {
                s(c"visual_bytes")
            } else {
                s(c"cursor_bytes")
            },
            12,
            *counts.add(3),
        );
        tv_dict_add_nr(
            d.cast(),
            if l_visual_active {
                s(c"visual_chars")
            } else {
                s(c"cursor_chars")
            },
            12,
            *counts.add(4),
        );
        tv_dict_add_nr(
            d.cast(),
            if l_visual_active {
                s(c"visual_words")
            } else {
                s(c"cursor_words")
            },
            12,
            *counts.add(5),
        );
    }
}

unsafe extern "C-unwind" fn reovim_ops_join_splice(
    row: i32,
    sumsize: i32,
    removed: i32,
    spaces: i32,
) {
    unsafe {
        extmark_splice(
            *(&raw mut crate::startup::globals_retired::curbuf).cast::<*mut c_void>(),
            row,
            sumsize,
            1,
            removed,
            removed as isize + 1,
            0,
            spaces,
            spaces as isize,
            K_EXTMARK_UNDO,
        );
    }
}

unsafe extern "C-unwind" fn reovim_ops_ml_replace_len(lnum: i32, line: *mut u8, len: usize) {
    unsafe {
        ml_replace_len(lnum, line, len, false);
    }
}

unsafe extern "C-unwind" fn reovim_ops_del_lines(nlines: i32) {
    unsafe {
        del_lines(nlines, false);
    }
}

unsafe extern "C-unwind" fn reovim_ops_clear_deleted_bytes2() {
    unsafe {
        *field::<i64>(
            *(&raw mut crate::startup::globals_retired::curbuf).cast::<*mut c_void>(),
            BUF_DELETED_BYTES2,
        ) = 0;
    }
}

unsafe extern "C-unwind" fn reovim_ops_cpo_joincol() -> bool {
    unsafe {
        !vim_strchr(
            *(&raw const crate::startup::globals_retired::p_cpo).cast::<*mut u8>(),
            CPO_JOINCOL,
        )
        .is_null()
    }
}

unsafe extern "C-unwind" fn reovim_ops_check_cursor_col() {
    unsafe {
        check_cursor_col(*(&raw mut crate::startup::globals_retired::curwin).cast::<*mut c_void>())
    };
}

unsafe extern "C-unwind" fn reovim_ops_virtual_active() -> bool {
    unsafe {
        crate::value::mbyte::retired::virtual_active(
            *(&raw mut crate::startup::globals_retired::curwin).cast::<*mut c_void>(),
        )
    }
}

unsafe extern "C-unwind" fn reovim_ops_del_char() {
    unsafe {
        del_char(false);
    }
}

unsafe extern "C-unwind" fn reovim_ops_visual_curswant_maxcol() -> bool {
    unsafe {
        *reovim_state::typed_refs::BufferRef::from_raw_unchecked(
            *(&raw mut crate::startup::globals_retired::curbuf).cast::<*mut c_void>(),
        )
        .field(reovim_state::typed_refs::buf::VISUAL_CURSWANT)
            == MAXCOL
    }
}

unsafe extern "C-unwind" fn reovim_ops_str2nr(
    start: *const u8,
    prep: *mut i32,
    len: *mut i32,
    do_bin: bool,
    do_oct: bool,
    do_hex: bool,
    unptr: *mut u64,
    maxlen: i32,
    overflow: *mut bool,
) {
    unsafe {
        let mut n = 0u64;
        let what = (if do_bin { STR2NR_BIN } else { 0 })
            + (if do_oct { STR2NR_OCT } else { 0 })
            + (if do_hex { STR2NR_HEX } else { 0 });
        vim_str2nr(
            start,
            prep,
            len,
            what,
            ptr::null_mut(),
            &raw mut n,
            maxlen,
            false,
            overflow,
        );
        *unptr = n;
    }
}

unsafe extern "C-unwind" fn reovim_ops_alpha_upper(c: i32) -> i32 {
    if (0..0x100).contains(&c) && (c as u8).is_ascii_alphabetic() {
        i32::from((c as u8).is_ascii_uppercase())
    } else {
        -1
    }
}

unsafe extern "C-unwind" fn reovim_ops_set_curswant() {
    unsafe {
        *reovim_state::typed_refs::WindowRef::from_raw_unchecked(
            *(&raw mut crate::startup::globals_retired::curwin).cast::<*mut c_void>(),
        )
        .field(reovim_state::typed_refs::win::SET_CURSWANT) = 1;
    }
}

unsafe extern "C-unwind" fn reovim_ops_set_can_si() {
    unsafe {
        *(&raw mut crate::startup::globals_retired::can_si).cast::<bool>() = may_do_si();
    }
}

unsafe extern "C-unwind" fn reovim_ops_buf_empty() -> bool {
    unsafe {
        (*reovim_state::typed_refs::BufferRef::from_raw_unchecked(
            *(&raw mut crate::startup::globals_retired::curbuf).cast::<*mut c_void>(),
        )
        .field(reovim_state::typed_refs::buf::MLFLAGS)
            & ML_EMPTY)
            != 0
    }
}

unsafe extern "C-unwind" fn reovim_ops_op_delete(oap: *mut c_void) -> i32 {
    unsafe { op_delete(oap) }
}

unsafe extern "C-unwind" fn reovim_ops_coladvance_force_viscol() {
    unsafe {
        coladvance_force(getviscol());
    }
}

unsafe extern "C-unwind" fn reovim_ops_whitecols(p: *const u8) -> i32 {
    unsafe { getwhitecols(p) as i32 }
}

unsafe extern "C-unwind" fn reovim_ops_edit_insert() -> i32 {
    unsafe {
        let save_finish_op = *finish_op();
        (*finish_op()) = false;
        let retval = edit(0, false, 1);
        (*finish_op()) = save_finish_op;
        i32::from(retval)
    }
}

unsafe extern "C-unwind" fn reovim_ops_got_int() -> bool {
    unsafe { *got_int() }
}

unsafe extern "C-unwind" fn reovim_ops_getvpos(pos: *mut Position, vcol: i32) {
    unsafe {
        getvpos(
            *(&raw mut crate::startup::globals_retired::curwin).cast::<*mut c_void>(),
            pos,
            vcol,
        )
    };
}

unsafe extern "C-unwind" fn reovim_ops_check_cursor() {
    unsafe {
        check_cursor(*(&raw mut crate::startup::globals_retired::curwin).cast::<*mut c_void>())
    };
}

pub(crate) unsafe extern "C-unwind" fn reovim_ops_auto_format() {
    unsafe { auto_format(false, true) };
}

unsafe extern "C-unwind" fn reovim_ops_addsub_message(change_cnt: i64) {
    let mut buf = [0u8; 64];
    let n =
        crate::message::format_into_stack_buf(&mut buf, format_args!("{change_cnt} lines changed"));
    unsafe {
        crate::message::smsg_bytes(0, &buf[..n]);
    }
}

unsafe extern "C-unwind" fn reovim_ops_block_scan_start(
    lnum: i32,
    line: *mut u8,
    target: i32,
    bdp: *mut BlockDef,
    incrp: *mut i32,
    prev_pstart: *mut *mut u8,
) -> *mut u8 {
    unsafe {
        let mut csarg = MaybeUninit::<CharsizeArg>::uninit();
        let cstype = init_charsize_arg(
            csarg.as_mut_ptr(),
            *(&raw mut crate::startup::globals_retired::curwin).cast::<*mut c_void>(),
            lnum,
            line,
        ) != 0;
        let mut ci = utf_ptr2_str_char_info(line);
        let mut vcol = (*bdp).start_vcol;
        while vcol < target && *ci.ptr != 0 {
            let incr = win_charsize(cstype, vcol, ci.ptr, ci.chr.value, csarg.as_mut_ptr()).width;
            *incrp = incr;
            vcol += incr;
            if ascii_iswhite(ci.chr.value) {
                (*bdp).pre_whitesp += incr;
                (*bdp).pre_whitesp_c += 1;
            } else {
                (*bdp).pre_whitesp = 0;
                (*bdp).pre_whitesp_c = 0;
            }
            *prev_pstart = ci.ptr;
            ci = utfc_next(ci);
        }
        (*bdp).start_vcol = vcol;
        ci.ptr
    }
}

unsafe extern "C-unwind" fn reovim_ops_block_scan_end(
    lnum: i32,
    line: *mut u8,
    pend: *mut u8,
    target: i32,
    vcolp: *mut i32,
    incrp: *mut i32,
    prev_pend: *mut *mut u8,
) -> *mut u8 {
    unsafe {
        let mut csarg = MaybeUninit::<CharsizeArg>::uninit();
        let cstype = init_charsize_arg(
            csarg.as_mut_ptr(),
            *(&raw mut crate::startup::globals_retired::curwin).cast::<*mut c_void>(),
            lnum,
            line,
        ) != 0;
        let mut ci = utf_ptr2_str_char_info(pend);
        let mut vcol = *vcolp;
        while vcol <= target && *ci.ptr != 0 {
            *prev_pend = ci.ptr;
            *incrp = win_charsize(cstype, vcol, ci.ptr, ci.chr.value, csarg.as_mut_ptr()).width;
            vcol += *incrp;
            ci = utfc_next(ci);
        }
        *vcolp = vcol;
        ci.ptr
    }
}

unsafe extern "C-unwind" fn reovim_ops_emsg_opfunc_empty() {
    unsafe {
        emsg(s(c"E774: 'operatorfunc' is empty"));
    }
}

unsafe extern "C-unwind" fn reovim_ops_opfunc_call(motion_type: i32) {
    unsafe {
        let label = match motion_type {
            0 => s(c"char"),
            1 => s(c"line"),
            _ => s(c"block"),
        };
        let mut argv = [
            Typval {
                v_type: VAR_STRING,
                v_lock: 0,
                vval: TypvalPayload {
                    v_string: label.cast_mut(),
                },
            },
            Typval {
                v_type: VAR_UNKNOWN,
                v_lock: 0,
                vval: TypvalPayload { _raw: 0 },
            },
        ];
        let save_virtual_op = *virtual_op();
        (*virtual_op()) = K_NONE;
        let save_finish_op = *finish_op();
        (*finish_op()) = false;
        let mut rettv = MaybeUninit::<Typval>::uninit();
        if callback_call(
            opfunc_cb.get().cast(),
            1,
            argv.as_mut_ptr().cast(),
            rettv.as_mut_ptr().cast(),
        ) {
            tv_clear(rettv.as_mut_ptr().cast());
        }
        (*virtual_op()) = save_virtual_op;
        (*finish_op()) = save_finish_op;
    }
}

unsafe extern "C-unwind" fn reovim_ops_mb_adjustpos(pos: *mut Position) {
    unsafe {
        crate::value::mbyte::retired::mark_mb_adjustpos(
            *reovim_state::typed_refs::WindowRef::from_raw_unchecked(
                *(&raw mut crate::startup::globals_retired::curwin).cast::<*mut c_void>(),
            )
            .field(reovim_state::typed_refs::win::BUFFER),
            pos,
        )
    };
}

unsafe extern "C-unwind" fn reovim_ops_vvcol(pos: *mut Position, start: *mut i32, end: *mut i32) {
    unsafe {
        getvvcol(
            *(&raw mut crate::startup::globals_retired::curwin).cast::<*mut c_void>(),
            pos,
            start,
            ptr::null_mut(),
            end,
        )
    };
}

unsafe extern "C-unwind" fn reovim_ops_coladvance(vcol: i32) {
    unsafe {
        coladvance(
            *(&raw mut crate::startup::globals_retired::curwin).cast::<*mut c_void>(),
            vcol,
        );
    }
}

unsafe extern "C-unwind" fn reovim_ops_stuffnum(n: i32) {
    unsafe { stuffnumReadbuff(n) };
}

unsafe extern "C-unwind" fn reovim_ops_has_folding(lnum: i32, lastp: *mut i32) -> bool {
    unsafe {
        hasFolding(
            *(&raw mut crate::startup::globals_retired::curwin).cast::<*mut c_void>(),
            lnum,
            ptr::null_mut(),
            lastp,
        )
    }
}

unsafe extern "C-unwind" fn reovim_ops_equalprg() -> *const u8 {
    unsafe { get_equalprg() }
}

unsafe extern "C-unwind" fn reovim_ops_leader_len(
    line: *mut u8,
    flags: *mut *mut u8,
    include_space: bool,
) -> i32 {
    unsafe { get_leader_len(line, flags, false, include_space) }
}

unsafe extern "C-unwind" fn reovim_ops_invalidate_cursor_cols() {
    unsafe {
        *reovim_state::typed_refs::WindowRef::from_raw_unchecked(
            *(&raw mut crate::startup::globals_retired::curwin).cast::<*mut c_void>(),
        )
        .field(reovim_state::typed_refs::win::VALID) &= !(VALID_WROW | VALID_WCOL | VALID_VIRTCOL);
    }
}

unsafe extern "C-unwind" fn reovim_ops_is_command_key(c: i32) -> bool {
    c == K_COMMAND
}

unsafe extern "C-unwind" fn reovim_ops_opfunc_set() -> bool {
    unsafe {
        option_set_callback_func(
            *(&raw const crate::startup::globals_retired::p_opfunc).cast::<*mut u8>(),
            opfunc_cb.get(),
        ) != 0
    }
}

unsafe extern "C-unwind" fn reovim_ops_opfunc_free() {
    unsafe { callback_free(opfunc_cb.get()) };
}

unsafe extern "C-unwind" fn reovim_ops_opfunc_set_ref(copy_id: i32) -> bool {
    unsafe {
        set_ref_in_callback(
            opfunc_cb.get().cast(),
            copy_id,
            ptr::null_mut(),
            ptr::null_mut(),
        )
    }
}

unsafe extern "C-unwind" fn reovim_ops_buf_line_len(buf: *mut c_void, lnum: i32) -> i32 {
    unsafe { ml_get_buf_len(buf, lnum) }
}

unsafe extern "C-unwind" fn reovim_ops_vcol_range(pos: *mut Position, cs: *mut i32, ce: *mut i32) {
    unsafe {
        getvcol(
            *(&raw mut crate::startup::globals_retired::curwin).cast::<*mut c_void>(),
            pos,
            cs,
            ptr::null_mut(),
            ce,
        )
    };
}

unsafe extern "C-unwind" fn reovim_ops_cursor_vcol_width() -> i32 {
    unsafe {
        let mut scol = 0i32;
        let mut ecol = 0i32;
        getvcol(
            *(&raw mut crate::startup::globals_retired::curwin).cast::<*mut c_void>(),
            reovim_state::typed_refs::WindowRef::from_raw_unchecked(
                *(&raw mut crate::startup::globals_retired::curwin).cast::<*mut c_void>(),
            )
            .field(reovim_state::typed_refs::win::CURSOR),
            &raw mut scol,
            ptr::null_mut(),
            &raw mut ecol,
        );
        ecol - scol + 1
    }
}

unsafe extern "C-unwind" fn reovim_ops_change_indent_set(amount: i32, call_changed_bytes: i32) {
    unsafe { change_indent(INDENT_SET, amount, 0, call_changed_bytes != 0) };
}

unsafe extern "C-unwind" fn reovim_ops_set_indent(size: i32, changed: bool) {
    unsafe { set_indent(size, if changed { SIN_CHANGED } else { 0 }) };
}

#[allow(dead_code)]
pub(crate) mod ops_hf {
    use super::*;
    #[inline(always)]
    pub(crate) fn current_buf() -> *mut *mut c_void {
        (&raw mut crate::startup::globals_retired::curbuf).cast::<*mut c_void>()
    }
    #[inline(always)]
    pub(crate) fn current_win() -> *mut *mut c_void {
        (&raw mut crate::startup::globals_retired::curwin).cast::<*mut c_void>()
    }
    #[inline(always)]
    pub(crate) fn opchars() -> *const u8 {
        super::opchars.as_ptr().cast()
    }
    #[inline(always)]
    pub(crate) fn opchars_len() -> usize {
        super::opchars.len()
    }
    #[inline(always)]
    pub(crate) fn shiftround() -> *const i32 {
        (&raw const crate::startup::globals_retired::p_sr).cast::<i32>()
    }
    #[inline(always)]
    pub(crate) fn report() -> *const i64 {
        (&raw const crate::startup::globals_retired::p_report).cast::<i64>()
    }
    #[inline(always)]
    pub(crate) fn state() -> *mut i32 {
        (&raw mut crate::startup::globals_retired::State).cast::<i32>()
    }
    #[inline(always)]
    pub(crate) fn revins() -> *mut i32 {
        (&raw mut crate::startup::globals_retired::p_ri).cast::<i32>()
    }
    #[inline(always)]
    pub(crate) fn win_cursor() -> usize {
        WIN_CURSOR
    }
    #[inline(always)]
    pub(crate) fn op_start() -> usize {
        OP_START
    }
    #[inline(always)]
    pub(crate) fn op_end() -> usize {
        OP_END
    }
    #[inline(always)]
    pub(crate) fn op_motion_type() -> usize {
        OP_MOTION_TYPE
    }
    #[inline(always)]
    pub(crate) fn op_line_count() -> usize {
        OP_LINE_COUNT
    }
    #[inline(always)]
    pub(crate) fn op_type() -> usize {
        OP_TYPE
    }
    #[inline(always)]
    pub(crate) fn buf_op_start() -> usize {
        BUF_OP_START
    }
    #[inline(always)]
    pub(crate) fn buf_op_end() -> usize {
        BUF_OP_END
    }
    #[inline(always)]
    pub(crate) fn buf_sw() -> usize {
        BUF_P_SW
    }
    #[inline(always)]
    pub(crate) fn buf_ts() -> usize {
        BUF_P_TS
    }
    #[inline(always)]
    pub(crate) fn buf_vts_array() -> usize {
        BUF_P_VTS_ARRAY
    }
    #[inline(always)]
    pub(crate) unsafe fn internal_error(a0: *const u8) {
        unsafe { super::internal_error(a0) }
    }
    #[inline(always)]
    pub(crate) unsafe fn u_save(a0: i32, a1: i32) -> i32 {
        unsafe { super::u_save(a0, a1) }
    }
    #[inline(always)]
    pub(crate) unsafe fn cursor_line() -> *mut u8 {
        unsafe { get_cursor_line_ptr() }
    }
    #[inline(always)]
    pub(crate) unsafe fn preprocs_left() -> bool {
        unsafe { super::preprocs_left() }
    }
    #[inline(always)]
    pub(crate) unsafe fn beginline_sol_fix() {
        unsafe { reovim_ops_beginline_sol_fix() }
    }
    #[inline(always)]
    pub(crate) unsafe fn fold_open_cursor() {
        unsafe { foldOpenCursor() }
    }
    #[inline(always)]
    pub(crate) unsafe fn shift_message(a0: i32, a1: bool, a2: i32) {
        unsafe { reovim_ops_shift_message(a0, a1, a2) }
    }
    #[inline(always)]
    pub(crate) unsafe fn lockmarks() -> bool {
        unsafe { reovim_ops_lockmarks() }
    }
    #[inline(always)]
    pub(crate) unsafe fn line_len(a0: i32) -> i32 {
        unsafe { ml_get_len(a0) }
    }
    #[inline(always)]
    pub(crate) unsafe fn changed_lines(a0: i32, a1: i32) {
        unsafe { reovim_ops_changed_lines(a0, a1) }
    }
    #[inline(always)]
    pub(crate) unsafe fn indent() -> i32 {
        unsafe { get_indent() }
    }
    #[inline(always)]
    pub(crate) fn op_start_vcol() -> usize {
        OP_START_VCOL
    }
    #[inline(always)]
    pub(crate) fn op_end_vcol() -> usize {
        OP_END_VCOL
    }
    #[inline(always)]
    pub(crate) fn buf_et() -> usize {
        BUF_P_ET
    }
    #[inline(always)]
    pub(crate) fn buf_visual_end() -> usize {
        BUF_VISUAL_END
    }
    #[inline(always)]
    pub(crate) unsafe fn sw_value_indent(a0: bool) -> i32 {
        unsafe { reovim_ops_sw_value_indent(a0) }
    }
    #[inline(always)]
    pub(crate) unsafe fn block_prep(a0: *mut c_void, a1: *mut BlockDef, a2: i32, a3: bool) {
        unsafe { reovim_ops_block_prep(a0, a1, a2, a3) }
    }
    #[inline(always)]
    pub(crate) unsafe fn cursor_line_len() -> i32 {
        unsafe { get_cursor_line_len() }
    }
    #[inline(always)]
    pub(crate) unsafe fn ptr2len(a0: *const u8) -> i32 {
        unsafe { reovim_ops_ptr2len(a0) }
    }
    #[inline(always)]
    pub(crate) unsafe fn white_right(a0: *mut u8, a1: *mut i32, a2: *mut i32) -> *mut u8 {
        unsafe { reovim_ops_white_right(a0, a1, a2) }
    }
    #[inline(always)]
    pub(crate) unsafe fn white_left(a0: *mut u8, a1: *mut u8, a2: *mut i32) -> *mut u8 {
        unsafe { reovim_ops_white_left(a0, a1, a2) }
    }
    #[inline(always)]
    pub(crate) unsafe fn verbatim_end(a0: *mut u8, a1: *mut i32, a2: i32) -> *mut u8 {
        unsafe { reovim_ops_verbatim_end(a0, a1, a2) }
    }
    #[inline(always)]
    pub(crate) unsafe fn tabstop_fromto(
        a0: i32,
        a1: i32,
        a2: i32,
        a3: *const i32,
        a4: *mut i32,
        a5: *mut i32,
    ) {
        // SAFETY: Caller upholds the enclosing unsafe fn and Neovim runtime invariants.
        unsafe { super::tabstop_fromto(a0, a1, a2, a3, a4, a5) }
    }
    #[inline(always)]
    pub(crate) unsafe fn xmalloc(a0: usize) -> *mut u8 {
        unsafe { reovim_ops_xmalloc(a0) }
    }
    #[inline(always)]
    pub(crate) unsafe fn ml_replace(a0: i32, a1: *mut u8) {
        unsafe { reovim_ops_ml_replace(a0, a1) }
    }
    #[inline(always)]
    pub(crate) unsafe fn changed_bytes(a0: i32, a1: i32) {
        unsafe { super::changed_bytes(a0, a1) }
    }
    #[inline(always)]
    pub(crate) unsafe fn splice_cols(a0: i32, a1: i32, a2: i32, a3: i32) {
        unsafe { reovim_ops_splice_cols(a0, a1, a2, a3) }
    }
    #[inline(always)]
    pub(crate) unsafe fn line(a0: i32) -> *mut u8 {
        unsafe { reovim_ops_line(a0) }
    }
    #[inline(always)]
    pub(crate) unsafe fn head_off(a0: *const u8, a1: *const u8) -> i32 {
        unsafe { utf_head_off(a0, a1) }
    }
    #[inline(always)]
    pub(crate) fn op_inclusive() -> usize {
        OP_INCLUSIVE
    }
    #[inline(always)]
    pub(crate) fn op_is_visual() -> usize {
        OP_IS_VISUAL
    }
    #[inline(always)]
    pub(crate) fn buf_line_textlen() -> usize {
        BUF_ML_LINE_TEXTLEN
    }
    #[inline(always)]
    pub(crate) fn restart_edit() -> *mut i32 {
        &raw mut (*super::restart_edit())
    }
    #[inline(always)]
    pub(crate) unsafe fn line_mut(a0: i32) -> *mut u8 {
        unsafe { reovim_ops_line_mut(a0) }
    }
    #[inline(always)]
    pub(crate) unsafe fn splice_pending() -> bool {
        unsafe { reovim_ops_splice_pending() }
    }
    #[inline(always)]
    pub(crate) unsafe fn ins_char(a0: i32) {
        unsafe { super::ins_char(a0) }
    }
    #[inline(always)]
    pub(crate) unsafe fn dec_cursor() -> i32 {
        unsafe { super::dec_cursor() }
    }
    #[inline(always)]
    pub(crate) unsafe fn dec(a0: *mut Position) -> i32 {
        unsafe { super::dec(a0) }
    }
    #[inline(always)]
    pub(crate) unsafe fn inc(a0: *mut Position) -> i32 {
        unsafe { super::inc(a0) }
    }
    #[inline(always)]
    pub(crate) unsafe fn pos_len(a0: *mut Position) -> i32 {
        unsafe { reovim_ops_pos_len(a0) }
    }
    #[inline(always)]
    pub(crate) unsafe fn pos_ptr(a0: *mut Position) -> *mut u8 {
        unsafe { reovim_ops_pos_ptr(a0) }
    }
    #[inline(always)]
    pub(crate) unsafe fn changed_lines_col(a0: i32, a1: i32, a2: i32) {
        unsafe { reovim_ops_changed_lines_col(a0, a1, a2) }
    }
    #[inline(always)]
    pub(crate) unsafe fn redraw_inverted() {
        unsafe { reovim_ops_redraw_inverted() }
    }
    #[inline(always)]
    pub(crate) unsafe fn changed_message(a0: i32) {
        unsafe { reovim_ops_changed_message(a0) }
    }
    #[inline(always)]
    pub(crate) unsafe fn gchar_pos(a0: *mut Position) -> i32 {
        unsafe { super::gchar_pos(a0) }
    }
    #[inline(always)]
    pub(crate) unsafe fn islower(a0: i32) -> bool {
        unsafe { mb_islower(a0) }
    }
    #[inline(always)]
    pub(crate) unsafe fn isupper(a0: i32) -> bool {
        unsafe { mb_isupper(a0) }
    }
    #[inline(always)]
    pub(crate) unsafe fn toupper(a0: i32) -> i32 {
        unsafe { mb_toupper(a0) }
    }
    #[inline(always)]
    pub(crate) unsafe fn tolower(a0: i32) -> i32 {
        unsafe { mb_tolower(a0) }
    }
    #[inline(always)]
    pub(crate) unsafe fn del_bytes(a0: i32) {
        unsafe { reovim_ops_del_bytes(a0) }
    }
    #[inline(always)]
    pub(crate) unsafe fn char_len(a0: *const u8) -> i32 {
        unsafe { reovim_ops_char_len(a0) }
    }
    #[inline(always)]
    pub(crate) unsafe fn cursor_pos() -> *mut u8 {
        unsafe { get_cursor_pos_ptr() }
    }
    #[inline(always)]
    pub(crate) unsafe fn ve_state() -> u32 {
        unsafe { reovim_ops_ve_state() }
    }
    #[inline(always)]
    pub(crate) unsafe fn gchar_cursor() -> i32 {
        unsafe { super::gchar_cursor() }
    }
    #[inline(always)]
    pub(crate) fn op_regname() -> usize {
        OP_REGNAME
    }
    #[inline(always)]
    pub(crate) fn op_end_adjusted() -> usize {
        OP_END_ADJUSTED
    }
    #[inline(always)]
    pub(crate) fn op_excl_tr_ws() -> usize {
        OP_EXCL_TR_WS
    }
    #[inline(always)]
    pub(crate) fn cap_oap() -> usize {
        CAP_OAP
    }
    #[inline(always)]
    pub(crate) fn cap_nchar() -> usize {
        CAP_NCHAR
    }
    #[inline(always)]
    pub(crate) fn cap_count0() -> usize {
        CAP_COUNT0
    }
    #[inline(always)]
    pub(crate) fn cap_count1() -> usize {
        CAP_COUNT1
    }
    #[inline(always)]
    pub(crate) fn cap_arg() -> usize {
        CAP_ARG
    }
    #[inline(always)]
    pub(crate) fn cap_retval() -> usize {
        CAP_RETVAL
    }
    #[inline(always)]
    pub(crate) fn redo_visual() -> *mut RedoVisual {
        reovim_redo_VIsual.get()
    }
    #[inline(always)]
    pub(crate) fn finish_op() -> *const bool {
        (&raw mut (*super::finish_op())).cast_const()
    }
    #[inline(always)]
    pub(crate) fn visual_select() -> *mut bool {
        (&raw mut crate::startup::globals_retired::VIsual_select).cast::<bool>()
    }
    #[inline(always)]
    pub(crate) fn visual_reselect() -> *mut i32 {
        (&raw mut crate::startup::globals_retired::VIsual_reselect).cast::<i32>()
    }
    #[inline(always)]
    pub(crate) fn resel_visual_mode() -> *mut i32 {
        (&raw mut crate::startup::globals_retired::resel_VIsual_mode).cast::<i32>()
    }
    #[inline(always)]
    pub(crate) fn resel_visual_vcol() -> *mut i32 {
        (&raw mut crate::startup::globals_retired::resel_VIsual_vcol).cast::<i32>()
    }
    #[inline(always)]
    pub(crate) fn resel_visual_line_count() -> *mut i32 {
        (&raw mut crate::startup::globals_retired::resel_VIsual_line_count).cast::<i32>()
    }
    #[inline(always)]
    pub(crate) fn key_typed() -> *const bool {
        (&raw const crate::startup::globals_retired::KeyTyped).cast::<bool>()
    }
    #[inline(always)]
    pub(crate) fn startofline() -> *const i32 {
        (&raw const crate::startup::globals_retired::p_sol).cast::<i32>()
    }
    #[inline(always)]
    pub(crate) fn motion_force() -> *mut i32 {
        &raw mut (*super::motion_force())
    }
    #[inline(always)]
    pub(crate) unsafe fn is_lua_key(a0: i32) -> bool {
        unsafe { reovim_ops_is_lua_key(a0) }
    }
    #[inline(always)]
    pub(crate) unsafe fn prep_redo(a0: i32, a1: i32, a2: i32, a3: i32, a4: i32, a5: i32, a6: i32) {
        unsafe { super::prep_redo(a0, a1, a2, a3, a4, a5, a6) }
    }
    #[inline(always)]
    pub(crate) unsafe fn prep_redo_num2(
        a0: i32,
        a1: i32,
        a2: i32,
        a3: i32,
        a4: i32,
        a5: i32,
        a6: i32,
        a7: i32,
    ) {
        // SAFETY: Caller upholds the enclosing unsafe fn and Neovim runtime invariants.
        unsafe { super::prep_redo_num2(a0, a1, a2, a3, a4, a5, a6, a7) }
    }
    #[inline(always)]
    pub(crate) unsafe fn redo_append_cmd(a0: *mut c_void) {
        unsafe { reovim_ops_redo_append_cmd(a0) }
    }
    #[inline(always)]
    pub(crate) unsafe fn validated_virtcol() -> i32 {
        unsafe { reovim_ops_validated_virtcol() }
    }
    #[inline(always)]
    pub(crate) unsafe fn save_visual_for_gv() {
        unsafe { reovim_ops_save_visual_for_gv() }
    }
    #[inline(always)]
    pub(crate) unsafe fn unadjust_for_sel() -> bool {
        unsafe { super::unadjust_for_sel() }
    }
    #[inline(always)]
    pub(crate) unsafe fn has_folding2(a0: i32, a1: *mut i32, a2: *mut i32) -> bool {
        unsafe { reovim_ops_has_folding2(a0, a1, a2) }
    }
    #[inline(always)]
    pub(crate) unsafe fn invalidate_virtcol() {
        unsafe { reovim_ops_invalidate_virtcol() }
    }
    #[inline(always)]
    pub(crate) unsafe fn check_pos_curwin_buf(a0: *mut Position) {
        unsafe { reovim_ops_check_pos_curwin_buf(a0) }
    }
    #[inline(always)]
    pub(crate) unsafe fn visual_ended() {
        unsafe { reovim_ops_visual_ended() }
    }
    #[inline(always)]
    pub(crate) unsafe fn beep_cancel_redo() {
        unsafe { reovim_ops_beep_cancel_redo() }
    }
    #[inline(always)]
    pub(crate) unsafe fn op_yank(a0: *mut c_void, a1: bool) {
        unsafe { reovim_ops_op_yank(a0, a1) }
    }
    #[inline(always)]
    pub(crate) unsafe fn record_changedtick_i() {
        unsafe { reovim_ops_record_changedtick_i() }
    }
    #[inline(always)]
    pub(crate) unsafe fn filter_redo() {
        unsafe { reovim_ops_filter_redo() }
    }
    #[inline(always)]
    pub(crate) unsafe fn op_reindent_internal(a0: *mut c_void) {
        unsafe { reovim_ops_op_reindent_internal(a0) }
    }
    #[inline(always)]
    pub(crate) unsafe fn has_formatexpr() -> bool {
        unsafe { reovim_ops_has_formatexpr() }
    }
    #[inline(always)]
    pub(crate) unsafe fn op_formatexpr(a0: *mut c_void) {
        unsafe { reovim_ops_op_formatexpr(a0) }
    }
    #[inline(always)]
    pub(crate) unsafe fn op_format(a0: *mut c_void, a1: bool) {
        unsafe { reovim_ops_op_format(a0, a1) }
    }
    #[inline(always)]
    pub(crate) unsafe fn fold_create(a0: *mut Position, a1: *mut Position) {
        unsafe { reovim_ops_fold_create(a0, a1) }
    }
    #[inline(always)]
    pub(crate) unsafe fn fold_range(
        a0: *mut Position,
        a1: *mut Position,
        a2: bool,
        a3: bool,
        a4: bool,
    ) {
        unsafe { reovim_ops_fold_range(a0, a1, a2, a3, a4) }
    }
    #[inline(always)]
    pub(crate) unsafe fn fold_delete(a0: i32, a1: i32, a2: bool, a3: bool) {
        unsafe { reovim_ops_fold_delete(a0, a1, a2, a3) }
    }
    #[inline(always)]
    pub(crate) unsafe fn clearopbeep(a0: *mut c_void) {
        unsafe { reovim_ops_clearopbeep(a0) }
    }
    #[inline(always)]
    pub(crate) unsafe fn clearop(a0: *mut c_void) {
        unsafe { reovim_ops_clearop(a0) }
    }
    #[inline(always)]
    pub(crate) fn op_motion_force() -> usize {
        OP_MOTION_FORCE
    }
    #[inline(always)]
    pub(crate) unsafe fn modifiable() -> bool {
        unsafe { reovim_ops_modifiable() }
    }
    #[inline(always)]
    pub(crate) unsafe fn emsg_modifiable() {
        unsafe { reovim_ops_emsg_modifiable() }
    }
    #[inline(always)]
    pub(crate) unsafe fn apply_visual_select_reg(a0: *mut c_void) {
        unsafe { reovim_ops_apply_visual_select_reg(a0) }
    }
    #[inline(always)]
    pub(crate) unsafe fn inindent(a0: i32) -> bool {
        unsafe { super::inindent(a0) }
    }
    #[inline(always)]
    pub(crate) unsafe fn cpo_has(a0: i32) -> bool {
        unsafe { reovim_ops_cpo_has(a0) }
    }
    #[inline(always)]
    pub(crate) unsafe fn delete_yank(a0: *mut c_void) -> bool {
        unsafe { reovim_ops_delete_yank(a0) }
    }
    #[inline(always)]
    pub(crate) unsafe fn del_lines_undo(a0: i32) {
        unsafe { reovim_ops_del_lines_undo(a0) }
    }
    #[inline(always)]
    pub(crate) unsafe fn beginline_for_change() {
        unsafe { reovim_ops_beginline_for_change() }
    }
    #[inline(always)]
    pub(crate) unsafe fn truncate_line(a0: bool) {
        unsafe { reovim_ops_truncate_line(a0) }
    }
    #[inline(always)]
    pub(crate) unsafe fn u_clearline() {
        unsafe { reovim_ops_u_clearline() }
    }
    #[inline(always)]
    pub(crate) unsafe fn beginline(a0: i32) {
        unsafe { super::beginline(a0) }
    }
    #[inline(always)]
    pub(crate) unsafe fn display_dollar(a0: i32) {
        unsafe { super::display_dollar(a0) }
    }
    #[inline(always)]
    pub(crate) unsafe fn del_bytes_fix(a0: i32, a1: bool, a2: bool) {
        unsafe { reovim_ops_del_bytes_fix(a0, a1, a2) }
    }
    #[inline(always)]
    pub(crate) unsafe fn msgmore(a0: i32) {
        unsafe { super::msgmore(a0) }
    }
    #[inline(always)]
    pub(crate) fn op_empty() -> usize {
        OP_EMPTY
    }
    #[inline(always)]
    pub(crate) fn buf_op_start_orig() -> usize {
        BUF_OP_START_ORIG
    }
    #[inline(always)]
    pub(crate) fn insstart() -> *const Position {
        (&raw const crate::startup::globals_retired::Insstart).cast::<Position>()
    }
    #[inline(always)]
    pub(crate) unsafe fn char2cells(a0: i32) -> i32 {
        unsafe { utf_char2cells(a0) }
    }
    #[inline(always)]
    pub(crate) unsafe fn char2len(a0: i32) -> i32 {
        utf_char2len(a0)
    }
    #[inline(always)]
    pub(crate) unsafe fn char2bytes(a0: i32, a1: *mut u8) -> i32 {
        unsafe { utf_char2bytes(a0, a1) }
    }
    #[inline(always)]
    pub(crate) unsafe fn ml_append(a0: i32, a1: *mut u8, a2: i32) {
        unsafe { reovim_ops_ml_append(a0, a1, a2) }
    }
    #[inline(always)]
    pub(crate) unsafe fn appended_lines_mark(a0: i32, a1: i32) {
        unsafe { super::appended_lines_mark(a0, a1) }
    }
    #[inline(always)]
    pub(crate) unsafe fn extmark_splice(
        a0: i32,
        a1: i32,
        a2: i32,
        a3: i32,
        a4: i64,
        a5: i32,
        a6: i32,
        a7: i64,
    ) {
        unsafe { reovim_ops_extmark_splice(a0, a1, a2, a3, a4, a5, a6, a7) }
    }
    #[inline(always)]
    pub(crate) unsafe fn getviscol() -> i32 {
        unsafe { super::getviscol() }
    }
    #[inline(always)]
    pub(crate) unsafe fn getviscol2(a0: i32, a1: i32) -> i32 {
        unsafe { super::getviscol2(a0, a1) }
    }
    #[inline(always)]
    pub(crate) unsafe fn coladvance_force(a0: i32) -> i32 {
        unsafe { super::coladvance_force(a0) }
    }
    #[inline(always)]
    pub(crate) unsafe fn update_screen() {
        unsafe { reovim_ops_update_screen() }
    }
    #[inline(always)]
    pub(crate) unsafe fn coladvance_force_ve_all(a0: i32) {
        unsafe { reovim_ops_coladvance_force_ve_all(a0) }
    }
    #[inline(always)]
    pub(crate) unsafe fn whitecols_curline() -> i32 {
        unsafe { reovim_ops_whitecols_curline() }
    }
    #[inline(always)]
    pub(crate) unsafe fn edit_count(a0: i32) {
        unsafe { reovim_ops_edit_count(a0) }
    }
    #[inline(always)]
    pub(crate) fn visual() -> *mut Position {
        (&raw mut crate::startup::globals_retired::VIsual).cast::<Position>()
    }
    #[inline(always)]
    pub(crate) unsafe fn msg_no_lines() {
        unsafe { reovim_ops_msg_no_lines() }
    }
    #[inline(always)]
    pub(crate) unsafe fn fileformat_dos() -> bool {
        unsafe { reovim_ops_fileformat_dos() }
    }
    #[inline(always)]
    pub(crate) unsafe fn getvcols_no_showbreak(
        a0: *mut Position,
        a1: *mut Position,
        a2: *mut i32,
        a3: *mut i32,
    ) {
        unsafe { reovim_ops_getvcols_no_showbreak(a0, a1, a2, a3) }
    }
    #[inline(always)]
    pub(crate) unsafe fn os_breakcheck() {
        unsafe { super::os_breakcheck() }
    }
    #[inline(always)]
    pub(crate) unsafe fn block_prep_virtual(a0: *mut c_void, a1: *mut BlockDef, a2: i32) {
        unsafe { reovim_ops_block_prep_virtual(a0, a1, a2) }
    }
    #[inline(always)]
    pub(crate) unsafe fn buf_no_eol() -> bool {
        unsafe { reovim_ops_buf_no_eol() }
    }
    #[inline(always)]
    pub(crate) unsafe fn bomb_size() -> i32 {
        unsafe { reovim_ops_bomb_size() }
    }
    #[inline(always)]
    pub(crate) unsafe fn pos_info_message(
        a0: bool,
        a1: i32,
        a2: *mut Position,
        a3: *mut Position,
        a4: *mut c_void,
        a5: i32,
        a6: *const i64,
    ) {
        unsafe { reovim_ops_pos_info_message(a0, a1, a2, a3, a4, a5, a6) }
    }
    #[inline(always)]
    pub(crate) unsafe fn pos_info_dict(a0: *mut c_void, a1: bool, a2: *const i64) {
        unsafe { reovim_ops_pos_info_dict(a0, a1, a2) }
    }
    #[inline(always)]
    pub(crate) fn win_buffer() -> usize {
        WIN_BUFFER
    }
    #[inline(always)]
    pub(crate) fn joinspaces() -> *const i32 {
        (&raw const crate::startup::globals_retired::p_js).cast::<i32>()
    }
    #[inline(always)]
    pub(crate) fn splice_pending_count() -> *mut i32 {
        (&raw mut crate::startup::globals_retired::curbuf_splice_pending).cast::<i32>()
    }
    #[inline(always)]
    pub(crate) unsafe fn has_format_option(a0: i32) -> bool {
        unsafe { super::has_format_option(a0) }
    }
    #[inline(always)]
    pub(crate) unsafe fn ptr2char(a0: *const u8) -> i32 {
        unsafe { utf_ptr2char(a0) }
    }
    #[inline(always)]
    pub(crate) unsafe fn eat_space(a0: i32) -> bool {
        utf_eat_space(a0)
    }
    #[inline(always)]
    pub(crate) unsafe fn join_splice(a0: i32, a1: i32, a2: i32, a3: i32) {
        unsafe { reovim_ops_join_splice(a0, a1, a2, a3) }
    }
    #[inline(always)]
    pub(crate) unsafe fn line_breakcheck() {
        unsafe { super::line_breakcheck() }
    }
    #[inline(always)]
    pub(crate) unsafe fn ml_replace_len(a0: i32, a1: *mut u8, a2: usize) {
        unsafe { reovim_ops_ml_replace_len(a0, a1, a2) }
    }
    #[inline(always)]
    pub(crate) unsafe fn del_lines(a0: i32) {
        unsafe { reovim_ops_del_lines(a0) }
    }
    #[inline(always)]
    pub(crate) unsafe fn clear_deleted_bytes2() {
        unsafe { reovim_ops_clear_deleted_bytes2() }
    }
    #[inline(always)]
    pub(crate) unsafe fn cpo_joincol() -> bool {
        unsafe { reovim_ops_cpo_joincol() }
    }
    #[inline(always)]
    pub(crate) unsafe fn check_cursor_col() {
        unsafe { reovim_ops_check_cursor_col() }
    }
    #[inline(always)]
    pub(crate) fn buf_nf() -> usize {
        BUF_P_NF
    }
    #[inline(always)]
    pub(crate) unsafe fn virtual_active() -> bool {
        unsafe { reovim_ops_virtual_active() }
    }
    #[inline(always)]
    pub(crate) unsafe fn beep_flush() {
        unsafe { super::beep_flush() }
    }
    #[inline(always)]
    pub(crate) unsafe fn del_char() {
        unsafe { reovim_ops_del_char() }
    }
    #[inline(always)]
    pub(crate) unsafe fn visual_curswant_maxcol() -> bool {
        unsafe { reovim_ops_visual_curswant_maxcol() }
    }
    #[inline(always)]
    pub(crate) unsafe fn str2nr(
        a0: *const u8,
        a1: *mut i32,
        a2: *mut i32,
        a3: bool,
        a4: bool,
        a5: bool,
        a6: *mut u64,
        a7: i32,
        a8: *mut bool,
    ) {
        unsafe { reovim_ops_str2nr(a0, a1, a2, a3, a4, a5, a6, a7, a8) }
    }
    #[inline(always)]
    pub(crate) unsafe fn alpha_upper(a0: i32) -> i32 {
        unsafe { reovim_ops_alpha_upper(a0) }
    }
    #[inline(always)]
    pub(crate) unsafe fn ins_str(a0: *mut u8, a1: usize) {
        unsafe { super::ins_str(a0, a1) }
    }
    #[inline(always)]
    pub(crate) unsafe fn set_curswant() {
        unsafe { reovim_ops_set_curswant() }
    }
    #[inline(always)]
    pub(crate) fn disable_fold_update() -> *mut i32 {
        &raw mut (*super::disable_fold_update())
    }
    #[inline(always)]
    pub(crate) fn visual_active() -> *mut bool {
        (&raw mut crate::startup::globals_retired::VIsual_active).cast::<bool>()
    }
    #[inline(always)]
    pub(crate) unsafe fn set_can_si() {
        unsafe { reovim_ops_set_can_si() }
    }
    #[inline(always)]
    pub(crate) unsafe fn buf_empty() -> bool {
        unsafe { reovim_ops_buf_empty() }
    }
    #[inline(always)]
    pub(crate) unsafe fn u_save_cursor() -> i32 {
        unsafe { super::u_save_cursor() }
    }
    #[inline(always)]
    pub(crate) unsafe fn op_delete(a0: *mut c_void) -> i32 {
        unsafe { reovim_ops_op_delete(a0) }
    }
    #[inline(always)]
    pub(crate) unsafe fn inc_cursor() -> i32 {
        unsafe { super::inc_cursor() }
    }
    #[inline(always)]
    pub(crate) unsafe fn coladvance_force_viscol() {
        unsafe { reovim_ops_coladvance_force_viscol() }
    }
    #[inline(always)]
    pub(crate) unsafe fn whitecols(a0: *const u8) -> i32 {
        unsafe { reovim_ops_whitecols(a0) }
    }
    #[inline(always)]
    pub(crate) unsafe fn fix_indent() {
        unsafe { super::fix_indent() }
    }
    #[inline(always)]
    pub(crate) unsafe fn edit_insert() -> i32 {
        unsafe { reovim_ops_edit_insert() }
    }
    #[inline(always)]
    pub(crate) unsafe fn got_int() -> bool {
        unsafe { reovim_ops_got_int() }
    }
    #[inline(always)]
    pub(crate) unsafe fn getvpos(a0: *mut Position, a1: i32) {
        unsafe { reovim_ops_getvpos(a0, a1) }
    }
    #[inline(always)]
    pub(crate) unsafe fn check_cursor() {
        unsafe { reovim_ops_check_cursor() }
    }
    #[inline(always)]
    pub(crate) unsafe fn xfree(a0: *mut c_void) {
        unsafe { super::xfree(a0) }
    }
    #[inline(always)]
    pub(crate) unsafe fn auto_format() {
        unsafe { reovim_ops_auto_format() }
    }
    #[inline(always)]
    pub(crate) unsafe fn do_addsub(a0: i32, a1: *mut Position, a2: i32, a3: i32) -> bool {
        unsafe { super::do_addsub(a0, a1, a2, a3) }
    }
    #[inline(always)]
    pub(crate) unsafe fn addsub_message(a0: i64) {
        unsafe { reovim_ops_addsub_message(a0) }
    }
    #[inline(always)]
    pub(crate) unsafe fn block_scan_start(
        a0: i32,
        a1: *mut u8,
        a2: i32,
        a3: *mut BlockDef,
        a4: *mut i32,
        a5: *mut *mut u8,
    ) -> *mut u8 {
        unsafe { reovim_ops_block_scan_start(a0, a1, a2, a3, a4, a5) }
    }
    #[inline(always)]
    pub(crate) unsafe fn block_scan_end(
        a0: i32,
        a1: *mut u8,
        a2: *mut u8,
        a3: i32,
        a4: *mut i32,
        a5: *mut i32,
        a6: *mut *mut u8,
    ) -> *mut u8 {
        unsafe { reovim_ops_block_scan_end(a0, a1, a2, a3, a4, a5, a6) }
    }
    #[inline(always)]
    pub(crate) fn operatorfunc() -> *const *const u8 {
        (&raw const crate::startup::globals_retired::p_opfunc).cast::<*const u8>()
    }
    #[inline(always)]
    pub(crate) unsafe fn emsg_opfunc_empty() {
        unsafe { reovim_ops_emsg_opfunc_empty() }
    }
    #[inline(always)]
    pub(crate) unsafe fn decl(a0: *mut Position) -> i32 {
        unsafe { super::decl(a0) }
    }
    #[inline(always)]
    pub(crate) unsafe fn opfunc_call(a0: i32) {
        unsafe { reovim_ops_opfunc_call(a0) }
    }
    #[inline(always)]
    pub(crate) fn win_view_width() -> usize {
        WIN_VIEW_WIDTH
    }
    #[inline(always)]
    pub(crate) fn win_curswant() -> usize {
        WIN_CURSWANT
    }
    #[inline(always)]
    pub(crate) fn visual_mode() -> *mut i32 {
        (&raw mut crate::startup::globals_retired::VIsual_mode).cast::<i32>()
    }
    #[inline(always)]
    pub(crate) fn redo_visual_busy() -> *mut bool {
        (&raw mut crate::startup::globals_retired::redo_VIsual_busy).cast::<bool>()
    }
    #[inline(always)]
    pub(crate) fn selection() -> *const *const u8 {
        (&raw const crate::startup::globals_retired::p_sel).cast::<*const u8>()
    }
    #[inline(always)]
    pub(crate) unsafe fn mb_adjustpos(a0: *mut Position) {
        unsafe { reovim_ops_mb_adjustpos(a0) }
    }
    #[inline(always)]
    pub(crate) unsafe fn vvcol(a0: *mut Position, a1: *mut i32, a2: *mut i32) {
        unsafe { reovim_ops_vvcol(a0, a1, a2) }
    }
    #[inline(always)]
    pub(crate) unsafe fn coladvance(a0: i32) {
        unsafe { reovim_ops_coladvance(a0) }
    }
    #[inline(always)]
    pub(crate) fn buf_fp() -> usize {
        BUF_P_FP
    }
    #[inline(always)]
    pub(crate) fn formatprg() -> *const *const u8 {
        (&raw const crate::startup::globals_retired::p_fp).cast::<*const u8>()
    }
    #[inline(always)]
    pub(crate) unsafe fn stuffchar(a0: i32) {
        unsafe { stuffcharReadbuff(a0) }
    }
    #[inline(always)]
    pub(crate) unsafe fn stuff(a0: *const u8) {
        unsafe { stuffReadbuff(a0) }
    }
    #[inline(always)]
    pub(crate) unsafe fn stuffnum(a0: i32) {
        unsafe { reovim_ops_stuffnum(a0) }
    }
    #[inline(always)]
    pub(crate) unsafe fn has_folding(a0: i32, a1: *mut i32) -> bool {
        unsafe { reovim_ops_has_folding(a0, a1) }
    }
    #[inline(always)]
    pub(crate) unsafe fn equalprg() -> *const u8 {
        unsafe { reovim_ops_equalprg() }
    }
    #[inline(always)]
    pub(crate) unsafe fn last_leader_offset(a0: *mut u8, a1: *mut *mut u8) -> i32 {
        unsafe { get_last_leader_offset(a0, a1) }
    }
    #[inline(always)]
    pub(crate) unsafe fn leader_len(a0: *mut u8, a1: *mut *mut u8, a2: bool) -> i32 {
        unsafe { reovim_ops_leader_len(a0, a1, a2) }
    }
    #[inline(always)]
    pub(crate) fn win_lbr() -> usize {
        WIN_P_LBR
    }
    #[inline(always)]
    pub(crate) fn cap_cmdchar() -> usize {
        CAP_CMDCHAR
    }
    #[inline(always)]
    pub(crate) fn buf_lines() -> usize {
        BUF_ML_LINE_COUNT
    }
    #[inline(always)]
    pub(crate) fn op_size() -> usize {
        OP_SIZE
    }
    #[inline(always)]
    pub(crate) fn e_invarg() -> *const u8 {
        &raw const (*super::e_invarg())
    }
    #[inline(always)]
    pub(crate) fn virtual_op() -> *mut i32 {
        &raw mut (*super::virtual_op())
    }
    #[inline(always)]
    pub(crate) unsafe fn invalidate_cursor_cols() {
        unsafe { reovim_ops_invalidate_cursor_cols() }
    }
    #[inline(always)]
    pub(crate) unsafe fn is_command_key(a0: i32) -> bool {
        unsafe { reovim_ops_is_command_key(a0) }
    }
    #[inline(always)]
    pub(crate) unsafe fn opfunc_set() -> bool {
        unsafe { reovim_ops_opfunc_set() }
    }
    #[inline(always)]
    pub(crate) unsafe fn opfunc_free() {
        unsafe { reovim_ops_opfunc_free() }
    }
    #[inline(always)]
    pub(crate) unsafe fn opfunc_set_ref(a0: i32) -> bool {
        unsafe { reovim_ops_opfunc_set_ref(a0) }
    }
    #[inline(always)]
    pub(crate) unsafe fn buf_line_len(a0: *mut c_void, a1: i32) -> i32 {
        unsafe { reovim_ops_buf_line_len(a0, a1) }
    }
    #[inline(always)]
    pub(crate) unsafe fn vcol_range(a0: *mut Position, a1: *mut i32, a2: *mut i32) {
        unsafe { reovim_ops_vcol_range(a0, a1, a2) }
    }
    #[inline(always)]
    pub(crate) unsafe fn cursor_vcol_width() -> i32 {
        unsafe { reovim_ops_cursor_vcol_width() }
    }
    #[inline(always)]
    pub(crate) unsafe fn change_indent_set(a0: i32, a1: i32) {
        unsafe { reovim_ops_change_indent_set(a0, a1) }
    }
    #[inline(always)]
    pub(crate) unsafe fn set_indent(a0: i32, a1: bool) {
        unsafe { reovim_ops_set_indent(a0, a1) }
    }
}

// All 27 non-static C entry points of `ops.c`.

/// # Safety
/// Arguments satisfy the C `ops.c` contract.
pub unsafe extern "C-unwind" fn get_op_type(char1: i32, char2: i32) -> i32 {
    unsafe { reovim_get_op_type(char1, char2) }
}

/// # Safety
/// Arguments satisfy the C `ops.c` contract.
pub unsafe extern "C-unwind" fn op_on_lines(op: i32) -> i32 {
    unsafe { reovim_op_on_lines(op) }
}

/// # Safety
/// Arguments satisfy the C `ops.c` contract.
pub unsafe extern "C-unwind" fn op_is_change(op: i32) -> i32 {
    unsafe { reovim_op_is_change(op) }
}

/// # Safety
/// Arguments satisfy the C `ops.c` contract.
pub unsafe extern "C-unwind" fn get_op_char(optype: i32) -> i32 {
    unsafe { reovim_get_op_char(optype) }
}

/// # Safety
/// Arguments satisfy the C `ops.c` contract.
pub unsafe extern "C-unwind" fn get_extra_op_char(optype: i32) -> i32 {
    unsafe { reovim_get_extra_op_char(optype) }
}

/// # Safety
/// Arguments satisfy the C `ops.c` contract.
pub unsafe extern "C-unwind" fn op_shift(oap: *mut c_void, curs_top: bool, amount: i32) {
    unsafe { reovim_op_shift(oap, curs_top, amount) };
}

/// # Safety
/// Arguments satisfy the C `ops.c` contract.
pub unsafe extern "C-unwind" fn shift_line(
    left: bool,
    round: bool,
    amount: i32,
    call_changed_bytes: i32,
) {
    // SAFETY: Caller upholds the enclosing unsafe fn and Neovim runtime invariants.
    unsafe { reovim_shift_line(left, round, amount, call_changed_bytes) };
}

/// # Safety
/// Arguments satisfy the C `ops.c` contract.
pub unsafe extern "C-unwind" fn op_delete(oap: *mut c_void) -> i32 {
    unsafe { reovim_op_delete(oap) }
}

/// # Safety
/// Arguments satisfy the C `ops.c` contract.
pub unsafe extern "C-unwind" fn op_tilde(oap: *mut c_void) {
    unsafe { reovim_op_tilde(oap) };
}

/// # Safety
/// Arguments satisfy the C `ops.c` contract.
pub unsafe extern "C-unwind" fn swapchar(op_type: i32, pos: *mut Position) -> bool {
    unsafe { reovim_swapchar(op_type, pos) }
}

/// # Safety
/// Arguments satisfy the C `ops.c` contract.
pub unsafe extern "C-unwind" fn op_insert(oap: *mut c_void, count1: i32) {
    unsafe { reovim_op_insert(oap, count1) };
}

/// # Safety
/// Arguments satisfy the C `ops.c` contract.
pub unsafe extern "C-unwind" fn op_change(oap: *mut c_void) -> i32 {
    unsafe { reovim_op_change(oap) }
}

/// # Safety
/// Arguments satisfy the C `ops.c` contract.
pub unsafe extern "C-unwind" fn adjust_cursor_eol() {
    unsafe { reovim_adjust_cursor_eol() };
}

/// # Safety
/// Arguments satisfy the C `ops.c` contract.
pub unsafe extern "C-unwind" fn skip_comment(
    line: *mut u8,
    process: bool,
    include_space: bool,
    is_comment: *mut bool,
) -> *mut u8 {
    // SAFETY: Caller upholds the enclosing unsafe fn and Neovim runtime invariants.
    unsafe { reovim_skip_comment(line, process, include_space, is_comment) }
}

/// # Safety
/// Arguments satisfy the C `ops.c` contract.
pub unsafe extern "C-unwind" fn do_join(
    count: usize,
    insert_space: bool,
    save_undo: bool,
    use_formatoptions: bool,
    setmark: bool,
) -> i32 {
    // SAFETY: Caller upholds the enclosing unsafe fn and Neovim runtime invariants.
    unsafe { reovim_do_join(count, insert_space, save_undo, use_formatoptions, setmark) }
}

/// # Safety
/// Arguments satisfy the C `ops.c` contract.
pub unsafe extern "C-unwind" fn reset_lbr() -> bool {
    unsafe { reovim_reset_lbr() }
}

/// # Safety
/// Arguments satisfy the C `ops.c` contract.
pub unsafe extern "C-unwind" fn restore_lbr(lbr_saved: bool) {
    unsafe { reovim_restore_lbr(lbr_saved) };
}

/// # Safety
/// Arguments satisfy the C `ops.c` contract.
pub unsafe extern "C-unwind" fn block_prep(
    oap: *mut c_void,
    bdp: *mut BlockDef,
    lnum: i32,
    is_del: bool,
) {
    unsafe { reovim_block_prep(oap, bdp, lnum, is_del) };
}

/// # Safety
/// Arguments satisfy the C `ops.c` contract.
pub unsafe extern "C-unwind" fn charwise_block_prep(
    start: Position,
    end: Position,
    bdp: *mut BlockDef,
    lnum: i32,
    inclusive: bool,
) {
    // SAFETY: Caller upholds the enclosing unsafe fn and Neovim runtime invariants.
    unsafe { reovim_charwise_block_prep(start, end, bdp, lnum, inclusive) };
}

/// # Safety
/// Arguments satisfy the C `ops.c` contract.
pub unsafe extern "C-unwind" fn op_addsub(oap: *mut c_void, prenum1: i32, g_cmd: bool) {
    unsafe { reovim_op_addsub(oap, prenum1, g_cmd) };
}

/// # Safety
/// Arguments satisfy the C `ops.c` contract.
pub unsafe extern "C-unwind" fn do_addsub(
    op_type: i32,
    pos: *mut Position,
    length: i32,
    prenum1: i32,
) -> bool {
    unsafe { reovim_do_addsub(op_type, pos, length, prenum1) }
}

/// # Safety
/// Arguments satisfy the C `ops.c` contract.
pub unsafe extern "C-unwind" fn clear_oparg(oap: *mut c_void) {
    unsafe { reovim_clear_oparg(oap) };
}

/// # Safety
/// Arguments satisfy the C `ops.c` contract.
pub unsafe extern "C-unwind" fn cursor_pos_info(dict: *mut c_void) {
    unsafe { reovim_cursor_pos_info(dict) };
}

/// # Safety
/// Arguments satisfy the C `ops.c` contract.
pub unsafe extern "C" fn did_set_operatorfunc(args: *mut OptionSet) -> *const u8 {
    unsafe { reovim_did_set_operatorfunc(args.cast()) }
}

/// # Safety
/// Arguments satisfy the C `ops.c` contract.
pub unsafe extern "C-unwind" fn set_ref_in_opfunc(copy_id: i32) -> bool {
    unsafe { reovim_set_ref_in_opfunc(copy_id) }
}

/// # Safety
/// Arguments satisfy the C `ops.c` contract.
pub unsafe extern "C-unwind" fn do_pending_operator(
    cap: *mut c_void,
    old_col: i32,
    gui_yank: bool,
) {
    unsafe { reovim_do_pending_operator(cap, old_col, gui_yank) };
}

/// # Safety
/// Arguments satisfy the C `ops.c` contract.
pub unsafe extern "C-unwind" fn get_region_bytecount(
    buf: *mut c_void,
    start_lnum: i32,
    end_lnum: i32,
    start_col: i32,
    end_col: i32,
) -> i64 {
    // SAFETY: Caller upholds the enclosing unsafe fn and Neovim runtime invariants.
    unsafe { reovim_get_region_bytecount(buf, start_lnum, end_lnum, start_col, end_col) }
}
