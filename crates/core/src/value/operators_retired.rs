//! Retired `ops.c` (`REOVIM_RUST_CORE`): all 27 non-static C entry points,
//! `reovim_ops_host`, and the file-scope statics and static callbacks previously owned by `ops.c`.
#![allow(non_upper_case_globals, non_snake_case, clippy::missing_safety_doc)]

use super::{
    BlockDef, OpsHost, RedoVisual, reovim_adjust_cursor_eol, reovim_block_prep,
    reovim_charwise_block_prep, reovim_clear_oparg, reovim_cursor_pos_info,
    reovim_did_set_operatorfunc, reovim_do_addsub, reovim_do_join, reovim_do_pending_operator,
    reovim_get_extra_op_char, reovim_get_op_char, reovim_get_op_type, reovim_get_region_bytecount,
    reovim_op_addsub, reovim_op_change, reovim_op_delete, reovim_op_insert, reovim_op_is_change,
    reovim_op_on_lines, reovim_op_shift, reovim_op_tilde, reovim_reset_lbr, reovim_restore_lbr,
    reovim_set_ref_in_opfunc, reovim_shift_line, reovim_skip_comment, reovim_swapchar,
};
use crate::value::{Callback, CallbackPayload, mbyte::Position};
use core::{
    ffi::{CStr, c_void},
    mem::{MaybeUninit, size_of},
    ptr,
};

#[repr(C)]
#[derive(Clone, Copy)]
struct CharInfo {
    value: i32,
    len: i32,
}

#[repr(C)]
#[derive(Clone, Copy)]
struct StrCharInfo {
    ptr: *mut u8,
    chr: CharInfo,
}

#[repr(C)]
#[derive(Clone, Copy)]
struct CharSize {
    width: i32,
    head: i32,
}

#[repr(C, align(8))]
struct CharsizeArg([u8; 256]);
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

