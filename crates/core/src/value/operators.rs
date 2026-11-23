//! Operators (ops.c).
use crate::value::mbyte::Position;
use core::ffi::c_void;
use core::ptr;

#[repr(C)]
pub struct OpsHost {
    pub current_buf: *mut *mut c_void,
    pub current_win: *mut *mut c_void,
    pub opchars: *const u8,
    pub opchars_len: usize,
    pub shiftround: *const i32,
    pub report: *const i64,
    pub state: *mut i32,
    pub revins: *mut i32,
    pub win_cursor: usize,
    pub op_start: usize,
    pub op_end: usize,
    pub op_motion_type: usize,
    pub op_line_count: usize,
    pub op_type: usize,
    pub buf_op_start: usize,
    pub buf_op_end: usize,
    pub buf_sw: usize,
    pub buf_ts: usize,
    pub buf_vts_array: usize,
    pub internal_error: unsafe extern "C-unwind" fn(*const u8),
    pub u_save: unsafe extern "C-unwind" fn(i32, i32) -> i32,
    pub cursor_line: unsafe extern "C-unwind" fn() -> *mut u8,
    pub preprocs_left: unsafe extern "C-unwind" fn() -> bool,
    pub beginline_sol_fix: unsafe extern "C-unwind" fn(),
    pub fold_open_cursor: unsafe extern "C-unwind" fn(),
    pub shift_message: unsafe extern "C-unwind" fn(i32, bool, i32),
    pub lockmarks: unsafe extern "C-unwind" fn() -> bool,
    pub line_len: unsafe extern "C-unwind" fn(i32) -> i32,
    pub changed_lines: unsafe extern "C-unwind" fn(i32, i32),
    pub indent: unsafe extern "C-unwind" fn() -> i32,
    pub op_start_vcol: usize,
    pub op_end_vcol: usize,
    pub buf_et: usize,
    pub buf_visual_end: usize,
    pub sw_value_indent: unsafe extern "C-unwind" fn(bool) -> i32,
    pub block_prep: unsafe extern "C-unwind" fn(*mut c_void, *mut BlockDef, i32, bool),
    pub cursor_line_len: unsafe extern "C-unwind" fn() -> i32,
    pub ptr2len: unsafe extern "C-unwind" fn(*const u8) -> i32,
    pub white_right: unsafe extern "C-unwind" fn(*mut u8, *mut i32, *mut i32) -> *mut u8,
    pub white_left: unsafe extern "C-unwind" fn(*mut u8, *mut u8, *mut i32) -> *mut u8,
    pub verbatim_end: unsafe extern "C-unwind" fn(*mut u8, *mut i32, i32) -> *mut u8,
    pub tabstop_fromto: unsafe extern "C-unwind" fn(i32, i32, i32, *const i32, *mut i32, *mut i32),
    pub xmalloc: unsafe extern "C-unwind" fn(usize) -> *mut u8,
    pub ml_replace: unsafe extern "C-unwind" fn(i32, *mut u8),
    pub changed_bytes: unsafe extern "C-unwind" fn(i32, i32),
    pub splice_cols: unsafe extern "C-unwind" fn(i32, i32, i32, i32),
    pub line: unsafe extern "C-unwind" fn(i32) -> *mut u8,
    pub head_off: unsafe extern "C-unwind" fn(*const u8, *const u8) -> i32,
    pub op_inclusive: usize,
    pub op_is_visual: usize,
    pub buf_line_textlen: usize,
    pub restart_edit: *const i32,
    pub line_mut: unsafe extern "C-unwind" fn(i32) -> *mut u8,
    pub splice_pending: unsafe extern "C-unwind" fn() -> bool,
    pub ins_char: unsafe extern "C-unwind" fn(i32),
    pub dec_cursor: unsafe extern "C-unwind" fn() -> i32,
    pub dec: unsafe extern "C-unwind" fn(*mut Position) -> i32,
    pub inc: unsafe extern "C-unwind" fn(*mut Position) -> i32,
    pub pos_len: unsafe extern "C-unwind" fn(*mut Position) -> i32,
    pub pos_ptr: unsafe extern "C-unwind" fn(*mut Position) -> *mut u8,
    pub changed_lines_col: unsafe extern "C-unwind" fn(i32, i32, i32),
    pub redraw_inverted: unsafe extern "C-unwind" fn(),
    pub changed_message: unsafe extern "C-unwind" fn(i32),
    pub gchar_pos: unsafe extern "C-unwind" fn(*mut Position) -> i32,
    pub islower: unsafe extern "C-unwind" fn(i32) -> bool,
    pub isupper: unsafe extern "C-unwind" fn(i32) -> bool,
    pub toupper: unsafe extern "C-unwind" fn(i32) -> i32,
    pub tolower: unsafe extern "C-unwind" fn(i32) -> i32,
    pub del_bytes: unsafe extern "C-unwind" fn(i32),
    pub char_len: unsafe extern "C-unwind" fn(*const u8) -> i32,
    pub cursor_pos: unsafe extern "C-unwind" fn() -> *mut u8,
    pub ve_state: unsafe extern "C-unwind" fn() -> u32,
    pub gchar_cursor: unsafe extern "C-unwind" fn() -> i32,
    pub block_scan_start: unsafe extern "C-unwind" fn(
        i32,
        *mut u8,
        i32,
        *mut BlockDef,
        *mut i32,
        *mut *mut u8,
    ) -> *mut u8,
    pub block_scan_end: unsafe extern "C-unwind" fn(
        i32,
        *mut u8,
        *mut u8,
        i32,
        *mut i32,
        *mut i32,
        *mut *mut u8,
    ) -> *mut u8,
    pub operatorfunc: *const *const u8,
    pub emsg_opfunc_empty: unsafe extern "C-unwind" fn(),
    pub decl: unsafe extern "C-unwind" fn(*mut Position) -> i32,
    pub opfunc_call: unsafe extern "C-unwind" fn(i32),
    pub win_view_width: usize,
    pub win_curswant: usize,
    pub visual_mode: *const i32,
    pub redo_visual_busy: *const bool,
    pub selection: *const *const u8,
    pub mb_adjustpos: unsafe extern "C-unwind" fn(*mut Position),
    pub vvcol: unsafe extern "C-unwind" fn(*mut Position, *mut i32, *mut i32),
    pub coladvance: unsafe extern "C-unwind" fn(i32),
    pub buf_fp: usize,
    pub formatprg: *const *const u8,
    pub stuffchar: unsafe extern "C-unwind" fn(i32),
    pub stuff: unsafe extern "C-unwind" fn(*const u8),
    pub stuffnum: unsafe extern "C-unwind" fn(i32),
    pub has_folding: unsafe extern "C-unwind" fn(i32, *mut i32) -> bool,
    pub equalprg: unsafe extern "C-unwind" fn() -> *const u8,
    pub last_leader_offset: unsafe extern "C-unwind" fn(*mut u8, *mut *mut u8) -> i32,
    pub leader_len: unsafe extern "C-unwind" fn(*mut u8, *mut *mut u8, bool) -> i32,
    pub win_lbr: usize,
    pub cap_cmdchar: usize,
    pub buf_lines: usize,
    pub op_size: usize,
    pub e_invarg: *const u8,
    pub virtual_op: *const i32,
    pub invalidate_cursor_cols: unsafe extern "C-unwind" fn(),
    pub is_command_key: unsafe extern "C-unwind" fn(i32) -> bool,
    pub opfunc_set: unsafe extern "C-unwind" fn() -> bool,
    pub opfunc_free: unsafe extern "C-unwind" fn(),
    pub opfunc_set_ref: unsafe extern "C-unwind" fn(i32) -> bool,
    pub buf_line_len: unsafe extern "C-unwind" fn(*mut c_void, i32) -> i32,
    pub vcol_range: unsafe extern "C-unwind" fn(*mut Position, *mut i32, *mut i32),
    pub cursor_vcol_width: unsafe extern "C-unwind" fn() -> i32,
    pub change_indent_set: unsafe extern "C-unwind" fn(i32, i32),
    pub set_indent: unsafe extern "C-unwind" fn(i32, bool),
}
const _: () = assert!(core::mem::size_of::<OpsHost>() == 112 * 8);
macro_rules! export {
    ($symbol:ident,$kernel:ident,($($arg:ident:$ty:ty),*) -> $ret:ty) => {
        /// # Safety
        /// Borrowed editor objects, options, and arguments satisfy the pinned C contract.
        #[unsafe(no_mangle)]
        pub unsafe extern "C-unwind" fn $symbol($($arg:$ty,)*host:*const OpsHost) -> $ret {
            unsafe { $kernel(&*host,$($arg),*) }
        }
    };
}
#[allow(dead_code)]
unsafe fn field<T>(p: *mut c_void, offset: usize) -> *mut T {
    unsafe { p.cast::<u8>().add(offset).cast() }
}
#[allow(dead_code)]
unsafe fn load<T: Copy>(p: *mut c_void, offset: usize) -> T {
    unsafe { ptr::read(field(p, offset)) }
}

