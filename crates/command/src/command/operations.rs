//! Ex operators, printing, put/join and undo command controllers.
use super::{
    arguments::{find_nextcmd_offset, reovim_cmd_get_flags},
    ranges::{Exarg, lines},
};
use crate::{
    message::{emsg_cstr, msg_cstr},
    storage::undo::Header,
    value::mbyte::Position,
};
use core::{ffi::CStr, ptr};
use reovim_state::typed_refs::{LiveBuffer, LiveWindow, LiveWindowMut, buf, win};

#[repr(C)]
pub struct Operator {
    pub op_type: i32,
    pub regname: i32,
    pub motion_type: i32,
    pub motion_force: i32,
    pub use_reg_one: bool,
    pub inclusive: bool,
    pub end_adjusted: bool,
    pub start: Position,
    pub end: Position,
    pub cursor_start: Position,
    pub line_count: i32,
    pub empty: bool,
    pub visual: bool,
    pub start_vcol: i32,
    pub end_vcol: i32,
    pub prev_opcount: i32,
    pub prev_count0: i32,
    pub excl_tr_ws: bool,
}

impl Default for Operator {
    fn default() -> Self {
        const ZERO_POS: Position = Position {
            line: 0,
            col: 0,
            extra: 0,
        };
        Self {
            op_type: 0,
            regname: 0,
            motion_type: 0,
            motion_force: 0,
            use_reg_one: false,
            inclusive: false,
            end_adjusted: false,
            start: ZERO_POS,
            end: ZERO_POS,
            cursor_start: ZERO_POS,
            line_count: 0,
            empty: false,
            visual: false,
            start_vcol: 0,
            end_vcol: 0,
            prev_opcount: 0,
            prev_count0: 0,
            excl_tr_ws: false,
        }
    }
}

impl Operator {
    fn for_ex_range(regname: i32, line1: i32, line2: i32, op_type: i32) -> Self {
        Self {
            op_type,
            regname,
            motion_type: 1,
            start: Position {
                line: line1,
                col: 0,
                extra: 0,
            },
            end: Position {
                line: line2,
                col: 0,
                extra: 0,
            },
            line_count: line2 - line1 + 1,
            ..Self::default()
        }
    }
}

#[inline(always)]
fn virtual_op() -> *mut i32 {
    crate::startup::globals_retired::virtual_op
        .get()
        .cast::<i32>()
}

#[inline(always)]
fn visual_active() -> *mut bool {
    crate::startup::globals_retired::VIsual_active
        .get()
        .cast::<bool>()
}

#[inline(always)]
pub(crate) fn interrupted() -> *mut bool {
    crate::startup::globals_retired::got_int
        .get()
        .cast::<bool>()
}

use crate::storage::undo::retired::entry_u_write_undo as write;