#[allow(clashing_extern_declarations)]
unsafe extern "C-unwind" {
    static mut curbuf: *mut c_void;
    static mut curwin: *mut c_void;
    static p_sr: i32;
    static p_report: i64;
    static mut State: i32;
    static mut p_ri: i32;
    static mut restart_edit: i32;
    static mut finish_op: bool;
    static mut VIsual_select: bool;
    static mut VIsual_reselect: i32;
    static mut resel_VIsual_mode: i32;
    static mut resel_VIsual_vcol: i32;
    static mut resel_VIsual_line_count: i32;
    static KeyTyped: bool;
    static p_sol: i32;
    static mut motion_force: i32;
    static Insstart: Position;
    static mut VIsual: Position;
    static p_js: i32;
    static mut curbuf_splice_pending: i32;
    static mut disable_fold_update: i32;
    static mut VIsual_active: bool;
    static p_opfunc: *const u8;
    static mut VIsual_mode: i32;
    static mut redo_VIsual_busy: bool;
    static p_sel: *const u8;
    static p_fp: *const u8;
    static e_invarg: u8;
    static mut virtual_op: i32;

    static mut IObuff: u8;
    static cmdmod: u8;
    static p_cpo: *mut u8;
    static mut repeat_cmdline: *mut u8;
    static repeat_luaref: i32;
    static mut mouse_dragging: i32;
    static mut bangredo: bool;
    static e_modifiable: u8;
    static VIsual_select_reg: i32;
    static mut did_ai: bool;
    static mut ai_col: i32;
    static no_lines_msg: u8;
    static mut p_sbr: *mut u8;
    static empty_string_option: *mut u8;
    static mut p_shm: *mut u8;
    static p_ch: i64;
    static mut msg_scroll: bool;
    static mut can_si: bool;
    static got_int: bool;
    static utf8len_tab: [u8; 256];

    fn internal_error(where_: *const u8);
    fn u_save(top: i32, bot: i32) -> i32;
    fn get_cursor_line_ptr() -> *mut u8;
    fn preprocs_left() -> bool;
    fn beginline(flags: i32);
    fn foldOpenCursor();
    fn vim_snprintf(str_: *mut u8, str_m: usize, fmt: *const u8, ...) -> i32;
    fn msg_keep(s: *const u8, hl_id: i32, keep_tabs: bool, multiline: bool) -> bool;
    fn ml_get_len(lnum: i32) -> i32;
    fn changed_lines(
        buf: *mut c_void,
        lnum: i32,
        col: i32,
        lnume: i32,
        xtra: i32,
        do_buf_event: bool,
    );
    fn get_indent() -> i32;
    fn get_sw_value_indent(buf: *mut c_void, left: bool) -> i32;
    fn get_cursor_line_len() -> i32;
    fn utfc_ptr2len(p: *const u8) -> i32;
    fn init_charsize_arg(
        csarg: *mut CharsizeArg,
        wp: *mut c_void,
        lnum: i32,
        line: *mut u8,
    ) -> bool;
    fn charsize_fast(csarg: *mut CharsizeArg, cur: *const u8, vcol: i32, chr: i32) -> CharSize;
    fn charsize_regular(csarg: *mut CharsizeArg, cur: *const u8, vcol: i32, chr: i32) -> CharSize;
    fn utf_ptr2CharInfo_impl(p: *const u8, len: usize) -> i32;
    fn utfc_next_impl(cur: StrCharInfo) -> StrCharInfo;
    fn tabstop_fromto(
        start_col: i32,
        end_col: i32,
        ts_val: i32,
        vts: *const i32,
        ntabs: *mut i32,
        nspcs: *mut i32,
    );
    fn xmalloc(size: usize) -> *mut c_void;
    fn ml_replace(lnum: i32, line: *mut u8, copy: bool) -> i32;
    fn changed_bytes(lnum: i32, col: i32);
    fn extmark_splice_cols(
        buf: *mut c_void,
        start_row: i32,
        start_col: i32,
        old_col: i32,
        new_col: i32,
        undo: i32,
    );
    fn ml_get(lnum: i32) -> *mut u8;
    fn utf_head_off(base: *const u8, p: *const u8) -> i32;
    fn ml_get_buf_mut(buf: *mut c_void, lnum: i32) -> *mut u8;
    fn ins_char(c: i32);
    fn dec_cursor() -> i32;
    fn dec(lp: *mut Position) -> i32;
    fn inc(lp: *mut Position) -> i32;
    fn ml_get_pos_len(pos: *mut Position) -> i32;
    fn ml_get_pos(pos: *mut Position) -> *mut u8;
    fn redraw_curbuf_later(type_: i32);
    fn smsg(hl_id: i32, s: *const u8, ...);
    fn gchar_pos(pos: *mut Position) -> i32;
    fn mb_islower(c: i32) -> bool;
    fn mb_isupper(c: i32) -> bool;
    fn mb_toupper(c: i32) -> i32;
    fn mb_tolower(c: i32) -> i32;
    fn del_bytes(count: i32, fixpos_arg: bool, use_delcombine: bool) -> i32;
    fn utf_ptr2len(p: *const u8) -> i32;
    fn get_cursor_pos_ptr() -> *mut u8;
    fn gchar_cursor() -> i32;
    fn prep_redo(regname: i32, num: i32, cmd1: i32, cmd2: i32, cmd3: i32, cmd4: i32, cmd5: i32);
    fn prep_redo_num2(
        regname: i32,
        num1: i32,
        cmd1: i32,
        cmd2: i32,
        num2: i32,
        cmd3: i32,
        cmd4: i32,
        cmd5: i32,
    );
    fn vim_strchr(string: *const u8, c: i32) -> *mut u8;
    fn AppendToRedobuffLit(s: *const u8, len: i32);
    fn AppendToRedobuff(s: *const u8);
    fn AppendToRedobuffSpec(s: *const u8);
    fn ResetRedobuff();
    fn AppendNumberToRedobuff(n: i64);
    fn validate_virtcol(wp: *mut c_void);
    fn restore_visual_mode();
    fn unadjust_for_sel() -> bool;
    fn hasFolding(wp: *mut c_void, lnum: i32, firstp: *mut i32, lastp: *mut i32) -> bool;
    fn check_pos(buf: *mut c_void, pos: *mut Position);
    fn setmouse();
    fn may_clear_cmdline();
    fn vim_beep(val: u32);
    fn CancelRedo();
    fn op_yank(oap: *mut c_void, message: bool) -> i32;
    fn use_indentexpr_for_lisp() -> bool;
    fn op_reindent(oap: *mut c_void, how: unsafe extern "C-unwind" fn() -> i32);
    fn get_expr_indent() -> i32;
    fn get_lisp_indent() -> i32;
    fn get_c_indent() -> i32;
    fn op_formatexpr(oap: *mut c_void) -> i32;
    fn op_format(oap: *mut c_void, keep_cursor: bool);
    fn foldCreate(wp: *mut c_void, start: Position, end: Position);
    fn opFoldRange(start: Position, end: Position, opening: bool, recurse: bool, had_visual: bool);
    fn deleteFold(wp: *mut c_void, start: i32, end: i32, recursive: bool, had_visual: bool);
    fn clearopbeep(oap: *mut c_void);
    fn clearop(oap: *mut c_void);
    fn emsg(s: *const u8) -> bool;
    fn inindent(extra: i32) -> bool;
    fn valid_yank_reg(regname: i32, writing: bool) -> bool;
    fn beep_flush();
    fn get_yank_register(regname: i32, mode: i32) -> *mut c_void;
    fn op_yank_reg(oap: *mut c_void, message: bool, reg: *mut c_void, append: bool) -> i32;
    fn shift_delete_registers(y_append: bool);
    fn get_y_register(reg: i32) -> *mut c_void;
    fn set_clipboard(regname: i32, reg: *mut c_void);
    fn do_autocmd_textyankpost(oap: *mut c_void, reg: *mut c_void);
    fn del_lines(nlines: i32, undo: bool) -> i32;
    fn truncate_line(fixpos: bool);
    fn u_clearline(buf: *mut c_void);
    fn display_dollar(col: i32);
    fn msgmore(n: i32);
    fn utf_char2cells(c: i32) -> i32;
    fn utf_char2len(c: i32) -> i32;
    fn utf_char2bytes(c: i32, buf: *mut u8) -> i32;
    fn ml_append(lnum: i32, line: *mut u8, len: i32, newfile: bool) -> i32;
    fn appended_lines_mark(lnum: i32, count: i32);
    fn extmark_splice(
        buf: *mut c_void,
        start_row: i32,
        start_col: i32,
        old_row: i32,
        old_col: i32,
        old_byte: i64,
        new_row: i32,
        new_col: i32,
        new_byte: i64,
        undo: i32,
    );
    fn getviscol() -> i32;
    fn getviscol2(col: i32, coladd: i32) -> i32;
    fn coladvance_force(wcol: i32) -> i32;
    fn update_screen();
    fn getwhitecols_curline() -> i32;
    fn edit(cmdchar: i32, startln: bool, count: i32) -> i32;
    fn msg(s: *const u8, hl_id: i32) -> bool;
    fn get_fileformat(buf: *mut c_void) -> i32;
    fn getvcols(
        wp: *mut c_void,
        pos1: *mut Position,
        pos2: *mut Position,
        left: *mut i32,
        right: *mut i32,
    );
    fn os_breakcheck();
    fn bomb_size() -> i32;
    fn col_print(buf: *mut u8, buflen: usize, col: i32, vcol: i32);
    fn linetabsize_col(startcol: i32, s: *mut u8) -> i32;
    fn msg_start();
    fn tv_dict_add_nr(d: *mut c_void, key: *const u8, key_len: usize, nr: i64) -> i32;
    fn has_format_option(x: i32) -> bool;
    fn utf_ptr2char(p: *const u8) -> i32;
    fn utf_eat_space(cc: i32) -> bool;
    fn line_breakcheck();
    fn mark_col_adjust(
        lnum: i32,
        mincol: i32,
        lnum_amount: i32,
        col_amount: i32,
        spaces_removed: i32,
    );
    fn ml_replace_len(lnum: i32, line: *mut u8, len: usize, copy: bool) -> i32;
    fn check_cursor_col(wp: *mut c_void);
    fn del_char(fixpos: bool) -> i32;
    fn vim_str2nr(
        start: *const u8,
        prep: *mut i32,
        len: *mut i32,
        what: i32,
        nptr: *mut i64,
        unptr: *mut u64,
        maxlen: i32,
        strict: bool,
        overflow: *mut bool,
    );
    fn ins_str(s: *mut u8, slen: usize);
    fn may_do_si() -> bool;
    fn u_save_cursor() -> i32;
    fn inc_cursor() -> i32;
    fn getwhitecols(p: *const u8) -> i32;
    fn fix_indent();
    fn getvpos(wp: *mut c_void, pos: *mut Position, vcol: i32);
    fn check_cursor(wp: *mut c_void);
    fn xfree(ptr: *mut c_void);
    fn auto_format(trailblank: bool, prev_line: bool);
    fn decl(lp: *mut Position) -> i32;
    fn callback_call(
        cb: *mut Callback,
        argcount: i32,
        argv: *mut Typval,
        rettv: *mut Typval,
    ) -> bool;
    fn tv_clear(tv: *mut Typval);
    fn getvvcol(
        wp: *mut c_void,
        pos: *mut Position,
        start: *mut i32,
        cursor: *mut i32,
        end: *mut i32,
    );
    fn coladvance(wp: *mut c_void, wcol: i32) -> i32;
    fn stuffcharReadbuff(c: i32);
    fn stuffReadbuff(s: *const u8);
    fn stuffnumReadbuff(n: i64);
    fn get_equalprg() -> *const u8;
    fn get_last_leader_offset(line: *mut u8, flags: *mut *mut u8) -> i32;
    fn get_leader_len(
        line: *mut u8,
        flags: *mut *mut u8,
        backward: bool,
        include_space: bool,
    ) -> i32;
    fn option_set_callback_func(optval: *const u8, optcb: *mut Callback) -> i32;
    fn callback_free(callback: *mut Callback);
    fn set_ref_in_callback(
        callback: *mut Callback,
        copyID: i32,
        ht_stack: *mut c_void,
        list_stack: *mut c_void,
    ) -> bool;
    fn ml_get_buf_len(buf: *mut c_void, lnum: i32) -> i32;
    fn getvcol(
        wp: *mut c_void,
        pos: *mut Position,
        start: *mut i32,
        cursor: *mut i32,
        end: *mut i32,
    );
    fn change_indent(type_: i32, amount: i32, round: bool, call_changed_bytes: i32);
    fn set_indent(size: i32, flags: i32);
}

// Verified offsets and constants (from C build headers).
const WIN_BUFFER: usize = 8;
const WIN_CURSOR: usize = 136;
const WIN_CURSWANT: usize = 148;
const WIN_SET_CURSWANT: usize = 152;
const WIN_VIEW_WIDTH: usize = 504;
const WIN_VALID: usize = 540;
const WIN_VIRTCOL: usize = 596;
const WIN_P_LBR: usize = 944;
const WIN_VE_FLAGS: usize = 968;
const WIN_P_SBR: usize = 1064;

