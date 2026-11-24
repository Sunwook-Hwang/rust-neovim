//! Normal mode commands (normal.c).
mod command_index;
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
    pub visual_reselect: *mut i32,
    pub op_inclusive: usize,
    pub visual_select: *mut bool,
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
    pub finish_op: *mut bool,
    pub visual_mode_orig: *mut i32,
    pub visual_mode: *mut i32,
    pub current_buf: *mut *mut c_void,
    pub keys: *const i32,
    pub mod_mask: *mut i32,
    pub got_int: *mut bool,
    pub restart_visual_select: *mut i32,
    pub cursor_up: unsafe extern "C-unwind" fn(i32, bool) -> bool,
    pub cap_searchbuf: usize,
    pub cap_extra_char: usize,
    pub op_start: usize,
    pub buf_line_count: usize,
    pub fdo_ids: *const i32,
    pub cmdwin_type: *const i32,
    pub cmdwin_result: *mut i32,
    pub restart_edit: *mut i32,
    pub arrow_used: *const bool,
    pub ins_at_eol: *mut bool,
    pub visual_select_reg: *mut i32,
    pub cursor_down: unsafe extern "C-unwind" fn(i32, bool) -> bool,
    pub buf_last_insert: usize,
    pub reg_executing: *const i32,
    pub may_garbage_collect: *mut bool,
    pub state: *mut i32,
    pub cursor_line_ptr: unsafe extern "C-unwind" fn() -> *mut c_char,
    pub cursor_line_len: unsafe extern "C-unwind" fn() -> i32,
    pub buf_op_start: usize,
    pub buf_op_end: usize,
    pub buf_visual_start: usize,
    pub buf_visual_end: usize,
    pub buf_visual_curswant: usize,
    pub buf_visual_mode_eval: usize,
    pub redraw_mode: *mut bool,
    pub mode_displayed: *const bool,
    pub clear_cmdline: *mut bool,
    pub current_win: *mut *mut c_void,
    pub win_cursor: usize,
    pub visual: *mut Pos,
    pub selection: *const *const u8,
    pub visual_select_exclu_adj: *mut bool,
    pub end_visual_mode: unsafe extern "C-unwind" fn(),
    pub input_state: *const crate::input::state::StateHost,
    pub folds: *const c_void,
    pub messages: *const crate::message::Host,
    pub command_line: *const crate::completion::boundary::BoundaryHost,
    pub opcount: *mut i32,
    pub commands: *const command_index::NormalCommand,
    pub command_index: *const i16,
    pub command_count: usize,
    pub max_linear: *const i32,
    pub reg_recording: *const i32,
    pub start_selection_keys: *const bool,
    pub stop_selection_keys: *const bool,
    pub did_timestamps: *mut bool,
    pub exmode: *mut bool,
    pub foldopen_flags: *const u32,
    pub foldopen_all: usize,
    pub showcmd: *mut u8,
    pub saved_showcmd: *mut u8,
    pub showcmd_visual: *mut bool,
    pub showcmd_clear: *mut bool,
    pub showbreak: *mut *mut u8,
    pub empty_option: *mut u8,
    pub win_showbreak: usize,
    pub win_redraw_status: usize,
    pub ui_messages: usize,
    pub showcmd_ignored: *const i32,
    pub ex_normal_busy: *const i32,
    pub no_zero_mapping: *mut i32,
    pub buf_keyword_table: usize,
    pub scroll_options: *const *const c_char,
    pub did_syncbind: *mut bool,
    pub end_key: usize,
    pub keypad_end: usize,
    pub ops: *const crate::value::operators::OpsHost,
    pub objects: *const c_void,
    pub buf_matchpairs: usize,
    pub buf_prompt_start: usize,
    pub buf_ml_flags: usize,
    pub smarttab: *const i32,
    pub buf_expandtab: usize,
    pub command_key: usize,
    pub lua_key: usize,
    pub buf_nwindows: usize,
    pub keywordprg: *const *const u8,
    pub buf_keywordprg: usize,
    pub tag_at_cursor: *mut bool,
    pub spell_navigation: *const crate::spell::navigation::NavigationHost,
    pub word_list: *const crate::spell::wordlist::WordListHost,
    pub path_search: *const crate::search::patterns::PathHost,
    pub mouse_click: *const crate::cursor::mouse::click::Host,
    pub right_release: usize,
    pub left_mouse: usize,
    pub change_events: *const crate::value::normal_events::NormalEvents,
    pub tab_diff_update: usize,
    pub zero_key: usize,
    pub keypad_enter: usize,
    pub buf_iminsert: usize,
    pub did_cursorhold: *mut bool,
    pub no_undo_sync: *mut i32,
    pub keypad_home: usize,
}
const _: () = assert!(core::mem::size_of::<NormalHost>() == 129 * 8);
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
mod brackets;
mod ex_commands;
pub(crate) mod ident;
mod prefixes;
mod replace;
pub(crate) mod retired;
mod screen_motion;
pub(crate) mod scrollbind;
pub(crate) use scrollbind::reovim_check_scrollbind;
pub(crate) mod showcmd;
pub(crate) mod state;
mod visual_commands;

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
    _h: &NormalHost,
    regname: i32,
    num: i32,
    cmd1: i32,
    cmd2: i32,
    cmd3: i32,
    cmd4: i32,
    cmd5: i32,
) {
    unsafe {
        crate::value::normal_mode::retired::entry_prep_redo_num2(
            regname, num, cmd1, cmd2, 0, cmd3, cmd4, cmd5,
        )
    }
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
    _h: &NormalHost,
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
        crate::value::normal_mode::retired::ResetRedobuff();
        if regname != 0 {
            // yank from specified buffer
            crate::value::normal_mode::retired::AppendCharToRedobuff(i32::from(b'"'));
            crate::value::normal_mode::retired::AppendCharToRedobuff(regname);
        }
        if num1 != 0 {
            crate::value::normal_mode::retired::callbacks::redo_number(num1);
        }
        if cmd1 != 0 {
            crate::value::normal_mode::retired::AppendCharToRedobuff(cmd1);
        }
        if cmd2 != 0 {
            crate::value::normal_mode::retired::AppendCharToRedobuff(cmd2);
        }
        if num2 != 0 {
            crate::value::normal_mode::retired::callbacks::redo_number(num2);
        }
        if cmd3 != 0 {
            crate::value::normal_mode::retired::AppendCharToRedobuff(cmd3);
        }
        if cmd4 != 0 {
            crate::value::normal_mode::retired::AppendCharToRedobuff(cmd4);
        }
        if cmd5 != 0 {
            crate::value::normal_mode::retired::AppendCharToRedobuff(cmd5);
        }
    }
}
export!(reovim_prep_redo_num2,prep_redo_num2,(regname:i32,num1:i32,cmd1:i32,cmd2:i32,num2:i32,cmd3:i32,cmd4:i32,cmd5:i32) -> ());

/// Reset VIsual_active and VIsual_reselect.
unsafe fn reset_visual_and_resel(h: &NormalHost) {
    unsafe {
        if *h.visual_active {
            (h.end_visual_mode)();
            crate::value::normal_mode::retired::callbacks::redraw_inverted(); // delete the inversion later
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
            crate::value::normal_mode::retired::callbacks::redraw_inverted(); // delete the inversion later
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
            crate::value::normal_mode::retired::callbacks::adjust_pos(pp);
            if crate::value::normal_mode::retired::callbacks::virtual_is_active() {
                // Put the cursor on the last cell of the character.
                (*pp).extra =
                    crate::value::normal_mode::retired::callbacks::char_cells_minus_one(pp);
            }
        } else if (*pp).line > 1 {
            (*pp).line -= 1;
            (*pp).col = crate::value::normal_mode::retired::callbacks::line_len((*pp).line);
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
            && crate::value::normal_mode::retired::gchar_cursor() != 0
            && ((*v).line, (*v).col, (*v).extra) < ((*cur).line, (*cur).col, (*cur).extra)
        {
            crate::value::normal_mode::retired::inc_cursor();
            *field::<bool>(load(cap, h.cap_oap), h.op_inclusive) = false;
            *h.visual_select_exclu_adj = true;
        }
    }
}
export!(reovim_adjust_for_sel,adjust_for_sel,(cap:*mut c_void) -> ());

/// Start Select mode, if "c" is in 'selectmode' and not in a mapping or menu.
unsafe fn may_start_select(h: &NormalHost, c: i32) {
    unsafe {
        *h.visual_select = (c == i32::from(b'o')
            || (crate::value::normal_mode::retired::callbacks::stuff_is_empty()
                && crate::value::normal_mode::retired::callbacks::typed()))
            && crate::value::normal_mode::retired::callbacks::selectmode_has(c);
    }
}
export!(reovim_may_start_select,may_start_select,(c:i32) -> ());

/// Start selection for Shift-movement keys.
unsafe fn start_selection(h: &NormalHost) {
    unsafe {
        // if 'selectmode' contains "key", start Select mode
        may_start_select(h, i32::from(b'k'));
        crate::value::normal_mode::retired::callbacks::start_visual(i32::from(b'v'));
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
            showcmd::clear_showcmd(h);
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
        crate::value::normal_mode::retired::callbacks::end_visual_save();
        if !crate::value::normal_mode::retired::callbacks::virtual_is_active() {
            (*field::<Pos>(*h.current_win, h.win_cursor)).extra = 0;
        }

        may_clear_cmdline(h);

        crate::value::normal_mode::retired::adjust_cursor_eol();
        crate::value::normal_mode::retired::may_trigger_modechanged();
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
        crate::value::normal_mode::retired::set_vcount(
            count,
            if count == 0 { 1 } else { count },
            *set_prevcount,
        );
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
            crate::value::normal_mode::retired::AppendToRedobuff(
                field::<c_char>(cap, h.cap_nchar_composing).cast(),
            );
        } else {
            crate::value::normal_mode::retired::AppendCharToRedobuff(load(cap, h.cap_nchar));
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
        *c = crate::value::normal_mode::retired::callbacks::simplify(*c, h.mod_mask);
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
            crate::value::normal_mode::retired::callbacks::help();
        }
    }
}
export!(reovim_nv_help,nv_help,(cap:*mut c_void) -> ());

/// CTRL-A and CTRL-X: Add or subtract from letter or number under cursor.
unsafe fn nv_addsub(h: &NormalHost, cap: *mut c_void) {
    unsafe {
        let o = oap(h, cap);
        if crate::value::normal_mode::retired::callbacks::prompt_not_editable() {
            clearopbeep(h, o);
        } else if !*h.visual_active && load::<i32>(o, h.op_type) == OP_NOP {
            prep_redo_cmd(h, cap);
            *field::<i32>(o, h.op_type) = if *cmdchar(h, cap) == CTRL_A {
                OP_NR_ADD
            } else {
                OP_NR_SUB
            };
            crate::value::normal_mode::retired::op_addsub(
                oap(h, cap),
                *count1(h, cap),
                *arg(h, cap) != 0,
            );
            *field::<i32>(oap(h, cap), h.op_type) = OP_NOP;
        } else if *h.visual_active {
            crate::value::normal_mode::retired::nv_operator(cap);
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
                crate::value::normal_mode::retired::goto_tabpage(-*count1(h, cap));
            } else {
                crate::value::normal_mode::retired::goto_tabpage(count0(h, cap));
            }
        } else {
            crate::value::normal_mode::retired::callbacks::page_scroll(
                *arg(h, cap),
                *count1(h, cap),
            );
        }
    }
}
export!(reovim_nv_page,nv_page,(cap:*mut c_void) -> ());