const OP_YANK: i32 = 2;
const OP_LSHIFT: i32 = 4;
const OP_RSHIFT: i32 = 5;
const OP_TILDE: i32 = 7;
const OP_REPLACE: i32 = 16;
const OP_NR_ADD: i32 = 28;
const OP_NR_SUB: i32 = 29;
const OPF_LINES: i32 = 1; // operator always works on lines
const OPF_CHANGE: i32 = 2; // operator changes text
const MT_BLOCK_WISE: i32 = 2;
const VREPLACE_FLAG: i32 = 0x200;
const CTRL_A: i32 = 1;
const CTRL_X: i32 = 24;

unsafe fn cursor(h: &OpsHost) -> *mut Position {
    unsafe { field(*h.current_win, h.win_cursor) }
}
unsafe fn opchar(h: &OpsHost, op: i32, index: usize) -> i32 {
    unsafe { i32::from(*h.opchars.offset(op as isize * 3).add(index) as i8) }
}
fn trim_to_int(n: i64) -> i32 {
    n.clamp(i64::from(i32::MIN), i64::from(i32::MAX)) as i32
}

/// Translate a command name into an operator type.
/// Must only be called with a valid operator name!
unsafe fn get_op_type(h: &OpsHost, char1: i32, char2: i32) -> i32 {
    unsafe {
        if char1 == i32::from(b'r') {
            // ignore second character
            return OP_REPLACE;
        }
        if char1 == i32::from(b'~') {
            // when tilde is an operator
            return OP_TILDE;
        }
        if char1 == i32::from(b'g') && char2 == CTRL_A {
            // add
            return OP_NR_ADD;
        }
        if char1 == i32::from(b'g') && char2 == CTRL_X {
            // subtract
            return OP_NR_SUB;
        }
        if char1 == i32::from(b'z') && char2 == i32::from(b'y') {
            // OP_YANK
            return OP_YANK;
        }
        let mut i = 0;
        loop {
            if opchar(h, i, 0) == char1 && opchar(h, i, 1) == char2 {
                break;
            }
            if i == h.opchars_len as i32 - 1 {
                (h.internal_error)(c"get_op_type()".as_ptr().cast());
                break;
            }
            i += 1;
        }
        i
    }
}
export!(reovim_get_op_type,get_op_type,(char1:i32,char2:i32) -> i32);

/// @return  true if operator "op" always works on whole lines.
unsafe fn op_on_lines(h: &OpsHost, op: i32) -> i32 {
    unsafe { opchar(h, op, 2) & OPF_LINES }
}
export!(reovim_op_on_lines,op_on_lines,(op:i32) -> i32);

/// @return  true if operator "op" changes text.
unsafe fn op_is_change(h: &OpsHost, op: i32) -> i32 {
    unsafe { opchar(h, op, 2) & OPF_CHANGE }
}
export!(reovim_op_is_change,op_is_change,(op:i32) -> i32);

/// Get first operator command character.
unsafe fn get_op_char(h: &OpsHost, optype: i32) -> i32 {
    unsafe { opchar(h, optype, 0) }
}
export!(reovim_get_op_char,get_op_char,(optype:i32) -> i32);

/// Get second operator command character.
unsafe fn get_extra_op_char(h: &OpsHost, optype: i32) -> i32 {
    unsafe { opchar(h, optype, 1) }
}
export!(reovim_get_extra_op_char,get_extra_op_char,(optype:i32) -> i32);

/// handle a shift operation
unsafe fn op_shift(h: &OpsHost, oap: *mut c_void, curs_top: bool, amount: i32) {
    unsafe {
        let cur = cursor(h);
        let start: Position = load(oap, h.op_start);
        let end: Position = load(oap, h.op_end);
        let motion_type: i32 = load(oap, h.op_motion_type);
        let line_count: i32 = load(oap, h.op_line_count);
        let op_type: i32 = load(oap, h.op_type);
        let mut block_col = 0;

        if (h.u_save)(start.line - 1, end.line + 1) == 0 {
            return;
        }

        if motion_type == MT_BLOCK_WISE {
            block_col = (*cur).col;
        }

        let mut i = line_count - 1;
        while i >= 0 {
            let first_char = *(h.cursor_line)();
            if first_char == 0 {
                // empty line
                (*cur).col = 0;
            } else if motion_type == MT_BLOCK_WISE {
                shift_block(h, oap, amount);
            } else if first_char != b'#' || !(h.preprocs_left)() {
                // Move the line right if it doesn't start with '#', 'smartindent'
                // isn't set or 'cindent' isn't set or '#' isn't in 'cino'.
                shift_line(h, op_type == OP_LSHIFT, *h.shiftround != 0, amount, 0);
            }
            (*cur).line += 1;
            i -= 1;
        }

        if motion_type == MT_BLOCK_WISE {
            (*cur).line = start.line;
            (*cur).col = block_col;
        } else if curs_top {
            // put cursor on first line, for ">>"
            (*cur).line = start.line;
            (h.beginline_sol_fix)(); // shift_line() may have set cursor.col
        } else {
            (*cur).line -= 1; // put cursor on last line, for ":>"
        }

        // The cursor line is not in a closed fold
        (h.fold_open_cursor)();

        if i64::from(line_count) > *h.report {
            (h.shift_message)(line_count, op_type == OP_RSHIFT, amount);
        }

        // Set "'[" and "']" marks.
        if !(h.lockmarks)() {
            let b = *h.current_buf;
            *field::<Position>(b, h.buf_op_start) = start;
            let op_end = field::<Position>(b, h.buf_op_end);
            (*op_end).line = end.line;
            (*op_end).col = (h.line_len)(end.line);
            if (*op_end).col > 0 {
                (*op_end).col -= 1;
            }
        }

        (h.changed_lines)(start.line, end.line + 1);
    }
}
export!(reovim_op_shift,op_shift,(oap:*mut c_void,curs_top:bool,amount:i32) -> ());

/// Return the tabstop width at the index of the variable tabstop array.  If an
/// index greater than the length of the array is given, the last tabstop width
/// in the array is returned.
unsafe fn get_vts(vts_array: *const i32, index: i32) -> i32 {
    unsafe {
        if index < 1 {
            0
        } else if index <= *vts_array {
            *vts_array.offset(index as isize)
        } else {
            *vts_array.offset(*vts_array as isize)
        }
    }
}
/// # Safety
/// "vts_array" is a 'vartabstop' array with its length in element 0.
#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn reovim_get_vts(
    vts_array: *const i32,
    index: i32,
    _host: *const OpsHost,
) -> i32 {
    unsafe { get_vts(vts_array, index) }
}

