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
const _: () = assert!(offset_of!(OperatorArguments, previous_operator_count) == 72);
const _: () = assert!(offset_of!(OperatorArguments, previous_count) == 76);

/// Pure Safe Rust reset of the pending-operator fields on `OperatorArguments`.
fn clear_op_fields(op: &mut OperatorArguments) {
    op.operation = OP_NOP;
    op.register = 0;
    op.force = 0;
    op.use_register_one = false;
}

fn visual_active() -> bool {
    retired::callbacks::visual_active()
}

fn set_visual_active(active: bool) {
    retired::callbacks::write_global(&crate::startup::globals_retired::VIsual_active, active);
}

fn visual_select() -> bool {
    retired::callbacks::read_global::<bool, _>(&crate::startup::globals_retired::VIsual_select)
}

fn set_visual_select(select: bool) {
    retired::callbacks::write_global(&crate::startup::globals_retired::VIsual_select, select);
}

fn visual_pos() -> Pos {
    retired::callbacks::visual_pos()
}

fn set_visual_pos(pos: Pos) {
    retired::callbacks::write_global(&crate::startup::globals_retired::VIsual, pos);
}

fn selection_first_byte() -> Option<u8> {
    retired::callbacks::with_option_bytes(&crate::startup::globals_retired::p_sel, |b| {
        b.first().copied()
    })
}

fn got_int_active() -> bool {
    retired::callbacks::read_global::<bool, _>(&crate::startup::globals_retired::got_int)
}

fn clear_got_int() {
    retired::callbacks::write_global(&crate::startup::globals_retired::got_int, false);
}

fn finish_op_active() -> bool {
    retired::callbacks::read_global::<bool, _>(&crate::startup::globals_retired::finish_op)
}

fn swap_editor_state(new_state: i32) -> i32 {
    retired::callbacks::swap_global(&crate::startup::globals_retired::State, new_state)
}

/// Unwind-safe RAII guard that temporarily sets editor `State` to `MODE_INSERT`.
struct InsertStateGuard(i32);

impl InsertStateGuard {
    fn enter() -> Self {
        Self(swap_editor_state(MODE_INSERT))
    }
}

impl Drop for InsertStateGuard {
    fn drop(&mut self) {
        let _ = swap_editor_state(self.0);
    }
}

fn keys_table() -> &'static [i32; 21] {
    // SAFETY: `host::keys()` points to the static 21-element `KEYS` table.
    unsafe { &*host::keys().cast::<[i32; 21]>() }
}

fn fdo_ids_table() -> &'static [i32; 5] {
    // SAFETY: `host::fdo_ids()` points to the static 5-element `FDO_IDS` table.
    unsafe { &*host::fdo_ids().cast::<[i32; 5]>() }
}

#[inline]
fn with_operator<R>(cap: &Command, f: impl FnOnce(&OperatorArguments) -> R) -> R {
    // SAFETY: Caller passes a valid `Command` (`cmdarg_T`) with a live non-null `operator`.
    let op = unsafe { &*cap.operator };
    f(op)
}

#[inline]
fn with_operator_mut<R>(cap: &mut Command, f: impl FnOnce(&mut OperatorArguments) -> R) -> R {
    // SAFETY: Caller passes a valid `Command` (`cmdarg_T`) with a live non-null `operator`.
    let op = unsafe { &mut *cap.operator };
    f(op)
}

#[inline]
fn clear_cap_op(cap: &mut Command) {
    with_operator_mut(cap, clearop);
}

#[inline]
fn clear_cap_op_beep(cap: &mut Command) {
    with_operator_mut(cap, clearopbeep);
}

#[inline]
fn check_clear_cap_op(cap: &mut Command) -> bool {
    with_operator_mut(cap, checkclearop)
}

#[inline]
fn check_clear_cap_opq(cap: &mut Command) -> bool {
    with_operator_mut(cap, checkclearopq)
}

pub(crate) const RIGHT_RELEASE: usize = -13565isize as usize;
pub(crate) const LEFT_MOUSE: usize = -11517isize as usize;
pub(crate) const ZERO_KEY: usize = -22783isize as usize;
pub(crate) const KEYPAD_ENTER: usize = -16715isize as usize;
pub(crate) const KEYPAD_HOME: usize = -12619isize as usize;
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
pub fn reovim_clearop(oap: &mut OperatorArguments) {
    clear_op_fields(oap);
    reovim_base::editor_globals::set_motion_force(0);
}
use reovim_clearop as clearop;

/// Clear the pending operator and beep.
pub fn reovim_clearopbeep(oap: &mut OperatorArguments) {
    clearop(oap);
    (crate::value::normal_mode::retired::beep_flush)();
}
use reovim_clearopbeep as clearopbeep;

/// Check for operator active and clear it.
///
/// Beep and return true if an operator was active.
pub fn reovim_checkclearop(oap: &mut OperatorArguments) -> bool {
    if oap.operation == OP_NOP {
        return false;
    }
    clearopbeep(oap);
    true
}
use reovim_checkclearop as checkclearop;

/// Check for operator or Visual active.  Clear active operator.
///
/// Beep and return true if an operator or Visual was active.
pub fn reovim_checkclearopq(oap: &mut OperatorArguments) -> bool {
    if oap.operation == OP_NOP && !visual_active() {
        return false;
    }
    clearopbeep(oap);
    true
}
use reovim_checkclearopq as checkclearopq;

/// Prepare for redo of a normal command.
#[allow(clippy::too_many_arguments)]
pub fn reovim_prep_redo(
    regname: i32,
    num: i32,
    cmd1: i32,
    cmd2: i32,
    cmd3: i32,
    cmd4: i32,
    cmd5: i32,
) {
    crate::value::normal_mode::retired::entry_prep_redo_num2(
        regname, num, cmd1, cmd2, 0, cmd3, cmd4, cmd5,
    )
}
use reovim_prep_redo as prep_redo;

/// Used for CTRL-Q and CTRL-S to avoid problems with terminals that use
/// xon/xoff.
pub fn reovim_nv_ignore(cap: &mut Command) {
    cap.result |= CA_COMMAND_BUSY; // don't call edit() now
}
use reovim_nv_ignore as nv_ignore;

/// Command character doesn't exist.
pub fn reovim_nv_error(cap: &mut Command) {
    clear_cap_op_beep(cap);
}
use reovim_nv_error as nv_error;