const BUF_ML_LINE_COUNT: usize = 8;
const BUF_ML_FLAGS: usize = 40;
const BUF_ML_LINE_TEXTLEN: usize = 44;
const BUF_CHANGEDTICK: usize = 224;
const BUF_LAST_CHANGEDTICK_I: usize = 256;
const BUF_VISUAL_START: usize = 1424;
const BUF_VISUAL_END: usize = 1436;
const BUF_VISUAL_MODE: usize = 1448;
const BUF_VISUAL_CURSWANT: usize = 1452;
const BUF_VISUAL_MODE_EVAL: usize = 1456;
const BUF_OP_START: usize = 7704;
const BUF_OP_START_ORIG: usize = 7716;
const BUF_OP_END: usize = 7728;
const BUF_P_AI: usize = 10108;
const BUF_P_BIN: usize = 10136;
const BUF_P_EOL: usize = 10380;
const BUF_P_FIXEOL: usize = 10384;
const BUF_P_ET: usize = 10388;
const BUF_P_INDE: usize = 10488;
const BUF_P_FP: usize = 10512;
const BUF_P_FEX: usize = 10520;
const BUF_P_LISP: usize = 10544;
const BUF_P_MA: usize = 10584;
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

static mut opfunc_cb: Callback = Callback {
    data: CallbackPayload {
        pointer: ptr::null_mut(),
    },
    kind: 0,
};

static mut reovim_redo_VIsual: RedoVisual = RedoVisual {
    rv_mode: 0,
    rv_line_count: 0,
    rv_vcol: 0,
    rv_count: 0,
    rv_arg: 0,
};

// Static callbacks previously owned by `ops.c`.

unsafe extern "C-unwind" fn reovim_ops_beginline_sol_fix() {
    unsafe { beginline(BL_SOL | BL_FIX) };
}

unsafe extern "C-unwind" fn reovim_ops_shift_message(line_count: i32, right: bool, amount: i32) {
    unsafe {
        let op = if right { s(c">") } else { s(c"<") };
        let msg_line_single = if amount == 1 {
            s(c"%lld line %sed %d time")
        } else {
            s(c"%lld line %sed %d times")
        };
        let msg_line_plural = if amount == 1 {
            s(c"%lld lines %sed %d time")
        } else {
            s(c"%lld lines %sed %d times")
        };
        let fmt = if line_count == 1 {
            msg_line_single
        } else {
            msg_line_plural
        };
        vim_snprintf(
            &raw mut IObuff,
            IOSIZE,
            fmt,
            i64::from(line_count),
            op,
            amount,
        );
        msg_keep(&raw const IObuff, 0, true, false);
    }
}

unsafe extern "C-unwind" fn reovim_ops_lockmarks() -> bool {
    unsafe { (*(&raw const cmdmod).add(CMOD_FLAGS).cast::<i32>() & CMOD_LOCKMARKS) != 0 }
}

unsafe extern "C-unwind" fn reovim_ops_changed_lines(lnum: i32, lnume: i32) {
    unsafe { changed_lines(curbuf, lnum, 0, lnume, 0, true) };
}

unsafe extern "C-unwind" fn reovim_ops_sw_value_indent(left: bool) -> i32 {
    unsafe { get_sw_value_indent(curbuf, left) }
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
        let lnum = (*field::<Position>(curwin, WIN_CURSOR)).line;
        let cstype = init_charsize_arg(csarg.as_mut_ptr(), curwin, lnum, textstart);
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
        let lnum = (*field::<Position>(curwin, WIN_CURSOR)).line;
        let cstype = init_charsize_arg(csarg.as_mut_ptr(), curwin, lnum, textstart);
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
        let cstype = init_charsize_arg(csarg.as_mut_ptr(), curwin, 0, textstart);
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
    unsafe { extmark_splice_cols(curbuf, row, col, old_col, new_col, K_EXTMARK_UNDO) };
}

unsafe extern "C-unwind" fn reovim_ops_line(lnum: i32) -> *mut u8 {
    unsafe { ml_get(lnum) }
}

unsafe extern "C-unwind" fn reovim_ops_line_mut(lnum: i32) -> *mut u8 {
    unsafe { ml_get_buf_mut(curbuf, lnum) }
}

unsafe extern "C-unwind" fn reovim_ops_splice_pending() -> bool {
    unsafe { curbuf_splice_pending != 0 }
}

unsafe extern "C-unwind" fn reovim_ops_pos_len(pos: *mut Position) -> i32 {
    unsafe { ml_get_pos_len(pos) }
}

unsafe extern "C-unwind" fn reovim_ops_pos_ptr(pos: *mut Position) -> *mut u8 {
    unsafe { ml_get_pos(pos) }
}

unsafe extern "C-unwind" fn reovim_ops_changed_lines_col(lnum: i32, col: i32, lnume: i32) {
    unsafe { changed_lines(curbuf, lnum, col, lnume, 0, true) };
}

unsafe extern "C-unwind" fn reovim_ops_redraw_inverted() {
    unsafe { redraw_curbuf_later(UPD_INVERTED) };
}

unsafe extern "C-unwind" fn reovim_ops_changed_message(line_count: i32) {
    unsafe {
        let fmt = if line_count == 1 {
            s(c"%lld line changed")
        } else {
            s(c"%lld lines changed")
        };
        smsg(0, fmt, i64::from(line_count));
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
        let f = crate::value::mbyte::retired::get_ve_flags(curwin);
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
            if vim_strchr(p_cpo, CPO_REDO).is_null() {
                AppendToRedobuffLit(*field::<*const u8>(p, CAP_SEARCHBUF), -1);
            }
            AppendToRedobuff(s(c"\n"));
        } else if cmdchar == i32::from(b':') || cmdchar == K_COMMAND {
            if repeat_cmdline.is_null() {
                ResetRedobuff();
            } else {
                if cmdchar == i32::from(b':') {
                    AppendToRedobuffLit(repeat_cmdline, -1);
                } else {
                    AppendToRedobuffSpec(repeat_cmdline);
                }
                AppendToRedobuff(s(c"\n"));
                xfree(repeat_cmdline.cast());
                repeat_cmdline = ptr::null_mut();
            }
        } else if cmdchar == K_LUA {
            AppendNumberToRedobuff(i64::from(repeat_luaref));
            AppendToRedobuff(s(c"\n"));
        }
    }
}

unsafe extern "C-unwind" fn reovim_ops_validated_virtcol() -> i32 {
    unsafe {
        validate_virtcol(curwin);
        *field::<i32>(curwin, WIN_VIRTCOL)
    }
}

unsafe extern "C-unwind" fn reovim_ops_save_visual_for_gv() {
    unsafe {
        *field::<Position>(curbuf, BUF_VISUAL_START) = VIsual;
        *field::<Position>(curbuf, BUF_VISUAL_END) = *field::<Position>(curwin, WIN_CURSOR);
        *field::<i32>(curbuf, BUF_VISUAL_MODE) = VIsual_mode;
        restore_visual_mode();
        *field::<i32>(curbuf, BUF_VISUAL_CURSWANT) = *field::<i32>(curwin, WIN_CURSWANT);
        *field::<i32>(curbuf, BUF_VISUAL_MODE_EVAL) = VIsual_mode;
    }
}

unsafe extern "C-unwind" fn reovim_ops_has_folding2(
    lnum: i32,
    firstp: *mut i32,
    lastp: *mut i32,
) -> bool {
    unsafe { hasFolding(curwin, lnum, firstp, lastp) }
}

