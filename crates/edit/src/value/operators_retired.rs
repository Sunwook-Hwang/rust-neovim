//! Retired `ops.c` (`REOVIM_RUST_CORE`): all 27 non-static C entry points,
//! `reovim_ops_host`, and the file-scope statics and static callbacks previously owned by `ops.c`.
#![allow(
    non_upper_case_globals,
    non_snake_case,
    clippy::missing_safety_doc,
    clippy::too_many_arguments
)]

use super::{BlockDef, reovim_did_set_operatorfunc};
use crate::cursor::mouse::control::Command;
use crate::input::buffer::OperatorArguments;
use crate::options::OptionSet;
use crate::value::{Callback, CallbackPayload, mbyte::Position};
use core::{
    cell::UnsafeCell,
    ffi::{CStr, c_void},
    mem::size_of,
    ptr,
};
use reovim_state::typed_refs::{BufferTag, FieldOffset, buf, win};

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

impl Default for Typval {
    fn default() -> Self {
        Self {
            v_type: VAR_UNKNOWN,
            v_lock: 0,
            vval: TypvalPayload { _raw: 0 },
        }
    }
}

use crate::upcalls_l4_display::reovim_upcall_l4d_em_splice_cols as extmark_splice_cols;

#[inline]
pub(super) fn finish_op() -> *mut bool {
    crate::startup::globals_retired::finish_op.get().cast()
}
#[inline]
fn e_invarg() -> *const u8 {
    (&raw const crate::startup::globals_retired::e_invarg).cast()
}
#[inline]
pub(super) fn virtual_op() -> *mut i32 {
    crate::startup::globals_retired::virtual_op.get().cast()
}
#[inline]
pub(super) fn got_int() -> *mut bool {
    crate::startup::globals_retired::got_int.get().cast()
}
use crate::cursor::mouse::retired::entry_setmouse as setmouse;
use crate::cursor::plines::retired::entry_charsize_fast as charsize_fast;
use crate::cursor::plines::retired::entry_charsize_regular as charsize_regular;
use crate::cursor::plines::retired::entry_getvcol as getvcol;
use crate::cursor::plines::retired::entry_getvcols as getvcols;
use crate::cursor::plines::retired::entry_linetabsize_col as linetabsize_col;
use crate::cursor::retired::entry_check_cursor as check_cursor;
use crate::cursor::retired::entry_check_cursor_col as check_cursor_col;
use crate::cursor::retired::entry_check_pos as check_pos;
use crate::cursor::retired::entry_coladvance as coladvance;
pub(crate) use crate::cursor::retired::entry_coladvance_force as coladvance_force;
pub(crate) use crate::cursor::retired::entry_dec_cursor as dec_cursor;
pub(crate) use crate::cursor::retired::entry_gchar_cursor as gchar_cursor;
pub(crate) use crate::cursor::retired::entry_get_cursor_line_len as get_cursor_line_len;
pub(crate) use crate::cursor::retired::entry_get_cursor_line_ptr as get_cursor_line_ptr;
pub(crate) use crate::cursor::retired::entry_get_cursor_pos_ptr as get_cursor_pos_ptr;
pub(crate) use crate::cursor::retired::entry_getviscol as getviscol;
pub(crate) use crate::cursor::retired::entry_getviscol2 as getviscol2;
use crate::cursor::retired::entry_getvpos as getvpos;
pub(crate) use crate::cursor::retired::entry_inc_cursor as inc_cursor;
use crate::fold::retired::entry_deleteFold as deleteFold;
use crate::fold::retired::entry_foldCreate as foldCreate;
pub(crate) use crate::fold::retired::entry_foldOpenCursor as foldOpenCursor;
use crate::fold::retired::entry_hasFolding as hasFolding;
use crate::fold::retired::entry_opFoldRange as opFoldRange;
pub(crate) use crate::foundations::memory_retired::xfree;
use crate::foundations::memory_retired::xmalloc;
use crate::input::buffer::retired::AppendToRedobuff;
use crate::input::buffer::retired::AppendToRedobuffLit;
use crate::input::buffer::retired::AppendToRedobuffSpec;
use crate::input::buffer::retired::CancelRedo;
pub(crate) use crate::input::buffer::retired::beep_flush;
pub(crate) use crate::input::buffer::retired::stuffReadbuff;
pub(crate) use crate::input::buffer::retired::stuffcharReadbuff;
pub(crate) use crate::input::buffer::retired::stuffnumReadbuff;
use crate::input::clipboard::set_clipboard;
pub(crate) use crate::input::edit::retired::entry_beginline as beginline;
pub(crate) use crate::input::edit::retired::entry_display_dollar as display_dollar;
use crate::input::edit::retired::entry_edit as edit;
pub(crate) use crate::input::os::retired::line_breakcheck;
pub(crate) use crate::input::os::retired::os_breakcheck;
use crate::input::register::retired::entry_do_autocmd_textyankpost as do_autocmd_textyankpost;
use crate::input::register::retired::entry_get_y_register as get_y_register;
use crate::input::register::retired::entry_get_yank_register as get_yank_register;
use crate::input::register::retired::entry_op_yank as op_yank;
use crate::input::register::retired::entry_op_yank_reg as op_yank_reg;
use crate::input::register::retired::entry_shift_delete_registers as shift_delete_registers;
use crate::input::register::retired::entry_valid_yank_reg as valid_yank_reg;
use crate::message::retired::msg::emsg;
pub(crate) use crate::message::retired::msg::internal_error;
use crate::message::retired::msg::msg;
use crate::message::retired::msg::msg_keep;
use crate::message::retired::msg::msg_start;
pub(crate) use crate::message::retired::msg::msgmore;
pub(crate) use crate::options::option_retired::c_get_equalprg as get_equalprg;
use crate::options::option_retired::c_get_fileformat as get_fileformat;
use crate::options::option_retired::c_option_set_callback_func as option_set_callback_func;
pub(crate) use crate::storage::change::retired::appended_lines_mark;
pub(crate) use crate::storage::change::retired::changed_bytes;
use crate::storage::change::retired::changed_lines;
use crate::storage::change::retired::del_bytes;
use crate::storage::change::retired::del_char;
use crate::storage::change::retired::del_lines;
pub(crate) use crate::storage::change::retired::get_last_leader_offset;
use crate::storage::change::retired::get_leader_len;
pub(crate) use crate::storage::change::retired::ins_char;
pub(crate) use crate::storage::change::retired::ins_str;
use crate::storage::change::retired::truncate_line;
pub(crate) use crate::storage::memline::native::dec;
pub(crate) use crate::storage::memline::native::decl;
pub(crate) use crate::storage::memline::native::gchar_pos;
pub(crate) use crate::storage::memline::native::inc;
use crate::storage::memline::native::ml_append;
pub(crate) use crate::storage::memline::native::ml_get;
pub(crate) use crate::storage::memline::native::ml_get_buf_len;
use crate::storage::memline::native::ml_get_buf_mut;
pub(crate) use crate::storage::memline::native::ml_get_len;
pub(crate) use crate::storage::memline::native::ml_get_pos;
pub(crate) use crate::storage::memline::native::ml_get_pos_len;
use crate::storage::memline::native::ml_replace;
use crate::storage::memline::native::ml_replace_len;
use crate::storage::undo::retired::entry_u_clearline as u_clearline;
pub(crate) use crate::storage::undo::retired::entry_u_save as u_save;
pub(crate) use crate::storage::undo::retired::entry_u_save_cursor as u_save_cursor;
use crate::upcalls_l4_display::reovim_upcall_l4d_em_splice as extmark_splice;
use crate::upcalls_l6_screen::reovim_upcall_l6s_redraw_curbuf_later as redraw_curbuf_later;
pub(crate) use crate::upcalls_l6_screen::reovim_upcall_l6s_update_screen as update_screen;
use crate::upcalls_l6_ui::reovim_upcall_l6u_vim_beep as vim_beep;
use crate::value::cindent::retired::get_c_indent_c as get_c_indent;
use crate::value::expression::entry_callback_free as callback_free;
use crate::value::expression::evaluator::retired::callback_call;
use crate::value::expression::evaluator::retired::set_ref_in_callback;
use crate::value::expression::text::retired::entry_getwhitecols as getwhitecols;
use crate::value::expression::text::retired::entry_getwhitecols_curline as getwhitecols_curline;
use crate::value::expression::text::retired::entry_vim_str2nr as vim_str2nr;
use crate::value::indent::retired::entry_change_indent as change_indent;
pub(crate) use crate::value::indent::retired::entry_fix_indent as fix_indent;
use crate::value::indent::retired::entry_get_expr_indent as get_expr_indent;
pub(crate) use crate::value::indent::retired::entry_get_indent as get_indent;
use crate::value::indent::retired::entry_get_lisp_indent as get_lisp_indent;
use crate::value::indent::retired::entry_get_sw_value_indent as get_sw_value_indent;
pub(crate) use crate::value::indent::retired::entry_inindent as inindent;
use crate::value::indent::retired::entry_may_do_si as may_do_si;
use crate::value::indent::retired::entry_op_reindent as op_reindent;
pub(crate) use crate::value::indent::retired::entry_preprocs_left as preprocs_left;
use crate::value::indent::retired::entry_set_indent as set_indent;
pub(crate) use crate::value::indent::retired::entry_tabstop_fromto as tabstop_fromto;
use crate::value::indent::retired::entry_use_indentexpr_for_lisp as use_indentexpr_for_lisp;
pub(crate) use crate::value::mbyte::retired::bomb_size;
pub(crate) use crate::value::mbyte::retired::mb_islower;
pub(crate) use crate::value::mbyte::retired::mb_isupper;
pub(crate) use crate::value::mbyte::retired::mb_tolower;
pub(crate) use crate::value::mbyte::retired::mb_toupper;
pub(crate) use crate::value::mbyte::retired::utf_char2bytes;
pub(crate) use crate::value::mbyte::retired::utf_char2cells;
use crate::value::mbyte::retired::utf_char2len;
use crate::value::mbyte::retired::utf_eat_space;
pub(crate) use crate::value::mbyte::retired::utf_head_off;
pub(crate) use crate::value::mbyte::retired::utf_ptr2char;
pub(crate) use crate::value::mbyte::retired::utf_ptr2len;
pub(crate) use crate::value::mbyte::retired::utfc_ptr2len;
pub(crate) use crate::value::normal_mode::retired::entry_clearop as clearop;
pub(crate) use crate::value::normal_mode::retired::entry_clearopbeep as clearopbeep;
use crate::value::normal_mode::retired::entry_may_clear_cmdline as may_clear_cmdline;
pub(crate) use crate::value::normal_mode::retired::entry_prep_redo as prep_redo;
pub(crate) use crate::value::normal_mode::retired::entry_prep_redo_num2 as prep_redo_num2;
use crate::value::normal_mode::retired::entry_restore_visual_mode as restore_visual_mode;
pub(crate) use crate::value::normal_mode::retired::entry_unadjust_for_sel as unadjust_for_sel;
use crate::value::textformat::retired::entry_auto_format as auto_format;
pub(crate) use crate::value::textformat::retired::entry_has_format_option as has_format_option;
pub(crate) use crate::value::textformat::retired::entry_op_format as op_format;
pub(crate) use crate::value::textformat::retired::entry_op_formatexpr as op_formatexpr;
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
const BUF_VISUAL_POS: FieldOffset<BufferTag, Position> = FieldOffset::new(1424);
const BUF_VISUAL_MODE_FIELD: FieldOffset<BufferTag, i32> = FieldOffset::new(BUF_VISUAL_MODE);
const BUF_VISUAL_MODE_EVAL_FIELD: FieldOffset<BufferTag, i32> =
    FieldOffset::new(BUF_VISUAL_MODE_EVAL);
