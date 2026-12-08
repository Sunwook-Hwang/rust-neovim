//! Normal mode commands (normal.c).
mod command_index;
use crate::cursor::mouse::control::Command;
use crate::input::buffer::OperatorArguments;
use crate::value::mbyte::Position;
use core::ffi::{c_char, c_void};
use core::mem::offset_of;
use core::ptr;

// Compile-time verification that `Command` (`cmdarg_T`) and `OperatorArguments` (`oparg_T`)
// match the pinned C ABI offsets previously hardcoded as raw byte offsets in this module.
const _: () = assert!(offset_of!(Command, operator) == 0);
const _: () = assert!(offset_of!(Command, character) == 12);
const _: () = assert!(offset_of!(Command, next) == 16);
const _: () = assert!(offset_of!(Command, composing) == 20);
const _: () = assert!(offset_of!(Command, composing_length) == 52);
const _: () = assert!(offset_of!(Command, extra) == 56);
const _: () = assert!(offset_of!(Command, operator_count) == 60);
const _: () = assert!(offset_of!(Command, count) == 64);
const _: () = assert!(offset_of!(Command, count_one) == 68);
const _: () = assert!(offset_of!(Command, argument) == 72);
const _: () = assert!(offset_of!(Command, result) == 76);
const _: () = assert!(offset_of!(Command, search) == 80);

const _: () = assert!(offset_of!(OperatorArguments, operation) == 0);
const _: () = assert!(offset_of!(OperatorArguments, register) == 4);
const _: () = assert!(offset_of!(OperatorArguments, motion) == 8);
const _: () = assert!(offset_of!(OperatorArguments, force) == 12);
const _: () = assert!(offset_of!(OperatorArguments, use_register_one) == 16);
const _: () = assert!(offset_of!(OperatorArguments, inclusive) == 17);
const _: () = assert!(offset_of!(OperatorArguments, start) == 20);

#[inline(always)]
fn cmd_ptr(cap: *mut c_void) -> *mut Command {
    cap.cast()
}

#[inline(always)]
fn op_ptr(oap: *mut c_void) -> *mut OperatorArguments {
    oap.cast()
}

/// Pure Safe Rust reset of the pending-operator fields on `OperatorArguments`.
fn clear_op_fields(op: &mut OperatorArguments) {
    op.operation = OP_NOP;
    op.register = 0;
    op.force = 0;
    op.use_register_one = false;
}

pub(crate) const RIGHT_RELEASE: usize = -13565isize as usize;
pub(crate) const LEFT_MOUSE: usize = -11517isize as usize;
pub(crate) const ZERO_KEY: usize = -22783isize as usize;
pub(crate) const KEYPAD_ENTER: usize = -16715isize as usize;
pub(crate) const KEYPAD_HOME: usize = -12619isize as usize;
macro_rules! export {
    ($symbol:ident,$kernel:ident,($($arg:ident:$ty:ty),*) -> $ret:ty) => {
        /// # Safety
        /// Borrowed editor objects, options, and arguments satisfy the pinned C contract.
        #[allow(non_snake_case, unused_unsafe, clippy::too_many_arguments)]
        pub unsafe fn $symbol($($arg:$ty),*) -> $ret {
            unsafe { $kernel($($arg),*) }
        }
    };
}
use crate::cursor::{field, load};
mod brackets;
mod ex_commands;
pub(crate) mod ident;
mod prefixes;
mod replace;
pub mod retired;
pub(crate) use retired::host_retired as host;
mod screen_motion;
pub mod scrollbind;
pub mod showcmd;
pub(crate) mod state;
mod visual_commands;

/// Position of a mark or the cursor; the next batches use it.
type Pos = Position;

const OP_NOP: i32 = 0;
const CA_COMMAND_BUSY: i32 = 1;

/// Clear the pending operator.
unsafe fn clearop(oap: *mut c_void) {
    // SAFETY: Caller passes a valid `oparg_T` pointer (`OperatorArguments`).
    unsafe {
        clear_op_fields(&mut *op_ptr(oap));
        reovim_base::editor_globals::set_motion_force(0);
    }
}
export!(reovim_clearop,clearop,(oap:*mut c_void) -> ());

/// Clear the pending operator and beep.
unsafe fn clearopbeep(oap: *mut c_void) {
    unsafe {
        clearop(oap);
        (crate::value::normal_mode::retired::beep_flush)();
    }
}
export!(reovim_clearopbeep,clearopbeep,(oap:*mut c_void) -> ());

/// Remove the shift modifier from a special key.
/// Check for operator active and clear it.
///
/// Beep and return true if an operator was active.
unsafe fn checkclearop(oap: *mut c_void) -> bool {
    // SAFETY: Caller passes a valid `oparg_T` pointer (`OperatorArguments`).
    unsafe {
        if (*op_ptr(oap)).operation == OP_NOP {
            return false;
        }
        clearopbeep(oap);
        true
    }
}
export!(reovim_checkclearop,checkclearop,(oap:*mut c_void) -> bool);

/// Check for operator or Visual active.  Clear active operator.
///
/// Beep and return true if an operator or Visual was active.
unsafe fn checkclearopq(oap: *mut c_void) -> bool {
    // SAFETY: Caller passes a valid `oparg_T` pointer (`OperatorArguments`).
    unsafe {
        if (*op_ptr(oap)).operation == OP_NOP && !*host::visual_active() {
            return false;
        }
        clearopbeep(oap);
        true
    }
}
export!(reovim_checkclearopq,checkclearopq,(oap:*mut c_void) -> bool);

/// Prepare for redo of a normal command.
#[allow(clippy::too_many_arguments)]
unsafe fn prep_redo(regname: i32, num: i32, cmd1: i32, cmd2: i32, cmd3: i32, cmd4: i32, cmd5: i32) {
    unsafe {
        crate::value::normal_mode::retired::entry_prep_redo_num2(
            regname, num, cmd1, cmd2, 0, cmd3, cmd4, cmd5,
        )
    }
}
export!(reovim_prep_redo,prep_redo,(regname:i32,num:i32,cmd1:i32,cmd2:i32,cmd3:i32,cmd4:i32,cmd5:i32) -> ());

/// Used for CTRL-Q and CTRL-S to avoid problems with terminals that use
/// xon/xoff.
unsafe fn nv_ignore(cap: *mut c_void) {
    // SAFETY: Caller passes a valid `cmdarg_T` pointer (`Command`).
    unsafe { (*cmd_ptr(cap)).result |= CA_COMMAND_BUSY } // don't call edit() now
}
export!(reovim_nv_ignore,nv_ignore,(cap:*mut c_void) -> ());

/// Command character doesn't exist.
unsafe fn nv_error(cap: *mut c_void) {
    // SAFETY: Caller passes a valid `cmdarg_T` pointer (`Command`).
    unsafe { clearopbeep((*cmd_ptr(cap)).operator.cast()) }
}
export!(reovim_nv_error,nv_error,(cap:*mut c_void) -> ());