unsafe extern "C-unwind" fn reovim_ops_invalidate_virtcol() {
    unsafe {
        *field::<i32>(curwin, WIN_VALID) &= !VALID_VIRTCOL;
    }
}

unsafe extern "C-unwind" fn reovim_ops_check_pos_curwin_buf(pos: *mut Position) {
    unsafe { check_pos(*field::<*mut c_void>(curwin, WIN_BUFFER), pos) };
}

unsafe extern "C-unwind" fn reovim_ops_visual_ended() {
    unsafe {
        setmouse();
        mouse_dragging = 0;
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
        *field::<i64>(curbuf, BUF_LAST_CHANGEDTICK_I) = *field::<i64>(curbuf, BUF_CHANGEDTICK);
    }
}

unsafe extern "C-unwind" fn reovim_ops_filter_redo() {
    unsafe {
        if !vim_strchr(p_cpo, CPO_FILTER).is_null() {
            AppendToRedobuff(s(c"!\r"));
        } else {
            bangredo = true;
        }
    }
}

unsafe extern "C-unwind" fn reovim_ops_op_reindent_internal(oap: *mut c_void) {
    unsafe {
        if *field::<i32>(curbuf, BUF_P_LISP) != 0 {
            if use_indentexpr_for_lisp() {
                op_reindent(oap, get_expr_indent);
            } else {
                op_reindent(oap, get_lisp_indent);
            }
            return;
        }
        let inde = *field::<*const u8>(curbuf, BUF_P_INDE);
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
    unsafe { **field::<*const u8>(curbuf, BUF_P_FEX) != 0 }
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
    unsafe { foldCreate(curwin, *start, *end) };
}

unsafe extern "C-unwind" fn reovim_ops_fold_range(
    start: *mut Position,
    end: *mut Position,
    opening: bool,
    recurse: bool,
    had_visual: bool,
) {
    unsafe { opFoldRange(*start, *end, opening, recurse, had_visual) };
}

unsafe extern "C-unwind" fn reovim_ops_fold_delete(
    start: i32,
    end: i32,
    recursive: bool,
    had_visual: bool,
) {
    unsafe { deleteFold(curwin, start, end, recursive, had_visual) };
}

unsafe extern "C-unwind" fn reovim_ops_clearopbeep(oap: *mut c_void) {
    unsafe { clearopbeep(oap) };
}

unsafe extern "C-unwind" fn reovim_ops_clearop(oap: *mut c_void) {
    unsafe { clearop(oap) };
}

unsafe extern "C-unwind" fn reovim_ops_modifiable() -> bool {
    unsafe { *field::<i32>(curbuf, BUF_P_MA) != 0 }
}

unsafe extern "C-unwind" fn reovim_ops_emsg_modifiable() {
    unsafe {
        emsg(&raw const e_modifiable);
    }
}

unsafe extern "C-unwind" fn reovim_ops_apply_visual_select_reg(p: *mut c_void) {
    unsafe {
        if VIsual_select && *field::<bool>(p, OP_IS_VISUAL) {
            *field::<i32>(p, OP_REGNAME) = VIsual_select_reg;
        }
    }
}

unsafe extern "C-unwind" fn reovim_ops_cpo_has(c: i32) -> bool {
    unsafe { !vim_strchr(p_cpo, c).is_null() }
}

unsafe extern "C-unwind" fn reovim_ops_delete_yank(p: *mut c_void) -> bool {
    unsafe {
        let regname = *field::<i32>(p, OP_REGNAME);
        if regname != i32::from(b'_') {
            let mut reg: *mut c_void = ptr::null_mut();
            let mut did_yank = false;
            let append = (i32::from(b'A')..=i32::from(b'Z')).contains(&regname);
            if regname != 0 {
                if !valid_yank_reg(regname, true) {
                    beep_flush();
                    return false;
                }
                reg = get_yank_register(regname, YREG_YANK);
                op_yank_reg(p, false, reg, append);
                did_yank = true;
            }
            let motion_type = *field::<i32>(p, OP_MOTION_TYPE);
            let line_count = *field::<i32>(p, OP_LINE_COUNT);
            let use_reg_one = *field::<bool>(p, OP_USE_REG_ONE);
            if motion_type == K_MT_LINE_WISE || line_count > 1 || use_reg_one {
                shift_delete_registers(append);
                reg = get_y_register(1);
                op_yank_reg(p, false, reg, false);
                did_yank = true;
            }
            if regname == 0 && motion_type != K_MT_LINE_WISE && line_count == 1 {
                reg = get_yank_register(i32::from(b'-'), YREG_YANK);
                op_yank_reg(p, false, reg, false);
                did_yank = true;
            }
            if did_yank || regname == 0 {
                if reg.is_null() {
                    std::process::abort();
                }
                set_clipboard(regname, reg);
                do_autocmd_textyankpost(p, reg);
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
        if *field::<i32>(curbuf, BUF_P_AI) != 0 {
            beginline(BL_WHITE);
            did_ai = true;
            ai_col = (*field::<Position>(curwin, WIN_CURSOR)).col;
        } else {
            beginline(0);
        }
    }
}

unsafe extern "C-unwind" fn reovim_ops_truncate_line(fixpos: bool) {
    unsafe { truncate_line(fixpos) };
}

unsafe extern "C-unwind" fn reovim_ops_u_clearline() {
    unsafe { u_clearline(curbuf) };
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
            curbuf,
            start_row,
            start_col,
            old_row,
            old_col,
            old_byte,
            new_row,
            new_col,
            new_byte,
            K_EXTMARK_UNDO,
        );
    }
}

unsafe extern "C-unwind" fn reovim_ops_update_screen() {
    unsafe { update_screen() };
}

unsafe extern "C-unwind" fn reovim_ops_coladvance_force_ve_all(vcol: i32) {
    unsafe {
        let ve = field::<u32>(curwin, WIN_VE_FLAGS);
        let old_ve_flags = *ve;
        *ve = K_OPT_VE_FLAG_ALL;
        coladvance_force(vcol);
        *ve = old_ve_flags;
    }
}

unsafe extern "C-unwind" fn reovim_ops_whitecols_curline() -> i32 {
    unsafe { getwhitecols_curline() }
}

unsafe extern "C-unwind" fn reovim_ops_edit_count(count: i32) {
    unsafe {
        edit(0, false, count);
    }
}

unsafe extern "C-unwind" fn reovim_ops_msg_no_lines() {
    unsafe {
        msg(&raw const no_lines_msg, 0);
    }
}

unsafe extern "C-unwind" fn reovim_ops_fileformat_dos() -> bool {
    unsafe { get_fileformat(curbuf) == EOL_DOS }
}

unsafe extern "C-unwind" fn reovim_ops_getvcols_no_showbreak(
    min_pos: *mut Position,
    max_pos: *mut Position,
    left: *mut i32,
    right: *mut i32,
) {
    unsafe {
        let saved_sbr = p_sbr;
        let w_sbr = field::<*mut u8>(curwin, WIN_P_SBR);
        let saved_w_sbr = *w_sbr;
        p_sbr = empty_string_option;
        *w_sbr = empty_string_option;
        getvcols(curwin, min_pos, max_pos, left, right);
        p_sbr = saved_sbr;
        *w_sbr = saved_w_sbr;
    }
}

unsafe extern "C-unwind" fn reovim_ops_block_prep_virtual(
    oap: *mut c_void,
    bdp: *mut BlockDef,
    lnum: i32,
) {
    unsafe {
        virtual_op = i32::from(crate::value::mbyte::retired::virtual_active(curwin));
        block_prep(oap, bdp, lnum, false);
        virtual_op = K_NONE;
    }
}

unsafe extern "C-unwind" fn reovim_ops_buf_no_eol() -> bool {
    unsafe {
        *field::<i32>(curbuf, BUF_P_EOL) == 0
            && (*field::<i32>(curbuf, BUF_P_BIN) != 0 || *field::<i32>(curbuf, BUF_P_FIXEOL) == 0)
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
        let ml_line_count = *field::<i32>(curbuf, BUF_ML_LINE_COUNT);

        if l_visual_active {
            if l_visual_mode == CTRL_V && *field::<i32>(curwin, WIN_CURSWANT) < MAXCOL {
                getvcols(
                    curwin,
                    min_pos,
                    max_pos,
                    &raw mut (*min_pos).col,
                    &raw mut (*max_pos).col,
                );
                let start_vcol = *field::<i32>(oap, OP_START_VCOL);
                let end_vcol = *field::<i32>(oap, OP_END_VCOL);
                let cols = i64::from(end_vcol) + 1 - i64::from(start_vcol);
                vim_snprintf(buf1.as_mut_ptr(), buf1.len(), s(c"%lld Cols; "), cols);
            } else {
                buf1[0] = 0;
            }
            if char_count_cursor == byte_count_cursor && char_count == byte_count {
                vim_snprintf(
                    &raw mut IObuff,
                    IOSIZE,
                    s(c"Selected %s%lld of %lld Lines; %lld of %lld Words; %lld of %lld Bytes"),
                    buf1.as_ptr(),
                    i64::from(line_count_selected),
                    i64::from(ml_line_count),
                    word_count_cursor,
                    word_count,
                    byte_count_cursor,
                    byte_count,
                );
            } else {
                vim_snprintf(
                    &raw mut IObuff,
                    IOSIZE,
                    s(c"Selected %s%lld of %lld Lines; %lld of %lld Words; %lld of %lld Chars; %lld of %lld Bytes"),
                    buf1.as_ptr(),
                    i64::from(line_count_selected),
                    i64::from(ml_line_count),
                    word_count_cursor,
                    word_count,
                    char_count_cursor,
                    char_count,
                    byte_count_cursor,
                    byte_count,
                );
            }
        } else {
            let p = get_cursor_line_ptr();
            validate_virtcol(curwin);
            let cur = *field::<Position>(curwin, WIN_CURSOR);
            let virtcol = *field::<i32>(curwin, WIN_VIRTCOL);
            col_print(buf1.as_mut_ptr(), buf1.len(), cur.col + 1, virtcol + 1);
            col_print(
                buf2.as_mut_ptr(),
                buf2.len(),
                get_cursor_line_len(),
                linetabsize_col(0, p),
            );
            if char_count_cursor == byte_count_cursor && char_count == byte_count {
                vim_snprintf(
                    &raw mut IObuff,
                    IOSIZE,
                    s(c"Col %s of %s; Line %lld of %lld; Word %lld of %lld; Byte %lld of %lld"),
                    buf1.as_ptr(),
                    buf2.as_ptr(),
                    i64::from(cur.line),
                    i64::from(ml_line_count),
                    word_count_cursor,
                    word_count,
                    byte_count_cursor,
                    byte_count,
                );
            } else {
                vim_snprintf(
                    &raw mut IObuff,
                    IOSIZE,
                    s(c"Col %s of %s; Line %lld of %lld; Word %lld of %lld; Char %lld of %lld; Byte %lld of %lld"),
                    buf1.as_ptr(),
                    buf2.as_ptr(),
                    i64::from(cur.line),
                    i64::from(ml_line_count),
                    word_count_cursor,
                    word_count,
                    char_count_cursor,
                    char_count,
                    byte_count_cursor,
                    byte_count,
                );
            }
        }
        if bom_count > 0 {
            let len = CStr::from_ptr((&raw const IObuff).cast()).to_bytes().len();
            vim_snprintf(
                (&raw mut IObuff).add(len),
                IOSIZE - len,
                s(c"(+%lld for BOM)"),
                bom_count,
            );
        }
        let p = p_shm;
        p_shm = s(c"").cast_mut();
        if p_ch < 1 {
            msg_start();
            msg_scroll = true;
        }
        msg(&raw const IObuff, 0);
        p_shm = p;
    }
}

unsafe extern "C-unwind" fn reovim_ops_pos_info_dict(
    d: *mut c_void,
    l_visual_active: bool,
    counts: *const i64,
) {
    unsafe {
        tv_dict_add_nr(d, s(c"words"), 5, *counts);
        tv_dict_add_nr(d, s(c"chars"), 5, *counts.add(1));
        tv_dict_add_nr(d, s(c"bytes"), 5, *counts.add(2));
        tv_dict_add_nr(
            d,
            if l_visual_active {
                s(c"visual_bytes")
            } else {
                s(c"cursor_bytes")
            },
            12,
            *counts.add(3),
        );
        tv_dict_add_nr(
            d,
            if l_visual_active {
                s(c"visual_chars")
            } else {
                s(c"cursor_chars")
            },
            12,
            *counts.add(4),
        );
        tv_dict_add_nr(
            d,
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
            curbuf,
            row,
            sumsize,
            1,
            removed,
            i64::from(removed) + 1,
            0,
            spaces,
            i64::from(spaces),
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
        *field::<i64>(curbuf, BUF_DELETED_BYTES2) = 0;
    }
}

unsafe extern "C-unwind" fn reovim_ops_cpo_joincol() -> bool {
    unsafe { !vim_strchr(p_cpo, CPO_JOINCOL).is_null() }
}

unsafe extern "C-unwind" fn reovim_ops_check_cursor_col() {
    unsafe { check_cursor_col(curwin) };
}

unsafe extern "C-unwind" fn reovim_ops_virtual_active() -> bool {
    unsafe { crate::value::mbyte::retired::virtual_active(curwin) }
}

unsafe extern "C-unwind" fn reovim_ops_del_char() {
    unsafe {
        del_char(false);
    }
}

unsafe extern "C-unwind" fn reovim_ops_visual_curswant_maxcol() -> bool {
    unsafe { *field::<i32>(curbuf, BUF_VISUAL_CURSWANT) == MAXCOL }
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
        *field::<bool>(curwin, WIN_SET_CURSWANT) = true;
    }
}

unsafe extern "C-unwind" fn reovim_ops_set_can_si() {
    unsafe {
        can_si = may_do_si();
    }
}

unsafe extern "C-unwind" fn reovim_ops_buf_empty() -> bool {
    unsafe { (*field::<i32>(curbuf, BUF_ML_FLAGS) & ML_EMPTY) != 0 }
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
    unsafe { getwhitecols(p) }
}

unsafe extern "C-unwind" fn reovim_ops_edit_insert() -> i32 {
    unsafe {
        let save_finish_op = finish_op;
        finish_op = false;
        let retval = edit(0, false, 1);
        finish_op = save_finish_op;
        retval
    }
}

unsafe extern "C-unwind" fn reovim_ops_got_int() -> bool {
    unsafe { got_int }
}

unsafe extern "C-unwind" fn reovim_ops_getvpos(pos: *mut Position, vcol: i32) {
    unsafe { getvpos(curwin, pos, vcol) };
}

unsafe extern "C-unwind" fn reovim_ops_check_cursor() {
    unsafe { check_cursor(curwin) };
}

unsafe extern "C-unwind" fn reovim_ops_auto_format() {
    unsafe { auto_format(false, true) };
}

unsafe extern "C-unwind" fn reovim_ops_addsub_message(change_cnt: i64) {
    unsafe {
        smsg(0, s(c"%lld lines changed"), change_cnt);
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
        let cstype = init_charsize_arg(csarg.as_mut_ptr(), curwin, lnum, line);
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
        let cstype = init_charsize_arg(csarg.as_mut_ptr(), curwin, lnum, line);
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
        let save_virtual_op = virtual_op;
        virtual_op = K_NONE;
        let save_finish_op = finish_op;
        finish_op = false;
        let mut rettv = MaybeUninit::<Typval>::uninit();
        if callback_call(&raw mut opfunc_cb, 1, argv.as_mut_ptr(), rettv.as_mut_ptr()) {
            tv_clear(rettv.as_mut_ptr());
        }
        virtual_op = save_virtual_op;
        finish_op = save_finish_op;
    }
}

unsafe extern "C-unwind" fn reovim_ops_mb_adjustpos(pos: *mut Position) {
    unsafe {
        crate::value::mbyte::retired::mark_mb_adjustpos(
            *field::<*mut c_void>(curwin, WIN_BUFFER),
            pos,
        )
    };
}

unsafe extern "C-unwind" fn reovim_ops_vvcol(pos: *mut Position, start: *mut i32, end: *mut i32) {
    unsafe { getvvcol(curwin, pos, start, ptr::null_mut(), end) };
}

unsafe extern "C-unwind" fn reovim_ops_coladvance(vcol: i32) {
    unsafe {
        coladvance(curwin, vcol);
    }
}

unsafe extern "C-unwind" fn reovim_ops_stuffnum(n: i32) {
    unsafe { stuffnumReadbuff(i64::from(n)) };
}

unsafe extern "C-unwind" fn reovim_ops_has_folding(lnum: i32, lastp: *mut i32) -> bool {
    unsafe { hasFolding(curwin, lnum, ptr::null_mut(), lastp) }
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
        *field::<i32>(curwin, WIN_VALID) &= !(VALID_WROW | VALID_WCOL | VALID_VIRTCOL);
    }
}