const _: () = assert!(BUF_VISUAL_POS.offset() == buf::VISUAL.offset());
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
fn ascii_iswhite(c: i32) -> bool {
    c == b' ' as i32 || c == b'\t' as i32
}

#[inline]
fn win_charsize(cstype: bool, vcol: i32, p: &CStr, chr: i32, csarg: &mut CharsizeArg) -> CharSize {
    // SAFETY: `p` is NUL-terminated and `csarg` is a valid mutable `CharsizeArg`.
    unsafe {
        if cstype {
            charsize_fast(csarg, p.as_ptr().cast(), vcol, chr)
        } else {
            charsize_regular(csarg, p.as_ptr().cast(), vcol, chr)
        }
    }
}

/// Pure Safe Rust initial grapheme-cluster `StrCharInfo` decoder over a NUL-terminated line slice.
fn decode_cstr_char_info(bytes: &[u8], ptr: *mut u8) -> StrCharInfo {
    const CORRECTIONS: [u32; 7] = [
        1 << 31,
        1 << 31,
        (0x80u32 + (0xc0 << 6)).wrapping_neg(),
        (0x80u32 + (0x80 << 6) + (0xe0 << 12)).wrapping_neg(),
        (0x80u32 + (0x80 << 6) + (0x80 << 12) + (0xf0 << 18)).wrapping_neg(),
        (0x80u32 + (0x80 << 6) + (0x80 << 12) + (0x80 << 18) + (0xf8 << 24)).wrapping_neg(),
        (0x80u32 + (0x80 << 6) + (0x80 << 12) + (0x80 << 18) + (0x80 << 24)).wrapping_neg(),
    ];
    let first = bytes.first().copied().unwrap_or(0);
    if first < 0x80 {
        return StrCharInfo {
            ptr,
            chr: CharInfo {
                value: i32::from(first),
                len: 1,
            },
        };
    }
    let len = crate::utf8::lead_length(first);
    let check_count = len.max(2);
    let mut code = u32::from(first);
    let value = if let Some(seq) = bytes.get(1..check_count)
        && seq.iter().all(|&b| b & 0xc0 == 0x80)
    {
        for &b in seq {
            code = (code << 6).wrapping_add(u32::from(b));
        }
        code.wrapping_add(CORRECTIONS[len]) as i32
    } else {
        -1
    };
    StrCharInfo {
        ptr,
        chr: CharInfo {
            value,
            len: if value < 0 { 1 } else { len as i32 },
        },
    }
}