/// Return the sum of all the tabstops through the index-th.
unsafe fn get_vts_sum(vts_array: *const i32, index: i32) -> i32 {
    unsafe {
        let mut sum = 0i32;
        let mut i = 1;

        // Perform the summation for indices within the actual array.
        while i <= index && i <= *vts_array {
            sum = sum.wrapping_add(*vts_array.offset(i as isize));
            i += 1;
        }

        // Add tabstops whose indices exceed the actual array.
        if i <= index {
            sum = sum.wrapping_add(
                (*vts_array.offset(*vts_array as isize)).wrapping_mul(index - *vts_array),
            );
        }

        sum
    }
}
/// # Safety
/// "vts_array" is a 'vartabstop' array with its length in element 0.
#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn reovim_get_vts_sum(
    vts_array: *const i32,
    index: i32,
    _host: *const OpsHost,
) -> i32 {
    unsafe { get_vts_sum(vts_array, index) }
}

/// @param left    true if shift is to the left
/// @param round   true if new indent is to be to a tabstop
/// @param amount  number of shifts
/// @param sw_val  shift width value
unsafe fn get_new_sw_indent(
    h: &OpsHost,
    left: bool,
    round: bool,
    mut amount: i64,
    sw_val: i64,
) -> i64 {
    unsafe {
        let mut count = i64::from((h.indent)());

        if round {
            // round off indent
            let mut i = i64::from(trim_to_int(count / sw_val)); // number of p_sw rounded down
            let j = i64::from(trim_to_int(count % sw_val)); // extra spaces
            if j != 0 && left {
                // first remove extra spaces
                amount -= 1;
            }
            if left {
                i = (i - amount).max(0);
            } else {
                i += amount;
            }
            count = i.wrapping_mul(sw_val);
        } else {
            // original vi indent
            if left {
                count = (count - sw_val.wrapping_mul(amount)).max(0);
            } else {
                count += sw_val.wrapping_mul(amount);
            }
        }

        count
    }
}
export!(reovim_get_new_sw_indent,get_new_sw_indent,(left:bool,round:bool,amount:i64,sw_val:i64) -> i64);

/// @param left       true if shift is to the left
/// @param round      true if new indent is to be to a tabstop
/// @param amount     number of shifts
/// @param vts_array  variable tabstop array
unsafe fn get_new_vts_indent(
    h: &OpsHost,
    left: bool,
    round: bool,
    amount: i32,
    vts_array: *mut i32,
) -> i64 {
    unsafe {
        let mut indent = i64::from((h.indent)());
        let mut vtsi = 0;
        let mut vts_indent = 0i32;
        let mut ts = 0; // Silence uninitialized variable warning.

        // Find the tabstop at or to the left of the current indent.
        while i64::from(vts_indent) <= indent {
            vtsi += 1;
            ts = get_vts(vts_array, vtsi);
            vts_indent = vts_indent.wrapping_add(ts);
        }
        vts_indent = vts_indent.wrapping_sub(ts);
        vtsi -= 1;

        // Extra indent spaces to the right of the tabstop
        let offset = indent - i64::from(vts_indent);

        if round {
            if left {
                if offset == 0 {
                    indent = i64::from(get_vts_sum(vts_array, vtsi - amount));
                } else {
                    indent = i64::from(get_vts_sum(vts_array, vtsi - (amount - 1)));
                }
            } else {
                indent = i64::from(get_vts_sum(vts_array, vtsi + amount));
            }
        } else if left {
            if amount > vtsi {
                indent = 0;
            } else {
                indent = i64::from(get_vts_sum(vts_array, vtsi - amount)) + offset;
            }
        } else {
            indent = i64::from(get_vts_sum(vts_array, vtsi + amount)) + offset;
        }

        indent
    }
}
export!(reovim_get_new_vts_indent,get_new_vts_indent,(left:bool,round:bool,amount:i32,vts_array:*mut i32) -> i64);

/// Shift the current line 'amount' shiftwidth(s) left (if 'left' is true) or
/// right.
///
/// The rules for choosing a shiftwidth are:  If 'shiftwidth' is non-zero, use
/// 'shiftwidth'; else if 'vartabstop' is not empty, use 'vartabstop'; else use
/// 'tabstop'.
unsafe fn shift_line(h: &OpsHost, left: bool, round: bool, amount: i32, call_changed_bytes: i32) {
    unsafe {
        let b = *h.current_buf;
        let sw_val: i64 = load(b, h.buf_sw);
        let ts_val: i64 = load(b, h.buf_ts);
        let vts_array: *mut i32 = load(b, h.buf_vts_array);

        let count = if sw_val != 0 {
            // 'shiftwidth' is not zero; use it as the shift size.
            get_new_sw_indent(h, left, round, i64::from(amount), sw_val)
        } else if vts_array.is_null() || *vts_array == 0 {
            // 'shiftwidth' is zero and 'vartabstop' is empty; use 'tabstop' as the
            // shift size.
            get_new_sw_indent(h, left, round, i64::from(amount), ts_val)
        } else {
            // 'shiftwidth' is zero and 'vartabstop' is defined; use 'vartabstop'
            // to determine the new indent.
            get_new_vts_indent(h, left, round, amount, vts_array)
        };

        // Set new indent
        if (*h.state & VREPLACE_FLAG) != 0 {
            (h.change_indent_set)(trim_to_int(count), call_changed_bytes);
        } else {
            (h.set_indent)(trim_to_int(count), call_changed_bytes != 0);
        }
    }
}
export!(reovim_shift_line,shift_line,(left:bool,round:bool,amount:i32,call_changed_bytes:i32) -> ());

/// struct block_def
#[repr(C)]
pub struct BlockDef {
    startspaces: i32,
    endspaces: i32,
    textlen: i32,
    textstart: *mut u8,
    textcol: i32,
    start_vcol: i32,
    end_vcol: i32,
    is_short: i32,
    is_max: i32,
    is_one_char: i32,
    pre_whitesp: i32,
    pre_whitesp_c: i32,
    end_char_vcols: i32,
    start_char_vcols: i32,
}
const MODE_INSERT: i32 = 0x10;
const TAB: u8 = b'\t';

unsafe fn strlen(p: *const u8) -> usize {
    unsafe {
        let mut n = 0;
        while *p.add(n) != 0 {
            n += 1;
        }
        n
    }
}