unsafe extern "C-unwind" fn reovim_ops_is_command_key(c: i32) -> bool {
    c == K_COMMAND
}

unsafe extern "C-unwind" fn reovim_ops_opfunc_set() -> bool {
    unsafe { option_set_callback_func(p_opfunc, &raw mut opfunc_cb) != 0 }
}

unsafe extern "C-unwind" fn reovim_ops_opfunc_free() {
    unsafe { callback_free(&raw mut opfunc_cb) };
}

unsafe extern "C-unwind" fn reovim_ops_opfunc_set_ref(copy_id: i32) -> bool {
    unsafe {
        set_ref_in_callback(
            &raw mut opfunc_cb,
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
    unsafe { getvcol(curwin, pos, cs, ptr::null_mut(), ce) };
}

unsafe extern "C-unwind" fn reovim_ops_cursor_vcol_width() -> i32 {
    unsafe {
        let mut scol = 0i32;
        let mut ecol = 0i32;
        getvcol(
            curwin,
            field::<Position>(curwin, WIN_CURSOR),
            &raw mut scol,
            ptr::null_mut(),
            &raw mut ecol,
        );
        ecol - scol + 1
    }
}

unsafe extern "C-unwind" fn reovim_ops_change_indent_set(amount: i32, call_changed_bytes: i32) {
    unsafe { change_indent(INDENT_SET, amount, false, call_changed_bytes) };
}

unsafe extern "C-unwind" fn reovim_ops_set_indent(size: i32, changed: bool) {
    unsafe { set_indent(size, if changed { SIN_CHANGED } else { 0 }) };
}

// SAFETY: `reovim_ops_host` is immutable and its pointers name process-lifetime objects.
unsafe impl Sync for OpsHost {}

#[unsafe(no_mangle)]
pub static reovim_ops_host: OpsHost = OpsHost {
    current_buf: &raw mut curbuf,
    current_win: &raw mut curwin,
    opchars: opchars.as_ptr().cast(),
    opchars_len: opchars.len(),
    shiftround: &raw const p_sr,
    report: &raw const p_report,
    state: &raw mut State,
    revins: &raw mut p_ri,
    win_cursor: WIN_CURSOR,
    op_start: OP_START,
    op_end: OP_END,
    op_motion_type: OP_MOTION_TYPE,
    op_line_count: OP_LINE_COUNT,
    op_type: OP_TYPE,
    buf_op_start: BUF_OP_START,
    buf_op_end: BUF_OP_END,
    buf_sw: BUF_P_SW,
    buf_ts: BUF_P_TS,
    buf_vts_array: BUF_P_VTS_ARRAY,
    internal_error,
    u_save,
    cursor_line: get_cursor_line_ptr,
    preprocs_left,
    beginline_sol_fix: reovim_ops_beginline_sol_fix,
    fold_open_cursor: foldOpenCursor,
    shift_message: reovim_ops_shift_message,
    lockmarks: reovim_ops_lockmarks,
    line_len: ml_get_len,
    changed_lines: reovim_ops_changed_lines,
    indent: get_indent,
    op_start_vcol: OP_START_VCOL,
    op_end_vcol: OP_END_VCOL,
    buf_et: BUF_P_ET,
    buf_visual_end: BUF_VISUAL_END,
    sw_value_indent: reovim_ops_sw_value_indent,
    block_prep: reovim_ops_block_prep,
    cursor_line_len: get_cursor_line_len,
    ptr2len: reovim_ops_ptr2len,
    white_right: reovim_ops_white_right,
    white_left: reovim_ops_white_left,
    verbatim_end: reovim_ops_verbatim_end,
    tabstop_fromto,
    xmalloc: reovim_ops_xmalloc,
    ml_replace: reovim_ops_ml_replace,
    changed_bytes,
    splice_cols: reovim_ops_splice_cols,
    line: reovim_ops_line,
    head_off: utf_head_off,
    op_inclusive: OP_INCLUSIVE,
    op_is_visual: OP_IS_VISUAL,
    buf_line_textlen: BUF_ML_LINE_TEXTLEN,
    restart_edit: &raw mut restart_edit,
    line_mut: reovim_ops_line_mut,
    splice_pending: reovim_ops_splice_pending,
    ins_char,
    dec_cursor,
    dec,
    inc,
    pos_len: reovim_ops_pos_len,
    pos_ptr: reovim_ops_pos_ptr,
    changed_lines_col: reovim_ops_changed_lines_col,
    redraw_inverted: reovim_ops_redraw_inverted,
    changed_message: reovim_ops_changed_message,
    gchar_pos,
    islower: mb_islower,
    isupper: mb_isupper,
    toupper: mb_toupper,
    tolower: mb_tolower,
    del_bytes: reovim_ops_del_bytes,
    char_len: reovim_ops_char_len,
    cursor_pos: get_cursor_pos_ptr,
    ve_state: reovim_ops_ve_state,
    gchar_cursor,
    op_regname: OP_REGNAME,
    op_end_adjusted: OP_END_ADJUSTED,
    op_excl_tr_ws: OP_EXCL_TR_WS,
    cap_oap: CAP_OAP,
    cap_nchar: CAP_NCHAR,
    cap_count0: CAP_COUNT0,
    cap_count1: CAP_COUNT1,
    cap_arg: CAP_ARG,
    cap_retval: CAP_RETVAL,
    redo_visual: &raw mut reovim_redo_VIsual,
    finish_op: (&raw mut finish_op).cast_const(),
    visual_select: &raw mut VIsual_select,
    visual_reselect: &raw mut VIsual_reselect,
    resel_visual_mode: &raw mut resel_VIsual_mode,
    resel_visual_vcol: &raw mut resel_VIsual_vcol,
    resel_visual_line_count: &raw mut resel_VIsual_line_count,
    key_typed: &raw const KeyTyped,
    startofline: &raw const p_sol,
    motion_force: &raw mut motion_force,
    is_lua_key: reovim_ops_is_lua_key,
    prep_redo,
    prep_redo_num2,
    redo_append_cmd: reovim_ops_redo_append_cmd,
    validated_virtcol: reovim_ops_validated_virtcol,
    save_visual_for_gv: reovim_ops_save_visual_for_gv,
    unadjust_for_sel,
    has_folding2: reovim_ops_has_folding2,
    invalidate_virtcol: reovim_ops_invalidate_virtcol,
    check_pos_curwin_buf: reovim_ops_check_pos_curwin_buf,
    visual_ended: reovim_ops_visual_ended,
    beep_cancel_redo: reovim_ops_beep_cancel_redo,
    op_yank: reovim_ops_op_yank,
    record_changedtick_i: reovim_ops_record_changedtick_i,
    filter_redo: reovim_ops_filter_redo,
    op_reindent_internal: reovim_ops_op_reindent_internal,
    has_formatexpr: reovim_ops_has_formatexpr,
    op_formatexpr: reovim_ops_op_formatexpr,
    op_format: reovim_ops_op_format,
    fold_create: reovim_ops_fold_create,
    fold_range: reovim_ops_fold_range,
    fold_delete: reovim_ops_fold_delete,
    clearopbeep: reovim_ops_clearopbeep,
    clearop: reovim_ops_clearop,
    op_motion_force: OP_MOTION_FORCE,
    modifiable: reovim_ops_modifiable,
    emsg_modifiable: reovim_ops_emsg_modifiable,
    apply_visual_select_reg: reovim_ops_apply_visual_select_reg,
    inindent,
    cpo_has: reovim_ops_cpo_has,
    delete_yank: reovim_ops_delete_yank,
    del_lines_undo: reovim_ops_del_lines_undo,
    beginline_for_change: reovim_ops_beginline_for_change,
    truncate_line: reovim_ops_truncate_line,
    u_clearline: reovim_ops_u_clearline,
    beginline,
    display_dollar,
    del_bytes_fix: reovim_ops_del_bytes_fix,
    msgmore,
    op_empty: OP_EMPTY,
    buf_op_start_orig: BUF_OP_START_ORIG,
    insstart: &raw const Insstart,
    char2cells: utf_char2cells,
    char2len: utf_char2len,
    char2bytes: utf_char2bytes,
    ml_append: reovim_ops_ml_append,
    appended_lines_mark,
    extmark_splice: reovim_ops_extmark_splice,
    getviscol,
    getviscol2,
    coladvance_force,
    update_screen: reovim_ops_update_screen,
    coladvance_force_ve_all: reovim_ops_coladvance_force_ve_all,
    whitecols_curline: reovim_ops_whitecols_curline,
    edit_count: reovim_ops_edit_count,
    visual: &raw mut VIsual,
    msg_no_lines: reovim_ops_msg_no_lines,
    fileformat_dos: reovim_ops_fileformat_dos,
    getvcols_no_showbreak: reovim_ops_getvcols_no_showbreak,
    os_breakcheck,
    block_prep_virtual: reovim_ops_block_prep_virtual,
    buf_no_eol: reovim_ops_buf_no_eol,
    bomb_size: reovim_ops_bomb_size,
    pos_info_message: reovim_ops_pos_info_message,
    pos_info_dict: reovim_ops_pos_info_dict,
    win_buffer: WIN_BUFFER,
    joinspaces: &raw const p_js,
    splice_pending_count: &raw mut curbuf_splice_pending,
    has_format_option,
    ptr2char: utf_ptr2char,
    eat_space: utf_eat_space,
    join_splice: reovim_ops_join_splice,
    line_breakcheck,
    mark_col_adjust,
    ml_replace_len: reovim_ops_ml_replace_len,
    del_lines: reovim_ops_del_lines,
    clear_deleted_bytes2: reovim_ops_clear_deleted_bytes2,
    cpo_joincol: reovim_ops_cpo_joincol,
    check_cursor_col: reovim_ops_check_cursor_col,
    buf_nf: BUF_P_NF,
    virtual_active: reovim_ops_virtual_active,
    beep_flush,
    del_char: reovim_ops_del_char,
    visual_curswant_maxcol: reovim_ops_visual_curswant_maxcol,
    str2nr: reovim_ops_str2nr,
    alpha_upper: reovim_ops_alpha_upper,
    ins_str,
    set_curswant: reovim_ops_set_curswant,
    disable_fold_update: &raw mut disable_fold_update,
    visual_active: &raw mut VIsual_active,
    set_can_si: reovim_ops_set_can_si,
    buf_empty: reovim_ops_buf_empty,
    u_save_cursor,
    op_delete: reovim_ops_op_delete,
    inc_cursor,
    coladvance_force_viscol: reovim_ops_coladvance_force_viscol,
    whitecols: reovim_ops_whitecols,
    fix_indent,
    edit_insert: reovim_ops_edit_insert,
    got_int: reovim_ops_got_int,
    getvpos: reovim_ops_getvpos,
    check_cursor: reovim_ops_check_cursor,
    xfree,
    auto_format: reovim_ops_auto_format,
    do_addsub,
    addsub_message: reovim_ops_addsub_message,
    block_scan_start: reovim_ops_block_scan_start,
    block_scan_end: reovim_ops_block_scan_end,
    operatorfunc: &raw const p_opfunc,
    emsg_opfunc_empty: reovim_ops_emsg_opfunc_empty,
    decl,
    opfunc_call: reovim_ops_opfunc_call,
    win_view_width: WIN_VIEW_WIDTH,
    win_curswant: WIN_CURSWANT,
    visual_mode: &raw mut VIsual_mode,
    redo_visual_busy: &raw mut redo_VIsual_busy,
    selection: &raw const p_sel,
    mb_adjustpos: reovim_ops_mb_adjustpos,
    vvcol: reovim_ops_vvcol,
    coladvance: reovim_ops_coladvance,
    buf_fp: BUF_P_FP,
    formatprg: &raw const p_fp,
    stuffchar: stuffcharReadbuff,
    stuff: stuffReadbuff,
    stuffnum: reovim_ops_stuffnum,
    has_folding: reovim_ops_has_folding,
    equalprg: reovim_ops_equalprg,
    last_leader_offset: get_last_leader_offset,
    leader_len: reovim_ops_leader_len,
    win_lbr: WIN_P_LBR,
    cap_cmdchar: CAP_CMDCHAR,
    buf_lines: BUF_ML_LINE_COUNT,
    op_size: OP_SIZE,
    e_invarg: &raw const e_invarg,
    virtual_op: &raw mut virtual_op,
    invalidate_cursor_cols: reovim_ops_invalidate_cursor_cols,
    is_command_key: reovim_ops_is_command_key,
    opfunc_set: reovim_ops_opfunc_set,
    opfunc_free: reovim_ops_opfunc_free,
    opfunc_set_ref: reovim_ops_opfunc_set_ref,
    buf_line_len: reovim_ops_buf_line_len,
    vcol_range: reovim_ops_vcol_range,
    cursor_vcol_width: reovim_ops_cursor_vcol_width,
    change_indent_set: reovim_ops_change_indent_set,
    set_indent: reovim_ops_set_indent,
};

// All 27 non-static C entry points of `ops.c`.

/// # Safety
/// Arguments satisfy the C `ops.c` contract.
#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn get_op_type(char1: i32, char2: i32) -> i32 {
    unsafe { reovim_get_op_type(char1, char2, &raw const reovim_ops_host) }
}

/// # Safety
/// Arguments satisfy the C `ops.c` contract.
#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn op_on_lines(op: i32) -> i32 {
    unsafe { reovim_op_on_lines(op, &raw const reovim_ops_host) }
}