#[derive(Debug, PartialEq, Eq)]
enum OperationError<'a> {
    EmptyBuffer,
    InvalidRange,
    ArgumentRequired,
    TrailingChars(&'a [u8]),
    InvalidArg(&'a [u8]),
    InvalidMark,
    UndoForceBranch,
    Raw(&'a CStr),
}

fn emit_operation_error(err: OperationError<'_>) {
    let (prefix, arg) = match err {
        OperationError::EmptyBuffer => {
            emsg_cstr(c"E749: Empty buffer");
            return;
        }
        OperationError::InvalidRange => {
            emsg_cstr(c"E16: Invalid range");
            return;
        }
        OperationError::ArgumentRequired => {
            emsg_cstr(c"E471: Argument required");
            return;
        }
        OperationError::InvalidMark => {
            emsg_cstr(c"E191: Argument must be a letter or forward/backward quote");
            return;
        }
        OperationError::UndoForceBranch => {
            emsg_cstr(c"E5767: Cannot use :undo! to redo or move to a different undo branch");
            return;
        }
        OperationError::Raw(msg) => {
            emsg_cstr(msg);
            return;
        }
        OperationError::TrailingChars(arg) => (b"E488: Trailing characters: ".as_slice(), arg),
        OperationError::InvalidArg(arg) => (b"E475: Invalid argument: ".as_slice(), arg),
    };
    let mut buf = [0u8; 1025];
    super::shell_controller::bounded_write_slice(&mut buf, &[prefix, arg]);
    if let Ok(msg) = CStr::from_bytes_until_nul(&buf) {
        emsg_cstr(msg);
    }
}

fn format_i64_cstr(value: i64, buf: &mut [u8; 24]) -> &CStr {
    let neg = value < 0;
    let mut mag = value.unsigned_abs();
    let mut pos = buf.len() - 1;
    buf[pos] = 0;
    loop {
        pos -= 1;
        buf[pos] = b'0' + (mag % 10) as u8;
        mag /= 10;
        if mag == 0 {
            break;
        }
    }
    if neg {
        pos -= 1;
        buf[pos] = b'-';
    }
    CStr::from_bytes_with_nul(&buf[pos..]).expect("NUL-terminated decimal buffer")
}

fn print_line_number(line: i32) {
    let mut buf = [0u8; 24];
    let cstr = format_i64_cstr(i64::from(line), &mut buf);
    msg_cstr(cstr, 0);
}

#[inline(always)]
fn curwin_live<'a>() -> LiveWindow<'a> {
    crate::value::window::host::curwin_live().expect("curwin is non-null")
}

#[inline(always)]
fn curwin_live_mut<'a>() -> LiveWindowMut<'a> {
    crate::value::window::host::curwin_live_mut().expect("curwin is non-null")
}

#[inline(always)]
fn curbuf_live<'a>() -> LiveBuffer<'a> {
    crate::value::window::host::curbuf_live().expect("curbuf is non-null")
}

#[inline(always)]
fn current_cursor() -> Position {
    curwin_live().read(win::CURSOR)
}

#[inline(always)]
fn set_current_cursor(pos: Position) {
    curwin_live_mut().write(win::CURSOR, pos);
}

#[inline(always)]
fn set_current_cursor_line(line: i32) {
    let mut pos = current_cursor();
    pos.line = line;
    set_current_cursor(pos);
}

pub(super) fn cursor() -> *mut Position {
    curwin_live().field_ptr(win::CURSOR)
}

fn id(i: usize) -> i32 {
    super::ex_docmd_retired::reovim_ex_operation_ids[i]
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum BeginLineMode {
    StartOfLine,
    FirstNonBlank,
}

impl BeginLineMode {
    fn flag(self) -> i32 {
        match self {
            Self::StartOfLine => id(9),
            Self::FirstNonBlank => id(10),
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct PrintFlags(i32);

impl PrintFlags {
    const LIST: i32 = 1;
    const NUMBER: i32 = 2;

    const fn from_raw(raw: i32) -> Self {
        Self(raw)
    }

    const fn any(self) -> bool {
        self.0 != 0
    }

    const fn show_number(self) -> bool {
        self.0 & Self::NUMBER != 0
    }

    const fn show_list(self) -> bool {
        self.0 & Self::LIST != 0
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct PrintMode {
    number: bool,
    list: bool,
}

impl PrintMode {
    fn for_command(cmdidx: i32, flags: PrintFlags) -> Self {
        Self {
            number: cmdidx == id(3) || cmdidx == id(4) || flags.show_number(),
            list: cmdidx == id(5) || flags.show_list(),
        }
    }
}

fn may_print_flags(flags: PrintFlags) {
    if flags.any() {
        super::printing::reovim_print_line(
            current_cursor().line,
            flags.show_number(),
            flags.show_list(),
            true,
        );
        reovim_base::editor_globals::set_ex_no_reprint(true);
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum ExOperatorKind {
    Delete,
    Yank,
    ShiftLeft,
    ShiftRight,
}

impl ExOperatorKind {
    fn from_command(cmdidx: i32, rightleft: bool) -> Self {
        if cmdidx == id(1) {
            Self::Delete
        } else if cmdidx == id(0) {
            Self::Yank
        } else if (cmdidx == id(2)) ^ rightleft {
            Self::ShiftLeft
        } else {
            Self::ShiftRight
        }
    }

    fn op_type(self) -> i32 {
        match self {
            Self::Delete => id(11),
            Self::Yank => id(12),
            Self::ShiftLeft => id(13),
            Self::ShiftRight => id(14),
        }
    }

    const fn moves_cursor_to_range_start(self) -> bool {
        !matches!(self, Self::Yank)
    }
}

fn resolve_operator_type(cmdidx: i32, rightleft: bool) -> i32 {
    ExOperatorKind::from_command(cmdidx, rightleft).op_type()
}

fn print_line_flags(cmdidx: i32, flags: i32) -> (bool, bool) {
    let mode = PrintMode::for_command(cmdidx, PrintFlags::from_raw(flags));
    (mode.number, mode.list)
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum EqualAction {
    RunLua,
    PrintLine { nextcmd_offset: Option<usize> },
}

fn plan_equal_action(arg: &[u8]) -> EqualAction {
    if !arg.is_empty() && arg[0] != b'|' {
        EqualAction::RunLua
    } else {
        EqualAction::PrintLine {
            nextcmd_offset: find_nextcmd_offset(arg),
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum PutDirection {
    Backward = -1,
    Forward = 1,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct PutSpec {
    line: i32,
    forceit: i32,
    direction: PutDirection,
    flags: i32,
}

impl PutSpec {
    const PUT_FIXINDENT: i32 = 1;
    const PUT_LINE: i32 = 4;
    const PUT_LINE_FORWARD: i32 = 8;

    const fn resolve(line2: i32, forceit: i32, indent: bool) -> Self {
        let (line, effective_forceit) = if line2 == 0 { (1, 1) } else { (line2, forceit) };
        let direction = if effective_forceit != 0 {
            PutDirection::Backward
        } else {
            PutDirection::Forward
        };
        let flags =
            Self::PUT_LINE | Self::PUT_LINE_FORWARD | if indent { Self::PUT_FIXINDENT } else { 0 };
        Self {
            line,
            forceit: effective_forceit,
            direction,
            flags,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum CopyMoveKind {
    Move,
    Copy,
}

impl CopyMoveKind {
    fn from_cmdidx(cmdidx: i32) -> Self {
        if cmdidx == id(6) {
            Self::Move
        } else {
            Self::Copy
        }
    }
}

fn validate_copy_move_target(target: i32, buf_lines: i32) -> Result<i32, OperationError<'static>> {
    if target == i32::MAX || target < 0 || target > buf_lines {
        Err(OperationError::InvalidRange)
    } else {
        Ok(target)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum JoinPlan {
    Noop,
    Beep,
    Join { count: usize, insert_space: bool },
}

fn plan_join(
    line1: i32,
    line2: i32,
    addr_count: i32,
    forceit: i32,
    buf_lines: i32,
) -> (JoinPlan, i32) {
    let mut end_line = line2;
    if line1 == end_line {
        if addr_count >= 2 {
            return (JoinPlan::Noop, end_line);
        }
        if end_line == buf_lines {
            return (JoinPlan::Beep, end_line);
        }
        end_line += 1;
    }
    let count = (i64::from(end_line) - i64::from(line1) + 1) as usize;
    (
        JoinPlan::Join {
            count,
            insert_space: forceit == 0,
        },
        end_line,
    )
}

fn magic_rule_for_cmd(cmdidx: i32) -> i32 {
    if cmdidx == id(7) { id(15) } else { id(16) }
}

struct MagicOverruleGuard(i32);

impl MagicOverruleGuard {
    fn enter(cmdidx: i32) -> Self {
        let saved = reovim_base::editor_globals::magic_overruled();
        reovim_base::editor_globals::set_magic_overruled(magic_rule_for_cmd(cmdidx));
        Self(saved)
    }
}

impl Drop for MagicOverruleGuard {
    fn drop(&mut self) {
        reovim_base::editor_globals::set_magic_overruled(self.0);
    }
}

fn with_magic_overruled<R>(e: *mut Exarg, f: impl FnOnce(*mut Exarg) -> R) -> R {
    // SAFETY: Ex command/preview dispatch passes a live `Exarg*` on the editor main thread.
    let cmdidx = unsafe { (*e).cmdidx };
    let _guard = MagicOverruleGuard::enter(cmdidx);
    f(e)
}

struct CursorGuard(Position);

impl Drop for CursorGuard {
    fn drop(&mut self) {
        set_current_cursor(self.0);
    }
}

fn current_buffer_is_empty() -> bool {
    curbuf_live().read(buf::MLFLAGS) & id(17) != 0
}

fn validate_mark_arg(arg: &[u8]) -> Result<i32, OperationError<'_>> {
    match arg {
        [] => Err(OperationError::ArgumentRequired),
        [ch] => Ok(i32::from(*ch as i8)),
        _ => Err(OperationError::TrailingChars(arg)),
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum UndoCommand {
    StepBack { forget: bool },
    JumpToSeq { seq: i32 },
    ForceBackToSeq { seq: i32 },
}

impl UndoCommand {
    const fn from_exarg(addr_count: i32, forceit: i32, line2: i32) -> Self {
        if addr_count != 1 {
            Self::StepBack {
                forget: forceit != 0,
            }
        } else if forceit != 0 {
            Self::ForceBackToSeq { seq: line2 }
        } else {
            Self::JumpToSeq { seq: line2 }
        }
    }
}

fn undo_chain_head(buf: LiveBuffer<'_>) -> *const Header {
    let current = buf.read(buf::U_CURHEAD);
    let head = if !current.is_null() {
        current
    } else {
        buf.read(buf::U_NEWHEAD)
    };
    head.cast::<Header>()
}

fn count_undo_branch_steps(
    sequences: impl IntoIterator<Item = i32>,
    target_seq: i32,
) -> Result<i32, OperationError<'static>> {
    let mut count = 0i32;
    for seq in sequences {
        if seq <= target_seq {
            return if target_seq == 0 || seq == target_seq {
                Ok(count)
            } else {
                Err(OperationError::UndoForceBranch)
            };
        }
        count += 1;
    }
    if target_seq == 0 {
        Ok(count)
    } else {
        Err(OperationError::UndoForceBranch)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum LaterDirection {
    Later,
    Earlier,
}

impl LaterDirection {
    fn from_cmdidx(cmdidx: i32) -> Self {
        if cmdidx == id(8) {
            Self::Earlier
        } else {
            Self::Later
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct LaterSpec {
    count: i32,
    sec: bool,
    file: bool,
}

impl LaterSpec {
    const fn signed_step(self, dir: LaterDirection) -> i32 {
        match dir {
            LaterDirection::Later => self.count,
            LaterDirection::Earlier => self.count.wrapping_neg(),
        }
    }
}

fn parse_later_arg(arg: &[u8]) -> Result<LaterSpec, OperationError<'_>> {
    if arg.is_empty() {
        return Ok(LaterSpec {
            count: 1,
            sec: false,
            file: false,
        });
    }
    if !arg[0].is_ascii_digit() {
        return Err(OperationError::InvalidArg(arg));
    }
    let Some((val, consumed, overflow)) = reovim_base::text::parse_decimal_i64(arg) else {
        return Err(OperationError::InvalidArg(arg));
    };
    let mut count = if overflow {
        0
    } else {
        i32::try_from(val).unwrap_or(0)
    };
    let rest = &arg[consumed..];
    let (sec, file, tail) = match rest {
        [b's', tail @ ..] => (true, false, tail),
        [unit @ (b'm' | b'h' | b'd'), tail @ ..] => {
            let factor = match unit {
                b'm' => 60,
                b'h' => 3600,
                _ => 86400,
            };
            count = count.wrapping_mul(factor);
            (true, false, tail)
        }
        [b'f', tail @ ..] => (false, true, tail),
        _ => (false, false, rest),
    };
    if !tail.is_empty() {
        Err(OperationError::InvalidArg(arg))
    } else {
        Ok(LaterSpec { count, sec, file })
    }
}

pub(crate) extern "C-unwind" fn reovim_ex_equal(e: *mut Exarg) {
    // SAFETY: Ex command dispatch passes a live `Exarg*` with a NUL-terminated `arg` on the main thread.
    let line = unsafe {
        let ex = &mut *e;
        let arg = if ex.arg.is_null() {
            &[][..]
        } else {
            CStr::from_ptr(ex.arg.cast()).to_bytes()
        };
        match plan_equal_action(arg) {
            EqualAction::RunLua => {
                super::ex_docmd_retired::ex_lua(e.cast());
                return;
            }
            EqualAction::PrintLine { nextcmd_offset } => {
                ex.nextcmd = nextcmd_offset.map_or(ptr::null_mut(), |off| ex.arg.add(off));
                ex.line2
            }
        }
    };
    print_line_number(line);
}

pub(crate) extern "C-unwind" fn reovim_ex_may_print(e: *mut Exarg) {
    // SAFETY: Ex command dispatch passes a live `Exarg*` on the editor main thread.
    let flags = unsafe { PrintFlags::from_raw((*e).flags) };
    may_print_flags(flags);
}

pub(crate) extern "C-unwind" fn reovim_ex_operators(e: *mut Exarg) {
    let rightleft = curwin_live().read(win::RIGHTLEFT) != 0;
    // SAFETY: Ex command dispatch passes a live `Exarg*` on the editor main thread.
    let flags = unsafe {
        let ex = &*e;
        let kind = ExOperatorKind::from_command(ex.cmdidx, rightleft);
        let mut storage = Operator::for_ex_range(ex.regname, ex.line1, ex.line2, kind.op_type());
        let oa = (&raw mut storage).cast();
        *virtual_op() = 0;
        if kind.moves_cursor_to_range_start() {
            super::ex_docmd_retired::setpcmark();
            set_current_cursor_line(ex.line1);
            super::ex_docmd_retired::beginline(BeginLineMode::StartOfLine.flag());
        }
        if *visual_active() {
            super::ex_docmd_retired::end_visual_mode();
        }
        match kind {
            ExOperatorKind::Delete => {
                super::ex_docmd_retired::op_delete(oa);
            }
            ExOperatorKind::Yank => {
                super::ex_docmd_retired::op_yank(oa, true);
            }
            ExOperatorKind::ShiftLeft | ExOperatorKind::ShiftRight => {
                super::ex_docmd_retired::op_shift(oa, false, ex.amount);
            }
        }
        *virtual_op() = -1;
        PrintFlags::from_raw(ex.flags)
    };
    may_print_flags(flags);
}

pub(crate) extern "C-unwind" fn reovim_ex_print(e: *mut Exarg) {
    if current_buffer_is_empty() {
        emit_operation_error(OperationError::EmptyBuffer);
        reovim_base::editor_globals::set_ex_no_reprint(true);
        return;
    }
    // SAFETY: Ex command dispatch passes a live `Exarg*` on the editor main thread.
    unsafe {
        let ex = &*e;
        let mode = PrintMode::for_command(ex.cmdidx, PrintFlags::from_raw(ex.flags));
        let mut line = ex.line1;
        while line <= ex.line2 && !*interrupted() {
            super::printing::reovim_print_line(line, mode.number, mode.list, line == ex.line1);
            line += 1;
            super::ex_docmd_retired::os_breakcheck();
        }
        super::ex_docmd_retired::setpcmark();
        set_current_cursor_line(ex.line2);
        super::ex_docmd_retired::beginline(BeginLineMode::StartOfLine.flag());
    }
    reovim_base::editor_globals::set_ex_no_reprint(true);
}

fn put(e: *mut Exarg, indent: bool) {
    // SAFETY: `e` is a valid main-thread `Exarg*`, `curwin` and cursor state are live,
    // and `do_put` does not alias `e`.
    unsafe {
        let ex = &mut *e;
        let spec = PutSpec::resolve(ex.line2, ex.forceit, indent);
        ex.line2 = spec.line;
        ex.forceit = spec.forceit;
        set_current_cursor_line(spec.line);
        let regname = ex.regname;
        crate::value::window::host::check_cursor_col(curwin_live().as_ptr());
        super::ex_docmd_retired::do_put(
            regname,
            ptr::null_mut(),
            spec.direction as i32,
            1,
            spec.flags,
        );
    }
}

pub(crate) extern "C-unwind" fn reovim_ex_put(e: *mut Exarg) {
    put(e, false);
}

pub(crate) extern "C-unwind" fn reovim_ex_iput(e: *mut Exarg) {
    put(e, true);
}

pub(crate) extern "C-unwind" fn reovim_ex_join(e: *mut Exarg) {
    let buf_lines = lines();
    // SAFETY: Ex command dispatch passes a live `Exarg*` on the editor main thread.
    let flags = unsafe {
        let ex = &mut *e;
        set_current_cursor_line(ex.line1);
        let (plan, end_line) = plan_join(ex.line1, ex.line2, ex.addr_count, ex.forceit, buf_lines);
        ex.line2 = end_line;
        match plan {
            JoinPlan::Noop => return,
            JoinPlan::Beep => {
                super::ex_docmd_retired::beep_flush();
                return;
            }
            JoinPlan::Join {
                count,
                insert_space,
            } => {
                super::ex_docmd_retired::do_join(count, insert_space, true, true, true);
                super::ex_docmd_retired::beginline(BeginLineMode::FirstNonBlank.flag());
                PrintFlags::from_raw(ex.flags)
            }
        }
    };
    may_print_flags(flags);
}

pub(crate) extern "C-unwind" fn reovim_ex_copymove(e: *mut Exarg) {
    // SAFETY: Ex command dispatch passes a live `Exarg*` on the editor main thread.
    let flags = unsafe {
        let mut error = ptr::null();
        let n = super::ex_docmd_retired::get_address(
            e,
            &raw mut (*e).arg,
            (*e).addr_type,
            false,
            false,
            0,
            1,
            &raw mut error,
        );
        if (*e).arg.is_null() {
            if !error.is_null() {
                emit_operation_error(OperationError::Raw(CStr::from_ptr(error.cast())));
            }
            (*e).nextcmd = ptr::null_mut();
            return;
        }
        reovim_cmd_get_flags(e.cast());
        let Ok(target) = validate_copy_move_target(n, lines()) else {
            emit_operation_error(OperationError::InvalidRange);
            return;
        };
        let ex = &*e;
        match CopyMoveKind::from_cmdidx(ex.cmdidx) {
            CopyMoveKind::Move => {
                if super::line_editing::reovim_do_move(ex.line1, ex.line2, target) == 0 {
                    return;
                }
            }
            CopyMoveKind::Copy => {
                super::printing::reovim_ex_copy(ex.line1, ex.line2, target);
            }
        }
        super::ex_docmd_retired::u_clearline(curbuf_live().as_ptr());
        super::ex_docmd_retired::beginline(BeginLineMode::StartOfLine.flag());
        PrintFlags::from_raw(ex.flags)
    };
    may_print_flags(flags);
}

pub(crate) extern "C-unwind" fn reovim_ex_submagic(e: *mut Exarg) {
    with_magic_overruled(e, super::global::reovim_ex_substitute_entry);
}

pub(crate) extern "C-unwind" fn reovim_ex_submagic_preview(
    e: *mut Exarg,
    namespace: i32,
    buffer: i32,
) -> i32 {
    with_magic_overruled(e, |ex| {
        super::global::reovim_ex_substitute_preview_entry(ex, namespace, buffer)
    })
}

pub(crate) extern "C-unwind" fn reovim_ex_mark(e: *mut Exarg) {
    // SAFETY: Ex command dispatch passes a live `Exarg*` with a NUL-terminated `arg` on the main thread.
    unsafe {
        let ex = &*e;
        let arg = if ex.arg.is_null() {
            &[][..]
        } else {
            CStr::from_ptr(ex.arg.cast()).to_bytes()
        };
        let mark_char = match validate_mark_arg(arg) {
            Ok(ch) => ch,
            Err(err) => {
                emit_operation_error(err);
                return;
            }
        };
        let _restore_cursor = CursorGuard(current_cursor());
        set_current_cursor_line(ex.line2);
        super::ex_docmd_retired::beginline(BeginLineMode::FirstNonBlank.flag());
        if super::ex_docmd_retired::setmark(mark_char) == 0 {
            emit_operation_error(OperationError::InvalidMark);
        }
    }
}

pub(crate) extern "C-unwind" fn reovim_ex_undo(e: *mut Exarg) {
    // SAFETY: Ex command dispatch passes a live `Exarg*` and valid buffer undo chain on the main thread.
    unsafe {
        let ex = &*e;
        match UndoCommand::from_exarg(ex.addr_count, ex.forceit, ex.line2) {
            UndoCommand::StepBack { forget: true } => {
                super::ex_docmd_retired::u_undo_and_forget(1, true);
            }
            UndoCommand::StepBack { forget: false } => {
                super::ex_docmd_retired::u_undo(1);
            }
            UndoCommand::JumpToSeq { seq } => {
                super::ex_docmd_retired::undo_time(seq, false, false, true);
            }
            UndoCommand::ForceBackToSeq { seq } => {
                let buf = curbuf_live();
                if seq >= buf.read(buf::U_SEQ_CUR) {
                    emit_operation_error(OperationError::UndoForceBranch);
                    return;
                }
                let mut cursor = undo_chain_head(buf);
                let sequences = core::iter::from_fn(|| {
                    if cursor.is_null() {
                        return None;
                    }
                    let hdr = &*cursor;
                    cursor = hdr.next.pointer.cast_const();
                    Some(hdr.sequence)
                });
                match count_undo_branch_steps(sequences, seq) {
                    Ok(count) => {
                        super::ex_docmd_retired::u_undo_and_forget(count, true);
                    }
                    Err(err) => emit_operation_error(err),
                }
            }
        }
    }
}

pub(crate) extern "C-unwind" fn reovim_ex_later(e: *mut Exarg) {
    // SAFETY: Ex command dispatch passes a live `Exarg*` with a NUL-terminated `arg` on the main thread.
    let (arg, dir) = unsafe {
        let ex = &*e;
        let arg = if ex.arg.is_null() {
            &[][..]
        } else {
            CStr::from_ptr(ex.arg.cast()).to_bytes()
        };
        (arg, LaterDirection::from_cmdidx(ex.cmdidx))
    };
    match parse_later_arg(arg) {
        Err(err) => emit_operation_error(err),
        Ok(spec) => {
            let step = spec.signed_step(dir);
            // SAFETY: `undo_time` updates the active buffer's undo timeline on the main thread.
            unsafe {
                super::ex_docmd_retired::undo_time(step, spec.sec, spec.file, false);
            }
        }
    }
}

enum UndoFileOp {
    Write,
    Read,
}

fn run_undo_file_op(e: *mut Exarg, op: UndoFileOp) {
    let mut hash = [0u8; 32];
    let buf_ptr = curbuf_live().as_ptr();
    // SAFETY: Ex command dispatch passes a live `Exarg*`; `buf_ptr` is the active `buf_T*` and `hash` is 32 bytes.
    unsafe {
        let ex = &*e;
        super::ex_docmd_retired::u_compute_hash(buf_ptr, hash.as_mut_ptr());
        match op {
            UndoFileOp::Write => write(ex.arg, ex.forceit != 0, buf_ptr, hash.as_mut_ptr()),
            UndoFileOp::Read => {
                super::ex_docmd_retired::u_read_undo(ex.arg, hash.as_ptr(), ptr::null());
            }
        }
    }
}

pub(crate) extern "C-unwind" fn reovim_ex_wundo(e: *mut Exarg) {
    run_undo_file_op(e, UndoFileOp::Write);
}

pub(crate) extern "C-unwind" fn reovim_ex_rundo(e: *mut Exarg) {
    run_undo_file_op(e, UndoFileOp::Read);
}

#[cfg(test)]
mod tests {
    use super::{
        CopyMoveKind, EqualAction, ExOperatorKind, JoinPlan, LaterDirection, LaterSpec,
        OperationError, Operator, PrintFlags, PrintMode, PutDirection, PutSpec, UndoCommand,
        count_undo_branch_steps, format_i64_cstr, id, magic_rule_for_cmd, parse_later_arg,
        plan_equal_action, plan_join, print_line_flags, resolve_operator_type,
        validate_copy_move_target, validate_mark_arg,
    };

    #[test]
    fn format_i64_cstr_formats_zero_extremes_and_signs() {
        let mut buf = [0u8; 24];
        assert_eq!(format_i64_cstr(0, &mut buf).to_bytes(), b"0");
        assert_eq!(format_i64_cstr(42, &mut buf).to_bytes(), b"42");
        assert_eq!(format_i64_cstr(-7, &mut buf).to_bytes(), b"-7");
        assert_eq!(
            format_i64_cstr(i64::MAX, &mut buf).to_bytes(),
            b"9223372036854775807"
        );
        assert_eq!(
            format_i64_cstr(i64::MIN, &mut buf).to_bytes(),
            b"-9223372036854775808"
        );
    }

    #[test]
    fn parse_later_arg_parses_units_and_rejects_trailing_bytes() {
        assert_eq!(
            parse_later_arg(b""),
            Ok(LaterSpec {
                count: 1,
                sec: false,
                file: false,
            })
        );
        assert_eq!(
            parse_later_arg(b"5"),
            Ok(LaterSpec {
                count: 5,
                sec: false,
                file: false,
            })
        );
        assert_eq!(
            parse_later_arg(b"12s"),
            Ok(LaterSpec {
                count: 12,
                sec: true,
                file: false,
            })
        );
        assert_eq!(
            parse_later_arg(b"2m"),
            Ok(LaterSpec {
                count: 120,
                sec: true,
                file: false,
            })
        );
        assert_eq!(
            parse_later_arg(b"3h"),
            Ok(LaterSpec {
                count: 10800,
                sec: true,
                file: false,
            })
        );
        assert_eq!(
            parse_later_arg(b"1d"),
            Ok(LaterSpec {
                count: 86400,
                sec: true,
                file: false,
            })
        );
        assert_eq!(
            parse_later_arg(b"4f"),
            Ok(LaterSpec {
                count: 4,
                sec: false,
                file: true,
            })
        );
        assert!(matches!(
            parse_later_arg(b"abc"),
            Err(OperationError::InvalidArg(b"abc"))
        ));
        assert!(matches!(
            parse_later_arg(b"2x"),
            Err(OperationError::InvalidArg(b"2x"))
        ));
        assert!(matches!(
            parse_later_arg(b"2ms"),
            Err(OperationError::InvalidArg(b"2ms"))
        ));
    }

    #[test]
    fn validate_mark_arg_enforces_single_byte() {
        assert!(matches!(
            validate_mark_arg(b""),
            Err(OperationError::ArgumentRequired)
        ));
        assert_eq!(validate_mark_arg(b"a").ok(), Some(i32::from(b'a')));
        assert!(matches!(
            validate_mark_arg(b"ab"),
            Err(OperationError::TrailingChars(b"ab"))
        ));
    }

    #[test]
    fn plan_join_handles_noop_beep_and_range_counts() {
        assert_eq!(plan_join(3, 3, 2, 0, 10), (JoinPlan::Noop, 3));
        assert_eq!(plan_join(10, 10, 1, 0, 10), (JoinPlan::Beep, 10));
        assert_eq!(
            plan_join(4, 4, 1, 0, 10),
            (
                JoinPlan::Join {
                    count: 2,
                    insert_space: true,
                },
                5
            )
        );
        assert_eq!(
            plan_join(2, 5, 2, 1, 10),
            (
                JoinPlan::Join {
                    count: 4,
                    insert_space: false,
                },
                5
            )
        );
    }

    #[test]
    fn operator_and_print_helpers_map_command_ids() {
        let op = Operator::for_ex_range(i32::from(b'a'), 3, 7, id(11));
        assert_eq!(op.regname, i32::from(b'a'));
        assert_eq!(op.start.line, 3);
        assert_eq!(op.end.line, 7);
        assert_eq!(op.line_count, 5);
        assert_eq!(op.motion_type, 1);
        assert_eq!(op.op_type, id(11));

        assert_eq!(resolve_operator_type(id(1), false), id(11));
        assert_eq!(resolve_operator_type(id(0), false), id(12));
        assert_eq!(resolve_operator_type(id(2), false), id(13));
        assert_eq!(resolve_operator_type(id(2), true), id(14));

        assert_eq!(print_line_flags(id(3), 0), (true, false));
        assert_eq!(print_line_flags(id(5), 0), (false, true));
        assert_eq!(print_line_flags(0, 3), (true, true));
        assert_eq!(magic_rule_for_cmd(id(7)), id(15));
        assert_eq!(magic_rule_for_cmd(0), id(16));
    }

    #[test]
    fn domain_types_model_print_put_equal_copymove_and_undo() {
        let flags = PrintFlags::from_raw(PrintFlags::LIST | PrintFlags::NUMBER);
        assert!(flags.any());
        assert!(flags.show_list());
        assert!(flags.show_number());
        assert!(!PrintFlags::from_raw(0).any());
        assert_eq!(
            PrintMode::for_command(id(4), PrintFlags::from_raw(0)),
            PrintMode {
                number: true,
                list: false,
            }
        );

        let yank = ExOperatorKind::from_command(id(0), false);
        assert_eq!(yank, ExOperatorKind::Yank);
        assert!(!yank.moves_cursor_to_range_start());
        let shift = ExOperatorKind::from_command(id(2), true);
        assert_eq!(shift, ExOperatorKind::ShiftRight);
        assert!(shift.moves_cursor_to_range_start());

        assert_eq!(
            PutSpec::resolve(0, 0, false),
            PutSpec {
                line: 1,
                forceit: 1,
                direction: PutDirection::Backward,
                flags: 12,
            }
        );
        assert_eq!(
            PutSpec::resolve(5, 0, true),
            PutSpec {
                line: 5,
                forceit: 0,
                direction: PutDirection::Forward,
                flags: 13,
            }
        );

        assert_eq!(
            plan_equal_action(b""),
            EqualAction::PrintLine {
                nextcmd_offset: None
            }
        );
        assert_eq!(
            plan_equal_action(b"|echo 1"),
            EqualAction::PrintLine {
                nextcmd_offset: Some(1)
            }
        );
        assert_eq!(plan_equal_action(b"x + 1"), EqualAction::RunLua);

        assert_eq!(CopyMoveKind::from_cmdidx(id(6)), CopyMoveKind::Move);
        assert_eq!(CopyMoveKind::from_cmdidx(0), CopyMoveKind::Copy);
        assert_eq!(validate_copy_move_target(0, 10), Ok(0));
        assert_eq!(validate_copy_move_target(10, 10), Ok(10));
        assert_eq!(
            validate_copy_move_target(-1, 10),
            Err(OperationError::InvalidRange)
        );
        assert_eq!(
            validate_copy_move_target(11, 10),
            Err(OperationError::InvalidRange)
        );
        assert_eq!(
            validate_copy_move_target(i32::MAX, 10),
            Err(OperationError::InvalidRange)
        );

        assert_eq!(
            UndoCommand::from_exarg(0, 0, 5),
            UndoCommand::StepBack { forget: false }
        );
        assert_eq!(
            UndoCommand::from_exarg(0, 1, 5),
            UndoCommand::StepBack { forget: true }
        );
        assert_eq!(
            UndoCommand::from_exarg(1, 0, 5),
            UndoCommand::JumpToSeq { seq: 5 }
        );
        assert_eq!(
            UndoCommand::from_exarg(1, 1, 5),
            UndoCommand::ForceBackToSeq { seq: 5 }
        );

        assert_eq!(count_undo_branch_steps([10, 7, 5, 2], 5), Ok(2));
        assert_eq!(count_undo_branch_steps([10, 7, 2], 0), Ok(3));
        assert_eq!(
            count_undo_branch_steps([10, 7, 2], 5),
            Err(OperationError::UndoForceBranch)
        );
        assert_eq!(
            count_undo_branch_steps([10, 7], 5),
            Err(OperationError::UndoForceBranch)
        );

        let spec = LaterSpec {
            count: 60,
            sec: true,
            file: false,
        };
        assert_eq!(spec.signed_step(LaterDirection::from_cmdidx(0)), 60);
        assert_eq!(spec.signed_step(LaterDirection::from_cmdidx(id(8))), -60);
    }
}
