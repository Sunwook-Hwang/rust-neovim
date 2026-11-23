//! Normal mode commands (normal.c).
use crate::value::mbyte::Position;
use core::ffi::{c_char, c_void};
use core::ptr;

#[repr(C)]
pub struct NormalHost {
    pub op_type: usize,
    pub op_regname: usize,
    pub op_motion_force: usize,
    pub op_use_reg_one: usize,
    pub cap_oap: usize,
    pub cap_retval: usize,
    pub motion_force: *mut i32,
    pub visual_active: *mut bool,
    pub beep_flush: unsafe extern "C-unwind" fn(),
    pub prep_redo_num2: unsafe extern "C-unwind" fn(i32, i32, i32, i32, i32, i32, i32, i32),
    pub visual_reselect: *mut i32,
    pub op_inclusive: usize,
    pub visual_select: *mut bool,
    pub gchar_cursor: unsafe extern "C-unwind" fn() -> i32,
    pub op_prev_opcount: usize,
    pub op_prev_count0: usize,
    pub op_motion_type: usize,
    pub cap_cmdchar: usize,
    pub cap_nchar: usize,
    pub cap_nchar_composing: usize,
    pub cap_nchar_len: usize,
    pub cap_opcount: usize,
    pub cap_count0: usize,
    pub cap_count1: usize,
    pub cap_arg: usize,
    pub buf_visual_mode: usize,
    pub win_set_curswant: usize,
    pub win_curswant: usize,
    pub current_oap: *mut *mut c_void,
    pub finish_op: *const bool,
    pub visual_mode_orig: *mut i32,
    pub visual_mode: *mut i32,
    pub current_buf: *mut *mut c_void,
    pub keys: *const i32,
    pub mod_mask: *mut i32,
    pub got_int: *const bool,
    pub restart_visual_select: *mut i32,
    pub set_vcount: unsafe extern "C-unwind" fn(i64, i64, bool),
    pub redo_string: unsafe extern "C-unwind" fn(*const c_char),
    pub simplify_key: unsafe extern "C-unwind" fn(i32, *mut i32) -> i32,
    pub ex_help: unsafe extern "C-unwind" fn(),
    pub prompt_not_editable: unsafe extern "C-unwind" fn() -> bool,
    pub op_addsub: unsafe extern "C-unwind" fn(*mut c_void, i32, bool),
    pub nv_operator: unsafe extern "C-unwind" fn(*mut c_void),
    pub nv_left: unsafe extern "C-unwind" fn(*mut c_void),
    pub nv_pcmark: unsafe extern "C-unwind" fn(*mut c_void),
    pub nv_goto: unsafe extern "C-unwind" fn(*mut c_void),
    pub nv_dollar: unsafe extern "C-unwind" fn(*mut c_void),
    pub goto_tabpage: unsafe extern "C-unwind" fn(i32),
    pub pagescroll: unsafe extern "C-unwind" fn(i32, i32),
    pub scroll_redraw: unsafe extern "C-unwind" fn(i32, i32),
    pub exec_recorded: unsafe extern "C-unwind" fn() -> bool,
    pub line_breakcheck: unsafe extern "C-unwind" fn(),
    pub showmode: unsafe extern "C-unwind" fn(),
    pub fileinfo: unsafe extern "C-unwind" fn(i32),
    pub clear_syntax_and_redraw: unsafe extern "C-unwind" fn(),
    pub edit_alternate: unsafe extern "C-unwind" fn(i32),
    pub tag_pop: unsafe extern "C-unwind" fn(i32),
    pub cursor_up: unsafe extern "C-unwind" fn(i32, bool) -> bool,
    pub beginline_white_fix: unsafe extern "C-unwind" fn(),
    pub setmark: unsafe extern "C-unwind" fn(i32) -> bool,
    pub findpar: unsafe extern "C-unwind" fn(*mut bool, i32, i32) -> bool,
    pub fdo_block_typed: unsafe extern "C-unwind" fn() -> bool,
    pub fold_open_cursor: unsafe extern "C-unwind" fn(),
    pub u_undo: unsafe extern "C-unwind" fn(i32),
    pub mark_move_to: unsafe extern "C-unwind" fn(*mut c_void, i32) -> i32,
    pub stuff_number: unsafe extern "C-unwind" fn(i32),
    pub stuff_string: unsafe extern "C-unwind" fn(*const c_char),
    pub end_visual_save: unsafe extern "C-unwind" fn(),
    pub adjust_cursor_eol: unsafe extern "C-unwind" fn(),
    pub may_trigger_modechanged: unsafe extern "C-unwind" fn(),
    pub mode_displayed: *const bool,
    pub clear_cmdline: *mut bool,
    pub clear_showcmd: unsafe extern "C-unwind" fn(),
    pub n_start_visual_mode: unsafe extern "C-unwind" fn(i32),
    pub inc_cursor: unsafe extern "C-unwind" fn() -> i32,
    pub stuff_empty: unsafe extern "C-unwind" fn() -> bool,
    pub typebuf_typed: unsafe extern "C-unwind" fn() -> bool,
    pub selectmode_has: unsafe extern "C-unwind" fn(i32) -> bool,
    pub current_win: *mut *mut c_void,
    pub win_cursor: usize,
    pub visual: *mut Pos,
    pub selection: *const *const u8,
    pub visual_select_exclu_adj: *mut bool,
    pub mb_adjustpos: unsafe extern "C-unwind" fn(*mut Pos),
    pub virtual_active: unsafe extern "C-unwind" fn() -> bool,
    pub char_cells_minus_one: unsafe extern "C-unwind" fn(*mut Pos) -> i32,
    pub line_len: unsafe extern "C-unwind" fn(i32) -> i32,
    pub reset_redobuff: unsafe extern "C-unwind" fn(),
    pub redo_char: unsafe extern "C-unwind" fn(i32),
    pub redo_number: unsafe extern "C-unwind" fn(i32),
    pub end_visual_mode: unsafe extern "C-unwind" fn(),
    pub redraw_inverted: unsafe extern "C-unwind" fn(),
}
const _: () = assert!(core::mem::size_of::<NormalHost>() == 93 * 8);
macro_rules! export {
    ($symbol:ident,$kernel:ident,($($arg:ident:$ty:ty),*) -> $ret:ty) => {
        /// # Safety
        /// Borrowed editor objects, options, and arguments satisfy the pinned C contract.
        #[unsafe(no_mangle)]
        pub unsafe extern "C-unwind" fn $symbol($($arg:$ty,)*host:*const NormalHost) -> $ret {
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

/// Position of a mark or the cursor; the next batches use it.
#[allow(dead_code)]
type Pos = Position;

const OP_NOP: i32 = 0;
const CA_COMMAND_BUSY: i32 = 1;

/// Clear the pending operator.
unsafe fn clearop(h: &NormalHost, oap: *mut c_void) {
    unsafe {
        *field::<i32>(oap, h.op_type) = OP_NOP;
        *field::<i32>(oap, h.op_regname) = 0;
        *field::<i32>(oap, h.op_motion_force) = 0;
        *field::<bool>(oap, h.op_use_reg_one) = false;
        *h.motion_force = 0;
    }
}
export!(reovim_clearop,clearop,(oap:*mut c_void) -> ());

/// Clear the pending operator and beep.
unsafe fn clearopbeep(h: &NormalHost, oap: *mut c_void) {
    unsafe {
        clearop(h, oap);
        (h.beep_flush)();
    }
}
export!(reovim_clearopbeep,clearopbeep,(oap:*mut c_void) -> ());

/// Remove the shift modifier from a special key.
/// Check for operator active and clear it.
///
/// Beep and return true if an operator was active.
unsafe fn checkclearop(h: &NormalHost, oap: *mut c_void) -> bool {
    unsafe {
        if load::<i32>(oap, h.op_type) == OP_NOP {
            return false;
        }
        clearopbeep(h, oap);
        true
    }
}
export!(reovim_checkclearop,checkclearop,(oap:*mut c_void) -> bool);

/// Check for operator or Visual active.  Clear active operator.
///
/// Beep and return true if an operator or Visual was active.
unsafe fn checkclearopq(h: &NormalHost, oap: *mut c_void) -> bool {
    unsafe {
        if load::<i32>(oap, h.op_type) == OP_NOP && !*h.visual_active {
            return false;
        }
        clearopbeep(h, oap);
        true
    }
}
export!(reovim_checkclearopq,checkclearopq,(oap:*mut c_void) -> bool);

/// Prepare for redo of a normal command.
#[allow(clippy::too_many_arguments)]
unsafe fn prep_redo(
    h: &NormalHost,
    regname: i32,
    num: i32,
    cmd1: i32,
    cmd2: i32,
    cmd3: i32,
    cmd4: i32,
    cmd5: i32,
) {
    unsafe { (h.prep_redo_num2)(regname, num, cmd1, cmd2, 0, cmd3, cmd4, cmd5) }
}
export!(reovim_prep_redo,prep_redo,(regname:i32,num:i32,cmd1:i32,cmd2:i32,cmd3:i32,cmd4:i32,cmd5:i32) -> ());

/// Used for CTRL-Q and CTRL-S to avoid problems with terminals that use
/// xon/xoff.
unsafe fn nv_ignore(h: &NormalHost, cap: *mut c_void) {
    unsafe { *field::<i32>(cap, h.cap_retval) |= CA_COMMAND_BUSY } // don't call edit() now
}
export!(reovim_nv_ignore,nv_ignore,(cap:*mut c_void) -> ());

/// Command character doesn't exist.
unsafe fn nv_error(h: &NormalHost, cap: *mut c_void) {
    unsafe { clearopbeep(h, load(cap, h.cap_oap)) }
}
export!(reovim_nv_error,nv_error,(cap:*mut c_void) -> ());

/// Prepare for redo of any command with extra count after "cmd2".
#[allow(clippy::too_many_arguments)]
unsafe fn prep_redo_num2(
    h: &NormalHost,
    regname: i32,
    num1: i32,
    cmd1: i32,
    cmd2: i32,
    num2: i32,
    cmd3: i32,
    cmd4: i32,
    cmd5: i32,
) {
    unsafe {
        (h.reset_redobuff)();
        if regname != 0 {
            // yank from specified buffer
            (h.redo_char)(i32::from(b'"'));
            (h.redo_char)(regname);
        }
        if num1 != 0 {
            (h.redo_number)(num1);
        }
        if cmd1 != 0 {
            (h.redo_char)(cmd1);
        }
        if cmd2 != 0 {
            (h.redo_char)(cmd2);
        }
        if num2 != 0 {
            (h.redo_number)(num2);
        }
        if cmd3 != 0 {
            (h.redo_char)(cmd3);
        }
        if cmd4 != 0 {
            (h.redo_char)(cmd4);
        }
        if cmd5 != 0 {
            (h.redo_char)(cmd5);
        }
    }
}
export!(reovim_prep_redo_num2,prep_redo_num2,(regname:i32,num1:i32,cmd1:i32,cmd2:i32,num2:i32,cmd3:i32,cmd4:i32,cmd5:i32) -> ());

/// Reset VIsual_active and VIsual_reselect.
unsafe fn reset_visual_and_resel(h: &NormalHost) {
    unsafe {
        if *h.visual_active {
            (h.end_visual_mode)();
            (h.redraw_inverted)(); // delete the inversion later
        }
        *h.visual_reselect = 0;
    }
}
export!(reovim_reset_VIsual_and_resel,reset_visual_and_resel,() -> ());

/// Reset VIsual_active and VIsual_reselect if it's set.
unsafe fn reset_visual(h: &NormalHost) {
    unsafe {
        if *h.visual_active {
            (h.end_visual_mode)();
            (h.redraw_inverted)(); // delete the inversion later
            *h.visual_reselect = 0;
        }
    }
}
export!(reovim_reset_VIsual,reset_visual,() -> ());

/// Backup the cursor (or VIsual) for an exclusive selection, see unadjust_for_sel().
///
/// @return  true when backed up to the previous line.
unsafe fn unadjust_for_sel_inner(h: &NormalHost, pp: *mut Pos) -> bool {
    unsafe {
        *h.visual_select_exclu_adj = false;

        if (*pp).extra > 0 {
            (*pp).extra -= 1;
        } else if (*pp).col > 0 {
            (*pp).col -= 1;
            (h.mb_adjustpos)(pp);
            if (h.virtual_active)() {
                // Put the cursor on the last cell of the character.
                (*pp).extra = (h.char_cells_minus_one)(pp);
            }
        } else if (*pp).line > 1 {
            (*pp).line -= 1;
            (*pp).col = (h.line_len)((*pp).line);
            return true;
        }
        false
    }
}
export!(reovim_unadjust_for_sel_inner,unadjust_for_sel_inner,(pp:*mut Pos) -> bool);

/// Exclude last character at end of Visual area for 'selection' == "exclusive".
/// Should check VIsual_mode before calling this.
///
/// @return  true when backed up to the previous line.
unsafe fn unadjust_for_sel(h: &NormalHost) -> bool {
    unsafe {
        let cur = field::<Pos>(*h.current_win, h.win_cursor);
        let v = h.visual;
        let key = |p: *mut Pos| ((*p).line, (*p).col, (*p).extra);
        if **h.selection == b'e' && key(v) != key(cur) {
            return unadjust_for_sel_inner(h, if key(v) < key(cur) { cur } else { v });
        }
        false
    }
}
export!(reovim_unadjust_for_sel,unadjust_for_sel,() -> bool);

/// Include the character under the cursor for an exclusive Visual selection.
unsafe fn adjust_for_sel(h: &NormalHost, cap: *mut c_void) {
    unsafe {
        let cur = field::<Pos>(*h.current_win, h.win_cursor);
        let v = h.visual;
        let incl = field::<bool>(load(cap, h.cap_oap), h.op_inclusive);
        if *h.visual_active
            && *incl
            && **h.selection == b'e'
            && (h.gchar_cursor)() != 0
            && ((*v).line, (*v).col, (*v).extra) < ((*cur).line, (*cur).col, (*cur).extra)
        {
            (h.inc_cursor)();
            *field::<bool>(load(cap, h.cap_oap), h.op_inclusive) = false;
            *h.visual_select_exclu_adj = true;
        }
    }
}
export!(reovim_adjust_for_sel,adjust_for_sel,(cap:*mut c_void) -> ());

/// Start Select mode, if "c" is in 'selectmode' and not in a mapping or menu.
unsafe fn may_start_select(h: &NormalHost, c: i32) {
    unsafe {
        *h.visual_select = (c == i32::from(b'o') || ((h.stuff_empty)() && (h.typebuf_typed)()))
            && (h.selectmode_has)(c);
    }
}
export!(reovim_may_start_select,may_start_select,(c:i32) -> ());

/// Start selection for Shift-movement keys.
unsafe fn start_selection(h: &NormalHost) {
    unsafe {
        // if 'selectmode' contains "key", start Select mode
        may_start_select(h, i32::from(b'k'));
        (h.n_start_visual_mode)(i32::from(b'v'));
    }
}
export!(reovim_start_selection,start_selection,() -> ());

/// Clear the command line or the pending-command display after a mode ends.
unsafe fn may_clear_cmdline(h: &NormalHost) {
    unsafe {
        if *h.mode_displayed {
            // unshow visual mode later
            *h.clear_cmdline = true;
        } else {
            (h.clear_showcmd)();
        }
    }
}
export!(reovim_may_clear_cmdline,may_clear_cmdline,() -> ());

/// End Visual mode.
/// This function should ALWAYS be called to end Visual mode, except from
/// do_pending_operator().
unsafe fn end_visual_mode(h: &NormalHost) {
    unsafe {
        *h.visual_select_exclu_adj = false;
        *h.visual_active = false;
        // mouse state and the saved Visual area for "gv"
        (h.end_visual_save)();
        if !(h.virtual_active)() {
            (*field::<Pos>(*h.current_win, h.win_cursor)).extra = 0;
        }

        may_clear_cmdline(h);

        (h.adjust_cursor_eol)();
        (h.may_trigger_modechanged)();
    }
}
export!(reovim_end_visual_mode,end_visual_mode,() -> ());

const OP_LOWER: i32 = 12;
const OP_NR_ADD: i32 = 28;
const OP_NR_SUB: i32 = 29;
const MOD_MASK_SHIFT: i32 = 0x02;
const MOD_MASK_CTRL: i32 = 0x04;
const BACKWARD: i32 = -1;
const MT_CHAR_WISE: i32 = 0;
const MT_LINE_WISE: i32 = 1;
const MARK_MOVE_FAILED: i32 = 2;
const MARK_BEGIN_LINE: i32 = 1;
const CTRL_A: i32 = 1;
const CTRL_V: i32 = 22;
const MAXCOL: i32 = 0x7fff_ffff;
// Indexes into the host key table.
const K_S_RIGHT: usize = 0;
const K_DEL: usize = 12;
const K_KDEL: usize = 13;

unsafe fn oap(h: &NormalHost, cap: *mut c_void) -> *mut c_void {
    unsafe { load(cap, h.cap_oap) }
}
unsafe fn cmdchar(h: &NormalHost, cap: *mut c_void) -> *mut i32 {
    unsafe { field(cap, h.cap_cmdchar) }
}
unsafe fn count0(h: &NormalHost, cap: *mut c_void) -> i32 {
    unsafe { load(cap, h.cap_count0) }
}
unsafe fn count1(h: &NormalHost, cap: *mut c_void) -> *mut i32 {
    unsafe { field(cap, h.cap_count1) }
}
unsafe fn arg(h: &NormalHost, cap: *mut c_void) -> *mut i32 {
    unsafe { field(cap, h.cap_arg) }
}

/// Check if an operator was started but not finished yet.
/// Includes typing a count or a register name.
unsafe fn op_pending(h: &NormalHost) -> bool {
    unsafe {
        let cur = *h.current_oap;
        !(!cur.is_null()
            && !*h.finish_op
            && load::<i32>(cur, h.op_prev_opcount) == 0
            && load::<i32>(cur, h.op_prev_count0) == 0
            && load::<i32>(cur, h.op_type) == OP_NOP
            && load::<i32>(cur, h.op_regname) == 0)
    }
}
export!(reovim_op_pending,op_pending,() -> bool);

/// Set v:count and v:count1 according to "cap".
/// Set v:prevcount only when "set_prevcount" is true.
unsafe fn set_vcount_ca(h: &NormalHost, cap: *mut c_void, set_prevcount: *mut bool) {
    unsafe {
        let mut count = i64::from(count0(h, cap));

        // multiply with cap->opcount the same way as above
        let opcount = load::<i32>(cap, h.cap_opcount);
        if opcount != 0 {
            count = i64::from(opcount) * if count == 0 { 1 } else { count };
        }
        (h.set_vcount)(count, if count == 0 { 1 } else { count }, *set_prevcount);
        *set_prevcount = false; // only set v:prevcount once
    }
}
export!(reovim_set_vcount_ca,set_vcount_ca,(cap:*mut c_void,set_prevcount:*mut bool) -> ());

/// Undo the Visual mode change made by an uppercase Visual operator.
unsafe fn restore_visual_mode(h: &NormalHost) {
    unsafe {
        if *h.visual_mode_orig != 0 {
            *field::<i32>(*h.current_buf, h.buf_visual_mode) = *h.visual_mode_orig;
            *h.visual_mode_orig = 0;
        }
    }
}
export!(reovim_restore_visual_mode,restore_visual_mode,() -> ());

/// Prepare for redo of a normal command.
unsafe fn prep_redo_cmd(h: &NormalHost, cap: *mut c_void) {
    unsafe {
        prep_redo(
            h,
            load(oap(h, cap), h.op_regname),
            count0(h, cap),
            0,
            *cmdchar(h, cap),
            0,
            0,
            0,
        );
        if load::<i32>(cap, h.cap_nchar_len) > 0 {
            (h.redo_string)(field::<c_char>(cap, h.cap_nchar_composing));
        } else {
            (h.redo_char)(load(cap, h.cap_nchar));
        }
    }
}
export!(reovim_prep_redo_cmd,prep_redo_cmd,(cap:*mut c_void) -> ());

/// Remove the shift modifier from a special key.
unsafe fn unshift_special(h: &NormalHost, cap: *mut c_void) {
    unsafe {
        let c = cmdchar(h, cap);
        // The key table holds (shifted, plain) pairs.
        for pair in 0..6 {
            if *c == *h.keys.add(K_S_RIGHT + 2 * pair) {
                *c = *h.keys.add(K_S_RIGHT + 2 * pair + 1);
                break;
            }
        }
        *c = (h.simplify_key)(*c, h.mod_mask);
    }
}
export!(reovim_unshift_special,unshift_special,(cap:*mut c_void) -> ());

/// CTRL-W: Window commands
/// Nothing to do.
unsafe fn nv_nop(_h: &NormalHost, _cap: *mut c_void) {}
export!(reovim_nv_nop,nv_nop,(cap:*mut c_void) -> ());

/// <Help> and <F1> commands.
unsafe fn nv_help(h: &NormalHost, cap: *mut c_void) {
    unsafe {
        if !checkclearopq(h, oap(h, cap)) {
            (h.ex_help)();
        }
    }
}
export!(reovim_nv_help,nv_help,(cap:*mut c_void) -> ());

/// CTRL-A and CTRL-X: Add or subtract from letter or number under cursor.
unsafe fn nv_addsub(h: &NormalHost, cap: *mut c_void) {
    unsafe {
        let o = oap(h, cap);
        if (h.prompt_not_editable)() {
            clearopbeep(h, o);
        } else if !*h.visual_active && load::<i32>(o, h.op_type) == OP_NOP {
            prep_redo_cmd(h, cap);
            *field::<i32>(o, h.op_type) = if *cmdchar(h, cap) == CTRL_A {
                OP_NR_ADD
            } else {
                OP_NR_SUB
            };
            (h.op_addsub)(oap(h, cap), *count1(h, cap), *arg(h, cap) != 0);
            *field::<i32>(oap(h, cap), h.op_type) = OP_NOP;
        } else if *h.visual_active {
            (h.nv_operator)(cap);
        } else {
            clearop(h, o);
        }
    }
}
export!(reovim_nv_addsub,nv_addsub,(cap:*mut c_void) -> ());

/// CTRL-F, CTRL-B, etc: Scroll page up or down.
unsafe fn nv_page(h: &NormalHost, cap: *mut c_void) {
    unsafe {
        if checkclearop(h, oap(h, cap)) {
            return;
        }

        if *h.mod_mask & MOD_MASK_CTRL != 0 {
            // <C-PageUp>: tab page back; <C-PageDown>: tab page forward
            if *arg(h, cap) == BACKWARD {
                (h.goto_tabpage)(-*count1(h, cap));
            } else {
                (h.goto_tabpage)(count0(h, cap));
            }
        } else {
            (h.pagescroll)(*arg(h, cap), *count1(h, cap));
        }
    }
}
export!(reovim_nv_page,nv_page,(cap:*mut c_void) -> ());

/// CTRL-E and CTRL-Y: scroll a line up or down.
/// cap->arg must be true for CTRL-E.
unsafe fn nv_scroll_line(h: &NormalHost, cap: *mut c_void) {
    unsafe {
        if !checkclearop(h, oap(h, cap)) {
            (h.scroll_redraw)(*arg(h, cap), *count1(h, cap));
        }
    }
}
export!(reovim_nv_scroll_line,nv_scroll_line,(cap:*mut c_void) -> ());

/// "Q" command.
unsafe fn nv_regreplay(h: &NormalHost, cap: *mut c_void) {
    unsafe {
        if checkclearop(h, oap(h, cap)) {
            return;
        }

        loop {
            let c = count1(h, cap);
            let more = *c != 0;
            *c -= 1;
            if !more || *h.got_int {
                break;
            }
            if !(h.exec_recorded)() {
                clearopbeep(h, oap(h, cap));
                break;
            }
            (h.line_breakcheck)();
        }
    }
}
export!(reovim_nv_regreplay,nv_regreplay,(cap:*mut c_void) -> ());

/// Handle CTRL-G command.
unsafe fn nv_ctrlg(h: &NormalHost, cap: *mut c_void) {
    unsafe {
        if *h.visual_active {
            // toggle Selection/Visual mode
            *h.visual_select = !*h.visual_select;
            (h.may_trigger_modechanged)();
            (h.showmode)();
        } else if !checkclearop(h, oap(h, cap)) {
            // print full name if count given or :cd used
            (h.fileinfo)(count0(h, cap));
        }
    }
}
export!(reovim_nv_ctrlg,nv_ctrlg,(cap:*mut c_void) -> ());

/// Handle CTRL-H <Backspace> command.
unsafe fn nv_ctrlh(h: &NormalHost, cap: *mut c_void) {
    unsafe {
        if *h.visual_active && *h.visual_select {
            *cmdchar(h, cap) = i32::from(b'x'); // BS key behaves like 'x' in Select mode
            v_visop(h, cap);
        } else {
            (h.nv_left)(cap);
        }
    }
}
export!(reovim_nv_ctrlh,nv_ctrlh,(cap:*mut c_void) -> ());

/// CTRL-L: clear screen and redraw.
unsafe fn nv_clear(h: &NormalHost, cap: *mut c_void) {
    unsafe {
        if checkclearop(h, oap(h, cap)) {
            return;
        }
        // Clear all syntax states to force resyncing.
        (h.clear_syntax_and_redraw)();
    }
}
export!(reovim_nv_clear,nv_clear,(cap:*mut c_void) -> ());

/// CTRL-O: In Select mode: switch to Visual mode for one command.
/// Otherwise: Go to older pcmark.
unsafe fn nv_ctrlo(h: &NormalHost, cap: *mut c_void) {
    unsafe {
        if *h.visual_active && *h.visual_select {
            *h.visual_select = false;
            (h.may_trigger_modechanged)();
            (h.showmode)();
            *h.restart_visual_select = 2; // restart Select mode later
        } else {
            *count1(h, cap) = -*count1(h, cap);
            (h.nv_pcmark)(cap);
        }
    }
}
export!(reovim_nv_ctrlo,nv_ctrlo,(cap:*mut c_void) -> ());

/// CTRL-^ command, short for ":e #".  Works even when the alternate buffer is
/// not named.
unsafe fn nv_hat(h: &NormalHost, cap: *mut c_void) {
    unsafe {
        if !checkclearopq(h, oap(h, cap)) {
            (h.edit_alternate)(count0(h, cap));
        }
    }
}
export!(reovim_nv_hat,nv_hat,(cap:*mut c_void) -> ());

/// CTRL-T: backwards in tag stack
unsafe fn nv_tagpop(h: &NormalHost, cap: *mut c_void) {
    unsafe {
        if !checkclearopq(h, oap(h, cap)) {
            (h.tag_pop)(*count1(h, cap));
        }
    }
}
export!(reovim_nv_tagpop,nv_tagpop,(cap:*mut c_void) -> ());

/// Cursor up commands.
/// cap->arg is true for "-": Move cursor to first non-blank.
unsafe fn nv_up(h: &NormalHost, cap: *mut c_void) {
    unsafe {
        if *h.mod_mask & MOD_MASK_SHIFT != 0 {
            // <S-Up> is page up
            *arg(h, cap) = BACKWARD;
            nv_page(h, cap);
            return;
        }

        let o = oap(h, cap);
        *field::<i32>(o, h.op_motion_type) = MT_LINE_WISE;
        if !(h.cursor_up)(*count1(h, cap), load::<i32>(o, h.op_type) == OP_NOP) {
            clearopbeep(h, oap(h, cap));
        } else if *arg(h, cap) != 0 {
            (h.beginline_white_fix)();
        }
    }
}
export!(reovim_nv_up,nv_up,(cap:*mut c_void) -> ());

/// Implementation of '$', End and kEnd keys.
unsafe fn nv_end(h: &NormalHost, cap: *mut c_void) {
    unsafe {
        if *arg(h, cap) != 0 || *h.mod_mask & MOD_MASK_CTRL != 0 {
            // CTRL-END = goto last line
            *arg(h, cap) = 1;
            (h.nv_goto)(cap);
            *count1(h, cap) = 1; // to end of current line
        }
        (h.nv_dollar)(cap);
    }
}
export!(reovim_nv_end,nv_end,(cap:*mut c_void) -> ());

/// Handle "m" mark command.
unsafe fn nv_mark(h: &NormalHost, cap: *mut c_void) {
    unsafe {
        if checkclearop(h, oap(h, cap)) {
            return;
        }

        if !(h.setmark)(load(cap, h.cap_nchar)) {
            clearopbeep(h, oap(h, cap));
        }
    }
}
export!(reovim_nv_mark,nv_mark,(cap:*mut c_void) -> ());

/// "{" and "}" commands.
/// cmd->arg is BACKWARD for "{" and FORWARD for "}".
unsafe fn nv_findpar(h: &NormalHost, cap: *mut c_void) {
    unsafe {
        let o = oap(h, cap);
        *field::<i32>(o, h.op_motion_type) = MT_CHAR_WISE;
        *field::<bool>(o, h.op_inclusive) = false;
        *field::<bool>(o, h.op_use_reg_one) = true;
        *field::<i32>(*h.current_win, h.win_set_curswant) = 1;
        if !(h.findpar)(
            field::<bool>(o, h.op_inclusive),
            *arg(h, cap),
            *count1(h, cap),
        ) {
            clearopbeep(h, oap(h, cap));
            return;
        }
        (*field::<Pos>(*h.current_win, h.win_cursor)).extra = 0;
        if (h.fdo_block_typed)() && load::<i32>(oap(h, cap), h.op_type) == OP_NOP {
            (h.fold_open_cursor)();
        }
    }
}
export!(reovim_nv_findpar,nv_findpar,(cap:*mut c_void) -> ());

/// "u" command: Undo or make lower case.
unsafe fn nv_undo(h: &NormalHost, cap: *mut c_void) {
    unsafe {
        if load::<i32>(oap(h, cap), h.op_type) == OP_LOWER || *h.visual_active {
            // translate "<Visual>u" to "<Visual>gu" and "guu" to "gugu"
            *cmdchar(h, cap) = i32::from(b'g');
            *field::<i32>(cap, h.cap_nchar) = i32::from(b'u');
            (h.nv_operator)(cap);
        } else {
            nv_kundo(h, cap);
        }
    }
}
export!(reovim_nv_undo,nv_undo,(cap:*mut c_void) -> ());

/// <Undo> command.
unsafe fn nv_kundo(h: &NormalHost, cap: *mut c_void) {
    unsafe {
        if checkclearopq(h, oap(h, cap)) {
            return;
        }

        (h.u_undo)(*count1(h, cap));
        *field::<i32>(*h.current_win, h.win_set_curswant) = 1;
    }
}
export!(reovim_nv_kundo,nv_kundo,(cap:*mut c_void) -> ());

/// Move the cursor to the mark position
///
/// Wrapper to mark_move_to() that also handles normal mode command arguments.
unsafe fn nv_mark_move_to(h: &NormalHost, cap: *mut c_void, flags: i32, fm: *mut c_void) -> i32 {
    unsafe {
        let res = (h.mark_move_to)(fm, flags);
        if res & MARK_MOVE_FAILED != 0 {
            clearop(h, oap(h, cap));
        }
        let o = oap(h, cap);
        *field::<i32>(o, h.op_motion_type) = if flags & MARK_BEGIN_LINE != 0 {
            MT_LINE_WISE
        } else {
            MT_CHAR_WISE
        };
        if *cmdchar(h, cap) == i32::from(b'`') {
            *field::<bool>(o, h.op_use_reg_one) = true;
        }
        *field::<bool>(o, h.op_inclusive) = false; // ignored if not kMTCharWise
        *field::<i32>(*h.current_win, h.win_set_curswant) = 1;
        res
    }
}
export!(reovim_nv_mark_move_to,nv_mark_move_to,(cap:*mut c_void,flags:i32,fm:*mut c_void) -> i32);

/// Handle commands that are operators in Visual mode.
unsafe fn v_visop(h: &NormalHost, cap: *mut c_void) {
    unsafe {
        const TRANS: &[u8] = b"YyDdCcxdXdAAIIrr";
        let c = cmdchar(h, cap);

        // Uppercase means linewise, except in block mode, then "D" deletes till
        // the end of the line, and "C" replaces till EOL
        if (i32::from(b'A')..=i32::from(b'Z')).contains(&*c) {
            if *h.visual_mode != CTRL_V {
                *h.visual_mode_orig = *h.visual_mode;
                *h.visual_mode = i32::from(b'V');
            } else if *c == i32::from(b'C') || *c == i32::from(b'D') {
                *field::<i32>(*h.current_win, h.win_curswant) = MAXCOL;
            }
        }
        // Callers only pass a character from TRANS.
        let at = TRANS.iter().position(|&t| i32::from(t) == *c).unwrap_or(0);
        *c = i32::from(TRANS[at + 1]);
        (h.nv_operator)(cap);
    }
}
export!(reovim_v_visop,v_visop,(cap:*mut c_void) -> ());

/// "s" and "S" commands.
unsafe fn nv_subst(h: &NormalHost, cap: *mut c_void) {
    unsafe {
        if (h.prompt_not_editable)() {
            clearopbeep(h, oap(h, cap));
            return;
        }
        if *h.visual_active {
            // "vs" and "vS" are the same as "vc"
            if *cmdchar(h, cap) == i32::from(b'S') {
                *h.visual_mode_orig = *h.visual_mode;
                *h.visual_mode = i32::from(b'V');
            }
            *cmdchar(h, cap) = i32::from(b'c');
            (h.nv_operator)(cap);
        } else {
            nv_optrans(h, cap);
        }
    }
}
export!(reovim_nv_subst,nv_subst,(cap:*mut c_void) -> ());

/// Abbreviated commands.
unsafe fn nv_abbrev(h: &NormalHost, cap: *mut c_void) {
    unsafe {
        let c = cmdchar(h, cap);
        if *c == *h.keys.add(K_DEL) || *c == *h.keys.add(K_KDEL) {
            *c = i32::from(b'x'); // DEL key behaves like 'x'
        }

        // in Visual mode these commands are operators
        if *h.visual_active {
            v_visop(h, cap);
        } else {
            nv_optrans(h, cap);
        }
    }
}
export!(reovim_nv_abbrev,nv_abbrev,(cap:*mut c_void) -> ());

/// Translate a command into another command.
unsafe fn nv_optrans(h: &NormalHost, cap: *mut c_void) {
    unsafe {
        const AR: [&core::ffi::CStr; 8] =
            [c"dl", c"dh", c"d$", c"c$", c"cl", c"cc", c"yy", c":s\r"];
        const STR: &[u8] = b"xXDCsSY&";

        if !checkclearopq(h, oap(h, cap)) {
            if count0(h, cap) != 0 {
                (h.stuff_number)(count0(h, cap));
            }
            // Callers only pass a character from STR; C truncates to char first.
            let c = *cmdchar(h, cap) as u8;
            let at = STR.iter().position(|&t| t == c).unwrap_or(0);
            (h.stuff_string)(AR[at].as_ptr());
        }
        *field::<i32>(cap, h.cap_opcount) = 0;
    }
}
export!(reovim_nv_optrans,nv_optrans,(cap:*mut c_void) -> ());