/// Shift one line of the current block one shiftwidth right or left.
/// Leaves cursor on first character in block.
unsafe fn shift_block(h: &OpsHost, oap: *mut c_void, amount: i32) {
    unsafe {
        let cur = cursor(h);
        let b = *h.current_buf;
        let left = load::<i32>(oap, h.op_type) == OP_LSHIFT;
        let oldstate = *h.state;
        let newp: *mut u8;
        let oldcol = (*cur).col;
        let sw_val = (h.sw_value_indent)(left);
        let ts_val = load::<i64>(b, h.buf_ts) as i32;
        let mut bd: BlockDef = core::mem::zeroed();
        let old_p_ri = *h.revins;

        *h.revins = 0; // don't want revins in indent

        *h.state = MODE_INSERT; // don't want MODE_REPLACE for State
        (h.block_prep)(oap, &raw mut bd, (*cur).line, true);
        if bd.is_short != 0 {
            return;
        }

        // total is number of screen columns to be inserted/removed
        let mut total = (amount as u32).wrapping_mul(sw_val as u32) as i32;
        // A zero "sw_val" divides to zero here, as the C division does on arm64
        // (no trap), so the shift is skipped instead of panicking.
        if total.checked_div(sw_val).unwrap_or(0) != amount {
            return; // multiplication overflow
        }

        let oldp = (h.cursor_line)();
        let old_line_len = (h.cursor_line_len)();

        let startcol;
        let oldlen;
        let newlen;

        if !left {
            //  1. Get start vcol
            //  2. Total ws vcols
            //  3. Divvy into TABs & spp
            //  4. Construct new string
            total += bd.pre_whitesp; // all virtual WS up to & incl a split TAB
            let mut ws_vcol = bd.start_vcol - bd.pre_whitesp;
            let old_textstart = bd.textstart;
            if bd.startspaces != 0 {
                if (h.ptr2len)(bd.textstart) == 1 {
                    bd.textstart = bd.textstart.add(1);
                } else {
                    ws_vcol = 0;
                    bd.startspaces = 0;
                }
            }

            // TODO(vim): is passing bd.textstart for start of the line OK?
            let mut vcol = bd.start_vcol;
            bd.textstart = (h.white_right)(bd.textstart, &raw mut vcol, &raw mut total);
            bd.start_vcol = vcol;

            let mut tabs = 0;
            let mut spaces = 0;
            // OK, now total=all the VWS reqd, and textstart points at the 1st
            // non-ws char in the block.
            if load::<i32>(b, h.buf_et) == 0 {
                (h.tabstop_fromto)(
                    ws_vcol,
                    ws_vcol + total,
                    ts_val,
                    load(b, h.buf_vts_array),
                    &raw mut tabs,
                    &raw mut spaces,
                );
            } else {
                spaces = total;
            }

            // if we're splitting a TAB, let's make sure everything before it is
            // whitespace
            let col_pre = bd.pre_whitesp_c - i32::from(bd.startspaces != 0);
            bd.textcol -= col_pre;

            let new_line_len =
                bd.textcol + tabs + spaces + (old_line_len - bd.textstart.offset_from(oldp) as i32);
            newp = (h.xmalloc)(new_line_len as usize + 1);
            ptr::copy(oldp, newp, bd.textcol as usize);
            startcol = bd.textcol;
            oldlen = bd.textstart.offset_from(old_textstart) as i32 + col_pre;
            newlen = tabs + spaces;
            ptr::write_bytes(newp.offset(bd.textcol as isize), TAB, tabs as usize);
            ptr::write_bytes(
                newp.offset((bd.textcol + tabs) as isize),
                b' ',
                spaces as usize,
            );
            // Note that STRMOVE() copies the trailing NUL.
            ptr::copy(
                bd.textstart,
                newp.offset((bd.textcol + tabs + spaces) as isize),
                strlen(bd.textstart) + 1,
            );
        } else {
            // left
            // The character column position of the beginning of the block is
            // the first non-white character after the block's start.
            let mut non_white = bd.textstart;

            // Firstly, let's find the first non-whitespace character that is
            // displayed after the block's start column and the character's column
            // number. Also, let's calculate the width of all the whitespace
            // characters that are displayed in the block and precede the searched
            // non-whitespace character.

            // If "bd.startspaces" is set, "bd.textstart" points to the character,
            // the part of which is displayed at the block's beginning. Let's start
            // searching from the next character.
            if bd.startspaces != 0 {
                non_white = non_white.add((h.ptr2len)(non_white) as usize);
            }

            // The first character is the non-white character's virtual column.
            let mut non_white_col = bd.start_vcol;
            non_white = (h.white_left)(bd.textstart, non_white, &raw mut non_white_col);

            let block_space_width = non_white_col - load::<i32>(oap, h.op_start_vcol);
            // We will shift by "total" or "block_space_width", whichever is less.
            let shift_amount = block_space_width.min(total);
            // The column to which we will shift the text.
            let destination_col = non_white_col - shift_amount;

            // Now let's find out how much of the beginning of the line we can
            // reuse without modification.
            let mut verbatim_copy_width = bd.start_vcol;

            // If "bd.startspaces" is set, "bd.textstart" points to the character
            // preceding the block. We have to subtract its width to obtain its
            // column number.
            if bd.startspaces != 0 {
                verbatim_copy_width -= bd.start_char_vcols;
            }
            let verbatim_copy_end =
                (h.verbatim_end)(bd.textstart, &raw mut verbatim_copy_width, destination_col);

            // If "destination_col" is different from the width of the initial
            // part of the line that will be copied, it means we encountered a tab
            // character, which we will have to partly replace with spaces.
            let fill = destination_col - verbatim_copy_width;

            let fixedlen = verbatim_copy_end.offset_from(oldp) as i32;
            // The replacement line will consist of:
            // - the beginning of the original line up to "verbatim_copy_end",
            // - "fill" number of spaces,
            // - the rest of the line, pointed to by non_white.
            let new_line_len =
                fixedlen + fill + (old_line_len - non_white.offset_from(oldp) as i32);

            newp = (h.xmalloc)(new_line_len as usize + 1);
            startcol = fixedlen;
            oldlen = bd.textcol + non_white.offset_from(bd.textstart) as i32 - fixedlen;
            newlen = fill;
            ptr::copy(oldp, newp, fixedlen as usize);
            ptr::write_bytes(newp.offset(fixedlen as isize), b' ', fill as usize);
            // Note that STRMOVE() copies the trailing NUL.
            ptr::copy(
                non_white,
                newp.offset((fixedlen + fill) as isize),
                strlen(non_white) + 1,
            );
        }
        // replace the line
        (h.ml_replace)((*cur).line, newp);
        (h.changed_bytes)((*cur).line, bd.textcol);
        (h.splice_cols)((*cur).line - 1, startcol, oldlen, newlen);
        *h.state = oldstate;
        (*cur).col = oldcol;
        *h.revins = old_p_ri;
    }
}
export!(reovim_shift_block,shift_block,(oap:*mut c_void,amount:i32) -> ());

/// Insert string "s" (b_insert ? before : after) block :AKelly
/// Caller must prepare for undo.
unsafe fn block_insert(
    h: &OpsHost,
    oap: *mut c_void,
    s: *const u8,
    slen: usize,
    b_insert: bool,
    bdp: *mut BlockDef,
) {
    unsafe {
        let b = *h.current_buf;
        let start: Position = load(oap, h.op_start);
        let end: Position = load(oap, h.op_end);
        let mut ts_val;
        let mut count = 0; // extra spaces to replace a cut TAB
        let mut spaces = 0; // non-zero if cutting a TAB
        let mut offset; // pointer along new line
        let oldstate = *h.state;
        *h.state = MODE_INSERT; // don't want MODE_REPLACE for State

        let mut lnum = start.line + 1;
        while lnum <= end.line {
            'body: {
                (h.block_prep)(oap, bdp, lnum, true);
                if (*bdp).is_short != 0 && b_insert {
                    break 'body; // OP_INSERT, line ends before block start
                }

                let mut oldp: *const u8 = (h.line)(lnum);

                if b_insert {
                    ts_val = (*bdp).start_char_vcols;
                    spaces = (*bdp).startspaces;
                    if spaces != 0 {
                        count = ts_val - 1; // we're cutting a TAB
                    }
                    offset = (*bdp).textcol;
                } else {
                    // append
                    ts_val = (*bdp).end_char_vcols;
                    if (*bdp).is_short == 0 {
                        // spaces = padding after block
                        spaces = if (*bdp).endspaces != 0 {
                            ts_val - (*bdp).endspaces
                        } else {
                            0
                        };
                        if spaces != 0 {
                            count = ts_val - 1; // we're cutting a TAB
                        }
                        offset = (*bdp).textcol + (*bdp).textlen - i32::from(spaces != 0);
                    } else {
                        // spaces = number of spaces after the end of the line
                        if (*bdp).is_max == 0 {
                            spaces = (load::<i32>(oap, h.op_end_vcol) - (*bdp).end_vcol) + 1;
                        }
                        count = spaces;
                        offset = (*bdp).textcol + (*bdp).textlen;
                    }
                }

                if spaces > 0 {
                    // avoid copying part of a multi-byte character
                    offset -= (h.head_off)(oldp, oldp.offset(offset as isize));
                }
                spaces = spaces.max(0); // can happen when the cursor was moved

                let newp = (h.xmalloc)(
                    (h.line_len)(lnum) as usize
                        + spaces as usize
                        + slen
                        + if spaces > 0 && (*bdp).is_short == 0 {
                            (ts_val - spaces) as usize
                        } else {
                            0
                        }
                        + count as usize
                        + 1,
                );

                // copy up to shifted part
                ptr::copy(oldp, newp, offset as usize);
                oldp = oldp.offset(offset as isize);
                let startcol = offset;

                // insert pre-padding
                ptr::write_bytes(newp.offset(offset as isize), b' ', spaces as usize);

                // copy the new text
                ptr::copy(s, newp.offset((offset + spaces) as isize), slen);
                offset += slen as i32;

                let mut skipped = 0;
                if spaces > 0 && (*bdp).is_short == 0 {
                    if *oldp == TAB {
                        // insert post-padding
                        ptr::write_bytes(
                            newp.offset((offset + spaces) as isize),
                            b' ',
                            (ts_val - spaces) as usize,
                        );
                        // We're splitting a TAB, don't copy it.
                        oldp = oldp.add(1);
                        // We allowed for that TAB, remember this now
                        count += 1;
                        skipped = 1;
                    } else {
                        // Not a TAB, no extra spaces
                        count = spaces;
                    }
                }

                if spaces > 0 {
                    offset += count;
                }
                ptr::copy(oldp, newp.offset(offset as isize), strlen(oldp) + 1);

                (h.ml_replace)(lnum, newp);
                (h.splice_cols)(lnum - 1, startcol, skipped, offset - startcol);

                if lnum == end.line {
                    // Set "']" mark to the end of the block instead of the end of
                    // the insert in the first line.
                    let op_end = field::<Position>(b, h.buf_op_end);
                    (*op_end).line = end.line;
                    (*op_end).col = offset;
                    let vi_end = field::<Position>(b, h.buf_visual_end);
                    if (*vi_end).extra != 0 {
                        (*vi_end).col += (*vi_end).extra;
                        (*vi_end).extra = 0;
                    }
                }
            }
            lnum += 1;
        } // for all lnum

        *h.state = oldstate;

        // Only call changed_lines if we actually modified additional lines beyond the first
        // This matches the condition for the for loop above: start + 1 <= end
        if start.line < end.line {
            (h.changed_lines)(start.line + 1, end.line + 1);
        }
    }
}
export!(reovim_block_insert,block_insert,(oap:*mut c_void,s:*const u8,slen:usize,b_insert:bool,bdp:*mut BlockDef) -> ());