#[inline]
fn utf_ptr2_str_char_info(p: &CStr) -> StrCharInfo {
    decode_cstr_char_info(p.to_bytes(), p.as_ptr().cast_mut().cast::<u8>())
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

/// Pure Safe Rust default empty `'operatorfunc'` callback.
pub(super) const fn empty_opfunc_callback() -> Callback {
    Callback {
        data: CallbackPayload {
            pointer: ptr::null_mut(),
        },
        kind: 0,
    }
}

// Thread-local `'operatorfunc'` callback storage (0 `SyncCell`s in `operators_retired.rs`).
thread_local! {
    static OPFUNC_CB: UnsafeCell<Callback> = const { UnsafeCell::new(empty_opfunc_callback()) };
}

#[inline]
pub(super) fn opfunc_cb_ptr() -> *mut Callback {
    OPFUNC_CB.with(UnsafeCell::get)
}

/// Unwind-safe RAII guard that saves and restores `virtual_op` and `finish_op`
/// across `'operatorfunc'` callback invocation.
struct OpfuncCallGuard {
    saved_virtual_op: i32,
    saved_finish_op: bool,
}

impl OpfuncCallGuard {
    fn enter() -> Self {
        let saved_virtual_op =
            super::swap_global(&crate::startup::globals_retired::virtual_op, K_NONE);
        let saved_finish_op =
            super::swap_global(&crate::startup::globals_retired::finish_op, false);
        Self {
            saved_virtual_op,
            saved_finish_op,
        }
    }
}

impl Drop for OpfuncCallGuard {
    fn drop(&mut self) {
        super::write_global(
            &crate::startup::globals_retired::virtual_op,
            self.saved_virtual_op,
        );
        super::write_global(
            &crate::startup::globals_retired::finish_op,
            self.saved_finish_op,
        );
    }
}

// Static callbacks previously owned by `ops.c`.

fn format_shift_message_into(
    buf: &mut [u8; 96],
    line_count: i32,
    right: bool,
    amount: i32,
) -> usize {
    let op = if right { ">" } else { "<" };
    let lines_word = if line_count == 1 { "line" } else { "lines" };
    let times_word = if amount == 1 { "time" } else { "times" };
    crate::message::format_into_stack_buf(
        buf,
        format_args!(
            "{} {lines_word} {op}ed {amount} {times_word}",
            i64::from(line_count)
        ),
    )
}

pub(crate) fn reovim_ops_shift_message(line_count: i32, right: bool, amount: i32) {
    let mut buf = [0u8; 96];
    let n = format_shift_message_into(&mut buf, line_count, right, amount);
    // SAFETY: Main-thread message subsystem is initialized; `IObuff` has `IOSIZE` writable bytes.
    unsafe {
        crate::message::copy_bytes_to_buf(
            crate::startup::globals_retired::IObuff.get().cast::<u8>(),
            IOSIZE,
            &buf[..n],
        );
        msg_keep(
            crate::startup::globals_retired::IObuff
                .get()
                .cast_const()
                .cast::<u8>(),
            0,
            true,
            false,
        );
    }
}

pub(crate) use block_prep as reovim_ops_block_prep;

pub(crate) use utfc_ptr2len as reovim_ops_ptr2len;

pub(crate) unsafe extern "C-unwind" fn reovim_ops_white_right(
    textstart: *mut u8,
    vcol: *mut i32,
    total: *mut i32,
) -> *mut u8 {
    let mut csarg = crate::input::empty_character_size_context();
    let win = super::curwin_live();
    let lnum = win.read(win::CURSOR).line;
    let cstype = crate::cursor::plines::init(&mut csarg, win.raw(), lnum, textstart);
    // SAFETY: Caller supplies a NUL-terminated `textstart` and valid mutable `vcol`/`total` pointers.
    unsafe {
        let mut ci = utf_ptr2_str_char_info(CStr::from_ptr(textstart.cast()));
        while ascii_iswhite(ci.chr.value) {
            let incr = win_charsize(
                cstype,
                *vcol,
                CStr::from_ptr(ci.ptr.cast()),
                ci.chr.value,
                &mut csarg,
            )
            .width;
            ci = crate::cursor::plines::next(ci);
            *total += incr;
            *vcol += incr;
        }
        ci.ptr
    }
}

pub(crate) unsafe extern "C-unwind" fn reovim_ops_white_left(
    textstart: *mut u8,
    mut non_white: *mut u8,
    non_white_col: *mut i32,
) -> *mut u8 {
    let mut csarg = crate::input::empty_character_size_context();
    let win = super::curwin_live();
    let lnum = win.read(win::CURSOR).line;
    let cstype = crate::cursor::plines::init(&mut csarg, win.raw(), lnum, textstart);
    // SAFETY: Caller supplies NUL-terminated `textstart`/`non_white` and a valid mutable `non_white_col`.
    unsafe {
        while ascii_iswhite(i32::from(*non_white)) {
            let incr = win_charsize(
                cstype,
                *non_white_col,
                CStr::from_ptr(non_white.cast()),
                i32::from(*non_white),
                &mut csarg,
            )
            .width;
            *non_white_col += incr;
            non_white = non_white.add(1);
        }
        non_white
    }
}

pub(crate) unsafe extern "C-unwind" fn reovim_ops_verbatim_end(
    textstart: *mut u8,
    width: *mut i32,
    destination_col: i32,
) -> *mut u8 {
    let mut csarg = crate::input::empty_character_size_context();
    let cstype = crate::cursor::plines::init(&mut csarg, super::curwin_live().raw(), 0, textstart);
    // SAFETY: Caller supplies a NUL-terminated `textstart` and valid mutable `width` pointer.
    unsafe {
        let mut ci = utf_ptr2_str_char_info(CStr::from_ptr(textstart.cast()));
        while *width < destination_col {
            let incr = win_charsize(
                cstype,
                *width,
                CStr::from_ptr(ci.ptr.cast()),
                ci.chr.value,
                &mut csarg,
            )
            .width;
            if *width + incr > destination_col {
                break;
            }
            *width += incr;
            ci = crate::cursor::plines::next(ci);
        }
        ci.ptr
    }
}

pub(crate) fn reovim_ops_splice_cols(row: i32, col: i32, old_col: i32, new_col: i32) {
    let curbuf_ptr = super::curbuf_live().as_ptr();
    // SAFETY: `curbuf` is a live buffer on the main editor thread.
    unsafe {
        extmark_splice_cols(curbuf_ptr, row, col, old_col, new_col, K_EXTMARK_UNDO);
    }
}

pub(crate) use ml_get as reovim_ops_line;

pub(crate) use ml_get_pos_len as reovim_ops_pos_len;

pub(crate) use ml_get_pos as reovim_ops_pos_ptr;

pub(crate) fn reovim_ops_changed_lines_col(lnum: i32, col: i32, lnume: i32) {
    let curbuf_ptr = super::curbuf_live().as_ptr();
    // SAFETY: `curbuf` is a live buffer on the main editor thread.
    unsafe {
        changed_lines(curbuf_ptr, lnum, col, lnume, 0, true);
    }
}

pub(crate) use utf_ptr2len as reovim_ops_char_len;

pub(crate) fn reovim_ops_is_lua_key(c: i32) -> bool {
    c == K_LUA
}

pub(crate) unsafe extern "C-unwind" fn reovim_ops_redo_append_cmd(p: *mut c_void) {
    // SAFETY: Caller passes a valid `Command` (`cmdarg_T*`) pointer on the main editor thread.
    unsafe {
        let cap = &*p.cast::<Command>();
        let cmdchar = cap.character;
        if cmdchar == i32::from(b'/') || cmdchar == i32::from(b'?') {
            if !super::cpo_has(CPO_REDO as u8) {
                AppendToRedobuffLit(cap.search, -1);
            }
            AppendToRedobuff(s(c"\n"));
        } else if cmdchar == i32::from(b':') || cmdchar == K_COMMAND {
            let cmdline = super::swap_global(
                &crate::startup::globals_retired::repeat_cmdline,
                ptr::null_mut::<u8>(),
            );
            if cmdline.is_null() {
                crate::input::buffer::reovim_ResetRedobuff();
            } else {
                if cmdchar == i32::from(b':') {
                    AppendToRedobuffLit(cmdline, -1);
                } else {
                    AppendToRedobuffSpec(cmdline);
                }
                AppendToRedobuff(s(c"\n"));
                xfree(cmdline.cast());
            }
        } else if cmdchar == K_LUA {
            let luaref =
                super::read_global::<i32, _>(&crate::startup::globals_retired::repeat_luaref);
            crate::input::buffer::reovim_AppendNumberToRedobuff(luaref);
            AppendToRedobuff(s(c"\n"));
        }
    }
}

pub(crate) fn reovim_ops_save_visual_for_gv() {
    let visual_pos: Position = super::read_global(&crate::startup::globals_retired::VIsual);
    let win = super::curwin_live();
    let cursor = win.read(win::CURSOR);
    let curswant = win.read(win::CURSWANT);
    {
        let mut buf = super::curbuf_live_mut();
        buf.write(BUF_VISUAL_POS, visual_pos);
        buf.write(super::BUF_VISUAL_END, cursor);
        buf.write(
            BUF_VISUAL_MODE_FIELD,
            reovim_base::editor_globals::visual_mode(),
        );
    }
    restore_visual_mode();
    {
        let mut buf = super::curbuf_live_mut();
        buf.write(buf::VISUAL_CURSWANT, curswant);
        buf.write(
            BUF_VISUAL_MODE_EVAL_FIELD,
            reovim_base::editor_globals::visual_mode(),
        );
    }
}

fn select_reindent_getter(
    lisp: bool,
    use_expr_for_lisp: bool,
    has_indentexpr: bool,
) -> unsafe extern "C" fn() -> i32 {
    if lisp {
        if use_expr_for_lisp {
            get_expr_indent
        } else {
            get_lisp_indent
        }
    } else if has_indentexpr {
        get_expr_indent
    } else {
        get_c_indent
    }
}

pub(crate) unsafe extern "C-unwind" fn reovim_ops_op_reindent_internal(oap: *mut c_void) {
    let buf = super::curbuf_live();
    let getter = select_reindent_getter(
        buf.read(buf::LISP) != 0,
        use_indentexpr_for_lisp(),
        !buf.read_cstr_bytes(buf::INDENTEXPR).is_empty(),
    );
    // SAFETY: Caller passes a valid `oparg_T*` and `getter` matches the C indent callback ABI.
    unsafe {
        op_reindent(oap, getter);
    }
}

pub(crate) use op_formatexpr as reovim_ops_op_formatexpr;

pub(crate) use op_format as reovim_ops_op_format;

pub(crate) use clearopbeep as reovim_ops_clearopbeep;

pub(crate) use clearop as reovim_ops_clearop;

pub(crate) unsafe extern "C-unwind" fn reovim_ops_delete_yank(p: *mut c_void) -> bool {
    // SAFETY: Caller passes a valid `OperatorArguments` (`oparg_T*`) on the main editor thread.
    unsafe {
        let oap = &*p.cast::<OperatorArguments>();
        let regname = oap.register;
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
            if oap.motion == K_MT_LINE_WISE || oap.line_count > 1 || oap.use_register_one {
                shift_delete_registers(append);
                reg = get_y_register(1);
                op_yank_reg(p.cast(), false, reg, false);
                did_yank = true;
            }
            if regname == 0 && oap.motion != K_MT_LINE_WISE && oap.line_count == 1 {
                reg = get_yank_register(i32::from(b'-'), YREG_YANK);
                op_yank_reg(p.cast(), false, reg, false);
                did_yank = true;
            }
            if did_yank || regname == 0 {
                if reg.is_null() {
                    std::process::abort();
                }
                set_clipboard(regname, &*reg);
                do_autocmd_textyankpost(p.cast(), reg);
            }
        }
        true
    }
}