/// Prepare for redo of any command with extra count after "cmd2".
#[allow(clippy::too_many_arguments)]
pub fn reovim_prep_redo_num2(
    regname: i32,
    num1: i32,
    cmd1: i32,
    cmd2: i32,
    num2: i32,
    cmd3: i32,
    cmd4: i32,
    cmd5: i32,
) {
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
use reovim_prep_redo_num2 as prep_redo_num2;

/// Reset VIsual_active and VIsual_reselect.
#[allow(non_snake_case)]
pub fn reovim_reset_VIsual_and_resel() {
    if visual_active() {
        end_visual_mode();
        retired::callbacks::redraw_inverted(); // delete the inversion later
    }
    reovim_base::editor_globals::set_visual_reselect(0);
}
use reovim_reset_VIsual_and_resel as reset_visual_and_resel;

/// Reset VIsual_active and VIsual_reselect if it's set.
#[allow(non_snake_case)]
pub fn reovim_reset_VIsual() {
    if visual_active() {
        end_visual_mode();
        retired::callbacks::redraw_inverted(); // delete the inversion later
        reovim_base::editor_globals::set_visual_reselect(0);
    }
}
use reovim_reset_VIsual as reset_visual;

/// Backup the cursor (or VIsual) for an exclusive selection, see unadjust_for_sel().
///
/// @return  true when backed up to the previous line.
pub fn reovim_unadjust_for_sel_inner(pp: &mut Pos) -> bool {
    reovim_base::editor_globals::set_visual_select_exclu_adj(0);

    if pp.extra > 0 {
        pp.extra -= 1;
    } else if pp.col > 0 {
        pp.col -= 1;
        retired::callbacks::adjust_pos(pp);
        if retired::callbacks::virtual_is_active() {
            // Put the cursor on the last cell of the character.
            pp.extra = retired::callbacks::char_cells_minus_one(pp);
        }
    } else if pp.line > 1 {
        pp.line -= 1;
        // SAFETY: Single-threaded editor runtime; `pp.line` is a valid 1-based line number.
        pp.col = unsafe { retired::callbacks::line_len(pp.line) };
        return true;
    }
    false
}
use reovim_unadjust_for_sel_inner as unadjust_for_sel_inner;

/// Exclude last character at end of Visual area for 'selection' == "exclusive".
/// Should check VIsual_mode before calling this.
///
/// @return  true when backed up to the previous line.
pub fn reovim_unadjust_for_sel() -> bool {
    if selection_first_byte() != Some(b'e') {
        return false;
    }
    let cur = cursor_pos();
    let mut vis = visual_pos();
    let key = |p: Pos| (p.line, p.col, p.extra);
    if key(vis) == key(cur) {
        return false;
    }
    if key(vis) < key(cur) {
        with_cursor_mut(unadjust_for_sel_inner)
    } else {
        let backed = unadjust_for_sel_inner(&mut vis);
        set_visual_pos(vis);
        backed
    }
}
use reovim_unadjust_for_sel as unadjust_for_sel;

/// Include the character under the cursor for an exclusive Visual selection.
pub fn reovim_adjust_for_sel(cap: &mut Command) {
    let cur = cursor_pos();
    let vis = visual_pos();
    let inclusive = with_operator(cap, |o| o.inclusive);
    if visual_active()
        && inclusive
        && selection_first_byte() == Some(b'e')
        && crate::cursor::reovim_gchar_cursor() != 0
        && pos_before(vis, cur)
    {
        crate::cursor::reovim_inc_cursor();
        set_inclusive(cap, false);
        reovim_base::editor_globals::set_visual_select_exclu_adj(1);
    }
}
use reovim_adjust_for_sel as adjust_for_sel;

/// Start Select mode, if "c" is in 'selectmode' and not in a mapping or menu.
pub fn reovim_may_start_select(c: i32) {
    let select = (c == i32::from(b'o')
        || (retired::callbacks::stuff_is_empty() && retired::callbacks::typed()))
        && retired::callbacks::selectmode_has(c);
    set_visual_select(select);
}
use reovim_may_start_select as may_start_select;

/// Start selection for Shift-movement keys.
pub fn reovim_start_selection() {
    // if 'selectmode' contains "key", start Select mode
    may_start_select(i32::from(b'k'));
    retired::callbacks::start_visual(i32::from(b'v'));
}
use reovim_start_selection as start_selection;

/// Clear the command line or the pending-command display after a mode ends.
pub fn reovim_may_clear_cmdline() {
    if reovim_base::editor_globals::mode_displayed() {
        // unshow visual mode later
        reovim_base::editor_globals::set_clear_cmdline(true);
    } else {
        showcmd::clear_showcmd();
    }
}
use reovim_may_clear_cmdline as may_clear_cmdline;

/// End Visual mode.
/// This function should ALWAYS be called to end Visual mode, except from
/// do_pending_operator().
pub fn reovim_end_visual_mode() {
    reovim_base::editor_globals::set_visual_select_exclu_adj(0);
    set_visual_active(false);
    // mouse state and the saved Visual area for "gv"
    retired::callbacks::end_visual_save();
    if !retired::callbacks::virtual_is_active() {
        with_cursor_mut(|c| c.extra = 0);
    }

    may_clear_cmdline();

    retired::adjust_cursor_eol();
    crate::input::state::reovim_may_trigger_modechanged();
}
use reovim_end_visual_mode as end_visual_mode;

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
pub fn reovim_op_pending() -> bool {
    let cur = with_normal_runtime(|s| s.current_oap);
    let finish_op = finish_op_active();
    // SAFETY: `cur` is either null or points to a live `OperatorArguments` on the main thread.
    let oap = unsafe { cur.cast::<OperatorArguments>().as_ref() };
    let snapshot = match oap {
        None => OpPendingSnapshot {
            has_oap: false,
            finish_op,
            start_line: 0,
            start_col: 0,
            op_type: OP_NOP,
            regname: 0,
        },
        Some(op) => OpPendingSnapshot {
            has_oap: true,
            finish_op,
            start_line: op.previous_operator_count,
            start_col: op.previous_count,
            op_type: op.operation,
            regname: op.register,
        },
    };
    is_op_pending(snapshot)
}
use reovim_op_pending as op_pending;

/// Set v:count and v:count1 according to "cap".
/// Set v:prevcount only when "set_prevcount" is true.
fn set_vcount_ca(cap: &Command, set_prevcount: &mut bool) {
    let (count, count1) = compute_vcount(cap.count, cap.operator_count);
    // SAFETY: Single-threaded editor runtime; `set_vcount` updates v:count/v:count1/v:prevcount.
    unsafe {
        retired::set_vcount(count, count1, *set_prevcount);
    }
    *set_prevcount = false; // only set v:prevcount once
}

/// Undo the Visual mode change made by an uppercase Visual operator.
pub fn reovim_restore_visual_mode() {
    let orig = with_normal_runtime(|s| core::mem::replace(&mut s.visual_mode_orig, 0));
    if orig != 0 {
        const BUF_VISUAL_MODE: reovim_state::typed_refs::FieldOffset<
            reovim_state::typed_refs::BufferTag,
            i32,
        > = reovim_state::typed_refs::FieldOffset::new(1448);
        retired::callbacks::with_curbuf_mut(|b| b.write(BUF_VISUAL_MODE, orig));
    }
}
use reovim_restore_visual_mode as restore_visual_mode;

/// Prepare for redo of a normal command.
fn prep_redo_cmd(cap: &mut Command) {
    let reg = with_operator(cap, |o| o.register);
    prep_redo(reg, cap.count, 0, cap.character, 0, 0, 0);
    if cap.composing_length > 0 {
        if let Ok(cstr) = core::ffi::CStr::from_bytes_until_nul(&cap.composing) {
            // SAFETY: `cstr` is a valid NUL-terminated slice within `cap.composing`.
            unsafe {
                retired::AppendToRedobuff(cstr.as_ptr().cast());
            }
        }
    } else {
        retired::AppendCharToRedobuff(cap.next);
    }
}

/// Remove the shift modifier from a special key.
pub fn reovim_unshift_special(cap: &mut Command) {
    let pairs = &keys_table()[K_S_RIGHT..K_S_RIGHT + 12];
    cap.character = unshift_key_from_pairs(cap.character, pairs);
    let mut mask = reovim_base::editor_globals::mod_mask();
    cap.character = crate::keycodes::simplify_key_safe(cap.character, &mut mask);
    reovim_base::editor_globals::set_mod_mask(mask);
}
use reovim_unshift_special as unshift_special;

/// CTRL-W: Window commands
/// Nothing to do.
pub fn reovim_nv_nop(_cap: &mut Command) {}
use reovim_nv_nop as nv_nop;

/// <Help> and <F1> commands.
pub fn reovim_nv_help(cap: &mut Command) {
    if !check_clear_cap_opq(cap) {
        retired::callbacks::help();
    }
}
use reovim_nv_help as nv_help;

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
pub fn reovim_nv_addsub(cap: &mut Command) {
    match classify_addsub_action(
        retired::callbacks::prompt_not_editable(),
        visual_active(),
        op_type(cap),
        cap.character,
    ) {
        AddSubAction::ClearOpBeep => clear_cap_op_beep(cap),
        AddSubAction::Execute { op } => {
            prep_redo_cmd(cap);
            let count_one = cap.count_one;
            let g_arg = cap.argument != 0;
            with_operator_mut(cap, |o| {
                o.operation = op;
                // SAFETY: `o` is a live `OperatorArguments` (`oparg_T`) for the duration of `op_addsub`.
                unsafe {
                    retired::op_addsub((o as *mut OperatorArguments).cast(), count_one, g_arg);
                }
                o.operation = OP_NOP;
            });
        }
        AddSubAction::VisualOperator => {
            nv_operator(cap);
        }
        AddSubAction::ClearOp => clear_cap_op(cap),
    }
}
use reovim_nv_addsub as nv_addsub;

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
pub fn reovim_nv_page(cap: &mut Command) {
    if check_clear_cap_op(cap) {
        return;
    }

    match classify_page_command(
        reovim_base::editor_globals::mod_mask(),
        cap.argument,
        cap.count,
        cap.count_one,
    ) {
        PageCommand::GotoTabpage(tab) => {
            // SAFETY: Single-threaded editor runtime; tabpage list and window state are live.
            unsafe {
                retired::goto_tabpage(tab);
            }
        }
        PageCommand::PageScroll { dir, count } => {
            retired::callbacks::page_scroll(dir, count);
        }
    }
}
use reovim_nv_page as nv_page;

/// CTRL-E and CTRL-Y: scroll a line up or down.
/// cap->arg must be true for CTRL-E.
pub fn reovim_nv_scroll_line(cap: &mut Command) {
    if !check_clear_cap_op(cap) {
        retired::scroll_redraw(cap.argument, cap.count_one);
    }
}
use reovim_nv_scroll_line as nv_scroll_line;

/// "Q" command.
pub fn reovim_nv_regreplay(cap: &mut Command) {
    if check_clear_cap_op(cap) {
        return;
    }

    loop {
        let more = cap.count_one != 0;
        cap.count_one -= 1;
        if !more || got_int_active() {
            break;
        }
        if !retired::callbacks::exec_recorded() {
            clear_cap_op_beep(cap);
            break;
        }
        retired::line_breakcheck();
    }
}
use reovim_nv_regreplay as nv_regreplay;

/// Handle CTRL-G command.
pub fn reovim_nv_ctrlg(cap: &mut Command) {
    if visual_active() {
        // toggle Selection/Visual mode
        set_visual_select(!visual_select());
        crate::input::state::reovim_may_trigger_modechanged();
        retired::callbacks::show_mode();
    } else if !check_clear_cap_op(cap) {
        // print full name if count given or :cd used
        retired::callbacks::file_info(cap.count);
    }
}
use reovim_nv_ctrlg as nv_ctrlg;

/// Handle CTRL-H <Backspace> command.
pub fn reovim_nv_ctrlh(cap: &mut Command) {
    if visual_active() && visual_select() {
        cap.character = i32::from(b'x'); // BS key behaves like 'x' in Select mode
        v_visop(cap);
    } else {
        nv_left(cap);
    }
}
use reovim_nv_ctrlh as nv_ctrlh;

/// CTRL-L: clear screen and redraw.
pub fn reovim_nv_clear(cap: &mut Command) {
    if check_clear_cap_op(cap) {
        return;
    }
    // Clear all syntax states to force resyncing.
    retired::callbacks::clear_syntax_and_redraw();
}
use reovim_nv_clear as nv_clear;

/// CTRL-O: In Select mode: switch to Visual mode for one command.
/// Otherwise: Go to older pcmark.
pub fn reovim_nv_ctrlo(cap: &mut Command) {
    if visual_active() && visual_select() {
        set_visual_select(false);
        crate::input::state::reovim_may_trigger_modechanged();
        retired::callbacks::show_mode();
        reovim_base::editor_globals::set_restart_visual_select(2); // restart Select mode later
    } else {
        cap.count_one = -cap.count_one;
        nv_pcmark(cap);
    }
}
use reovim_nv_ctrlo as nv_ctrlo;

/// CTRL-^ command, short for ":e #".  Works even when the alternate buffer is
/// not named.
pub fn reovim_nv_hat(cap: &mut Command) {
    if !check_clear_cap_opq(cap) {
        retired::callbacks::edit_alternate(cap.count);
    }
}
use reovim_nv_hat as nv_hat;

/// CTRL-T: backwards in tag stack
pub fn reovim_nv_tagpop(cap: &mut Command) {
    if !check_clear_cap_opq(cap) {
        retired::callbacks::tag_pop(cap.count_one);
    }
}
use reovim_nv_tagpop as nv_tagpop;

/// Cursor up commands.
/// cap->arg is true for "-": Move cursor to first non-blank.
pub fn reovim_nv_up(cap: &mut Command) {
    if reovim_base::editor_globals::mod_mask() & MOD_MASK_SHIFT != 0 {
        // <S-Up> is page up
        cap.argument = BACKWARD;
        nv_page(cap);
        return;
    }

    set_motion(cap, MT_LINE_WISE);
    let upd_topline = op_type(cap) == OP_NOP;
    if !(retired::callbacks::cursor_up_cb)(cap.count_one, upd_topline) {
        clear_cap_op_beep(cap);
    } else if cap.argument != 0 {
        retired::callbacks::beginline_white_fix();
    }
}
use reovim_nv_up as nv_up;

/// Implementation of '$', End and kEnd keys.
pub fn reovim_nv_end(cap: &mut Command) {
    if cap.argument != 0 || reovim_base::editor_globals::mod_mask() & MOD_MASK_CTRL != 0 {
        // CTRL-END = goto last line
        cap.argument = 1;
        crate::value::normal_mode::retired::nv_goto(cap);
        cap.count_one = 1; // to end of current line
    }
    crate::value::normal_mode::retired::nv_dollar(cap);
}
use reovim_nv_end as nv_end;

/// Handle "m" mark command.
pub fn reovim_nv_mark(cap: &mut Command) {
    if check_clear_cap_op(cap) {
        return;
    }

    if !retired::callbacks::set_mark(cap.next) {
        clear_cap_op_beep(cap);
    }
}
use reovim_nv_mark as nv_mark;

/// "{" and "}" commands.
/// cmd->arg is BACKWARD for "{" and FORWARD for "}".
pub fn reovim_nv_findpar(cap: &mut Command) {
    set_curswant_later(true);
    let arg = cap.argument;
    let count_one = cap.count_one;
    let found = with_operator_mut(cap, |o| {
        o.motion = MT_CHAR_WISE;
        o.inclusive = false;
        o.use_register_one = true;
        retired::callbacks::find_par(&mut o.inclusive, arg, count_one)
    });
    if !found {
        clear_cap_op_beep(cap);
        return;
    }
    with_cursor_mut(|c| c.extra = 0);
    if retired::callbacks::fdo_block_typed() && op_type(cap) == OP_NOP {
        retired::foldOpenCursor();
    }
}
use reovim_nv_findpar as nv_findpar;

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
pub fn reovim_nv_undo(cap: &mut Command) {
    match classify_undo_action(op_type(cap), visual_active()) {
        UndoAction::LowercaseOperator => {
            // translate "<Visual>u" to "<Visual>gu" and "guu" to "gugu"
            cap.character = i32::from(b'g');
            cap.next = i32::from(b'u');
            nv_operator(cap);
        }
        UndoAction::Undo => nv_kundo(cap),
    }
}
use reovim_nv_undo as nv_undo;

/// <Undo> command.
pub fn reovim_nv_kundo(cap: &mut Command) {
    if check_clear_cap_opq(cap) {
        return;
    }

    // SAFETY: Single-threaded editor runtime; undo state and `curbuf` are live.
    unsafe {
        retired::u_undo(cap.count_one);
    }
    set_curswant_later(true);
}
use reovim_nv_kundo as nv_kundo;

#[inline]
fn with_mark_mut<R>(
    raw: *mut c_void,
    f: impl FnOnce(Option<&mut crate::value::marks::Mark>) -> R,
) -> R {
    // SAFETY: `raw` is either null or a valid `Mark` pointer on the main editor thread.
    let mark = unsafe { raw.cast::<crate::value::marks::Mark>().as_mut() };
    f(mark)
}

fn nv_mark_move_to_opt(
    cap: &mut Command,
    flags: i32,
    fm: Option<&mut crate::value::marks::Mark>,
) -> i32 {
    let res = match fm {
        Some(mark) => retired::callbacks::mark_move(mark, flags),
        None => {
            // SAFETY: Null mark pointer explicitly handled by `reovim_mark_move_to`.
            unsafe { crate::value::marks::reovim_mark_move_to(ptr::null_mut(), flags) }
        }
    };
    if res & MARK_MOVE_FAILED != 0 {
        clear_cap_op(cap);
    }
    let is_backtick = cap.character == i32::from(b'`');
    with_operator_mut(cap, |o| {
        o.motion = if flags & MARK_BEGIN_LINE != 0 {
            MT_LINE_WISE
        } else {
            MT_CHAR_WISE
        };
        if is_backtick {
            o.use_register_one = true;
        }
        o.inclusive = false; // ignored if not kMTCharWise
    });
    set_curswant_later(true);
    res
}

/// Move the cursor to the mark position
///
/// Wrapper to mark_move_to() that also handles normal mode command arguments.
/// # Safety
/// Raw pointer arguments satisfy the normal-mode C ABI contract.
pub unsafe fn reovim_nv_mark_move_to(cap: &mut Command, flags: i32, fm: *mut c_void) -> i32 {
    // SAFETY: Caller guarantees `fm` is either null or a valid mutable `Mark`.
    let mark = unsafe { fm.cast::<crate::value::marks::Mark>().as_mut() };
    nv_mark_move_to_opt(cap, flags, mark)
}
use reovim_nv_mark_move_to as nv_mark_move_to;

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
pub fn reovim_v_visop(cap: &mut Command) {
    let plan = translate_visual_operator(cap.character, reovim_base::editor_globals::visual_mode());
    if plan.force_linewise {
        with_normal_runtime(|s| s.visual_mode_orig = reovim_base::editor_globals::visual_mode());
        reovim_base::editor_globals::set_visual_mode(i32::from(b'V'));
    } else if plan.set_curswant_maxcol {
        set_curswant(MAXCOL);
    }
    cap.character = plan.operator;
    nv_operator(cap);
}
use reovim_v_visop as v_visop;

/// "s" and "S" commands.
pub fn reovim_nv_subst(cap: &mut Command) {
    if retired::callbacks::prompt_not_editable() {
        clear_cap_op_beep(cap);
        return;
    }
    if visual_active() {
        // "vs" and "vS" are the same as "vc"
        if cap.character == i32::from(b'S') {
            with_normal_runtime(|s| {
                s.visual_mode_orig = reovim_base::editor_globals::visual_mode()
            });
            reovim_base::editor_globals::set_visual_mode(i32::from(b'V'));
        }
        cap.character = i32::from(b'c');
        nv_operator(cap);
    } else {
        nv_optrans(cap);
    }
}
use reovim_nv_subst as nv_subst;

/// Abbreviated commands.
pub fn reovim_nv_abbrev(cap: &mut Command) {
    let keys = keys_table();
    if cap.character == keys[K_DEL] || cap.character == keys[K_KDEL] {
        cap.character = i32::from(b'x'); // DEL key behaves like 'x'
    }

    // in Visual mode these commands are operators
    if visual_active() {
        v_visop(cap);
    } else {
        nv_optrans(cap);
    }
}
use reovim_nv_abbrev as nv_abbrev;

/// Map an abbreviated Normal-mode command byte (`x X D C s S Y &`) to its expanded sequence.
fn translate_optrans_cmd(cmd: u8) -> &'static core::ffi::CStr {
    const AR: [&core::ffi::CStr; 8] = [c"dl", c"dh", c"d$", c"c$", c"cl", c"cc", c"yy", c":s\r"];
    const STR: &[u8] = b"xXDCsSY&";
    let at = STR.iter().position(|&t| t == cmd).unwrap_or(0);
    AR[at]
}