const OP_UPPER: i32 = 11;
const OP_LOWER: i32 = 12;
const OP_ROT13: i32 = 15;
const MT_LINE_WISE: i32 = 1;
const MODE_REPLACE: i32 = 0x100 | MODE_INSERT;

/// Adjust end of operating area for ending on a multi-byte character.
/// Used for deletion.
unsafe fn mb_adjust_opend(h: &OpsHost, oap: *mut c_void) {
    unsafe {
        if !load::<bool>(oap, h.op_inclusive) {
            return;
        }

        let end = field::<Position>(oap, h.op_end);
        let line: *const u8 = (h.line)((*end).line);
        let mut p = line.offset((*end).col as isize);
        if *p != 0 {
            p = p.sub((h.head_off)(line, p) as usize);
            p = p.offset((h.ptr2len)(p) as isize - 1);
            (*end).col = p.offset_from(line) as i32;
        }
    }
}
export!(reovim_mb_adjust_opend,mb_adjust_opend,(oap:*mut c_void) -> ());

/// put byte 'c' at position 'lp', but verify that the position is valid
unsafe fn pbyte(h: &OpsHost, mut lp: Position, c: i32) {
    unsafe {
        let p = (h.line_mut)(lp.line);
        let len: i32 = load(*h.current_buf, h.buf_line_textlen);

        // safety check
        if lp.col >= len {
            lp.col = if len > 1 { len - 2 } else { 0 };
        }
        *p.offset(lp.col as isize) = c as u8;
        if !(h.splice_pending)() {
            (h.splice_cols)(lp.line - 1, lp.col, 1, 1);
        }
    }
}
export!(reovim_pbyte,pbyte,(lp:Position,c:i32) -> ());

/// Replace the character under the cursor with "c".
/// This takes care of multi-byte characters.
unsafe fn replace_character(h: &OpsHost, c: i32) {
    unsafe {
        let n = *h.state;

        *h.state = MODE_REPLACE;
        (h.ins_char)(c);
        *h.state = n;
        // Backup to the replaced character.
        (h.dec_cursor)();
    }
}
export!(reovim_replace_character,replace_character,(c:i32) -> ());

/// Handle the (non-standard vi) tilde operator.  Also for "gu", "gU" and "g?".
unsafe fn op_tilde(h: &OpsHost, oap: *mut c_void) {
    unsafe {
        let start = field::<Position>(oap, h.op_start);
        let end = field::<Position>(oap, h.op_end);
        let motion_type: i32 = load(oap, h.op_motion_type);
        let op_type: i32 = load(oap, h.op_type);
        let line_count: i32 = load(oap, h.op_line_count);
        let mut bd: BlockDef = core::mem::zeroed();
        let mut did_change = false;

        if (h.u_save)((*start).line - 1, (*end).line + 1) == 0 {
            return;
        }

        let mut pos = *start;
        if motion_type == MT_BLOCK_WISE {
            // Visual block mode
            while pos.line <= (*end).line {
                (h.block_prep)(oap, &raw mut bd, pos.line, false);
                pos.col = bd.textcol;
                let one_change = swapchars(h, op_type, &raw mut pos, bd.textlen) != 0;
                did_change |= one_change;
                pos.line += 1;
            }
            if did_change {
                (h.changed_lines)((*start).line, (*end).line + 1);
            }
        } else {
            // not block mode
            if motion_type == MT_LINE_WISE {
                (*start).col = 0;
                pos.col = 0;
                (*end).col = (h.line_len)((*end).line);
                if (*end).col != 0 {
                    (*end).col -= 1;
                }
            } else if !load::<bool>(oap, h.op_inclusive) {
                (h.dec)(end);
            }

            if pos.line == (*end).line {
                did_change = swapchars(h, op_type, &raw mut pos, (*end).col - pos.col + 1) != 0;
            } else {
                loop {
                    let length = if pos.line == (*end).line {
                        (*end).col + 1
                    } else {
                        (h.pos_len)(&raw mut pos)
                    };
                    did_change |= swapchars(h, op_type, &raw mut pos, length) != 0;
                    let e = *end;
                    if (e.line, e.col, e.extra) <= (pos.line, pos.col, pos.extra)
                        || (h.inc)(&raw mut pos) == -1
                    {
                        break;
                    }
                }
            }
            if did_change {
                (h.changed_lines_col)((*start).line, (*start).col, (*end).line + 1);
            }
        }

        if !did_change && load::<bool>(oap, h.op_is_visual) {
            // No change: need to remove the Visual selection
            (h.redraw_inverted)();
        }

        if !(h.lockmarks)() {
            // Set '[ and '] marks.
            let b = *h.current_buf;
            *field::<Position>(b, h.buf_op_start) = *start;
            *field::<Position>(b, h.buf_op_end) = *end;
        }

        if i64::from(line_count) > *h.report {
            (h.changed_message)(line_count);
        }
    }
}
export!(reovim_op_tilde,op_tilde,(oap:*mut c_void) -> ());

/// Invoke swapchar() on "length" bytes at position "pos".
///
/// @param pos     is advanced to just after the changed characters.
/// @param length  is rounded up to include the whole last multi-byte character.
/// Also works correctly when the number of bytes changes.
///
/// @return  true if some character was changed.
unsafe fn swapchars(h: &OpsHost, op_type: i32, pos: *mut Position, length: i32) -> i32 {
    unsafe {
        let mut did_change = 0;

        let mut todo = length;
        while todo > 0 {
            let len = (h.ptr2len)((h.pos_ptr)(pos));

            // we're counting bytes, not characters
            if len > 0 {
                todo -= len - 1;
            }
            did_change |= i32::from(swapchar(h, op_type, pos));
            if (h.inc)(pos) == -1 {
                // at end of file
                break;
            }
            todo -= 1;
        }
        did_change
    }
}
export!(reovim_swapchars,swapchars,(op_type:i32,pos:*mut Position,length:i32) -> i32);