pub(crate) fn reovim_ops_extmark_splice(
    start_row: i32,
    start_col: i32,
    old_row: i32,
    old_col: i32,
    old_byte: i64,
    new_row: i32,
    new_col: i32,
    new_byte: i64,
) {
    let curbuf_ptr = super::curbuf_live().as_ptr();
    // SAFETY: `curbuf` is a live buffer on the main editor thread.
    unsafe {
        extmark_splice(
            curbuf_ptr,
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

pub(crate) use update_screen as reovim_ops_update_screen;

/// Unwind-safe RAII guard that temporarily clears `'showbreak'` globally and on `curwin`.
struct ShowbreakGuard {
    saved_global_sbr: *mut u8,
    saved_win_sbr: *mut u8,
}

impl ShowbreakGuard {
    fn enter() -> Self {
        let empty =
            super::read_global::<*mut u8, _>(&crate::startup::globals_retired::empty_string_option);
        let saved_global_sbr = super::swap_global(&crate::startup::globals_retired::p_sbr, empty);
        let mut win = super::curwin_live_mut();
        let saved_win_sbr = win.as_ref().read(win::SHOWBREAK);
        win.write(win::SHOWBREAK, empty);
        Self {
            saved_global_sbr,
            saved_win_sbr,
        }
    }
}

impl Drop for ShowbreakGuard {
    fn drop(&mut self) {
        super::write_global(
            &crate::startup::globals_retired::p_sbr,
            self.saved_global_sbr,
        );
        super::curwin_live_mut().write(win::SHOWBREAK, self.saved_win_sbr);
    }
}

pub(crate) unsafe extern "C-unwind" fn reovim_ops_getvcols_no_showbreak(
    min_pos: *mut Position,
    max_pos: *mut Position,
    left: *mut i32,
    right: *mut i32,
) {
    let _guard = ShowbreakGuard::enter();
    let curwin_ptr = super::curwin_live().as_ptr();
    // SAFETY: Caller supplies valid `Position` and column output pointers; `curwin` is live.
    unsafe {
        getvcols(curwin_ptr, min_pos, max_pos, left, right);
    }
}

pub(crate) use bomb_size as reovim_ops_bomb_size;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct PosInfoCounts {
    word_cursor: i64,
    word_total: i64,
    char_cursor: i64,
    char_total: i64,
    byte_cursor: i64,
    byte_total: i64,
    bom: i64,
}

impl PosInfoCounts {
    fn from_array(counts: &[i64; 7]) -> Self {
        Self {
            word_cursor: counts[0],
            word_total: counts[1],
            char_cursor: counts[2],
            char_total: counts[3],
            byte_cursor: counts[4],
            byte_total: counts[5],
            bom: counts[6],
        }
    }

    fn is_single_byte_text(&self) -> bool {
        self.char_cursor == self.byte_cursor && self.char_total == self.byte_total
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum PosInfoMode {
    Visual {
        cols: Option<i64>,
        selected_lines: i32,
    },
    Normal {
        col: i32,
        virtcol: i32,
        line: i32,
        line_len: i32,
        tabsize: i32,
    },
}

fn format_col_pair(col: i32, virtcol: i32) -> String {
    if col == virtcol {
        format!("{col}")
    } else {
        format!("{col}-{virtcol}")
    }
}

fn format_pos_info_message(
    mode: PosInfoMode,
    ml_line_count: i32,
    counts: &PosInfoCounts,
) -> String {
    let mut msg = match mode {
        PosInfoMode::Visual {
            cols,
            selected_lines,
        } => {
            let cols_prefix = match cols {
                Some(c) => format!("{c} Cols; "),
                None => String::new(),
            };
            if counts.is_single_byte_text() {
                format!(
                    "Selected {cols_prefix}{} of {} Lines; {} of {} Words; {} of {} Bytes",
                    i64::from(selected_lines),
                    i64::from(ml_line_count),
                    counts.word_cursor,
                    counts.word_total,
                    counts.byte_cursor,
                    counts.byte_total,
                )
            } else {
                format!(
                    "Selected {cols_prefix}{} of {} Lines; {} of {} Words; {} of {} Chars; {} of {} Bytes",
                    i64::from(selected_lines),
                    i64::from(ml_line_count),
                    counts.word_cursor,
                    counts.word_total,
                    counts.char_cursor,
                    counts.char_total,
                    counts.byte_cursor,
                    counts.byte_total,
                )
            }
        }
        PosInfoMode::Normal {
            col,
            virtcol,
            line,
            line_len,
            tabsize,
        } => {
            let b1 = format_col_pair(col, virtcol);
            let b2 = format_col_pair(line_len, tabsize);
            if counts.is_single_byte_text() {
                format!(
                    "Col {b1} of {b2}; Line {} of {}; Word {} of {}; Byte {} of {}",
                    i64::from(line),
                    i64::from(ml_line_count),
                    counts.word_cursor,
                    counts.word_total,
                    counts.byte_cursor,
                    counts.byte_total,
                )
            } else {
                format!(
                    "Col {b1} of {b2}; Line {} of {}; Word {} of {}; Char {} of {}; Byte {} of {}",
                    i64::from(line),
                    i64::from(ml_line_count),
                    counts.word_cursor,
                    counts.word_total,
                    counts.char_cursor,
                    counts.char_total,
                    counts.byte_cursor,
                    counts.byte_total,
                )
            }
        }
    };
    if counts.bom > 0 {
        let mut bom_buf = [0u8; 64];
        let n = crate::message::format_into_stack_buf(
            &mut bom_buf,
            format_args!("(+{} for BOM)", counts.bom),
        );
        if let Ok(suffix) = core::str::from_utf8(&bom_buf[..n]) {
            msg.push_str(suffix);
        }
    }
    msg
}

/// Unwind-safe RAII guard that temporarily clears `'shortmess'` during `g<C-G>` display.
struct ShortmessGuard {
    saved_p_shm: *mut u8,
}

impl ShortmessGuard {
    fn clear() -> Self {
        let saved_p_shm =
            super::swap_global(&crate::startup::globals_retired::p_shm, s(c"").cast_mut());
        Self { saved_p_shm }
    }
}

impl Drop for ShortmessGuard {
    fn drop(&mut self) {
        super::write_global(&crate::startup::globals_retired::p_shm, self.saved_p_shm);
    }
}

pub(crate) unsafe extern "C-unwind" fn reovim_ops_pos_info_message(
    l_visual_active: bool,
    l_visual_mode: i32,
    min_pos: *mut Position,
    max_pos: *mut Position,
    oap: *mut c_void,
    line_count_selected: i32,
    counts: *const i64,
) {
    let ml_line_count = super::curbuf_live().line_count();
    // SAFETY: Caller passes a 7-element `counts` array, valid `min_pos`/`max_pos`/`oap`, and live editor globals.
    unsafe {
        let parsed_counts = PosInfoCounts::from_array(&*counts.cast::<[i64; 7]>());
        let mode = if l_visual_active {
            let cols =
                if l_visual_mode == CTRL_V && super::curwin_live().read(win::CURSWANT) < MAXCOL {
                    getvcols(
                        super::curwin_live().as_ptr(),
                        min_pos,
                        max_pos,
                        &raw mut (*min_pos).col,
                        &raw mut (*max_pos).col,
                    );
                    let oap_ref = &*oap.cast::<OperatorArguments>();
                    Some(i64::from(oap_ref.end_column) + 1 - i64::from(oap_ref.start_column))
                } else {
                    None
                };
            PosInfoMode::Visual {
                cols,
                selected_lines: line_count_selected,
            }
        } else {
            let p = crate::cursor::reovim_get_cursor_line_ptr();
            let win = super::curwin_live();
            crate::cursor::viewport::validate_vcol(win.raw());
            let win = super::curwin_live();
            let cur = win.read(win::CURSOR);
            let virtcol = win.read(win::VIRTUAL_COLUMN);
            PosInfoMode::Normal {
                col: cur.col + 1,
                virtcol: virtcol + 1,
                line: cur.line,
                line_len: crate::cursor::reovim_get_cursor_line_len(),
                tabsize: linetabsize_col(0, p),
            }
        };
        let msg_text = format_pos_info_message(mode, ml_line_count, &parsed_counts);
        crate::message::copy_bytes_to_buf(
            crate::startup::globals_retired::IObuff.get().cast::<u8>(),
            IOSIZE,
            msg_text.as_bytes(),
        );
        let _shm_guard = ShortmessGuard::clear();
        if super::read_global::<i64, _>(&crate::startup::globals_retired::p_ch) < 1 {
            msg_start();
            reovim_base::editor_globals::set_msg_scroll(1);
        }
        msg(
            crate::startup::globals_retired::IObuff
                .get()
                .cast_const()
                .cast::<u8>(),
            0,
        );
    }
}

fn pos_info_dict_entries(l_visual_active: bool, counts: &[i64; 6]) -> [(&'static CStr, i64); 6] {
    let (bytes_key, chars_key, words_key) = if l_visual_active {
        (c"visual_bytes", c"visual_chars", c"visual_words")
    } else {
        (c"cursor_bytes", c"cursor_chars", c"cursor_words")
    };
    [
        (c"words", counts[0]),
        (c"chars", counts[1]),
        (c"bytes", counts[2]),
        (bytes_key, counts[3]),
        (chars_key, counts[4]),
        (words_key, counts[5]),
    ]
}

pub(crate) unsafe extern "C-unwind" fn reovim_ops_pos_info_dict(
    d: *mut c_void,
    l_visual_active: bool,
    counts: *const i64,
) {
    // SAFETY: Caller passes a valid `dict_T*` and a 6-element `counts` array.
    unsafe {
        let entries = pos_info_dict_entries(l_visual_active, &*counts.cast::<[i64; 6]>());
        for (key, value) in entries {
            tv_dict_add_nr(d.cast(), s(key), key.to_bytes().len(), value);
        }
    }
}

fn str2nr_flags(do_bin: bool, do_oct: bool, do_hex: bool) -> i32 {
    (if do_bin { STR2NR_BIN } else { 0 })
        | (if do_oct { STR2NR_OCT } else { 0 })
        | (if do_hex { STR2NR_HEX } else { 0 })
}

pub(crate) unsafe extern "C-unwind" fn reovim_ops_str2nr(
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
    let mut n = 0u64;
    let what = str2nr_flags(do_bin, do_oct, do_hex);
    // SAFETY: Caller supplies a valid NUL-terminated `start` string and writable out-pointers.
    unsafe {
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

pub(crate) fn reovim_ops_alpha_upper(c: i32) -> i32 {
    if (0..0x100).contains(&c) && (c as u8).is_ascii_alphabetic() {
        i32::from((c as u8).is_ascii_uppercase())
    } else {
        -1
    }
}

pub(crate) use op_delete as reovim_ops_op_delete;

pub(crate) extern "C-unwind" fn reovim_ops_auto_format() {
    auto_format(false, true);
}

pub(crate) unsafe extern "C-unwind" fn reovim_ops_block_scan_start(
    lnum: i32,
    line: *mut u8,
    target: i32,
    bdp: *mut BlockDef,
    incrp: *mut i32,
    prev_pstart: *mut *mut u8,
) -> *mut u8 {
    let mut csarg = crate::input::empty_character_size_context();
    let cstype = crate::cursor::plines::init(&mut csarg, super::curwin_live().raw(), lnum, line);
    // SAFETY: Caller supplies a NUL-terminated `line` and valid mutable `bdp`/`incrp`/`prev_pstart` pointers.
    unsafe {
        let bd = &mut *bdp;
        let mut ci = utf_ptr2_str_char_info(CStr::from_ptr(line.cast()));
        let mut vcol = bd.start_vcol;
        while vcol < target && *ci.ptr != 0 {
            let incr = win_charsize(
                cstype,
                vcol,
                CStr::from_ptr(ci.ptr.cast()),
                ci.chr.value,
                &mut csarg,
            )
            .width;
            *incrp = incr;
            vcol += incr;
            if ascii_iswhite(ci.chr.value) {
                bd.pre_whitesp += incr;
                bd.pre_whitesp_c += 1;
            } else {
                bd.pre_whitesp = 0;
                bd.pre_whitesp_c = 0;
            }
            *prev_pstart = ci.ptr;
            ci = crate::cursor::plines::next(ci);
        }
        bd.start_vcol = vcol;
        ci.ptr
    }
}

pub(crate) unsafe extern "C-unwind" fn reovim_ops_block_scan_end(
    lnum: i32,
    line: *mut u8,
    pend: *mut u8,
    target: i32,
    vcolp: *mut i32,
    incrp: *mut i32,
    prev_pend: *mut *mut u8,
) -> *mut u8 {
    let mut csarg = crate::input::empty_character_size_context();
    let cstype = crate::cursor::plines::init(&mut csarg, super::curwin_live().raw(), lnum, line);
    // SAFETY: Caller supplies NUL-terminated `line`/`pend` and valid mutable out-pointers.
    unsafe {
        let mut ci = utf_ptr2_str_char_info(CStr::from_ptr(pend.cast()));
        let mut vcol = *vcolp;
        while vcol <= target && *ci.ptr != 0 {
            *prev_pend = ci.ptr;
            *incrp = win_charsize(
                cstype,
                vcol,
                CStr::from_ptr(ci.ptr.cast()),
                ci.chr.value,
                &mut csarg,
            )
            .width;
            vcol += *incrp;
            ci = crate::cursor::plines::next(ci);
        }
        *vcolp = vcol;
        ci.ptr
    }
}

fn opfunc_motion_label(motion_type: i32) -> &'static CStr {
    match motion_type {
        0 => c"char",
        1 => c"line",
        _ => c"block",
    }
}

pub(crate) fn reovim_ops_opfunc_call(motion_type: i32) {
    let label = opfunc_motion_label(motion_type);
    let mut argv = [
        Typval {
            v_type: VAR_STRING,
            v_lock: 0,
            vval: TypvalPayload {
                v_string: s(label).cast_mut(),
            },
        },
        Typval::default(),
    ];
    let _guard = OpfuncCallGuard::enter();
    let mut rettv = Typval::default();
    // SAFETY: Main-thread `'operatorfunc'` callback invocation with initialized `Typval` args and return slot.
    unsafe {
        if callback_call(
            opfunc_cb_ptr().cast(),
            1,
            argv.as_mut_ptr().cast(),
            ptr::addr_of_mut!(rettv).cast(),
        ) {
            tv_clear(ptr::addr_of_mut!(rettv).cast());
        }
    }
}

pub(crate) unsafe extern "C-unwind" fn reovim_ops_vvcol(
    pos: *mut Position,
    start: *mut i32,
    end: *mut i32,
) {
    let win = super::curwin_live().raw();
    // SAFETY: Caller supplies a valid `Position` pointer and optional mutable `start`/`end` pointers.
    unsafe {
        crate::cursor::plines::vvcol(win, &mut *pos, start.as_mut(), None, end.as_mut());
    }
}

pub(crate) use stuffnumReadbuff as reovim_ops_stuffnum;

pub(crate) use get_equalprg as reovim_ops_equalprg;

pub(crate) fn reovim_ops_is_command_key(c: i32) -> bool {
    c == K_COMMAND
}

pub(crate) fn reovim_ops_opfunc_free() {
    // SAFETY: Main-thread callback teardown for `'operatorfunc'`.
    unsafe { callback_free(opfunc_cb_ptr()) };
}

pub(crate) fn reovim_ops_opfunc_set_ref(copy_id: i32) -> bool {
    // SAFETY: Main-thread GC mark pass for `'operatorfunc'`.
    unsafe {
        set_ref_in_callback(
            opfunc_cb_ptr().cast(),
            copy_id,
            ptr::null_mut(),
            ptr::null_mut(),
        )
    }
}

pub(crate) use ml_get_buf_len as reovim_ops_buf_line_len;

#[allow(dead_code)]
pub(crate) mod ops_hf {
    use super::*;
    #[inline(always)]
    pub(crate) fn current_buf() -> *mut *mut c_void {
        crate::startup::globals_retired::curbuf
            .get()
            .cast::<*mut c_void>()
    }
    #[inline(always)]
    pub(crate) fn current_win() -> *mut *mut c_void {
        crate::startup::globals_retired::curwin
            .get()
            .cast::<*mut c_void>()
    }
    #[inline(always)]
    pub(crate) fn opchars_table() -> &'static [[u8; 3]] {
        &super::opchars
    }
    #[inline(always)]
    pub(crate) fn shiftround() -> *const i32 {
        crate::startup::globals_retired::p_sr
            .get()
            .cast_const()
            .cast::<i32>()
    }
    #[inline(always)]
    pub(crate) fn report() -> *const i64 {
        crate::startup::globals_retired::p_report
            .get()
            .cast_const()
            .cast::<i64>()
    }
    #[inline(always)]
    pub(crate) fn state() -> *mut i32 {
        crate::startup::globals_retired::State.get().cast::<i32>()
    }
    #[inline(always)]
    pub(crate) fn revins() -> *mut i32 {
        crate::startup::globals_retired::p_ri.get().cast::<i32>()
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
    pub(crate) use super::foldOpenCursor as fold_open_cursor;
    pub(crate) use super::get_cursor_line_ptr as cursor_line;
    pub(crate) use super::get_indent as indent;
    pub(crate) use super::internal_error;
    pub(crate) use super::ml_get_len as line_len;
    pub(crate) use super::preprocs_left;
    pub(crate) use super::reovim_ops_shift_message as shift_message;
    pub(crate) use super::u_save;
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
    pub(crate) use super::changed_bytes;
    pub(crate) use super::get_cursor_line_len as cursor_line_len;
    pub(crate) use super::reovim_ops_block_prep as block_prep;
    pub(crate) use super::reovim_ops_line as line;
    pub(crate) use super::reovim_ops_ptr2len as ptr2len;
    pub(crate) use super::reovim_ops_splice_cols as splice_cols;
    pub(crate) use super::reovim_ops_verbatim_end as verbatim_end;
    pub(crate) use super::reovim_ops_white_left as white_left;
    pub(crate) use super::reovim_ops_white_right as white_right;
    pub(crate) use super::tabstop_fromto;
    pub(crate) use super::utf_head_off as head_off;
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
    pub(crate) use super::dec;
    pub(crate) use super::dec_cursor;
    pub(crate) use super::gchar_cursor;
    pub(crate) use super::gchar_pos;
    pub(crate) use super::get_cursor_pos_ptr as cursor_pos;
    pub(crate) use super::inc;
    pub(crate) use super::ins_char;
    pub(crate) use super::mb_islower as islower;
    pub(crate) use super::mb_isupper as isupper;
    pub(crate) use super::mb_tolower as tolower;
    pub(crate) use super::mb_toupper as toupper;
    pub(crate) use super::reovim_ops_changed_lines_col as changed_lines_col;
    pub(crate) use super::reovim_ops_char_len as char_len;
    pub(crate) use super::reovim_ops_pos_len as pos_len;
    pub(crate) use super::reovim_ops_pos_ptr as pos_ptr;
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
    pub(crate) fn finish_op() -> *const bool {
        (&raw mut (*super::finish_op())).cast_const()
    }
    #[inline(always)]
    pub(crate) fn visual_select() -> *mut bool {
        crate::startup::globals_retired::VIsual_select
            .get()
            .cast::<bool>()
    }
    #[inline(always)]
    pub(crate) fn key_typed() -> *const bool {
        crate::startup::globals_retired::KeyTyped
            .get()
            .cast_const()
            .cast::<bool>()
    }
    #[inline(always)]
    pub(crate) fn startofline() -> *const i32 {
        crate::startup::globals_retired::p_sol
            .get()
            .cast_const()
            .cast::<i32>()
    }
    pub(crate) use super::prep_redo;
    pub(crate) use super::prep_redo_num2;
    pub(crate) use super::reovim_ops_clearop as clearop;
    pub(crate) use super::reovim_ops_clearopbeep as clearopbeep;
    pub(crate) use super::reovim_ops_is_lua_key as is_lua_key;
    pub(crate) use super::reovim_ops_op_format as op_format;
    pub(crate) use super::reovim_ops_op_formatexpr as op_formatexpr;
    pub(crate) use super::reovim_ops_op_reindent_internal as op_reindent_internal;
    pub(crate) use super::reovim_ops_redo_append_cmd as redo_append_cmd;
    pub(crate) use super::reovim_ops_save_visual_for_gv as save_visual_for_gv;
    pub(crate) use super::unadjust_for_sel;
    #[inline(always)]
    pub(crate) fn op_motion_force() -> usize {
        OP_MOTION_FORCE
    }
    pub(crate) use super::beginline;
    pub(crate) use super::display_dollar;
    pub(crate) use super::inindent;
    pub(crate) use super::msgmore;
    pub(crate) use super::reovim_ops_delete_yank as delete_yank;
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
        crate::startup::globals_retired::Insstart
            .get()
            .cast_const()
            .cast::<Position>()
    }
    pub(crate) use super::utf_char2cells as char2cells;
    #[inline(always)]
    pub(crate) fn char2len(a0: i32) -> i32 {
        utf_char2len(a0)
    }
    pub(crate) use super::appended_lines_mark;
    pub(crate) use super::coladvance_force;
    pub(crate) use super::getviscol;
    pub(crate) use super::getviscol2;
    pub(crate) use super::reovim_ops_extmark_splice as extmark_splice;
    pub(crate) use super::reovim_ops_update_screen as update_screen;
    pub(crate) use super::utf_char2bytes as char2bytes;
    #[inline(always)]
    pub(crate) fn visual() -> *mut Position {
        crate::startup::globals_retired::VIsual
            .get()
            .cast::<Position>()
    }
    pub(crate) use super::os_breakcheck;
    pub(crate) use super::reovim_ops_bomb_size as bomb_size;
    pub(crate) use super::reovim_ops_getvcols_no_showbreak as getvcols_no_showbreak;
    pub(crate) use super::reovim_ops_pos_info_dict as pos_info_dict;
    pub(crate) use super::reovim_ops_pos_info_message as pos_info_message;
    #[inline(always)]
    pub(crate) fn win_buffer() -> usize {
        WIN_BUFFER
    }
    #[inline(always)]
    pub(crate) fn joinspaces() -> *const i32 {
        crate::startup::globals_retired::p_js
            .get()
            .cast_const()
            .cast::<i32>()
    }
    pub(crate) use super::has_format_option;
    pub(crate) use super::utf_ptr2char as ptr2char;
    #[inline(always)]
    pub(crate) fn eat_space(a0: i32) -> bool {
        utf_eat_space(a0)
    }
    pub(crate) use super::line_breakcheck;
    #[inline(always)]
    pub(crate) fn buf_nf() -> usize {
        BUF_P_NF
    }
    pub(crate) use super::beep_flush;
    pub(crate) use super::ins_str;
    pub(crate) use super::reovim_ops_alpha_upper as alpha_upper;
    pub(crate) use super::reovim_ops_str2nr as str2nr;
    #[inline(always)]
    pub(crate) fn visual_active() -> *mut bool {
        crate::startup::globals_retired::VIsual_active
            .get()
            .cast::<bool>()
    }
    pub(crate) use super::do_addsub;
    pub(crate) use super::fix_indent;
    pub(crate) use super::inc_cursor;
    pub(crate) use super::reovim_ops_auto_format as auto_format;
    pub(crate) use super::reovim_ops_block_scan_end as block_scan_end;
    pub(crate) use super::reovim_ops_block_scan_start as block_scan_start;
    pub(crate) use super::reovim_ops_op_delete as op_delete;
    pub(crate) use super::u_save_cursor;
    pub(crate) use super::xfree;
    #[inline(always)]
    pub(crate) fn operatorfunc() -> *const *const u8 {
        crate::startup::globals_retired::p_opfunc
            .get()
            .cast_const()
            .cast::<*const u8>()
    }
    pub(crate) use super::decl;
    pub(crate) use super::reovim_ops_opfunc_call as opfunc_call;
    #[inline(always)]
    pub(crate) fn win_view_width() -> usize {
        WIN_VIEW_WIDTH
    }
    #[inline(always)]
    pub(crate) fn win_curswant() -> usize {
        WIN_CURSWANT
    }
    #[inline(always)]
    pub(crate) fn selection() -> *const *const u8 {
        crate::startup::globals_retired::p_sel
            .get()
            .cast_const()
            .cast::<*const u8>()
    }
    pub(crate) use super::reovim_ops_vvcol as vvcol;
    #[inline(always)]
    pub(crate) fn buf_fp() -> usize {
        BUF_P_FP
    }
    #[inline(always)]
    pub(crate) fn formatprg() -> *const *const u8 {
        crate::startup::globals_retired::p_fp
            .get()
            .cast_const()
            .cast::<*const u8>()
    }
    pub(crate) use super::get_last_leader_offset as last_leader_offset;
    pub(crate) use super::reovim_ops_equalprg as equalprg;
    pub(crate) use super::reovim_ops_stuffnum as stuffnum;
    pub(crate) use super::stuffReadbuff as stuff;
    pub(crate) use super::stuffcharReadbuff as stuffchar;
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
    pub(crate) use super::reovim_ops_buf_line_len as buf_line_len;
    pub(crate) use super::reovim_ops_is_command_key as is_command_key;
    pub(crate) use super::reovim_ops_opfunc_free as opfunc_free;
    pub(crate) use super::reovim_ops_opfunc_set_ref as opfunc_set_ref;
}

// Live `ops.c` entry points re-exported directly without redundant wrappers.
pub use super::{
    reovim_adjust_cursor_eol as adjust_cursor_eol, reovim_block_prep as block_prep,
    reovim_charwise_block_prep as charwise_block_prep, reovim_clear_oparg as clear_oparg,
    reovim_cursor_pos_info as cursor_pos_info, reovim_do_addsub as do_addsub,
    reovim_do_join as do_join, reovim_do_pending_operator as do_pending_operator,
    reovim_get_extra_op_char as get_extra_op_char, reovim_get_op_char as get_op_char,
    reovim_get_op_type as get_op_type, reovim_get_region_bytecount as get_region_bytecount,
    reovim_op_addsub as op_addsub, reovim_op_change as op_change, reovim_op_delete as op_delete,
    reovim_op_insert as op_insert, reovim_op_is_change as op_is_change,
    reovim_op_on_lines as op_on_lines, reovim_op_shift as op_shift, reovim_op_tilde as op_tilde,
    reovim_reset_lbr as reset_lbr, reovim_restore_lbr as restore_lbr,
    reovim_set_ref_in_opfunc as set_ref_in_opfunc, reovim_shift_line as shift_line,
    reovim_skip_comment as skip_comment, reovim_swapchar as swapchar,
};

/// # Safety
/// Arguments satisfy the C `ops.c` contract.
pub extern "C" fn did_set_operatorfunc(args: *mut OptionSet) -> *const u8 {
    reovim_did_set_operatorfunc(args.cast())
}

pub(super) fn encode_ve_state(f: u32) -> u32 {
    u32::from((f & K_OPT_VE_FLAG_ONEMORE) != 0)
        | (if (f & K_OPT_VE_FLAG_ALL) != 0 { 2 } else { 0 })
        | (if f == K_OPT_VE_FLAG_ALL { 4 } else { 0 })
}

#[cfg(test)]
mod operators_retired_safe_tests {
    use super::{
        K_COMMAND, K_LUA, K_OPT_VE_FLAG_ALL, K_OPT_VE_FLAG_ONEMORE, PosInfoCounts, PosInfoMode,
        STR2NR_BIN, STR2NR_HEX, STR2NR_OCT, decode_cstr_char_info, empty_opfunc_callback,
        encode_ve_state, format_col_pair, format_pos_info_message, format_shift_message_into,
        get_c_indent, get_expr_indent, get_lisp_indent, opfunc_cb_ptr, opfunc_motion_label,
        pos_info_dict_entries, reovim_ops_alpha_upper, reovim_ops_is_command_key,
        reovim_ops_is_lua_key, select_reindent_getter, str2nr_flags, utf_ptr2_str_char_info,
    };

    #[test]
    fn opfunc_callback_defaults_empty_and_thread_local_slot_is_stable() {
        let cb = empty_opfunc_callback();
        assert_eq!(cb.kind, 0);
        let p1 = opfunc_cb_ptr();
        let p2 = opfunc_cb_ptr();
        assert!(!p1.is_null());
        assert_eq!(p1, p2);
    }

    #[test]
    fn encode_ve_state_packs_onemore_and_all_bits() {
        assert_eq!(encode_ve_state(0), 0);
        assert_eq!(encode_ve_state(K_OPT_VE_FLAG_ONEMORE), 1);
        assert_eq!(encode_ve_state(K_OPT_VE_FLAG_ALL), 2 | 4);
        assert_eq!(
            encode_ve_state(K_OPT_VE_FLAG_ALL | K_OPT_VE_FLAG_ONEMORE),
            1 | 2
        );
    }

    #[test]
    fn key_predicates_match_special_keycodes() {
        assert!(reovim_ops_is_lua_key(K_LUA));
        assert!(!reovim_ops_is_lua_key(K_COMMAND));
        assert!(!reovim_ops_is_lua_key(0));

        assert!(reovim_ops_is_command_key(K_COMMAND));
        assert!(!reovim_ops_is_command_key(K_LUA));
        assert!(!reovim_ops_is_command_key(i32::from(b':')));
    }

    #[test]
    fn alpha_upper_classifies_ascii_and_non_alpha() {
        assert_eq!(reovim_ops_alpha_upper(i32::from(b'A')), 1);
        assert_eq!(reovim_ops_alpha_upper(i32::from(b'Z')), 1);
        assert_eq!(reovim_ops_alpha_upper(i32::from(b'a')), 0);
        assert_eq!(reovim_ops_alpha_upper(i32::from(b'z')), 0);
        assert_eq!(reovim_ops_alpha_upper(i32::from(b'5')), -1);
        assert_eq!(reovim_ops_alpha_upper(-1), -1);
        assert_eq!(reovim_ops_alpha_upper(0x100), -1);
    }

    #[test]
    fn decode_cstr_char_info_handles_ascii_multibyte_and_invalid_sequences() {
        let ascii = utf_ptr2_str_char_info(c"abc");
        assert_eq!(ascii.chr.value, i32::from(b'a'));
        assert_eq!(ascii.chr.len, 1);

        let empty = utf_ptr2_str_char_info(c"");
        assert_eq!(empty.chr.value, 0);
        assert_eq!(empty.chr.len, 1);

        let utf8 = utf_ptr2_str_char_info(c"한글");
        assert_eq!(utf8.chr.value, 0xD55C);
        assert_eq!(utf8.chr.len, 3);

        let mut dummy = 0u8;
        let ptr = &raw mut dummy;
        let truncated = decode_cstr_char_info(b"\xea\xb0", ptr);
        assert_eq!(truncated.ptr, ptr);
        assert_eq!(truncated.chr.value, -1);
        assert_eq!(truncated.chr.len, 1);

        let orphan_cont = decode_cstr_char_info(b"\x80\x80", ptr);
        assert!(orphan_cont.chr.value < 0);
        assert_eq!(orphan_cont.chr.len, 1);
    }

    #[test]
    fn format_shift_message_handles_singular_plural_and_direction() {
        let mut buf = [0u8; 96];
        let n1 = format_shift_message_into(&mut buf, 1, true, 1);
        assert_eq!(&buf[..n1], b"1 line >ed 1 time");

        let n2 = format_shift_message_into(&mut buf, 5, false, 2);
        assert_eq!(&buf[..n2], b"5 lines <ed 2 times");
    }

    #[test]
    fn select_reindent_getter_dispatches_lisp_expr_and_c_modes() {
        assert!(core::ptr::fn_addr_eq(
            select_reindent_getter(true, true, false),
            get_expr_indent as unsafe extern "C" fn() -> i32
        ));
        assert!(core::ptr::fn_addr_eq(
            select_reindent_getter(true, false, true),
            get_lisp_indent as unsafe extern "C" fn() -> i32
        ));
        assert!(core::ptr::fn_addr_eq(
            select_reindent_getter(false, false, true),
            get_expr_indent as unsafe extern "C" fn() -> i32
        ));
        assert!(core::ptr::fn_addr_eq(
            select_reindent_getter(false, true, false),
            get_c_indent as unsafe extern "C" fn() -> i32
        ));
    }

    #[test]
    fn format_pos_info_message_formats_visual_normal_and_bom() {
        let ascii_counts = PosInfoCounts::from_array(&[2, 10, 8, 40, 8, 40, 0]);
        assert_eq!(
            format_pos_info_message(
                PosInfoMode::Visual {
                    cols: Some(4),
                    selected_lines: 3,
                },
                20,
                &ascii_counts,
            ),
            "Selected 4 Cols; 3 of 20 Lines; 2 of 10 Words; 8 of 40 Bytes"
        );

        let utf8_counts = PosInfoCounts::from_array(&[1, 5, 3, 10, 5, 16, 3]);
        assert_eq!(
            format_pos_info_message(
                PosInfoMode::Normal {
                    col: 2,
                    virtcol: 5,
                    line: 4,
                    line_len: 10,
                    tabsize: 10,
                },
                12,
                &utf8_counts,
            ),
            "Col 2-5 of 10; Line 4 of 12; Word 1 of 5; Char 3 of 10; Byte 5 of 16(+3 for BOM)"
        );
        assert_eq!(format_col_pair(4, 4), "4");
        assert_eq!(format_col_pair(4, 8), "4-8");
    }

    #[test]
    fn pos_info_dict_entries_switches_keys_for_visual_and_normal() {
        let counts = [1, 2, 3, 4, 5, 6];
        let visual = pos_info_dict_entries(true, &counts);
        assert_eq!(
            visual,
            [
                (c"words", 1),
                (c"chars", 2),
                (c"bytes", 3),
                (c"visual_bytes", 4),
                (c"visual_chars", 5),
                (c"visual_words", 6),
            ]
        );
        let normal = pos_info_dict_entries(false, &counts);
        assert_eq!(
            normal[3..],
            [
                (c"cursor_bytes", 4),
                (c"cursor_chars", 5),
                (c"cursor_words", 6),
            ]
        );
    }

    #[test]
    fn str2nr_flags_and_opfunc_motion_label_map_inputs() {
        assert_eq!(str2nr_flags(false, false, false), 0);
        assert_eq!(str2nr_flags(true, false, true), STR2NR_BIN | STR2NR_HEX);
        assert_eq!(
            str2nr_flags(true, true, true),
            STR2NR_BIN | STR2NR_OCT | STR2NR_HEX
        );

        assert_eq!(opfunc_motion_label(0), c"char");
        assert_eq!(opfunc_motion_label(1), c"line");
        assert_eq!(opfunc_motion_label(2), c"block");
        assert_eq!(opfunc_motion_label(99), c"block");
    }
}