/// Translate a command into another command.
pub fn reovim_nv_optrans(cap: &mut Command) {
    if !check_clear_cap_opq(cap) {
        if cap.count != 0 {
            retired::stuffnumReadbuff(cap.count);
        }
        let seq = translate_optrans_cmd(cap.character as u8);
        // SAFETY: `seq` is a static NUL-terminated C string.
        unsafe {
            retired::stuffReadbuff(seq.as_ptr().cast());
        }
    }
    cap.operator_count = 0;
}
use reovim_nv_optrans as nv_optrans;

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

fn cursor() -> *mut Pos {
    // SAFETY: Single-threaded editor runtime; `curwin` is a live initialized window.
    unsafe {
        reovim_state::typed_refs::WindowRef::from_raw_unchecked(*host::current_win())
            .field(reovim_state::typed_refs::win::CURSOR)
            .cast::<Pos>()
    }
}
fn cursor_pos() -> Pos {
    retired::callbacks::cursor_pos()
}
fn with_cursor_mut<R>(f: impl FnOnce(&mut Pos) -> R) -> R {
    retired::callbacks::with_curwin_mut(|w| {
        let mut pos = w.read(reovim_state::typed_refs::win::CURSOR);
        let res = f(&mut pos);
        w.write(reovim_state::typed_refs::win::CURSOR, pos);
        res
    })
}
fn set_cursor_pos(pos: Pos) {
    retired::callbacks::with_curwin_mut(|w| {
        w.write(reovim_state::typed_refs::win::CURSOR, pos);
    });
}
fn curswant() -> i32 {
    retired::callbacks::with_curwin_mut(|w| w.read(reovim_state::typed_refs::win::CURSWANT))
}
fn set_curswant(col: i32) {
    retired::callbacks::with_curwin_mut(|w| {
        w.write(reovim_state::typed_refs::win::CURSWANT, col);
    });
}
fn pos_eq(a: Pos, b: Pos) -> bool {
    a.line == b.line && a.col == b.col && a.extra == b.extra
}
fn op_type(cap: &Command) -> i32 {
    with_operator(cap, |o| o.operation)
}
fn set_motion(cap: &mut Command, motion_type: i32) {
    with_operator_mut(cap, |o| o.motion = motion_type);
}
fn set_inclusive(cap: &mut Command, inclusive: bool) {
    with_operator_mut(cap, |o| o.inclusive = inclusive);
}
fn set_use_reg1(cap: &mut Command) {
    with_operator_mut(cap, |o| o.use_register_one = true);
}
fn set_curswant_later(on: bool) {
    retired::callbacks::with_curwin_mut(|w| {
        w.write(reovim_state::typed_refs::win::SET_CURSWANT, i32::from(on));
    });
}
fn line_count() -> i32 {
    retired::callbacks::with_curbuf_mut(|b| b.as_ref().line_count())
}
/// 'foldopen' contains the flag, the key was typed and no operator is pending.
fn fold_open_wanted(cap: &Command, flag: usize) -> bool {
    fdo_ids_table()
        .get(flag)
        .is_some_and(|&id| retired::callbacks::fdo_has(id))
        && retired::callbacks::key_typed()
        && op_type(cap) == OP_NOP
}

/// Pure Safe Rust target line computation for `{cnt}%`, rounding up and avoiding 32-bit overflow.
const fn percent_target_line(total_lines: i32, percent: i32) -> i32 {
    let target = if total_lines >= 21_474_836 {
        (total_lines + 99) / 100 * percent
    } else {
        (total_lines * percent + 99) / 100
    };
    if target < 1 {
        1
    } else if target > total_lines {
        total_lines
    } else {
        target
    }
}

/// Pure Safe Rust trailing-blank column backup for `g_` (`trim` past end-of-line NUL and blanks).
fn trim_trailing_blank_col(line: &[u8], mut col: i32) -> i32 {
    if col <= 0 {
        return col;
    }
    if (col as usize) >= line.len() {
        col = line.len().saturating_sub(1) as i32;
    }
    while col > 0 && matches!(line.get(col as usize), Some(b' ' | b'\t')) {
        col -= 1;
    }
    col
}

/// Byte length of the character at the cursor, or `None` when on the trailing NUL.
fn cursor_char_len() -> Option<i32> {
    let cp = crate::cursor::reovim_get_cursor_pos_ptr();
    // SAFETY: `reovim_get_cursor_pos_ptr` returns a valid NUL-terminated cursor pointer.
    let cstr = unsafe { core::ffi::CStr::from_ptr(cp.cast()) };
    (!cstr.is_empty()).then(|| retired::callbacks::char_len(cstr))
}

/// Cursor down commands.
/// cap->arg is true for CR and "+": Move cursor to first non-blank.
pub fn reovim_nv_down(cap: &mut Command) {
    if reovim_base::editor_globals::mod_mask() & MOD_MASK_SHIFT != 0 {
        // <S-Down> is page down
        cap.argument = FORWARD;
        nv_page(cap);
    } else if retired::callbacks::buf_quickfix() && cap.character == CAR {
        // Quickfix window only: view the result under the cursor.
        retired::callbacks::view_result();
    } else {
        // In the cmdline window and prompt buffer <CR> executes the command.
        if reovim_base::editor_globals::cmdwin_type() != 0 && cap.character == CAR {
            reovim_base::editor_globals::set_cmdwin_result(CAR);
        } else if retired::callbacks::buf_prompt()
            && cap.character == CAR
            && cursor_pos().line == line_count()
        {
            // In a prompt buffer a <CR> in the last line invokes the callback.
            retired::prompt_invoke_callback();
            if reovim_base::editor_globals::restart_edit() == 0 {
                reovim_base::editor_globals::set_restart_edit(i32::from(b'a'));
            }
        } else {
            set_motion(cap, MT_LINE_WISE);
            let upd_topline = op_type(cap) == OP_NOP;
            if !(retired::callbacks::cursor_down_cb)(cap.count_one, upd_topline) {
                clear_cap_op_beep(cap);
            } else if cap.argument != 0 {
                crate::input::edit::motion::reovim_beginline(BL_WHITE | BL_FIX);
            }
        }
    }
}
use reovim_nv_down as nv_down;

/// Implementation of '$', End and kEnd keys: move to the end of the line.
pub fn reovim_nv_dollar(cap: &mut Command) {
    set_motion(cap, MT_CHAR_WISE);
    set_inclusive(cap, true);
    // In virtual mode when off the edge of a line and an operator
    // is pending (whew!) keep the cursor where it is.
    // Otherwise, send it to the end of the line.
    if !retired::callbacks::virtual_is_active()
        || crate::cursor::reovim_gchar_cursor() != 0
        || op_type(cap) == OP_NOP
    {
        set_curswant(MAXCOL); // so we stay at the end
    }
    let upd_topline = op_type(cap) == OP_NOP;
    if !(retired::callbacks::cursor_down_cb)(cap.count_one - 1, upd_topline) {
        clear_cap_op_beep(cap);
    } else if fold_open_wanted(cap, FDO_HOR) {
        retired::foldOpenCursor();
    }
}
use reovim_nv_dollar as nv_dollar;