/// @param op_type
///                 == OP_UPPER: make uppercase,
///                 == OP_LOWER: make lowercase,
///                 == OP_ROT13: do rot13 encoding,
///                 else swap case of character at 'pos'
///
/// @return  true when something actually changed.
unsafe fn swapchar(h: &OpsHost, op_type: i32, pos: *mut Position) -> bool {
    unsafe {
        let c = (h.gchar_pos)(pos);

        // Only do rot13 encoding for ASCII characters.
        if c >= 0x80 && op_type == OP_ROT13 {
            return false;
        }

        let rot13 = |c: i32, a: u8| ((c - i32::from(a) + 13) % 26) + i32::from(a);
        let mut nc = c;
        if (h.islower)(c) {
            if op_type == OP_ROT13 {
                nc = rot13(c, b'a');
            } else if op_type != OP_LOWER {
                nc = (h.toupper)(c);
            }
        } else if (h.isupper)(c) {
            if op_type == OP_ROT13 {
                nc = rot13(c, b'A');
            } else if op_type != OP_UPPER {
                nc = (h.tolower)(c);
            }
        }
        if nc != c {
            if c >= 0x80 || nc >= 0x80 {
                let cur = cursor(h);
                let sp = *cur;

                *cur = *pos;
                // don't use del_char(), it also removes composing chars
                (h.del_bytes)((h.char_len)((h.cursor_pos)()));
                (h.ins_char)(nc);
                *cur = sp;
            } else {
                pbyte(h, *pos, nc);
            }
            return true;
        }
        false
    }
}
export!(reovim_swapchar,swapchar,(op_type:i32,pos:*mut Position) -> bool);

/// When the cursor is on the NUL past the end of the line and it should not be
/// there move it left.
unsafe fn adjust_cursor_eol(h: &OpsHost) {
    unsafe {
        let cur = cursor(h);
        // bit 0: "onemore", bit 1: "all" among others, bit 2: exactly "all"
        let ve = (h.ve_state)();

        let adj_cursor = (*cur).col > 0
            && (h.gchar_cursor)() == 0
            && (ve & 1) == 0
            && (ve & 2) == 0
            && !(*h.restart_edit != 0 || (*h.state & MODE_INSERT) != 0);
        if !adj_cursor {
            return;
        }

        // Put the cursor on the last character in the line.
        (h.dec_cursor)();

        if (ve & 4) != 0 {
            // In virtual edit mode keep the cursor past the end of the line.
            (*cur).extra = (h.cursor_vcol_width)();
        }
    }
}
export!(reovim_adjust_cursor_eol,adjust_cursor_eol,() -> ());

/// Reset 'linebreak' and take care of side effects.
/// @return  the previous value, to be passed to restore_lbr().
unsafe fn reset_lbr(h: &OpsHost) -> bool {
    unsafe {
        let lbr = field::<i32>(*h.current_win, h.win_lbr);
        if *lbr == 0 {
            return false;
        }
        // changing 'linebreak' may require w_virtcol to be updated
        *lbr = 0;
        (h.invalidate_cursor_cols)();
        true
    }
}
export!(reovim_reset_lbr,reset_lbr,() -> bool);

/// Restore 'linebreak' and take care of side effects.
unsafe fn restore_lbr(h: &OpsHost, lbr_saved: bool) {
    unsafe {
        let lbr = field::<i32>(*h.current_win, h.win_lbr);
        if *lbr != 0 || !lbr_saved {
            return;
        }

        // changing 'linebreak' may require w_virtcol to be updated
        *lbr = 1;
        (h.invalidate_cursor_cols)();
    }
}
export!(reovim_restore_lbr,restore_lbr,(lbr_saved:bool) -> ());

unsafe fn clear_oparg(h: &OpsHost, oap: *mut c_void) {
    unsafe { ptr::write_bytes(oap.cast::<u8>(), 0, h.op_size) }
}
export!(reovim_clear_oparg,clear_oparg,(oap:*mut c_void) -> ());

/// @return  true if "cap" is the ":" or the "<Cmd>" command character.
unsafe fn is_ex_cmdchar(h: &OpsHost, cap: *mut c_void) -> bool {
    unsafe {
        let cmdchar: i32 = load(cap, h.cap_cmdchar);
        cmdchar == i32::from(b':') || (h.is_command_key)(cmdchar)
    }
}
export!(reovim_is_ex_cmdchar,is_ex_cmdchar,(cap:*mut c_void) -> bool);

/// Process the 'operatorfunc' option value.
unsafe fn did_set_operatorfunc(h: &OpsHost, _args: *mut c_void) -> *const u8 {
    unsafe {
        if !(h.opfunc_set)() {
            return h.e_invarg;
        }
        ptr::null()
    }
}
export!(reovim_did_set_operatorfunc,did_set_operatorfunc,(args:*mut c_void) -> *const u8);

unsafe fn free_operatorfunc_option(h: &OpsHost) {
    unsafe { (h.opfunc_free)() }
}
export!(reovim_free_operatorfunc_option,free_operatorfunc_option,() -> ());

/// Mark the global 'operatorfunc' callback with "copyID" so that it is not
/// garbage collected.
unsafe fn set_ref_in_opfunc(h: &OpsHost, copy_id: i32) -> bool {
    unsafe { (h.opfunc_set_ref)(copy_id) }
}
export!(reovim_set_ref_in_opfunc,set_ref_in_opfunc,(copy_id:i32) -> bool);

/// Compute the byte count of the region from (start_lnum, start_col) to
/// (end_lnum, end_col).
unsafe fn get_region_bytecount(
    h: &OpsHost,
    buf: *mut c_void,
    start_lnum: i32,
    end_lnum: i32,
    start_col: i32,
    end_col: i32,
) -> i64 {
    unsafe {
        let max_lnum: i32 = load(buf, h.buf_lines);
        if start_lnum > max_lnum {
            return 0;
        }
        if start_lnum == end_lnum {
            return i64::from(end_col - start_col);
        }
        let mut deleted_bytes = i64::from((h.buf_line_len)(buf, start_lnum) - start_col + 1);

        let mut i = 1;
        while i < end_lnum - start_lnum {
            if start_lnum + i > max_lnum {
                return deleted_bytes;
            }
            deleted_bytes += i64::from((h.buf_line_len)(buf, start_lnum + i) + 1);
            i += 1;
        }
        if end_lnum > max_lnum {
            return deleted_bytes;
        }
        deleted_bytes + i64::from(end_col)
    }
}
export!(reovim_get_region_bytecount,get_region_bytecount,(buf:*mut c_void,start_lnum:i32,end_lnum:i32,start_col:i32,end_col:i32) -> i64);

/// Count the number of bytes, characters and "words" in a line.
///
/// "Words" are counted by looking for boundaries between non-space and
/// space characters.  (it seems to produce results that match 'wc'.)
///
/// @return  the byte count; word count and char count are added to "wc" and "cc".
unsafe fn line_count_info(
    h: &OpsHost,
    line: *mut u8,
    wc: *mut i64,
    cc: *mut i64,
    limit: i64,
    eol_size: i32,
) -> i64 {
    unsafe {
        let space = |c: u8| (9..=13).contains(&c) || c == b' ';
        let mut i = 0i64;
        let mut words = 0i64;
        let mut chars = 0i64;
        let mut is_word = false;

        while i < limit && *line.offset(i as isize) != 0 {
            let c = *line.offset(i as isize);
            if is_word {
                if space(c) {
                    words += 1;
                    is_word = false;
                }
            } else if !space(c) {
                is_word = true;
            }
            chars += 1;
            i += i64::from((h.ptr2len)(line.offset(i as isize)));
        }

        if is_word {
            words += 1;
        }
        *wc += words;

        // Add eol_size if the end of line was reached before hitting limit.
        if i < limit && *line.offset(i as isize) == 0 {
            i += i64::from(eol_size);
            chars += i64::from(eol_size);
        }
        *cc += chars;
        i
    }
}
export!(reovim_line_count_info,line_count_info,(line:*mut u8,wc:*mut i64,cc:*mut i64,limit:i64,eol_size:i32) -> i64);