/// # Safety
/// Arguments satisfy the C `ops.c` contract.
#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn op_is_change(op: i32) -> i32 {
    unsafe { reovim_op_is_change(op, &raw const reovim_ops_host) }
}

/// # Safety
/// Arguments satisfy the C `ops.c` contract.
#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn get_op_char(optype: i32) -> i32 {
    unsafe { reovim_get_op_char(optype, &raw const reovim_ops_host) }
}

/// # Safety
/// Arguments satisfy the C `ops.c` contract.
#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn get_extra_op_char(optype: i32) -> i32 {
    unsafe { reovim_get_extra_op_char(optype, &raw const reovim_ops_host) }
}

/// # Safety
/// Arguments satisfy the C `ops.c` contract.
#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn op_shift(oap: *mut c_void, curs_top: bool, amount: i32) {
    unsafe { reovim_op_shift(oap, curs_top, amount, &raw const reovim_ops_host) };
}

/// # Safety
/// Arguments satisfy the C `ops.c` contract.
#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn shift_line(
    left: bool,
    round: bool,
    amount: i32,
    call_changed_bytes: i32,
) {
    unsafe {
        reovim_shift_line(
            left,
            round,
            amount,
            call_changed_bytes,
            &raw const reovim_ops_host,
        )
    };
}