/// Search commands "/" and "?".
/// If cap->arg is true don't set PC mark.
pub fn reovim_nv_search(cap: &mut Command) {
    let save_cursor = cursor_pos();

    if cap.character == i32::from(b'?') && op_type(cap) == OP_ROT13 {
        // Translate "g??" to "g?g?"
        cap.character = i32::from(b'g');
        cap.next = i32::from(b'?');
        nv_operator(cap);
        return;
    }

    // When using 'incsearch' the cursor may be moved to set a different search
    // start position.
    let buf = retired::callbacks::get_cmdline(cap.character, cap.count_one);
    cap.search = buf.cast();

    if buf.is_null() {
        clear_cap_op(cap);
        return;
    }

    // SAFETY: `get_cmdline` returned a non-null NUL-terminated C string buffer.
    let pat = unsafe { core::ffi::CStr::from_ptr(buf).to_bytes() };
    let moved = !pos_eq(save_cursor, cursor_pos());
    let opt = if cap.argument != 0 || moved {
        0
    } else {
        SEARCH_MARK
    };
    let dir = cap.character;
    normal_search_slice(cap, dir, pat, opt, None);
}
use reovim_nv_search as nv_search;

/// Handle "N" and "n" commands.
/// cap->arg is SEARCH_REV for "N", 0 for "n".
pub fn reovim_nv_next(cap: &mut Command) {
    let old = cursor_pos();
    let mut wrapped = 0;
    let opt = SEARCH_MARK | cap.argument;
    let i = normal_search_slice(cap, 0, &[], opt, Some(&mut wrapped));

    if i == 1 && wrapped == 0 && pos_eq(old, cursor_pos()) {
        // Avoid getting stuck on the current cursor position, which can happen when
        // an offset is given and the cursor is on the last char in the buffer:
        // Repeat with count + 1.
        cap.count_one += 1;
        normal_search_slice(cap, 0, &[], SEARCH_MARK | cap.argument, None);
        cap.count_one -= 1;
    }

    // Redraw the window to refresh the highlighted matches.
    if i > 0 {
        retired::callbacks::redraw_for_hlsearch();
    }
}
use reovim_nv_next as nv_next;

fn normal_search_slice(
    cap: &mut Command,
    dir: i32,
    pat: &[u8],
    opt: i32,
    wrapped: Option<&mut i32>,
) -> i32 {
    let prev_cursor = cursor_pos();

    set_motion(cap, MT_CHAR_WISE);
    set_inclusive(cap, false);
    set_use_reg1(cap);
    set_curswant_later(true);

    let count_one = cap.count_one;
    let i = with_operator_mut(cap, |o| {
        retired::callbacks::search(Some(o), dir, pat, count_one, opt, wrapped)
    });
    if i == 0 {
        clear_cap_op(cap);
    } else {
        if i == 2 {
            set_motion(cap, MT_LINE_WISE);
        }
        with_cursor_mut(|c| c.extra = 0);
        if fold_open_wanted(cap, FDO_SEARCH) {
            retired::foldOpenCursor();
        }
    }

    // Redraw the window to refresh the highlighted matches.
    if !pos_eq(cursor_pos(), prev_cursor) {
        retired::callbacks::redraw_for_hlsearch();
    }

    // "/$" will put the cursor after the end of the line, may need to
    // correct that here
    retired::callbacks::check_cursor_cb();
    i
}

/// Search for "pat" in direction "dir" ('/' or '?', 0 for repeat).
/// Uses only cap->count1 and cap->oap from "cap".
///
/// @return  0 for failure, 1 for found, 2 for found and line offset added.
/// # Safety
/// Raw pointer arguments satisfy the normal-mode C ABI contract.
pub unsafe fn reovim_normal_search(
    cap: &mut Command,
    dir: i32,
    pat: *mut c_char,
    patlen: usize,
    opt: i32,
    wrapped: *mut i32,
) -> i32 {
    // SAFETY: Caller guarantees `pat` is valid for `patlen` bytes when non-null and
    // `wrapped` is either null or a valid writable `*mut i32`.
    let (pat_slice, wrapped_ref) = unsafe {
        let pat_slice = if pat.is_null() || patlen == 0 {
            &[]
        } else {
            core::slice::from_raw_parts(pat.cast::<u8>(), patlen)
        };
        (pat_slice, wrapped.as_mut())
    };
    normal_search_slice(cap, dir, pat_slice, opt, wrapped_ref)
}
use reovim_normal_search as normal_search;

/// Character search commands.
/// cap->arg is BACKWARD for 'F' and 'T', FORWARD for 'f' and 't', true for
/// ',' and false for ';'.
/// cap->nchar is NUL for ',' and ';' (repeat the search)
pub fn reovim_nv_csearch(cap: &mut Command) {
    let mut cursor_dec = false;

    // If adjusted cursor position previously, unadjust it.
    if selection_first_byte() == Some(b'e')
        && visual_active()
        && reovim_base::editor_globals::visual_mode() == i32::from(b'v')
        && reovim_base::editor_globals::visual_select_exclu_adj() != 0
    {
        unadjust_for_sel();
        cursor_dec = true;
    }

    let c = cap.character;
    let t_cmd = c == i32::from(b't') || c == i32::from(b'T');

    set_motion(cap, MT_CHAR_WISE);
    if cap.next < 0 || !retired::callbacks::search_char(cap, t_cmd) {
        clear_cap_op_beep(cap);
        // Revert unadjust when failed.
        if cursor_dec {
            adjust_for_sel(cap);
        }
        return;
    }

    set_curswant_later(true);
    // Include a Tab for "tx" and for "dfx".
    let is_tab_virtual = crate::cursor::reovim_gchar_cursor() == TAB
        && retired::callbacks::virtual_is_active()
        && cap.argument == FORWARD
        && (t_cmd || op_type(cap) != OP_NOP);
    with_cursor_mut(|cur| {
        cur.extra = if is_tab_virtual {
            retired::callbacks::char_cells_minus_one(cur)
        } else {
            0
        };
    });
    adjust_for_sel(cap);
    if fold_open_wanted(cap, FDO_HOR) {
        retired::foldOpenCursor();
    }
}
use reovim_nv_csearch as nv_csearch;

/// Handle Normal mode "%" command.
pub fn reovim_nv_percent(cap: &mut Command) {
    let lnum = cursor_pos().line;

    set_inclusive(cap, true);
    let n = cap.count;
    if n != 0 {
        // {cnt}% : goto {cnt} percentage in file
        if n > 100 {
            clear_cap_op_beep(cap);
        } else {
            set_motion(cap, MT_LINE_WISE);
            crate::value::marks::reovim_setpcmark();
            // Round up, so 'normal 100%' always jumps at the line line.
            // Beyond 21474836 lines, (count * 100 + 99) would overflow on
            // 32bits, so use a formula with less accuracy to avoid overflows.
            let target = percent_target_line(line_count(), n);
            with_cursor_mut(|cur| cur.line = target);
            crate::input::edit::motion::reovim_beginline(BL_SOL | BL_FIX);
        }
    } else {
        // "%" : go to matching paren
        set_motion(cap, MT_CHAR_WISE);
        set_use_reg1(cap);
        let matched = with_operator_mut(cap, |o| {
            // SAFETY: `find_match` returns null or a valid `Pos` for the current match.
            unsafe { retired::callbacks::find_match(o).as_ref().copied() }
        });
        match matched {
            None => clear_cap_op_beep(cap),
            Some(pos) => {
                crate::value::marks::reovim_setpcmark();
                set_cursor_pos(Pos { extra: 0, ..pos });
                set_curswant_later(true);
                adjust_for_sel(cap);
            }
        }
    }
    if op_type(cap) == OP_NOP
        && lnum != cursor_pos().line
        && retired::callbacks::fdo_has(fdo_ids_table()[FDO_PERCENT])
        && retired::callbacks::key_typed()
    {
        retired::foldOpenCursor();
    }
}
use reovim_nv_percent as nv_percent;

/// Handle "(" and ")" commands.
/// cap->arg is BACKWARD for "(" and FORWARD for ")".
pub fn reovim_nv_brace(cap: &mut Command) {
    set_motion(cap, MT_CHAR_WISE);
    set_use_reg1(cap);
    // The motion used to be inclusive for "(", but that is not what Vi does.
    set_inclusive(cap, false);
    set_curswant_later(true);

    if !retired::callbacks::find_sent(cap.argument, cap.count_one) {
        clear_cap_op_beep(cap);
        return;
    }

    // Don't leave the cursor on the NUL past end of line. Unless we
    // didn't move it forward.
    with_operator_mut(cap, adjust_cursor);
    with_cursor_mut(|c| c.extra = 0);
    if retired::callbacks::fdo_block_typed() && op_type(cap) == OP_NOP {
        retired::foldOpenCursor();
    }
}
use reovim_nv_brace as nv_brace;

/// "R" (cap->arg is false) and "gR" (cap->arg is true).
pub fn reovim_nv_replace_mode(cap: &mut Command) {
    if visual_active() {
        // "R" is replace lines
        cap.character = i32::from(b'c');
        cap.next = 0;
        with_normal_runtime(|s| s.visual_mode_orig = reovim_base::editor_globals::visual_mode()); // remember original area for gv
        reovim_base::editor_globals::set_visual_mode(i32::from(b'V'));
        nv_operator(cap);
        return;
    }

    if check_clear_cap_opq(cap) {
        return;
    }

    if !retired::callbacks::modifiable() {
        retired::callbacks::emsg_modifiable();
    } else {
        if retired::callbacks::virtual_is_active() {
            retired::callbacks::coladvance_viscol();
        }
        invoke_edit(
            cap,
            0,
            if cap.argument != 0 {
                i32::from(b'V')
            } else {
                i32::from(b'R')
            },
            0,
        );
    }
}
use reovim_nv_replace_mode as nv_replace_mode;

/// "gr".
pub fn reovim_nv_vreplace(cap: &mut Command) {
    if visual_active() {
        cap.character = i32::from(b'r');
        cap.next = cap.extra;
        replace::nv_replace(cap); // Do same as "r" in Visual mode for now
        return;
    }

    if check_clear_cap_opq(cap) {
        return;
    }

    if !retired::callbacks::modifiable() {
        retired::callbacks::emsg_modifiable();
    } else {
        if cap.extra == CTRL_V || cap.extra == CTRL_Q {
            cap.extra = retired::callbacks::literal();
        }
        if cap.extra < i32::from(b' ') {
            // Prefix a control character with CTRL-V to avoid it being used as
            // a command.
            retired::stuffcharReadbuff(CTRL_V);
        }
        retired::stuffcharReadbuff(cap.extra);
        retired::stuffcharReadbuff(ESC);
        if retired::callbacks::virtual_is_active() {
            retired::callbacks::coladvance_viscol();
        }
        invoke_edit(cap, 1, i32::from(b'v'), 0);
    }
}
use reovim_nv_vreplace as nv_vreplace;

/// "'" and "`" commands.  Also for "g'" and "g`".
/// cap->arg is true for "'" and "g'".
pub fn reovim_nv_gomark(cap: &mut Command) {
    // flags for moving to the mark
    let mut flags = if retired::callbacks::jop_view() {
        MARK_SET_VIEW
    } else {
        0
    };

    if op_type(cap) != OP_NOP {
        // When there is a pending operator, do not restore the view as this is usually unexpected.
        flags = 0;
    }

    let old_key_typed = retired::callbacks::key_typed(); // getting file may reset it

    let name = if cap.character == i32::from(b'g') {
        flags |= MARK_NO_CONTEXT;
        cap.extra
    } else {
        flags |= MARK_CONTEXT;
        cap.next
    };
    if cap.argument != 0 {
        flags |= MARK_BEGIN_LINE;
    }
    if cap.count != 0 {
        flags |= MARK_SET_VIEW;
    }

    let fm = retired::callbacks::get_mark(name);
    let move_res = with_mark_mut(fm, |mark| nv_mark_move_to_opt(cap, flags, mark));

    // May need to clear the coladd that a mark includes.
    if !retired::callbacks::virtual_is_active() {
        with_cursor_mut(|c| c.extra = 0);
    }

    if op_type(cap) == OP_NOP
        && move_res & MARK_MOVE_SUCCESS != 0
        && (move_res & MARK_SWITCHED_BUF != 0 || move_res & MARK_CHANGED_CURSOR != 0)
        && retired::callbacks::fdo_has(fdo_ids_table()[FDO_MARK])
        && old_key_typed
    {
        retired::foldOpenCursor();
    }
}
use reovim_nv_gomark as nv_gomark;