/// Get block text from "start" to "end"
unsafe fn charwise_block_prep(
    h: &OpsHost,
    mut start: Position,
    mut end: Position,
    bdp: *mut BlockDef,
    lnum: i32,
    inclusive: bool,
) {
    unsafe {
        let incl = i32::from(inclusive);
        let mut startcol = 0;
        let mut endcol = i32::MAX;
        let mut cs = 0;
        let mut ce = 0;
        let p = (h.line)(lnum);
        let plen = (h.line_len)(lnum);

        (*bdp).startspaces = 0;
        (*bdp).endspaces = 0;
        (*bdp).is_one_char = 0;
        (*bdp).start_char_vcols = 0;

        if lnum == start.line {
            startcol = start.col;
            if *h.virtual_op != 0 {
                (h.vcol_range)(&raw mut start, &raw mut cs, &raw mut ce);
                if ce != cs && start.extra > 0 {
                    // Part of a tab selected -- but don't double-count it.
                    (*bdp).start_char_vcols = ce - cs + 1;
                    (*bdp).startspaces = ((*bdp).start_char_vcols - start.extra).max(0);
                    startcol += 1;
                }
            }
        }

        if lnum == end.line {
            endcol = end.col;
            if *h.virtual_op != 0 {
                (h.vcol_range)(&raw mut end, &raw mut cs, &raw mut ce);
                if *p.offset(endcol as isize) == 0
                    || (cs + end.extra < ce
                        // Don't add space for double-wide
                        // char; endcol will be on last byte
                        // of multi-byte char.
                        && (h.head_off)(p, p.offset(endcol as isize)) == 0)
                {
                    if start.line == end.line && start.col == end.col {
                        // Special case: inside a single char
                        (*bdp).is_one_char = 1;
                        (*bdp).startspaces = end.extra - start.extra + incl;
                        endcol = startcol;
                    } else {
                        (*bdp).endspaces = end.extra + incl;
                        endcol -= incl;
                    }
                }
            }
        }
        if endcol == i32::MAX {
            endcol = (h.line_len)(lnum);
        }
        if startcol > endcol || (*bdp).is_one_char != 0 {
            (*bdp).textlen = 0;
        } else {
            (*bdp).textlen = endcol - startcol + incl;
        }
        (*bdp).textcol = startcol;
        (*bdp).textstart = if startcol <= plen {
            p.offset(startcol as isize)
        } else {
            p
        };
    }
}
export!(reovim_charwise_block_prep,charwise_block_prep,(start:Position,end:Position,bdp:*mut BlockDef,lnum:i32,inclusive:bool) -> ());

/// @param process        if false, will only check whether the line starts
///                       with an unclosed comment.
/// @param include_space  whether to skip space following the comment leader
/// @param[out] is_comment  whether the current line ends with an unclosed
///                         comment.
///
/// @return  the character position after the comment leader, or "line".
unsafe fn skip_comment(
    h: &OpsHost,
    line: *mut u8,
    process: bool,
    include_space: bool,
    is_comment: *mut bool,
) -> *mut u8 {
    unsafe {
        let mut comment_flags: *mut u8 = ptr::null_mut();
        let leader_offset = (h.last_leader_offset)(line, &raw mut comment_flags);

        *is_comment = false;
        if leader_offset != -1 {
            // Let's check whether the line ends with an unclosed comment.
            // If the last comment leader has COM_END in flags, there's no comment.
            while *comment_flags != 0 {
                if *comment_flags == b'e' || *comment_flags == b':' {
                    break;
                }
                comment_flags = comment_flags.add(1);
            }
            if *comment_flags != b'e' {
                *is_comment = true;
            }
        }

        if !process {
            return line;
        }

        let lead_len = (h.leader_len)(line, &raw mut comment_flags, include_space);

        if lead_len == 0 {
            return line;
        }

        // Find:
        // - COM_END,
        // - colon,
        // whichever comes first.
        while *comment_flags != 0 {
            if *comment_flags == b'e' || *comment_flags == b':' {
                break;
            }
            comment_flags = comment_flags.add(1);
        }

        // If we found a colon, it means that we are not processing a line
        // starting with a closing part of a three-part comment. That's good,
        // because we don't want to remove those as this would be annoying.
        if *comment_flags == b':' || *comment_flags == 0 {
            return line.offset(lead_len as isize);
        }

        line
    }
}
export!(reovim_skip_comment,skip_comment,(line:*mut u8,process:bool,include_space:bool,is_comment:*mut bool) -> *mut u8);

const OP_INDENT: i32 = 8;
const OP_FORMAT: i32 = 9;
const OP_COLON: i32 = 10;

/// Handle the ":" and filter operators: stuff the command line start.
unsafe fn op_colon(h: &OpsHost, oap: *mut c_void) {
    unsafe {
        let b = *h.current_buf;
        let cur = cursor(h);
        let start: Position = load(oap, h.op_start);
        let end: Position = load(oap, h.op_end);
        let op_type: i32 = load(oap, h.op_type);
        let stuff = |s: &core::ffi::CStr| (h.stuff)(s.as_ptr().cast());

        (h.stuffchar)(i32::from(b':'));
        if load::<bool>(oap, h.op_is_visual) {
            stuff(c"'<,'>");
        } else {
            // Make the range look nice, so it can be repeated.
            if start.line == (*cur).line {
                (h.stuffchar)(i32::from(b'.'));
            } else {
                (h.stuffnum)(start.line);
            }

            // When using !! on a closed fold the range ".!" works best to operate
            // on, it will be made the whole closed fold later.
            let mut end_of_start_fold = start.line;
            (h.has_folding)(start.line, &raw mut end_of_start_fold);
            if end.line != start.line && end.line != end_of_start_fold {
                // Make it a range with the end line.
                (h.stuffchar)(i32::from(b','));
                if end.line == (*cur).line {
                    (h.stuffchar)(i32::from(b'.'));
                } else if end.line == load::<i32>(b, h.buf_lines) {
                    (h.stuffchar)(i32::from(b'$'));
                } else if start.line == (*cur).line
                    // do not use ".+number" for a closed fold, it would count
                    // folded lines twice
                    && !(h.has_folding)(end.line, ptr::null_mut())
                {
                    stuff(c".+");
                    (h.stuffnum)(load::<i32>(oap, h.op_line_count) - 1);
                } else {
                    (h.stuffnum)(end.line);
                }
            }
        }
        if op_type != OP_COLON {
            stuff(c"!");
        }
        if op_type == OP_INDENT {
            (h.stuff)((h.equalprg)());
            stuff(c"\n");
        } else if op_type == OP_FORMAT {
            let local: *const u8 = load(b, h.buf_fp);
            if *local != 0 {
                (h.stuff)(local);
            } else if **h.formatprg != 0 {
                (h.stuff)(*h.formatprg);
            } else {
                stuff(c"fmt");
            }
            stuff(c"\n']");
        }

        // do_cmdline() does the rest
    }
}
export!(reovim_op_colon,op_colon,(oap:*mut c_void) -> ());