/// CTRL-E and CTRL-Y: scroll a line up or down.
/// cap->arg must be true for CTRL-E.
unsafe fn nv_scroll_line(h: &NormalHost, cap: *mut c_void) {
    unsafe {
        if !checkclearop(h, oap(h, cap)) {
            crate::value::normal_mode::retired::scroll_redraw(*arg(h, cap), *count1(h, cap));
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
            if !crate::value::normal_mode::retired::callbacks::exec_recorded() {
                clearopbeep(h, oap(h, cap));
                break;
            }
            crate::value::normal_mode::retired::line_breakcheck();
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
            crate::value::normal_mode::retired::may_trigger_modechanged();
            crate::value::normal_mode::retired::callbacks::show_mode();
        } else if !checkclearop(h, oap(h, cap)) {
            // print full name if count given or :cd used
            crate::value::normal_mode::retired::callbacks::file_info(count0(h, cap));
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
            crate::value::normal_mode::retired::nv_left(cap);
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
        crate::value::normal_mode::retired::callbacks::clear_syntax_and_redraw();
    }
}
export!(reovim_nv_clear,nv_clear,(cap:*mut c_void) -> ());

/// CTRL-O: In Select mode: switch to Visual mode for one command.
/// Otherwise: Go to older pcmark.
unsafe fn nv_ctrlo(h: &NormalHost, cap: *mut c_void) {
    unsafe {
        if *h.visual_active && *h.visual_select {
            *h.visual_select = false;
            crate::value::normal_mode::retired::may_trigger_modechanged();
            crate::value::normal_mode::retired::callbacks::show_mode();
            *h.restart_visual_select = 2; // restart Select mode later
        } else {
            *count1(h, cap) = -*count1(h, cap);
            crate::value::normal_mode::retired::nv_pcmark(cap);
        }
    }
}
export!(reovim_nv_ctrlo,nv_ctrlo,(cap:*mut c_void) -> ());

/// CTRL-^ command, short for ":e #".  Works even when the alternate buffer is
/// not named.
unsafe fn nv_hat(h: &NormalHost, cap: *mut c_void) {
    unsafe {
        if !checkclearopq(h, oap(h, cap)) {
            crate::value::normal_mode::retired::callbacks::edit_alternate(count0(h, cap));
        }
    }
}
export!(reovim_nv_hat,nv_hat,(cap:*mut c_void) -> ());

/// CTRL-T: backwards in tag stack
unsafe fn nv_tagpop(h: &NormalHost, cap: *mut c_void) {
    unsafe {
        if !checkclearopq(h, oap(h, cap)) {
            crate::value::normal_mode::retired::callbacks::tag_pop(*count1(h, cap));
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
            crate::value::normal_mode::retired::callbacks::beginline_white_fix();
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
            crate::value::normal_mode::retired::nv_goto(cap);
            *count1(h, cap) = 1; // to end of current line
        }
        crate::value::normal_mode::retired::nv_dollar(cap);
    }
}
export!(reovim_nv_end,nv_end,(cap:*mut c_void) -> ());

/// Handle "m" mark command.
unsafe fn nv_mark(h: &NormalHost, cap: *mut c_void) {
    unsafe {
        if checkclearop(h, oap(h, cap)) {
            return;
        }

        if !crate::value::normal_mode::retired::callbacks::set_mark(load(cap, h.cap_nchar)) {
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
        if !crate::value::normal_mode::retired::callbacks::find_par(
            field::<bool>(o, h.op_inclusive),
            *arg(h, cap),
            *count1(h, cap),
        ) {
            clearopbeep(h, oap(h, cap));
            return;
        }
        (*field::<Pos>(*h.current_win, h.win_cursor)).extra = 0;
        if crate::value::normal_mode::retired::callbacks::fdo_block_typed()
            && load::<i32>(oap(h, cap), h.op_type) == OP_NOP
        {
            crate::value::normal_mode::retired::foldOpenCursor();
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
            crate::value::normal_mode::retired::nv_operator(cap);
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

        crate::value::normal_mode::retired::u_undo(*count1(h, cap));
        *field::<i32>(*h.current_win, h.win_set_curswant) = 1;
    }
}
export!(reovim_nv_kundo,nv_kundo,(cap:*mut c_void) -> ());

/// Move the cursor to the mark position
///
/// Wrapper to mark_move_to() that also handles normal mode command arguments.
unsafe fn nv_mark_move_to(h: &NormalHost, cap: *mut c_void, flags: i32, fm: *mut c_void) -> i32 {
    unsafe {
        let res = crate::value::normal_mode::retired::callbacks::mark_move(fm, flags);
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
        crate::value::normal_mode::retired::nv_operator(cap);
    }
}
export!(reovim_v_visop,v_visop,(cap:*mut c_void) -> ());

/// "s" and "S" commands.
unsafe fn nv_subst(h: &NormalHost, cap: *mut c_void) {
    unsafe {
        if crate::value::normal_mode::retired::callbacks::prompt_not_editable() {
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
            crate::value::normal_mode::retired::nv_operator(cap);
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
                crate::value::normal_mode::retired::stuffnumReadbuff(count0(h, cap));
            }
            // Callers only pass a character from STR; C truncates to char first.
            let c = *cmdchar(h, cap) as u8;
            let at = STR.iter().position(|&t| t == c).unwrap_or(0);
            crate::value::normal_mode::retired::stuffReadbuff(AR[at].as_ptr().cast());
        }
        *field::<i32>(cap, h.cap_opcount) = 0;
    }
}
export!(reovim_nv_optrans,nv_optrans,(cap:*mut c_void) -> ());

const OP_DELETE: i32 = 1;
const OP_YANK: i32 = 2;
const OP_LSHIFT: i32 = 4;
const OP_RSHIFT: i32 = 5;
const OP_TILDE: i32 = 7;
const OP_UPPER: i32 = 11;
const OP_ROT13: i32 = 15;
const BL_WHITE: i32 = 1;
const BL_SOL: i32 = 2;
const BL_FIX: i32 = 4;
const SEARCH_MARK: i32 = 0x200;
const FORWARD: i32 = 1;
const MARK_MOVE_SUCCESS: i32 = 1;
const MARK_SWITCHED_BUF: i32 = 4;
const MARK_CHANGED_LINE: i32 = 16;
const MARK_CHANGED_CURSOR: i32 = 32;
const MARK_CONTEXT: i32 = 2;
const MARK_NO_CONTEXT: i32 = 4;
const MARK_SET_VIEW: i32 = 8;
const MARK_JUMP_LIST: i32 = 16;
const CTRL_C: i32 = 3;
const CTRL_G: i32 = 7;
const TAB: i32 = 9;
const CAR: i32 = 13;
const CTRL_N: i32 = 14;
const CTRL_Q: i32 = 17;
const ESC: i32 = 27;
// Indexes into the host 'foldopen' flag table.
const FDO_HOR: usize = 0;
const FDO_SEARCH: usize = 1;
const FDO_PERCENT: usize = 2;
const FDO_MARK: usize = 3;
const FDO_JUMP: usize = 4;

unsafe fn cursor(h: &NormalHost) -> *mut Pos {
    unsafe { field(*h.current_win, h.win_cursor) }
}
unsafe fn same_pos(a: *const Pos, b: *const Pos) -> bool {
    unsafe { (*a).line == (*b).line && (*a).col == (*b).col && (*a).extra == (*b).extra }
}
unsafe fn op_type(h: &NormalHost, cap: *mut c_void) -> i32 {
    unsafe { load(oap(h, cap), h.op_type) }
}
unsafe fn set_motion(h: &NormalHost, cap: *mut c_void, motion_type: i32) {
    unsafe { *field::<i32>(oap(h, cap), h.op_motion_type) = motion_type }
}
unsafe fn set_inclusive(h: &NormalHost, cap: *mut c_void, inclusive: bool) {
    unsafe { *field::<bool>(oap(h, cap), h.op_inclusive) = inclusive }
}
unsafe fn set_curswant_later(h: &NormalHost, on: bool) {
    unsafe { *field::<i32>(*h.current_win, h.win_set_curswant) = i32::from(on) }
}
unsafe fn line_count(h: &NormalHost) -> i32 {
    unsafe { load(*h.current_buf, h.buf_line_count) }
}
/// 'foldopen' contains the flag, the key was typed and no operator is pending.
unsafe fn fold_open_wanted(h: &NormalHost, cap: *mut c_void, flag: usize) -> bool {
    unsafe {
        crate::value::normal_mode::retired::callbacks::fdo_has(*h.fdo_ids.add(flag))
            && crate::value::normal_mode::retired::callbacks::key_typed()
            && op_type(h, cap) == OP_NOP
    }
}

/// Cursor down commands.
/// cap->arg is true for CR and "+": Move cursor to first non-blank.
unsafe fn nv_down(h: &NormalHost, cap: *mut c_void) {
    unsafe {
        if *h.mod_mask & MOD_MASK_SHIFT != 0 {
            // <S-Down> is page down
            *arg(h, cap) = FORWARD;
            nv_page(h, cap);
        } else if crate::value::normal_mode::retired::callbacks::buf_quickfix()
            && *cmdchar(h, cap) == CAR
        {
            // Quickfix window only: view the result under the cursor.
            crate::value::normal_mode::retired::callbacks::view_result();
        } else {
            // In the cmdline window and prompt buffer <CR> executes the command.
            if *h.cmdwin_type != 0 && *cmdchar(h, cap) == CAR {
                *h.cmdwin_result = CAR;
            } else if crate::value::normal_mode::retired::callbacks::buf_prompt()
                && *cmdchar(h, cap) == CAR
                && (*cursor(h)).line == line_count(h)
            {
                // In a prompt buffer a <CR> in the last line invokes the callback.
                crate::value::normal_mode::retired::prompt_invoke_callback();
                if *h.restart_edit == 0 {
                    *h.restart_edit = i32::from(b'a');
                }
            } else {
                set_motion(h, cap, MT_LINE_WISE);
                if !(h.cursor_down)(*count1(h, cap), op_type(h, cap) == OP_NOP) {
                    clearopbeep(h, oap(h, cap));
                } else if *arg(h, cap) != 0 {
                    crate::value::normal_mode::retired::beginline(BL_WHITE | BL_FIX);
                }
            }
        }
    }
}
export!(reovim_nv_down,nv_down,(cap:*mut c_void) -> ());

/// Implementation of '$', End and kEnd keys: move to the end of the line.
unsafe fn nv_dollar(h: &NormalHost, cap: *mut c_void) {
    unsafe {
        set_motion(h, cap, MT_CHAR_WISE);
        set_inclusive(h, cap, true);
        // In virtual mode when off the edge of a line and an operator
        // is pending (whew!) keep the cursor where it is.
        // Otherwise, send it to the end of the line.
        if !crate::value::normal_mode::retired::callbacks::virtual_is_active()
            || crate::value::normal_mode::retired::gchar_cursor() != 0
            || op_type(h, cap) == OP_NOP
        {
            *field::<i32>(*h.current_win, h.win_curswant) = MAXCOL; // so we stay at the end
        }
        if !(h.cursor_down)(*count1(h, cap) - 1, op_type(h, cap) == OP_NOP) {
            clearopbeep(h, oap(h, cap));
        } else if fold_open_wanted(h, cap, FDO_HOR) {
            crate::value::normal_mode::retired::foldOpenCursor();
        }
    }
}
export!(reovim_nv_dollar,nv_dollar,(cap:*mut c_void) -> ());

/// Search commands "/" and "?".
/// If cap->arg is true don't set PC mark.
unsafe fn nv_search(h: &NormalHost, cap: *mut c_void) {
    unsafe {
        let o = oap(h, cap);
        let save_cursor = *cursor(h);

        if *cmdchar(h, cap) == i32::from(b'?') && load::<i32>(o, h.op_type) == OP_ROT13 {
            // Translate "g??" to "g?g?"
            *cmdchar(h, cap) = i32::from(b'g');
            *field::<i32>(cap, h.cap_nchar) = i32::from(b'?');
            nv_operator(h, cap);
            return;
        }

        // When using 'incsearch' the cursor may be moved to set a different search
        // start position.
        let buf = crate::value::normal_mode::retired::callbacks::get_cmdline(
            *cmdchar(h, cap),
            *count1(h, cap),
        );
        *field::<*mut c_char>(cap, h.cap_searchbuf) = buf;

        if buf.is_null() {
            clearop(h, o);
            return;
        }

        let len = core::ffi::CStr::from_ptr(buf).to_bytes().len();
        let moved = !same_pos(&save_cursor, cursor(h));
        normal_search(
            h,
            cap,
            *cmdchar(h, cap),
            buf,
            len,
            if *arg(h, cap) != 0 || moved {
                0
            } else {
                SEARCH_MARK
            },
            ptr::null_mut(),
        );
    }
}
export!(reovim_nv_search,nv_search,(cap:*mut c_void) -> ());

/// Handle "N" and "n" commands.
/// cap->arg is SEARCH_REV for "N", 0 for "n".
unsafe fn nv_next(h: &NormalHost, cap: *mut c_void) {
    unsafe {
        let old = *cursor(h);
        let mut wrapped = 0;
        let opt = SEARCH_MARK | *arg(h, cap);
        let i = normal_search(h, cap, 0, ptr::null_mut(), 0, opt, &mut wrapped);

        if i == 1 && wrapped == 0 && same_pos(&old, cursor(h)) {
            // Avoid getting stuck on the current cursor position, which can happen when
            // an offset is given and the cursor is on the last char in the buffer:
            // Repeat with count + 1.
            *count1(h, cap) += 1;
            normal_search(
                h,
                cap,
                0,
                ptr::null_mut(),
                0,
                SEARCH_MARK | *arg(h, cap),
                ptr::null_mut(),
            );
            *count1(h, cap) -= 1;
        }

        // Redraw the window to refresh the highlighted matches.
        if i > 0 {
            crate::value::normal_mode::retired::callbacks::redraw_for_hlsearch();
        }
    }
}
export!(reovim_nv_next,nv_next,(cap:*mut c_void) -> ());

/// Search for "pat" in direction "dir" ('/' or '?', 0 for repeat).
/// Uses only cap->count1 and cap->oap from "cap".
///
/// @return  0 for failure, 1 for found, 2 for found and line offset added.
unsafe fn normal_search(
    h: &NormalHost,
    cap: *mut c_void,
    dir: i32,
    pat: *mut c_char,
    patlen: usize,
    opt: i32,
    wrapped: *mut i32,
) -> i32 {
    unsafe {
        let prev_cursor = *cursor(h);

        set_motion(h, cap, MT_CHAR_WISE);
        set_inclusive(h, cap, false);
        *field::<bool>(oap(h, cap), h.op_use_reg_one) = true;
        set_curswant_later(h, true);

        let i = crate::value::normal_mode::retired::callbacks::search(
            oap(h, cap),
            dir,
            pat,
            patlen,
            *count1(h, cap),
            opt,
            wrapped,
        );
        if i == 0 {
            clearop(h, oap(h, cap));
        } else {
            if i == 2 {
                set_motion(h, cap, MT_LINE_WISE);
            }
            (*cursor(h)).extra = 0;
            if op_type(h, cap) == OP_NOP
                && crate::value::normal_mode::retired::callbacks::fdo_has(
                    *h.fdo_ids.add(FDO_SEARCH),
                )
                && crate::value::normal_mode::retired::callbacks::key_typed()
            {
                crate::value::normal_mode::retired::foldOpenCursor();
            }
        }

        // Redraw the window to refresh the highlighted matches.
        if !same_pos(cursor(h), &prev_cursor) {
            crate::value::normal_mode::retired::callbacks::redraw_for_hlsearch();
        }

        // "/$" will put the cursor after the end of the line, may need to
        // correct that here
        crate::value::normal_mode::retired::callbacks::check_cursor_cb();
        i
    }
}
export!(reovim_normal_search,normal_search,(cap:*mut c_void,dir:i32,pat:*mut c_char,patlen:usize,opt:i32,wrapped:*mut i32) -> i32);

/// Character search commands.
/// cap->arg is BACKWARD for 'F' and 'T', FORWARD for 'f' and 't', true for
/// ',' and false for ';'.
/// cap->nchar is NUL for ',' and ';' (repeat the search)
unsafe fn nv_csearch(h: &NormalHost, cap: *mut c_void) {
    unsafe {
        let mut cursor_dec = false;

        // If adjusted cursor position previously, unadjust it.
        if **h.selection == b'e'
            && *h.visual_active
            && *h.visual_mode == i32::from(b'v')
            && *h.visual_select_exclu_adj
        {
            unadjust_for_sel(h);
            cursor_dec = true;
        }

        let c = *cmdchar(h, cap);
        let t_cmd = c == i32::from(b't') || c == i32::from(b'T');

        set_motion(h, cap, MT_CHAR_WISE);
        if load::<i32>(cap, h.cap_nchar) < 0
            || !crate::value::normal_mode::retired::callbacks::search_char(cap, t_cmd)
        {
            clearopbeep(h, oap(h, cap));
            // Revert unadjust when failed.
            if cursor_dec {
                adjust_for_sel(h, cap);
            }
            return;
        }

        set_curswant_later(h, true);
        // Include a Tab for "tx" and for "dfx".
        if crate::value::normal_mode::retired::gchar_cursor() == TAB
            && crate::value::normal_mode::retired::callbacks::virtual_is_active()
            && *arg(h, cap) == FORWARD
            && (t_cmd || op_type(h, cap) != OP_NOP)
        {
            (*cursor(h)).extra =
                crate::value::normal_mode::retired::callbacks::char_cells_minus_one(cursor(h));
        } else {
            (*cursor(h)).extra = 0;
        }
        adjust_for_sel(h, cap);
        if fold_open_wanted(h, cap, FDO_HOR) {
            crate::value::normal_mode::retired::foldOpenCursor();
        }
    }
}
export!(reovim_nv_csearch,nv_csearch,(cap:*mut c_void) -> ());

/// Handle Normal mode "%" command.
unsafe fn nv_percent(h: &NormalHost, cap: *mut c_void) {
    unsafe {
        let lnum = (*cursor(h)).line;

        set_inclusive(h, cap, true);
        let n = count0(h, cap);
        if n != 0 {
            // {cnt}% : goto {cnt} percentage in file
            if n > 100 {
                clearopbeep(h, oap(h, cap));
            } else {
                set_motion(h, cap, MT_LINE_WISE);
                crate::value::normal_mode::retired::setpcmark();
                // Round up, so 'normal 100%' always jumps at the line line.
                // Beyond 21474836 lines, (count * 100 + 99) would overflow on
                // 32bits, so use a formula with less accuracy to avoid overflows.
                let count = line_count(h);
                let target = if count >= 21_474_836 {
                    (count + 99) / 100 * n
                } else {
                    (count * n + 99) / 100
                };
                (*cursor(h)).line = target.max(1).min(line_count(h));
                crate::value::normal_mode::retired::beginline(BL_SOL | BL_FIX);
            }
        } else {
            // "%" : go to matching paren
            set_motion(h, cap, MT_CHAR_WISE);
            *field::<bool>(oap(h, cap), h.op_use_reg_one) = true;
            let pos = crate::value::normal_mode::retired::callbacks::find_match(oap(h, cap));
            if pos.is_null() {
                clearopbeep(h, oap(h, cap));
            } else {
                crate::value::normal_mode::retired::setpcmark();
                *cursor(h) = *pos;
                set_curswant_later(h, true);
                (*cursor(h)).extra = 0;
                adjust_for_sel(h, cap);
            }
        }
        if op_type(h, cap) == OP_NOP
            && lnum != (*cursor(h)).line
            && crate::value::normal_mode::retired::callbacks::fdo_has(*h.fdo_ids.add(FDO_PERCENT))
            && crate::value::normal_mode::retired::callbacks::key_typed()
        {
            crate::value::normal_mode::retired::foldOpenCursor();
        }
    }
}
export!(reovim_nv_percent,nv_percent,(cap:*mut c_void) -> ());

/// Handle "(" and ")" commands.
/// cap->arg is BACKWARD for "(" and FORWARD for ")".
unsafe fn nv_brace(h: &NormalHost, cap: *mut c_void) {
    unsafe {
        set_motion(h, cap, MT_CHAR_WISE);
        *field::<bool>(oap(h, cap), h.op_use_reg_one) = true;
        // The motion used to be inclusive for "(", but that is not what Vi does.
        set_inclusive(h, cap, false);
        set_curswant_later(h, true);

        if !crate::value::normal_mode::retired::callbacks::find_sent(*arg(h, cap), *count1(h, cap))
        {
            clearopbeep(h, oap(h, cap));
            return;
        }

        // Don't leave the cursor on the NUL past end of line. Unless we
        // didn't move it forward.
        adjust_cursor(h, oap(h, cap));
        (*cursor(h)).extra = 0;
        if crate::value::normal_mode::retired::callbacks::fdo_block_typed()
            && op_type(h, cap) == OP_NOP
        {
            crate::value::normal_mode::retired::foldOpenCursor();
        }
    }
}
export!(reovim_nv_brace,nv_brace,(cap:*mut c_void) -> ());

/// "R" (cap->arg is false) and "gR" (cap->arg is true).
unsafe fn nv_replace_mode(h: &NormalHost, cap: *mut c_void) {
    unsafe {
        if *h.visual_active {
            // "R" is replace lines
            *cmdchar(h, cap) = i32::from(b'c');
            *field::<i32>(cap, h.cap_nchar) = 0;
            *h.visual_mode_orig = *h.visual_mode; // remember original area for gv
            *h.visual_mode = i32::from(b'V');
            nv_operator(h, cap);
            return;
        }

        if checkclearopq(h, oap(h, cap)) {
            return;
        }

        if !crate::value::normal_mode::retired::callbacks::modifiable() {
            crate::value::normal_mode::retired::callbacks::emsg_modifiable();
        } else {
            if crate::value::normal_mode::retired::callbacks::virtual_is_active() {
                crate::value::normal_mode::retired::callbacks::coladvance_viscol();
            }
            crate::value::normal_mode::retired::invoke_edit(
                cap,
                0,
                if *arg(h, cap) != 0 {
                    i32::from(b'V')
                } else {
                    i32::from(b'R')
                },
                0,
            );
        }
    }
}
export!(reovim_nv_Replace,nv_replace_mode,(cap:*mut c_void) -> ());

/// "gr".
unsafe fn nv_vreplace(h: &NormalHost, cap: *mut c_void) {
    unsafe {
        let extra = field::<i32>(cap, h.cap_extra_char);
        if *h.visual_active {
            *cmdchar(h, cap) = i32::from(b'r');
            *field::<i32>(cap, h.cap_nchar) = *extra;
            replace::nv_replace(h, cap.cast()); // Do same as "r" in Visual mode for now
            return;
        }

        if checkclearopq(h, oap(h, cap)) {
            return;
        }

        if !crate::value::normal_mode::retired::callbacks::modifiable() {
            crate::value::normal_mode::retired::callbacks::emsg_modifiable();
        } else {
            let extra = field::<i32>(cap, h.cap_extra_char);
            if *extra == CTRL_V || *extra == CTRL_Q {
                *extra = crate::value::normal_mode::retired::callbacks::literal();
            }
            if *extra < i32::from(b' ') {
                // Prefix a control character with CTRL-V to avoid it being used as
                // a command.
                crate::value::normal_mode::retired::stuffcharReadbuff(CTRL_V);
            }
            crate::value::normal_mode::retired::stuffcharReadbuff(*extra);
            crate::value::normal_mode::retired::stuffcharReadbuff(ESC);
            if crate::value::normal_mode::retired::callbacks::virtual_is_active() {
                crate::value::normal_mode::retired::callbacks::coladvance_viscol();
            }
            crate::value::normal_mode::retired::invoke_edit(cap, 1, i32::from(b'v'), 0);
        }
    }
}
export!(reovim_nv_vreplace,nv_vreplace,(cap:*mut c_void) -> ());

/// "'" and "`" commands.  Also for "g'" and "g`".
/// cap->arg is true for "'" and "g'".
unsafe fn nv_gomark(h: &NormalHost, cap: *mut c_void) {
    unsafe {
        // flags for moving to the mark
        let mut flags = if crate::value::normal_mode::retired::callbacks::jop_view() {
            MARK_SET_VIEW
        } else {
            0
        };

        if op_type(h, cap) != OP_NOP {
            // When there is a pending operator, do not restore the view as this is usually unexpected.
            flags = 0;
        }

        let old_key_typed = crate::value::normal_mode::retired::callbacks::key_typed(); // getting file may reset it

        let name;
        if *cmdchar(h, cap) == i32::from(b'g') {
            name = load::<i32>(cap, h.cap_extra_char);
            flags |= MARK_NO_CONTEXT;
        } else {
            name = load::<i32>(cap, h.cap_nchar);
            flags |= MARK_CONTEXT;
        }
        flags |= if *arg(h, cap) != 0 {
            MARK_BEGIN_LINE
        } else {
            0
        };
        flags |= if count0(h, cap) != 0 {
            MARK_SET_VIEW
        } else {
            0
        };

        let fm = crate::value::normal_mode::retired::callbacks::get_mark(name);
        let move_res = nv_mark_move_to(h, cap, flags, fm);

        // May need to clear the coladd that a mark includes.
        if !crate::value::normal_mode::retired::callbacks::virtual_is_active() {
            (*cursor(h)).extra = 0;
        }

        if op_type(h, cap) == OP_NOP
            && move_res & MARK_MOVE_SUCCESS != 0
            && (move_res & MARK_SWITCHED_BUF != 0 || move_res & MARK_CHANGED_CURSOR != 0)
            && crate::value::normal_mode::retired::callbacks::fdo_has(*h.fdo_ids.add(FDO_MARK))
            && old_key_typed
        {
            crate::value::normal_mode::retired::foldOpenCursor();
        }
    }
}
export!(reovim_nv_gomark,nv_gomark,(cap:*mut c_void) -> ());

/// Handle CTRL-O, CTRL-I, "g;", "g,", and "CTRL-Tab" commands.
/// Movement in the jumplist and changelist.
unsafe fn nv_pcmark(h: &NormalHost, cap: *mut c_void) {
    unsafe {
        // flags for moving to the mark
        let mut flags = if crate::value::normal_mode::retired::callbacks::jop_view() {
            MARK_SET_VIEW
        } else {
            0
        };
        let mut move_res = 0; // Result from moving to the mark
        let old_key_typed = crate::value::normal_mode::retired::callbacks::key_typed(); // getting file may reset it.

        if checkclearopq(h, oap(h, cap)) {
            return;
        }

        if *cmdchar(h, cap) == TAB && *h.mod_mask == MOD_MASK_CTRL {
            if !crate::value::normal_mode::retired::goto_tabpage_lastused() {
                clearopbeep(h, oap(h, cap));
            }
            return;
        }

        let fm;
        if *cmdchar(h, cap) == i32::from(b'g') {
            fm = crate::value::normal_mode::retired::callbacks::changelist(*count1(h, cap));
        } else {
            fm = crate::value::normal_mode::retired::callbacks::jumplist(*count1(h, cap));
            flags |= MARK_NO_CONTEXT | MARK_JUMP_LIST;
        }

        if !fm.is_null() {
            // Changelist and jumplist have their own error messages. Therefore avoid
            // calling nv_mark_move_to() when not found to avoid incorrect error
            // messages.
            move_res = nv_mark_move_to(h, cap, flags, fm);
        } else if *cmdchar(h, cap) == i32::from(b'g') {
            crate::value::normal_mode::retired::callbacks::changelist_error(*count1(h, cap));
        } else {
            clearopbeep(h, oap(h, cap));
        }

        if op_type(h, cap) == OP_NOP
            && (move_res & MARK_SWITCHED_BUF != 0 || move_res & MARK_CHANGED_LINE != 0)
            && crate::value::normal_mode::retired::callbacks::fdo_has(*h.fdo_ids.add(FDO_MARK))
            && old_key_typed
        {
            crate::value::normal_mode::retired::foldOpenCursor();
        }
    }
}
export!(reovim_nv_pcmark,nv_pcmark,(cap:*mut c_void) -> ());

/// Handle '"' command.
unsafe fn nv_regname(h: &NormalHost, cap: *mut c_void) {
    unsafe {
        if checkclearop(h, oap(h, cap)) {
            return;
        }
        let nchar = field::<i32>(cap, h.cap_nchar);
        if *nchar == i32::from(b'=') {
            *nchar = crate::value::normal_mode::retired::get_expr_register();
        }
        let nchar = field::<i32>(cap, h.cap_nchar);
        if *nchar != 0 && crate::value::normal_mode::retired::valid_yank_reg(*nchar, false) {
            *field::<i32>(oap(h, cap), h.op_regname) = *nchar;
            *field::<i32>(cap, h.cap_opcount) = count0(h, cap); // remember count before '"'
            crate::value::normal_mode::retired::set_reg_var(load(oap(h, cap), h.op_regname));
        } else {
            clearopbeep(h, oap(h, cap));
        }
    }
}
export!(reovim_nv_regname,nv_regname,(cap:*mut c_void) -> ());

/// CTRL-W: Window commands
unsafe fn nv_window(h: &NormalHost, cap: *mut c_void) {
    unsafe {
        if load::<i32>(cap, h.cap_nchar) == i32::from(b':') {
            // "CTRL-W :" is the same as typing ":"; useful in a terminal window
            *cmdchar(h, cap) = i32::from(b':');
            *field::<i32>(cap, h.cap_nchar) = 0;
            ex_commands::nv_colon(h, cap.cast());
        } else if !checkclearop(h, oap(h, cap)) {
            crate::value::normal_mode::retired::do_window(
                load(cap, h.cap_nchar),
                count0(h, cap),
                0,
            ); // everything is in window.c
        }
    }
}
export!(reovim_nv_window,nv_window,(cap:*mut c_void) -> ());

/// CTRL-Z: Suspend
unsafe fn nv_suspend(h: &NormalHost, cap: *mut c_void) {
    unsafe {
        clearop(h, oap(h, cap));
        if *h.visual_active {
            end_visual_mode(h); // stop Visual mode
        }
        crate::value::normal_mode::retired::callbacks::suspend();
    }
}
export!(reovim_nv_suspend,nv_suspend,(cap:*mut c_void) -> ());

/// "." command: redo last change.
unsafe fn nv_dot(h: &NormalHost, cap: *mut c_void) {
    unsafe {
        if checkclearopq(h, oap(h, cap)) {
            return;
        }

        // If "restart_edit" is true, the last but one command is repeated
        // instead of the last command (inserting text). This is used for
        // CTRL-O <.> in insert mode.
        if !crate::value::normal_mode::retired::callbacks::redo(
            count0(h, cap),
            *h.restart_edit != 0 && !*h.arrow_used,
        ) {
            clearopbeep(h, oap(h, cap));
        }
    }
}
export!(reovim_nv_dot,nv_dot,(cap:*mut c_void) -> ());

/// CTRL-R: undo undo or specify register in select mode
unsafe fn nv_redo_or_register(h: &NormalHost, cap: *mut c_void) {
    unsafe {
        if *h.visual_select && *h.visual_active {
            // Get register name
            crate::value::normal_mode::retired::callbacks::read_select_register();
            return;
        }

        if checkclearopq(h, oap(h, cap)) {
            return;
        }

        crate::value::normal_mode::retired::u_redo(*count1(h, cap));
        set_curswant_later(h, true);
    }
}
export!(reovim_nv_redo_or_register,nv_redo_or_register,(cap:*mut c_void) -> ());

/// Handle "U" command.
unsafe fn nv_undo_line(h: &NormalHost, cap: *mut c_void) {
    unsafe {
        // In Visual mode and typing "gUU" triggers an operator
        if op_type(h, cap) == OP_UPPER || *h.visual_active {
            // translate "gUU" to "gUgU"
            *cmdchar(h, cap) = i32::from(b'g');
            *field::<i32>(cap, h.cap_nchar) = i32::from(b'U');
            nv_operator(h, cap);
            return;
        }

        if checkclearopq(h, oap(h, cap)) {
            return;
        }

        crate::value::normal_mode::retired::u_undoline();
        set_curswant_later(h, true);
    }
}
export!(reovim_nv_Undo,nv_undo_line,(cap:*mut c_void) -> ());

/// '~' command: If tilde is not an operator and Visual is off: swap case of a
/// single character.
unsafe fn nv_tilde(h: &NormalHost, cap: *mut c_void) {
    unsafe {
        if !crate::value::normal_mode::retired::callbacks::tildeop()
            && !*h.visual_active
            && op_type(h, cap) != OP_TILDE
        {
            if crate::value::normal_mode::retired::callbacks::prompt_not_editable() {
                clearopbeep(h, oap(h, cap));
                return;
            }
            crate::value::normal_mode::retired::n_swapchar(cap);
        } else {
            nv_operator(h, cap);
        }
    }
}
export!(reovim_nv_tilde,nv_tilde,(cap:*mut c_void) -> ());

/// Handle an operator command.
/// The actual work is done by do_pending_operator().
unsafe fn nv_operator(h: &NormalHost, cap: *mut c_void) {
    unsafe {
        let op = crate::value::normal_mode::retired::get_op_type(
            *cmdchar(h, cap),
            load(cap, h.cap_nchar),
        );

        if crate::value::normal_mode::retired::callbacks::buf_prompt()
            && crate::value::normal_mode::retired::callbacks::is_change(op)
            && !crate::value::normal_mode::retired::callbacks::curpos_editable()
        {
            clearopbeep(h, oap(h, cap));
            return;
        }

        if op == op_type(h, cap) {
            // double operator works on lines
            nv_lineop(h, cap);
        } else if !checkclearop(h, oap(h, cap)) {
            *field::<Pos>(oap(h, cap), h.op_start) = *cursor(h);
            *field::<i32>(oap(h, cap), h.op_type) = op;
            set_op_var(h, op);
        }
    }
}
export!(reovim_nv_operator,nv_operator,(cap:*mut c_void) -> ());

/// Set v:operator to the characters for "optype".
unsafe fn set_op_var(_h: &NormalHost, optype: i32) {
    unsafe {
        if optype == OP_NOP {
            crate::value::normal_mode::retired::callbacks::set_op_string(ptr::null(), 0);
        } else {
            let opchars = [
                crate::value::normal_mode::retired::get_op_char(optype) as u8,
                crate::value::normal_mode::retired::get_extra_op_char(optype) as u8,
                0,
            ];
            crate::value::normal_mode::retired::callbacks::set_op_string(
                opchars.as_ptr().cast(),
                2,
            );
        }
    }
}
export!(reovim_set_op_var,set_op_var,(optype:i32) -> ());

/// Handle linewise operator "dd", "yy", etc.
///
/// "_" is is a strange motion besides the others, where the cursor line is
/// always included in the operator.
unsafe fn nv_lineop(h: &NormalHost, cap: *mut c_void) {
    unsafe {
        set_motion(h, cap, MT_LINE_WISE);
        let o = oap(h, cap);
        if !(h.cursor_down)(*count1(h, cap) - 1, op_type(h, cap) == OP_NOP) {
            clearopbeep(h, oap(h, cap));
        } else if (load::<i32>(o, h.op_type) == OP_DELETE
            && load::<i32>(o, h.op_motion_force) != i32::from(b'v')
            && load::<i32>(o, h.op_motion_force) != CTRL_V)
            || load::<i32>(o, h.op_type) == OP_LSHIFT
            || load::<i32>(o, h.op_type) == OP_RSHIFT
        {
            // only with linewise motions
            crate::value::normal_mode::retired::beginline(BL_SOL | BL_FIX);
        } else if load::<i32>(o, h.op_type) != OP_YANK {
            // 'Y' does not move cursor
            crate::value::normal_mode::retired::beginline(BL_WHITE | BL_FIX);
        }
    }
}
export!(reovim_nv_lineop,nv_lineop,(cap:*mut c_void) -> ());

/// <Home> command.
unsafe fn nv_home(h: &NormalHost, cap: *mut c_void) {
    unsafe {
        // CTRL-HOME is like "gg"
        if *h.mod_mask & MOD_MASK_CTRL != 0 {
            nv_goto(h, cap);
        } else {
            *field::<i32>(cap, h.cap_count0) = 1;
            nv_pipe(h, cap);
        }
        // Don't move cursor past eol (only necessary in a one-character line).
        *h.ins_at_eol = false;
    }
}
export!(reovim_nv_home,nv_home,(cap:*mut c_void) -> ());

/// "|" command.
unsafe fn nv_pipe(h: &NormalHost, cap: *mut c_void) {
    unsafe {
        set_motion(h, cap, MT_CHAR_WISE);
        set_inclusive(h, cap, false);
        crate::value::normal_mode::retired::beginline(0);
        if count0(h, cap) > 0 {
            crate::value::normal_mode::retired::callbacks::col_advance(count0(h, cap) - 1);
            *field::<i32>(*h.current_win, h.win_curswant) = count0(h, cap) - 1;
        } else {
            *field::<i32>(*h.current_win, h.win_curswant) = 0;
        }
        // keep curswant at the column where we wanted to go, not where
        // we ended; differs if line is too short
        set_curswant_later(h, false);
    }
}
export!(reovim_nv_pipe,nv_pipe,(cap:*mut c_void) -> ());

/// Handle back-word command "b" and "B".
/// cap->arg is 1 for "B"
unsafe fn nv_bck_word(h: &NormalHost, cap: *mut c_void) {
    unsafe {
        set_motion(h, cap, MT_CHAR_WISE);
        set_inclusive(h, cap, false);
        set_curswant_later(h, true);
        if !crate::value::normal_mode::retired::callbacks::back_word(
            *count1(h, cap),
            *arg(h, cap) != 0,
        ) {
            clearopbeep(h, oap(h, cap));
        } else if fold_open_wanted(h, cap, FDO_HOR) {
            crate::value::normal_mode::retired::foldOpenCursor();
        }
    }
}
export!(reovim_nv_bck_word,nv_bck_word,(cap:*mut c_void) -> ());

/// Used after a movement command: If the cursor ends up on the NUL after the
/// end of the line, may move it back to the last character and make the motion
/// inclusive.
unsafe fn adjust_cursor(h: &NormalHost, o: *mut c_void) {
    unsafe {
        // The cursor cannot remain on the NUL when:
        // - the column is > 0
        // - not in Visual mode or 'selection' is "o"
        // - 'virtualedit' is not "all" and not "onemore".
        if (*cursor(h)).col > 0
            && crate::value::normal_mode::retired::gchar_cursor() == 0
            && (!*h.visual_active || **h.selection == b'o')
            && !crate::value::normal_mode::retired::callbacks::virtual_is_active()
            && !crate::value::normal_mode::retired::callbacks::ve_onemore()
        {
            (*cursor(h)).col -= 1;
            // prevent cursor from moving on the trail byte
            crate::value::normal_mode::retired::mb_adjust_cursor();
            *field::<bool>(o, h.op_inclusive) = true;
        }
    }
}
export!(reovim_adjust_cursor,adjust_cursor,(oap:*mut c_void) -> ());

/// "0" and "^" commands.
/// cap->arg is the argument for beginline().
unsafe fn nv_beginline(h: &NormalHost, cap: *mut c_void) {
    unsafe {
        set_motion(h, cap, MT_CHAR_WISE);
        set_inclusive(h, cap, false);
        crate::value::normal_mode::retired::beginline(*arg(h, cap));
        if fold_open_wanted(h, cap, FDO_HOR) {
            crate::value::normal_mode::retired::foldOpenCursor();
        }
        // Don't move cursor past eol (only necessary in a one-character line).
        *h.ins_at_eol = false;
    }
}
export!(reovim_nv_beginline,nv_beginline,(cap:*mut c_void) -> ());

/// CTRL-G in Visual mode: toggle Select; "gh"-like <Select> key.
unsafe fn nv_select(h: &NormalHost, cap: *mut c_void) {
    unsafe {
        if *h.visual_active {
            *h.visual_select = true;
            *h.visual_select_reg = 0;
        } else if *h.visual_reselect != 0 {
            *field::<i32>(cap, h.cap_nchar) = i32::from(b'v'); // fake "gv" command
            *arg(h, cap) = 1;
            prefixes::nv_g_cmd(h, cap.cast());
        }
    }
}
export!(reovim_nv_select,nv_select,(cap:*mut c_void) -> ());

/// "G", "gg", CTRL-END, CTRL-HOME.
/// cap->arg is true for "G".
unsafe fn nv_goto(h: &NormalHost, cap: *mut c_void) {
    unsafe {
        let mut lnum = if *arg(h, cap) != 0 { line_count(h) } else { 1 };

        set_motion(h, cap, MT_LINE_WISE);
        crate::value::normal_mode::retired::setpcmark();

        // When a count is given, use it instead of the default lnum
        if count0(h, cap) != 0 {
            lnum = count0(h, cap);
        }
        lnum = lnum.max(1).min(line_count(h));
        (*cursor(h)).line = lnum;
        crate::value::normal_mode::retired::beginline(BL_SOL | BL_FIX);
        if fold_open_wanted(h, cap, FDO_JUMP) {
            crate::value::normal_mode::retired::foldOpenCursor();
        }
    }
}
export!(reovim_nv_goto,nv_goto,(cap:*mut c_void) -> ());

/// CTRL-\ in Normal mode.
unsafe fn nv_normal(h: &NormalHost, cap: *mut c_void) {
    unsafe {
        let nchar = load::<i32>(cap, h.cap_nchar);
        if nchar == CTRL_N || nchar == CTRL_G {
            clearop(h, oap(h, cap));
            if *h.restart_edit != 0 && *h.mode_displayed {
                *h.clear_cmdline = true; // unshow mode later
            }
            *h.restart_edit = 0;
            if *h.cmdwin_type != 0 {
                *h.cmdwin_result = CTRL_C;
            }
            if *h.visual_active {
                end_visual_mode(h); // stop Visual
                crate::value::normal_mode::retired::callbacks::redraw_inverted();
            }
        } else {
            clearopbeep(h, oap(h, cap));
        }
    }
}
export!(reovim_nv_normal,nv_normal,(cap:*mut c_void) -> ());

const OP_CHANGE: i32 = 3;
const OP_FORMAT: i32 = 9;
const CA_NO_ADJ_OP_END: i32 = 2;
const MODE_INSERT: i32 = 0x10;
const CTRL_D: i32 = 4;
const CTRL_H: i32 = 8;
// More indexes into the host key table.
const K_RIGHT: usize = 1;
const K_LEFT: usize = 3;
const K_UP: usize = 5;
const K_DOWN: usize = 7;
const K_HOME: usize = 9;
const K_END: usize = 11;
const K_BS: usize = 14;
const K_CMDWIN: usize = 15;

// The production `oneleft` and `oneright` callbacks are C relays to these Rust
// owners. `h`, `l` and `<Space>` run them once per counted step, so they call them directly.
unsafe fn oneleft() -> bool {
    unsafe {
        crate::input::edit::motion::reovim_oneleft(
            &raw const crate::input::edit::retired::reovim_insert_motion_host,
        ) != 0
    }
}
unsafe fn oneright() -> bool {
    unsafe {
        crate::input::edit::motion::reovim_oneright(
            &raw const crate::input::edit::retired::reovim_insert_motion_host,
        ) != 0
    }
}

/// Cursor left commands.
///
/// @return  true when operator end should not be adjusted.
unsafe fn nv_left(h: &NormalHost, cap: *mut c_void) {
    unsafe {
        if *h.mod_mask & (MOD_MASK_SHIFT | MOD_MASK_CTRL) != 0 {
            // <C-Left> and <S-Left> move a word or WORD left
            if *h.mod_mask & MOD_MASK_CTRL != 0 {
                *arg(h, cap) = 1;
            }
            nv_bck_word(h, cap);
            return;
        }

        set_motion(h, cap, MT_CHAR_WISE);
        set_inclusive(h, cap, false);
        let mut n = *count1(h, cap);
        while n > 0 {
            if !oneleft() {
                // <BS> and <Del> wrap to previous line if 'whichwrap' has 'b'.
                //                 'h' wraps to previous line if 'whichwrap' has 'h'.
                //         CURS_LEFT wraps to previous line if 'whichwrap' has '<'.
                let c = *cmdchar(h, cap);
                if (((c == *h.keys.add(K_BS) || c == CTRL_H)
                    && crate::value::normal_mode::retired::callbacks::whichwrap_has(i32::from(
                        b'b',
                    )))
                    || (c == i32::from(b'h')
                        && crate::value::normal_mode::retired::callbacks::whichwrap_has(
                            i32::from(b'h'),
                        ))
                    || (c == *h.keys.add(K_LEFT)
                        && crate::value::normal_mode::retired::callbacks::whichwrap_has(
                            i32::from(b'<'),
                        )))
                    && (*cursor(h)).line > 1
                {
                    (*cursor(h)).line -= 1;
                    crate::value::normal_mode::retired::callbacks::col_advance(MAXCOL);
                    set_curswant_later(h, true);

                    // When the NL before the first char has to be deleted we
                    // put the cursor on the NUL after the previous line.
                    // This is a very special case, be careful!
                    // Don't adjust op_end now, otherwise it won't work.
                    if (op_type(h, cap) == OP_DELETE || op_type(h, cap) == OP_CHANGE)
                        && !crate::value::normal_mode::retired::callbacks::line_empty(
                            (*cursor(h)).line,
                        )
                    {
                        let cp = crate::value::normal_mode::retired::get_cursor_pos_ptr();
                        if *cp != 0 {
                            (*cursor(h)).col +=
                                crate::value::normal_mode::retired::callbacks::char_len(cp.cast());
                        }
                        *field::<i32>(cap, h.cap_retval) |= CA_NO_ADJ_OP_END;
                    }
                    n -= 1;
                    continue;
                } else if op_type(h, cap) == OP_NOP && n == *count1(h, cap) {
                    // Only beep and flush if not moved at all.
                    (h.beep_flush)();
                }
                break;
            }
            n -= 1;
        }
        if n != *count1(h, cap) && fold_open_wanted(h, cap, FDO_HOR) {
            crate::value::normal_mode::retired::foldOpenCursor();
        }
    }
}
export!(reovim_nv_left,nv_left,(cap:*mut c_void) -> ());

/// Cursor right commands.
unsafe fn nv_right(h: &NormalHost, cap: *mut c_void) {
    unsafe {
        if *h.mod_mask & (MOD_MASK_SHIFT | MOD_MASK_CTRL) != 0 {
            // <C-Right> and <S-Right> move a word or WORD right
            if *h.mod_mask & MOD_MASK_CTRL != 0 {
                *arg(h, cap) = 1;
            }
            crate::value::normal_mode::retired::nv_wordcmd(cap);
            return;
        }

        set_motion(h, cap, MT_CHAR_WISE);
        set_inclusive(h, cap, false);
        let mut past_line = *h.visual_active && **h.selection != b'o';

        // In virtual edit mode, there's no such thing as "past_line", as lines
        // are (theoretically) infinitely long.
        if crate::value::normal_mode::retired::callbacks::virtual_is_active() {
            past_line = false;
        }

        let mut n = *count1(h, cap);
        while n > 0 {
            if (!past_line && !oneright())
                || (past_line && *crate::value::normal_mode::retired::get_cursor_pos_ptr() == 0)
            {
                //    <Space> wraps to next line if 'whichwrap' has 's'.
                //        'l' wraps to next line if 'whichwrap' has 'l'.
                // CURS_RIGHT wraps to next line if 'whichwrap' has '>'.
                let c = *cmdchar(h, cap);
                if ((c == i32::from(b' ')
                    && crate::value::normal_mode::retired::callbacks::whichwrap_has(i32::from(
                        b's',
                    )))
                    || (c == i32::from(b'l')
                        && crate::value::normal_mode::retired::callbacks::whichwrap_has(
                            i32::from(b'l'),
                        ))
                    || (c == *h.keys.add(K_RIGHT)
                        && crate::value::normal_mode::retired::callbacks::whichwrap_has(
                            i32::from(b'>'),
                        )))
                    && (*cursor(h)).line < line_count(h)
                {
                    // When deleting we also count the NL as a character.
                    // Set cap->oap->inclusive when last char in the line is
                    // included, move to next line after that
                    let o = oap(h, cap);
                    if load::<i32>(o, h.op_type) != OP_NOP
                        && !load::<bool>(o, h.op_inclusive)
                        && !crate::value::normal_mode::retired::callbacks::line_empty(
                            (*cursor(h)).line,
                        )
                    {
                        set_inclusive(h, cap, true);
                    } else {
                        (*cursor(h)).line += 1;
                        (*cursor(h)).col = 0;
                        (*cursor(h)).extra = 0;
                        set_curswant_later(h, true);
                        set_inclusive(h, cap, false);
                    }
                    n -= 1;
                    continue;
                }
                if op_type(h, cap) == OP_NOP {
                    // Only beep and flush if not moved at all.
                    if n == *count1(h, cap) {
                        (h.beep_flush)();
                    }
                } else if !crate::value::normal_mode::retired::callbacks::line_empty(
                    (*cursor(h)).line,
                ) {
                    set_inclusive(h, cap, true);
                }
                break;
            } else if past_line {
                set_curswant_later(h, true);
                if crate::value::normal_mode::retired::callbacks::virtual_is_active() {
                    oneright();
                } else {
                    (*cursor(h)).col += crate::value::normal_mode::retired::callbacks::char_len(
                        crate::value::normal_mode::retired::get_cursor_pos_ptr().cast(),
                    );
                }
            }
            n -= 1;
        }
        if n != *count1(h, cap) && fold_open_wanted(h, cap, FDO_HOR) {
            crate::value::normal_mode::retired::foldOpenCursor();
        }
    }
}
export!(reovim_nv_right,nv_right,(cap:*mut c_void) -> ());

/// Handle CTRL-U and CTRL-D commands.
unsafe fn nv_halfpage(h: &NormalHost, cap: *mut c_void) {
    unsafe {
        if !checkclearop(h, oap(h, cap)) {
            crate::value::normal_mode::retired::callbacks::halfpage(
                if *cmdchar(h, cap) == CTRL_D {
                    FORWARD
                } else {
                    BACKWARD
                },
                count0(h, cap),
            );
        }
    }
}
export!(reovim_nv_halfpage,nv_halfpage,(cap:*mut c_void) -> ());

/// Handle "J" or "gJ" command.
unsafe fn nv_join(h: &NormalHost, cap: *mut c_void) {
    unsafe {
        if *h.visual_active {
            // join the visual lines
            nv_operator(h, cap);
            return;
        }

        if checkclearop(h, oap(h, cap)) {
            return;
        }

        let c0 = field::<i32>(cap, h.cap_count0);
        *c0 = (*c0).max(2); // default for join is two lines!
        if (*cursor(h)).line + *c0 - 1 > line_count(h) {
            // can't join when on the last line
            if *c0 <= 2 {
                clearopbeep(h, oap(h, cap));
                return;
            }
            *c0 = line_count(h) - (*cursor(h)).line + 1;
        }

        let nchar = load::<i32>(cap, h.cap_nchar);
        prep_redo(
            h,
            load(oap(h, cap), h.op_regname),
            *c0,
            0,
            *cmdchar(h, cap),
            0,
            0,
            nchar,
        );
        crate::value::normal_mode::retired::callbacks::join(*c0 as usize, nchar == 0);
    }
}
export!(reovim_nv_join,nv_join,(cap:*mut c_void) -> ());

/// "P", "gP", "p" and "gp" commands.
unsafe fn nv_put(h: &NormalHost, cap: *mut c_void) {
    unsafe { visual_commands::nv_put_opt(h, cap.cast(), false) }
}
export!(reovim_nv_put,nv_put,(cap:*mut c_void) -> ());

/// "o" and "O" commands.
unsafe fn nv_open(h: &NormalHost, cap: *mut c_void) {
    unsafe {
        // "do" is ":diffget"
        if op_type(h, cap) == OP_DELETE && *cmdchar(h, cap) == i32::from(b'o') {
            clearop(h, oap(h, cap));
            crate::value::normal_mode::retired::nv_diffgetput(
                false,
                load::<i32>(cap, h.cap_opcount) as usize,
            );
        } else if *h.visual_active {
            // switch start and end of visual/
            crate::value::normal_mode::retired::v_swap_corners(*cmdchar(h, cap));
        } else if crate::value::normal_mode::retired::callbacks::prompt_before_start() {
            clearopbeep(h, oap(h, cap));
        } else {
            n_opencmd(h, cap);
        }
    }
}
export!(reovim_nv_open,nv_open,(cap:*mut c_void) -> ());

/// Handle an arbitrary event in normal mode
unsafe fn nv_paste(h: &NormalHost, cap: *mut c_void) {
    unsafe { crate::value::normal_mode::retired::paste_repeat(*count1(h, cap)) }
}
export!(reovim_nv_paste,nv_paste,(cap:*mut c_void) -> ());

/// "@" command.
unsafe fn nv_at(h: &NormalHost, cap: *mut c_void) {
    unsafe {
        if checkclearop(h, oap(h, cap)) {
            return;
        }
        if load::<i32>(cap, h.cap_nchar) == i32::from(b'=')
            && crate::value::normal_mode::retired::get_expr_register() == 0
        {
            return;
        }
        loop {
            let c = count1(h, cap);
            let more = *c != 0;
            *c -= 1;
            if !more || *h.got_int {
                break;
            }
            if !crate::value::normal_mode::retired::callbacks::exec_register(load(cap, h.cap_nchar))
            {
                clearopbeep(h, oap(h, cap));
                break;
            }
            crate::value::normal_mode::retired::line_breakcheck();
        }
    }
}
export!(reovim_nv_at,nv_at,(cap:*mut c_void) -> ());

/// "q" command: Start/stop recording.
/// "q:", "q/", "q?": edit command-line in command-line window.
unsafe fn nv_record(h: &NormalHost, cap: *mut c_void) {
    unsafe {
        if op_type(h, cap) == OP_FORMAT {
            // "gqq" is the same as "gqgq": format line
            *cmdchar(h, cap) = i32::from(b'g');
            *field::<i32>(cap, h.cap_nchar) = i32::from(b'q');
            nv_operator(h, cap);
            return;
        }

        if checkclearop(h, oap(h, cap)) {
            return;
        }

        let nchar = load::<i32>(cap, h.cap_nchar);
        if nchar == i32::from(b':') || nchar == i32::from(b'/') || nchar == i32::from(b'?') {
            if *h.cmdwin_type != 0 {
                crate::value::normal_mode::retired::callbacks::emsg_cmdwin_open();
                return;
            }
            crate::value::normal_mode::retired::stuffcharReadbuff(nchar);
            crate::value::normal_mode::retired::stuffcharReadbuff(*h.keys.add(K_CMDWIN));
        } else if *h.reg_executing == 0
            && !crate::value::normal_mode::retired::callbacks::record(nchar)
        {
            // (stop) recording into a named register, unless executing a
            // register.
            clearopbeep(h, oap(h, cap));
        }
    }
}
export!(reovim_nv_record,nv_record,(cap:*mut c_void) -> ());

/// Handle an arbitrary event in normal mode
unsafe fn nv_event(h: &NormalHost, cap: *mut c_void) {
    unsafe {
        // Garbage collection should have been executed before blocking for events in
        // the `input_get` in `state_enter`, but we call it now to make sure that
        // `state_handle_k_event` won't be blocked.
        *h.may_garbage_collect = false;
        let may_restart = *h.restart_edit != 0 || *h.restart_visual_select != 0;
        crate::value::normal_mode::retired::callbacks::handle_k_event();
        if may_restart {
            // Tricky: if restart_edit was set before the handler we are in ctrl-o mode,
            // but if not, the event should be allowed to trigger :startinsert.
            *field::<i32>(cap, h.cap_retval) |= CA_COMMAND_BUSY; // don't call edit() or restart Select now
        }
    }
}
export!(reovim_nv_event,nv_event,(cap:*mut c_void) -> ());

/// Move the cursor for the "A" command.
unsafe fn set_cursor_for_append_to_line(h: &NormalHost) {
    unsafe {
        set_curswant_later(h, true);
        if crate::value::normal_mode::retired::callbacks::ve_all() {
            let save_state = *h.state;
            // Pretend Insert mode here to allow the cursor on the
            // character past the end of the line
            *h.state = MODE_INSERT;
            crate::value::normal_mode::retired::callbacks::col_advance(MAXCOL);
            *h.state = save_state;
        } else {
            let rest = core::ffi::CStr::from_ptr(
                crate::value::normal_mode::retired::get_cursor_pos_ptr().cast(),
            )
            .to_bytes()
            .len();
            (*cursor(h)).col += rest as i32;
        }
    }
}
export!(reovim_set_cursor_for_append_to_line,set_cursor_for_append_to_line,() -> ());

/// Invoke edit() and take care of "restart_edit" and the return value.
unsafe fn invoke_edit(h: &NormalHost, cap: *mut c_void, repl: i32, cmd: i32, startln: i32) {
    unsafe {
        // Complicated: When the user types "a<C-O>a" we don't want to do Insert
        // mode recursively.  But when doing "a<C-O>." or "a<C-O>rx" we do allow
        // it.
        let restart_edit_save =
            if repl != 0 || !crate::value::normal_mode::retired::callbacks::stuff_is_empty() {
                *h.restart_edit
            } else {
                0
            };

        // Always reset "restart_edit", this is not a restarted edit.
        *h.restart_edit = 0;

        // Reset Changedtick_i, so that TextChangedI will only be triggered for stuff
        // from insert mode, for 'o/O' this has already been done in n_opencmd
        if *cmdchar(h, cap) != i32::from(b'O') && *cmdchar(h, cap) != i32::from(b'o') {
            crate::value::normal_mode::retired::callbacks::save_changedtick_i();
        }
        if crate::value::normal_mode::retired::edit(cmd, startln != 0, *count1(h, cap)) {
            *field::<i32>(cap, h.cap_retval) |= CA_COMMAND_BUSY;
        }

        if *h.restart_edit == 0 {
            *h.restart_edit = restart_edit_save;
        }
    }
}
export!(reovim_invoke_edit,invoke_edit,(cap:*mut c_void,repl:i32,cmd:i32,startln:i32) -> ());

/// Handle "o" and "O" commands.
unsafe fn n_opencmd(h: &NormalHost, cap: *mut c_void) {
    unsafe {
        if checkclearopq(h, oap(h, cap)) {
            return;
        }

        let above = *cmdchar(h, cap) == i32::from(b'O');
        // Open above the first line of a folded sequence of lines; open below the last one
        crate::value::normal_mode::retired::callbacks::move_to_fold_edge(above);
        // trigger TextChangedI for the 'o/O' command
        crate::value::normal_mode::retired::callbacks::save_changedtick_i();
        let line = (*cursor(h)).line;
        if crate::value::normal_mode::retired::callbacks::save(
            line - i32::from(above),
            line + i32::from(*cmdchar(h, cap) == i32::from(b'o')),
        ) && crate::value::normal_mode::retired::callbacks::open(
            if *cmdchar(h, cap) == i32::from(b'O') {
                BACKWARD
            } else {
                FORWARD
            },
        ) {
            crate::value::normal_mode::retired::callbacks::invalidate_cursorline_row();
            invoke_edit(h, cap, 0, *cmdchar(h, cap), 1);
        }
    }
}
export!(reovim_n_opencmd,n_opencmd,(cap:*mut c_void) -> ());

/// "gi": start Insert at the last position.
unsafe fn nv_gi_cmd(h: &NormalHost, cap: *mut c_void) {
    unsafe {
        let last = field::<Pos>(*h.current_buf, h.buf_last_insert);
        if (*last).line != 0 {
            *cursor(h) = *last;
            crate::value::normal_mode::retired::callbacks::check_lnum();
            let i = (h.cursor_line_len)();
            if (*cursor(h)).col > i {
                if crate::value::normal_mode::retired::callbacks::virtual_is_active() {
                    (*cursor(h)).extra += (*cursor(h)).col - i;
                }
                (*cursor(h)).col = i;
            }
        }
        *cmdchar(h, cap) = i32::from(b'i');
        crate::value::normal_mode::retired::nv_edit(cap);
    }
}
export!(reovim_nv_gi_cmd,nv_gi_cmd,(cap:*mut c_void) -> ());

/// "g_": to the last non-blank character in the line or <count> lines downward.
unsafe fn nv_g_underscore_cmd(h: &NormalHost, cap: *mut c_void) {
    unsafe {
        set_motion(h, cap, MT_CHAR_WISE);
        set_inclusive(h, cap, true);
        *field::<i32>(*h.current_win, h.win_curswant) = MAXCOL;
        if !(h.cursor_down)(*count1(h, cap) - 1, op_type(h, cap) == OP_NOP) {
            clearopbeep(h, oap(h, cap));
            return;
        }

        let line = (h.cursor_line_ptr)().cast::<u8>();
        let cur = cursor(h);

        // In Visual mode we may end up after the line.
        if (*cur).col > 0 && *line.add((*cur).col as usize) == 0 {
            (*cur).col -= 1;
        }

        // Decrease the cursor column until it's on a non-blank.
        while (*cur).col > 0 && matches!(*line.add((*cur).col as usize), b' ' | b'\t') {
            (*cur).col -= 1;
        }
        set_curswant_later(h, true);
        adjust_for_sel(h, cap);
    }
}
export!(reovim_nv_g_underscore_cmd,nv_g_underscore_cmd,(cap:*mut c_void) -> ());

// More indexes into the host key table.
const K_IGNORE: usize = 16;
const K_INS: usize = 17;
const K_KINS: usize = 18;

unsafe fn before(a: *const Pos, b: *const Pos) -> bool {
    unsafe { ((*a).line, (*a).col, (*a).extra) < ((*b).line, (*b).col, (*b).extra) }
}

/// Handle word motion commands "e", "E", "w" and "W".
/// cap->arg is true for "E" and "W".
unsafe fn nv_wordcmd(h: &NormalHost, cap: *mut c_void) {
    unsafe {
        let mut flag = false;
        let startpos = *cursor(h);

        // Set inclusive for the "E" and "e" command.
        let c = *cmdchar(h, cap);
        let mut word_end = c == i32::from(b'e') || c == i32::from(b'E');
        set_inclusive(h, cap, word_end);

        // "cw" and "cW" are a special case.
        if !word_end && op_type(h, cap) == OP_CHANGE {
            let n = crate::value::normal_mode::retired::gchar_cursor();
            if n != 0 && n != i32::from(b' ') && n != TAB {
                // This is a little strange.  To match what the real Vi does, we
                // effectively map "cw" to "ce", and "cW" to "cE", provided that we are
                // not on a space or a TAB.  This seems impolite at first, but it's
                // really more what we mean when we say "cw".
                //
                // Another strangeness: When standing on the end of a word "ce" will
                // change until the end of the next word, but "cw" will change only one
                // character!  This is done by setting "flag".
                if crate::value::normal_mode::retired::callbacks::cpo_changew() {
                    set_inclusive(h, cap, true);
                    word_end = true;
                }
                flag = true;
            }
        }

        set_motion(h, cap, MT_CHAR_WISE);
        set_curswant_later(h, true);
        let moved = if word_end {
            crate::value::normal_mode::retired::callbacks::word_end(
                *count1(h, cap),
                *arg(h, cap) != 0,
                flag,
            )
        } else {
            crate::value::normal_mode::retired::callbacks::word_forward(
                *count1(h, cap),
                *arg(h, cap) != 0,
                op_type(h, cap) != OP_NOP,
            )
        };

        // Don't leave the cursor on the NUL past the end of line. Unless we
        // didn't move it forward.
        if before(&startpos, cursor(h)) {
            adjust_cursor(h, oap(h, cap));
        }

        if !moved && op_type(h, cap) == OP_NOP {
            clearopbeep(h, oap(h, cap));
        } else {
            adjust_for_sel(h, cap);
            if fold_open_wanted(h, cap, FDO_HOR) {
                crate::value::normal_mode::retired::foldOpenCursor();
            }
        }
    }
}
export!(reovim_nv_wordcmd,nv_wordcmd,(cap:*mut c_void) -> ());

/// "o" and "O" in Visual mode: swap corners of the selection.
unsafe fn v_swap_corners(h: &NormalHost, c: i32) {
    unsafe {
        let v = h.visual;
        let curswant = field::<i32>(*h.current_win, h.win_curswant);
        if c == i32::from(b'O') && *h.visual_mode == CTRL_V {
            let mut old_cursor = *cursor(h);
            let (mut left, mut right) = (0, 0);
            crate::value::normal_mode::retired::callbacks::vcols(
                &mut old_cursor,
                v,
                &mut left,
                &mut right,
            );
            (*cursor(h)).line = (*v).line;
            crate::value::normal_mode::retired::callbacks::col_advance(left);
            *v = *cursor(h);

            (*cursor(h)).line = old_cursor.line;
            *curswant = right;
            // 'selection "exclusive" and cursor at right-bottom corner: move it
            // right one column
            if old_cursor.line >= (*v).line && **h.selection == b'e' {
                *curswant += 1;
            }
            crate::value::normal_mode::retired::callbacks::col_advance(*curswant);
            if (*cursor(h)).col == old_cursor.col
                && (!crate::value::normal_mode::retired::callbacks::virtual_is_active()
                    || (*cursor(h)).extra == old_cursor.extra)
            {
                (*cursor(h)).line = (*v).line;
                if old_cursor.line <= (*v).line && **h.selection == b'e' {
                    right += 1;
                }
                crate::value::normal_mode::retired::callbacks::col_advance(right);
                *v = *cursor(h);

                (*cursor(h)).line = old_cursor.line;
                crate::value::normal_mode::retired::callbacks::col_advance(left);
                *curswant = left;
            }
        } else {
            let old_cursor = *cursor(h);
            *cursor(h) = *v;
            *v = old_cursor;
            set_curswant_later(h, true);
        }
    }
}
export!(reovim_v_swap_corners,v_swap_corners,(cmdchar:i32) -> ());

/// Handle "~" command: swap case of characters.
unsafe fn n_swapchar(h: &NormalHost, cap: *mut c_void) {
    unsafe {
        let mut did_change = false;

        if checkclearopq(h, oap(h, cap)) {
            return;
        }

        if crate::value::normal_mode::retired::callbacks::line_empty((*cursor(h)).line)
            && !crate::value::normal_mode::retired::callbacks::whichwrap_has(i32::from(b'~'))
        {
            clearopbeep(h, oap(h, cap));
            return;
        }

        prep_redo_cmd(h, cap);

        if !crate::value::normal_mode::retired::callbacks::save_cursor() {
            return;
        }

        let startpos = *cursor(h);
        let mut n = *count1(h, cap);
        while n > 0 {
            did_change |= crate::value::normal_mode::retired::swapchar(op_type(h, cap), cursor(h));
            crate::value::normal_mode::retired::inc_cursor();
            if crate::value::normal_mode::retired::gchar_cursor() == 0 {
                if crate::value::normal_mode::retired::callbacks::whichwrap_has(i32::from(b'~'))
                    && (*cursor(h)).line < line_count(h)
                {
                    (*cursor(h)).line += 1;
                    (*cursor(h)).col = 0;
                    if n > 1 {
                        if !crate::value::normal_mode::retired::callbacks::save_sub(
                            (*cursor(h)).line,
                        ) {
                            break;
                        }
                        crate::value::normal_mode::retired::callbacks::clear_line();
                    }
                } else {
                    break;
                }
            }
            n -= 1;
        }

        crate::value::normal_mode::retired::callbacks::check_cursor_cb();
        set_curswant_later(h, true);
        if did_change {
            crate::value::normal_mode::retired::callbacks::lines_changed(
                startpos.line,
                startpos.col,
                (*cursor(h)).line + 1,
            );
            *field::<Pos>(*h.current_buf, h.buf_op_start) = startpos;
            let end = field::<Pos>(*h.current_buf, h.buf_op_end);
            *end = *cursor(h);
            if (*end).col > 0 {
                (*end).col -= 1;
            }
        }
    }
}
export!(reovim_n_swapchar,n_swapchar,(cap:*mut c_void) -> ());

/// ESC in Normal mode: beep, but don't flush buffers.
/// Don't even beep if we are canceling a command.
unsafe fn nv_esc(h: &NormalHost, cap: *mut c_void) {
    unsafe {
        let o = oap(h, cap);
        let no_reason = load::<i32>(o, h.op_type) == OP_NOP
            && load::<i32>(cap, h.cap_opcount) == 0
            && count0(h, cap) == 0
            && load::<i32>(o, h.op_regname) == 0;

        if *arg(h, cap) != 0 {
            // true for CTRL-C
            if *h.restart_edit == 0 && *h.cmdwin_type == 0 && !*h.visual_active && no_reason {
                crate::value::normal_mode::retired::callbacks::exit_hint();
            }

            if *h.restart_edit != 0 {
                *h.redraw_mode = true; // remove "-- (insert) --"
            }
            *h.restart_edit = 0;

            if *h.cmdwin_type != 0 {
                *h.cmdwin_result = *h.keys.add(K_IGNORE);
                *h.got_int = false; // don't stop executing autocommands et al.
                return;
            }
        } else if *h.cmdwin_type != 0
            && crate::value::normal_mode::retired::callbacks::ex_normal_typebuf_empty()
        {
            // When :normal runs out of characters while in the command line window
            // vgetorpeek() will repeatedly return ESC.  Exit the cmdline window to
            // break the loop.
            *h.cmdwin_result = *h.keys.add(K_IGNORE);
            return;
        }

        if *h.visual_active {
            end_visual_mode(h); // stop Visual
            crate::value::normal_mode::retired::callbacks::check_col(); // make sure cursor is not beyond EOL
            set_curswant_later(h, true);
            crate::value::normal_mode::retired::callbacks::redraw_inverted();
        } else if no_reason {
            crate::value::normal_mode::retired::callbacks::beep_esc();
        }
        clearop(h, oap(h, cap));
    }
}
export!(reovim_nv_esc,nv_esc,(cap:*mut c_void) -> ());

/// Handle "A", "a", "I", "i" and <Insert> commands.
unsafe fn nv_edit(h: &NormalHost, cap: *mut c_void) {
    unsafe {
        let c = cmdchar(h, cap);
        // <Insert> is equal to "i"
        if *c == *h.keys.add(K_INS) || *c == *h.keys.add(K_KINS) {
            *c = i32::from(b'i');
        }

        if *h.visual_active && (*c == i32::from(b'A') || *c == i32::from(b'I')) {
            // in Visual mode "A" and "I" are an operator
            v_visop(h, cap);
        } else if (*c == i32::from(b'a') || *c == i32::from(b'i'))
            && (op_type(h, cap) != OP_NOP || *h.visual_active)
        {
            // in Visual mode and after an operator "a" and "i" are for text objects
            visual_commands::nv_object(h, cap.cast());
        } else if !crate::value::normal_mode::retired::callbacks::can_insert() {
            crate::value::normal_mode::retired::callbacks::emsg_modifiable();
            clearop(h, oap(h, cap));
        } else if !checkclearopq(h, oap(h, cap)) {
            let c = *cmdchar(h, cap);
            if c == i32::from(b'A') {
                // "A"ppend after the line
                set_cursor_for_append_to_line(h);
            } else if c == i32::from(b'I') {
                // "I"nsert before the first non-blank
                crate::value::normal_mode::retired::beginline(BL_WHITE);
            } else if c == i32::from(b'a') {
                // "a"ppend is like "i"nsert on the next character.
                // increment coladd when in virtual space, increment the
                // column otherwise, also to append after an unprintable char
                if crate::value::normal_mode::retired::callbacks::virtual_is_active()
                    && ((*cursor(h)).extra > 0
                        || *crate::value::normal_mode::retired::get_cursor_pos_ptr() == 0
                        || i32::from(*crate::value::normal_mode::retired::get_cursor_pos_ptr())
                            == TAB)
                {
                    (*cursor(h)).extra += 1;
                } else if *crate::value::normal_mode::retired::get_cursor_pos_ptr() != 0 {
                    crate::value::normal_mode::retired::inc_cursor();
                }
            }

            if (*cursor(h)).extra != 0 && *cmdchar(h, cap) != i32::from(b'A') {
                let save_state = *h.state;
                // Pretend Insert mode here to allow the cursor on the
                // character past the end of the line
                *h.state = MODE_INSERT;
                crate::value::normal_mode::retired::callbacks::coladvance_viscol();
                *h.state = save_state;
            }

            invoke_edit(h, cap, 0, *cmdchar(h, cap), 0);
        }
    }
}
export!(reovim_nv_edit,nv_edit,(cap:*mut c_void) -> ());

/// Start Visual mode "c".
/// Should set VIsual_select before calling this.
unsafe fn n_start_visual_mode(h: &NormalHost, c: i32) {
    unsafe {
        *h.visual_mode = c;
        *h.visual_active = true;
        *h.visual_reselect = 1;
        // Corner case: the 0 position in a tab may change when going into
        // virtualedit.  Recalculate curwin->w_cursor to avoid bad highlighting.
        if c == CTRL_V
            && crate::value::normal_mode::retired::callbacks::ve_block()
            && crate::value::normal_mode::retired::gchar_cursor() == TAB
        {
            crate::value::normal_mode::retired::callbacks::coladvance_virtcol();
        }
        *h.visual = *cursor(h);

        crate::value::normal_mode::retired::foldAdjustVisual();

        crate::value::normal_mode::retired::may_trigger_modechanged();
        crate::value::normal_mode::retired::setmouse();
        // Check for redraw after changing the state.
        crate::value::normal_mode::retired::conceal_check_cursor_line();

        // show visual mode later; remember where Visual started for redrawing
        crate::value::normal_mode::retired::callbacks::visual_start_redraw();
    }
}
export!(reovim_n_start_visual_mode,n_start_visual_mode,(c:i32) -> ());

/// "gv": Reselect the previous Visual area.  If Visual already active,
/// exchange previous and current Visual area.
unsafe fn nv_gv_cmd(h: &NormalHost, cap: *mut c_void) {
    unsafe {
        let buf = *h.current_buf;
        let start = field::<Pos>(buf, h.buf_visual_start);
        let end = field::<Pos>(buf, h.buf_visual_end);
        let mode = field::<i32>(buf, h.buf_visual_mode);
        let saved_curswant = field::<i32>(buf, h.buf_visual_curswant);
        let curswant = field::<i32>(*h.current_win, h.win_curswant);
        if (*start).line == 0 || (*start).line > line_count(h) || (*end).line == 0 {
            (h.beep_flush)();
            return;
        }

        let tpos;
        // set w_cursor to the start of the Visual area, tpos to the end
        if *h.visual_active {
            ptr::swap(h.visual_mode, mode);
            *field::<i32>(buf, h.buf_visual_mode_eval) = *mode;
            ptr::swap(curswant, saved_curswant);

            tpos = *end;
            *end = *cursor(h);
            *cursor(h) = *start;
            *start = *h.visual;
        } else {
            *h.visual_mode = *mode;
            *curswant = *saved_curswant;
            tpos = *end;
            *cursor(h) = *start;
        }

        *h.visual_active = true;
        *h.visual_reselect = 1;

        // Set Visual to the start and w_cursor to the end of the Visual
        // area.  Make sure they are on an existing character.
        crate::value::normal_mode::retired::callbacks::check_cursor_cb();
        *h.visual = *cursor(h);
        *cursor(h) = tpos;
        crate::value::normal_mode::retired::callbacks::check_cursor_cb();
        crate::value::normal_mode::retired::callbacks::topline();

        // When called from normal "g" command: start Select mode when
        // 'selectmode' contains "cmd".  When called for K_SELECT, always
        // start Select mode.
        if *arg(h, cap) != 0 {
            *h.visual_select = true;
            *h.visual_select_reg = 0;
        } else {
            may_start_select(h, i32::from(b'c'));
        }
        crate::value::normal_mode::retired::setmouse();
        crate::value::normal_mode::retired::callbacks::redraw_inverted();
        crate::value::normal_mode::retired::callbacks::show_mode();
    }
}
export!(reovim_nv_gv_cmd,nv_gv_cmd,(cap:*mut c_void) -> ());