/// Handle CTRL-O, CTRL-I, "g;", "g,", and "CTRL-Tab" commands.
/// Movement in the jumplist and changelist.
pub fn reovim_nv_pcmark(cap: &mut Command) {
    // flags for moving to the mark
    let mut flags = if retired::callbacks::jop_view() {
        MARK_SET_VIEW
    } else {
        0
    };
    let mut move_res = 0; // Result from moving to the mark
    let old_key_typed = retired::callbacks::key_typed(); // getting file may reset it.

    if check_clear_cap_opq(cap) {
        return;
    }

    if cap.character == TAB && reovim_base::editor_globals::mod_mask() == MOD_MASK_CTRL {
        if !retired::goto_tabpage_lastused() {
            clear_cap_op_beep(cap);
        }
        return;
    }

    let fm = if cap.character == i32::from(b'g') {
        retired::callbacks::changelist(cap.count_one)
    } else {
        flags |= MARK_NO_CONTEXT | MARK_JUMP_LIST;
        retired::callbacks::jumplist(cap.count_one)
    };

    if !fm.is_null() {
        // Changelist and jumplist have their own error messages. Therefore avoid
        // calling nv_mark_move_to() when not found to avoid incorrect error
        // messages.
        move_res = with_mark_mut(fm, |mark| nv_mark_move_to_opt(cap, flags, mark));
    } else if cap.character == i32::from(b'g') {
        retired::callbacks::changelist_error(cap.count_one);
    } else {
        clear_cap_op_beep(cap);
    }

    if op_type(cap) == OP_NOP
        && (move_res & MARK_SWITCHED_BUF != 0 || move_res & MARK_CHANGED_LINE != 0)
        && retired::callbacks::fdo_has(fdo_ids_table()[FDO_MARK])
        && old_key_typed
    {
        retired::foldOpenCursor();
    }
}
use reovim_nv_pcmark as nv_pcmark;

/// Handle '"' command.
pub fn reovim_nv_regname(cap: &mut Command) {
    if check_clear_cap_op(cap) {
        return;
    }
    if cap.next == i32::from(b'=') {
        cap.next = retired::get_expr_register();
    }
    let nchar = cap.next;
    if nchar != 0 && retired::valid_yank_reg(nchar, false) {
        with_operator_mut(cap, |o| o.register = nchar);
        cap.operator_count = cap.count; // remember count before '"'
        // SAFETY: Single-threaded editor runtime; `nchar` is a validated register name.
        unsafe {
            retired::set_reg_var(nchar);
        }
    } else {
        clear_cap_op_beep(cap);
    }
}
use reovim_nv_regname as nv_regname;

/// CTRL-W: Window commands
pub fn reovim_nv_window(cap: &mut Command) {
    if cap.next == i32::from(b':') {
        // "CTRL-W :" is the same as typing ":"; useful in a terminal window
        cap.character = i32::from(b':');
        cap.next = 0;
        ex_commands::nv_colon(cap);
    } else if !check_clear_cap_op(cap) {
        // SAFETY: Single-threaded editor runtime; window layout and buffer state are live.
        unsafe {
            retired::do_window(cap.next, cap.count, 0); // everything is in window.c
        }
    }
}
use reovim_nv_window as nv_window;

/// CTRL-Z: Suspend
pub fn reovim_nv_suspend(cap: &mut Command) {
    clear_cap_op(cap);
    if visual_active() {
        end_visual_mode(); // stop Visual mode
    }
    retired::callbacks::suspend();
}
use reovim_nv_suspend as nv_suspend;

/// "." command: redo last change.
pub fn reovim_nv_dot(cap: &mut Command) {
    if check_clear_cap_opq(cap) {
        return;
    }

    // If "restart_edit" is true, the last but one command is repeated
    // instead of the last command (inserting text). This is used for
    // CTRL-O <.> in insert mode.
    if !retired::callbacks::redo(
        cap.count,
        reovim_base::editor_globals::restart_edit() != 0
            && !reovim_base::editor_globals::arrow_used(),
    ) {
        clear_cap_op_beep(cap);
    }
}
use reovim_nv_dot as nv_dot;

/// CTRL-R: undo undo or specify register in select mode
pub fn reovim_nv_redo_or_register(cap: &mut Command) {
    if visual_select() && visual_active() {
        // Get register name
        retired::callbacks::read_select_register();
        return;
    }

    if check_clear_cap_opq(cap) {
        return;
    }

    // SAFETY: Single-threaded editor runtime; undo/redo state and `curbuf` are live.
    unsafe {
        retired::u_redo(cap.count_one);
    }
    set_curswant_later(true);
}
use reovim_nv_redo_or_register as nv_redo_or_register;

/// Handle "U" command.
pub fn reovim_nv_undo_line(cap: &mut Command) {
    // In Visual mode and typing "gUU" triggers an operator
    if op_type(cap) == OP_UPPER || visual_active() {
        // translate "gUU" to "gUgU"
        cap.character = i32::from(b'g');
        cap.next = i32::from(b'U');
        nv_operator(cap);
        return;
    }

    if check_clear_cap_opq(cap) {
        return;
    }

    // SAFETY: Single-threaded editor runtime; undo state and `curbuf` are live.
    unsafe {
        retired::u_undoline();
    }
    set_curswant_later(true);
}
use reovim_nv_undo_line as nv_undo_line;

/// '~' command: If tilde is not an operator and Visual is off: swap case of a
/// single character.
pub fn reovim_nv_tilde(cap: &mut Command) {
    if !retired::callbacks::tildeop() && !visual_active() && op_type(cap) != OP_TILDE {
        if retired::callbacks::prompt_not_editable() {
            clear_cap_op_beep(cap);
            return;
        }
        n_swapchar(cap);
    } else {
        nv_operator(cap);
    }
}
use reovim_nv_tilde as nv_tilde;

/// Handle an operator command.
/// The actual work is done by do_pending_operator().
pub fn reovim_nv_operator(cap: &mut Command) {
    let op = retired::get_op_type(cap.character, cap.next);

    if retired::callbacks::buf_prompt()
        && retired::callbacks::is_change(op)
        && !crate::input::edit::reovim_prompt_curpos_editable()
    {
        clear_cap_op_beep(cap);
        return;
    }

    if op == op_type(cap) {
        // double operator works on lines
        nv_lineop(cap);
    } else if !check_clear_cap_op(cap) {
        let pos = cursor_pos();
        with_operator_mut(cap, |o| {
            o.start = pos;
            o.operation = op;
        });
        set_op_var(op);
    }
}
use reovim_nv_operator as nv_operator;

/// Set v:operator to the characters for "optype".
pub fn reovim_set_op_var(optype: i32) {
    if optype == OP_NOP {
        retired::callbacks::set_op_string(None);
    } else {
        let opchars = [
            retired::get_op_char(optype) as u8,
            retired::get_extra_op_char(optype) as u8,
        ];
        retired::callbacks::set_op_string(Some(&opchars));
    }
}
use reovim_set_op_var as set_op_var;

/// Handle linewise operator "dd", "yy", etc.
///
/// "_" is is a strange motion besides the others, where the cursor line is
/// always included in the operator.
pub fn reovim_nv_lineop(cap: &mut Command) {
    set_motion(cap, MT_LINE_WISE);
    let upd_topline = op_type(cap) == OP_NOP;
    if !(retired::callbacks::cursor_down_cb)(cap.count_one - 1, upd_topline) {
        clear_cap_op_beep(cap);
        return;
    }
    let (operation, force) = with_operator(cap, |o| (o.operation, o.force));
    if (operation == OP_DELETE && force != i32::from(b'v') && force != CTRL_V)
        || operation == OP_LSHIFT
        || operation == OP_RSHIFT
    {
        // only with linewise motions
        crate::input::edit::motion::reovim_beginline(BL_SOL | BL_FIX);
    } else if operation != OP_YANK {
        // 'Y' does not move cursor
        crate::input::edit::motion::reovim_beginline(BL_WHITE | BL_FIX);
    }
}
use reovim_nv_lineop as nv_lineop;

/// <Home> command.
pub fn reovim_nv_home(cap: &mut Command) {
    // CTRL-HOME is like "gg"
    if reovim_base::editor_globals::mod_mask() & MOD_MASK_CTRL != 0 {
        nv_goto(cap);
    } else {
        cap.count = 1;
        nv_pipe(cap);
    }
    // Don't move cursor past eol (only necessary in a one-character line).
    reovim_base::editor_globals::set_ins_at_eol(false);
}
use reovim_nv_home as nv_home;

/// "|" command.
pub fn reovim_nv_pipe(cap: &mut Command) {
    set_motion(cap, MT_CHAR_WISE);
    set_inclusive(cap, false);
    crate::input::edit::motion::reovim_beginline(0);
    if cap.count > 0 {
        retired::callbacks::col_advance(cap.count - 1);
        set_curswant(cap.count - 1);
    } else {
        set_curswant(0);
    }
    // keep curswant at the column where we wanted to go, not where
    // we ended; differs if line is too short
    set_curswant_later(false);
}
use reovim_nv_pipe as nv_pipe;

/// Handle back-word command "b" and "B".
/// cap->arg is 1 for "B"
pub fn reovim_nv_bck_word(cap: &mut Command) {
    set_motion(cap, MT_CHAR_WISE);
    set_inclusive(cap, false);
    set_curswant_later(true);
    if !retired::callbacks::back_word(cap.count_one, cap.argument != 0) {
        clear_cap_op_beep(cap);
    } else if fold_open_wanted(cap, FDO_HOR) {
        retired::foldOpenCursor();
    }
}
use reovim_nv_bck_word as nv_bck_word;

/// Used after a movement command: If the cursor ends up on the NUL after the
/// end of the line, may move it back to the last character and make the motion
/// inclusive.
fn adjust_cursor(o: &mut OperatorArguments) {
    // The cursor cannot remain on the NUL when:
    // - the column is > 0
    // - not in Visual mode or 'selection' is "o"
    // - 'virtualedit' is not "all" and not "onemore".
    if cursor_pos().col > 0
        && crate::cursor::reovim_gchar_cursor() == 0
        && (!visual_active() || selection_first_byte() == Some(b'o'))
        && !retired::callbacks::virtual_is_active()
        && !retired::callbacks::ve_onemore()
    {
        with_cursor_mut(|c| c.col -= 1);
        // prevent cursor from moving on the trail byte
        // SAFETY: Single-threaded editor runtime; `curwin` and `curbuf` are live.
        unsafe {
            retired::mb_adjust_cursor();
        }
        o.inclusive = true;
    }
}

/// "0" and "^" commands.
/// cap->arg is the argument for beginline().
pub fn reovim_nv_beginline(cap: &mut Command) {
    set_motion(cap, MT_CHAR_WISE);
    set_inclusive(cap, false);
    crate::input::edit::motion::reovim_beginline(cap.argument);
    if fold_open_wanted(cap, FDO_HOR) {
        retired::foldOpenCursor();
    }
    // Don't move cursor past eol (only necessary in a one-character line).
    reovim_base::editor_globals::set_ins_at_eol(false);
}
use reovim_nv_beginline as nv_beginline;