/// # Safety
/// Arguments satisfy the C `ops.c` contract.
#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn op_delete(oap: *mut c_void) -> i32 {
    unsafe { reovim_op_delete(oap, &raw const reovim_ops_host) }
}

/// # Safety
/// Arguments satisfy the C `ops.c` contract.
#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn op_tilde(oap: *mut c_void) {
    unsafe { reovim_op_tilde(oap, &raw const reovim_ops_host) };
}

/// # Safety
/// Arguments satisfy the C `ops.c` contract.
#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn swapchar(op_type: i32, pos: *mut Position) -> bool {
    unsafe { reovim_swapchar(op_type, pos, &raw const reovim_ops_host) }
}

/// # Safety
/// Arguments satisfy the C `ops.c` contract.
#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn op_insert(oap: *mut c_void, count1: i32) {
    unsafe { reovim_op_insert(oap, count1, &raw const reovim_ops_host) };
}

/// # Safety
/// Arguments satisfy the C `ops.c` contract.
#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn op_change(oap: *mut c_void) -> i32 {
    unsafe { reovim_op_change(oap, &raw const reovim_ops_host) }
}

/// # Safety
/// Arguments satisfy the C `ops.c` contract.
#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn adjust_cursor_eol() {
    unsafe { reovim_adjust_cursor_eol(&raw const reovim_ops_host) };
}