/// Prepare for redo of any command with extra count after "cmd2".
#[allow(clippy::too_many_arguments)]
unsafe fn prep_redo_num2(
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
unsafe fn reset_visual_and_resel() {
    unsafe {
        if *host::visual_active() {
            (crate::value::normal_mode::retired::entry_end_visual_mode)();
            crate::value::normal_mode::retired::callbacks::redraw_inverted(); // delete the inversion later
        }
        reovim_base::editor_globals::set_visual_reselect(0);
    }
}
export!(reovim_reset_VIsual_and_resel,reset_visual_and_resel,() -> ());

/// Reset VIsual_active and VIsual_reselect if it's set.
unsafe fn reset_visual() {
    unsafe {
        if *host::visual_active() {
            (crate::value::normal_mode::retired::entry_end_visual_mode)();
            crate::value::normal_mode::retired::callbacks::redraw_inverted(); // delete the inversion later
            reovim_base::editor_globals::set_visual_reselect(0);
        }
    }
}
export!(reovim_reset_VIsual,reset_visual,() -> ());

/// Backup the cursor (or VIsual) for an exclusive selection, see unadjust_for_sel().
///
/// @return  true when backed up to the previous line.
unsafe fn unadjust_for_sel_inner(pp: *mut Pos) -> bool {
    unsafe {
        reovim_base::editor_globals::set_visual_select_exclu_adj(0);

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
unsafe fn unadjust_for_sel() -> bool {
    unsafe {
        let cur = field::<Pos>(*host::current_win(), 136_usize);
        let v = host::visual();
        let key = |p: *mut Pos| ((*p).line, (*p).col, (*p).extra);
        if **host::selection() == b'e' && key(v) != key(cur) {
            return unadjust_for_sel_inner(if key(v) < key(cur) { cur } else { v });
        }
        false
    }
}
export!(reovim_unadjust_for_sel,unadjust_for_sel,() -> bool);

/// Include the character under the cursor for an exclusive Visual selection.
unsafe fn adjust_for_sel(cap: *mut c_void) {
    unsafe {
        let cur = field::<Pos>(*host::current_win(), 136_usize);
        let v = host::visual();
        let op = (*cmd_ptr(cap)).operator;
        if *host::visual_active()
            && (*op).inclusive
            && **host::selection() == b'e'
            && crate::value::normal_mode::retired::gchar_cursor() != 0
            && ((*v).line, (*v).col, (*v).extra) < ((*cur).line, (*cur).col, (*cur).extra)
        {
            crate::value::normal_mode::retired::inc_cursor();
            (*op).inclusive = false;
            reovim_base::editor_globals::set_visual_select_exclu_adj(1);
        }
    }
}
export!(reovim_adjust_for_sel,adjust_for_sel,(cap:*mut c_void) -> ());

/// Start Select mode, if "c" is in 'selectmode' and not in a mapping or menu.
unsafe fn may_start_select(c: i32) {
    unsafe {
        *host::visual_select() = (c == i32::from(b'o')
            || (crate::value::normal_mode::retired::callbacks::stuff_is_empty()
                && crate::value::normal_mode::retired::callbacks::typed()))
            && crate::value::normal_mode::retired::callbacks::selectmode_has(c);
    }
}
export!(reovim_may_start_select,may_start_select,(c:i32) -> ());

/// Start selection for Shift-movement keys.
unsafe fn start_selection() {
    unsafe {
        // if 'selectmode' contains "key", start Select mode
        may_start_select(i32::from(b'k'));
        crate::value::normal_mode::retired::callbacks::start_visual(i32::from(b'v'));
    }
}
export!(reovim_start_selection,start_selection,() -> ());

/// Clear the command line or the pending-command display after a mode ends.
unsafe fn may_clear_cmdline() {
    unsafe {
        if reovim_base::editor_globals::mode_displayed() {
            // unshow visual mode later
            reovim_base::editor_globals::set_clear_cmdline(true);
        } else {
            showcmd::clear_showcmd();
        }
    }
}
export!(reovim_may_clear_cmdline,may_clear_cmdline,() -> ());

/// End Visual mode.
/// This function should ALWAYS be called to end Visual mode, except from
/// do_pending_operator().
unsafe fn end_visual_mode() {
    unsafe {
        reovim_base::editor_globals::set_visual_select_exclu_adj(0);
        *host::visual_active() = false;
        // mouse state and the saved Visual area for "gv"
        crate::value::normal_mode::retired::callbacks::end_visual_save();
        if !crate::value::normal_mode::retired::callbacks::virtual_is_active() {
            (*field::<Pos>(*host::current_win(), 136_usize)).extra = 0;
        }

        may_clear_cmdline();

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

unsafe fn oap(cap: *mut c_void) -> *mut c_void {
    // SAFETY: Caller passes a valid `cmdarg_T` pointer (`Command`).
    unsafe { (*cmd_ptr(cap)).operator.cast() }
}
unsafe fn cmdchar(cap: *mut c_void) -> *mut i32 {
    // SAFETY: Caller passes a valid `cmdarg_T` pointer (`Command`).
    unsafe { &raw mut (*cmd_ptr(cap)).character }
}
unsafe fn count0(cap: *mut c_void) -> i32 {
    // SAFETY: Caller passes a valid `cmdarg_T` pointer (`Command`).
    unsafe { (*cmd_ptr(cap)).count }
}
unsafe fn count1(cap: *mut c_void) -> *mut i32 {
    // SAFETY: Caller passes a valid `cmdarg_T` pointer (`Command`).
    unsafe { &raw mut (*cmd_ptr(cap)).count_one }
}
unsafe fn arg(cap: *mut c_void) -> *mut i32 {
    // SAFETY: Caller passes a valid `cmdarg_T` pointer (`Command`).
    unsafe { &raw mut (*cmd_ptr(cap)).argument }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct OpPendingSnapshot {
    has_oap: bool,
    finish_op: bool,
    start_line: i32,
    start_col: i32,
    op_type: i32,
    regname: i32,
}

/// Pure Safe check for whether an operator, count, or register is pending.
fn is_op_pending(s: OpPendingSnapshot) -> bool {
    !(s.has_oap
        && !s.finish_op
        && s.start_line == 0
        && s.start_col == 0
        && s.op_type == OP_NOP
        && s.regname == 0)
}

/// Compute `(v:count, v:count1)` from `cap->count0` and `cap->opcount`.
fn compute_vcount(count0: i32, opcount: i32) -> (i64, i64) {
    let mut count = i64::from(count0);
    if opcount != 0 {
        count = i64::from(opcount) * if count == 0 { 1 } else { count };
    }
    let count1 = if count == 0 { 1 } else { count };
    (count, count1)
}

/// Map a shifted special key to its plain counterpart using a flat slice of `(shifted, plain)` pairs.
fn unshift_key_from_pairs(key: i32, pairs: &[i32]) -> i32 {
    for &[shifted, plain] in pairs.as_chunks::<2>().0 {
        if key == shifted {
            return plain;
        }
    }
    key
}

/// Safe Rust runtime state for Normal-mode operator-pending pointer and saved Visual mode,
/// replacing `CURRENT_OAP` and `VISUAL_MODE_ORIG` `SyncCell`s in `normal_mode/retired.rs`.
pub(super) struct NormalModeRuntimeState {
    pub(super) current_oap: *mut c_void,
    pub(super) visual_mode_orig: i32,
}

impl NormalModeRuntimeState {
    const fn new() -> Self {
        Self {
            current_oap: ptr::null_mut(),
            visual_mode_orig: 0,
        }
    }
}

std::thread_local! {
    static NORMAL_RUNTIME: core::cell::RefCell<NormalModeRuntimeState> =
        const { core::cell::RefCell::new(NormalModeRuntimeState::new()) };
}

#[inline]
pub(super) fn with_normal_runtime<R>(f: impl FnOnce(&mut NormalModeRuntimeState) -> R) -> R {
    NORMAL_RUNTIME.with(|cell| f(&mut cell.borrow_mut()))
}

/// Unwind-safe RAII guard swapping `current_oap` for the duration of `normal_enter`.
pub(super) struct CurrentOapGuard {
    previous: *mut c_void,
}

impl CurrentOapGuard {
    pub(super) fn push(next: *mut c_void) -> Self {
        let previous = with_normal_runtime(|s| core::mem::replace(&mut s.current_oap, next));
        Self { previous }
    }
}

impl Drop for CurrentOapGuard {
    fn drop(&mut self) {
        let prev = self.previous;
        with_normal_runtime(|s| s.current_oap = prev);
    }
}

/// Check if an operator was started but not finished yet.
/// Includes typing a count or a register name.
unsafe fn op_pending() -> bool {
    // SAFETY: Reads the live operator-pending state pointers on the main editor thread.
    unsafe {
        let cur = with_normal_runtime(|s| s.current_oap);
        let snapshot = if cur.is_null() {
            OpPendingSnapshot {
                has_oap: false,
                finish_op: *host::finish_op(),
                start_line: 0,
                start_col: 0,
                op_type: OP_NOP,
                regname: 0,
            }
        } else {
            OpPendingSnapshot {
                has_oap: true,
                finish_op: *host::finish_op(),
                start_line: load::<i32>(cur, 72_usize),
                start_col: load::<i32>(cur, 76_usize),
                op_type: load::<i32>(cur, 0_usize),
                regname: load::<i32>(cur, 4_usize),
            }
        };
        is_op_pending(snapshot)
    }
}
export!(reovim_op_pending,op_pending,() -> bool);

/// Set v:count and v:count1 according to "cap".
/// Set v:prevcount only when "set_prevcount" is true.
unsafe fn set_vcount_ca(cap: *mut c_void, set_prevcount: *mut bool) {
    // SAFETY: Caller passes valid `cmdarg_T` and writable `set_prevcount` pointers.
    unsafe {
        let (count, count1) = compute_vcount(count0(cap), (*cmd_ptr(cap)).operator_count);
        crate::value::normal_mode::retired::set_vcount(count, count1, *set_prevcount);
        *set_prevcount = false; // only set v:prevcount once
    }
}
export!(reovim_set_vcount_ca,set_vcount_ca,(cap:*mut c_void,set_prevcount:*mut bool) -> ());

/// Undo the Visual mode change made by an uppercase Visual operator.
unsafe fn restore_visual_mode() {
    let orig = with_normal_runtime(|s| core::mem::replace(&mut s.visual_mode_orig, 0));
    if orig != 0 {
        // SAFETY: Caller guarantees `current_buf` is initialized on the main editor thread.
        unsafe {
            *field::<i32>(*host::current_buf(), 1448_usize) = orig;
        }
    }
}
export!(reovim_restore_visual_mode,restore_visual_mode,() -> ());

/// Prepare for redo of a normal command.
unsafe fn prep_redo_cmd(cap: *mut c_void) {
    unsafe {
        prep_redo(
            (*(*cmd_ptr(cap)).operator).register,
            count0(cap),
            0,
            *cmdchar(cap),
            0,
            0,
            0,
        );
        if (*cmd_ptr(cap)).composing_length > 0 {
            crate::value::normal_mode::retired::AppendToRedobuff(
                (*cmd_ptr(cap)).composing.as_ptr(),
            );
        } else {
            crate::value::normal_mode::retired::AppendCharToRedobuff((*cmd_ptr(cap)).next);
        }
    }
}
export!(reovim_prep_redo_cmd,prep_redo_cmd,(cap:*mut c_void) -> ());

/// Remove the shift modifier from a special key.
unsafe fn unshift_special(cap: *mut c_void) {
    // SAFETY: `cap` is a valid `cmdarg_T` and `host::keys()` has at least 12 entries from `K_S_RIGHT`.
    unsafe {
        let c = cmdchar(cap);
        let pairs = core::slice::from_raw_parts(host::keys().add(K_S_RIGHT), 12);
        *c = unshift_key_from_pairs(*c, pairs);
        let mut mask = reovim_base::editor_globals::mod_mask();
        *c = crate::value::normal_mode::retired::callbacks::simplify(*c, &raw mut mask);
        reovim_base::editor_globals::set_mod_mask(mask);
    }
}
export!(reovim_unshift_special,unshift_special,(cap:*mut c_void) -> ());

/// CTRL-W: Window commands
/// Nothing to do.
fn nv_nop(_cap: *mut c_void) {}
export!(reovim_nv_nop,nv_nop,(cap:*mut c_void) -> ());

/// <Help> and <F1> commands.
unsafe fn nv_help(cap: *mut c_void) {
    unsafe {
        if !checkclearopq(oap(cap)) {
            crate::value::normal_mode::retired::callbacks::help();
        }
    }
}
export!(reovim_nv_help,nv_help,(cap:*mut c_void) -> ());

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum AddSubAction {
    ClearOpBeep,
    Execute { op: i32 },
    VisualOperator,
    ClearOp,
}

#[inline]
const fn classify_addsub_action(
    prompt_not_editable: bool,
    visual_active: bool,
    op_type: i32,
    cmdchar: i32,
) -> AddSubAction {
    if prompt_not_editable {
        AddSubAction::ClearOpBeep
    } else if !visual_active && op_type == OP_NOP {
        let op = if cmdchar == CTRL_A {
            OP_NR_ADD
        } else {
            OP_NR_SUB
        };
        AddSubAction::Execute { op }
    } else if visual_active {
        AddSubAction::VisualOperator
    } else {
        AddSubAction::ClearOp
    }
}

/// CTRL-A and CTRL-X: Add or subtract from letter or number under cursor.
unsafe fn nv_addsub(cap: *mut c_void) {
    unsafe {
        let o = oap(cap);
        match classify_addsub_action(
            crate::value::normal_mode::retired::callbacks::prompt_not_editable(),
            *host::visual_active(),
            load::<i32>(o, 0_usize),
            *cmdchar(cap),
        ) {
            AddSubAction::ClearOpBeep => clearopbeep(o),
            AddSubAction::Execute { op } => {
                prep_redo_cmd(cap);
                *field::<i32>(o, 0_usize) = op;
                crate::value::normal_mode::retired::op_addsub(
                    oap(cap),
                    *count1(cap),
                    *arg(cap) != 0,
                );
                (*(*cmd_ptr(cap)).operator).operation = OP_NOP;
            }
            AddSubAction::VisualOperator => {
                crate::value::normal_mode::retired::nv_operator(cap);
            }
            AddSubAction::ClearOp => clearop(o),
        }
    }
}
export!(reovim_nv_addsub,nv_addsub,(cap:*mut c_void) -> ());

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum PageCommand {
    GotoTabpage(i32),
    PageScroll { dir: i32, count: i32 },
}

#[inline]
const fn classify_page_command(mod_mask: i32, arg: i32, count0: i32, count1: i32) -> PageCommand {
    if mod_mask & MOD_MASK_CTRL != 0 {
        if arg == BACKWARD {
            PageCommand::GotoTabpage(-count1)
        } else {
            PageCommand::GotoTabpage(count0)
        }
    } else {
        PageCommand::PageScroll {
            dir: arg,
            count: count1,
        }
    }
}

/// CTRL-F, CTRL-B, etc: Scroll page up or down.
unsafe fn nv_page(cap: *mut c_void) {
    unsafe {
        if checkclearop(oap(cap)) {
            return;
        }

        match classify_page_command(
            reovim_base::editor_globals::mod_mask(),
            *arg(cap),
            count0(cap),
            *count1(cap),
        ) {
            PageCommand::GotoTabpage(tab) => {
                crate::value::normal_mode::retired::goto_tabpage(tab);
            }
            PageCommand::PageScroll { dir, count } => {
                crate::value::normal_mode::retired::callbacks::page_scroll(dir, count);
            }
        }
    }
}
export!(reovim_nv_page,nv_page,(cap:*mut c_void) -> ());

/// CTRL-E and CTRL-Y: scroll a line up or down.
/// cap->arg must be true for CTRL-E.
unsafe fn nv_scroll_line(cap: *mut c_void) {
    unsafe {
        if !checkclearop(oap(cap)) {
            crate::value::normal_mode::retired::scroll_redraw(*arg(cap), *count1(cap));
        }
    }
}
export!(reovim_nv_scroll_line,nv_scroll_line,(cap:*mut c_void) -> ());

/// "Q" command.
unsafe fn nv_regreplay(cap: *mut c_void) {
    unsafe {
        if checkclearop(oap(cap)) {
            return;
        }

        loop {
            let c = count1(cap);
            let more = *c != 0;
            *c -= 1;
            if !more || *host::got_int() {
                break;
            }
            if !crate::value::normal_mode::retired::callbacks::exec_recorded() {
                clearopbeep(oap(cap));
                break;
            }
            crate::value::normal_mode::retired::line_breakcheck();
        }
    }
}
export!(reovim_nv_regreplay,nv_regreplay,(cap:*mut c_void) -> ());

/// Handle CTRL-G command.
unsafe fn nv_ctrlg(cap: *mut c_void) {
    unsafe {
        if *host::visual_active() {
            // toggle Selection/Visual mode
            *host::visual_select() = !*host::visual_select();
            crate::value::normal_mode::retired::may_trigger_modechanged();
            crate::value::normal_mode::retired::callbacks::show_mode();
        } else if !checkclearop(oap(cap)) {
            // print full name if count given or :cd used
            crate::value::normal_mode::retired::callbacks::file_info(count0(cap));
        }
    }
}
export!(reovim_nv_ctrlg,nv_ctrlg,(cap:*mut c_void) -> ());

/// Handle CTRL-H <Backspace> command.
unsafe fn nv_ctrlh(cap: *mut c_void) {
    unsafe {
        if *host::visual_active() && *host::visual_select() {
            *cmdchar(cap) = i32::from(b'x'); // BS key behaves like 'x' in Select mode
            v_visop(cap);
        } else {
            crate::value::normal_mode::retired::nv_left(cap);
        }
    }
}
export!(reovim_nv_ctrlh,nv_ctrlh,(cap:*mut c_void) -> ());

/// CTRL-L: clear screen and redraw.
unsafe fn nv_clear(cap: *mut c_void) {
    unsafe {
        if checkclearop(oap(cap)) {
            return;
        }
        // Clear all syntax states to force resyncing.
        crate::value::normal_mode::retired::callbacks::clear_syntax_and_redraw();
    }
}
export!(reovim_nv_clear,nv_clear,(cap:*mut c_void) -> ());

/// CTRL-O: In Select mode: switch to Visual mode for one command.
/// Otherwise: Go to older pcmark.
unsafe fn nv_ctrlo(cap: *mut c_void) {
    unsafe {
        if *host::visual_active() && *host::visual_select() {
            *host::visual_select() = false;
            crate::value::normal_mode::retired::may_trigger_modechanged();
            crate::value::normal_mode::retired::callbacks::show_mode();
            reovim_base::editor_globals::set_restart_visual_select(2); // restart Select mode later
        } else {
            *count1(cap) = -*count1(cap);
            crate::value::normal_mode::retired::nv_pcmark(cap);
        }
    }
}
export!(reovim_nv_ctrlo,nv_ctrlo,(cap:*mut c_void) -> ());

/// CTRL-^ command, short for ":e #".  Works even when the alternate buffer is
/// not named.
unsafe fn nv_hat(cap: *mut c_void) {
    unsafe {
        if !checkclearopq(oap(cap)) {
            crate::value::normal_mode::retired::callbacks::edit_alternate(count0(cap));
        }
    }
}
export!(reovim_nv_hat,nv_hat,(cap:*mut c_void) -> ());

/// CTRL-T: backwards in tag stack
unsafe fn nv_tagpop(cap: *mut c_void) {
    unsafe {
        if !checkclearopq(oap(cap)) {
            crate::value::normal_mode::retired::callbacks::tag_pop(*count1(cap));
        }
    }
}
export!(reovim_nv_tagpop,nv_tagpop,(cap:*mut c_void) -> ());

/// Cursor up commands.
/// cap->arg is true for "-": Move cursor to first non-blank.
unsafe fn nv_up(cap: *mut c_void) {
    unsafe {
        if reovim_base::editor_globals::mod_mask() & MOD_MASK_SHIFT != 0 {
            // <S-Up> is page up
            *arg(cap) = BACKWARD;
            nv_page(cap);
            return;
        }

        let o = oap(cap);
        *field::<i32>(o, 8_usize) = MT_LINE_WISE;
        if !(crate::value::normal_mode::retired::callbacks::cursor_up_cb)(
            *count1(cap),
            load::<i32>(o, 0_usize) == OP_NOP,
        ) {
            clearopbeep(oap(cap));
        } else if *arg(cap) != 0 {
            crate::value::normal_mode::retired::callbacks::beginline_white_fix();
        }
    }
}
export!(reovim_nv_up,nv_up,(cap:*mut c_void) -> ());

/// Implementation of '$', End and kEnd keys.
unsafe fn nv_end(cap: *mut c_void) {
    unsafe {
        if *arg(cap) != 0 || reovim_base::editor_globals::mod_mask() & MOD_MASK_CTRL != 0 {
            // CTRL-END = goto last line
            *arg(cap) = 1;
            crate::value::normal_mode::retired::nv_goto(cap);
            *count1(cap) = 1; // to end of current line
        }
        crate::value::normal_mode::retired::nv_dollar(cap);
    }
}
export!(reovim_nv_end,nv_end,(cap:*mut c_void) -> ());

/// Handle "m" mark command.
unsafe fn nv_mark(cap: *mut c_void) {
    unsafe {
        if checkclearop(oap(cap)) {
            return;
        }

        if !crate::value::normal_mode::retired::callbacks::set_mark((*cmd_ptr(cap)).next) {
            clearopbeep(oap(cap));
        }
    }
}
export!(reovim_nv_mark,nv_mark,(cap:*mut c_void) -> ());

/// "{" and "}" commands.
/// cmd->arg is BACKWARD for "{" and FORWARD for "}".
unsafe fn nv_findpar(cap: *mut c_void) {
    unsafe {
        let o = oap(cap);
        *field::<i32>(o, 8_usize) = MT_CHAR_WISE;
        *field::<bool>(o, 17_usize) = false;
        *field::<bool>(o, 16_usize) = true;
        *field::<i32>(*host::current_win(), 152_usize) = 1;
        if !crate::value::normal_mode::retired::callbacks::find_par(
            field::<bool>(o, 17_usize),
            *arg(cap),
            *count1(cap),
        ) {
            clearopbeep(oap(cap));
            return;
        }
        (*field::<Pos>(*host::current_win(), 136_usize)).extra = 0;
        if crate::value::normal_mode::retired::callbacks::fdo_block_typed()
            && (*(*cmd_ptr(cap)).operator).operation == OP_NOP
        {
            crate::value::normal_mode::retired::foldOpenCursor();
        }
    }
}
export!(reovim_nv_findpar,nv_findpar,(cap:*mut c_void) -> ());

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum UndoAction {
    LowercaseOperator,
    Undo,
}

#[inline]
const fn classify_undo_action(op_type: i32, visual_active: bool) -> UndoAction {
    if op_type == OP_LOWER || visual_active {
        UndoAction::LowercaseOperator
    } else {
        UndoAction::Undo
    }
}

/// "u" command: Undo or make lower case.
unsafe fn nv_undo(cap: *mut c_void) {
    unsafe {
        match classify_undo_action(
            (*(*cmd_ptr(cap)).operator).operation,
            *host::visual_active(),
        ) {
            UndoAction::LowercaseOperator => {
                // translate "<Visual>u" to "<Visual>gu" and "guu" to "gugu"
                *cmdchar(cap) = i32::from(b'g');
                (*cmd_ptr(cap)).next = i32::from(b'u');
                crate::value::normal_mode::retired::nv_operator(cap);
            }
            UndoAction::Undo => nv_kundo(cap),
        }
    }
}
export!(reovim_nv_undo,nv_undo,(cap:*mut c_void) -> ());

/// <Undo> command.
unsafe fn nv_kundo(cap: *mut c_void) {
    unsafe {
        if checkclearopq(oap(cap)) {
            return;
        }

        crate::value::normal_mode::retired::u_undo(*count1(cap));
        *field::<i32>(*host::current_win(), 152_usize) = 1;
    }
}
export!(reovim_nv_kundo,nv_kundo,(cap:*mut c_void) -> ());

/// Move the cursor to the mark position
///
/// Wrapper to mark_move_to() that also handles normal mode command arguments.
unsafe fn nv_mark_move_to(cap: *mut c_void, flags: i32, fm: *mut c_void) -> i32 {
    unsafe {
        let res = crate::value::normal_mode::retired::callbacks::mark_move(fm, flags);
        if res & MARK_MOVE_FAILED != 0 {
            clearop(oap(cap));
        }
        let o = oap(cap);
        *field::<i32>(o, 8_usize) = if flags & MARK_BEGIN_LINE != 0 {
            MT_LINE_WISE
        } else {
            MT_CHAR_WISE
        };
        if *cmdchar(cap) == i32::from(b'`') {
            *field::<bool>(o, 16_usize) = true;
        }
        *field::<bool>(o, 17_usize) = false; // ignored if not kMTCharWise
        *field::<i32>(*host::current_win(), 152_usize) = 1;
        res
    }
}
export!(reovim_nv_mark_move_to,nv_mark_move_to,(cap:*mut c_void,flags:i32,fm:*mut c_void) -> i32);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct VisualOpTranslation {
    operator: i32,
    force_linewise: bool,
    set_curswant_maxcol: bool,
}

/// Translate a Visual-mode operator command (`Y`, `D`, `C`, `X`, `x`, `A`, `I`, `r`) into its
/// target operator character and visual-mode/curswant adjustments.
fn translate_visual_operator(cmd: i32, visual_mode: i32) -> VisualOpTranslation {
    const TRANS: &[u8] = b"YyDdCcxdXdAAIIrr";
    let is_upper = (i32::from(b'A')..=i32::from(b'Z')).contains(&cmd);
    let force_linewise = is_upper && visual_mode != CTRL_V;
    let set_curswant_maxcol =
        is_upper && visual_mode == CTRL_V && (cmd == i32::from(b'C') || cmd == i32::from(b'D'));
    let at = TRANS.iter().position(|&t| i32::from(t) == cmd).unwrap_or(0);
    VisualOpTranslation {
        operator: i32::from(TRANS[at + 1]),
        force_linewise,
        set_curswant_maxcol,
    }
}

/// Handle commands that are operators in Visual mode.
unsafe fn v_visop(cap: *mut c_void) {
    // SAFETY: Caller passes a valid `cmdarg_T` on the main editor thread.
    unsafe {
        let c = cmdchar(cap);
        let plan = translate_visual_operator(*c, reovim_base::editor_globals::visual_mode());
        if plan.force_linewise {
            with_normal_runtime(|s| {
                s.visual_mode_orig = reovim_base::editor_globals::visual_mode()
            });
            reovim_base::editor_globals::set_visual_mode(i32::from(b'V'));
        } else if plan.set_curswant_maxcol {
            *field::<i32>(*host::current_win(), 148_usize) = MAXCOL;
        }
        *c = plan.operator;
        crate::value::normal_mode::retired::nv_operator(cap);
    }
}
export!(reovim_v_visop,v_visop,(cap:*mut c_void) -> ());

/// "s" and "S" commands.
unsafe fn nv_subst(cap: *mut c_void) {
    unsafe {
        if crate::value::normal_mode::retired::callbacks::prompt_not_editable() {
            clearopbeep(oap(cap));
            return;
        }
        if *host::visual_active() {
            // "vs" and "vS" are the same as "vc"
            if *cmdchar(cap) == i32::from(b'S') {
                with_normal_runtime(|s| {
                    s.visual_mode_orig = reovim_base::editor_globals::visual_mode()
                });
                reovim_base::editor_globals::set_visual_mode(i32::from(b'V'));
            }
            *cmdchar(cap) = i32::from(b'c');
            crate::value::normal_mode::retired::nv_operator(cap);
        } else {
            nv_optrans(cap);
        }
    }
}
export!(reovim_nv_subst,nv_subst,(cap:*mut c_void) -> ());

/// Abbreviated commands.
unsafe fn nv_abbrev(cap: *mut c_void) {
    unsafe {
        let c = cmdchar(cap);
        if *c == *host::keys().add(K_DEL) || *c == *host::keys().add(K_KDEL) {
            *c = i32::from(b'x'); // DEL key behaves like 'x'
        }

        // in Visual mode these commands are operators
        if *host::visual_active() {
            v_visop(cap);
        } else {
            nv_optrans(cap);
        }
    }
}
export!(reovim_nv_abbrev,nv_abbrev,(cap:*mut c_void) -> ());

/// Map an abbreviated Normal-mode command byte (`x X D C s S Y &`) to its expanded sequence.
fn translate_optrans_cmd(cmd: u8) -> &'static core::ffi::CStr {
    const AR: [&core::ffi::CStr; 8] = [c"dl", c"dh", c"d$", c"c$", c"cl", c"cc", c"yy", c":s\r"];
    const STR: &[u8] = b"xXDCsSY&";
    let at = STR.iter().position(|&t| t == cmd).unwrap_or(0);
    AR[at]
}

/// Translate a command into another command.
unsafe fn nv_optrans(cap: *mut c_void) {
    // SAFETY: Caller passes a valid `cmdarg_T` on the main editor thread.
    unsafe {
        if !checkclearopq(oap(cap)) {
            if count0(cap) != 0 {
                crate::value::normal_mode::retired::stuffnumReadbuff(count0(cap));
            }
            let seq = translate_optrans_cmd(*cmdchar(cap) as u8);
            crate::value::normal_mode::retired::stuffReadbuff(seq.as_ptr().cast());
        }
        (*cmd_ptr(cap)).operator_count = 0;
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

unsafe fn cursor() -> *mut Pos {
    unsafe { field(*host::current_win(), 136_usize) }
}
fn pos_eq(a: Pos, b: Pos) -> bool {
    a.line == b.line && a.col == b.col && a.extra == b.extra
}
unsafe fn op_type(cap: *mut c_void) -> i32 {
    // SAFETY: Caller passes a valid `cmdarg_T` pointer (`Command`) with non-null `operator`.
    unsafe { (*(*cmd_ptr(cap)).operator).operation }
}
unsafe fn set_motion(cap: *mut c_void, motion_type: i32) {
    // SAFETY: Caller passes a valid `cmdarg_T` pointer (`Command`) with non-null `operator`.
    unsafe { (*(*cmd_ptr(cap)).operator).motion = motion_type }
}
unsafe fn set_inclusive(cap: *mut c_void, inclusive: bool) {
    // SAFETY: Caller passes a valid `cmdarg_T` pointer (`Command`) with non-null `operator`.
    unsafe { (*(*cmd_ptr(cap)).operator).inclusive = inclusive }
}
unsafe fn set_curswant_later(on: bool) {
    unsafe { *field::<i32>(*host::current_win(), 152_usize) = i32::from(on) }
}
unsafe fn line_count() -> i32 {
    unsafe { load(*host::current_buf(), 8_usize) }
}
/// 'foldopen' contains the flag, the key was typed and no operator is pending.
unsafe fn fold_open_wanted(cap: *mut c_void, flag: usize) -> bool {
    unsafe {
        crate::value::normal_mode::retired::callbacks::fdo_has(*host::fdo_ids().add(flag))
            && crate::value::normal_mode::retired::callbacks::key_typed()
            && op_type(cap) == OP_NOP
    }
}

/// Cursor down commands.
/// cap->arg is true for CR and "+": Move cursor to first non-blank.
unsafe fn nv_down(cap: *mut c_void) {
    unsafe {
        if reovim_base::editor_globals::mod_mask() & MOD_MASK_SHIFT != 0 {
            // <S-Down> is page down
            *arg(cap) = FORWARD;
            nv_page(cap);
        } else if crate::value::normal_mode::retired::callbacks::buf_quickfix()
            && *cmdchar(cap) == CAR
        {
            // Quickfix window only: view the result under the cursor.
            crate::value::normal_mode::retired::callbacks::view_result();
        } else {
            // In the cmdline window and prompt buffer <CR> executes the command.
            if reovim_base::editor_globals::cmdwin_type() != 0 && *cmdchar(cap) == CAR {
                reovim_base::editor_globals::set_cmdwin_result(CAR);
            } else if crate::value::normal_mode::retired::callbacks::buf_prompt()
                && *cmdchar(cap) == CAR
                && (*cursor()).line == line_count()
            {
                // In a prompt buffer a <CR> in the last line invokes the callback.
                crate::value::normal_mode::retired::prompt_invoke_callback();
                if reovim_base::editor_globals::restart_edit() == 0 {
                    reovim_base::editor_globals::set_restart_edit(i32::from(b'a'));
                }
            } else {
                set_motion(cap, MT_LINE_WISE);
                if !(crate::value::normal_mode::retired::callbacks::cursor_down_cb)(
                    *count1(cap),
                    op_type(cap) == OP_NOP,
                ) {
                    clearopbeep(oap(cap));
                } else if *arg(cap) != 0 {
                    crate::value::normal_mode::retired::beginline(BL_WHITE | BL_FIX);
                }
            }
        }
    }
}
export!(reovim_nv_down,nv_down,(cap:*mut c_void) -> ());

/// Implementation of '$', End and kEnd keys: move to the end of the line.
unsafe fn nv_dollar(cap: *mut c_void) {
    unsafe {
        set_motion(cap, MT_CHAR_WISE);
        set_inclusive(cap, true);
        // In virtual mode when off the edge of a line and an operator
        // is pending (whew!) keep the cursor where it is.
        // Otherwise, send it to the end of the line.
        if !crate::value::normal_mode::retired::callbacks::virtual_is_active()
            || crate::value::normal_mode::retired::gchar_cursor() != 0
            || op_type(cap) == OP_NOP
        {
            *field::<i32>(*host::current_win(), 148_usize) = MAXCOL; // so we stay at the end
        }
        if !(crate::value::normal_mode::retired::callbacks::cursor_down_cb)(
            *count1(cap) - 1,
            op_type(cap) == OP_NOP,
        ) {
            clearopbeep(oap(cap));
        } else if fold_open_wanted(cap, FDO_HOR) {
            crate::value::normal_mode::retired::foldOpenCursor();
        }
    }
}
export!(reovim_nv_dollar,nv_dollar,(cap:*mut c_void) -> ());

/// Search commands "/" and "?".
/// If cap->arg is true don't set PC mark.
unsafe fn nv_search(cap: *mut c_void) {
    unsafe {
        let o = oap(cap);
        let save_cursor = *cursor();

        if *cmdchar(cap) == i32::from(b'?') && load::<i32>(o, 0_usize) == OP_ROT13 {
            // Translate "g??" to "g?g?"
            *cmdchar(cap) = i32::from(b'g');
            (*cmd_ptr(cap)).next = i32::from(b'?');
            nv_operator(cap);
            return;
        }

        // When using 'incsearch' the cursor may be moved to set a different search
        // start position.
        let buf =
            crate::value::normal_mode::retired::callbacks::get_cmdline(*cmdchar(cap), *count1(cap));
        (*cmd_ptr(cap)).search = buf.cast();

        if buf.is_null() {
            clearop(o);
            return;
        }

        let len = core::ffi::CStr::from_ptr(buf).to_bytes().len();
        let moved = !pos_eq(save_cursor, *cursor());
        normal_search(
            cap,
            *cmdchar(cap),
            buf,
            len,
            if *arg(cap) != 0 || moved {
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
unsafe fn nv_next(cap: *mut c_void) {
    unsafe {
        let old = *cursor();
        let mut wrapped = 0;
        let opt = SEARCH_MARK | *arg(cap);
        let i = normal_search(cap, 0, ptr::null_mut(), 0, opt, &mut wrapped);

        if i == 1 && wrapped == 0 && pos_eq(old, *cursor()) {
            // Avoid getting stuck on the current cursor position, which can happen when
            // an offset is given and the cursor is on the last char in the buffer:
            // Repeat with count + 1.
            *count1(cap) += 1;
            normal_search(
                cap,
                0,
                ptr::null_mut(),
                0,
                SEARCH_MARK | *arg(cap),
                ptr::null_mut(),
            );
            *count1(cap) -= 1;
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
    cap: *mut c_void,
    dir: i32,
    pat: *mut c_char,
    patlen: usize,
    opt: i32,
    wrapped: *mut i32,
) -> i32 {
    unsafe {
        let prev_cursor = *cursor();

        set_motion(cap, MT_CHAR_WISE);
        set_inclusive(cap, false);
        (*(*cmd_ptr(cap)).operator).use_register_one = true;
        set_curswant_later(true);

        let i = crate::value::normal_mode::retired::callbacks::search(
            oap(cap),
            dir,
            pat,
            patlen,
            *count1(cap),
            opt,
            wrapped,
        );
        if i == 0 {
            clearop(oap(cap));
        } else {
            if i == 2 {
                set_motion(cap, MT_LINE_WISE);
            }
            (*cursor()).extra = 0;
            if op_type(cap) == OP_NOP
                && crate::value::normal_mode::retired::callbacks::fdo_has(
                    *host::fdo_ids().add(FDO_SEARCH),
                )
                && crate::value::normal_mode::retired::callbacks::key_typed()
            {
                crate::value::normal_mode::retired::foldOpenCursor();
            }
        }

        // Redraw the window to refresh the highlighted matches.
        if !pos_eq(*cursor(), prev_cursor) {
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
unsafe fn nv_csearch(cap: *mut c_void) {
    unsafe {
        let mut cursor_dec = false;

        // If adjusted cursor position previously, unadjust it.
        if **host::selection() == b'e'
            && *host::visual_active()
            && reovim_base::editor_globals::visual_mode() == i32::from(b'v')
            && reovim_base::editor_globals::visual_select_exclu_adj() != 0
        {
            unadjust_for_sel();
            cursor_dec = true;
        }

        let c = *cmdchar(cap);
        let t_cmd = c == i32::from(b't') || c == i32::from(b'T');

        set_motion(cap, MT_CHAR_WISE);
        if (*cmd_ptr(cap)).next < 0
            || !crate::value::normal_mode::retired::callbacks::search_char(cap, t_cmd)
        {
            clearopbeep(oap(cap));
            // Revert unadjust when failed.
            if cursor_dec {
                adjust_for_sel(cap);
            }
            return;
        }

        set_curswant_later(true);
        // Include a Tab for "tx" and for "dfx".
        if crate::value::normal_mode::retired::gchar_cursor() == TAB
            && crate::value::normal_mode::retired::callbacks::virtual_is_active()
            && *arg(cap) == FORWARD
            && (t_cmd || op_type(cap) != OP_NOP)
        {
            (*cursor()).extra =
                crate::value::normal_mode::retired::callbacks::char_cells_minus_one(cursor());
        } else {
            (*cursor()).extra = 0;
        }
        adjust_for_sel(cap);
        if fold_open_wanted(cap, FDO_HOR) {
            crate::value::normal_mode::retired::foldOpenCursor();
        }
    }
}
export!(reovim_nv_csearch,nv_csearch,(cap:*mut c_void) -> ());

/// Handle Normal mode "%" command.
unsafe fn nv_percent(cap: *mut c_void) {
    unsafe {
        let lnum = (*cursor()).line;

        set_inclusive(cap, true);
        let n = count0(cap);
        if n != 0 {
            // {cnt}% : goto {cnt} percentage in file
            if n > 100 {
                clearopbeep(oap(cap));
            } else {
                set_motion(cap, MT_LINE_WISE);
                crate::value::normal_mode::retired::setpcmark();
                // Round up, so 'normal 100%' always jumps at the line line.
                // Beyond 21474836 lines, (count * 100 + 99) would overflow on
                // 32bits, so use a formula with less accuracy to avoid overflows.
                let count = line_count();
                let target = if count >= 21_474_836 {
                    (count + 99) / 100 * n
                } else {
                    (count * n + 99) / 100
                };
                (*cursor()).line = target.max(1).min(line_count());
                crate::value::normal_mode::retired::beginline(BL_SOL | BL_FIX);
            }
        } else {
            // "%" : go to matching paren
            set_motion(cap, MT_CHAR_WISE);
            (*(*cmd_ptr(cap)).operator).use_register_one = true;
            let pos = crate::value::normal_mode::retired::callbacks::find_match(oap(cap));
            if pos.is_null() {
                clearopbeep(oap(cap));
            } else {
                crate::value::normal_mode::retired::setpcmark();
                *cursor() = *pos;
                set_curswant_later(true);
                (*cursor()).extra = 0;
                adjust_for_sel(cap);
            }
        }
        if op_type(cap) == OP_NOP
            && lnum != (*cursor()).line
            && crate::value::normal_mode::retired::callbacks::fdo_has(
                *host::fdo_ids().add(FDO_PERCENT),
            )
            && crate::value::normal_mode::retired::callbacks::key_typed()
        {
            crate::value::normal_mode::retired::foldOpenCursor();
        }
    }
}
export!(reovim_nv_percent,nv_percent,(cap:*mut c_void) -> ());

/// Handle "(" and ")" commands.
/// cap->arg is BACKWARD for "(" and FORWARD for ")".
unsafe fn nv_brace(cap: *mut c_void) {
    unsafe {
        set_motion(cap, MT_CHAR_WISE);
        (*(*cmd_ptr(cap)).operator).use_register_one = true;
        // The motion used to be inclusive for "(", but that is not what Vi does.
        set_inclusive(cap, false);
        set_curswant_later(true);

        if !crate::value::normal_mode::retired::callbacks::find_sent(*arg(cap), *count1(cap)) {
            clearopbeep(oap(cap));
            return;
        }

        // Don't leave the cursor on the NUL past end of line. Unless we
        // didn't move it forward.
        adjust_cursor(oap(cap));
        (*cursor()).extra = 0;
        if crate::value::normal_mode::retired::callbacks::fdo_block_typed()
            && op_type(cap) == OP_NOP
        {
            crate::value::normal_mode::retired::foldOpenCursor();
        }
    }
}
export!(reovim_nv_brace,nv_brace,(cap:*mut c_void) -> ());

/// "R" (cap->arg is false) and "gR" (cap->arg is true).
unsafe fn nv_replace_mode(cap: *mut c_void) {
    unsafe {
        if *host::visual_active() {
            // "R" is replace lines
            *cmdchar(cap) = i32::from(b'c');
            (*cmd_ptr(cap)).next = 0;
            with_normal_runtime(|s| {
                s.visual_mode_orig = reovim_base::editor_globals::visual_mode()
            }); // remember original area for gv
            reovim_base::editor_globals::set_visual_mode(i32::from(b'V'));
            nv_operator(cap);
            return;
        }

        if checkclearopq(oap(cap)) {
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
                if *arg(cap) != 0 {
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
unsafe fn nv_vreplace(cap: *mut c_void) {
    unsafe {
        let extra = &raw mut (*cmd_ptr(cap)).extra;
        if *host::visual_active() {
            *cmdchar(cap) = i32::from(b'r');
            (*cmd_ptr(cap)).next = *extra;
            replace::nv_replace(cap.cast()); // Do same as "r" in Visual mode for now
            return;
        }

        if checkclearopq(oap(cap)) {
            return;
        }

        if !crate::value::normal_mode::retired::callbacks::modifiable() {
            crate::value::normal_mode::retired::callbacks::emsg_modifiable();
        } else {
            let extra = &raw mut (*cmd_ptr(cap)).extra;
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
unsafe fn nv_gomark(cap: *mut c_void) {
    unsafe {
        // flags for moving to the mark
        let mut flags = if crate::value::normal_mode::retired::callbacks::jop_view() {
            MARK_SET_VIEW
        } else {
            0
        };

        if op_type(cap) != OP_NOP {
            // When there is a pending operator, do not restore the view as this is usually unexpected.
            flags = 0;
        }

        let old_key_typed = crate::value::normal_mode::retired::callbacks::key_typed(); // getting file may reset it

        let name;
        if *cmdchar(cap) == i32::from(b'g') {
            name = (*cmd_ptr(cap)).extra;
            flags |= MARK_NO_CONTEXT;
        } else {
            name = (*cmd_ptr(cap)).next;
            flags |= MARK_CONTEXT;
        }
        flags |= if *arg(cap) != 0 { MARK_BEGIN_LINE } else { 0 };
        flags |= if count0(cap) != 0 { MARK_SET_VIEW } else { 0 };

        let fm = crate::value::normal_mode::retired::callbacks::get_mark(name);
        let move_res = nv_mark_move_to(cap, flags, fm);

        // May need to clear the coladd that a mark includes.
        if !crate::value::normal_mode::retired::callbacks::virtual_is_active() {
            (*cursor()).extra = 0;
        }

        if op_type(cap) == OP_NOP
            && move_res & MARK_MOVE_SUCCESS != 0
            && (move_res & MARK_SWITCHED_BUF != 0 || move_res & MARK_CHANGED_CURSOR != 0)
            && crate::value::normal_mode::retired::callbacks::fdo_has(
                *host::fdo_ids().add(FDO_MARK),
            )
            && old_key_typed
        {
            crate::value::normal_mode::retired::foldOpenCursor();
        }
    }
}
export!(reovim_nv_gomark,nv_gomark,(cap:*mut c_void) -> ());

/// Handle CTRL-O, CTRL-I, "g;", "g,", and "CTRL-Tab" commands.
/// Movement in the jumplist and changelist.
unsafe fn nv_pcmark(cap: *mut c_void) {
    unsafe {
        // flags for moving to the mark
        let mut flags = if crate::value::normal_mode::retired::callbacks::jop_view() {
            MARK_SET_VIEW
        } else {
            0
        };
        let mut move_res = 0; // Result from moving to the mark
        let old_key_typed = crate::value::normal_mode::retired::callbacks::key_typed(); // getting file may reset it.

        if checkclearopq(oap(cap)) {
            return;
        }

        if *cmdchar(cap) == TAB && reovim_base::editor_globals::mod_mask() == MOD_MASK_CTRL {
            if !crate::value::normal_mode::retired::goto_tabpage_lastused() {
                clearopbeep(oap(cap));
            }
            return;
        }

        let fm;
        if *cmdchar(cap) == i32::from(b'g') {
            fm = crate::value::normal_mode::retired::callbacks::changelist(*count1(cap));
        } else {
            fm = crate::value::normal_mode::retired::callbacks::jumplist(*count1(cap));
            flags |= MARK_NO_CONTEXT | MARK_JUMP_LIST;
        }

        if !fm.is_null() {
            // Changelist and jumplist have their own error messages. Therefore avoid
            // calling nv_mark_move_to() when not found to avoid incorrect error
            // messages.
            move_res = nv_mark_move_to(cap, flags, fm);
        } else if *cmdchar(cap) == i32::from(b'g') {
            crate::value::normal_mode::retired::callbacks::changelist_error(*count1(cap));
        } else {
            clearopbeep(oap(cap));
        }

        if op_type(cap) == OP_NOP
            && (move_res & MARK_SWITCHED_BUF != 0 || move_res & MARK_CHANGED_LINE != 0)
            && crate::value::normal_mode::retired::callbacks::fdo_has(
                *host::fdo_ids().add(FDO_MARK),
            )
            && old_key_typed
        {
            crate::value::normal_mode::retired::foldOpenCursor();
        }
    }
}
export!(reovim_nv_pcmark,nv_pcmark,(cap:*mut c_void) -> ());

/// Handle '"' command.
unsafe fn nv_regname(cap: *mut c_void) {
    unsafe {
        if checkclearop(oap(cap)) {
            return;
        }
        let nchar = &raw mut (*cmd_ptr(cap)).next;
        if *nchar == i32::from(b'=') {
            *nchar = crate::value::normal_mode::retired::get_expr_register();
        }
        let nchar = &raw mut (*cmd_ptr(cap)).next;
        if *nchar != 0 && crate::value::normal_mode::retired::valid_yank_reg(*nchar, false) {
            (*(*cmd_ptr(cap)).operator).register = *nchar;
            (*cmd_ptr(cap)).operator_count = count0(cap); // remember count before '"'
            crate::value::normal_mode::retired::set_reg_var((*(*cmd_ptr(cap)).operator).register);
        } else {
            clearopbeep(oap(cap));
        }
    }
}
export!(reovim_nv_regname,nv_regname,(cap:*mut c_void) -> ());

/// CTRL-W: Window commands
unsafe fn nv_window(cap: *mut c_void) {
    unsafe {
        if (*cmd_ptr(cap)).next == i32::from(b':') {
            // "CTRL-W :" is the same as typing ":"; useful in a terminal window
            *cmdchar(cap) = i32::from(b':');
            (*cmd_ptr(cap)).next = 0;
            ex_commands::nv_colon(cap.cast());
        } else if !checkclearop(oap(cap)) {
            crate::value::normal_mode::retired::do_window((*cmd_ptr(cap)).next, count0(cap), 0); // everything is in window.c
        }
    }
}
export!(reovim_nv_window,nv_window,(cap:*mut c_void) -> ());

/// CTRL-Z: Suspend
unsafe fn nv_suspend(cap: *mut c_void) {
    unsafe {
        clearop(oap(cap));
        if *host::visual_active() {
            end_visual_mode(); // stop Visual mode
        }
        crate::value::normal_mode::retired::callbacks::suspend();
    }
}
export!(reovim_nv_suspend,nv_suspend,(cap:*mut c_void) -> ());

/// "." command: redo last change.
unsafe fn nv_dot(cap: *mut c_void) {
    unsafe {
        if checkclearopq(oap(cap)) {
            return;
        }

        // If "restart_edit" is true, the last but one command is repeated
        // instead of the last command (inserting text). This is used for
        // CTRL-O <.> in insert mode.
        if !crate::value::normal_mode::retired::callbacks::redo(
            count0(cap),
            reovim_base::editor_globals::restart_edit() != 0
                && !reovim_base::editor_globals::arrow_used(),
        ) {
            clearopbeep(oap(cap));
        }
    }
}
export!(reovim_nv_dot,nv_dot,(cap:*mut c_void) -> ());

/// CTRL-R: undo undo or specify register in select mode
unsafe fn nv_redo_or_register(cap: *mut c_void) {
    unsafe {
        if *host::visual_select() && *host::visual_active() {
            // Get register name
            crate::value::normal_mode::retired::callbacks::read_select_register();
            return;
        }

        if checkclearopq(oap(cap)) {
            return;
        }

        crate::value::normal_mode::retired::u_redo(*count1(cap));
        set_curswant_later(true);
    }
}
export!(reovim_nv_redo_or_register,nv_redo_or_register,(cap:*mut c_void) -> ());

/// Handle "U" command.
unsafe fn nv_undo_line(cap: *mut c_void) {
    unsafe {
        // In Visual mode and typing "gUU" triggers an operator
        if op_type(cap) == OP_UPPER || *host::visual_active() {
            // translate "gUU" to "gUgU"
            *cmdchar(cap) = i32::from(b'g');
            (*cmd_ptr(cap)).next = i32::from(b'U');
            nv_operator(cap);
            return;
        }

        if checkclearopq(oap(cap)) {
            return;
        }

        crate::value::normal_mode::retired::u_undoline();
        set_curswant_later(true);
    }
}
export!(reovim_nv_Undo,nv_undo_line,(cap:*mut c_void) -> ());

/// '~' command: If tilde is not an operator and Visual is off: swap case of a
/// single character.
unsafe fn nv_tilde(cap: *mut c_void) {
    unsafe {
        if !crate::value::normal_mode::retired::callbacks::tildeop()
            && !*host::visual_active()
            && op_type(cap) != OP_TILDE
        {
            if crate::value::normal_mode::retired::callbacks::prompt_not_editable() {
                clearopbeep(oap(cap));
                return;
            }
            crate::value::normal_mode::retired::n_swapchar(cap);
        } else {
            nv_operator(cap);
        }
    }
}
export!(reovim_nv_tilde,nv_tilde,(cap:*mut c_void) -> ());

/// Handle an operator command.
/// The actual work is done by do_pending_operator().
unsafe fn nv_operator(cap: *mut c_void) {
    unsafe {
        let op =
            crate::value::normal_mode::retired::get_op_type(*cmdchar(cap), (*cmd_ptr(cap)).next);

        if crate::value::normal_mode::retired::callbacks::buf_prompt()
            && crate::value::normal_mode::retired::callbacks::is_change(op)
            && !crate::value::normal_mode::retired::callbacks::curpos_editable()
        {
            clearopbeep(oap(cap));
            return;
        }

        if op == op_type(cap) {
            // double operator works on lines
            nv_lineop(cap);
        } else if !checkclearop(oap(cap)) {
            (*(*cmd_ptr(cap)).operator).start = *cursor();
            (*(*cmd_ptr(cap)).operator).operation = op;
            set_op_var(op);
        }
    }
}
export!(reovim_nv_operator,nv_operator,(cap:*mut c_void) -> ());

/// Set v:operator to the characters for "optype".
unsafe fn set_op_var(optype: i32) {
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
unsafe fn nv_lineop(cap: *mut c_void) {
    unsafe {
        set_motion(cap, MT_LINE_WISE);
        let o = oap(cap);
        if !(crate::value::normal_mode::retired::callbacks::cursor_down_cb)(
            *count1(cap) - 1,
            op_type(cap) == OP_NOP,
        ) {
            clearopbeep(oap(cap));
        } else if (load::<i32>(o, 0_usize) == OP_DELETE
            && load::<i32>(o, 12_usize) != i32::from(b'v')
            && load::<i32>(o, 12_usize) != CTRL_V)
            || load::<i32>(o, 0_usize) == OP_LSHIFT
            || load::<i32>(o, 0_usize) == OP_RSHIFT
        {
            // only with linewise motions
            crate::value::normal_mode::retired::beginline(BL_SOL | BL_FIX);
        } else if load::<i32>(o, 0_usize) != OP_YANK {
            // 'Y' does not move cursor
            crate::value::normal_mode::retired::beginline(BL_WHITE | BL_FIX);
        }
    }
}
export!(reovim_nv_lineop,nv_lineop,(cap:*mut c_void) -> ());

/// <Home> command.
unsafe fn nv_home(cap: *mut c_void) {
    unsafe {
        // CTRL-HOME is like "gg"
        if reovim_base::editor_globals::mod_mask() & MOD_MASK_CTRL != 0 {
            nv_goto(cap);
        } else {
            (*cmd_ptr(cap)).count = 1;
            nv_pipe(cap);
        }
        // Don't move cursor past eol (only necessary in a one-character line).
        reovim_base::editor_globals::set_ins_at_eol(false);
    }
}
export!(reovim_nv_home,nv_home,(cap:*mut c_void) -> ());

/// "|" command.
unsafe fn nv_pipe(cap: *mut c_void) {
    unsafe {
        set_motion(cap, MT_CHAR_WISE);
        set_inclusive(cap, false);
        crate::value::normal_mode::retired::beginline(0);
        if count0(cap) > 0 {
            crate::value::normal_mode::retired::callbacks::col_advance(count0(cap) - 1);
            *field::<i32>(*host::current_win(), 148_usize) = count0(cap) - 1;
        } else {
            *field::<i32>(*host::current_win(), 148_usize) = 0;
        }
        // keep curswant at the column where we wanted to go, not where
        // we ended; differs if line is too short
        set_curswant_later(false);
    }
}
export!(reovim_nv_pipe,nv_pipe,(cap:*mut c_void) -> ());

/// Handle back-word command "b" and "B".
/// cap->arg is 1 for "B"
unsafe fn nv_bck_word(cap: *mut c_void) {
    unsafe {
        set_motion(cap, MT_CHAR_WISE);
        set_inclusive(cap, false);
        set_curswant_later(true);
        if !crate::value::normal_mode::retired::callbacks::back_word(*count1(cap), *arg(cap) != 0) {
            clearopbeep(oap(cap));
        } else if fold_open_wanted(cap, FDO_HOR) {
            crate::value::normal_mode::retired::foldOpenCursor();
        }
    }
}
export!(reovim_nv_bck_word,nv_bck_word,(cap:*mut c_void) -> ());

/// Used after a movement command: If the cursor ends up on the NUL after the
/// end of the line, may move it back to the last character and make the motion
/// inclusive.
unsafe fn adjust_cursor(o: *mut c_void) {
    unsafe {
        // The cursor cannot remain on the NUL when:
        // - the column is > 0
        // - not in Visual mode or 'selection' is "o"
        // - 'virtualedit' is not "all" and not "onemore".
        if (*cursor()).col > 0
            && crate::value::normal_mode::retired::gchar_cursor() == 0
            && (!*host::visual_active() || **host::selection() == b'o')
            && !crate::value::normal_mode::retired::callbacks::virtual_is_active()
            && !crate::value::normal_mode::retired::callbacks::ve_onemore()
        {
            (*cursor()).col -= 1;
            // prevent cursor from moving on the trail byte
            crate::value::normal_mode::retired::mb_adjust_cursor();
            *field::<bool>(o, 17_usize) = true;
        }
    }
}
export!(reovim_adjust_cursor,adjust_cursor,(oap:*mut c_void) -> ());

/// "0" and "^" commands.
/// cap->arg is the argument for beginline().
unsafe fn nv_beginline(cap: *mut c_void) {
    unsafe {
        set_motion(cap, MT_CHAR_WISE);
        set_inclusive(cap, false);
        crate::value::normal_mode::retired::beginline(*arg(cap));
        if fold_open_wanted(cap, FDO_HOR) {
            crate::value::normal_mode::retired::foldOpenCursor();
        }
        // Don't move cursor past eol (only necessary in a one-character line).
        reovim_base::editor_globals::set_ins_at_eol(false);
    }
}
export!(reovim_nv_beginline,nv_beginline,(cap:*mut c_void) -> ());

/// CTRL-G in Visual mode: toggle Select; "gh"-like <Select> key.
unsafe fn nv_select(cap: *mut c_void) {
    unsafe {
        if *host::visual_active() {
            *host::visual_select() = true;
            reovim_base::editor_globals::set_visual_select_reg(0);
        } else if reovim_base::editor_globals::visual_reselect() != 0 {
            (*cmd_ptr(cap)).next = i32::from(b'v'); // fake "gv" command
            *arg(cap) = 1;
            prefixes::nv_g_cmd(cap.cast());
        }
    }
}
export!(reovim_nv_select,nv_select,(cap:*mut c_void) -> ());

/// "G", "gg", CTRL-END, CTRL-HOME.
/// cap->arg is true for "G".
unsafe fn nv_goto(cap: *mut c_void) {
    unsafe {
        let mut lnum = if *arg(cap) != 0 { line_count() } else { 1 };

        set_motion(cap, MT_LINE_WISE);
        crate::value::normal_mode::retired::setpcmark();

        // When a count is given, use it instead of the default lnum
        if count0(cap) != 0 {
            lnum = count0(cap);
        }
        lnum = lnum.max(1).min(line_count());
        (*cursor()).line = lnum;
        crate::value::normal_mode::retired::beginline(BL_SOL | BL_FIX);
        if fold_open_wanted(cap, FDO_JUMP) {
            crate::value::normal_mode::retired::foldOpenCursor();
        }
    }
}
export!(reovim_nv_goto,nv_goto,(cap:*mut c_void) -> ());

/// CTRL-\ in Normal mode.
unsafe fn nv_normal(cap: *mut c_void) {
    unsafe {
        let nchar = (*cmd_ptr(cap)).next;
        if nchar == CTRL_N || nchar == CTRL_G {
            clearop(oap(cap));
            if reovim_base::editor_globals::restart_edit() != 0
                && reovim_base::editor_globals::mode_displayed()
            {
                reovim_base::editor_globals::set_clear_cmdline(true); // unshow mode later
            }
            reovim_base::editor_globals::set_restart_edit(0);
            if reovim_base::editor_globals::cmdwin_type() != 0 {
                reovim_base::editor_globals::set_cmdwin_result(CTRL_C);
            }
            if *host::visual_active() {
                end_visual_mode(); // stop Visual
                crate::value::normal_mode::retired::callbacks::redraw_inverted();
            }
        } else {
            clearopbeep(oap(cap));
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
unsafe fn oneright() -> bool {
    unsafe { crate::input::edit::motion::reovim_oneright() != 0 }
}

/// Cursor left commands.
///
/// @return  true when operator end should not be adjusted.
unsafe fn nv_left(cap: *mut c_void) {
    unsafe {
        if reovim_base::editor_globals::mod_mask() & (MOD_MASK_SHIFT | MOD_MASK_CTRL) != 0 {
            // <C-Left> and <S-Left> move a word or WORD left
            if reovim_base::editor_globals::mod_mask() & MOD_MASK_CTRL != 0 {
                *arg(cap) = 1;
            }
            nv_bck_word(cap);
            return;
        }

        set_motion(cap, MT_CHAR_WISE);
        set_inclusive(cap, false);
        let mut n = *count1(cap);
        while n > 0 {
            if crate::input::edit::motion::reovim_oneleft() == 0 {
                // <BS> and <Del> wrap to previous line if 'whichwrap' has 'b'.
                //                 'h' wraps to previous line if 'whichwrap' has 'h'.
                //         CURS_LEFT wraps to previous line if 'whichwrap' has '<'.
                let c = *cmdchar(cap);
                if (((c == *host::keys().add(K_BS) || c == CTRL_H)
                    && crate::value::normal_mode::retired::callbacks::whichwrap_has(i32::from(
                        b'b',
                    )))
                    || (c == i32::from(b'h')
                        && crate::value::normal_mode::retired::callbacks::whichwrap_has(
                            i32::from(b'h'),
                        ))
                    || (c == *host::keys().add(K_LEFT)
                        && crate::value::normal_mode::retired::callbacks::whichwrap_has(
                            i32::from(b'<'),
                        )))
                    && (*cursor()).line > 1
                {
                    (*cursor()).line -= 1;
                    crate::value::normal_mode::retired::callbacks::col_advance(MAXCOL);
                    set_curswant_later(true);

                    // When the NL before the first char has to be deleted we
                    // put the cursor on the NUL after the previous line.
                    // This is a very special case, be careful!
                    // Don't adjust op_end now, otherwise it won't work.
                    if (op_type(cap) == OP_DELETE || op_type(cap) == OP_CHANGE)
                        && !crate::value::normal_mode::retired::callbacks::line_empty(
                            (*cursor()).line,
                        )
                    {
                        let cp = crate::value::normal_mode::retired::get_cursor_pos_ptr();
                        if *cp != 0 {
                            (*cursor()).col +=
                                crate::value::normal_mode::retired::callbacks::char_len(cp.cast());
                        }
                        (*cmd_ptr(cap)).result |= CA_NO_ADJ_OP_END;
                    }
                    n -= 1;
                    continue;
                } else if op_type(cap) == OP_NOP && n == *count1(cap) {
                    // Only beep and flush if not moved at all.
                    (crate::value::normal_mode::retired::beep_flush)();
                }
                break;
            }
            n -= 1;
        }
        if n != *count1(cap) && fold_open_wanted(cap, FDO_HOR) {
            crate::value::normal_mode::retired::foldOpenCursor();
        }
    }
}
export!(reovim_nv_left,nv_left,(cap:*mut c_void) -> ());

/// Cursor right commands.
unsafe fn nv_right(cap: *mut c_void) {
    unsafe {
        if reovim_base::editor_globals::mod_mask() & (MOD_MASK_SHIFT | MOD_MASK_CTRL) != 0 {
            // <C-Right> and <S-Right> move a word or WORD right
            if reovim_base::editor_globals::mod_mask() & MOD_MASK_CTRL != 0 {
                *arg(cap) = 1;
            }
            crate::value::normal_mode::retired::nv_wordcmd(cap);
            return;
        }

        set_motion(cap, MT_CHAR_WISE);
        set_inclusive(cap, false);
        let mut past_line = *host::visual_active() && **host::selection() != b'o';

        // In virtual edit mode, there's no such thing as "past_line", as lines
        // are (theoretically) infinitely long.
        if crate::value::normal_mode::retired::callbacks::virtual_is_active() {
            past_line = false;
        }

        let mut n = *count1(cap);
        while n > 0 {
            if (!past_line && !oneright())
                || (past_line && *crate::value::normal_mode::retired::get_cursor_pos_ptr() == 0)
            {
                //    <Space> wraps to next line if 'whichwrap' has 's'.
                //        'l' wraps to next line if 'whichwrap' has 'l'.
                // CURS_RIGHT wraps to next line if 'whichwrap' has '>'.
                let c = *cmdchar(cap);
                if ((c == i32::from(b' ')
                    && crate::value::normal_mode::retired::callbacks::whichwrap_has(i32::from(
                        b's',
                    )))
                    || (c == i32::from(b'l')
                        && crate::value::normal_mode::retired::callbacks::whichwrap_has(
                            i32::from(b'l'),
                        ))
                    || (c == *host::keys().add(K_RIGHT)
                        && crate::value::normal_mode::retired::callbacks::whichwrap_has(
                            i32::from(b'>'),
                        )))
                    && (*cursor()).line < line_count()
                {
                    // When deleting we also count the NL as a character.
                    // Set cap->oap->inclusive when last char in the line is
                    // included, move to next line after that
                    let o = oap(cap);
                    if load::<i32>(o, 0_usize) != OP_NOP
                        && !load::<bool>(o, 17_usize)
                        && !crate::value::normal_mode::retired::callbacks::line_empty(
                            (*cursor()).line,
                        )
                    {
                        set_inclusive(cap, true);
                    } else {
                        (*cursor()).line += 1;
                        (*cursor()).col = 0;
                        (*cursor()).extra = 0;
                        set_curswant_later(true);
                        set_inclusive(cap, false);
                    }
                    n -= 1;
                    continue;
                }
                if op_type(cap) == OP_NOP {
                    // Only beep and flush if not moved at all.
                    if n == *count1(cap) {
                        (crate::value::normal_mode::retired::beep_flush)();
                    }
                } else if !crate::value::normal_mode::retired::callbacks::line_empty(
                    (*cursor()).line,
                ) {
                    set_inclusive(cap, true);
                }
                break;
            } else if past_line {
                set_curswant_later(true);
                if crate::value::normal_mode::retired::callbacks::virtual_is_active() {
                    oneright();
                } else {
                    (*cursor()).col += crate::value::normal_mode::retired::callbacks::char_len(
                        crate::value::normal_mode::retired::get_cursor_pos_ptr().cast(),
                    );
                }
            }
            n -= 1;
        }
        if n != *count1(cap) && fold_open_wanted(cap, FDO_HOR) {
            crate::value::normal_mode::retired::foldOpenCursor();
        }
    }
}
export!(reovim_nv_right,nv_right,(cap:*mut c_void) -> ());

/// Handle CTRL-U and CTRL-D commands.
unsafe fn nv_halfpage(cap: *mut c_void) {
    unsafe {
        if !checkclearop(oap(cap)) {
            crate::value::normal_mode::retired::callbacks::halfpage(
                if *cmdchar(cap) == CTRL_D {
                    FORWARD
                } else {
                    BACKWARD
                },
                count0(cap),
            );
        }
    }
}
export!(reovim_nv_halfpage,nv_halfpage,(cap:*mut c_void) -> ());

/// Handle "J" or "gJ" command.
unsafe fn nv_join(cap: *mut c_void) {
    unsafe {
        if *host::visual_active() {
            // join the visual lines
            nv_operator(cap);
            return;
        }

        if checkclearop(oap(cap)) {
            return;
        }

        let c0 = &raw mut (*cmd_ptr(cap)).count;
        *c0 = (*c0).max(2); // default for join is two lines!
        if (*cursor()).line + *c0 - 1 > line_count() {
            // can't join when on the last line
            if *c0 <= 2 {
                clearopbeep(oap(cap));
                return;
            }
            *c0 = line_count() - (*cursor()).line + 1;
        }

        let nchar = (*cmd_ptr(cap)).next;
        prep_redo(
            (*(*cmd_ptr(cap)).operator).register,
            *c0,
            0,
            *cmdchar(cap),
            0,
            0,
            nchar,
        );
        crate::value::normal_mode::retired::callbacks::join(*c0 as usize, nchar == 0);
    }
}
export!(reovim_nv_join,nv_join,(cap:*mut c_void) -> ());

/// "P", "gP", "p" and "gp" commands.
unsafe fn nv_put(cap: *mut c_void) {
    unsafe { visual_commands::nv_put_opt(cap.cast(), false) }
}
export!(reovim_nv_put,nv_put,(cap:*mut c_void) -> ());

/// "o" and "O" commands.
unsafe fn nv_open(cap: *mut c_void) {
    unsafe {
        // "do" is ":diffget"
        if op_type(cap) == OP_DELETE && *cmdchar(cap) == i32::from(b'o') {
            clearop(oap(cap));
            crate::value::normal_mode::retired::nv_diffgetput(
                false,
                (*cmd_ptr(cap)).operator_count as usize,
            );
        } else if *host::visual_active() {
            // switch start and end of visual/
            crate::value::normal_mode::retired::v_swap_corners(*cmdchar(cap));
        } else if crate::value::normal_mode::retired::callbacks::prompt_before_start() {
            clearopbeep(oap(cap));
        } else {
            n_opencmd(cap);
        }
    }
}
export!(reovim_nv_open,nv_open,(cap:*mut c_void) -> ());

/// Handle an arbitrary event in normal mode
unsafe fn nv_paste(cap: *mut c_void) {
    unsafe { crate::value::normal_mode::retired::paste_repeat(*count1(cap)) }
}
export!(reovim_nv_paste,nv_paste,(cap:*mut c_void) -> ());

/// "@" command.
unsafe fn nv_at(cap: *mut c_void) {
    unsafe {
        if checkclearop(oap(cap)) {
            return;
        }
        if (*cmd_ptr(cap)).next == i32::from(b'=')
            && crate::value::normal_mode::retired::get_expr_register() == 0
        {
            return;
        }
        loop {
            let c = count1(cap);
            let more = *c != 0;
            *c -= 1;
            if !more || *host::got_int() {
                break;
            }
            if !crate::value::normal_mode::retired::callbacks::exec_register((*cmd_ptr(cap)).next) {
                clearopbeep(oap(cap));
                break;
            }
            crate::value::normal_mode::retired::line_breakcheck();
        }
    }
}
export!(reovim_nv_at,nv_at,(cap:*mut c_void) -> ());

/// "q" command: Start/stop recording.
/// "q:", "q/", "q?": edit command-line in command-line window.
unsafe fn nv_record(cap: *mut c_void) {
    unsafe {
        if op_type(cap) == OP_FORMAT {
            // "gqq" is the same as "gqgq": format line
            *cmdchar(cap) = i32::from(b'g');
            (*cmd_ptr(cap)).next = i32::from(b'q');
            nv_operator(cap);
            return;
        }

        if checkclearop(oap(cap)) {
            return;
        }

        let nchar = (*cmd_ptr(cap)).next;
        if nchar == i32::from(b':') || nchar == i32::from(b'/') || nchar == i32::from(b'?') {
            if reovim_base::editor_globals::cmdwin_type() != 0 {
                crate::value::normal_mode::retired::callbacks::emsg_cmdwin_open();
                return;
            }
            crate::value::normal_mode::retired::stuffcharReadbuff(nchar);
            crate::value::normal_mode::retired::stuffcharReadbuff(*host::keys().add(K_CMDWIN));
        } else if reovim_base::editor_globals::reg_executing() == 0
            && !crate::value::normal_mode::retired::callbacks::record(nchar)
        {
            // (stop) recording into a named register, unless executing a
            // register.
            clearopbeep(oap(cap));
        }
    }
}
export!(reovim_nv_record,nv_record,(cap:*mut c_void) -> ());

/// Handle an arbitrary event in normal mode
unsafe fn nv_event(cap: *mut c_void) {
    unsafe {
        // Garbage collection should have been executed before blocking for events in
        // the `input_get` in `state_enter`, but we call it now to make sure that
        // `state_handle_k_event` won't be blocked.
        reovim_base::editor_globals::set_may_garbage_collect(false);
        let may_restart = reovim_base::editor_globals::restart_edit() != 0
            || reovim_base::editor_globals::restart_visual_select() != 0;
        crate::value::normal_mode::retired::callbacks::handle_k_event();
        if may_restart {
            // Tricky: if restart_edit was set before the handler we are in ctrl-o mode,
            // but if not, the event should be allowed to trigger :startinsert.
            (*cmd_ptr(cap)).result |= CA_COMMAND_BUSY; // don't call edit() or restart Select now
        }
    }
}
export!(reovim_nv_event,nv_event,(cap:*mut c_void) -> ());

/// Move the cursor for the "A" command.
unsafe fn set_cursor_for_append_to_line() {
    unsafe {
        set_curswant_later(true);
        if crate::value::normal_mode::retired::callbacks::ve_all() {
            let save_state = *host::state();
            // Pretend Insert mode here to allow the cursor on the
            // character past the end of the line
            *host::state() = MODE_INSERT;
            crate::value::normal_mode::retired::callbacks::col_advance(MAXCOL);
            *host::state() = save_state;
        } else {
            let rest = core::ffi::CStr::from_ptr(
                crate::value::normal_mode::retired::get_cursor_pos_ptr().cast(),
            )
            .to_bytes()
            .len();
            (*cursor()).col += rest as i32;
        }
    }
}
export!(reovim_set_cursor_for_append_to_line,set_cursor_for_append_to_line,() -> ());

/// Invoke edit() and take care of "restart_edit" and the return value.
unsafe fn invoke_edit(cap: *mut c_void, repl: i32, cmd: i32, startln: i32) {
    unsafe {
        // Complicated: When the user types "a<C-O>a" we don't want to do Insert
        // mode recursively.  But when doing "a<C-O>." or "a<C-O>rx" we do allow
        // it.
        let restart_edit_save =
            if repl != 0 || !crate::value::normal_mode::retired::callbacks::stuff_is_empty() {
                reovim_base::editor_globals::restart_edit()
            } else {
                0
            };

        // Always reset "restart_edit", this is not a restarted edit.
        reovim_base::editor_globals::set_restart_edit(0);

        // Reset Changedtick_i, so that TextChangedI will only be triggered for stuff
        // from insert mode, for 'o/O' this has already been done in n_opencmd
        if *cmdchar(cap) != i32::from(b'O') && *cmdchar(cap) != i32::from(b'o') {
            crate::value::normal_mode::retired::callbacks::save_changedtick_i();
        }
        if crate::value::normal_mode::retired::edit(cmd, startln != 0, *count1(cap)) {
            (*cmd_ptr(cap)).result |= CA_COMMAND_BUSY;
        }

        if reovim_base::editor_globals::restart_edit() == 0 {
            reovim_base::editor_globals::set_restart_edit(restart_edit_save);
        }
    }
}
export!(reovim_invoke_edit,invoke_edit,(cap:*mut c_void,repl:i32,cmd:i32,startln:i32) -> ());

/// Handle "o" and "O" commands.
unsafe fn n_opencmd(cap: *mut c_void) {
    unsafe {
        if checkclearopq(oap(cap)) {
            return;
        }

        let above = *cmdchar(cap) == i32::from(b'O');
        // Open above the first line of a folded sequence of lines; open below the last one
        crate::value::normal_mode::retired::callbacks::move_to_fold_edge(above);
        // trigger TextChangedI for the 'o/O' command
        crate::value::normal_mode::retired::callbacks::save_changedtick_i();
        let line = (*cursor()).line;
        if crate::value::normal_mode::retired::callbacks::save(
            line - i32::from(above),
            line + i32::from(*cmdchar(cap) == i32::from(b'o')),
        ) && crate::value::normal_mode::retired::callbacks::open(
            if *cmdchar(cap) == i32::from(b'O') {
                BACKWARD
            } else {
                FORWARD
            },
        ) {
            crate::value::normal_mode::retired::callbacks::invalidate_cursorline_row();
            invoke_edit(cap, 0, *cmdchar(cap), 1);
        }
    }
}
export!(reovim_n_opencmd,n_opencmd,(cap:*mut c_void) -> ());

/// "gi": start Insert at the last position.
unsafe fn nv_gi_cmd(cap: *mut c_void) {
    unsafe {
        let last = field::<Pos>(*host::current_buf(), 1504_usize);
        if (*last).line != 0 {
            *cursor() = *last;
            crate::value::normal_mode::retired::callbacks::check_lnum();
            let i = (crate::value::normal_mode::retired::get_cursor_line_len)();
            if (*cursor()).col > i {
                if crate::value::normal_mode::retired::callbacks::virtual_is_active() {
                    (*cursor()).extra += (*cursor()).col - i;
                }
                (*cursor()).col = i;
            }
        }
        *cmdchar(cap) = i32::from(b'i');
        crate::value::normal_mode::retired::nv_edit(cap);
    }
}
export!(reovim_nv_gi_cmd,nv_gi_cmd,(cap:*mut c_void) -> ());

/// "g_": to the last non-blank character in the line or <count> lines downward.
unsafe fn nv_g_underscore_cmd(cap: *mut c_void) {
    unsafe {
        set_motion(cap, MT_CHAR_WISE);
        set_inclusive(cap, true);
        *field::<i32>(*host::current_win(), 148_usize) = MAXCOL;
        if !(crate::value::normal_mode::retired::callbacks::cursor_down_cb)(
            *count1(cap) - 1,
            op_type(cap) == OP_NOP,
        ) {
            clearopbeep(oap(cap));
            return;
        }

        let line = (crate::value::normal_mode::retired::get_cursor_line_ptr)().cast::<u8>();
        let cur = cursor();

        // In Visual mode we may end up after the line.
        if (*cur).col > 0 && *line.add((*cur).col as usize) == 0 {
            (*cur).col -= 1;
        }

        // Decrease the cursor column until it's on a non-blank.
        while (*cur).col > 0 && matches!(*line.add((*cur).col as usize), b' ' | b'\t') {
            (*cur).col -= 1;
        }
        set_curswant_later(true);
        adjust_for_sel(cap);
    }
}
export!(reovim_nv_g_underscore_cmd,nv_g_underscore_cmd,(cap:*mut c_void) -> ());

// More indexes into the host key table.
const K_IGNORE: usize = 16;
const K_INS: usize = 17;
const K_KINS: usize = 18;

fn pos_before(a: Pos, b: Pos) -> bool {
    (a.line, a.col, a.extra) < (b.line, b.col, b.extra)
}

/// Handle word motion commands "e", "E", "w" and "W".
/// cap->arg is true for "E" and "W".
unsafe fn nv_wordcmd(cap: *mut c_void) {
    unsafe {
        let mut flag = false;
        let startpos = *cursor();

        // Set inclusive for the "E" and "e" command.
        let c = *cmdchar(cap);
        let mut word_end = c == i32::from(b'e') || c == i32::from(b'E');
        set_inclusive(cap, word_end);

        // "cw" and "cW" are a special case.
        if !word_end && op_type(cap) == OP_CHANGE {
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
                    set_inclusive(cap, true);
                    word_end = true;
                }
                flag = true;
            }
        }

        set_motion(cap, MT_CHAR_WISE);
        set_curswant_later(true);
        let moved = if word_end {
            crate::value::normal_mode::retired::callbacks::word_end(
                *count1(cap),
                *arg(cap) != 0,
                flag,
            )
        } else {
            crate::value::normal_mode::retired::callbacks::word_forward(
                *count1(cap),
                *arg(cap) != 0,
                op_type(cap) != OP_NOP,
            )
        };

        // Don't leave the cursor on the NUL past the end of line. Unless we
        // didn't move it forward.
        if pos_before(startpos, *cursor()) {
            adjust_cursor(oap(cap));
        }

        if !moved && op_type(cap) == OP_NOP {
            clearopbeep(oap(cap));
        } else {
            adjust_for_sel(cap);
            if fold_open_wanted(cap, FDO_HOR) {
                crate::value::normal_mode::retired::foldOpenCursor();
            }
        }
    }
}
export!(reovim_nv_wordcmd,nv_wordcmd,(cap:*mut c_void) -> ());

/// "o" and "O" in Visual mode: swap corners of the selection.
unsafe fn v_swap_corners(c: i32) {
    unsafe {
        let v = host::visual();
        let curswant = field::<i32>(*host::current_win(), 148_usize);
        if c == i32::from(b'O') && reovim_base::editor_globals::visual_mode() == CTRL_V {
            let mut old_cursor = *cursor();
            let (mut left, mut right) = (0, 0);
            crate::value::normal_mode::retired::callbacks::vcols(
                &mut old_cursor,
                v,
                &mut left,
                &mut right,
            );
            (*cursor()).line = (*v).line;
            crate::value::normal_mode::retired::callbacks::col_advance(left);
            *v = *cursor();

            (*cursor()).line = old_cursor.line;
            *curswant = right;
            // 'selection "exclusive" and cursor at right-bottom corner: move it
            // right one column
            if old_cursor.line >= (*v).line && **host::selection() == b'e' {
                *curswant += 1;
            }
            crate::value::normal_mode::retired::callbacks::col_advance(*curswant);
            if (*cursor()).col == old_cursor.col
                && (!crate::value::normal_mode::retired::callbacks::virtual_is_active()
                    || (*cursor()).extra == old_cursor.extra)
            {
                (*cursor()).line = (*v).line;
                if old_cursor.line <= (*v).line && **host::selection() == b'e' {
                    right += 1;
                }
                crate::value::normal_mode::retired::callbacks::col_advance(right);
                *v = *cursor();

                (*cursor()).line = old_cursor.line;
                crate::value::normal_mode::retired::callbacks::col_advance(left);
                *curswant = left;
            }
        } else {
            let old_cursor = *cursor();
            *cursor() = *v;
            *v = old_cursor;
            set_curswant_later(true);
        }
    }
}
export!(reovim_v_swap_corners,v_swap_corners,(cmdchar:i32) -> ());

/// Handle "~" command: swap case of characters.
unsafe fn n_swapchar(cap: *mut c_void) {
    unsafe {
        let mut did_change = false;

        if checkclearopq(oap(cap)) {
            return;
        }

        if crate::value::normal_mode::retired::callbacks::line_empty((*cursor()).line)
            && !crate::value::normal_mode::retired::callbacks::whichwrap_has(i32::from(b'~'))
        {
            clearopbeep(oap(cap));
            return;
        }

        prep_redo_cmd(cap);

        if !crate::value::normal_mode::retired::callbacks::save_cursor() {
            return;
        }

        let startpos = *cursor();
        let mut n = *count1(cap);
        while n > 0 {
            did_change |= crate::value::normal_mode::retired::swapchar(op_type(cap), cursor());
            crate::value::normal_mode::retired::inc_cursor();
            if crate::value::normal_mode::retired::gchar_cursor() == 0 {
                if crate::value::normal_mode::retired::callbacks::whichwrap_has(i32::from(b'~'))
                    && (*cursor()).line < line_count()
                {
                    (*cursor()).line += 1;
                    (*cursor()).col = 0;
                    if n > 1 {
                        if !crate::value::normal_mode::retired::callbacks::save_sub(
                            (*cursor()).line,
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
        set_curswant_later(true);
        if did_change {
            crate::value::normal_mode::retired::callbacks::lines_changed(
                startpos.line,
                startpos.col,
                (*cursor()).line + 1,
            );
            *field::<Pos>(*host::current_buf(), 7704_usize) = startpos;
            let end = field::<Pos>(*host::current_buf(), 7728_usize);
            *end = *cursor();
            if (*end).col > 0 {
                (*end).col -= 1;
            }
        }
    }
}
export!(reovim_n_swapchar,n_swapchar,(cap:*mut c_void) -> ());

/// ESC in Normal mode: beep, but don't flush buffers.
/// Don't even beep if we are canceling a command.
unsafe fn nv_esc(cap: *mut c_void) {
    unsafe {
        let o = oap(cap);
        let no_reason = load::<i32>(o, 0_usize) == OP_NOP
            && (*cmd_ptr(cap)).operator_count == 0
            && count0(cap) == 0
            && load::<i32>(o, 4_usize) == 0;

        if *arg(cap) != 0 {
            // true for CTRL-C
            if reovim_base::editor_globals::restart_edit() == 0
                && reovim_base::editor_globals::cmdwin_type() == 0
                && !*host::visual_active()
                && no_reason
            {
                crate::value::normal_mode::retired::callbacks::exit_hint();
            }

            if reovim_base::editor_globals::restart_edit() != 0 {
                reovim_base::editor_globals::set_redraw_mode(true); // remove "-- (insert) --"
            }
            reovim_base::editor_globals::set_restart_edit(0);

            if reovim_base::editor_globals::cmdwin_type() != 0 {
                reovim_base::editor_globals::set_cmdwin_result(*host::keys().add(K_IGNORE));
                *host::got_int() = false; // don't stop executing autocommands et al.
                return;
            }
        } else if reovim_base::editor_globals::cmdwin_type() != 0
            && crate::value::normal_mode::retired::callbacks::ex_normal_typebuf_empty()
        {
            // When :normal runs out of characters while in the command line window
            // vgetorpeek() will repeatedly return ESC.  Exit the cmdline window to
            // break the loop.
            reovim_base::editor_globals::set_cmdwin_result(*host::keys().add(K_IGNORE));
            return;
        }

        if *host::visual_active() {
            end_visual_mode(); // stop Visual
            crate::value::normal_mode::retired::callbacks::check_col(); // make sure cursor is not beyond EOL
            set_curswant_later(true);
            crate::value::normal_mode::retired::callbacks::redraw_inverted();
        } else if no_reason {
            crate::value::normal_mode::retired::callbacks::beep_esc();
        }
        clearop(oap(cap));
    }
}
export!(reovim_nv_esc,nv_esc,(cap:*mut c_void) -> ());

/// Handle "A", "a", "I", "i" and <Insert> commands.
unsafe fn nv_edit(cap: *mut c_void) {
    unsafe {
        let c = cmdchar(cap);
        // <Insert> is equal to "i"
        if *c == *host::keys().add(K_INS) || *c == *host::keys().add(K_KINS) {
            *c = i32::from(b'i');
        }

        if *host::visual_active() && (*c == i32::from(b'A') || *c == i32::from(b'I')) {
            // in Visual mode "A" and "I" are an operator
            v_visop(cap);
        } else if (*c == i32::from(b'a') || *c == i32::from(b'i'))
            && (op_type(cap) != OP_NOP || *host::visual_active())
        {
            // in Visual mode and after an operator "a" and "i" are for text objects
            visual_commands::nv_object(cap.cast());
        } else if !crate::value::normal_mode::retired::callbacks::can_insert() {
            crate::value::normal_mode::retired::callbacks::emsg_modifiable();
            clearop(oap(cap));
        } else if !checkclearopq(oap(cap)) {
            let c = *cmdchar(cap);
            if c == i32::from(b'A') {
                // "A"ppend after the line
                set_cursor_for_append_to_line();
            } else if c == i32::from(b'I') {
                // "I"nsert before the first non-blank
                crate::value::normal_mode::retired::beginline(BL_WHITE);
            } else if c == i32::from(b'a') {
                // "a"ppend is like "i"nsert on the next character.
                // increment coladd when in virtual space, increment the
                // column otherwise, also to append after an unprintable char
                if crate::value::normal_mode::retired::callbacks::virtual_is_active()
                    && ((*cursor()).extra > 0
                        || *crate::value::normal_mode::retired::get_cursor_pos_ptr() == 0
                        || i32::from(*crate::value::normal_mode::retired::get_cursor_pos_ptr())
                            == TAB)
                {
                    (*cursor()).extra += 1;
                } else if *crate::value::normal_mode::retired::get_cursor_pos_ptr() != 0 {
                    crate::value::normal_mode::retired::inc_cursor();
                }
            }

            if (*cursor()).extra != 0 && *cmdchar(cap) != i32::from(b'A') {
                let save_state = *host::state();
                // Pretend Insert mode here to allow the cursor on the
                // character past the end of the line
                *host::state() = MODE_INSERT;
                crate::value::normal_mode::retired::callbacks::coladvance_viscol();
                *host::state() = save_state;
            }

            invoke_edit(cap, 0, *cmdchar(cap), 0);
        }
    }
}
export!(reovim_nv_edit,nv_edit,(cap:*mut c_void) -> ());

/// Start Visual mode "c".
/// Should set VIsual_select before calling this.
unsafe fn n_start_visual_mode(c: i32) {
    unsafe {
        reovim_base::editor_globals::set_visual_mode(c);
        *host::visual_active() = true;
        reovim_base::editor_globals::set_visual_reselect(1);
        // Corner case: the 0 position in a tab may change when going into
        // virtualedit.  Recalculate curwin->w_cursor to avoid bad highlighting.
        if c == CTRL_V
            && crate::value::normal_mode::retired::callbacks::ve_block()
            && crate::value::normal_mode::retired::gchar_cursor() == TAB
        {
            crate::value::normal_mode::retired::callbacks::coladvance_virtcol();
        }
        *host::visual() = *cursor();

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
unsafe fn nv_gv_cmd(cap: *mut c_void) {
    unsafe {
        let buf = *host::current_buf();
        let start = field::<Pos>(buf, 1424_usize);
        let end = field::<Pos>(buf, 1436_usize);
        let mode = field::<i32>(buf, 1448_usize);
        let saved_curswant = field::<i32>(buf, 1452_usize);
        let curswant = field::<i32>(*host::current_win(), 148_usize);
        if (*start).line == 0 || (*start).line > line_count() || (*end).line == 0 {
            (crate::value::normal_mode::retired::beep_flush)();
            return;
        }

        let tpos;
        // set w_cursor to the start of the Visual area, tpos to the end
        if *host::visual_active() {
            {
                let old = reovim_base::editor_globals::visual_mode();
                reovim_base::editor_globals::set_visual_mode(*mode);
                *mode = old;
            }
            *field::<i32>(buf, 1456_usize) = *mode;
            ptr::swap(curswant, saved_curswant);

            tpos = *end;
            *end = *cursor();
            *cursor() = *start;
            *start = *host::visual();
        } else {
            reovim_base::editor_globals::set_visual_mode(*mode);
            *curswant = *saved_curswant;
            tpos = *end;
            *cursor() = *start;
        }

        *host::visual_active() = true;
        reovim_base::editor_globals::set_visual_reselect(1);

        // Set Visual to the start and w_cursor to the end of the Visual
        // area.  Make sure they are on an existing character.
        crate::value::normal_mode::retired::callbacks::check_cursor_cb();
        *host::visual() = *cursor();
        *cursor() = tpos;
        crate::value::normal_mode::retired::callbacks::check_cursor_cb();
        crate::value::normal_mode::retired::callbacks::topline();

        // When called from normal "g" command: start Select mode when
        // 'selectmode' contains "cmd".  When called for K_SELECT, always
        // start Select mode.
        if *arg(cap) != 0 {
            *host::visual_select() = true;
            reovim_base::editor_globals::set_visual_select_reg(0);
        } else {
            may_start_select(i32::from(b'c'));
        }
        crate::value::normal_mode::retired::setmouse();
        crate::value::normal_mode::retired::callbacks::redraw_inverted();
        crate::value::normal_mode::retired::callbacks::show_mode();
    }
}
export!(reovim_nv_gv_cmd,nv_gv_cmd,(cap:*mut c_void) -> ());

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn op_pending_and_vcount_calculations() {
        let idle = OpPendingSnapshot {
            has_oap: true,
            finish_op: false,
            start_line: 0,
            start_col: 0,
            op_type: OP_NOP,
            regname: 0,
        };
        assert!(!is_op_pending(idle));
        assert!(is_op_pending(OpPendingSnapshot {
            has_oap: false,
            ..idle
        }));
        assert!(is_op_pending(OpPendingSnapshot {
            op_type: OP_DELETE,
            ..idle
        }));
        assert!(is_op_pending(OpPendingSnapshot {
            regname: i32::from(b'a'),
            ..idle
        }));

        assert_eq!(compute_vcount(0, 0), (0, 1));
        assert_eq!(compute_vcount(3, 0), (3, 3));
        assert_eq!(compute_vcount(0, 4), (4, 4));
        assert_eq!(compute_vcount(3, 4), (12, 12));
    }

    #[test]
    fn unshift_key_and_visual_and_optrans_translations() {
        let pairs = [-10, -1, -20, -2, -30, -3];
        assert_eq!(unshift_key_from_pairs(-20, &pairs), -2);
        assert_eq!(unshift_key_from_pairs(b'x' as i32, &pairs), b'x' as i32);

        assert_eq!(
            translate_visual_operator(i32::from(b'D'), i32::from(b'v')),
            VisualOpTranslation {
                operator: i32::from(b'd'),
                force_linewise: true,
                set_curswant_maxcol: false,
            }
        );
        assert_eq!(
            translate_visual_operator(i32::from(b'D'), CTRL_V),
            VisualOpTranslation {
                operator: i32::from(b'd'),
                force_linewise: false,
                set_curswant_maxcol: true,
            }
        );
        assert_eq!(
            translate_visual_operator(i32::from(b'x'), i32::from(b'v')),
            VisualOpTranslation {
                operator: i32::from(b'd'),
                force_linewise: false,
                set_curswant_maxcol: false,
            }
        );

        assert_eq!(translate_optrans_cmd(b'x'), c"dl");
        assert_eq!(translate_optrans_cmd(b'D'), c"d$");
        assert_eq!(translate_optrans_cmd(b'Y'), c"yy");
        assert_eq!(translate_optrans_cmd(b'&'), c":s\r");
    }

    #[test]
    fn pos_eq_and_pos_before_ordering() {
        let a = Pos {
            line: 2,
            col: 5,
            extra: 0,
        };
        let b = Pos {
            line: 2,
            col: 5,
            extra: 1,
        };
        let c = Pos {
            line: 3,
            col: 0,
            extra: 0,
        };
        assert!(pos_eq(a, a));
        assert!(!pos_eq(a, b));
        assert!(pos_before(a, b));
        assert!(pos_before(b, c));
        assert!(!pos_before(c, a));
    }

    #[test]
    fn addsub_page_and_undo_dispatch_classifiers() {
        assert_eq!(
            classify_addsub_action(true, false, OP_NOP, CTRL_A),
            AddSubAction::ClearOpBeep
        );
        assert_eq!(
            classify_addsub_action(false, false, OP_NOP, CTRL_A),
            AddSubAction::Execute { op: OP_NR_ADD }
        );
        assert_eq!(
            classify_addsub_action(false, false, OP_NOP, 24),
            AddSubAction::Execute { op: OP_NR_SUB }
        );
        assert_eq!(
            classify_addsub_action(false, true, OP_NOP, CTRL_A),
            AddSubAction::VisualOperator
        );
        assert_eq!(
            classify_addsub_action(false, false, OP_DELETE, CTRL_A),
            AddSubAction::ClearOp
        );

        assert_eq!(
            classify_page_command(MOD_MASK_CTRL, BACKWARD, 0, 2),
            PageCommand::GotoTabpage(-2)
        );
        assert_eq!(
            classify_page_command(MOD_MASK_CTRL, FORWARD, 3, 3),
            PageCommand::GotoTabpage(3)
        );
        assert_eq!(
            classify_page_command(0, FORWARD, 0, 1),
            PageCommand::PageScroll {
                dir: FORWARD,
                count: 1
            }
        );

        assert_eq!(
            classify_undo_action(OP_LOWER, false),
            UndoAction::LowercaseOperator
        );
        assert_eq!(
            classify_undo_action(OP_NOP, true),
            UndoAction::LowercaseOperator
        );
        assert_eq!(classify_undo_action(OP_NOP, false), UndoAction::Undo);
    }

    #[test]
    fn clear_op_fields_resets_pending_operator_state() {
        let mut op = crate::cursor::mouse::control::empty_operator_arguments();
        op.operation = OP_DELETE;
        op.register = i32::from(b'a');
        op.force = 2;
        op.use_register_one = true;
        op.inclusive = true;
        clear_op_fields(&mut op);
        assert_eq!(op.operation, OP_NOP);
        assert_eq!(op.register, 0);
        assert_eq!(op.force, 0);
        assert!(!op.use_register_one);
        assert!(op.inclusive);
    }
}