/// CTRL-G in Visual mode: toggle Select; "gh"-like <Select> key.
pub fn reovim_nv_select(cap: &mut Command) {
    if visual_active() {
        set_visual_select(true);
        reovim_base::editor_globals::set_visual_select_reg(0);
    } else if reovim_base::editor_globals::visual_reselect() != 0 {
        cap.next = i32::from(b'v'); // fake "gv" command
        cap.argument = 1;
        prefixes::nv_g_cmd(cap);
    }
}
use reovim_nv_select as nv_select;

/// "G", "gg", CTRL-END, CTRL-HOME.
/// cap->arg is true for "G".
pub fn reovim_nv_goto(cap: &mut Command) {
    let total = line_count();
    let mut lnum = if cap.argument != 0 { total } else { 1 };

    set_motion(cap, MT_LINE_WISE);
    crate::value::marks::reovim_setpcmark();

    // When a count is given, use it instead of the default lnum
    if cap.count != 0 {
        lnum = cap.count;
    }
    lnum = lnum.max(1).min(total);
    with_cursor_mut(|c| c.line = lnum);
    crate::input::edit::motion::reovim_beginline(BL_SOL | BL_FIX);
    if fold_open_wanted(cap, FDO_JUMP) {
        retired::foldOpenCursor();
    }
}
use reovim_nv_goto as nv_goto;

/// CTRL-\ in Normal mode.
pub fn reovim_nv_normal(cap: &mut Command) {
    let nchar = cap.next;
    if nchar == CTRL_N || nchar == CTRL_G {
        clear_cap_op(cap);
        if reovim_base::editor_globals::restart_edit() != 0
            && reovim_base::editor_globals::mode_displayed()
        {
            reovim_base::editor_globals::set_clear_cmdline(true); // unshow mode later
        }
        reovim_base::editor_globals::set_restart_edit(0);
        if reovim_base::editor_globals::cmdwin_type() != 0 {
            reovim_base::editor_globals::set_cmdwin_result(CTRL_C);
        }
        if visual_active() {
            end_visual_mode(); // stop Visual
            retired::callbacks::redraw_inverted();
        }
    } else {
        clear_cap_op_beep(cap);
    }
}
use reovim_nv_normal as nv_normal;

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
fn oneright() -> bool {
    crate::input::edit::motion::reovim_oneright() != 0
}

/// Cursor left commands.
///
/// @return  true when operator end should not be adjusted.
pub fn reovim_nv_left(cap: &mut Command) {
    if reovim_base::editor_globals::mod_mask() & (MOD_MASK_SHIFT | MOD_MASK_CTRL) != 0 {
        // <C-Left> and <S-Left> move a word or WORD left
        if reovim_base::editor_globals::mod_mask() & MOD_MASK_CTRL != 0 {
            cap.argument = 1;
        }
        nv_bck_word(cap);
        return;
    }

    set_motion(cap, MT_CHAR_WISE);
    set_inclusive(cap, false);
    let mut n = cap.count_one;
    let keys = keys_table();
    while n > 0 {
        if crate::input::edit::motion::reovim_oneleft() == 0 {
            // <BS> and <Del> wrap to previous line if 'whichwrap' has 'b'.
            //                 'h' wraps to previous line if 'whichwrap' has 'h'.
            //         CURS_LEFT wraps to previous line if 'whichwrap' has '<'.
            let c = cap.character;
            if (((c == keys[K_BS] || c == CTRL_H)
                && retired::callbacks::whichwrap_has(i32::from(b'b')))
                || (c == i32::from(b'h') && retired::callbacks::whichwrap_has(i32::from(b'h')))
                || (c == keys[K_LEFT] && retired::callbacks::whichwrap_has(i32::from(b'<'))))
                && cursor_pos().line > 1
            {
                let line = with_cursor_mut(|cur| {
                    cur.line -= 1;
                    cur.line
                });
                retired::callbacks::col_advance(MAXCOL);
                set_curswant_later(true);

                // When the NL before the first char has to be deleted we
                // put the cursor on the NUL after the previous line.
                // This is a very special case, be careful!
                // Don't adjust op_end now, otherwise it won't work.
                let op = op_type(cap);
                if (op == OP_DELETE || op == OP_CHANGE) && !retired::callbacks::line_empty(line) {
                    if let Some(len) = cursor_char_len() {
                        with_cursor_mut(|cur| cur.col += len);
                    }
                    cap.result |= CA_NO_ADJ_OP_END;
                }
                n -= 1;
                continue;
            } else if op_type(cap) == OP_NOP && n == cap.count_one {
                // Only beep and flush if not moved at all.
                retired::beep_flush();
            }
            break;
        }
        n -= 1;
    }
    if n != cap.count_one && fold_open_wanted(cap, FDO_HOR) {
        retired::foldOpenCursor();
    }
}
use reovim_nv_left as nv_left;

/// Cursor right commands.
pub fn reovim_nv_right(cap: &mut Command) {
    if reovim_base::editor_globals::mod_mask() & (MOD_MASK_SHIFT | MOD_MASK_CTRL) != 0 {
        // <C-Right> and <S-Right> move a word or WORD right
        if reovim_base::editor_globals::mod_mask() & MOD_MASK_CTRL != 0 {
            cap.argument = 1;
        }
        nv_wordcmd(cap);
        return;
    }

    set_motion(cap, MT_CHAR_WISE);
    set_inclusive(cap, false);
    let mut past_line = visual_active() && selection_first_byte() != Some(b'o');

    // In virtual edit mode, there's no such thing as "past_line", as lines
    // are (theoretically) infinitely long.
    if retired::callbacks::virtual_is_active() {
        past_line = false;
    }

    let mut n = cap.count_one;
    let keys = keys_table();
    while n > 0 {
        if (!past_line && !oneright()) || (past_line && crate::cursor::reovim_gchar_cursor() == 0) {
            //    <Space> wraps to next line if 'whichwrap' has 's'.
            //        'l' wraps to next line if 'whichwrap' has 'l'.
            // CURS_RIGHT wraps to next line if 'whichwrap' has '>'.
            let c = cap.character;
            let cur_line = cursor_pos().line;
            if ((c == i32::from(b' ') && retired::callbacks::whichwrap_has(i32::from(b's')))
                || (c == i32::from(b'l') && retired::callbacks::whichwrap_has(i32::from(b'l')))
                || (c == keys[K_RIGHT] && retired::callbacks::whichwrap_has(i32::from(b'>'))))
                && cur_line < line_count()
            {
                // When deleting we also count the NL as a character.
                // Set cap->oap->inclusive when last char in the line is
                // included, move to next line after that
                let (op, inclusive) = with_operator(cap, |o| (o.operation, o.inclusive));
                if op != OP_NOP && !inclusive && !retired::callbacks::line_empty(cur_line) {
                    set_inclusive(cap, true);
                } else {
                    with_cursor_mut(|cur| {
                        cur.line += 1;
                        cur.col = 0;
                        cur.extra = 0;
                    });
                    set_curswant_later(true);
                    set_inclusive(cap, false);
                }
                n -= 1;
                continue;
            }
            if op_type(cap) == OP_NOP {
                // Only beep and flush if not moved at all.
                if n == cap.count_one {
                    retired::beep_flush();
                }
            } else if !retired::callbacks::line_empty(cur_line) {
                set_inclusive(cap, true);
            }
            break;
        } else if past_line {
            set_curswant_later(true);
            if retired::callbacks::virtual_is_active() {
                oneright();
            } else if let Some(len) = cursor_char_len() {
                with_cursor_mut(|cur| cur.col += len);
            }
        }
        n -= 1;
    }
    if n != cap.count_one && fold_open_wanted(cap, FDO_HOR) {
        retired::foldOpenCursor();
    }
}
use reovim_nv_right as nv_right;

/// Handle CTRL-U and CTRL-D commands.
pub fn reovim_nv_halfpage(cap: &mut Command) {
    if !check_clear_cap_op(cap) {
        retired::callbacks::halfpage(
            if cap.character == CTRL_D {
                FORWARD
            } else {
                BACKWARD
            },
            cap.count,
        );
    }
}
use reovim_nv_halfpage as nv_halfpage;

/// Handle "J" or "gJ" command.
pub fn reovim_nv_join(cap: &mut Command) {
    if visual_active() {
        // join the visual lines
        nv_operator(cap);
        return;
    }

    if check_clear_cap_op(cap) {
        return;
    }

    cap.count = cap.count.max(2); // default for join is two lines!
    let cur_line = cursor_pos().line;
    let total = line_count();
    if cur_line + cap.count - 1 > total {
        // can't join when on the last line
        if cap.count <= 2 {
            clear_cap_op_beep(cap);
            return;
        }
        cap.count = total - cur_line + 1;
    }

    let nchar = cap.next;
    let reg = with_operator(cap, |o| o.register);
    prep_redo(reg, cap.count, 0, cap.character, 0, 0, nchar);
    retired::callbacks::join(cap.count as usize, nchar == 0);
}
use reovim_nv_join as nv_join;

/// "P", "gP", "p" and "gp" commands.
pub fn reovim_nv_put(cap: &mut Command) {
    visual_commands::nv_put_opt(cap, false);
}
use reovim_nv_put as nv_put;

/// "o" and "O" commands.
pub fn reovim_nv_open(cap: &mut Command) {
    // "do" is ":diffget"
    if op_type(cap) == OP_DELETE && cap.character == i32::from(b'o') {
        clear_cap_op(cap);
        // SAFETY: Single-threaded editor runtime; diff and window state are live.
        unsafe {
            retired::nv_diffgetput(false, cap.operator_count as usize);
        }
    } else if visual_active() {
        // switch start and end of visual/
        v_swap_corners(cap.character);
    } else if retired::callbacks::prompt_before_start() {
        clear_cap_op_beep(cap);
    } else {
        n_opencmd(cap);
    }
}
use reovim_nv_open as nv_open;

/// Handle an arbitrary event in normal mode
pub fn reovim_nv_paste(cap: &mut Command) {
    retired::paste_repeat(cap.count_one)
}
use reovim_nv_paste as nv_paste;

/// "@" command.
pub fn reovim_nv_at(cap: &mut Command) {
    if check_clear_cap_op(cap) {
        return;
    }
    if cap.next == i32::from(b'=') && retired::get_expr_register() == 0 {
        return;
    }
    loop {
        let more = cap.count_one != 0;
        cap.count_one -= 1;
        if !more || got_int_active() {
            break;
        }
        if !retired::callbacks::exec_register(cap.next) {
            clear_cap_op_beep(cap);
            break;
        }
        retired::line_breakcheck();
    }
}
use reovim_nv_at as nv_at;

/// "q" command: Start/stop recording.
/// "q:", "q/", "q?": edit command-line in command-line window.
pub fn reovim_nv_record(cap: &mut Command) {
    if op_type(cap) == OP_FORMAT {
        // "gqq" is the same as "gqgq": format line
        cap.character = i32::from(b'g');
        cap.next = i32::from(b'q');
        nv_operator(cap);
        return;
    }

    if check_clear_cap_op(cap) {
        return;
    }

    let nchar = cap.next;
    if nchar == i32::from(b':') || nchar == i32::from(b'/') || nchar == i32::from(b'?') {
        if reovim_base::editor_globals::cmdwin_type() != 0 {
            retired::callbacks::emsg_cmdwin_open();
            return;
        }
        retired::stuffcharReadbuff(nchar);
        retired::stuffcharReadbuff(keys_table()[K_CMDWIN]);
    } else if reovim_base::editor_globals::reg_executing() == 0
        && !retired::callbacks::record(nchar)
    {
        // (stop) recording into a named register, unless executing a
        // register.
        clear_cap_op_beep(cap);
    }
}
use reovim_nv_record as nv_record;