/// # Safety
/// Arguments satisfy the C `ops.c` contract.
#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn skip_comment(
    line: *mut u8,
    process: bool,
    include_space: bool,
    is_comment: *mut bool,
) -> *mut u8 {
    unsafe {
        reovim_skip_comment(
            line,
            process,
            include_space,
            is_comment,
            &raw const reovim_ops_host,
        )
    }
}

/// # Safety
/// Arguments satisfy the C `ops.c` contract.
#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn do_join(
    count: usize,
    insert_space: bool,
    save_undo: bool,
    use_formatoptions: bool,
    setmark: bool,
) -> i32 {
    unsafe {
        reovim_do_join(
            count,
            insert_space,
            save_undo,
            use_formatoptions,
            setmark,
            &raw const reovim_ops_host,
        )
    }
}

/// # Safety
/// Arguments satisfy the C `ops.c` contract.
#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn reset_lbr() -> bool {
    unsafe { reovim_reset_lbr(&raw const reovim_ops_host) }
}

/// # Safety
/// Arguments satisfy the C `ops.c` contract.
#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn restore_lbr(lbr_saved: bool) {
    unsafe { reovim_restore_lbr(lbr_saved, &raw const reovim_ops_host) };
}

/// # Safety
/// Arguments satisfy the C `ops.c` contract.
#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn block_prep(
    oap: *mut c_void,
    bdp: *mut BlockDef,
    lnum: i32,
    is_del: bool,
) {
    unsafe { reovim_block_prep(oap, bdp, lnum, is_del, &raw const reovim_ops_host) };
}

/// # Safety
/// Arguments satisfy the C `ops.c` contract.
#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn charwise_block_prep(
    start: Position,
    end: Position,
    bdp: *mut BlockDef,
    lnum: i32,
    inclusive: bool,
) {
    unsafe {
        reovim_charwise_block_prep(start, end, bdp, lnum, inclusive, &raw const reovim_ops_host)
    };
}

/// # Safety
/// Arguments satisfy the C `ops.c` contract.
#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn op_addsub(oap: *mut c_void, prenum1: i32, g_cmd: bool) {
    unsafe { reovim_op_addsub(oap, prenum1, g_cmd, &raw const reovim_ops_host) };
}

/// # Safety
/// Arguments satisfy the C `ops.c` contract.
#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn do_addsub(
    op_type: i32,
    pos: *mut Position,
    length: i32,
    prenum1: i32,
) -> bool {
    unsafe { reovim_do_addsub(op_type, pos, length, prenum1, &raw const reovim_ops_host) }
}

/// # Safety
/// Arguments satisfy the C `ops.c` contract.
#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn clear_oparg(oap: *mut c_void) {
    unsafe { reovim_clear_oparg(oap, &raw const reovim_ops_host) };
}

/// # Safety
/// Arguments satisfy the C `ops.c` contract.
#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn cursor_pos_info(dict: *mut c_void) {
    unsafe { reovim_cursor_pos_info(dict, &raw const reovim_ops_host) };
}

/// # Safety
/// Arguments satisfy the C `ops.c` contract.
#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn did_set_operatorfunc(args: *mut c_void) -> *const u8 {
    unsafe { reovim_did_set_operatorfunc(args, &raw const reovim_ops_host) }
}

/// # Safety
/// Arguments satisfy the C `ops.c` contract.
#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn set_ref_in_opfunc(copy_id: i32) -> bool {
    unsafe { reovim_set_ref_in_opfunc(copy_id, &raw const reovim_ops_host) }
}

/// # Safety
/// Arguments satisfy the C `ops.c` contract.
#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn do_pending_operator(
    cap: *mut c_void,
    old_col: i32,
    gui_yank: bool,
) {
    unsafe { reovim_do_pending_operator(cap, old_col, gui_yank, &raw const reovim_ops_host) };
}

/// # Safety
/// Arguments satisfy the C `ops.c` contract.
#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn get_region_bytecount(
    buf: *mut c_void,
    start_lnum: i32,
    end_lnum: i32,
    start_col: i32,
    end_col: i32,
) -> i64 {
    unsafe {
        reovim_get_region_bytecount(
            buf,
            start_lnum,
            end_lnum,
            start_col,
            end_col,
            &raw const reovim_ops_host,
        )
    }
}