/// Set the start and end virtual columns of a blockwise operation.
unsafe fn get_op_vcol(h: &OpsHost, oap: *mut c_void, redo_visual_vcol: i32, initial: bool) {
    unsafe {
        let w = *h.current_win;
        let cur = cursor(h);
        let ostart = field::<Position>(oap, h.op_start);
        let oend = field::<Position>(oap, h.op_end);
        let start_vcol = field::<i32>(oap, h.op_start_vcol);
        let end_vcol = field::<i32>(oap, h.op_end_vcol);
        let mut start = 0;
        let mut end = 0;

        if *h.visual_mode != 22 || (!initial && (*oend).col < load::<i32>(w, h.win_view_width)) {
            return;
        }

        *field::<i32>(oap, h.op_motion_type) = MT_BLOCK_WISE;

        // prevent from moving onto a trail byte
        (h.mb_adjustpos)(oend);

        (h.vvcol)(ostart, start_vcol, end_vcol);
        if !*h.redo_visual_busy {
            (h.vvcol)(oend, &raw mut start, &raw mut end);

            *start_vcol = (*start_vcol).min(start);
            if end > *end_vcol {
                if initial && **h.selection == b'e' && start >= 1 && start > *end_vcol {
                    *end_vcol = start - 1;
                } else {
                    *end_vcol = end;
                }
            }
        }

        // if '$' was used, get oap->end_vcol from longest line
        if load::<i32>(w, h.win_curswant) == i32::MAX {
            (*cur).col = i32::MAX;
            *end_vcol = 0;
            (*cur).line = (*ostart).line;
            while (*cur).line <= (*oend).line {
                (h.vvcol)(cur, ptr::null_mut(), &raw mut end);
                *end_vcol = (*end_vcol).max(end);
                (*cur).line += 1;
            }
        } else if *h.redo_visual_busy {
            *end_vcol = *start_vcol + redo_visual_vcol - 1;
        }

        // Correct oap->end.col and oap->start.col to be the
        // upper-left and lower-right corner of the block area.
        //
        // (Actually, this does convert column positions into character
        // positions)
        (*cur).line = (*oend).line;
        (h.coladvance)(*end_vcol);
        *oend = *cur;

        *cur = *ostart;
        (h.coladvance)(*start_vcol);
        *ostart = *cur;
    }
}
export!(reovim_get_op_vcol,get_op_vcol,(oap:*mut c_void,redo_visual_vcol:i32,initial:bool) -> ());

/// Handle the "g@" operator: call 'operatorfunc'.
unsafe fn op_function(h: &OpsHost, oap: *const c_void) {
    unsafe {
        let b = *h.current_buf;
        let op_start = field::<Position>(b, h.buf_op_start);
        let op_end = field::<Position>(b, h.buf_op_end);
        let orig_start = *op_start;
        let orig_end = *op_end;
        let oap = oap.cast_mut();

        if **h.operatorfunc == 0 {
            (h.emsg_opfunc_empty)();
        } else {
            // Set '[ and '] marks to text to be operated on.
            *op_start = load(oap, h.op_start);
            *op_end = load(oap, h.op_end);
            let motion_type: i32 = load(oap, h.op_motion_type);
            if motion_type != MT_LINE_WISE && !load::<bool>(oap, h.op_inclusive) {
                // Exclude the end position.
                (h.decl)(op_end);
            }

            // Reset virtual_op and finish_op so that 'virtualedit' can be changed
            // in the function; the callback shim saves and restores them.
            (h.opfunc_call)(motion_type);

            if (h.lockmarks)() {
                *op_start = orig_start;
                *op_end = orig_end;
            }
        }
    }
}
export!(reovim_op_function,op_function,(oap:*const c_void) -> ());

const OP_INSERT: i32 = 17;
const OP_APPEND: i32 = 18;

/// prepare a few things for block mode yank/delete/tilde
///
/// for delete:
/// - textlen includes the first/last char to be (partly) deleted
/// - start/endspaces is the number of columns that are taken by the
///   first/last deleted char minus the number of columns that have to be
///   deleted.
///
/// for yank and tilde:
/// - textlen includes the first/last char to be wholly yanked
/// - start/endspaces is the number of columns of the first/last yanked char
///   that are to be yanked.
unsafe fn block_prep(h: &OpsHost, oap: *mut c_void, bdp: *mut BlockDef, lnum: i32, is_del: bool) {
    unsafe {
        let bd = &mut *bdp;
        let op_type: i32 = load(oap, h.op_type);
        let o_start_vcol: i32 = load(oap, h.op_start_vcol);
        let o_end_vcol: i32 = load(oap, h.op_end_vcol);
        let mut incr = 0;
        // Avoid a problem with unwanted linebreaks.
        let lbr_saved = reset_lbr(h);

        bd.startspaces = 0;
        bd.endspaces = 0;
        bd.textlen = 0;
        bd.start_vcol = 0;
        bd.end_vcol = 0;
        bd.is_short = 0;
        bd.is_one_char = 0;
        bd.pre_whitesp = 0;
        bd.pre_whitesp_c = 0;
        bd.end_char_vcols = 0;
        bd.start_char_vcols = 0;

        let line = (h.line)(lnum);
        let mut prev_pstart = line;

        // Scan up to the block start; the charsize loop stays in C and fills
        // start_vcol, pre_whitesp and pre_whitesp_c.
        let mut pstart = (h.block_scan_start)(
            lnum,
            line,
            o_start_vcol,
            bdp,
            &raw mut incr,
            &raw mut prev_pstart,
        );
        bd.start_char_vcols = incr;
        if bd.start_vcol < o_start_vcol {
            // line too short
            bd.end_vcol = bd.start_vcol;
            bd.is_short = 1;
            if !is_del || op_type == OP_APPEND {
                bd.endspaces = o_end_vcol - o_start_vcol + 1;
            }
        } else {
            // notice: this converts partly selected Multibyte characters to
            // spaces, too.
            bd.startspaces = bd.start_vcol - o_start_vcol;
            if is_del && bd.startspaces != 0 {
                bd.startspaces = bd.start_char_vcols - bd.startspaces;
            }
            let mut pend = pstart;
            bd.end_vcol = bd.start_vcol;
            if bd.end_vcol > o_end_vcol {
                // it's all in one character
                bd.is_one_char = 1;
                if op_type == OP_INSERT {
                    bd.endspaces = bd.start_char_vcols - bd.startspaces;
                } else if op_type == OP_APPEND {
                    bd.startspaces += o_end_vcol - o_start_vcol + 1;
                    bd.endspaces = bd.start_char_vcols - bd.startspaces;
                } else {
                    bd.startspaces = o_end_vcol - o_start_vcol + 1;
                    if is_del && op_type != OP_LSHIFT {
                        // just putting the sum of those two into
                        // bdp->startspaces doesn't work for Visual replace,
                        // so we have to split the tab in two
                        bd.startspaces = bd.start_char_vcols - (bd.start_vcol - o_start_vcol);
                        bd.endspaces = bd.end_vcol - o_end_vcol - 1;
                    }
                }
            } else {
                let mut vcol = bd.end_vcol;
                let mut prev_pend = pend;
                pend = (h.block_scan_end)(
                    lnum,
                    line,
                    pend,
                    o_end_vcol,
                    &raw mut vcol,
                    &raw mut incr,
                    &raw mut prev_pend,
                );
                bd.end_vcol = vcol;
                if bd.end_vcol <= o_end_vcol
                    && (!is_del || op_type == OP_APPEND || op_type == OP_REPLACE)
                {
                    bd.is_short = 1;
                    // Alternative: include spaces to fill up the block.
                    // Disadvantage: can lead to trailing spaces when the line is
                    // short where the text is put
                    // if (!is_del || oap->op_type == OP_APPEND)
                    if op_type == OP_APPEND || *h.virtual_op != 0 {
                        bd.endspaces =
                            o_end_vcol - bd.end_vcol + i32::from(load::<bool>(oap, h.op_inclusive));
                    }
                } else if bd.end_vcol > o_end_vcol {
                    bd.endspaces = bd.end_vcol - o_end_vcol - 1;
                    if !is_del && bd.endspaces != 0 {
                        bd.endspaces = incr - bd.endspaces;
                        if pend != pstart {
                            pend = prev_pend;
                        }
                    }
                }
            }
            bd.end_char_vcols = incr;
            if is_del && bd.startspaces != 0 {
                pstart = prev_pstart;
            }
            bd.textlen = pend.offset_from(pstart) as i32;
        }
        bd.textcol = pstart.offset_from(line) as i32;
        bd.textstart = pstart;
        restore_lbr(h, lbr_saved);
    }
}
export!(reovim_block_prep,block_prep,(oap:*mut c_void,bdp:*mut BlockDef,lnum:i32,is_del:bool) -> ());