/// Handle an arbitrary event in normal mode
pub fn reovim_nv_event(cap: &mut Command) {
    // Garbage collection should have been executed before blocking for events in
    // the `input_get` in `state_enter`, but we call it now to make sure that
    // `state_handle_k_event` won't be blocked.
    reovim_base::editor_globals::set_may_garbage_collect(false);
    let may_restart = reovim_base::editor_globals::restart_edit() != 0
        || reovim_base::editor_globals::restart_visual_select() != 0;
    retired::callbacks::handle_k_event();
    if may_restart {
        // Tricky: if restart_edit was set before the handler we are in ctrl-o mode,
        // but if not, the event should be allowed to trigger :startinsert.
        cap.result |= CA_COMMAND_BUSY; // don't call edit() or restart Select now
    }
}
use reovim_nv_event as nv_event;

/// Move the cursor for the "A" command.
pub fn reovim_set_cursor_for_append_to_line() {
    set_curswant_later(true);
    if retired::callbacks::ve_all() {
        // Pretend Insert mode here to allow the cursor on the
        // character past the end of the line
        let _state_guard = InsertStateGuard::enter();
        retired::callbacks::col_advance(MAXCOL);
    } else {
        let rest = crate::cursor::reovim_get_cursor_pos_len();
        with_cursor_mut(|cur| cur.col += rest);
    }
}
use reovim_set_cursor_for_append_to_line as set_cursor_for_append_to_line;

/// Invoke edit() and take care of "restart_edit" and the return value.
pub fn reovim_invoke_edit(cap: &mut Command, repl: i32, cmd: i32, startln: i32) {
    // Complicated: When the user types "a<C-O>a" we don't want to do Insert
    // mode recursively.  But when doing "a<C-O>." or "a<C-O>rx" we do allow
    // it.
    let restart_edit_save = if repl != 0 || !retired::callbacks::stuff_is_empty() {
        reovim_base::editor_globals::restart_edit()
    } else {
        0
    };

    // Always reset "restart_edit", this is not a restarted edit.
    reovim_base::editor_globals::set_restart_edit(0);

    // Reset Changedtick_i, so that TextChangedI will only be triggered for stuff
    // from insert mode, for 'o/O' this has already been done in n_opencmd
    if cap.character != i32::from(b'O') && cap.character != i32::from(b'o') {
        retired::callbacks::save_changedtick_i();
    }
    if crate::input::edit::machine::reovim_edit(cmd, startln != 0, cap.count_one) {
        cap.result |= CA_COMMAND_BUSY;
    }

    if reovim_base::editor_globals::restart_edit() == 0 {
        reovim_base::editor_globals::set_restart_edit(restart_edit_save);
    }
}
use reovim_invoke_edit as invoke_edit;

/// Handle "o" and "O" commands.
pub fn reovim_n_opencmd(cap: &mut Command) {
    if check_clear_cap_opq(cap) {
        return;
    }

    let above = cap.character == i32::from(b'O');
    // Open above the first line of a folded sequence of lines; open below the last one
    retired::callbacks::move_to_fold_edge(above);
    // trigger TextChangedI for the 'o/O' command
    retired::callbacks::save_changedtick_i();
    let line = cursor_pos().line;
    if retired::callbacks::save(
        line - i32::from(above),
        line + i32::from(cap.character == i32::from(b'o')),
    ) && retired::callbacks::open(if cap.character == i32::from(b'O') {
        BACKWARD
    } else {
        FORWARD
    }) {
        retired::callbacks::invalidate_cursorline_row();
        invoke_edit(cap, 0, cap.character, 1);
    }
}
use reovim_n_opencmd as n_opencmd;

/// "gi": start Insert at the last position.
pub fn reovim_nv_gi_cmd(cap: &mut Command) {
    const BUF_LAST_INSERT: reovim_state::typed_refs::FieldOffset<
        reovim_state::typed_refs::BufferTag,
        Pos,
    > = reovim_state::typed_refs::FieldOffset::new(
        reovim_state::typed_refs::buf::LAST_INSERT.offset(),
    );
    let last = retired::callbacks::with_curbuf_mut(|b| b.read(BUF_LAST_INSERT));
    if last.line != 0 {
        set_cursor_pos(last);
        retired::callbacks::check_lnum();
        let len = crate::cursor::reovim_get_cursor_line_len();
        with_cursor_mut(|cur| {
            if cur.col > len {
                if retired::callbacks::virtual_is_active() {
                    cur.extra += cur.col - len;
                }
                cur.col = len;
            }
        });
    }
    cap.character = i32::from(b'i');
    nv_edit(cap);
}
use reovim_nv_gi_cmd as nv_gi_cmd;

/// "g_": to the last non-blank character in the line or <count> lines downward.
pub fn reovim_nv_g_underscore_cmd(cap: &mut Command) {
    set_motion(cap, MT_CHAR_WISE);
    set_inclusive(cap, true);
    set_curswant(MAXCOL);
    let upd_topline = op_type(cap) == OP_NOP;
    if !(retired::callbacks::cursor_down_cb)(cap.count_one - 1, upd_topline) {
        clear_cap_op_beep(cap);
        return;
    }

    let line_ptr = crate::cursor::reovim_get_cursor_line_ptr();
    // SAFETY: `reovim_get_cursor_line_ptr` returns null or a valid NUL-terminated buffer line.
    let line = unsafe {
        if line_ptr.is_null() {
            &[]
        } else {
            core::ffi::CStr::from_ptr(line_ptr.cast()).to_bytes()
        }
    };
    let new_col = trim_trailing_blank_col(line, cursor_pos().col);
    with_cursor_mut(|cur| cur.col = new_col);
    set_curswant_later(true);
    adjust_for_sel(cap);
}
use reovim_nv_g_underscore_cmd as nv_g_underscore_cmd;

// More indexes into the host key table.
const K_IGNORE: usize = 16;
const K_INS: usize = 17;
const K_KINS: usize = 18;

fn pos_before(a: Pos, b: Pos) -> bool {
    (a.line, a.col, a.extra) < (b.line, b.col, b.extra)
}

/// Handle word motion commands "e", "E", "w" and "W".
/// cap->arg is true for "E" and "W".
pub fn reovim_nv_wordcmd(cap: &mut Command) {
    let mut flag = false;
    let startpos = cursor_pos();

    // Set inclusive for the "E" and "e" command.
    let c = cap.character;
    let mut word_end = c == i32::from(b'e') || c == i32::from(b'E');
    set_inclusive(cap, word_end);

    // "cw" and "cW" are a special case.
    if !word_end && op_type(cap) == OP_CHANGE {
        let n = crate::cursor::reovim_gchar_cursor();
        if n != 0 && n != i32::from(b' ') && n != TAB {
            // This is a little strange.  To match what the real Vi does, we
            // effectively map "cw" to "ce", and "cW" to "cE", provided that we are
            // not on a space or a TAB.  This seems impolite at first, but it's
            // really more what we mean when we say "cw".
            //
            // Another strangeness: When standing on the end of a word "ce" will
            // change until the end of the next word, but "cw" will change only one
            // character!  This is done by setting "flag".
            if retired::callbacks::cpo_changew() {
                set_inclusive(cap, true);
                word_end = true;
            }
            flag = true;
        }
    }

    set_motion(cap, MT_CHAR_WISE);
    set_curswant_later(true);
    let moved = if word_end {
        retired::callbacks::word_end(cap.count_one, cap.argument != 0, flag)
    } else {
        retired::callbacks::word_forward(cap.count_one, cap.argument != 0, op_type(cap) != OP_NOP)
    };

    // Don't leave the cursor on the NUL past the end of line. Unless we
    // didn't move it forward.
    if pos_before(startpos, cursor_pos()) {
        with_operator_mut(cap, adjust_cursor);
    }

    if !moved && op_type(cap) == OP_NOP {
        clear_cap_op_beep(cap);
    } else {
        adjust_for_sel(cap);
        if fold_open_wanted(cap, FDO_HOR) {
            retired::foldOpenCursor();
        }
    }
}
use reovim_nv_wordcmd as nv_wordcmd;

/// "o" and "O" in Visual mode: swap corners of the selection.
pub fn reovim_v_swap_corners(c: i32) {
    if c == i32::from(b'O') && reovim_base::editor_globals::visual_mode() == CTRL_V {
        let mut old_cursor = cursor_pos();
        let mut vis = visual_pos();
        let (mut left, mut right) = (0, 0);
        retired::callbacks::vcols(&mut old_cursor, &mut vis, &mut left, &mut right);
        with_cursor_mut(|cur| cur.line = vis.line);
        retired::callbacks::col_advance(left);
        vis = cursor_pos();

        with_cursor_mut(|cur| cur.line = old_cursor.line);
        // 'selection "exclusive" and cursor at right-bottom corner: move it
        // right one column
        let exclusive = selection_first_byte() == Some(b'e');
        let want = if old_cursor.line >= vis.line && exclusive {
            right + 1
        } else {
            right
        };
        set_curswant(want);
        retired::callbacks::col_advance(want);
        let now = cursor_pos();
        if now.col == old_cursor.col
            && (!retired::callbacks::virtual_is_active() || now.extra == old_cursor.extra)
        {
            with_cursor_mut(|cur| cur.line = vis.line);
            if old_cursor.line <= vis.line && exclusive {
                right += 1;
            }
            retired::callbacks::col_advance(right);
            vis = cursor_pos();

            with_cursor_mut(|cur| cur.line = old_cursor.line);
            retired::callbacks::col_advance(left);
            set_curswant(left);
        }
        set_visual_pos(vis);
    } else {
        let old_cursor = cursor_pos();
        set_cursor_pos(visual_pos());
        set_visual_pos(old_cursor);
        set_curswant_later(true);
    }
}
use reovim_v_swap_corners as v_swap_corners;

/// Handle "~" command: swap case of characters.
pub fn reovim_n_swapchar(cap: &mut Command) {
    let mut did_change = false;

    if check_clear_cap_opq(cap) {
        return;
    }

    if retired::callbacks::line_empty(cursor_pos().line)
        && !retired::callbacks::whichwrap_has(i32::from(b'~'))
    {
        clear_cap_op_beep(cap);
        return;
    }

    prep_redo_cmd(cap);

    if !retired::callbacks::save_cursor() {
        return;
    }

    let startpos = cursor_pos();
    let mut n = cap.count_one;
    let op = op_type(cap);
    while n > 0 {
        let mut cur = cursor_pos();
        // SAFETY: Single-threaded editor runtime; `cur` is a live copy of the cursor position.
        did_change |= unsafe { retired::swapchar(op, &raw mut cur) };
        crate::cursor::reovim_inc_cursor();
        if crate::cursor::reovim_gchar_cursor() == 0 {
            if retired::callbacks::whichwrap_has(i32::from(b'~'))
                && cursor_pos().line < line_count()
            {
                let line = with_cursor_mut(|c| {
                    c.line += 1;
                    c.col = 0;
                    c.line
                });
                if n > 1 {
                    if !retired::callbacks::save_sub(line) {
                        break;
                    }
                    retired::callbacks::clear_line();
                }
            } else {
                break;
            }
        }
        n -= 1;
    }

    retired::callbacks::check_cursor_cb();
    set_curswant_later(true);
    if did_change {
        let mut end = cursor_pos();
        retired::callbacks::lines_changed(startpos.line, startpos.col, end.line + 1);
        if end.col > 0 {
            end.col -= 1;
        }
        const BUF_OP_START: reovim_state::typed_refs::FieldOffset<
            reovim_state::typed_refs::BufferTag,
            Pos,
        > = reovim_state::typed_refs::FieldOffset::new(7704);
        const BUF_OP_END: reovim_state::typed_refs::FieldOffset<
            reovim_state::typed_refs::BufferTag,
            Pos,
        > = reovim_state::typed_refs::FieldOffset::new(7728);
        retired::callbacks::with_curbuf_mut(|b| {
            b.write(BUF_OP_START, startpos);
            b.write(BUF_OP_END, end);
        });
    }
}
use reovim_n_swapchar as n_swapchar;

/// ESC in Normal mode: beep, but don't flush buffers.
/// Don't even beep if we are canceling a command.
pub fn reovim_nv_esc(cap: &mut Command) {
    let (operation, register) = with_operator(cap, |o| (o.operation, o.register));
    let no_reason =
        operation == OP_NOP && cap.operator_count == 0 && cap.count == 0 && register == 0;

    if cap.argument != 0 {
        // true for CTRL-C
        if reovim_base::editor_globals::restart_edit() == 0
            && reovim_base::editor_globals::cmdwin_type() == 0
            && !visual_active()
            && no_reason
        {
            retired::callbacks::exit_hint();
        }

        if reovim_base::editor_globals::restart_edit() != 0 {
            reovim_base::editor_globals::set_redraw_mode(true); // remove "-- (insert) --"
        }
        reovim_base::editor_globals::set_restart_edit(0);

        if reovim_base::editor_globals::cmdwin_type() != 0 {
            reovim_base::editor_globals::set_cmdwin_result(keys_table()[K_IGNORE]);
            clear_got_int(); // don't stop executing autocommands et al.
            return;
        }
    } else if reovim_base::editor_globals::cmdwin_type() != 0
        && retired::callbacks::ex_normal_typebuf_empty()
    {
        // When :normal runs out of characters while in the command line window
        // vgetorpeek() will repeatedly return ESC.  Exit the cmdline window to
        // break the loop.
        reovim_base::editor_globals::set_cmdwin_result(keys_table()[K_IGNORE]);
        return;
    }

    if visual_active() {
        end_visual_mode(); // stop Visual
        retired::callbacks::check_col(); // make sure cursor is not beyond EOL
        set_curswant_later(true);
        retired::callbacks::redraw_inverted();
    } else if no_reason {
        retired::callbacks::beep_esc();
    }
    clear_cap_op(cap);
}
use reovim_nv_esc as nv_esc;

/// Handle "A", "a", "I", "i" and <Insert> commands.
pub fn reovim_nv_edit(cap: &mut Command) {
    let keys = keys_table();
    // <Insert> is equal to "i"
    if cap.character == keys[K_INS] || cap.character == keys[K_KINS] {
        cap.character = i32::from(b'i');
    }

    let c = cap.character;
    if visual_active() && (c == i32::from(b'A') || c == i32::from(b'I')) {
        // in Visual mode "A" and "I" are an operator
        v_visop(cap);
    } else if (c == i32::from(b'a') || c == i32::from(b'i'))
        && (op_type(cap) != OP_NOP || visual_active())
    {
        // in Visual mode and after an operator "a" and "i" are for text objects
        visual_commands::nv_object(cap);
    } else if !retired::callbacks::can_insert() {
        retired::callbacks::emsg_modifiable();
        clear_cap_op(cap);
    } else if !check_clear_cap_opq(cap) {
        if c == i32::from(b'A') {
            // "A"ppend after the line
            set_cursor_for_append_to_line();
        } else if c == i32::from(b'I') {
            // "I"nsert before the first non-blank
            crate::input::edit::motion::reovim_beginline(BL_WHITE);
        } else if c == i32::from(b'a') {
            // "a"ppend is like "i"nsert on the next character.
            // increment coladd when in virtual space, increment the
            // column otherwise, also to append after an unprintable char
            let ch = crate::cursor::reovim_gchar_cursor();
            if retired::callbacks::virtual_is_active()
                && (cursor_pos().extra > 0 || ch == 0 || ch == TAB)
            {
                with_cursor_mut(|cur| cur.extra += 1);
            } else if ch != 0 {
                crate::cursor::reovim_inc_cursor();
            }
        }

        if cursor_pos().extra != 0 && cap.character != i32::from(b'A') {
            // Pretend Insert mode here to allow the cursor on the
            // character past the end of the line
            let _state_guard = InsertStateGuard::enter();
            retired::callbacks::coladvance_viscol();
        }

        invoke_edit(cap, 0, cap.character, 0);
    }
}
use reovim_nv_edit as nv_edit;

/// Start Visual mode "c".
/// Should set VIsual_select before calling this.
pub fn reovim_n_start_visual_mode(c: i32) {
    reovim_base::editor_globals::set_visual_mode(c);
    set_visual_active(true);
    reovim_base::editor_globals::set_visual_reselect(1);
    // Corner case: the 0 position in a tab may change when going into
    // virtualedit.  Recalculate curwin->w_cursor to avoid bad highlighting.
    if c == CTRL_V && retired::callbacks::ve_block() && crate::cursor::reovim_gchar_cursor() == TAB
    {
        retired::callbacks::coladvance_virtcol();
    }
    set_visual_pos(cursor_pos());

    retired::foldAdjustVisual();

    crate::input::state::reovim_may_trigger_modechanged();
    crate::cursor::mouse::reovim_setmouse();
    // Check for redraw after changing the state.
    // SAFETY: Single-threaded editor runtime; conceal and screen state are live.
    unsafe {
        retired::conceal_check_cursor_line();
    }

    // show visual mode later; remember where Visual started for redrawing
    retired::callbacks::visual_start_redraw();
}
use reovim_n_start_visual_mode as n_start_visual_mode;

/// "gv": Reselect the previous Visual area.  If Visual already active,
/// exchange previous and current Visual area.
pub fn reovim_nv_gv_cmd(cap: &mut Command) {
    use reovim_state::typed_refs::{BufferTag, FieldOffset, buf};
    const BUF_VISUAL: FieldOffset<BufferTag, Pos> = FieldOffset::new(buf::VISUAL.offset());
    const BUF_VISUAL_END: FieldOffset<BufferTag, Pos> = FieldOffset::new(1436);
    const BUF_VISUAL_MODE: FieldOffset<BufferTag, i32> = FieldOffset::new(1448);
    const BUF_VISUAL_MODE_EVAL: FieldOffset<BufferTag, i32> = FieldOffset::new(1456);

    let (start, end, mode, saved_curswant) = retired::callbacks::with_curbuf_mut(|b| {
        (
            b.read(BUF_VISUAL),
            b.read(BUF_VISUAL_END),
            b.read(BUF_VISUAL_MODE),
            b.read(buf::VISUAL_CURSWANT),
        )
    });
    if start.line == 0 || start.line > line_count() || end.line == 0 {
        retired::beep_flush();
        return;
    }

    // set w_cursor to the start of the Visual area, end to the end
    if visual_active() {
        let old_mode = reovim_base::editor_globals::visual_mode();
        reovim_base::editor_globals::set_visual_mode(mode);
        let old_curswant = curswant();
        set_curswant(saved_curswant);
        let old_cursor = cursor_pos();
        set_cursor_pos(start);
        let old_visual = visual_pos();
        retired::callbacks::with_curbuf_mut(|b| {
            b.write(BUF_VISUAL_MODE, old_mode);
            b.write(BUF_VISUAL_MODE_EVAL, old_mode);
            b.write(buf::VISUAL_CURSWANT, old_curswant);
            b.write(BUF_VISUAL_END, old_cursor);
            b.write(BUF_VISUAL, old_visual);
        });
    } else {
        reovim_base::editor_globals::set_visual_mode(mode);
        set_curswant(saved_curswant);
        set_cursor_pos(start);
    }

    set_visual_active(true);
    reovim_base::editor_globals::set_visual_reselect(1);

    // Set Visual to the start and w_cursor to the end of the Visual
    // area.  Make sure they are on an existing character.
    retired::callbacks::check_cursor_cb();
    set_visual_pos(cursor_pos());
    set_cursor_pos(end);
    retired::callbacks::check_cursor_cb();
    retired::callbacks::topline();

    // When called from normal "g" command: start Select mode when
    // 'selectmode' contains "cmd".  When called for K_SELECT, always
    // start Select mode.
    if cap.argument != 0 {
        set_visual_select(true);
        reovim_base::editor_globals::set_visual_select_reg(0);
    } else {
        may_start_select(i32::from(b'c'));
    }
    crate::cursor::mouse::reovim_setmouse();
    retired::callbacks::redraw_inverted();
    retired::callbacks::show_mode();
}
use reovim_nv_gv_cmd as nv_gv_cmd;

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

    #[test]
    fn is_ident_bytes_tracks_strings_and_comments() {
        assert!(ident::is_ident_bytes(b"int foo = 1;", 4));
        assert!(!ident::is_ident_bytes(b"const char *s = \"foo\";", 17));
        assert!(ident::is_ident_bytes(
            b"const char *s = \"a\\\"b\" + foo;",
            25
        ));
        assert!(!ident::is_ident_bytes(b"/* foo */ bar", 3));
        assert!(ident::is_ident_bytes(b"/* foo */ bar", 10));
        assert!(!ident::is_ident_bytes(b"// foo", 3));
        assert!(ident::is_ident_bytes(b"x\0// ignored", 6));
    }

    #[test]
    fn normal_state_count_arithmetic_saturates_at_nine_digits() {
        assert_eq!(state::accumulate_count_digit(0, 5), 5);
        assert_eq!(state::accumulate_count_digit(12, 3), 123);
        assert_eq!(state::accumulate_count_digit(99_999_999, 9), 999_999_999);
        assert_eq!(state::accumulate_count_digit(100_000_000, 1), 999_999_999);

        assert_eq!(state::combine_operator_count(0, 0), 0);
        assert_eq!(state::combine_operator_count(3, 0), 3);
        assert_eq!(state::combine_operator_count(0, 4), 4);
        assert_eq!(state::combine_operator_count(3, 4), 12);
        assert_eq!(state::combine_operator_count(100_000, 20_000), 999_999_999);
    }

    #[test]
    fn nv_ignore_and_nv_nop_are_pure_safe_rust() {
        let mut cmd = Command::default();
        reovim_nv_nop(&mut cmd);
        assert_eq!(cmd.result, 0);

        reovim_nv_ignore(&mut cmd);
        assert_eq!(cmd.result, CA_COMMAND_BUSY);

        cmd.result = 4;
        reovim_nv_ignore(&mut cmd);
        assert_eq!(cmd.result, 4 | CA_COMMAND_BUSY);
    }

    #[test]
    fn percent_target_line_rounds_up_and_avoids_overflow() {
        assert_eq!(percent_target_line(1, 50), 1);
        assert_eq!(percent_target_line(10, 50), 5);
        assert_eq!(percent_target_line(10, 51), 6);
        assert_eq!(percent_target_line(10, 100), 10);
        assert_eq!(percent_target_line(100, 1), 1);
        assert_eq!(percent_target_line(30_000_000, 50), 15_000_000);
        assert_eq!(percent_target_line(30_000_001, 50), 15_000_050);
        assert_eq!(percent_target_line(30_000_000, 100), 30_000_000);
    }

    #[test]
    fn trim_trailing_blank_col_backs_up_past_eol_and_whitespace() {
        assert_eq!(trim_trailing_blank_col(b"", 0), 0);
        assert_eq!(trim_trailing_blank_col(b"   ", 3), 0);
        assert_eq!(trim_trailing_blank_col(b"abc \t ", 6), 2);
        assert_eq!(trim_trailing_blank_col(b"abc \t ", 5), 2);
        assert_eq!(trim_trailing_blank_col(b"abc \t ", 2), 2);
        assert_eq!(trim_trailing_blank_col(b"abc", 3), 2);
        assert_eq!(trim_trailing_blank_col(b"a b  ", 4), 2);
    }
}
