//! Expression evaluation keeps C storage and services but owns parsing/control in Rust.
//! Calls and C-owned mutable state remain on Neovim's main thread.
use super::*;
pub use crate::value::expr_types::{EvalArg, FuncExec};
pub mod buffer_builtins;
pub mod capture;
pub mod channel_builtins;
pub mod completion;
pub mod context_builtins;
pub mod cursor;
pub mod datetime;
pub mod debugger;
pub mod environment;
pub mod features;
pub mod funcs_retired;
pub mod gc;
pub mod input_builtins;
pub mod iteration;
pub mod job_environment;
pub mod job_start;
pub mod lifecycle;
pub mod lvalue;
pub mod message;
pub mod parser;
pub mod position;
pub mod prompt;
pub mod provider;
pub mod region_builtins;
pub mod registers;
pub mod remaining_builtins;
pub mod retired;
pub mod rpc_builtins;
pub mod screen_builtins;
pub mod search_builtins;
pub mod services;
pub mod spell_builtins;
pub mod syntax_builtins;
pub mod system;
pub mod text_builtins;
pub mod timer;
pub mod userfunc;
pub mod vars;
pub mod viewport_builtins;
pub mod wait_builtin;
struct EvaluatorFrame {
    expression: ExpressionFrame,
}
impl EvaluatorFrame {
    #[inline]
    fn new() -> Self {
        Self {
            expression: ExpressionFrame {
                variables: [
                    std::cell::Cell::new(ptr::null_mut()),
                    std::cell::Cell::new(ptr::null_mut()),
                ],
            },
        }
    }
}
macro_rules! evaluation {
    ($name:ident, $export:ident, ($host:ident $(, $arg:ident: $ty:ty)*) -> $ret:ty, $body:block) => {
        #[allow(clippy::too_many_arguments, non_snake_case, unused_variables)]
        unsafe fn $name($host: &EvaluatorFrame, $($arg: $ty),*) -> $ret $body
        /// # Safety
        /// Borrowed tables and arguments satisfy the original C function contract.
        #[allow(non_snake_case)]
        pub unsafe extern "C-unwind" fn $export($($arg: $ty),*) -> $ret {
            let frame = EvaluatorFrame::new();
            // SAFETY: tables are immutable and disjoint from all mutable argument values.
            unsafe { $name(&frame, $($arg),*) }
        }
    };
}
#[cfg(test)]
#[inline]
fn skip_ascii_whitespace_bytes(bytes: &[u8]) -> usize {
    bytes
        .iter()
        .position(|b| !matches!(b, b' ' | b'\t'))
        .unwrap_or(bytes.len())
}
#[inline]
fn skip_ascii_digits_bytes(bytes: &[u8]) -> usize {
    bytes
        .iter()
        .position(|b| !b.is_ascii_digit())
        .unwrap_or(bytes.len())
}

/// Typed Vim comparison operator matching `exprtype_T` (`EXPR_EQUAL`..`EXPR_ISNOT`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(i32)]
pub enum CompareOp {
    Eq = 1,
    Ne = 2,
    Gt = 3,
    Ge = 4,
    Lt = 5,
    Le = 6,
    Match = 7,
    NoMatch = 8,
    Is = 9,
    IsNot = 10,
}

impl CompareOp {
    #[inline]
    pub const fn from_raw(raw: i32) -> Option<Self> {
        match raw {
            1 => Some(Self::Eq),
            2 => Some(Self::Ne),
            3 => Some(Self::Gt),
            4 => Some(Self::Ge),
            5 => Some(Self::Lt),
            6 => Some(Self::Le),
            7 => Some(Self::Match),
            8 => Some(Self::NoMatch),
            9 => Some(Self::Is),
            10 => Some(Self::IsNot),
            _ => None,
        }
    }

    #[inline]
    pub const fn is_identity(self) -> bool {
        matches!(self, Self::Is | Self::IsNot)
    }

    #[inline]
    pub const fn is_regex(self) -> bool {
        matches!(self, Self::Match | Self::NoMatch)
    }

    #[inline]
    pub fn apply_ord<T: PartialEq + PartialOrd>(self, a: T, b: T) -> bool {
        match self {
            Self::Eq | Self::Is => a == b,
            Self::Ne | Self::IsNot => a != b,
            Self::Gt => a > b,
            Self::Ge => a >= b,
            Self::Lt => a < b,
            Self::Le => a <= b,
            Self::Match | Self::NoMatch => false,
        }
    }
}

/// Optional case-sensitivity suffix (`?` = ignorecase, `#` = matchcase) on comparison ops.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CaseOverride {
    Ignore,
    Match,
    Default,
}

/// Result of parsing a comparison operator prefix from a Vim expression slice.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ParsedCompareOp {
    pub op: CompareOp,
    pub len: usize,
    pub case_override: CaseOverride,
}

/// Pure Safe Rust parser for Vim comparison operators (`==`, `!=`, `>`, `>=`, `<`, `<=`,
/// `=~`, `!~`, `is`, `isnot`) with optional `?`/`#` case-sensitivity suffix.
pub fn parse_compare_op(bytes: &[u8]) -> Option<ParsedCompareOp> {
    let first = *bytes.first()?;
    let second = bytes.get(1).copied().unwrap_or(0);
    let (op, mut len) = match first {
        b'=' => match second {
            b'=' => (CompareOp::Eq, 2),
            b'~' => (CompareOp::Match, 2),
            _ => return None,
        },
        b'!' => match second {
            b'=' => (CompareOp::Ne, 2),
            b'~' => (CompareOp::NoMatch, 2),
            _ => return None,
        },
        b'>' => {
            if second == b'=' {
                (CompareOp::Ge, 2)
            } else {
                (CompareOp::Gt, 1)
            }
        }
        b'<' => {
            if second == b'=' {
                (CompareOp::Le, 2)
            } else {
                (CompareOp::Lt, 1)
            }
        }
        b'i' => {
            if second != b's' {
                return None;
            }
            let kw_len = if bytes.get(2..5) == Some(b"not") {
                5
            } else {
                2
            };
            let next = bytes.get(kw_len).copied().unwrap_or(0);
            if !next.is_ascii_alphanumeric() && next != b'_' {
                (
                    if kw_len == 2 {
                        CompareOp::Is
                    } else {
                        CompareOp::IsNot
                    },
                    kw_len,
                )
            } else {
                return None;
            }
        }
        _ => return None,
    };
    let case_override = match bytes.get(len).copied() {
        Some(b'?') => {
            len += 1;
            CaseOverride::Ignore
        }
        Some(b'#') => {
            len += 1;
            CaseOverride::Match
        }
        _ => CaseOverride::Default,
    };
    Some(ParsedCompareOp {
        op,
        len,
        case_override,
    })
}

/// Pure Safe Rust lookahead for Vim float literals (`1.5`, `1.5e-2`, etc.).
/// `bytes` must start at the leading ASCII digit of the numeric literal.
pub fn looks_like_float_literal(bytes: &[u8]) -> bool {
    if bytes.is_empty() {
        return false;
    }
    let mut i = 1 + skip_ascii_digits_bytes(&bytes[1..]);
    if bytes.get(i) != Some(&b'.') || !bytes.get(i + 1).is_some_and(u8::is_ascii_digit) {
        return false;
    }
    i += 2 + skip_ascii_digits_bytes(&bytes[i + 2..]);
    if matches!(bytes.get(i), Some(b'e' | b'E')) {
        i += 1;
        if matches!(bytes.get(i), Some(b'+' | b'-')) {
            i += 1;
        }
        if !bytes.get(i).is_some_and(u8::is_ascii_digit) {
            return false;
        }
        i += 1 + skip_ascii_digits_bytes(&bytes[i + 1..]);
    }
    !bytes
        .get(i)
        .is_some_and(|&b| b.is_ascii_alphabetic() || b == b'.')
}

/// Pure Safe Rust decoder for Vim blob hex literals (`0zDEADBEEF`, `0zde.ad.be.ef`).
/// `bytes` begins immediately after the `0z`/`0Z` prefix. Returns `Some((decoded_bytes, consumed_len))`
/// on success, or `None` if an odd number of hex digits was encountered (`E973`).
pub fn parse_blob_hex_literal(bytes: &[u8], collect: bool) -> Option<(Vec<u8>, usize)> {
    let hex_val = |c: u8| -> u8 {
        if c.is_ascii_digit() {
            c - b'0'
        } else {
            (c | 32) - b'a' + 10
        }
    };
    let mut out = Vec::new();
    let mut i = 0usize;
    while let Some(&hi) = bytes.get(i) {
        if !hi.is_ascii_hexdigit() {
            break;
        }
        let lo = *bytes.get(i + 1).filter(|b| b.is_ascii_hexdigit())?;
        if collect {
            out.push((hex_val(hi) << 4) | hex_val(lo));
        }
        if bytes.get(i + 2) == Some(&b'.') && bytes.get(i + 3).is_some_and(u8::is_ascii_hexdigit) {
            i += 3;
        } else {
            i += 2;
        }
    }
    Some((out, i))
}

/// Numeric value manipulated by unary prefix operators (`!`, `-`, `+`) in `eval7_leader`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum UnaryValue {
    Float(f64),
    Number(i64),
}

/// Pure Safe Rust reverse traversal of unary prefix operators (`!`, `-`, `+`).
/// Returns the updated value and the remaining prefix index (non-zero only when
/// `numeric_only` stops at `!`).
pub fn apply_unary_leaders(
    leaders: &[u8],
    mut value: UnaryValue,
    numeric_only: bool,
) -> (UnaryValue, usize) {
    let mut idx = leaders.len();
    while idx > 0 {
        idx -= 1;
        match leaders[idx] {
            b'!' => {
                if numeric_only {
                    return (value, idx + 1);
                }
                value = match value {
                    UnaryValue::Float(f) => UnaryValue::Number(i64::from(f == 0.0)),
                    UnaryValue::Number(n) => UnaryValue::Number(i64::from(n == 0)),
                };
            }
            b'-' => {
                value = match value {
                    UnaryValue::Float(f) => UnaryValue::Float(-f),
                    UnaryValue::Number(n) => UnaryValue::Number(n.wrapping_neg()),
                };
            }
            _ => {}
        }
    }
    (value, 0)
}

/// Pure Safe Rust check for `E704`: whether a funcref variable name violates the
/// leading-capital rule (unscoped, non-autoload names must start with ASCII uppercase).
#[inline]
pub fn requires_capital_funcref_name(name: &[u8]) -> bool {
    let scoped = name.len() >= 2 && b"wbst".contains(&name[0]) && name[1] == b':';
    let first = if name.len() >= 2 && name[1] == b':' {
        name.get(2).copied().unwrap_or(0)
    } else {
        name.first().copied().unwrap_or(0)
    };
    let autoload = name.contains(&b'#');
    !scoped && !first.is_ascii_uppercase() && !autoload
}

/// Pure Safe Rust check for non-empty all-`'0'` ASCII strings (used by `tv_to_optval`).
#[inline]
pub fn is_all_zero_ascii(bytes: &[u8]) -> bool {
    !bytes.is_empty() && bytes.iter().all(|&b| b == b'0')
}

/// Pure Safe Rust partial-application arity reduction (`f_get(..., 'arity')`).
#[inline]
pub const fn adjust_partial_arity(required: i32, optional: i32, supplied: i32) -> (i32, i32) {
    if supplied >= required.wrapping_add(optional) {
        (0, 0)
    } else if supplied > required {
        (0, optional.wrapping_sub(supplied.wrapping_sub(required)))
    } else {
        (required.wrapping_sub(supplied), optional)
    }
}

/// Typed `find_some_match` mode (`match`, `matchend`, `matchlist`, `matchstr`, `matchstrpos`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(i32)]
pub enum MatchKind {
    Match = 0,
    MatchEnd = 1,
    MatchList = 2,
    MatchStr = 3,
    MatchStrPos = 4,
}

impl MatchKind {
    #[inline]
    pub const fn from_raw(raw: i32) -> Self {
        match raw {
            0 => Self::Match,
            1 => Self::MatchEnd,
            2 => Self::MatchList,
            3 => Self::MatchStr,
            4 => Self::MatchStrPos,
            _ => Self::MatchEnd,
        }
    }
}

#[inline]
const fn empty_callback() -> Callback {
    Callback {
        data: crate::value::CallbackPayload {
            pointer: ptr::null_mut(),
        },
        kind: CallbackKind::None as i32,
    }
}

#[inline]
const fn empty_autocmd_save() -> AutoCommandSave {
    AutoCommandSave {
        window_index: 0,
        window_handle: 0,
        new_window: 0,
        previous_window: 0,
        buffer: BufferReference {
            buffer: ptr::null_mut(),
            number: 0,
            free_count: 0,
        },
        tab_dir: ptr::null_mut(),
        global_dir: ptr::null_mut(),
        visual: false,
        prompt: 0,
    }
}

#[inline]
const fn empty_partial(name: *mut u8) -> Partial {
    Partial {
        refs: 0,
        copy_id: 0,
        name,
        func: ptr::null_mut(),
        auto: false,
        argc: 0,
        argv: ptr::null_mut(),
        dict: ptr::null_mut(),
    }
}

/// RAII guard that increments `emsg_off` on entry and decrements on drop.
struct EmsgOffGuard;

impl EmsgOffGuard {
    #[inline]
    fn enter() -> Self {
        reovim_base::editor_globals::add_emsg_off(1);
        Self
    }
}

impl Drop for EmsgOffGuard {
    #[inline]
    fn drop(&mut self) {
        reovim_base::editor_globals::add_emsg_off(-1);
    }
}

/// RAII guard that conditionally increments `emsg_skip` and restores on drop.
struct EmsgSkipGuard {
    active: bool,
}

impl EmsgSkipGuard {
    #[inline]
    fn enter(active: bool) -> Self {
        if active {
            reovim_base::editor_globals::add_emsg_skip(1);
        }
        Self { active }
    }
}

impl Drop for EmsgSkipGuard {
    #[inline]
    fn drop(&mut self) {
        if self.active {
            reovim_base::editor_globals::add_emsg_skip(-1);
        }
    }
}

/// RAII guard that temporarily overrides `p_cpo` with empty options and restores on drop.
struct CpoptionsGuard {
    saved: *mut u8,
}

impl CpoptionsGuard {
    #[inline]
    fn enter_empty() -> Self {
        // SAFETY: `p_cpo` is a main-thread global option pointer; `empty_option()` is static.
        let saved = unsafe {
            let slot = eval_host::cpoptions();
            let prev = *slot;
            *slot = eval_host::empty_option();
            prev
        };
        Self { saved }
    }
}

impl Drop for CpoptionsGuard {
    #[inline]
    fn drop(&mut self) {
        // SAFETY: restores the original `p_cpo` pointer saved by `enter_empty()`.
        unsafe {
            *eval_host::cpoptions() = self.saved;
        }
    }
}
use crate::text::reovim_text_skipwhite as whitespace;
#[inline]
fn is_evaluating(arg: Option<&EvalArg>) -> bool {
    arg.is_some_and(|a| a.flags & 1 != 0)
}
evaluation!(fill_evalarg_from_eap, reovim_fill_evalarg_from_eap, (e, arg: *mut EvalArg, command: *mut c_void, skip: bool) -> (), {
    // SAFETY: initialize the full context before borrowing optional command fields.
    unsafe {
        ptr::write(
            arg,
            EvalArg {
                flags: i32::from(!skip),
                ..EvalArg::parsing()
            },
        );
        if !command.is_null() && crate::value::expression::evaluator::vars::retired::reovim_evaluator_sourcing(command) {
            let ea = command.cast::<userfunc::ExCommand>();
            (*arg).getline = (*ea).getline;
            (*arg).cookie = (*ea).cookie;
        }
    }
});
evaluation!(clear_evalarg, reovim_clear_evalarg, (e, arg: *mut EvalArg, command: *mut c_void) -> (), {
    // SAFETY: transfer or release the owned source line exactly once.
    unsafe {
        if arg.is_null() {
            return;
        }
        let line = (*arg).tofree;
        if !line.is_null() {
            if command.is_null() {
                crate::allocation::xfree(line.cast());
            } else {
                let ea = command.cast::<userfunc::ExCommand>();
                crate::allocation::xfree((*ea).command_line_free.cast());
                (*ea).command_line_free = *(*ea).command_line;
                *(*ea).command_line = line;
            }
            (*arg).tofree = ptr::null_mut();
        }
    }
});
evaluation!(eval0, reovim_eval0, (e, arg: *mut u8, ret: *mut Value, command: *mut c_void, context: *mut EvalArg) -> i32, {
    // SAFETY: recursive kernels advance the borrowed source; errors retain original command boundaries.
    unsafe {
        let before = *crate::startup::globals_retired::did_emsg.get().cast::<i32>();
        let called = reovim_base::editor_globals::called_emsg();
        let mut p = whitespace(arg);
        let result = eval1(e, &mut p, ret, context);
        let trailing = result != 0 && !eval_host::ends_command(i32::from(*p));
        if result == 0 || trailing {
            if result != 0 {
                clear_value(ret);
            }
            if !crate::value::expression::evaluator::vars::retired::reovim_evaluator_aborting()
                && *crate::startup::globals_retired::did_emsg.get().cast::<i32>() == before
                && reovim_base::editor_globals::called_emsg()== called
            {
                (crate::value::typval_retired::reovim_value_string_error)(
                    if trailing { eval_host::trailing_arg() } else { eval_host::invexpr() },
                    if trailing { p } else { arg },
                );
            }
            if !command.is_null() && !p.is_null() {
                let next = eval_host::next_command(p);
                if !next.is_null() && *next != b'|' {
                    (*command.cast::<userfunc::ExCommand>()).next = next;
                }
            }
            return 0;
        }
        if !command.is_null() {
            (*command.cast::<userfunc::ExCommand>()).next = eval_host::next_command(p);
        }
        result
    }
});
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum SimpleFuncCallKind {
    Lua {
        name_start: usize,
        name_len: usize,
    },
    Regular {
        scan_start: usize,
        parens_off: usize,
    },
}

fn classify_simple_func_call(bytes: &[u8]) -> Option<SimpleFuncCallKind> {
    let offset = bytes.windows(2).position(|s| s == b"()")?;
    if !bytes[offset + 2..]
        .iter()
        .all(|b| matches!(b, b' ' | b'\t'))
    {
        return None;
    }
    if bytes.starts_with(b"v:lua.") {
        if offset > 6 {
            Some(SimpleFuncCallKind::Lua {
                name_start: 6,
                name_len: offset - 6,
            })
        } else {
            None
        }
    } else {
        let scan_start = if bytes.starts_with(b"<SNR>") {
            5 + skip_ascii_digits_bytes(&bytes[5..])
        } else {
            0
        };
        Some(SimpleFuncCallKind::Regular {
            scan_start,
            parens_off: offset,
        })
    }
}

evaluation!(may_call_simple_func, reovim_may_call_simple_func, (e, arg: *const u8, ret: *mut Value) -> i32, {
    // SAFETY: only the first empty-argument suffix is considered, as in strstr("()").
    unsafe {
        let bytes = std::ffi::CStr::from_ptr(arg.cast()).to_bytes();
        match classify_simple_func_call(bytes) {
            Some(SimpleFuncCallKind::Lua {
                name_start,
                name_len,
            }) => {
                let p = arg.add(name_start);
                let parens = arg.add(name_start + name_len);
                if parser::skip_luafunc_name(e, p) == parens {
                    return eval_host::simple_lua(p, name_len, ret);
                }
            }
            Some(SimpleFuncCallKind::Regular {
                scan_start,
                parens_off,
            }) => {
                let p = arg.add(scan_start);
                let parens = arg.add(parens_off);
                if to_name_end(&e.expression, p, true) == parens {
                    return eval_host::simple_func(arg, parens_off, ret);
                }
            }
            None => {}
        }
        2
    }
});
evaluation!(eval0_simple_funccal, reovim_eval0_simple_funccal, (e, arg: *mut u8, ret: *mut Value, command: *mut c_void, context: *mut EvalArg) -> i32, {
    // SAFETY: NOTDONE alone falls back to the parser; actual errors stay errors.
    unsafe {
        let result = may_call_simple_func(e, arg, ret);
        if result == 2 {
            eval0(e, arg, ret, command, context)
        } else {
            result
        }
    }
});
evaluation!(eval1, reovim_eval1, (e, arg: *mut *mut u8, ret: *mut Value, context: *mut EvalArg) -> i32, {
    // SAFETY: recursive ternary parsing restores flags and transfers only the selected value.
    unsafe {
        ptr::write_bytes(ret, 0, 1);
        if eval2(e, arg, ret, context) == 0 {
            return 0;
        }
        if **arg != b'?' {
            return 1;
        }
        let falsy = *(*arg).add(1) == b'?';
        let mut local = EvalArg::parsing();
        let used = if context.is_null() {
            &mut local
        } else {
            context
        };
        let flags = (*used).flags;
        let evaluate = flags & 1 != 0;
        let mut result = false;
        if evaluate {
            let mut error = false;
            result = if falsy {
                value_bool(ret)
            } else {
                value_number(ret, &mut error) != 0
            };
            if error || !falsy || !result {
                clear_value(ret);
            }
            if error {
                return 0;
            }
        }
        *arg = whitespace((*arg).add(if falsy { 2 } else { 1 }));
        (*used).flags = if if falsy { !result } else { result } {
            flags
        } else {
            flags & !1
        };
        let mut second = empty_value();
        if eval1(e, arg, &mut second, used) == 0 {
            (*used).flags = flags;
            return 0;
        }
        if !falsy || !result {
            *ret = second;
        }
        if !falsy {
            if **arg != b':' {
                (crate::value::typval_retired::reovim_value_message)(c"E109: Missing ':' after '?'".as_ptr().cast());
                if evaluate && result {
                    clear_value(ret);
                }
                (*used).flags = flags;
                return 0;
            }
            *arg = whitespace((*arg).add(1));
            (*used).flags = if !result { flags } else { flags & !1 };
            if eval1(e, arg, &mut second, used) == 0 {
                if evaluate && result {
                    clear_value(ret);
                }
                (*used).flags = flags;
                return 0;
            }
            if evaluate && !result {
                *ret = second;
            }
        }
        if context.is_null() {
            clear_evalarg(e, &mut local, ptr::null_mut());
        } else {
            (*context).flags = flags;
        }
        1
    }
});
#[inline]
unsafe fn eval_logical<const AND: bool>(
    e: &EvaluatorFrame,
    arg: *mut *mut u8,
    ret: *mut Value,
    context: *mut EvalArg,
) -> i32 {
    // SAFETY: short circuit disables evaluation only, still parsing every operand.
    unsafe {
        let parse = if AND { eval4 } else { eval3 };
        if parse(e, arg, ret, context) == 0 {
            return 0;
        }
        let op = if AND { b'&' } else { b'|' };
        let mut p = *arg;
        if *p != op || *p.add(1) != op {
            return 1;
        }
        let mut local = EvalArg::parsing();
        let used = if context.is_null() {
            &mut local
        } else {
            context
        };
        let flags = (*used).flags;
        let evaluate = flags & 1 != 0;
        let mut result = AND;
        if evaluate {
            let mut error = false;
            let n = value_number(ret, &mut error);
            result = n != 0;
            clear_value(ret);
            if error {
                return 0;
            }
        }
        while *p == op && *p.add(1) == op {
            *arg = whitespace((*arg).add(2));
            (*used).flags = if result == AND { flags } else { flags & !1 };
            let mut second = empty_value();
            // Preserve the original failure exit: flags are restored on success only.
            if parse(e, arg, &mut second, used) == 0 {
                return 0;
            }
            if evaluate && result == AND {
                let mut error = false;
                result = value_number(&second, &mut error) != 0;
                clear_value(&mut second);
                if error {
                    return 0;
                }
            }
            if evaluate {
                (*ret).kind = NUMBER;
                (*ret).data.number = i64::from(result);
            }
            p = *arg;
        }
        if context.is_null() {
            clear_evalarg(e, &mut local, ptr::null_mut());
        } else {
            (*context).flags = flags;
        }
        1
    }
}
evaluation!(eval2, reovim_eval2, (e, arg: *mut *mut u8, ret: *mut Value, context: *mut EvalArg) -> i32, {
    // SAFETY: shared traversal specializes OR once before entering its loop.
    unsafe { eval_logical::<false>(e, arg, ret, context) }
});
evaluation!(eval3, reovim_eval3, (e, arg: *mut *mut u8, ret: *mut Value, context: *mut EvalArg) -> i32, {
    // SAFETY: shared traversal specializes AND once before entering its loop.
    unsafe { eval_logical::<true>(e, arg, ret, context) }
});
evaluation!(eval4, reovim_eval4, (e, arg: *mut *mut u8, ret: *mut Value, context: *mut EvalArg) -> i32, {
    // SAFETY: operator suffixes preserve locale-aware name boundaries and case options.
    unsafe {
        if eval5(e, arg, ret, context) == 0 {
            return 0;
        }
        let p = *arg;
        let bytes = core::ffi::CStr::from_ptr(p.cast()).to_bytes();
        let Some(parsed) = parse_compare_op(bytes) else {
            return 1;
        };
        let ic = match parsed.case_override {
            CaseOverride::Ignore => true,
            CaseOverride::Match => false,
            CaseOverride::Default => *eval_host::ignorecase() != 0,
        };
        *arg = whitespace(p.add(parsed.len));
        let mut second = empty_value();
        if eval5(e, arg, &mut second, context) == 0 {
            clear_value(ret);
            return 0;
        }
        if is_evaluating(context.as_ref()) {
            let result = typval_compare(e, ret, &mut second, parsed.op as i32, ic);
            clear_value(&mut second);
            return result;
        }
        1
    }
});
evaluation!(eval5, reovim_eval5, (e, arg: *mut *mut u8, ret: *mut Value, context: *mut EvalArg) -> i32, {
    // SAFETY: validation precedes parsing RHS when its side effects must be suppressed.
    unsafe {
        if eval6(e, arg, ret, context, false) == 0 {
            return 0;
        }
        loop {
            let op = **arg;
            if !matches!(op, b'+' | b'-' | b'.') {
                break;
            }
            let evaluate = is_evaluating(context.as_ref());
            if (op != b'+' || !matches!((*ret).kind, LIST | BLOB))
                && (op == b'.' || (*ret).kind != FLOAT)
                && evaluate
                && (if op == b'.' {
                    !tv_check_str(&e.expression, ret)
                } else {
                    !tv_check_num(&e.expression, ret)
                })
            {
                clear_value(ret);
                return 0;
            }
            *arg = whitespace((*arg).add(if op == b'.' && *(*arg).add(1) == b'.' {
                2
            } else {
                1
            }));
            let mut second = empty_value();
            if eval6(e, arg, &mut second, context, op == b'.') == 0 {
                clear_value(ret);
                return 0;
            }
            if evaluate {
                let rhs = &mut second;
                let result = if op == b'.' {
                    eval_concat_str(&e.expression, ret, rhs)
                } else if op == b'+' && (*ret).kind == BLOB && rhs.kind == BLOB {
                    eval_addblob(&e.expression, ret, rhs);
                    1
                } else if op == b'+' && (*ret).kind == LIST && rhs.kind == LIST {
                    eval_addlist(&e.expression, ret, rhs)
                } else {
                    eval_addsub_number(e, ret, rhs, i32::from(op))
                };
                if result == 0 {
                    return 0;
                }
                clear_value(rhs);
            }
        }
        1
    }
});
evaluation!(eval6, reovim_eval6, (e, arg: *mut *mut u8, ret: *mut Value, context: *mut EvalArg, want_string: bool) -> i32, {
    // SAFETY: recursive syntax and arithmetic share the same borrowed Rust frame.
    unsafe {
        if parser::eval7(e, arg, ret, context, want_string) == 0 {
            return 0;
        }
        while matches!(**arg, b'*' | b'/' | b'%') {
            let op = **arg;
            let evaluate = is_evaluating(context.as_ref());
            *arg = whitespace((*arg).add(1));
            let mut second = empty_value();
            if parser::eval7(e, arg, &mut second, context, false) == 0 {
                return 0;
            }
            if evaluate && eval_multdiv_number(e, ret, &mut second, i32::from(op)) == 0 {
                return 0;
            }
        }
        1
    }
});
evaluation!(eval_addsub_number, reovim_eval_addsub_number, (e, a: *mut Value, b: *mut Value, op: i32) -> i32, {
    // SAFETY: active number fields are captured before clearing owned inputs; integer arithmetic wraps.
    unsafe {
        let mut error = false;
        let mut fa = 0.0;
        let mut fb = 0.0;
        let na;
        if (*a).kind == FLOAT {
            fa = (*a).data.float;
            na = 0;
        } else {
            na = value_number(a, &mut error);
            if error {
                clear_value(a);
                clear_value(b);
                return 0;
            }
            if (*b).kind == FLOAT {
                fa = na as f64;
            }
        }
        let nb;
        if (*b).kind == FLOAT {
            fb = (*b).data.float;
            nb = 0;
        } else {
            nb = value_number(b, &mut error);
            if error {
                clear_value(a);
                clear_value(b);
                return 0;
            }
            if (*a).kind == FLOAT {
                fb = nb as f64;
            }
        }
        clear_value(a);
        if (*a).kind == FLOAT || (*b).kind == FLOAT {
            (*a).kind = FLOAT;
            (*a).data.float = if op == i32::from(b'+') {
                fa + fb
            } else {
                fa - fb
            };
        } else {
            (*a).kind = NUMBER;
            (*a).data.number = if op == i32::from(b'+') {
                na.wrapping_add(nb)
            } else {
                na.wrapping_sub(nb)
            };
        }
        1
    }
});
evaluation!(eval_multdiv_number, reovim_eval_multdiv_number, (e, a: *mut Value, b: *mut Value, op: i32) -> i32, {
    // SAFETY: cleanup and float-error order match C, including explicit signed division sentinels.
    unsafe {
        let mut error = false;
        let mut floating = (*a).kind == FLOAT;
        let mut fa = if floating { (*a).data.float } else { 0.0 };
        let na = if floating {
            0
        } else {
            value_number(a, &mut error)
        };
        clear_value(a);
        if error {
            clear_value(b);
            return 0;
        }
        let nb;
        let fb;
        if (*b).kind == FLOAT {
            if !floating {
                fa = na as f64;
                floating = true;
            }
            fb = (*b).data.float;
            nb = 0;
        } else {
            nb = value_number(b, &mut error);
            clear_value(b);
            if error {
                return 0;
            }
            fb = if floating { nb as f64 } else { 0.0 };
        }
        if floating {
            fa = match op {
                42 => fa * fb,
                47 => {
                    if fb == 0.0 {
                        if fa == 0.0 {
                            f64::NAN
                        } else if fa > 0.0 {
                            f64::INFINITY
                        } else {
                            f64::NEG_INFINITY
                        }
                    } else {
                        fa / fb
                    }
                }
                _ => {
                    (crate::value::typval_retired::reovim_value_message)(c"E804: Cannot use '%' with Float".as_ptr().cast());
                    return 0;
                }
            };
            (*a).kind = FLOAT;
            (*a).data.float = fa;
        } else {
            (*a).kind = NUMBER;
            (*a).data.number = match op {
                42 => na.wrapping_mul(nb),
                47 => vim_num_divide(na, nb),
                _ => vim_num_modulus(na, nb),
            };
        }
        1
    }
});
evaluation!(eval7_leader, reovim_eval7_leader, (e, ret: *mut Value, numeric_only: bool, start: *const u8, end: *mut *const u8) -> i32, {
    // SAFETY: reverse traversal stops within the original source span, preserving float-to-bool behavior.
    unsafe {
        let p = *end;
        let mut error = false;
        let initial = if (*ret).kind == FLOAT {
            UnaryValue::Float((*ret).data.float)
        } else {
            let n = value_number(ret, &mut error);
            if error {
                clear_value(ret);
                *end = p;
                return 0;
            }
            UnaryValue::Number(n)
        };
        let len = if p > start {
            p.offset_from(start) as usize
        } else {
            0
        };
        let leaders = core::slice::from_raw_parts(start, len);
        let (result, remaining) = apply_unary_leaders(leaders, initial, numeric_only);
        clear_value(ret);
        match result {
            UnaryValue::Float(f) => {
                (*ret).kind = FLOAT;
                (*ret).data.float = f;
            }
            UnaryValue::Number(n) => {
                (*ret).kind = NUMBER;
                (*ret).data.number = n;
            }
        }
        *end = start.add(remaining);
        1
    }
});
evaluation!(check_can_index, reovim_check_can_index, (e, ret: *mut Value, evaluate: bool, verbose: bool) -> i32, {
    // SAFETY: only initialized type metadata is needed for validation.
    unsafe {
        let message = match (*ret).kind {
            FUNC | PARTIAL => eval_host::index_funcref(),
            FLOAT => eval_host::index_float(),
            BOOL | SPECIAL => eval_host::index_special(),
            UNKNOWN => {
                if !evaluate {
                    return 1;
                }
                (crate::value::typval_retired::reovim_value_message)(eval_host::index_special());
                return 0;
            }
            _ => return 1,
        };
        if verbose {
            (crate::value::typval_retired::reovim_value_message)(message);
        }
        0
    }
});
evaluation!(eval_env_var, reovim_eval_env_var, (e, arg: *mut *mut u8, ret: *mut Value, evaluate: i32) -> i32, {
    // SAFETY: environment name terminator is restored after owned expansion services return.
    unsafe {
        *arg = (*arg).add(1);
        let name = *arg;
        let len = get_env_len(&e.expression, arg.cast());
        if evaluate != 0 {
            if len == 0 {
                return 0;
            }
            let last = *name.add(len as usize);
            *name.add(len as usize) = 0;
            let mut string = eval_host::getenv(name);
            if string.is_null() || *string == 0 {
                crate::allocation::xfree(string.cast());
                string = crate::value::expression::evaluator::vars::retired::reovim_evaluator_expand_env(name.sub(1));
                if !string.is_null() && *string == b'$' {
                    crate::allocation::xfree(string.cast());
                    string = ptr::null_mut();
                }
            }
            *name.add(len as usize) = last;
            (*ret).kind = STRING;
            (*ret).data.string = string;
            (*ret).lock = 0;
        }
        1
    }
});
evaluation!(eval_number, reovim_eval_number, (e, arg: *mut *mut u8, ret: *mut Value, evaluate: bool, want_string: bool) -> i32, {
    // SAFETY: strict float grammar and blob hex pairs preserve failure/advance semantics.
    unsafe {
        let bytes = core::ffi::CStr::from_ptr((*arg).cast()).to_bytes();
        // Float lookahead is unused when concatenation requires an integer.
        let floating = !want_string && looks_like_float_literal(bytes);
        if floating {
            let mut f = 0.0;
            *arg = (*arg).add(string2float(&e.expression, *arg, &mut f));
            if evaluate {
                (*ret).kind = FLOAT;
                (*ret).data.float = f;
            }
        } else if bytes.len() >= 2 && bytes[0] == b'0' && matches!(bytes[1], b'z' | b'Z') {
            match parse_blob_hex_literal(&bytes[2..], evaluate) {
                None => {
                    if evaluate {
                        (crate::value::typval_retired::reovim_value_message)(
                            c"E973: Blob literal should have an even number of hex characters"
                                .as_ptr()
                                .cast(),
                        );
                    }
                    return 0;
                }
                Some((decoded, consumed)) => {
                    if evaluate {
                        let blob = blob_alloc();
                        for byte in decoded {
                            garray::reovim_ga_append(ptr::addr_of_mut!((*blob).array), byte);
                        }
                        blob_set_ret(ret, blob);
                    }
                    *arg = (*arg).add(2 + consumed);
                }
            }
        } else if bytes.first().is_some_and(u8::is_ascii_digit)
            && !bytes
                .get(1)
                .is_some_and(|&b| b.is_ascii_alphanumeric() || b == b'\'')
        {
            // No prefix, separator or overflow is possible for a single decimal digit.
            if evaluate {
                (*ret).kind = NUMBER;
                (*ret).data.number = i64::from(bytes[0] - b'0');
            }
            *arg = (*arg).add(1);
        } else {
            let mut len = 0;
            let mut n = 0;
            crate::text::reovim_text_str2nr(
                *arg,
                ptr::null_mut(),
                &mut len,
                15,
                &mut n,
                ptr::null_mut(),
                0,
                true,
                ptr::null_mut(),
            );
            if len == 0 {
                if evaluate {
                    (crate::value::typval_retired::reovim_value_string_error)(eval_host::invexpr(), *arg);
                }
                return 0;
            }
            *arg = (*arg).add(len as usize);
            if evaluate {
                (*ret).kind = NUMBER;
                (*ret).data.number = n;
            }
        }
        1
    }
});
evaluation!(skip_expr, reovim_skip_expr, (e, arg: *mut *mut u8, context: *mut EvalArg) -> i32, {
    // SAFETY: parsing receives NULL context but preserves the caller's flag storage.
    unsafe {
        let flags = if context.is_null() {
            0
        } else {
            (*context).flags
        };
        if !context.is_null() {
            (*context).flags &= !1;
        }
        *arg = whitespace(*arg);
        let mut ret = empty_value();
        let result = eval1(e, arg, &mut ret, ptr::null_mut());
        if !context.is_null() {
            (*context).flags = flags;
        }
        result
    }
});
evaluation!(typval2string, reovim_typval2string, (e, tv: *mut Value, join: bool) -> *mut u8, {
    // SAFETY: returned storage is owned; list joining includes the original final newline.
    unsafe {
        if join && (*tv).kind == LIST {
            let mut ga = empty_byte_garray(80);
            let list = (*tv).data.list;
            if !list.is_null() {
                tv_list_join(&e.expression, &mut ga, list, c"\n".as_ptr().cast());
                if list_len(list) > 0 {
                    garray::reovim_ga_append(&mut ga, b'\n');
                }
            }
            garray::reovim_ga_append(&mut ga, 0);
            ga.data
        } else if matches!((*tv).kind, LIST | DICT) {
            eval_host::encode_string(tv, ptr::null_mut())
        } else {
            let mut buf = [0u8; 65];
            let s = value_string(tv, buf.as_mut_ptr());
            duplicate(
                if s.is_null() { crate::value::host::empty() } else { s },
                garray::string_len(if s.is_null() { crate::value::host::empty() } else { s }),
            )
        }
    }
});
#[repr(C)]
pub struct RegMatch {
    program: *mut c_void,
    start: [*mut u8; 10],
    end: [*mut u8; 10],
    column: i32,
    ignorecase: bool,
}

impl RegMatch {
    /// Creates a zeroed `RegMatch` bound to `program` with the given case-sensitivity.
    pub const fn new(program: *mut c_void, ignorecase: bool) -> Self {
        Self {
            program,
            start: [ptr::null_mut(); 10],
            end: [ptr::null_mut(); 10],
            column: 0,
            ignorecase,
        }
    }
}

impl Default for RegMatch {
    fn default() -> Self {
        Self::new(ptr::null_mut(), false)
    }
}
evaluation!(eval1_emsg, reovim_eval1_emsg, (e, arg: *mut *mut u8, ret: *mut Value, command: *mut c_void) -> i32, {
    // SAFETY: context owns temporary source lines; diagnostics are emitted only when none were raised.
    unsafe {
        let start = *arg;
        let before = *crate::startup::globals_retired::did_emsg.get().cast::<i32>();
        let called = reovim_base::editor_globals::called_emsg();
        let mut context = EvalArg::parsing();
        fill_evalarg_from_eap(
            e,
            &mut context,
            command,
            !command.is_null() && (*command.cast::<userfunc::ExCommand>()).skip != 0,
        );
        let result = eval1(e, arg, ret, &mut context);
        if result == 0
            && !crate::value::expression::evaluator::vars::retired::reovim_evaluator_aborting()
            && *crate::startup::globals_retired::did_emsg.get().cast::<i32>() == before
            && reovim_base::editor_globals::called_emsg()== called
        {
            (crate::value::typval_retired::reovim_value_string_error)(eval_host::invexpr(), start);
        }
        clear_evalarg(e, &mut context, command);
        result
    }
});
evaluation!(eval_lit_string, reovim_eval_lit_string, (e, arg: *mut *mut u8, ret: *mut Value, evaluate: bool, interpolate: bool) -> i32, {
    // SAFETY: two passes preserve original grapheme boundaries and doubled punctuation reduction.
    unsafe {
        let mut reduce = if interpolate { -1isize } else { 0 };
        let off = usize::from(!interpolate);
        let mut p = (*arg).add(off);
        while *p != 0 {
            if *p == b'\'' {
                if *p.add(1) != b'\'' {
                    break;
                }
                reduce += 1;
                p = p.add(1);
            } else if interpolate {
                if *p == b'{' {
                    if *p.add(1) != b'{' {
                        break;
                    }
                    p = p.add(1);
                    reduce += 1;
                } else if *p == b'}' {
                    p = p.add(1);
                    if *p != b'}' {
                        (crate::value::typval_retired::reovim_value_string_error)(eval_host::stray_curly(), *arg);
                        return 0;
                    }
                    reduce += 1;
                }
            }
            p = p.add(cluster(&e.expression, p));
        }
        if *p != b'\'' && !(interpolate && *p == b'{') {
            (crate::value::typval_retired::reovim_value_string_error)(c"E115: Missing quote: %s".as_ptr().cast(), *arg);
            return 0;
        }
        if !evaluate {
            *arg = p.add(off);
            return 1;
        }
        let string = crate::value::expression::evaluator::retired::hosts::xmalloc((p.offset_from(*arg) - reduce) as usize);
        (*ret).kind = STRING;
        (*ret).data.string = string;
        if reduce == if interpolate { -1 } else { 0 } {
            let start = (*arg).add(off);
            let len = p.offset_from(start) as usize;
            ptr::copy_nonoverlapping(start, string, len);
            *string.add(len) = 0;
            *arg = p.add(off);
            return 1;
        }
        let mut dest = string;
        p = (*arg).add(off);
        while *p != 0 {
            if *p == b'\'' {
                if *p.add(1) != b'\'' {
                    break;
                }
                p = p.add(1);
            } else if interpolate && matches!(*p, b'{' | b'}') {
                if *p == b'{' && *p.add(1) != b'{' {
                    break;
                }
                p = p.add(1);
            }
            let len = cluster(&e.expression, p);
            ptr::copy_nonoverlapping(p, dest, len);
            p = p.add(len);
            dest = dest.add(len);
        }
        *dest = 0;
        *arg = p.add(off);
        1
    }
});
evaluation!(eval_list, reovim_eval_list, (e, arg: *mut *mut u8, ret: *mut Value, context: *mut EvalArg) -> i32, {
    // SAFETY: unlinked parsed values transfer ownership only after success; failures release the partial list.
    unsafe {
        let evaluate = is_evaluating(context.as_ref());
        let list = if evaluate {
            list_alloc(-2)
        } else {
            ptr::null_mut()
        };
        *arg = whitespace((*arg).add(1));
        let mut failed = false;
        while **arg != b']' && **arg != 0 {
            let mut tv = empty_value();
            if eval1(e, arg, &mut tv, context) == 0 {
                failed = true;
                break;
            }
            if evaluate {
                tv.lock = 0;
                list_append_owned(list, tv);
            }
            let comma = **arg == b',';
            if comma {
                *arg = whitespace((*arg).add(1));
            }
            if **arg == b']' {
                break;
            }
            if !comma {
                (crate::value::typval_retired::reovim_value_string_error)(c"E696: Missing comma in List: %s".as_ptr().cast(), *arg);
                failed = true;
                break;
            }
        }
        if !failed && **arg != b']' {
            (crate::value::typval_retired::reovim_value_string_error)(eval_host::list_end(), *arg);
            failed = true;
        }
        if failed {
            if evaluate {
                list_free(list);
            }
            return 0;
        }
        *arg = whitespace((*arg).add(1));
        if evaluate {
            (*ret).kind = LIST;
            (*ret).data.list = list;
            (*list).refs += 1;
        }
        1
    }
});
evaluation!(eval_dict, reovim_eval_dict, (e, arg: *mut *mut u8, ret: *mut Value, context: *mut EvalArg, literal: bool) -> i32, {
    // SAFETY: probe curly expressions without evaluation, then move parsed values into C-owned hash items.
    unsafe {
        let evaluate = is_evaluating(context.as_ref());
        let mut curly = whitespace((*arg).add(1));
        let mut tv = Value {
            kind: UNKNOWN,
            lock: 0,
            data: Payload { number: 0 },
        };
        if *curly != b'}'
            && !literal
            && eval1(e, &mut curly, &mut tv, ptr::null_mut()) != 0
            && *whitespace(curly) == b'}'
        {
            return 2;
        }
        let dict = if evaluate {
            dict_alloc()
        } else {
            ptr::null_mut()
        };
        tv.kind = UNKNOWN;
        let mut keytv = Value {
            kind: UNKNOWN,
            lock: 0,
            data: Payload { number: 0 },
        };
        *arg = whitespace((*arg).add(1));
        let mut failed = false;
        while **arg != b'}' && **arg != 0 {
            let parsed = if literal {
                get_literal_key(&e.expression, arg, &mut keytv)
            } else {
                eval1(e, arg, &mut keytv, context)
            };
            if parsed == 0 {
                failed = true;
                break;
            }
            if **arg != b':' {
                (crate::value::typval_retired::reovim_value_string_error)(
                    c"E720: Missing colon in Dictionary: %s".as_ptr().cast(),
                    *arg,
                );
                clear_value(&mut keytv);
                failed = true;
                break;
            }
            let mut buf = [0u8; 65];
            let key = if evaluate {
                value_string(&keytv, buf.as_mut_ptr())
            } else {
                ptr::null()
            };
            if evaluate && key.is_null() {
                clear_value(&mut keytv);
                failed = true;
                break;
            }
            *arg = whitespace((*arg).add(1));
            if eval1(e, arg, &mut tv, context) == 0 {
                clear_value(&mut keytv);
                failed = true;
                break;
            }
            if evaluate {
                if !dict_find(dict, key, -1).is_null() {
                    (crate::value::typval_retired::reovim_value_string_error)(
                        c"E721: Duplicate key in Dictionary: \"%s\"".as_ptr().cast(),
                        key,
                    );
                    clear_value(&mut keytv);
                    clear_value(&mut tv);
                    failed = true;
                    break;
                }
                let item = dict_item_alloc(key, garray::string_len(key));
                ptr::copy_nonoverlapping(&tv, ptr::addr_of_mut!((*item).value), 1);
                (*item).value.lock = 0;
                if dict_add(dict, item) == 0 {
                    dict_item_free(item);
                }
            }
            clear_value(&mut keytv);
            let comma = **arg == b',';
            if comma {
                *arg = whitespace((*arg).add(1));
            }
            if **arg == b'}' {
                break;
            }
            if !comma {
                (crate::value::typval_retired::reovim_value_string_error)(
                    c"E722: Missing comma in Dictionary: %s".as_ptr().cast(),
                    *arg,
                );
                failed = true;
                break;
            }
        }
        if !failed && **arg != b'}' {
            (crate::value::typval_retired::reovim_value_string_error)(
                c"E723: Missing end of Dictionary '}': %s".as_ptr().cast(),
                *arg,
            );
            failed = true;
        }
        if failed {
            if !dict.is_null() {
                dict_free(dict);
            }
            return 0;
        }
        *arg = whitespace((*arg).add(1));
        if evaluate {
            (*ret).kind = DICT;
            (*ret).data.dict = dict;
            (*dict).refs += 1;
        }
        1
    }
});
evaluation!(eval_interp_string, reovim_eval_interp_string, (e, arg: *mut *mut u8, ret: *mut Value, evaluate: bool) -> i32, {
    // SAFETY: segments own strings until appended; preserve C's final OK even after a segment diagnostic.
    unsafe {
        let mut ga = empty_byte_garray(80);
        *arg = (*arg).add(1);
        let quote = **arg;
        *arg = (*arg).add(1);
        let mut result;
        loop {
            let mut tv = empty_value();
            result = if quote == b'"' {
                parser::eval_string(e, arg, &mut tv, evaluate, true)
            } else {
                eval_lit_string(e, arg, &mut tv, evaluate, true)
            };
            if result == 0 {
                break;
            }
            if evaluate {
                let s = tv.data.string;
                garray::concat(&mut ga, s, garray::string_len(s));
                clear_value(&mut tv);
            }
            if **arg != b'{' {
                *arg = (*arg).add(1);
                break;
            }
            let next = eval_host::interp_expr(*arg, &mut ga, evaluate);
            if next.is_null() {
                result = 0;
                break;
            }
            *arg = next;
        }
        (*ret).kind = STRING;
        if result != 0 && evaluate {
            garray::reovim_ga_append(&mut ga, 0);
        }
        (*ret).data.string = ga.data;
        1
    }
});
evaluation!(eval_expr_partial, reovim_eval_expr_partial, (e, expr: *const Value, argv: *mut Value, argc: i32, ret: *mut Value) -> i32, {
    // SAFETY: a validated partial stays borrowed during C function dispatch.
    unsafe {
        let partial = (*expr).data.pointer.cast::<Partial>();
        if partial.is_null() {
            return 0;
        }
        let name = partial_name(e, partial);
        if name.is_null() || *name == 0 {
            return 0;
        }
        let mut call = FuncExec {
            partial,
            ..FuncExec::evaluated()
        };
        i32::from(eval_host::call_func(name, -1, ret, argc, argv, &mut call) != 0)
    }
});
evaluation!(eval_expr_func, reovim_eval_expr_func, (e, expr: *const Value, argv: *mut Value, argc: i32, ret: *mut Value) -> i32, {
    // SAFETY: union selection and checked string conversion precede function dispatch.
    unsafe {
        let mut buf = [0u8; 65];
        let name = if (*expr).kind == FUNC {
            (*expr).data.string
        } else {
            value_string(expr, buf.as_mut_ptr()).cast_mut()
        };
        if name.is_null() || *name == 0 {
            return 0;
        }
        let mut call = FuncExec::evaluated();
        i32::from(eval_host::call_func(name, -1, ret, argc, argv, &mut call) != 0)
    }
});
evaluation!(eval_expr_string, reovim_eval_expr_string, (e, expr: *const Value, ret: *mut Value) -> i32, {
    // SAFETY: string storage stays live through parsing and trailing-character checks.
    unsafe {
        let mut buf = [0u8; 65];
        let s = value_string(expr, buf.as_mut_ptr());
        if s.is_null() {
            return 0;
        }
        let mut p = whitespace(s.cast_mut());
        if eval1_emsg(e, &mut p, ret, ptr::null_mut()) == 0 {
            return 0;
        }
        if *whitespace(p) != 0 {
            clear_value(ret);
            (crate::value::typval_retired::reovim_value_string_error)(eval_host::invexpr(), p);
            return 0;
        }
        1
    }
});
evaluation!(eval_expr_typval, reovim_eval_expr_typval, (e, expr: *const Value, want_func: bool, argv: *mut Value, argc: i32, ret: *mut Value) -> i32, {
    // SAFETY: dispatch preserves partial precedence over the want-function flag.
    unsafe {
        if (*expr).kind == PARTIAL {
            eval_expr_partial(e, expr, argv, argc, ret)
        } else if (*expr).kind == FUNC || want_func {
            eval_expr_func(e, expr, argv, argc, ret)
        } else {
            eval_expr_string(e, expr, ret)
        }
    }
});
evaluation!(eval_expr_valid_arg, reovim_eval_expr_valid_arg, (_e, tv: *const Value) -> bool, {
    // SAFETY: only a string's active member is examined for empty expressions.
    unsafe {
        (*tv).kind != UNKNOWN
            && ((*tv).kind != STRING || (!(*tv).data.string.is_null() && *(*tv).data.string != 0))
    }
});
evaluation!(eval_expr_to_bool, reovim_eval_expr_to_bool, (e, expr: *const Value, error: *mut bool) -> bool, {
    // SAFETY: result ownership is released after checked number conversion.
    unsafe {
        let mut argv = empty_value();
        let mut ret = empty_value();
        if eval_expr_typval(e, expr, false, &mut argv, 0, &mut ret) == 0 {
            *error = true;
            return false;
        }
        let result = value_number(&ret, error) != 0;
        clear_value(&mut ret);
        result
    }
});
evaluation!(eval_to_number, reovim_eval_to_number, (e, expr: *mut u8, simple: bool) -> i64, {
    // SAFETY: suppression counter covers both fast dispatch and parsing via RAII guard.
    unsafe {
        let mut ret = empty_value();
        let mut p = whitespace(expr);
        let _emsg_off = EmsgOffGuard::enter();
        let mut result = if simple {
            may_call_simple_func(e, expr, &mut ret)
        } else {
            2
        };
        if result == 2 {
            result = eval1(e, &mut p, &mut ret, eval_host::evaluate_context());
        }
        if result == 0 {
            -1
        } else {
            let n = value_number(&ret, ptr::null_mut());
            clear_value(&mut ret);
            n
        }
    }
});
evaluation!(eval_to_bool, reovim_eval_to_bool, (e, arg: *mut u8, error: *mut bool, command: *mut c_void, skip: bool, simple: bool) -> bool, {
    // SAFETY: skip suppresses evaluation while retaining syntax diagnostics and next-command handling.
    unsafe {
        let mut ret = empty_value();
        let mut context = EvalArg::parsing();
        fill_evalarg_from_eap(e, &mut context, command, skip);
        let boolean = {
            let _emsg_skip = EmsgSkipGuard::enter(skip);
            let result = if simple {
                eval0_simple_funccal(e, arg, &mut ret, command, &mut context)
            } else {
                eval0(e, arg, &mut ret, command, &mut context)
            };
            let mut boolean = false;
            *error = result == 0;
            if result != 0 && !skip {
                boolean = value_number(&ret, error) != 0;
                clear_value(&mut ret);
            }
            boolean
        };
        clear_evalarg(e, &mut context, command);
        boolean
    }
});
evaluation!(eval_to_string_eap, reovim_eval_to_string_eap, (e, arg: *mut u8, join: bool, command: *mut c_void, simple: bool) -> *mut u8, {
    // SAFETY: evaluation context owns only its source line; returned string retains separate ownership.
    unsafe {
        let mut ret = empty_value();
        let mut context = EvalArg::parsing();
        fill_evalarg_from_eap(
            e,
            &mut context,
            command,
            !command.is_null() && (*command.cast::<userfunc::ExCommand>()).skip != 0,
        );
        let result = if simple {
            eval0_simple_funccal(e, arg, &mut ret, ptr::null_mut(), &mut context)
        } else {
            eval0(e, arg, &mut ret, ptr::null_mut(), &mut context)
        };
        let string = if result == 0 {
            ptr::null_mut()
        } else {
            let s = typval2string(e, &mut ret, join);
            clear_value(&mut ret);
            s
        };
        clear_evalarg(e, &mut context, ptr::null_mut());
        string
    }
});
evaluation!(eval_to_string_skip, reovim_eval_to_string_skip, (e, arg: *mut u8, command: *mut c_void, skip: bool) -> *mut u8, {
    // SAFETY: suppressed parse never reads an unevaluated value; live values are duplicated before release.
    unsafe {
        let mut ret = empty_value();
        let mut context = EvalArg::parsing();
        fill_evalarg_from_eap(e, &mut context, command, skip);
        let string = {
            let _emsg_skip = EmsgSkipGuard::enter(skip);
            let result = eval0(e, arg, &mut ret, command, &mut context);
            if result == 0 || skip {
                ptr::null_mut()
            } else {
                let mut buf = [0u8; 65];
                let p = value_string(&ret, buf.as_mut_ptr());
                let p = if p.is_null() { crate::value::host::empty() } else { p };
                let s = duplicate(p, garray::string_len(p));
                clear_value(&mut ret);
                s
            }
        };
        clear_evalarg(e, &mut context, command);
        string
    }
});
evaluation!(partial_name, reovim_partial_name, (e, partial: *mut Partial) -> *mut u8, {
    // SAFETY: partial and function storage remain alive for the borrowed name.
    unsafe {
        if !partial.is_null() {
            if !(*partial).name.is_null() {
                return (*partial).name;
            }
            if !(*partial).func.is_null() {
                return ptr::addr_of!((*(*partial).func.cast::<userfunc::Function>()).name)
                    .cast::<u8>()
                    .cast_mut();
            }
        }
        crate::value::host::empty().cast_mut()
    }
});
evaluation!(partial_free, reovim_partial_free, (e, partial: *mut Partial) -> (), {
    // SAFETY: owned argument array, dictionary and function references are released before the partial.
    unsafe {
        if (*partial).argc > 0 && !(*partial).argv.is_null() {
            let argv = core::slice::from_raw_parts_mut((*partial).argv, (*partial).argc as usize);
            for arg in argv {
                clear_value(arg);
            }
        }
        crate::allocation::xfree((*partial).argv.cast());
        dict_unref((*partial).dict);
        if !(*partial).name.is_null() {
            (crate::value::typval_retired::reovim_value_func_unref)((*partial).name);
            crate::allocation::xfree((*partial).name.cast());
        } else {
            eval_host::function_unref((*partial).func.cast());
        }
        crate::allocation::xfree(partial.cast());
    }
});
evaluation!(partial_unref, reovim_partial_unref, (e, partial: *mut Partial) -> (), {
    // SAFETY: nullable references free only after the final decrement.
    unsafe {
        if !partial.is_null() {
            (*partial).refs -= 1;
            if (*partial).refs <= 0 {
                partial_free(e, partial);
            }
        }
    }
});
evaluation!(typval_compare, reovim_typval_compare, (e, a: *mut Value, b: *mut Value, kind: i32, ic: bool) -> i32, {
    // SAFETY: container identity and value comparisons use active union members; operand a is released once.
    unsafe {
        let op = CompareOp::from_raw(kind);
        let identity = op.is_some_and(CompareOp::is_identity);
        let mut n;
        if identity && (*a).kind != (*b).kind {
            n = op == Some(CompareOp::IsNot);
        } else if matches!((*a).kind, BLOB | LIST | DICT) || matches!((*b).kind, BLOB | LIST | DICT)
        {
            let container = if (*a).kind == BLOB || (*b).kind == BLOB {
                BLOB
            } else if (*a).kind == LIST || (*b).kind == LIST {
                LIST
            } else {
                DICT
            };
            if identity {
                n = (*a).kind == (*b).kind && (*a).data.pointer == (*b).data.pointer;
                if op == Some(CompareOp::IsNot) {
                    n = !n;
                }
            } else if (*a).kind != (*b).kind || !matches!(op, Some(CompareOp::Eq | CompareOp::Ne)) {
                let message = match (container, (*a).kind != (*b).kind) {
                    (BLOB, true) => c"E977: Can only compare Blob with Blob",
                    (BLOB, false) => c"E978: Invalid operation for Blob",
                    (LIST, true) => c"E691: Can only compare List with List",
                    (LIST, false) => c"E692: Invalid operation for List",
                    (_, true) => c"E735: Can only compare Dictionary with Dictionary",
                    (_, false) => c"E736: Invalid operation for Dictionary",
                };
                (crate::value::typval_retired::reovim_value_message)(message.as_ptr().cast());
                clear_value(a);
                return 0;
            } else {
                n = match container {
                    BLOB => blob_equal((*a).data.blob, (*b).data.blob),
                    LIST => list_equal((*a).data.list, (*b).data.list, ic),
                    _ => dict_equal((*a).data.dict, (*b).data.dict, ic),
                };
                if op == Some(CompareOp::Ne) {
                    n = !n;
                }
            }
        } else if matches!((*a).kind, FUNC | PARTIAL) || matches!((*b).kind, FUNC | PARTIAL) {
            if !matches!(
                op,
                Some(CompareOp::Eq | CompareOp::Ne | CompareOp::Is | CompareOp::IsNot)
            ) {
                (crate::value::typval_retired::reovim_value_message)(c"E694: Invalid operation for Funcrefs".as_ptr().cast());
                clear_value(a);
                return 0;
            }
            if ((*a).kind == PARTIAL && (*a).data.pointer.is_null())
                || ((*b).kind == PARTIAL && (*b).data.pointer.is_null())
            {
                n = (*a).data.pointer == (*b).data.pointer;
            } else if identity {
                n = if (*a).kind == FUNC && (*b).kind == FUNC {
                    value_equal(a, b, ic)
                } else {
                    (*a).kind == PARTIAL
                        && (*b).kind == PARTIAL
                        && (*a).data.pointer == (*b).data.pointer
                };
            } else {
                n = value_equal(a, b, ic);
            }
            if matches!(op, Some(CompareOp::Ne | CompareOp::IsNot)) {
                n = !n;
            }
        } else if ((*a).kind == FLOAT || (*b).kind == FLOAT) && !op.is_some_and(CompareOp::is_regex) {
            n = op.is_some_and(|o| o.apply_ord(value_float(a), value_float(b)));
        } else if ((*a).kind == NUMBER || (*b).kind == NUMBER) && !op.is_some_and(CompareOp::is_regex) {
            let na = value_number(a, ptr::null_mut());
            let nb = value_number(b, ptr::null_mut());
            n = op.is_some_and(|o| o.apply_ord(na, nb));
        } else {
            let mut ba = [0u8; 65];
            let mut bb = [0u8; 65];
            let sa = value_string(a, ba.as_mut_ptr());
            let sb = value_string(b, bb.as_mut_ptr());
            let sa = if sa.is_null() { crate::value::host::empty() } else { sa };
            let sb = if sb.is_null() { crate::value::host::empty() } else { sb };
            n = if op.is_some_and(CompareOp::is_regex) {
                let matches = pattern_match(e, sb, sa, ic) != 0;
                if op == Some(CompareOp::NoMatch) { !matches } else { matches }
            } else {
                let cmp = crate::value::mbyte::retired::mb_strcmp_ic(ic, sa, sb);
                op.is_some_and(|o| o.apply_ord(cmp, 0))
            };
        }
        clear_value(a);
        (*a).kind = NUMBER;
        (*a).data.number = i64::from(n);
        1
    }
});
evaluation!(func_equal, reovim_func_equal, (e, a: *mut Value, b: *mut Value, ic: bool) -> bool, {
    // SAFETY: existing contract excludes NULL partials; compare captured names, dicts and argument arrays.
    unsafe {
        let pa = (*a).data.pointer.cast::<Partial>();
        let pb = (*b).data.pointer.cast::<Partial>();
        let mut sa = if (*a).kind == FUNC {
            (*a).data.string
        } else {
            partial_name(e, pa)
        };
        let mut sb = if (*b).kind == FUNC {
            (*b).data.string
        } else {
            partial_name(e, pb)
        };
        if !sa.is_null() && *sa == 0 {
            sa = ptr::null_mut();
        }
        if !sb.is_null() && *sb == 0 {
            sb = ptr::null_mut();
        }
        if sa.is_null() || sb.is_null() {
            if sa != sb {
                return false;
            }
        } else if std::ffi::CStr::from_ptr(sa.cast()) != std::ffi::CStr::from_ptr(sb.cast()) {
            return false;
        }
        let da = if (*a).kind == FUNC {
            ptr::null_mut()
        } else {
            (*pa).dict
        };
        let db = if (*b).kind == FUNC {
            ptr::null_mut()
        } else {
            (*pb).dict
        };
        if da.is_null() || db.is_null() {
            if da != db {
                return false;
            }
        } else if !dict_equal(da, db, ic) {
            return false;
        }
        let na = if (*a).kind == FUNC { 0 } else { (*pa).argc };
        let nb = if (*b).kind == FUNC { 0 } else { (*pb).argc };
        if na != nb {
            return false;
        }
        if na > 0 {
            let args_a = core::slice::from_raw_parts_mut((*pa).argv, na as usize);
            let args_b = core::slice::from_raw_parts_mut((*pb).argv, nb as usize);
            for (va, vb) in args_a.iter_mut().zip(args_b.iter_mut()) {
                if !value_equal(va, vb, ic) {
                    return false;
                }
            }
        }
        true
    }
});
evaluation!(pattern_match, reovim_pattern_match, (e, pattern: *const u8, text: *const u8, ic: bool) -> i32, {
    // SAFETY: temporary option override and regex ownership follow C's compile/execute/free order.
    unsafe {
        let _cpo = CpoptionsGuard::enter_empty();
        let program = crate::regex::reovim_vim_regcomp(pattern, 3).cast::<c_void>();
        let mut matches = false;
        if !program.is_null() {
            let mut reg = RegMatch::new(program, ic);
            matches = crate::regex::boundaries::reovim_regex_exec_newlines(
                ptr::addr_of_mut!(reg).cast(),
                text,
                0,
            );
            crate::regex::boundaries::reovim_regex_free_program(reg.program.cast());
        }
        i32::from(matches)
    }
});
#[inline]
unsafe fn lookup(
    _e: &EvaluatorFrame,
    table: *mut HashTable,
    key: *const u8,
    len: usize,
) -> *mut HashItem {
    // SAFETY: table storage remains valid for lookup; no borrowed slot survives autoload.
    unsafe {
        crate::hashtab::reovim_hash_find_len(
            (*table).array,
            (*table).mask,
            key,
            len,
            crate::value::host::removed(),
        )
    }
}
#[inline]
fn is_empty_slot(item: &HashItem) -> bool {
    item.key.is_null() || item.key == crate::value::host::removed()
}
evaluation!(find_var_ht_dict, reovim_find_var_ht_dict, (e, name: *const u8, len: usize, varname: *mut *const u8, dict: *mut *mut Dict) -> *mut HashTable, {
    // SAFETY: scope resolution borrows current C dictionaries; script setup may update the current SID.
    unsafe {
        *dict = ptr::null_mut();
        if len == 0 {
            return ptr::null_mut();
        }
        if len == 1 || *name.add(1) != b':' {
            if matches!(*name, b':' | b'#') {
                return ptr::null_mut();
            }
            *varname = name;
            let item = lookup(e, eval_host::compat_table(), name, len);
            if !is_empty_slot(&*item) {
                return eval_host::compat_table();
            }
            *dict = eval_host::scope_dict(i32::from(b'l'));
            if (*dict).is_null() {
                *dict = eval_host::global_dict();
            }
        } else {
            *varname = name.add(2);
            if *name == b'g' {
                *dict = eval_host::global_dict();
            } else if len > 2
                && core::slice::from_raw_parts(name.add(2), len - 2)
                    .iter()
                    .any(|&c| matches!(c, b':' | b'#'))
            {
                return ptr::null_mut();
            }
            match *name {
                b'b' | b'w' | b't' | b'a' | b'l' => *dict = eval_host::scope_dict(i32::from(*name)),
                b'v' => *dict = eval_host::vim_dict(),
                b's' => {
                    let sid = *eval_host::script_id();
                    if (sid > 0 || sid == crate::value::expression::evaluator::vars::retired::SID_STR || sid == crate::value::expression::evaluator::vars::retired::SID_LUA)
                        && sid <= *eval_host::script_count()
                    {
                        crate::value::expression::evaluator::vars::retired::reovim_evaluator_resolve_context();
                        if *eval_host::script_id() == crate::value::expression::evaluator::vars::retired::SID_STR || *eval_host::script_id() == crate::value::expression::evaluator::vars::retired::SID_LUA {
                            crate::value::expression::evaluator::vars::retired::reovim_evaluator_new_script(eval_host::script_id());
                        }
                        *dict = crate::value::expression::evaluator::vars::retired::reovim_evaluator_script_dict(*eval_host::script_id());
                    }
                }
                _ => {}
            }
        }
        if (*dict).is_null() {
            ptr::null_mut()
        } else {
            ptr::addr_of_mut!((**dict).table)
        }
    }
});
evaluation!(find_var_in_ht, reovim_find_var_in_ht, (e, table: *mut HashTable, scope: i32, name: *const u8, len: usize, no_autoload: i32) -> *mut DictItem, {
    // SAFETY: autoload invalidates old hash slots, so lookup is repeated after success.
    unsafe {
        if len == 0 {
            return if matches!(scope, 115 | 103 | 118 | 98 | 119 | 116 | 108 | 97) {
                match scope as u8 {
                    b'b' => reovim_state::typed_refs::BufferRef::from_raw_unchecked(
                        *eval_host::current_buffer(),
                    )
                    .field(reovim_state::typed_refs::buf::SCOPE_VARIABLE)
                    .cast::<DictItem>(),
                    b'w' => reovim_state::typed_refs::WindowRef::from_raw_unchecked(
                        *eval_host::current_window(),
                    )
                    .field(reovim_state::typed_refs::win::WINVAR)
                    .cast::<DictItem>(),
                    b't' => reovim_state::typed_refs::TabpageRef::from_raw_unchecked(
                        *eval_host::current_tab(),
                    )
                    .field(reovim_state::typed_refs::tab::WINVAR)
                    .cast::<DictItem>(),
                    b'g' => vars::retired::var_runtime_host::global_scope(),
                    b'v' => vars::retired::var_runtime_host::vim_scope(),
                    b'a' => userfunc::reovim_user_get_funccal_args_var(),
                    b'l' => userfunc::reovim_user_get_funccal_local_var(),
                    b's' => vars::retired::reovim_evaluator_script_dict(*eval_host::script_id())
                        .byte_sub(offset_of!(vars::ScriptVars, dict))
                        .byte_add(offset_of!(vars::ScriptVars, item))
                        .cast::<DictItem>(),
                    _ => std::process::abort(),
                }
            } else {
                ptr::null_mut()
            };
        }
        let mut item = lookup(e, table, name, len);
        if is_empty_slot(&*item) {
            if table == ptr::addr_of_mut!((*eval_host::global_dict()).table) && no_autoload == 0 {
                if !crate::runtime::retired::c_script_autoload(name, len, false) || crate::value::expression::evaluator::vars::retired::reovim_evaluator_aborting() {
                    return ptr::null_mut();
                }
                item = lookup(e, table, name, len);
            }
            if is_empty_slot(&*item) {
                return ptr::null_mut();
            }
        }
        (*item).key.sub(offset_of!(DictItem, key)).cast_mut().cast()
    }
});
evaluation!(find_var, reovim_find_var, (e, name: *const u8, len: usize, table_out: *mut *mut HashTable, no_autoload: i32) -> *mut DictItem, {
    // SAFETY: parent scope lookup follows ordinary scope lookup only when no item was found.
    unsafe {
        let mut varname = ptr::null();
        let mut dict = ptr::null_mut();
        let table = find_var_ht_dict(e, name, len, &mut varname, &mut dict);
        if !table_out.is_null() {
            *table_out = table;
        }
        if table.is_null() {
            return ptr::null_mut();
        }
        let blocked = i32::from(no_autoload != 0 || !table_out.is_null());
        let item = find_var_in_ht(
            e,
            table,
            i32::from(*name),
            varname,
            len - varname.offset_from(name) as usize,
            blocked,
        );
        if !item.is_null() {
            item
        } else {
            eval_host::scoped_var(name, len, blocked)
        }
    }
});
evaluation!(eval_variable, reovim_eval_variable, (e, name: *const u8, len: i32, ret: *mut Value, item_out: *mut *mut DictItem, verbose: bool, no_autoload: bool) -> i32, {
    // SAFETY: optional destinations are touched only after resolution; diagnostics preserve explicit name length.
    unsafe {
        let item = find_var(
            e,
            name,
            len as usize,
            ptr::null_mut(),
            i32::from(no_autoload),
        );
        if item.is_null() {
            if !ret.is_null() && verbose {
                crate::value::expression::evaluator::retired::hosts::reovim_expression_prefix_error(
                    c"E121: Undefined variable: %.*s".as_ptr().cast(),
                    len,
                    name,
                );
            }
            return 0;
        }
        if !item_out.is_null() {
            *item_out = item;
        }
        if !ret.is_null() {
            copy_temporary(&(*item).value, &mut *ret);
        }
        1
    }
});
/// Pure Safe Rust variable-name syntax validation matching Vim's `valid_varname`:
/// does not start with an ASCII digit and every byte is `[A-Za-z0-9_#]`.
#[inline]
pub fn is_valid_varname_bytes(name: &[u8]) -> bool {
    if name.first().is_some_and(u8::is_ascii_digit) {
        return false;
    }
    name.iter()
        .all(|&b| b.is_ascii_alphanumeric() || matches!(b, b'_' | b'#'))
}

evaluation!(valid_varname, reovim_valid_varname, (e, name: *const u8) -> bool, {
    // SAFETY: `name` is a valid NUL-terminated C string per the caller contract.
    unsafe {
        let bytes = core::ffi::CStr::from_ptr(name.cast()).to_bytes();
        if is_valid_varname_bytes(bytes) {
            return true;
        }
        (crate::value::typval_retired::reovim_value_string_error)(eval_host::illvar(), name);
        false
    }
});
#[inline]
unsafe fn variable_error(_e: &EvaluatorFrame, message: *const u8, name: *const u8, len: usize) {
    // SAFETY: original sentinels distinguish translated labels from raw names.
    unsafe {
        let mut name = name;
        let mut len = len;
        if len == crate::value::TV_TRANSLATE {
            name = crate::value::typval_retired::reovim_value_translate(name);
            len = garray::string_len(name);
        } else if len == crate::value::TV_CSTRING {
            len = garray::string_len(name);
        }
        crate::value::expression::evaluator::retired::hosts::reovim_expression_prefix_error(
            message, len as i32, name,
        );
    }
}
evaluation!(var_check_fixed, reovim_var_check_fixed, (e, flags: i32, name: *const u8, len: usize) -> bool, {
    // SAFETY: fixed flag precedes all name conversion and error formatting.
    unsafe {
        if flags & 4 == 0 {
            false
        } else {
            variable_error(e, eval_host::fixed_var(), name, len);
            true
        }
    }
});
evaluation!(var_check_ro, reovim_var_check_ro, (e, flags: i32, name: *const u8, len: usize) -> bool, {
    // SAFETY: readonly has precedence over sandbox readonly, matching C diagnostics.
    unsafe {
        let message = if flags & 1 != 0 {
            eval_host::readonly_var()
        } else if flags & 2 != 0 && *eval_host::sandbox() != 0 {
            eval_host::sandbox_var()
        } else {
            return false;
        };
        variable_error(e, message, name, len);
        true
    }
});
evaluation!(var_check_lock, reovim_var_check_lock, (e, flags: i32, name: *const u8, len: usize) -> bool, {
    // SAFETY: lock flag alone controls the diagnostic.
    unsafe {
        if flags & 8 == 0 {
            false
        } else {
            variable_error(
                e,
                c"E1122: Variable is locked: %.*s".as_ptr().cast(),
                name,
                len,
            );
            true
        }
    }
});
evaluation!(var_wrong_func_name, reovim_var_wrong_func_name, (e, name: *const u8, new_var: bool) -> bool, {
    // SAFETY: namespace and autoload exceptions are checked before looking for a function conflict.
    unsafe {
        let bytes = std::ffi::CStr::from_ptr(name.cast()).to_bytes();
        if requires_capital_funcref_name(bytes) {
            (crate::value::typval_retired::reovim_value_string_error)(
                c"E704: Funcref variable name must start with a capital: %s"
                    .as_ptr()
                    .cast(),
                name,
            );
            return true;
        }
        if new_var && eval_host::function_exists(name, false) {
            (crate::value::typval_retired::reovim_value_string_error)(
                c"E705: Variable name conflicts with existing function: %s"
                    .as_ptr()
                    .cast(),
                name,
            );
            return true;
        }
        false
    }
});
evaluation!(init_var_dict, reovim_init_var_dict, (e, dict: *mut Dict, item: *mut DictItem, scope: i32) -> (), {
    // SAFETY: initialize only the scope fields written by C, preserving unrelated GC and Lua fields.
    unsafe {
        let _ = e;
        crate::hashtab::reovim_hash_init(ptr::addr_of_mut!((*dict).table));
        (*dict).lock = 0;
        (*dict).scope = scope;
        (*dict).refs = i32::MAX / 2;
        (*dict).copy_id = 0;
        (*item).value.data.dict = dict;
        (*item).value.kind = DICT;
        (*item).value.lock = 2;
        (*item).flags = 5;
        *ptr::addr_of_mut!((*item).key).cast::<u8>() = 0;
        let queue = ptr::addr_of_mut!((*dict).watchers);
        (*queue).next = queue;
        (*queue).prev = queue;
    }
});
evaluation!(vars_clear_ext, reovim_vars_clear_ext, (e, table: *mut HashTable, free_value: bool) -> (), {
    // SAFETY: locked slots remain stable; items are freed without resizing, then the whole hash allocation is cleared.
    unsafe {
        crate::hashtab::reovim_hash_lock(table);
        let mut todo = (*table).used;
        if todo > 0 && !(*table).array.is_null() {
            let slots = core::slice::from_raw_parts((*table).array, (*table).mask + 1);
            for slot in slots {
                if todo == 0 {
                    break;
                }
                if !is_empty_slot(slot) {
                    todo -= 1;
                    let item = slot
                        .key
                        .sub(offset_of!(DictItem, key))
                        .cast_mut()
                        .cast::<DictItem>();
                    if free_value {
                        clear_value(ptr::addr_of_mut!((*item).value));
                    }
                    if (*item).flags & 16 != 0 {
                        crate::allocation::xfree(item.cast());
                    }
                }
            }
        }
        (crate::foundations::hashtab_retired::entry_hash_clear)(table);
        crate::hashtab::reovim_hash_init(table);
    }
});
evaluation!(tv_list_unlet_range, reovim_tv_list_unlet_range, (e, list: *mut List, begin: *mut ListItem, index: i32, has_end: bool, end: i32) -> (), {
    // SAFETY: linked nodes are borrowed until the contiguous range is removed in one operation.
    unsafe {
        let mut last = begin;
        let mut n = index;
        loop {
            let next = (*last).next;
            n = n.wrapping_add(1);
            if next.is_null() || (has_end && end < n) {
                break;
            }
            last = next;
        }
        list_remove_items(list, begin, last);
    }
});
evaluation!(set_vim_var_string, reovim_set_vim_var_string, (e, index: i32, string: *const u8, len: isize) -> (), {
    // SAFETY: old ownership clears before duplication; explicit length matches xstrndup's NUL bound.
    unsafe {
        let tv = ptr::addr_of_mut!((*eval_host::variable_slot(index)).value);
        clear_value(tv);
        (*tv).kind = STRING;
        (*tv).data.string = if string.is_null() {
            ptr::null_mut()
        } else {
            let n = if len == -1 {
                garray::string_len(string)
            } else {
                crate::ffi::libc_ext::strnlen(string.cast(), len as usize)
            };
            duplicate(string, n)
        };
    }
});
evaluation!(set_vim_var_list, reovim_set_vim_var_list, (e, index: i32, list: *mut List) -> (), {
    // SAFETY: references are changed in C order, including self-assignment behavior.
    unsafe {
        let tv = ptr::addr_of_mut!((*eval_host::variable_slot(index)).value);
        clear_value(tv);
        (*tv).kind = LIST;
        (*tv).data.list = list;
        if !list.is_null() {
            (*list).refs += 1;
        }
    }
});
evaluation!(set_vim_var_dict, reovim_set_vim_var_dict, (e, index: i32, dict: *mut Dict) -> (), {
    // SAFETY: retained dictionary keys become readonly after installing the value.
    unsafe {
        let tv = ptr::addr_of_mut!((*eval_host::variable_slot(index)).value);
        clear_value(tv);
        (*tv).kind = DICT;
        (*tv).data.dict = dict;
        if !dict.is_null() {
            (*dict).refs += 1;
            dict_readonly(dict);
        }
    }
});
evaluation!(prepare_vimvar, reovim_prepare_vimvar, (e, index: i32, saved: *mut Value) -> (), {
    // SAFETY: save value bytes without decrementing refs, then ensure UNKNOWN variables are discoverable.
    unsafe {
        let item = eval_host::variable_slot(index);
        ptr::copy_nonoverlapping(ptr::addr_of!((*item).value), saved, 1);
        (*item).value.data.pointer = ptr::null_mut();
        if (*item).value.kind == UNKNOWN {
            (crate::value::typval_retired::reovim_value_hash_add)(
                ptr::addr_of_mut!((*eval_host::vim_dict()).table),
                ptr::addr_of!((*item).key).cast(),
            );
        }
    }
});
evaluation!(restore_vimvar, reovim_restore_vimvar, (e, index: i32, saved: *const Value) -> (), {
    // SAFETY: restored UNKNOWN removes its temporary slot; missing slot retains the original internal error.
    unsafe {
        let item = eval_host::variable_slot(index);
        ptr::copy_nonoverlapping(saved, ptr::addr_of_mut!((*item).value), 1);
        if (*item).value.kind != UNKNOWN {
            return;
        }
        let table = ptr::addr_of_mut!((*eval_host::vim_dict()).table);
        let key = ptr::addr_of!((*item).key).cast::<u8>();
        let slot = lookup(e, table, key, garray::string_len(key));
        if is_empty_slot(&*slot) {
            crate::value::expression::evaluator::retired::hosts::internal_error(c"restore_vimvar()".as_ptr().cast());
        } else {
            crate::foundations::hashtab_retired::entry_hash_remove(table, slot);
        }
    }
});
evaluation!(before_set_vvar, reovim_before_set_vvar, (e, name: *const u8, item: *mut DictItem, tv: *mut Value, copy: bool, watched: bool, type_error: *mut bool) -> bool, {
    // SAFETY: callback notifications retain old values; diagnostics may reentrantly replace v:errmsg.
    unsafe {
        let target = ptr::addr_of_mut!((*item).value);
        if matches!((*target).kind, STRING | NUMBER) {
            let mut old = Value {
                kind: UNKNOWN,
                lock: 0,
                data: Payload { number: 0 },
            };
            if watched {
                copy_temporary(&*target, &mut old);
            }
            if (*target).kind == STRING {
                crate::allocation::xfree((*target).data.string.cast());
                (*target).data.string = ptr::null_mut();
                if copy || (*tv).kind != STRING {
                    let mut buf = [0u8; 65];
                    let s = value_string(tv, buf.as_mut_ptr());
                    let s = if s.is_null() { crate::value::host::empty() } else { s };
                    if (*target).data.string.is_null() {
                        (*target).data.string = duplicate(s, garray::string_len(s));
                    }
                } else {
                    (*target).data.string = (*tv).data.string;
                    (*tv).data.string = ptr::null_mut();
                }
            } else {
                (*target).data.number = value_number(tv, ptr::null_mut());
                let bytes = std::ffi::CStr::from_ptr(name.cast()).to_bytes();
                if bytes == b"searchforward" {
                    crate::value::expression::evaluator::vars::retired::reovim_evaluator_search_direction(if (*target).data.number != 0 { 47 } else { 63 });
                } else if bytes == b"hlsearch" {
                    reovim_base::editor_globals::set_no_hlsearch((*target).data.number == 0);
                    crate::value::expression::evaluator::vars::retired::reovim_evaluator_redraw_some();
                }
            }
            if watched {
                tv_dict_watcher_notify(&e.expression, eval_host::vim_dict(), name, target, &mut old);
                clear_value(&mut old);
            }
            return false;
        }
        if (*target).kind != (*tv).kind {
            *type_error = true;
            false
        } else {
            true
        }
    }
});
evaluation!(find_name_end, reovim_find_name_end, (e, arg: *const u8, expr_start: *mut *const u8, expr_end: *mut *const u8, flags: i32) -> *const u8, {
    // SAFETY: source is terminated; quote skipping and brace nesting retain byte/grapheme boundaries.
    unsafe {
        if !expr_start.is_null() {
            *expr_start = ptr::null();
            *expr_end = ptr::null();
        }
        if flags & 2 != 0 && !is_name_start_char(i32::from(*arg as i8)) && *arg != b'{' {
            return arg;
        }
        let mut magic = 0i32;
        let mut bracket = 0i32;
        let mut p = arg;
        while *p != 0
            && (is_name_char(i32::from(*p as i8))
                || *p == b'{'
                || (flags & 1 != 0
                    && (*p == b'['
                        || (*p == b'.' && is_dict_char(i32::from(*p.add(1) as i8)))))
                || magic != 0
                || bracket != 0)
        {
            if *p == b'\'' {
                p = p.add(1);
                while *p != 0 && *p != b'\'' {
                    p = p.add(cluster(&e.expression, p));
                }
                if *p == 0 {
                    break;
                }
            } else if *p == b'"' {
                p = p.add(1);
                while *p != 0 && *p != b'"' {
                    if *p == b'\\' && *p.add(1) != 0 {
                        p = p.add(1);
                    }
                    p = p.add(cluster(&e.expression, p));
                }
                if *p == 0 {
                    break;
                }
            } else if bracket == 0 && magic == 0 && *p == b':' {
                let len = p.offset_from(arg) as i32;
                if (len > 1 && *p.sub(1) != b'}') || (len == 1 && !b"abglstvw".contains(&*arg)) {
                    break;
                }
            }
            if magic == 0 {
                if *p == b'[' {
                    bracket = bracket.wrapping_add(1);
                } else if *p == b']' {
                    bracket = bracket.wrapping_sub(1);
                }
            }
            if bracket == 0 {
                if *p == b'{' {
                    magic = magic.wrapping_add(1);
                    if !expr_start.is_null() && (*expr_start).is_null() {
                        *expr_start = p;
                    }
                } else if *p == b'}' {
                    magic = magic.wrapping_sub(1);
                    if !expr_start.is_null() && magic == 0 && (*expr_end).is_null() {
                        *expr_end = p;
                    }
                }
            }
            p = p.add(cluster(&e.expression, p));
        }
        p
    }
});
/// Safe Rust fast-path scanner for plain ASCII Vim variable names (`v:val`, `v:key`,
/// `g:foo`, `foo_bar#baz`). Returns `None` when Unicode or `{curly}` expansion requires
/// the full parser.
#[inline]
pub fn plain_name_length_bytes(bytes: &[u8]) -> Option<usize> {
    if bytes.starts_with(b"v:val") || bytes.starts_with(b"v:key") {
        let next = bytes.get(5).copied().unwrap_or(0);
        if next < 128
            && next != b'{'
            && !next.is_ascii_alphanumeric()
            && !matches!(next, b'_' | b'#')
        {
            return Some(5);
        }
    }
    let &first = bytes.first()?;
    if !first.is_ascii_alphabetic() && first != b'_' {
        return None;
    }
    let mut len = 0;
    while let Some(&b) = bytes.get(len) {
        if !(b.is_ascii_alphanumeric() || matches!(b, b'_' | b':' | b'#')) {
            break;
        }
        if b == b':' && (len > 1 || (len == 1 && !b"abglstvw".contains(&first))) {
            break;
        }
        len += 1;
    }
    let term = bytes.get(len).copied().unwrap_or(0);
    if term >= 128 || term == b'{' {
        None
    } else {
        Some(len)
    }
}

evaluation!(get_name_len, reovim_get_name_len, (e, arg: *mut *const u8, alias: *mut *mut u8, evaluate: bool, verbose: bool) -> i32, {
    // SAFETY: script prefixes and temporary curly expansion preserve original pointer advancement.
    unsafe {
        *alias = ptr::null_mut();
        if **arg == 0x80 && *(*arg).add(1) == 253 && *(*arg).add(2) == 82 {
            *arg = (*arg).add(3);
            return get_id_len(&e.expression, arg) + 3;
        }
        let mut len = parser::reovim_eval_fname_script(*arg);
        if len > 0 {
            *arg = (*arg).add(len as usize);
        }
        let arg_bytes = core::ffi::CStr::from_ptr((*arg).cast()).to_bytes();
        if let Some(plain_len) = plain_name_length_bytes(arg_bytes) {
            len = len.wrapping_add(plain_len as i32);
            *arg = whitespace((*arg).add(plain_len).cast_mut());
            return len;
        }
        let mut start = ptr::null();
        let mut end = ptr::null();
        let p = find_name_end(e, *arg, &mut start, &mut end, if len > 0 { 0 } else { 2 });
        if !start.is_null() {
            if !evaluate {
                len = len.wrapping_add(p.offset_from(*arg) as i32);
                *arg = whitespace(p.cast_mut());
                return len;
            }
            let expanded = make_expanded_name(
                e,
                (*arg).sub(len as usize),
                start.cast_mut(),
                end.cast_mut(),
                p.cast_mut(),
            );
            if expanded.is_null() {
                return -1;
            }
            *alias = expanded;
            *arg = whitespace(p.cast_mut());
            return garray::string_len(expanded) as i32;
        }
        len = len.wrapping_add(get_id_len(&e.expression, arg));
        if len == 0 && verbose && **arg != 0 {
            (crate::value::typval_retired::reovim_value_string_error)(eval_host::invexpr(), *arg);
        }
        len
    }
});
evaluation!(make_expanded_name, reovim_make_expanded_name, (e, begin: *const u8, expr_start: *mut u8, expr_end: *mut u8, end: *mut u8) -> *mut u8, {
    // SAFETY: mutable delimiters are restored before recursive expansion; concatenation preserves snprintf's C-string semantics.
    unsafe {
        if expr_end.is_null() || end.is_null() {
            return ptr::null_mut();
        }
        *expr_start = 0;
        *expr_end = 0;
        let saved = *end;
        *end = 0;
        let temp = eval_to_string_eap(e, expr_start.add(1), false, ptr::null_mut(), false);
        let mut result = ptr::null_mut();
        if !temp.is_null() {
            let capacity = (expr_start.offset_from(begin) as usize)
                .wrapping_add(garray::string_len(temp))
                .wrapping_add(end.offset_from(expr_end) as usize)
                .wrapping_add(1);
            result = crate::value::expression::evaluator::retired::hosts::xmalloc(capacity);
            let mut dest = result;
            for part in [begin, temp, expr_end.add(1)] {
                let len = garray::string_len(part);
                ptr::copy_nonoverlapping(part, dest, len);
                dest = dest.add(len);
            }
            *dest = 0;
        }
        crate::allocation::xfree(temp.cast());
        *end = saved;
        *expr_start = b'{';
        *expr_end = b'}';
        if !result.is_null() {
            let mut start = ptr::null();
            let mut finish = ptr::null();
            let p = find_name_end(e, result, &mut start, &mut finish, 0);
            if !start.is_null() {
                let next = make_expanded_name(
                    e,
                    result,
                    start.cast_mut(),
                    finish.cast_mut(),
                    p.cast_mut(),
                );
                crate::allocation::xfree(result.cast());
                result = next;
            }
        }
        result
    }
});
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum VarTargetPrefix {
    Register(usize),
    NameScan(usize),
}

#[inline]
fn classify_var_target_prefix(bytes: &[u8]) -> VarTargetPrefix {
    match bytes.first().copied() {
        Some(b'@') if bytes.len() >= 2 => VarTargetPrefix::Register(2),
        Some(b'$' | b'&') => VarTargetPrefix::NameScan(1),
        _ => VarTargetPrefix::NameScan(0),
    }
}

evaluation!(skip_var_one, reovim_skip_var_one, (e, arg: *const u8) -> *const u8, {
    // SAFETY: registers consume one name byte; other targets share the full bracket/name traversal.
    unsafe {
        let bytes = core::ffi::CStr::from_ptr(arg.cast()).to_bytes();
        match classify_var_target_prefix(bytes) {
            VarTargetPrefix::Register(advance) => arg.add(advance),
            VarTargetPrefix::NameScan(offset) => {
                find_name_end(e, arg.add(offset), ptr::null_mut(), ptr::null_mut(), 3)
            }
        }
    }
});
evaluation!(skip_var_list, reovim_skip_var_list, (e, arg: *const u8, count: *mut i32, semicolon: *mut i32, silent: bool) -> *const u8, {
    // SAFETY: count and semicolon state change only after a valid target, preserving exact diagnostic order.
    unsafe {
        if *arg != b'[' {
            return skip_var_one(e, arg);
        }
        let mut p = arg;
        loop {
            p = whitespace(p.add(1).cast_mut());
            let end = skip_var_one(e, p);
            if end == p {
                if !silent {
                    (crate::value::typval_retired::reovim_value_string_error)(eval_host::invarg(), p);
                }
                return ptr::null();
            }
            *count = (*count).wrapping_add(1);
            p = whitespace(end.cast_mut());
            match *p {
                b']' => return p.add(1),
                b';' => {
                    if *semicolon == 1 {
                        if !silent {
                            (crate::value::typval_retired::reovim_value_message)(eval_host::double_semicolon());
                        }
                        return ptr::null();
                    }
                    *semicolon = 1;
                }
                b',' => {}
                _ => {
                    if !silent {
                        (crate::value::typval_retired::reovim_value_string_error)(eval_host::invarg(), p);
                    }
                    return ptr::null();
                }
            }
        }
    }
});
evaluation!(get_copyID, reovim_get_copyID, (_e) -> i32, {
    static COPY_ID: std::sync::atomic::AtomicI32 = std::sync::atomic::AtomicI32::new(0);
    COPY_ID
        .fetch_add(2, std::sync::atomic::Ordering::Relaxed)
        .wrapping_add(2)
});
pub use crate::value::abi_types::CallbackReader;
evaluation!(set_ref_in_callback, reovim_set_ref_in_callback, (e, callback: *mut Callback, copy_id: i32, hash_stack: *mut *mut c_void, list_stack: *mut *mut c_void) -> bool, {
    // SAFETY: only partial callbacks carry a GC value; Lua remains the original impossible branch.
    unsafe {
        match CallbackKind::from_raw((*callback).kind) {
            Some(CallbackKind::None | CallbackKind::Func) => false,
            Some(CallbackKind::Partial) => {
                let tv = Value {
                    kind: PARTIAL,
                    lock: 0,
                    data: Payload {
                        pointer: (*callback).data.pointer,
                    },
                };
                gc::reovim_gc_item(&tv, copy_id, hash_stack.cast::<*mut gc::HashStack>().as_mut(), list_stack.cast::<*mut gc::ListStack>().as_mut())
            }
            _ => std::process::abort(),
        }
    }
});
evaluation!(set_ref_in_callback_reader, reovim_set_ref_in_callback_reader, (e, reader: *mut CallbackReader, copy_id: i32, hash_stack: *mut *mut c_void, list_stack: *mut *mut c_void) -> bool, {
    // SAFETY: visit the callback before the retained self dictionary, preserving early abort.
    unsafe {
        if set_ref_in_callback(
            e,
            ptr::addr_of_mut!((*reader).callback),
            copy_id,
            hash_stack,
            list_stack,
        ) {
            return true;
        }
        if (*reader).dict.is_null() {
            false
        } else {
            let tv = Value {
                kind: DICT,
                lock: 0,
                data: Payload {
                    dict: (*reader).dict,
                },
            };
            gc::reovim_gc_item(&tv, copy_id, hash_stack.cast::<*mut gc::HashStack>().as_mut(), list_stack.cast::<*mut gc::ListStack>().as_mut())
        }
    }
});
evaluation!(callback_from_typval, reovim_callback_from_typval, (e, callback: *mut Callback, arg: *const Value) -> bool, {
    // SAFETY: callback union writes use the selected kind and retain existing C/Lua registration ownership.
    unsafe {
        let mut valid = true;
        if (*arg).kind == PARTIAL && !(*arg).data.pointer.is_null() {
            (*callback).data.pointer = (*arg).data.pointer;
            (*(*arg).data.pointer.cast::<Partial>()).refs += 1;
            (*callback).kind = CallbackKind::Partial as i32;
        } else if (*arg).kind == STRING
            && !(*arg).data.string.is_null()
            && (*(*arg).data.string).is_ascii_digit()
        {
            valid = false;
        } else if matches!((*arg).kind, FUNC | STRING) {
            let name = (*arg).data.string;
            if name.is_null() {
                valid = false;
            } else if *name == 0 {
                (*callback).kind = CallbackKind::None as i32;
                (*callback).data.pointer = ptr::null_mut();
            } else {
                (*callback).data.pointer = ptr::null_mut();
                if (*arg).kind == STRING {
                    (*callback).data.pointer =
                        userfunc::reovim_user_get_scriptlocal_funcname(name).cast();
                }
                if (*callback).data.pointer.is_null() {
                    (*callback).data.pointer =
                        duplicate(name, garray::string_len(name)).cast();
                }
                (crate::value::typval_retired::reovim_value_func_ref)((*callback).data.pointer.cast());
                (*callback).kind = CallbackKind::Func as i32;
            }
        } else if crate::value::expression::evaluator::vars::retired::reovim_evaluator_lua_table(arg) {
            let name = crate::value::expression::evaluator::vars::retired::reovim_evaluator_lua_register_table(arg);
            if !name.is_null() {
                (*callback).data.pointer =
                    duplicate(name, garray::string_len(name)).cast();
                (*callback).kind = CallbackKind::Func as i32;
            } else {
                valid = false;
            }
        } else if (*arg).kind == SPECIAL || ((*arg).kind == NUMBER && (*arg).data.number == 0) {
            (*callback).kind = CallbackKind::None as i32;
            (*callback).data.pointer = ptr::null_mut();
        } else {
            valid = false;
        }
        if !valid {
            (crate::value::typval_retired::reovim_value_message)(c"E921: Invalid callback argument".as_ptr().cast());
        }
        valid
    }
});
evaluation!(callback_call, reovim_callback_call, (e, callback: *mut Callback, argc: i32, argv: *mut Value, ret: *mut Value) -> bool, {
    // SAFETY: callback depth is balanced across C dispatch via RAII guard; Lua callbacks keep their separate truthiness service.
    unsafe {
        if i64::from(*eval_host::callback_depth()) > *eval_host::max_callback_depth() {
            (crate::value::typval_retired::reovim_value_message)(eval_host::command_recursive());
            return false;
        }
        let partial;
        let mut name;
        let mut name_len = -1;
        match CallbackKind::from_raw((*callback).kind) {
            Some(CallbackKind::Func) => {
                name = (*callback).data.pointer.cast::<u8>();
                let bytes = core::ffi::CStr::from_ptr(name.cast()).to_bytes();
                if bytes.starts_with(b"v:lua.") {
                    name = name.add(6);
                    name_len = parser::check_luafunc_name(e, name, false);
                    if name_len == 0 {
                        return false;
                    }
                    partial = vars::reovim_vars_get_partial(101_i32);
                } else {
                    partial = ptr::null_mut();
                }
            }
            Some(CallbackKind::Partial) => {
                partial = (*callback).data.pointer.cast::<Partial>();
                name = partial_name(e, partial);
            }
            Some(CallbackKind::Lua) => {
                return crate::value::expression::evaluator::vars::retired::reovim_evaluator_lua_callback(
                    (*callback).data.lua_ref,
                );
            }
            // Like Lua callbacks: called without arguments, result is its truthiness.
            Some(CallbackKind::Script5) => {
                let engine = crate::script::ScriptEngine::from_callback_kind((*callback).kind)
                    .expect("script kind");
                return crate::script::call_scalar_reported(engine, (*callback).data.lua_ref, &[])
                    .is_some_and(|result| result.is_truthy());
            }
            Some(CallbackKind::None) => return false,
            _ => unreachable!(),
        }
        let line = eval_host::cursor_line();
        let mut call = FuncExec {
            firstline: line,
            lastline: line,
            partial,
            ..FuncExec::evaluated()
        };
        *eval_host::callback_depth() += 1;
        let result = eval_host::call_func(name, name_len, ret, argc, argv, &mut call);
        *eval_host::callback_depth() -= 1;
        result != 0
    }
});
evaluation!(call_vim_function, reovim_call_vim_function, (e, name: *const u8, argc: i32, argv: *mut Value, ret: *mut Value) -> i32, {
    // SAFETY: invalid Lua names follow C's cleanup path; dispatch initializes result before any evaluation.
    unsafe {
        let mut name = name;
        let bytes = core::ffi::CStr::from_ptr(name.cast()).to_bytes();
        let len;
        let mut partial = ptr::null_mut();
        if bytes.starts_with(b"v:lua.") {
            name = name.add(6);
            len = parser::check_luafunc_name(e, name, false);
            if len == 0 {
                clear_value(ret);
                return 0;
            }
            partial = vars::reovim_vars_get_partial(101_i32);
        } else {
            len = bytes.len() as i32;
        }
        (*ret).kind = UNKNOWN;
        let line = eval_host::cursor_line();
        let mut call = FuncExec {
            firstline: line,
            lastline: line,
            partial,
            ..FuncExec::evaluated()
        };
        let result = eval_host::call_func(name, len, ret, argc, argv, &mut call);
        if result == 0 {
            clear_value(ret);
        }
        result
    }
});
evaluation!(call_func_rettv, reovim_call_func_rettv, (e, arg: *mut *mut u8, context: *mut EvalArg, ret: *mut Value, evaluate: bool, dict: *mut Dict, base: *mut Value, lua_name: *const u8) -> i32, {
    // SAFETY: retain the original funcref bytes until argument evaluation finishes, then release them.
    unsafe {
        let mut function = empty_value();
        let mut partial = ptr::null_mut();
        let mut lua = false;
        let name;
        if evaluate {
            function = *ret;
            (*ret).kind = UNKNOWN;
            if function.kind == PARTIAL {
                partial = function.data.pointer.cast::<Partial>();
                lua = partial == vars::reovim_vars_get_partial(101_i32);
                name = if lua {
                    lua_name
                } else {
                    partial_name(e, partial)
                };
            } else {
                name = function.data.string;
                if name.is_null() || *name == 0 {
                    (crate::value::typval_retired::reovim_value_message)(eval_host::empty_func());
                    clear_value(&mut function);
                    return 0;
                }
            }
        } else {
            name = crate::value::host::empty();
        }
        let line = eval_host::cursor_line();
        let mut call = FuncExec {
            firstline: line,
            lastline: line,
            evaluate,
            partial,
            selfdict: dict,
            basetv: base,
            ..FuncExec::evaluated()
        };
        let result = parser::get_func_tv(e,
            name,
            if lua {
                (*arg).offset_from(name) as i32
            } else {
                -1
            },
            ret,
            arg,
            context,
            &mut call,
        );
        if evaluate {
            clear_value(&mut function);
        }
        result
    }
});
#[repr(C)]
#[derive(Clone, Copy)]
pub union BuiltinData {
    float: unsafe extern "C" fn(f64) -> f64,
    handler: *const c_void,
    null: *mut c_void,
}
#[repr(C)]
pub struct Builtin {
    name: *mut u8,
    min: u8,
    max: u8,
    base: u8,
    fast: bool,
    function: unsafe extern "C-unwind" fn(*mut Value, *mut Value, BuiltinData),
    data: BuiltinData,
}
evaluation!(check_internal_func, reovim_check_internal_func, (e, function: *const Builtin, argc: i32) -> i32, {
    // SAFETY: only immutable function metadata is read before diagnostics.
    unsafe {
        let message = if argc < i32::from((*function).min) {
            eval_host::too_few_args()
        } else if argc > i32::from((*function).max) {
            eval_host::too_many_args()
        } else {
            return i32::from((*function).base);
        };
        (crate::value::typval_retired::reovim_value_string_error)(message, (*function).name);
        -1
    }
});
evaluation!(call_internal_func, reovim_call_internal_func, (e, name: *const u8, argc: i32, args: *mut Value, ret: *mut Value) -> i32, {
    // SAFETY: original argument terminator and function-data union pass through unchanged.
    unsafe {
        let f = crate::value::expression::evaluator::vars::retired::builtin_lookup(name);
        if f.is_null() {
            return 0;
        }
        if argc < i32::from((*f).min) {
            return 2;
        }
        if argc > i32::from((*f).max) {
            return 1;
        }
        (*args.add(argc as usize)).kind = UNKNOWN;
        ((*f).function)(args, ret, (*f).data);
        5
    }
});
evaluation!(call_internal_method, reovim_call_internal_method, (e, name: *const u8, argc: i32, args: *const Value, ret: *mut Value, base: *const Value) -> i32, {
    // SAFETY: construct borrowed argv on the stack; base insertion does not acquire or release references.
    unsafe {
        let f = crate::value::expression::evaluator::vars::retired::builtin_lookup(name);
        if f.is_null() {
            return 0;
        }
        if (*f).base == 0 {
            return 8;
        }
        if argc + 1 < i32::from((*f).min) {
            return 2;
        }
        if argc + 1 > i32::from((*f).max) {
            return 1;
        }
        let index = if (*f).base == 255 {
            argc
        } else {
            i32::from((*f).base) - 1
        };
        if argc < index {
            return 2;
        }
        let mut argv = [empty_value(); 21];
        let idx = index as usize;
        let total = argc as usize;
        let src = core::slice::from_raw_parts(args, total);
        argv[..idx].copy_from_slice(&src[..idx]);
        argv[idx] = *base;
        argv[idx + 1..=total].copy_from_slice(&src[idx..total]);
        argv[total + 1].kind = UNKNOWN;
        ((*f).function)(argv.as_mut_ptr(), ret, (*f).data);
        5
    }
});
#[repr(C)]
pub struct ListLineCookie {
    list: *const List,
    item: *const ListItem,
}
evaluation!(get_list_line, reovim_get_list_line, (e, _character: i32, cookie: *mut c_void, _indent: i32, _concat: bool) -> *mut u8, {
    // SAFETY: advance the original list cookie even when checked conversion fails.
    unsafe {
        let cookie = cookie.cast::<ListLineCookie>();
        let item = (*cookie).item;
        if item.is_null() {
            return ptr::null_mut();
        }
        let mut buf = [0u8; 65];
        let s = value_string(ptr::addr_of!((*item).value), buf.as_mut_ptr());
        (*cookie).item = (*item).next;
        if s.is_null() {
            ptr::null_mut()
        } else {
            duplicate(s, garray::string_len(s))
        }
    }
});
#[inline]
fn unchecked_string(_e: &EvaluatorFrame, tv: &Value, buf: &mut [u8; 65]) -> *const u8 {
    // SAFETY: `tv` and `buf` are valid references; C's unchecked getter turns conversion failure into the empty string.
    unsafe {
        let s = value_string(tv, buf.as_mut_ptr());
        if s.is_null() {
            crate::value::host::empty()
        } else {
            s
        }
    }
}
pub fn reovim_f_char2nr(args: &mut [Value], ret: &mut Value) {
    use super::safe_tv;
    if let Some(arg1) = args.get(1)
        && arg1.kind != UNKNOWN
        && !safe_tv::check_num(arg1)
    {
        return;
    }
    let mut buf = [0u8; 65];
    let s = safe_tv::get_string_buf(&args[0], &mut buf).unwrap_or(c"");
    // SAFETY: `s` is a valid NUL-terminated CStr.
    let ch = unsafe { crate::utf8::reovim_utf_ptr2char(s.as_ptr().cast()) };
    safe_tv::set_number(ret, i64::from(ch));
}
use crate::value::expression::text::reovim_rem_backslash as evaluator_escape_remove;
evaluation!(f_escape, reovim_f_escape, (e, args: *mut Value, ret: *mut Value) -> (), {
    // SAFETY: both temporary number buffers stay live through the directly connected Rust escape kernel.
    unsafe {
        let mut first = [0u8; 65];
        let mut second = [0u8; 65];
        let s = unchecked_string(e, &*args, &mut first);
        let escapes = unchecked_string(e, &*args.add(1), &mut second);
        (*ret).data.string = crate::text_unicode::reovim_text_escape(
            s,
            escapes,
            92,
            false,
            evaluator_escape_remove,
            crate::value::expression::evaluator::retired::hosts::utf8proc_grapheme_break_stateful,
            *crate::startup::globals_retired::p_arshape.get().cast_const().cast::<i32>() != 0 && *crate::startup::globals_retired::p_tbidi.get().cast_const().cast::<i32>() == 0,
            crate::value::expression::evaluator::retired::hosts::xmalloc,
        );
        (*ret).kind = STRING;
    }
});
evaluation!(f_eval, reovim_f_eval, (e, args: *mut Value, ret: *mut Value) -> (), {
    // SAFETY: restore the defined numeric default on failure, retaining the parser's diagnostic order.
    unsafe {
        let mut buf = [0u8; 65];
        let s = value_string(args, buf.as_mut_ptr());
        let mut p = if s.is_null() {
            ptr::null_mut()
        } else {
            whitespace(s.cast_mut())
        };
        let start = p;
        if s.is_null() || eval1(e, &mut p, ret, eval_host::evaluate_context()) == 0 {
            if !start.is_null() && !crate::value::expression::evaluator::vars::retired::reovim_evaluator_aborting() {
                (crate::value::typval_retired::reovim_value_string_error)(eval_host::invexpr(), start);
            }
            *eval_host::need_clear_eos() = false;
            (*ret).kind = NUMBER;
            (*ret).data.number = 0;
        } else if *p != 0 {
            (crate::value::typval_retired::reovim_value_string_error)(eval_host::trailing_arg(), p);
        }
    }
});
evaluation!(f_printf, reovim_f_printf, (e, args: *mut Value, ret: *mut Value) -> (), {
    // SAFETY: two formatting passes share a live format buffer; preexisting error state is merged after both passes.
    unsafe {
        (*ret).kind = STRING;
        (*ret).data.string = ptr::null_mut();
        let saved = *crate::startup::globals_retired::did_emsg.get().cast::<i32>();
        *crate::startup::globals_retired::did_emsg.get().cast::<i32>() = 0;
        let mut buf = [0u8; 65];
        let fmt = unchecked_string(e, &*args, &mut buf);
        let len = crate::format::output::reovim_vsnprintf_typval(ptr::null_mut(), 0, fmt, ptr::null_mut(), args.add(1));
        if *crate::startup::globals_retired::did_emsg.get().cast::<i32>() == 0 {
            let out = crate::value::expression::evaluator::retired::hosts::xmalloc(len as usize + 1);
            (*ret).data.string = out;
            crate::format::output::reovim_vsnprintf_typval(out, len as usize + 1, fmt, ptr::null_mut(), args.add(1));
        }
        *crate::startup::globals_retired::did_emsg.get().cast::<i32>() |= saved;
    }
});
pub fn reovim_f_str2float(args: &mut [Value], ret: &mut Value) {
    use super::safe_tv;
    let mut buf = [0u8; 65];
    let s = safe_tv::get_string_buf(&args[0], &mut buf).unwrap_or(c"");
    let bytes = s.to_bytes();
    fn skip_ws(b: &[u8]) -> &[u8] {
        let idx = b
            .iter()
            .position(|&c| !matches!(c, b' ' | b'\t'))
            .unwrap_or(b.len());
        &b[idx..]
    }
    let rest = skip_ws(bytes);
    let negative = rest.first() == Some(&b'-');
    let rest = if matches!(rest.first(), Some(b'+' | b'-')) {
        skip_ws(&rest[1..])
    } else {
        rest
    };
    let offset = bytes.len() - rest.len();
    let mut val = 0.0f64;
    // SAFETY: `s.as_ptr().add(offset)` is within the NUL-terminated CStr `s`.
    unsafe {
        super::reovim_string2float(s.as_ptr().cast::<u8>().add(offset), &mut val);
    }
    if negative {
        val *= -1.0;
    }
    safe_tv::set_float(ret, val);
}
pub fn reovim_f_submatch(args: &mut [Value], ret: &mut Value) {
    use super::safe_tv;
    let (index_i64, error) = safe_tv::get_number_checked(&args[0]);
    if error {
        return;
    }
    let index = index_i64 as i32;
    if !(0..10).contains(&index) {
        safe_tv::emit_arg_error(c"E935: Invalid submatch number: %d", index);
        return;
    }
    let list = if let Some(arg1) = args.get(1).filter(|v| v.kind != UNKNOWN) {
        let (v, err) = safe_tv::get_number_checked(arg1);
        if err {
            return;
        }
        v as i32
    } else {
        0
    };
    // SAFETY: `index` is validated in `0..10`; submatch globals are live on the main thread.
    unsafe {
        if list == 0 {
            ret.kind = STRING;
            ret.data.string = eval_host::submatch_string(index);
        } else {
            ret.kind = LIST;
            ret.data.list = eval_host::submatch_list(index);
        }
    }
}
evaluation!(f_substitute, reovim_f_substitute, (e, args: *mut Value, ret: *mut Value) -> (), {
    // SAFETY: conversions retain all buffers until substitution service returns; callback expressions remain borrowed.
    unsafe {
        let mut textbuf = [0u8; 65];
        let mut patbuf = [0u8; 65];
        let mut subbuf = [0u8; 65];
        let mut flagbuf = [0u8; 65];
        let text = value_string(args, textbuf.as_mut_ptr());
        let pat = value_string(args.add(1), patbuf.as_mut_ptr());
        let flags = value_string(args.add(3), flagbuf.as_mut_ptr());
        let function = matches!((*args.add(2)).kind, FUNC | PARTIAL);
        let expr = if function {
            args.add(2)
        } else {
            ptr::null_mut()
        };
        let sub = if function {
            ptr::null()
        } else {
            value_string(args.add(2), subbuf.as_mut_ptr())
        };
        (*ret).kind = STRING;
        (*ret).data.string = if text.is_null()
            || pat.is_null()
            || (sub.is_null() && expr.is_null())
            || flags.is_null()
        {
            ptr::null_mut()
        } else {
            parser::do_string_sub(e,
                text.cast_mut(),
                garray::string_len(text),
                pat.cast_mut(),
                sub.cast_mut(),
                expr,
                flags.cast_mut(),
                ptr::null_mut(),
            )
        };
    }
});
evaluation!(f_exists, reovim_f_exists, (e, args: *mut Value, ret: *mut Value) -> (), {
    // SAFETY: each namespace preserves original expansion/lookup and trailing-input handling.
    unsafe {
        let mut buf = [0u8; 65];
        let mut p = unchecked_string(e, &*args, &mut buf);
        let n = match *p {
            b'$' => {
                if eval_host::environment_exists(p.add(1), false) {
                    1
                } else {
                    let expanded = crate::value::expression::evaluator::vars::retired::reovim_evaluator_expand_env(p);
                    let exists = !expanded.is_null() && *expanded != b'$';
                    crate::allocation::xfree(expanded.cast());
                    i32::from(exists)
                }
            }
            b'&' | b'+' => {
                let result = parser::eval_option(e, &mut p, ptr::null_mut(), true);
                i32::from(result != 0 && *whitespace(p.cast_mut()) == 0)
            }
            b'*' => {
                let bytes = std::ffi::CStr::from_ptr(p.cast()).to_bytes();
                i32::from(if bytes.starts_with(b"*v:lua.") {
                    crate::value::expression::evaluator::vars::retired::reovim_evaluator_lua_exists(p.add(7))
                } else {
                    eval_host::function_exists(p.add(1), false)
                })
            }
            b':' => crate::value::expression::evaluator::vars::retired::reovim_evaluator_command_exists(p.add(1)),
            b'#' => i32::from(if *p.add(1) == b'#' {
                crate::autocmd::retired::autocmd_supported(p.add(2))
            } else {
                crate::autocmd::retired::au_exists(p.add(1))
            }),
            _ => i32::from(parser::var_exists(e, p)),
        };
        (*ret).data.number = i64::from(n);
    }
});
evaluation!(f_dictwatcheradd, reovim_f_dictwatcheradd, (e, args: *mut Value, _ret: *mut Value) -> (), {
    // SAFETY: validate each argument in C order and transfer callback ownership into the watcher.
    unsafe {
        if eval_host::secure() {
            return;
        }
        if (*args).kind != DICT {
            (crate::value::typval_retired::reovim_value_string_error)(eval_host::invarg(), c"dict".as_ptr().cast());
            return;
        }
        if (*args).data.dict.is_null() {
            variable_error(
                e,
                eval_host::readonly_var(),
                c"dictwatcheradd() argument".as_ptr().cast(),
                crate::value::TV_TRANSLATE,
            );
            return;
        }
        if !matches!((*args.add(1)).kind, STRING | NUMBER) {
            (crate::value::typval_retired::reovim_value_string_error)(eval_host::invarg(), c"key".as_ptr().cast());
            return;
        }
        let mut buf = [0u8; 65];
        let key = value_string(args.add(1), buf.as_mut_ptr());
        if key.is_null() {
            return;
        }
        let mut callback = empty_callback();
        if !callback_from_typval(e, &mut callback, args.add(2)) {
            (crate::value::typval_retired::reovim_value_string_error)(eval_host::invarg(), c"funcref".as_ptr().cast());
            return;
        }
        tv_dict_watcher_add(
            &e.expression,
            (*args).data.dict,
            key,
            garray::string_len(key),
            &callback,
        );
    }
});
evaluation!(f_dictwatcherdel, reovim_f_dictwatcherdel, (e, args: *mut Value, _ret: *mut Value) -> (), {
    // SAFETY: temporary callback owns its reference through matching and is freed whether or not a watcher exists.
    unsafe {
        if eval_host::secure() {
            return;
        }
        if (*args).kind != DICT {
            (crate::value::typval_retired::reovim_value_string_error)(eval_host::invarg(), c"dict".as_ptr().cast());
            return;
        }
        if !matches!((*args.add(2)).kind, FUNC | STRING) {
            (crate::value::typval_retired::reovim_value_string_error)(eval_host::invarg(), c"funcref".as_ptr().cast());
            return;
        }
        let mut buf = [0u8; 65];
        let key = value_string(args.add(1), buf.as_mut_ptr());
        if key.is_null() {
            return;
        }
        let mut callback = empty_callback();
        if !callback_from_typval(e, &mut callback, args.add(2)) {
            return;
        }
        if !tv_dict_watcher_remove(
            &e.expression,
            (*args).data.dict,
            key,
            garray::string_len(key),
            &callback,
        ) {
            (crate::value::typval_retired::reovim_value_message)(
                c"Couldn't find a watcher matching key and callback"
                    .as_ptr()
                    .cast(),
            );
        }
        callback_free(&e.expression, &mut callback);
    }
});
evaluation!(f_call, reovim_f_call, (e, args: *mut Value, ret: *mut Value) -> (), {
    // SAFETY: translated function names and Lua registrations retain original ownership until dispatch completes.
    unsafe {
        if reovim_tv_check_for_list_arg(args, 1) == 0 || (*args.add(1)).data.list.is_null()
        {
            return;
        }
        let mut owned = false;
        let mut partial = ptr::null_mut();
        let mut buf = [0u8; 65];
        let mut name = match (*args).kind {
            FUNC => (*args).data.string,
            PARTIAL => {
                partial = (*args).data.pointer.cast::<Partial>();
                partial_name(e, partial)
            }
            _ => {
                if crate::value::expression::evaluator::vars::retired::reovim_evaluator_lua_table(args) {
                    owned = true;
                    crate::value::expression::evaluator::vars::retired::reovim_evaluator_lua_register_table(args)
                } else {
                    unchecked_string(e, &*args, &mut buf).cast_mut()
                }
            }
        };
        if name.is_null() || *name == 0 {
            return;
        }
        let mut free = ptr::null_mut();
        if (*args).kind == STRING {
            let mut p = name;
            free = userfunc::reovim_user_trans_function_name(
                &mut p,
                false,
                3,
                ptr::null_mut(),
                ptr::null_mut(),
            );
            if free.is_null() {
                eval_host::function_error(eval_host::unknown_func(), name);
                return;
            }
            name = free;
        }
        let mut dict = ptr::null_mut();
        let valid = if (*args.add(2)).kind != UNKNOWN {
            let valid = reovim_tv_check_for_dict_arg(args, 2) != 0;
            if valid {
                dict = (*args.add(2)).data.dict;
            }
            valid
        } else {
            true
        };
        if valid {
            parser::func_call(e, name, args.add(1), partial, dict, ret);
        }
        if owned {
            (crate::value::typval_retired::reovim_value_func_unref)(name);
        }
        crate::allocation::xfree(free.cast());
    }
});
evaluation!(f_luaeval, reovim_f_luaeval, (e, args: *mut Value, ret: *mut Value) -> (), {
    // SAFETY: checked source converts into the exact borrowed String span accepted by Lua.
    unsafe {
        let mut buf = [0u8; 65];
        let text = value_string(args, buf.as_mut_ptr());
        if !text.is_null() {
            crate::value::expression::evaluator::vars::retired::reovim_evaluator_lua_eval(text, garray::string_len(text), args.add(1), ret);
        }
    }
});
#[repr(C)]
#[derive(Clone, Copy, Default)]
pub struct Position {
    pub line: i32,
    pub column: i32,
    added: i32,
}

/// Safe `const` empty [`CallbackReader`] (replaces `MaybeUninit::<CallbackReader>::zeroed()`).
#[inline]
pub(super) const fn empty_callback_reader() -> crate::value::abi_types::CallbackReader {
    crate::value::abi_types::CallbackReader {
        callback: empty_callback(),
        dict: ptr::null_mut(),
        buffer: crate::value::expression::empty_zeroed_garray(),
        eof: false,
        buffered: false,
        forward_error: false,
        kind: ptr::null(),
    }
}

/// Safe `const` empty [`userfunc::SavedCall`] (replaces `MaybeUninit::<SavedCall>::uninit()`).
#[inline]
pub(super) const fn empty_saved_call() -> userfunc::SavedCall {
    userfunc::SavedCall {
        top: ptr::null_mut(),
        next: ptr::null_mut(),
    }
}

/// Safe `const` empty [`ApiObject`] (replaces `MaybeUninit::<ApiObject>::uninit()`).
#[inline]
pub(super) const fn empty_api_object() -> crate::decoration::ApiObject {
    crate::decoration::ApiObject {
        kind: 0,
        data: crate::decoration::ApiData { integer: 0 },
    }
}

/// Safe `const` empty [`parser::ScriptContext`] (replaces `MaybeUninit::<ScriptContext>::uninit()`).
#[inline]
pub(super) const fn empty_script_context() -> parser::ScriptContext {
    parser::ScriptContext {
        id: 0,
        sequence: 0,
        line: 0,
        channel: 0,
    }
}
evaluation!(list2fpos, reovim_list2fpos, (e, arg: *mut Value, position: *mut Position, number: *mut i32, wanted: *mut i32, charcol: bool) -> i32, {
    // SAFETY: preserve int narrowing and optional fnum/coladd/curswant fields, including zero-line cursor fallback.
    unsafe {
        if (*arg).kind != LIST {
            return 0;
        }
        let list = (*arg).data.list;
        let len = list_len(list);
        let has_buffer = !number.is_null();
        if list.is_null()
            || len < if has_buffer { 3 } else { 2 }
            || len > if has_buffer { 5 } else { 4 }
        {
            return 0;
        }
        let mut i = 0;
        if has_buffer {
            let mut n = list_find_nr(list, i, ptr::null_mut()) as i32;
            i += 1;
            if n < 0 {
                return 0;
            }
            if n == 0 {
                n = reovim_state::typed_refs::BufferRef::from_raw_unchecked(
                    *eval_host::current_buffer(),
                )
                .read(reovim_state::typed_refs::buf::NUMBER);
            }
            *number = n;
        }
        let line = list_find_nr(list, i, ptr::null_mut()) as i32;
        i += 1;
        if line < 0 {
            return 0;
        }
        (*position).line = line;
        let mut column = list_find_nr(list, i, ptr::null_mut()) as i32;
        i += 1;
        if column < 0 {
            return 0;
        }
        if charcol {
            let buffer = eval_host::find_buffer(if has_buffer {
                *number
            } else {
                reovim_state::typed_refs::BufferRef::from_raw_unchecked(
                    *eval_host::current_buffer(),
                )
                .read(reovim_state::typed_refs::buf::NUMBER)
            });
            let Some(buf_ref) = reovim_state::typed_refs::BufferRef::from_raw(buffer) else {
                return 0;
            };
            if buf_ref.read(reovim_state::typed_refs::buf::MEMFILE).is_null() {
                return 0;
            }
            column = parser::reovim_buf_charidx_to_byteidx(
                buffer,
                if line == 0 {
                    eval_host::cursor_line()
                } else {
                    line
                },
                column,
            )
            .wrapping_add(1);
        }
        (*position).column = column;
        let extra = list_find_nr(list, i, ptr::null_mut()) as i32;
        (*position).added = extra.max(0);
        if !wanted.is_null() {
            *wanted = list_find_nr(list, i + 1, ptr::null_mut()) as i32;
        }
        1
    }
});
thread_local! {
    static VARIABLE_INDEX: core::cell::Cell<i32> = const { core::cell::Cell::new(-1) };
}

evaluation!(get_expr_name, reovim_get_expr_name, (e, expand: *mut c_void, index: i32) -> *mut u8, {
    if index == 0 {
        VARIABLE_INDEX.set(-1);
    }
    if VARIABLE_INDEX.get() < 0 {
        // SAFETY: `expand` is a valid completion context owned by the caller.
        let name = unsafe {
            crate::value::expression::evaluator::vars::retired::reovim_evaluator_function_completion(
                expand, index,
            )
        };
        if !name.is_null() {
            return name;
        }
    }
    let next = VARIABLE_INDEX.get().wrapping_add(1);
    VARIABLE_INDEX.set(next);
    // SAFETY: `expand` is valid and `e` is the active `EvaluatorHost`.
    unsafe { eval_host::variable_completion(expand, next) }
});
#[repr(C)]
pub struct RandomState {
    words: [u32; 4],
    initialized: bool,
}
evaluation!(f_rand, reovim_f_rand, (e, args: *mut Value, ret: *mut Value) -> (), {
    // SAFETY: RNG state belongs to the main editor thread; user seeds retain original list lookup/cache effects.
    unsafe {
        let result;
        if (*args).kind == UNKNOWN {
            let state = eval_host::random();
            if !(*state).initialized {
                let mut seed = 0;
                crate::value::expression::evaluator::retired::hosts::reovim_expression_seed(&mut seed);
                for i in 0..4 {
                    (*state).words[i] = super::splitmix32_step(&mut seed);
                }
                (*state).initialized = true;
            }
            result = super::xoshiro128starstar_step(&mut (*state).words);
        } else if (*args).kind == LIST && list_len((*args).data.list) == 4 {
            let list = (*args).data.list;
            let mut slots = [ptr::null_mut(); 4];
            let mut seed = [0u32; 4];
            for (i, slot) in slots.iter_mut().enumerate() {
                let item = list_find(list, i as i32);
                *slot = ptr::addr_of_mut!((*item).value);
            }
            if slots.iter().all(|&v| (*v).kind == NUMBER) {
                for i in 0..4 {
                    seed[i] = (*slots[i]).data.number as u32;
                }
                result = super::xoshiro128starstar_step(&mut seed);
                for i in 0..4 {
                    (*slots[i]).data.number = i64::from(seed[i]);
                }
            } else {
                let mut buf = [0u8; 65];
                (crate::value::typval_retired::reovim_value_string_error)(eval_host::invarg(), unchecked_string(e, &*args, &mut buf));
                (*ret).kind = NUMBER;
                (*ret).data.number = -1;
                return;
            }
        } else {
            let mut buf = [0u8; 65];
            (crate::value::typval_retired::reovim_value_string_error)(eval_host::invarg(), unchecked_string(e, &*args, &mut buf));
            (*ret).kind = NUMBER;
            (*ret).data.number = -1;
            return;
        }
        (*ret).kind = NUMBER;
        (*ret).data.number = i64::from(result);
    }
});
#[repr(C)]
pub struct LValue {
    name: *const u8,
    len: usize,
    expanded: *mut u8,
    tv: *mut Value,
    item: *mut ListItem,
    list: *mut List,
    range: bool,
    empty_end: bool,
    first: i32,
    last: i32,
    dict: *mut Dict,
    dict_item: *mut DictItem,
    key: *mut u8,
    blob: *mut Blob,
}

impl Default for LValue {
    fn default() -> Self {
        Self {
            name: ptr::null(),
            len: 0,
            expanded: ptr::null_mut(),
            tv: ptr::null_mut(),
            item: ptr::null_mut(),
            list: ptr::null_mut(),
            range: false,
            empty_end: false,
            first: 0,
            last: 0,
            dict: ptr::null_mut(),
            dict_item: ptr::null_mut(),
            key: ptr::null_mut(),
            blob: ptr::null_mut(),
        }
    }
}
evaluation!(do_lock_var, reovim_do_lock_var, (e, value: *mut LValue, _name_end: *mut u8, command: *mut c_void, deep: i32) -> i32, {
    // SAFETY: list range indices and variable flags are updated in original callback order.
    unsafe {
        let lock = crate::value::expression::evaluator::vars::retired::reovim_evaluator_command_lock(command);
        if (*value).tv.is_null() {
            let name = (*value).name;
            if *name == b'$' {
                (crate::value::typval_retired::reovim_value_string_error)(eval_host::lock_unlock(), name);
                return 0;
            }
            let item = find_var(e, name, (*value).len, ptr::null_mut(), 1);
            if item.is_null() {
                return 0;
            }
            if (*item).flags & 4 != 0 && !matches!((*item).value.kind, DICT | LIST) {
                (crate::value::typval_retired::reovim_value_string_error)(eval_host::lock_unlock(), name);
                return 0;
            }
            if lock {
                (*item).flags |= 8;
            } else {
                (*item).flags &= !8;
            }
            if deep != 0 {
                crate::value::expression::evaluator::vars::retired::reovim_evaluator_item_lock(ptr::addr_of_mut!((*item).value), deep, lock, false);
            }
        } else if deep != 0 {
            if (*value).range {
                let mut item = (*value).item;
                while !item.is_null() && ((*value).empty_end || (*value).last >= (*value).first) {
                    crate::value::expression::evaluator::vars::retired::reovim_evaluator_item_lock(ptr::addr_of_mut!((*item).value), deep, lock, false);
                    item = (*item).next;
                    (*value).first = (*value).first.wrapping_add(1);
                }
            } else if !(*value).list.is_null() {
                crate::value::expression::evaluator::vars::retired::reovim_evaluator_item_lock(ptr::addr_of_mut!((*(*value).item).value), deep, lock, false);
            } else {
                crate::value::expression::evaluator::vars::retired::reovim_evaluator_item_lock(
                    ptr::addr_of_mut!((*(*value).dict_item).value),
                    deep,
                    lock,
                    false,
                );
            }
        }
        1
    }
});
pub use crate::value::abi_types::{NativeString, OptionData, OptionValue};
evaluation!(tv_to_optval, reovim_tv_to_optval, (e, tv: *mut Value, index: i32, option: *const u8, error: *mut bool) -> OptionValue, {
    // SAFETY: active option union member follows queried native type; borrowed strings are copied for ownership.
    unsafe {
        let mut result = OptionValue {
            kind: -1,
            data: OptionData {
                string: NativeString {
                    data: ptr::null_mut(),
                    len: 0,
                },
            },
        };
        let mut failed = false;
        let tty = crate::value::expression::evaluator::vars::retired::reovim_evaluator_option_tty(option);
        let boolean = !tty && crate::value::expression::evaluator::vars::retired::reovim_evaluator_option_type(index, 0);
        let number = !tty && crate::value::expression::evaluator::vars::retired::reovim_evaluator_option_type(index, 1);
        let string = tty || crate::value::expression::evaluator::vars::retired::reovim_evaluator_option_type(index, 2);
        if !tty && crate::value::expression::evaluator::vars::retired::reovim_evaluator_option_func(index) && matches!((*tv).kind, FUNC | PARTIAL) {
            let data = eval_host::encode_string(tv, ptr::null_mut());
            failed = data.is_null();
            result = OptionValue {
                kind: 2,
                data: OptionData {
                    string: NativeString {
                        data,
                        len: if data.is_null() {
                            0
                        } else {
                            garray::string_len(data)
                        },
                    },
                },
            };
        } else if boolean || number {
            let n = if number {
                value_number(tv, &mut failed)
            } else {
                eval_host::bool_check(tv, &mut failed)
            };
            if !failed && (*tv).kind == STRING && n == 0 {
                let s = (*tv).data.string;
                let valid_zero = !s.is_null()
                    && is_all_zero_ascii(core::ffi::CStr::from_ptr(s.cast()).to_bytes());
                if !valid_zero {
                    failed = true;
                    let fmt = crate::value::typval_retired::reovim_value_translate(
                        c"E521: Number required: &%s = '%s'".as_ptr().cast(),
                    );
                    crate::message::semsg_fmt(
                        fmt,
                        &[
                            crate::message::FormatArg::Str(option),
                            crate::message::FormatArg::Str(if s.is_null() {
                                crate::value::host::empty()
                            } else {
                                s
                            }),
                        ],
                    );
                }
            }
            result = if number {
                OptionValue {
                    kind: 1,
                    data: OptionData { number: n },
                }
            } else {
                OptionValue {
                    kind: 0,
                    data: OptionData {
                        boolean: if n == 0 {
                            0
                        } else if n >= 1 {
                            1
                        } else {
                            -1
                        },
                    },
                }
            };
        } else if string {
            if !matches!((*tv).kind, BOOL | SPECIAL) {
                let mut buf = [0u8; 65];
                let s = value_string(tv, buf.as_mut_ptr());
                failed = s.is_null();
                let len = if s.is_null() {
                    0
                } else {
                    garray::string_len(s)
                };
                result = OptionValue {
                    kind: 2,
                    data: OptionData {
                        string: NativeString {
                            data: if s.is_null() {
                                ptr::null_mut()
                            } else {
                                duplicate(s, len)
                            },
                            len,
                        },
                    },
                };
            } else if !tty {
                failed = true;
                (crate::value::typval_retired::reovim_value_message)(eval_host::string_required());
            }
        } else {
            std::process::abort();
        }
        if !error.is_null() {
            *error = failed;
        }
        result
    }
});
evaluation!(optval_as_tv, reovim_optval_as_tv, (_e, value: OptionValue, numeric_bool: bool) -> Value, {
    // SAFETY: native option tag selects exactly one initialized union member.
    unsafe {
        let mut ret = Value {
            kind: SPECIAL,
            lock: 0,
            data: Payload { number: 0 },
        };
        match value.kind {
            -1 => {}
            0 => {
                if numeric_bool {
                    ret.kind = NUMBER;
                    ret.data.number = i64::from(value.data.boolean);
                } else if value.data.boolean != -1 {
                    ret.kind = BOOL;
                    ret.data.small = i32::from(value.data.boolean == 1);
                }
            }
            1 => {
                ret.kind = NUMBER;
                ret.data.number = value.data.number;
            }
            2 => {
                ret.kind = STRING;
                ret.data.string = value.data.string.data;
            }
            _ => unreachable!(),
        }
        ret
    }
});
evaluation!(set_option_from_tv, reovim_set_option_from_tv, (e, name: *const u8, tv: *mut Value) -> (), {
    // SAFETY: owned option storage is released after set, including error paths.
    unsafe {
        let index = eval_host::option_find(name);
        if index == -1 {
            (crate::value::typval_retired::reovim_value_string_error)(eval_host::unknown_option(), name);
            return;
        }
        let mut failed = false;
        let value = tv_to_optval(e, tv, index, name, &mut failed);
        if !failed {
            let message = crate::options::reovim_set_option_value_handle_tty(
                name,
                index,
                core::mem::transmute::<OptionValue, crate::options::OptionValue>(value),
                2,
            );
            if !message.is_null() {
                (crate::value::typval_retired::reovim_value_message)(message);
            }
        }
        crate::options::reovim_optval_free(core::mem::transmute::<
            OptionValue,
            crate::options::OptionValue,
        >(value));
    }
});
pub use crate::value::abi_types::{AutoCommandSave, BufferReference};
#[repr(C)]
pub struct WindowSwitch {
    window: *mut c_void,
    tab: *mut c_void,
    same: bool,
    visual: bool,
}

impl Default for WindowSwitch {
    #[inline]
    fn default() -> Self {
        Self {
            window: ptr::null_mut(),
            tab: ptr::null_mut(),
            same: false,
            visual: false,
        }
    }
}
#[inline]
fn set_scoped_variable(_e: &EvaluatorFrame, scope: u8, name_bytes: &[u8], tv: &mut Value) {
    let full_len = name_bytes.len() + 2;
    let mut stack = [0u8; 128];
    let mut heap = Vec::new();
    let ptr = if full_len < stack.len() {
        stack[0] = scope;
        stack[1] = b':';
        stack[2..full_len].copy_from_slice(name_bytes);
        stack.as_ptr()
    } else {
        heap.reserve(full_len + 1);
        heap.push(scope);
        heap.push(b':');
        heap.extend_from_slice(name_bytes);
        heap.push(0);
        heap.as_ptr()
    };
    // SAFETY: `ptr` points to a live NUL-terminated buffer of length `full_len` across `set_var`.
    unsafe { eval_host::set_var(ptr, full_len, tv, true) };
}
evaluation!(f_setbufvar, reovim_f_setbufvar, (e, args: *mut Value, _ret: *mut Value) -> (), {
    // SAFETY: buffer context changes restore after option/variable callbacks, exactly in C order.
    unsafe {
        if eval_host::secure() || !tv_check_str_or_nr(&e.expression, args) {
            return;
        }
        let mut buf = [0u8; 65];
        let name = value_string(args.add(1), buf.as_mut_ptr());
        let buffer = crate::value::expression::evaluator::vars::retired::reovim_evaluator_value_buffer(args, false);
        if buffer.is_null() || name.is_null() {
            return;
        }
        if *name == b'&' {
            let mut saved = empty_autocmd_save();
            eval_host::prepare_buffer(&mut saved, buffer);
            set_option_from_tv(e, name.add(1), args.add(2));
            eval_host::restore_buffer(&mut saved);
        } else {
            let original = *eval_host::current_buffer();
            *eval_host::current_buffer() = buffer;
            set_scoped_variable(e, b'b', core::ffi::CStr::from_ptr(name.cast()).to_bytes(), &mut *args.add(2));
            *eval_host::current_buffer() = original;
        }
    }
});
evaluation!(f_settabvar, reovim_f_settabvar, (e, args: *mut Value, _ret: *mut Value) -> (), {
    // SAFETY: saved tabs are restored only if still live after variable callbacks.
    unsafe {
        if eval_host::secure() {
            return;
        }
        let tab = eval_host::find_tab(value_number(args, ptr::null_mut()) as i32);
        let mut buf = [0u8; 65];
        let name = value_string(args.add(1), buf.as_mut_ptr());
        if name.is_null() || tab.is_null() {
            return;
        }
        let original = *eval_host::current_tab();
        let last = *eval_host::last_tab();
        eval_host::goto_tab(tab, false, false);
        set_scoped_variable(e, b't', core::ffi::CStr::from_ptr(name.cast()).to_bytes(), &mut *args.add(2));
        if eval_host::valid_tab(original) {
            eval_host::goto_tab(original, false, false);
            if eval_host::valid_tab(last) {
                *eval_host::last_tab() = last;
            }
        }
    }
});
evaluation!(setwinvar, reovim_setwinvar, (e, args: *mut Value, offset: i32) -> (), {
    // SAFETY: window switching can fail; the saved switch state is restored whenever a switch was attempted.
    unsafe {
        if eval_host::secure() {
            return;
        }
        let tab = if offset == 1 {
            eval_host::find_tab(value_number(args, ptr::null_mut()) as i32)
        } else {
            *eval_host::current_tab()
        };
        let win = crate::value::window::reovim_find_win_by_nr(args.add(offset as usize), tab);
        let mut buf = [0u8; 65];
        let name = value_string(args.add(offset as usize + 1), buf.as_mut_ptr());
        let tv = args.add(offset as usize + 2);
        if win.is_null() || name.is_null() {
            return;
        }
        let switch = tab != *eval_host::current_tab() || win != *eval_host::current_window();
        let mut saved = WindowSwitch::default();
        if !switch || crate::value::window::reovim_switch_win(ptr::addr_of_mut!(saved).cast(), win, tab, true) != 0 {
            if *name == b'&' {
                set_option_from_tv(e, name.add(1), tv);
            } else {
                set_scoped_variable(e, b'w', core::ffi::CStr::from_ptr(name.cast()).to_bytes(), &mut *tv);
            }
        }
        if switch {
            crate::value::window::reovim_restore_win(ptr::addr_of_mut!(saved).cast(), true);
        }
    }
});
evaluation!(get_var_from, reovim_get_var_from, (e, name: *const u8, ret: *mut Value, default: *mut Value, scope: i32, tab: *mut c_void, win: *mut c_void, buffer: *mut c_void) -> (), {
    // SAFETY: optional context switching brackets all lookups and restores even when a lookup fails.
    unsafe {
        let mut done = false;
        let change_buffer = !buffer.is_null() && scope == 98;
        let _emsg_off = EmsgOffGuard::enter();
        (*ret).kind = STRING;
        (*ret).data.string = ptr::null_mut();
        if !name.is_null() && !tab.is_null() && !win.is_null() && (scope != 98 || !buffer.is_null())
        {
            let switch = (tab != *eval_host::current_tab() || win != *eval_host::current_window()) && !change_buffer;
            let mut saved = WindowSwitch::default();
            if !switch || crate::value::window::reovim_switch_win(ptr::addr_of_mut!(saved).cast(), win, tab, true) != 0 {
                if *name == b'&' && scope != 116 {
                    let original = *eval_host::current_buffer();
                    if change_buffer {
                        *eval_host::current_buffer() = buffer;
                    }
                    if *name.add(1) == 0 {
                        let dict = crate::options::reovim_get_winbuf_options(i32::from(scope == 98));
                        if !dict.is_null() {
                            (*ret).kind = DICT;
                            (*ret).data.dict = dict;
                            (*dict).refs += 1;
                            done = true;
                        }
                    } else {
                        let mut n = name;
                        if parser::eval_option(e, &mut n, ret, true) != 0 {
                            done = true;
                        }
                    }
                    *eval_host::current_buffer() = original;
                } else {
                    let target = if scope == 98 {
                        buffer
                    } else if scope == 119 {
                        win
                    } else {
                        tab
                    };
                    if *name == 0 {
                        let item = match scope as u8 {
                            b'b' => reovim_state::typed_refs::BufferRef::from_raw_unchecked(target)
                                .field(reovim_state::typed_refs::buf::SCOPE_VARIABLE)
                                .cast::<DictItem>(),
                            b'w' => reovim_state::typed_refs::WindowRef::from_raw_unchecked(target)
                                .field(reovim_state::typed_refs::win::WINVAR)
                                .cast::<DictItem>(),
                            _ => reovim_state::typed_refs::TabpageRef::from_raw_unchecked(target)
                                .field(reovim_state::typed_refs::tab::WINVAR)
                                .cast::<DictItem>(),
                        };
                        copy_temporary(&(*item).value, &mut *ret);
                        done = true;
                    } else {
                        let dict = match scope as u8 {
                            b'b' => reovim_state::typed_refs::BufferRef::from_raw_unchecked(target)
                                .read(reovim_state::typed_refs::buf::VARS)
                                .cast::<Dict>(),
                            b'w' => reovim_state::typed_refs::WindowRef::from_raw_unchecked(target)
                                .read(reovim_state::typed_refs::win::VARS)
                                .cast::<Dict>(),
                            _ => reovim_state::typed_refs::TabpageRef::from_raw_unchecked(target)
                                .read(reovim_state::typed_refs::tab::VARS)
                                .cast::<Dict>(),
                        };
                        let item = find_var_in_ht(
                            e,
                            ptr::addr_of_mut!((*dict).table),
                            scope,
                            name,
                            garray::string_len(name),
                            0,
                        );
                        if !item.is_null() {
                            copy_temporary(&(*item).value, &mut *ret);
                            done = true;
                        }
                    }
                }
            }
            if switch {
                crate::value::window::reovim_restore_win(ptr::addr_of_mut!(saved).cast(), true);
            }
        }
        if !done && (*default).kind != UNKNOWN {
            copy_temporary(&*default, &mut *ret);
        }
    }
});
evaluation!(getwinvar, reovim_getwinvar, (e, args: *mut Value, ret: *mut Value, offset: i32) -> (), {
    // SAFETY: target resolution retains C's tab-number narrowing and checked name conversion.
    unsafe {
        let tab = if offset == 1 {
            eval_host::find_tab(value_number(args, ptr::null_mut()) as i32)
        } else {
            *eval_host::current_tab()
        };
        let win = crate::value::window::reovim_find_win_by_nr(args.add(offset as usize), tab);
        let mut buf = [0u8; 65];
        let name = value_string(args.add(offset as usize + 1), buf.as_mut_ptr());
        get_var_from(
            e,
            name,
            ret,
            args.add(offset as usize + 2),
            119,
            tab,
            win,
            ptr::null_mut(),
        );
    }
});
evaluation!(f_gettabvar, reovim_f_gettabvar, (e, args: *mut Value, ret: *mut Value) -> (), {
    // SAFETY: choose firstwin for current or empty tab as C does before scoped lookup.
    unsafe {
        let mut buf = [0u8; 65];
        let name = value_string(args.add(1), buf.as_mut_ptr());
        let tab = eval_host::find_tab(value_number(args, ptr::null_mut()) as i32);
        let win = if let Some(tab_ref) = reovim_state::typed_refs::TabpageRef::from_raw(tab) {
            let first = tab_ref.read(reovim_state::typed_refs::tab::FIRST);
            if tab == *eval_host::current_tab() || first.is_null() {
                *eval_host::first_window()
            } else {
                first
            }
        } else {
            ptr::null_mut()
        };
        get_var_from(e, name, ret, args.add(2), 116, tab, win, ptr::null_mut());
    }
});
evaluation!(f_json_decode, reovim_f_json_decode, (e, args: *mut Value, ret: *mut Value) -> (), {
    // SAFETY: list encoding owns a temporary buffer; checked string buffers remain borrowed until decoding finishes.
    unsafe {
        let mut buf = [0u8; 65];
        let mut free = ptr::null_mut();
        let mut len = 0;
        let text;
        if (*args).kind == LIST {
            if !eval_host::encode_list_buffer((*args).data.list, &mut len, &mut free) {
                (crate::value::typval_retired::reovim_value_message)(c"E474: Failed to convert list to string".as_ptr().cast());
                return;
            }
            text = if free.is_null() {
                debug_assert_eq!(len, 0);
                crate::value::host::empty()
            } else {
                free
            };
        } else {
            let s = value_string(args, buf.as_mut_ptr());
            if s.is_null() {
                return;
            }
            text = s;
            len = garray::string_len(s);
        }
        if crate::value::expression::evaluator::vars::retired::reovim_evaluator_json_decode(text, len, ret) == 0 {
            crate::value::expression::evaluator::retired::hosts::reovim_expression_prefix_error(
                c"E474: Failed to parse %.*s".as_ptr().cast(),
                len as i32,
                text,
            );
            (*ret).kind = NUMBER;
            (*ret).data.number = 0;
        }
        debug_assert_ne!((*ret).kind, UNKNOWN);
        crate::allocation::xfree(free.cast());
    }
});
#[repr(C)]
pub struct PackerBuffer {
    pub(crate) start: *mut u8,
    pub(crate) position: *mut u8,
    pub(crate) end: *mut u8,
    pub(crate) data: *mut c_void,
    pub(crate) number: i64,
    pub(crate) flush: unsafe extern "C" fn(*mut PackerBuffer),
}
evaluation!(f_msgpackdump, reovim_f_msgpackdump, (e, args: *mut Value, ret: *mut Value) -> (), {
    // SAFETY: packer buffer ownership transfers to blob or is released after list encoding.
    unsafe {
        if (*args).kind != LIST {
            (crate::value::typval_retired::reovim_value_string_error)(eval_host::list_argument(), c"msgpackdump()".as_ptr().cast());
            return;
        }
        let mut packer = core::mem::transmute::<crate::event::packer::Buffer, PackerBuffer>(
            crate::event::packer::reovim_rpc_packer_string_buffer(),
        );
        let msg = crate::value::typval_retired::reovim_value_translate(c"msgpackdump() argument, index %i".as_ptr().cast());
        let mut buf = [0u8; b"msgpackdump() argument, index \0".len() * 4 + 65];
        let mut index = 0i32;
        let mut item = first((*args).data.list);
        while !item.is_null() {
            let tmpl = core::ffi::CStr::from_ptr(msg.cast()).to_bytes();
            let _ = eval_host::format_single_i32_template_into(&mut buf, tmpl, index);
            index = index.wrapping_add(1);
            if parser::encoding::encode(
                e,
                ptr::addr_of_mut!(packer).cast(),
                ptr::addr_of_mut!((*item).value),
                buf.as_ptr(),
                3,
            ) == 0
            {
                break;
            }
            item = (*item).next;
        }
        let data = packer.start;
        let len = packer.position.offset_from(data) as usize;
        let mut namebuf = [0u8; 65];
        let blob = (*args.add(1)).kind != UNKNOWN
            && std::ffi::CStr::from_ptr(
                unchecked_string(e, &*args.add(1), &mut namebuf).cast(),
            )
            .to_bytes()
                == b"B";
        if blob {
            let b = blob_alloc_ret(ret);
            (*b).array.data = data;
            (*b).array.len = len as i32;
            (*b).array.maxlen = packer.end.offset_from(packer.start) as i32;
        } else {
            let list = list_alloc_ret(ret, -3);
            crate::value::expression::evaluator::retired::hosts::encode_list_write(list.cast(), data, len);
            crate::allocation::xfree(data.cast());
        }
    }
});
#[repr(C)]
#[derive(Clone, Copy)]
pub union MpackData {
    pointer: *mut c_void,
    unsigned: u64,
    signed: i64,
    float: f64,
}
#[repr(C)]
#[derive(Clone, Copy)]
pub union TokenData {
    value: [u32; 2],
    chunk: *const u8,
    extension: i32,
}
#[repr(C)]
#[derive(Clone, Copy)]
pub struct Token {
    kind: i32,
    len: u32,
    data: TokenData,
}
#[repr(C)]
#[derive(Clone, Copy)]
pub struct TokenBuffer {
    pending: [u8; 9],
    token: Token,
    position: usize,
    len: usize,
    passthrough: u32,
}
#[repr(C)]
#[derive(Clone, Copy)]
pub struct MpackNode {
    token: Token,
    position: usize,
    key_visited: i32,
    data: [MpackData; 2],
}
#[repr(C)]
pub struct MpackParser {
    data: MpackData,
    size: u32,
    capacity: u32,
    status: i32,
    exiting: i32,
    buffer: TokenBuffer,
    items: [MpackNode; 33],
}

impl MpackParser {
    #[inline]
    const fn empty() -> Self {
        let zero_data = MpackData { unsigned: 0 };
        let zero_token = Token {
            kind: 0,
            len: 0,
            data: TokenData { value: [0, 0] },
        };
        let zero_node = MpackNode {
            token: zero_token,
            position: 0,
            key_visited: 0,
            data: [zero_data; 2],
        };
        Self {
            data: zero_data,
            size: 0,
            capacity: 0,
            status: 0,
            exiting: 0,
            buffer: TokenBuffer {
                pending: [0; 9],
                token: zero_token,
                position: 0,
                len: 0,
                passthrough: 0,
            },
            items: [zero_node; 33],
        }
    }
}
#[repr(C)]
pub struct ListReader {
    list: *const List,
    item: *const ListItem,
    offset: usize,
    len: usize,
}
evaluation!(f_msgpackparse, reovim_f_msgpackparse, (e, args: *mut Value, ret: *mut Value) -> (), {
    // SAFETY: return list is allocated after validation, and parser kernels append owned complete values.
    unsafe {
        if !matches!((*args).kind, LIST | BLOB) {
            (crate::value::typval_retired::reovim_value_string_error)(eval_host::list_blob_argument(), c"msgpackparse()".as_ptr().cast());
            return;
        }
        let list = list_alloc_ret(ret, -3);
        if (*args).kind == LIST {
            msgpackparse_unpack_list(e, (*args).data.list, list);
        } else {
            msgpackparse_unpack_blob(e, (*args).data.blob, list);
        }
    }
});
evaluation!(emsg_mpack_error, reovim_emsg_mpack_error, (e, status: i32) -> (), {
    // SAFETY: only documented parser failures produce diagnostics; other statuses are ignored.
    unsafe {
        let detail = match status {
            2 => c"Failed to parse msgpack string",
            1 => c"Incomplete msgpack string",
            3 => c"object was too deep to unpack",
            _ => return,
        };
        (crate::value::typval_retired::reovim_value_string_error)(eval_host::invarg(), detail.as_ptr().cast());
    }
});
evaluation!(msgpackparse_unpack_blob, reovim_msgpackparse_unpack_blob, (e, blob: *const Blob, output: *mut List) -> (), {
    // SAFETY: input spans remain live through external msgpack parsing, then complete value ownership moves to the output.
    unsafe {
        let len = blob_len(blob);
        if len == 0 {
            return;
        }
        let mut data = (*blob).array.data.cast_const();
        let mut remaining = len as usize;
        while remaining != 0 {
            let mut tv = empty_value();
            let status = crate::value::expression::evaluator::vars::retired::reovim_evaluator_unpack_value(&mut data, &mut remaining, &mut tv);
            if status != 0 {
                emsg_mpack_error(e, status);
                return;
            }
            list_append_owned(output, tv);
        }
    }
});
evaluation!(msgpackparse_unpack_list, reovim_msgpackparse_unpack_list, (e, list: *const List, output: *mut List) -> (), {
    // SAFETY: parser and token storage stay on the stack; partial read/parse states retain the same compaction and cleanup branches.
    unsafe {
        if list_len(list) == 0 {
            return;
        }
        if (*first(list)).value.kind != STRING {
            (crate::value::typval_retired::reovim_value_string_error)(eval_host::invarg(), c"List item is not a string".as_ptr().cast());
            return;
        }
        let mut reader = eval_host::list_reader_init(list);
        let buffer = crate::allocation::reovim_alloc_block().cast::<u8>();
        let mut size = 0usize;
        let mut current = empty_value();
        let mut parser = MpackParser::empty();
        crate::value::expression::evaluator::vars::retired::mpack_parser_init(
            ptr::addr_of_mut!(parser).cast(),
            0,
        );
        parser.data.pointer = ptr::addr_of_mut!(current).cast();
        let mut status = 0;
        let mut read_failed = false;
        loop {
            let mut read = 0;
            let result = eval_host::list_read(&mut reader, buffer.add(size), 4096 - size, &mut read);
            if result == 0 {
                (crate::value::typval_retired::reovim_value_string_error)(eval_host::invarg(), c"List item is not a string".as_ptr().cast());
                read_failed = true;
                break;
            }
            size += read;
            let mut p = buffer.cast_const();
            while size != 0 {
                status = crate::value::expression::evaluator::vars::retired::reovim_evaluator_parse_value(
                    ptr::addr_of_mut!(parser).cast(),
                    &mut p,
                    &mut size,
                );
                if status == 0 {
                    list_append_owned(output, current);
                    current.kind = UNKNOWN;
                } else {
                    break;
                }
            }
            if result == 1 {
                break;
            }
            if status == 1 {
                if size != 0 && p > buffer.cast_const() {
                    ptr::copy(p, buffer, size);
                }
            } else if status != 0 {
                break;
            }
        }
        if !read_failed && status != 0 {
            crate::value::expression::evaluator::vars::retired::reovim_evaluator_parser_error_free(
                ptr::addr_of_mut!(parser).cast(),
            );
            emsg_mpack_error(e, status);
        }
        eval_host::free_block(buffer.cast());
    }
});
evaluation!(f_get, reovim_f_get, (e, args: *mut Value, ret: *mut Value) -> (), {
    // SAFETY: preserve default precedence, partial identity and owning argument-array copies.
    unsafe {
        let mut source = ptr::null_mut();
        match (*args).kind {
            BLOB => {
                let mut error = false;
                let mut idx = value_number(args.add(1), &mut error) as i32;
                if !error {
                    (*ret).kind = NUMBER;
                    let b = (*args).data.blob;
                    let len = blob_len(b);
                    if idx < 0 {
                        idx = len.wrapping_add(idx);
                    }
                    if idx < 0 || idx >= len {
                        (*ret).data.number = -1;
                    } else {
                        (*ret).data.number = i64::from(*(*b).array.data.add(idx as usize));
                        source = ret;
                    }
                }
            }
            LIST => {
                let l = (*args).data.list;
                if !l.is_null() {
                    let mut error = false;
                    let idx = value_number(args.add(1), &mut error) as i32;
                    let item = list_find(l, idx);
                    if !error && !item.is_null() {
                        source = ptr::addr_of_mut!((*item).value);
                    }
                }
            }
            DICT => {
                let d = (*args).data.dict;
                if !d.is_null() {
                    let mut buf = [0u8; 65];
                    let name = unchecked_string(e, &*args.add(1), &mut buf);
                    let item = dict_find(d, name, -1);
                    if !item.is_null() {
                        source = ptr::addr_of_mut!((*item).value);
                    }
                }
            }
            FUNC | PARTIAL => {
                let mut temporary = empty_partial(ptr::null_mut());
                let partial = if (*args).kind == PARTIAL {
                    (*args).data.pointer.cast::<Partial>()
                } else {
                    temporary.name = (*args).data.string;
                    &mut temporary
                };
                if !partial.is_null() {
                    let mut buf = [0u8; 65];
                    let what = unchecked_string(e, &*args.add(1), &mut buf);
                    let bytes = std::ffi::CStr::from_ptr(what.cast()).to_bytes();
                    let mut is_dict = false;
                    match bytes {
                        b"func" | b"name" => {
                            let mut name = partial_name(e, partial).cast_const();
                            (*ret).kind = if *what == b'f' { FUNC } else { STRING };
                            if (*ret).kind == FUNC {
                                (crate::value::typval_retired::reovim_value_func_ref)(name);
                            }
                            if *what == b'n'
                                && (*partial).name.is_null()
                                && !(*partial).func.is_null()
                            {
                                name = userfunc::reovim_user_printable_func_name(
                                    (*partial).func.cast(),
                                )
                                .cast_const();
                            }
                            (*ret).data.string =
                                duplicate(name, garray::string_len(name));
                        }
                        b"dict" => {
                            is_dict = true;
                            let dict = (*partial).dict;
                            if !dict.is_null() {
                                (*ret).kind = DICT;
                                (*ret).data.dict = dict;
                                (*dict).refs += 1;
                            }
                        }
                        b"args" => {
                            let list = list_alloc_ret(ret, (*partial).argc as isize);
                            if (*partial).argc > 0 && !(*partial).argv.is_null() {
                                let argv = core::slice::from_raw_parts_mut(
                                    (*partial).argv,
                                    (*partial).argc as usize,
                                );
                                for arg in argv {
                                    list_append_tv(list, arg);
                                }
                            }
                        }
                        b"arity" => {
                            let mut required = 0i32;
                            let mut optional = 0i32;
                            let mut varargs = false;
                            parser::get_func_arity(e,
                                partial_name(e, partial),
                                &mut required,
                                &mut optional,
                                &mut varargs,
                            );
                            dict_alloc_ret(ret);
                            let dict = (*ret).data.dict;
                            let (required, optional) =
                                adjust_partial_arity(required, optional, (*partial).argc);
                            dict_add_nr(
                                dict,
                                c"required".as_ptr().cast(),
                                8,
                                i64::from(required),
                            );
                            dict_add_nr(
                                dict,
                                c"optional".as_ptr().cast(),
                                8,
                                i64::from(optional),
                            );
                            dict_add_bool(
                                dict,
                                c"varargs".as_ptr().cast(),
                                7,
                                i32::from(varargs),
                            );
                        }
                        _ => {
                            (crate::value::typval_retired::reovim_value_string_error)(eval_host::invarg(), what);
                        }
                    }
                    if !is_dict {
                        return;
                    }
                }
            }
            _ => {
                (crate::value::typval_retired::reovim_value_string_error)(eval_host::list_dict_blob(), c"get()".as_ptr().cast());
            }
        }
        if source.is_null() {
            if (*args.add(2)).kind != UNKNOWN {
                copy_temporary(&*args.add(2), &mut *ret);
            }
        } else {
            copy_temporary(&*source, &mut *ret);
        }
    }
});
fn common_function(e: &EvaluatorFrame, args: &mut [Value], ret: &mut Value, funcref: bool) {
    // SAFETY: partials acquire independent copied argument, dict and function references; all owned names are balanced.
    unsafe {
        let mut arg_partial = ptr::null_mut();
        let mut string = false;
        let mut buf = [0u8; 65];
        let mut name = match args[0].kind {
            FUNC => args[0].data.string,
            PARTIAL if !args[0].data.pointer.is_null() => {
                arg_partial = args[0].data.pointer.cast::<Partial>();
                partial_name(e, arg_partial)
            }
            _ => {
                string = true;
                unchecked_string(e, &args[0], &mut buf).cast_mut()
            }
        };
        let mut translated = ptr::null_mut();
        if (string
            && !std::ffi::CStr::from_ptr(name.cast())
                .to_bytes()
                .contains(&b'#'))
            || funcref
        {
            let mut p = name;
            translated =
                userfunc::reovim_user_save_function_name(&mut p, false, 15, ptr::null_mut());
            if *p != 0 {
                name = ptr::null_mut();
            }
        }
        if name.is_null()
            || *name == 0
            || (string && (*name).is_ascii_digit())
            || (funcref && translated.is_null())
        {
            let detail = if string {
                unchecked_string(e, &args[0], &mut buf)
            } else {
                name
            };
            (crate::value::typval_retired::reovim_value_string_error)(eval_host::invarg(), detail);
        } else if !translated.is_null()
            && if funcref {
                userfunc::reovim_user_find_func(translated)
                    .cast::<c_void>()
                    .is_null()
            } else {
                !eval_host::translated_exists(translated)
            }
        {
            (crate::value::typval_retired::reovim_value_string_error)(
                c"E700: Unknown function: %s".as_ptr().cast(),
                name,
            );
        } else {
            let bytes = std::ffi::CStr::from_ptr(name.cast()).to_bytes();
            let owned = if bytes.starts_with(b"s:") || bytes.starts_with(b"<SID>") {
                userfunc::reovim_user_get_scriptlocal_funcname(name)
            } else {
                duplicate(name, bytes.len())
            };
            let mut dict_index = 0;
            let mut arg_index = 0;
            let mut list = ptr::null_mut();
            let mut valid = true;
            if args.len() >= 2 {
                if args.len() >= 3 {
                    arg_index = 1;
                    dict_index = 2;
                } else if args[1].kind == DICT {
                    dict_index = 1;
                } else {
                    arg_index = 1;
                }
                if dict_index > 0 {
                    if reovim_tv_check_for_dict_arg(args.as_mut_ptr(), dict_index) == 0 {
                        valid = false;
                    } else if args[dict_index as usize].data.dict.is_null() {
                        dict_index = 0;
                    }
                }
                if valid && arg_index > 0 {
                    if args[arg_index as usize].kind != LIST {
                        (crate::value::typval_retired::reovim_value_message)(
                            c"E923: Second argument of function() must be a list or a dict"
                                .as_ptr()
                                .cast(),
                        );
                        valid = false;
                    } else {
                        list = args[arg_index as usize].data.list;
                        let len = list_len(list);
                        if len == 0 {
                            arg_index = 0;
                        } else if len > 20 {
                            eval_host::function_error(eval_host::too_many_args(), name);
                            valid = false;
                        }
                    }
                }
            }
            if !valid {
                crate::allocation::xfree(owned.cast());
            } else if dict_index > 0 || arg_index > 0 || !arg_partial.is_null() || funcref {
                let partial = crate::allocation::xcalloc(1, size_of::<Partial>()).cast::<Partial>();
                if arg_index > 0 || (!arg_partial.is_null() && (*arg_partial).argc > 0) {
                    let old = if arg_partial.is_null() {
                        0
                    } else {
                        (*arg_partial).argc
                    };
                    let len = list_len(list);
                    (*partial).argc = old.wrapping_add(len);
                    (*partial).argv =
                        crate::allocation::xmalloc(size_of::<Value>() * (*partial).argc as usize)
                            .cast();
                    let mut index = 0;
                    while index < old {
                        copy_temporary(
                            &*(*arg_partial).argv.add(index as usize),
                            &mut *(*partial).argv.add(index as usize),
                        );
                        index += 1;
                    }
                    if len > 0 {
                        let mut item = first(list);
                        while !item.is_null() {
                            copy_temporary(
                                &(*item).value,
                                &mut *(*partial).argv.add(index as usize),
                            );
                            index += 1;
                            item = (*item).next;
                        }
                    }
                }
                if dict_index > 0 {
                    (*partial).dict = args[dict_index as usize].data.dict;
                    (*(*partial).dict).refs += 1;
                } else if !arg_partial.is_null() {
                    (*partial).dict = (*arg_partial).dict;
                    (*partial).auto = (*arg_partial).auto;
                    if !(*partial).dict.is_null() {
                        (*(*partial).dict).refs += 1;
                    }
                }
                (*partial).refs = 1;
                if !arg_partial.is_null() && !(*arg_partial).func.is_null() {
                    (*partial).func = (*arg_partial).func;
                    userfunc::reovim_user_func_ptr_ref((*partial).func.cast());
                    crate::allocation::xfree(owned.cast());
                } else if funcref {
                    (*partial).func = userfunc::reovim_user_find_func(translated).cast::<c_void>();
                    userfunc::reovim_user_func_ptr_ref((*partial).func.cast());
                    crate::allocation::xfree(owned.cast());
                } else {
                    (*partial).name = owned;
                    (crate::value::typval_retired::reovim_value_func_ref)(owned);
                }
                ret.kind = PARTIAL;
                ret.data.pointer = partial.cast();
            } else {
                ret.kind = FUNC;
                ret.data.string = owned;
                (crate::value::typval_retired::reovim_value_func_ref)(owned);
            }
        }
        crate::allocation::xfree(translated.cast());
    }
}
evaluation!(f_split, reovim_f_split, (e, args: *mut Value, ret: *mut Value) -> (), {
    // SAFETY: regex buffer stays live while advancing zero-width matches by graphemes; cpoptions restores via RAII guard.
    unsafe {
        let _cpo = CpoptionsGuard::enter_empty();
        let mut buf = [0u8; 65];
        let mut patbuf = [0u8; 65];
        let mut text = unchecked_string(e, &*args, &mut buf);
        let mut pattern = ptr::null();
        let mut error = false;
        let mut keep = false;
        if (*args.add(1)).kind != UNKNOWN {
            pattern = value_string(args.add(1), patbuf.as_mut_ptr());
            if pattern.is_null() {
                error = true;
            }
            if (*args.add(2)).kind != UNKNOWN {
                keep = eval_host::bool_check(args.add(2), &mut error) != 0;
            }
        }
        if pattern.is_null() || *pattern == 0 {
            pattern = c"[\\x01- ]\\+".as_ptr().cast();
        }
        let list = list_alloc_ret(ret, -3);
        if !error {
            let program = crate::regex::reovim_vim_regcomp(pattern, 3).cast::<c_void>();
            if !program.is_null() {
                let mut reg = RegMatch::new(program, false);
                let mut column = 0;
                while *text != 0 || keep {
                    let matches = *text != 0 && crate::regex::boundaries::reovim_regex_exec_newlines(ptr::addr_of_mut!(reg).cast(), text, column);
                    let end = if matches {
                        reg.start[0].cast_const()
                    } else {
                        text.add(garray::string_len(text))
                    };
                    if keep
                        || end > text
                        || (list_len(list) > 0
                            && *text != 0
                            && matches
                            && end < reg.end[0].cast_const())
                    {
                        list_append_string(list, text, end.offset_from(text));
                    }
                    if !matches {
                        break;
                    }
                    column = if reg.end[0].cast_const() > text {
                        0
                    } else {
                        cluster(&e.expression, reg.end[0]) as i32
                    };
                    text = reg.end[0];
                }
                crate::regex::boundaries::reovim_regex_free_program(reg.program.cast());
            }
        }
    }
});
#[inline]
fn submatches(_e: &EvaluatorFrame, opt: &Value) -> Result<bool, ()> {
    if opt.kind == UNKNOWN {
        return Ok(false);
    }
    // SAFETY: `opt` is a valid non-UNKNOWN Value; optional dict key accepts BOOL exclusively.
    unsafe {
        let dict = opt.data.dict;
        if !dict.is_null() {
            let item = dict_find(dict, c"submatches".as_ptr().cast(), 10);
            if !item.is_null() {
                if (*item).value.kind != BOOL {
                    (crate::value::typval_retired::reovim_value_string_error)(
                        eval_host::invalid_argument_value(),
                        c"submatches".as_ptr().cast(),
                    );
                    return Err(());
                }
                return Ok((*item).value.data.small == 1);
            }
        }
        Ok(false)
    }
}
evaluation!(get_matches_in_str, reovim_get_matches_in_str, (e, text: *const u8, reg: *mut RegMatch, output: *mut List, index: i32, submatches: bool, buffer: bool) -> (), {
    // SAFETY: match pointers borrow text; dictionaries and submatch lists transfer retained ownership to output.
    unsafe {
        let len = garray::string_len(text);
        let mut start = 0i32;
        loop {
            if !crate::regex::boundaries::reovim_regex_exec_newlines(reg.cast(), text, start) {
                break;
            }
            let dict = dict_alloc();
            list_append_dict(output, dict);
            let key = if buffer { c"lnum" } else { c"idx" };
            dict_add_nr(
                dict,
                key.as_ptr().cast(),
                key.to_bytes().len(),
                i64::from(index),
            );
            dict_add_nr(
                dict,
                c"byteidx".as_ptr().cast(),
                7,
                i64::from((*reg).start[0].offset_from(text) as i32),
            );
            dict_add_str_len(
                dict,
                c"text".as_ptr().cast(),
                4,
                (*reg).start[0],
                (*reg).end[0].offset_from((*reg).start[0]) as i32,
            );
            if submatches {
                let list = list_alloc(9);
                dict_add_list(dict, c"submatches".as_ptr().cast(), 10, list);
                for i in 1..10 {
                    if (*reg).end[i].is_null() {
                        list_append_string(list, crate::value::host::empty(), 0);
                    } else {
                        list_append_string(
                            list,
                            (*reg).start[i],
                            (*reg).end[i].offset_from((*reg).start[i]),
                        );
                    }
                }
            }
            start = (*reg).end[0].offset_from(text) as i32;
            if start >= len as i32 || text.offset(start as isize) <= (*reg).start[0].cast_const() {
                break;
            }
        }
    }
});
evaluation!(f_matchstrlist, reovim_f_matchstrlist, (e, args: *mut Value, ret: *mut Value) -> (), {
    // SAFETY: validation precedes option override; list traversal preserves original index gaps for nonstring items.
    unsafe {
        (*ret).data.number = -1;
        let output = list_alloc_ret(ret, -1);
        if reovim_tv_check_for_list_arg(args, 0) == 0
            || reovim_tv_check_for_string_arg(args, 1) == 0
            || ((*args.add(2)).kind != UNKNOWN
                && reovim_tv_check_for_dict_arg(args, 2) == 0)
        {
            return;
        }
        let list = (*args).data.list;
        if list.is_null() {
            return;
        }
        let mut buf = [0u8; 65];
        let pattern = value_string(args.add(1), buf.as_mut_ptr());
        if pattern.is_null() {
            return;
        }
        let _cpo = CpoptionsGuard::enter_empty();
        let program = crate::regex::reovim_vim_regcomp(pattern, 3).cast::<c_void>();
        if !program.is_null() {
            let mut reg = RegMatch::new(program, *eval_host::ignorecase() != 0);
            if let Ok(sub) = submatches(e, &*args.add(2)) {
                let mut index = 0i32;
                let mut item = first(list);
                while !item.is_null() {
                    let value = ptr::addr_of!((*item).value);
                    if (*value).kind == STRING && !(*value).data.string.is_null() {
                        get_matches_in_str(
                            e,
                            (*value).data.string,
                            &mut reg,
                            output,
                            index,
                            sub,
                            false,
                        );
                    }
                    index = index.wrapping_add(1);
                    item = (*item).next;
                }
            }
            crate::regex::boundaries::reovim_regex_free_program(reg.program.cast());
        }
    }
});
evaluation!(f_matchbufline, reovim_f_matchbufline, (e, args: *mut Value, ret: *mut Value) -> (), {
    // SAFETY: validate loaded buffer and line bounds before compiling; match results retain byte indexes and submatch ownership.
    unsafe {
        (*ret).data.number = -1;
        let output = list_alloc_ret(ret, -1);
        if eval_host::check_buffer_arg(args, 0) == 0
            || reovim_tv_check_for_string_arg(args, 1) == 0
            || eval_host::check_lnum_arg(args, 2) == 0
            || eval_host::check_lnum_arg(args, 3) == 0
            || ((*args.add(4)).kind != UNKNOWN
                && reovim_tv_check_for_dict_arg(args, 4) == 0)
        {
            return;
        }
        let before = *crate::startup::globals_retired::did_emsg.get().cast::<i32>();
        let buffer = crate::value::expression::evaluator::vars::retired::reovim_evaluator_value_buffer(args, false);
        if buffer.is_null() {
            if *crate::startup::globals_retired::did_emsg.get().cast::<i32>() == before {
                let mut buf = [0u8; 65];
                (crate::value::typval_retired::reovim_value_string_error)(
                    eval_host::invalid_buffer_name(),
                    unchecked_string(e, &*args, &mut buf),
                );
            }
            return;
        }
        if reovim_state::typed_refs::BufferRef::from_raw_unchecked(buffer)
            .read(reovim_state::typed_refs::buf::MEMFILE)
            .is_null()
        {
            (crate::value::typval_retired::reovim_value_message)(eval_host::buffer_not_loaded());
            return;
        }
        let mut buf = [0u8; 65];
        let pattern = unchecked_string(e, &*args.add(1), &mut buf);
        let before = *crate::startup::globals_retired::did_emsg.get().cast::<i32>();
        let mut start = tv_get_lnum_buf(&e.expression, args.add(2), buffer);
        if *crate::startup::globals_retired::did_emsg.get().cast::<i32>() > before {
            return;
        }
        if start < 1 {
            (crate::value::typval_retired::reovim_value_string_error)(eval_host::invalid_argument_value(), c"lnum".as_ptr().cast());
            return;
        }
        let mut end = tv_get_lnum_buf(&e.expression, args.add(3), buffer);
        if *crate::startup::globals_retired::did_emsg.get().cast::<i32>() > before {
            return;
        }
        if end < 1 || end < start {
            (crate::value::typval_retired::reovim_value_string_error)(eval_host::invalid_argument_value(), c"end_lnum".as_ptr().cast());
            return;
        }
        end = end.min(crate::value::expression::evaluator::retired::hosts::reovim_expression_line_count(buffer) as i32);
        let Ok(sub) = submatches(e, &*args.add(4)) else {
            return;
        };
        let _cpo = CpoptionsGuard::enter_empty();
        let program = crate::regex::reovim_vim_regcomp(pattern, 3).cast::<c_void>();
        if !program.is_null() {
            let mut reg = RegMatch::new(program, *eval_host::ignorecase() != 0);
            while start <= end {
                let text = eval_host::get_buffer_line(buffer, start);
                get_matches_in_str(e, text, &mut reg, output, start, sub, true);
                start = start.wrapping_add(1);
            }
            crate::regex::boundaries::reovim_regex_free_program(reg.program.cast());
        }
    }
});
fn find_some_match(e: &EvaluatorFrame, args: &mut [Value], ret: &mut Value, kind: i32) {
    // SAFETY: selected regex pointers borrow live input/encoded item storage; all option overrides and owned temporaries restore on exit.
    unsafe {
        let match_kind = MatchKind::from_raw(kind);
        let _cpo = CpoptionsGuard::enter_empty();
        ret.data.number = -1;
        match match_kind {
            MatchKind::MatchList => {
                list_alloc_ret(ret, -3);
            }
            MatchKind::MatchStrPos => {
                let list = list_alloc_ret(ret, 4);
                list_append_string(list, crate::value::host::empty(), 0);
                for _ in 0..3 {
                    list_append_number(list, -1);
                }
            }
            MatchKind::MatchStr => {
                ret.kind = STRING;
                ret.data.string = ptr::null_mut();
            }
            MatchKind::Match | MatchKind::MatchEnd => {}
        }
        let mut list = ptr::null_mut();
        let mut item = ptr::null_mut();
        let mut index = 0i32;
        let mut free: *mut u8 = ptr::null_mut();
        let mut textbuf = [0u8; 65];
        let mut patbuf = [0u8; 65];
        'work: {
            let mut text;
            let mut expr;
            let mut len = 0i64;
            if args[0].kind == LIST {
                list = args[0].data.list;
                if list.is_null() {
                    break 'work;
                }
                item = first(list);
                text = ptr::null();
                expr = ptr::null();
            } else {
                text = unchecked_string(e, &args[0], &mut textbuf);
                expr = text;
                len = garray::string_len(text) as i64;
            }
            let pattern = value_string(&args[1], patbuf.as_mut_ptr());
            if pattern.is_null() {
                break 'work;
            }
            let mut column = 0i32;
            let mut nth = 1i64;
            if let Some(arg2) = args.get(2) {
                let mut error = false;
                let mut start = value_number(arg2, &mut error);
                if error {
                    break 'work;
                }
                if !list.is_null() {
                    let mut n = start as i32;
                    let length = list_len(list);
                    if n < 0 {
                        n = n.wrapping_add(length);
                    }
                    index = if n < 0 || n >= length { -1 } else { n };
                    if index == -1 {
                        break 'work;
                    }
                    item = list_find(list, index);
                } else {
                    if start < 0 {
                        start = 0;
                    }
                    if start > len {
                        break 'work;
                    }
                    if args.len() >= 4 {
                        column = start as i32;
                    } else {
                        text = text.add(start as usize);
                        len -= start;
                    }
                }
                if let Some(arg3) = args.get(3) {
                    nth = value_number(arg3, &mut error);
                }
                if error {
                    break 'work;
                }
            }
            let program = crate::regex::reovim_vim_regcomp(pattern, 3).cast::<c_void>();
            if program.is_null() {
                break 'work;
            }
            let mut reg = RegMatch::new(program, *eval_host::ignorecase() != 0);
            let mut matched;
            loop {
                if !list.is_null() {
                    if item.is_null() {
                        matched = false;
                        break;
                    }
                    crate::allocation::xfree(free.cast());
                    free = parser::reovim_encode_tv2echo(
                        ptr::addr_of_mut!((*item).value),
                        ptr::null_mut(),
                    );
                    text = free;
                    expr = text;
                    if text.is_null() {
                        matched = false;
                        break;
                    }
                }
                matched = crate::regex::boundaries::reovim_regex_exec_newlines(
                    ptr::addr_of_mut!(reg).cast(),
                    text,
                    column,
                );
                if matched {
                    nth = nth.wrapping_sub(1);
                    if nth <= 0 {
                        break;
                    }
                }
                if list.is_null() && !matched {
                    break;
                }
                if !list.is_null() {
                    item = (*item).next;
                    index = index.wrapping_add(1);
                } else {
                    let begin = reg.start[0];
                    column = begin.add(cluster(&e.expression, begin)).offset_from(text) as i32;
                    if column > len as i32 || text.offset(column as isize) <= begin.cast_const() {
                        matched = false;
                        break;
                    }
                }
            }
            if matched {
                match match_kind {
                    MatchKind::MatchStrPos => {
                        let output = ret.data.list;
                        let first = first(output);
                        let second = (*first).next;
                        let third = (*second).next;
                        let fourth = (*third).next;
                        crate::allocation::xfree((*first).value.data.string.cast());
                        let begin = reg.start[0];
                        let end = reg.end[0];
                        (*first).value.data.string =
                            duplicate(begin, end.offset_from(begin) as usize);
                        (*third).value.data.number = begin.offset_from(expr) as i64;
                        (*fourth).value.data.number = end.offset_from(expr) as i64;
                        if !list.is_null() {
                            (*second).value.data.number = i64::from(index);
                        }
                    }
                    MatchKind::MatchList => {
                        for i in 0..10 {
                            let end = reg.end[i];
                            if end.is_null() {
                                list_append_string(ret.data.list, ptr::null(), 0);
                            } else {
                                let start = reg.start[i];
                                list_append_string(ret.data.list, start, end.offset_from(start));
                            }
                        }
                    }
                    MatchKind::MatchStr => {
                        if !list.is_null() {
                            copy_temporary(&(*item).value, ret);
                        } else {
                            let start = reg.start[0];
                            ret.data.string =
                                duplicate(start, reg.end[0].offset_from(start) as usize);
                        }
                    }
                    MatchKind::Match | MatchKind::MatchEnd => {
                        ret.data.number = if !list.is_null() {
                            i64::from(index)
                        } else {
                            let matchp = if match_kind == MatchKind::Match {
                                reg.start[0]
                            } else {
                                reg.end[0]
                            };
                            (matchp.offset_from(text) as i64)
                                .wrapping_add(text.offset_from(expr) as i64)
                        };
                    }
                }
            }
            crate::regex::boundaries::reovim_regex_free_program(reg.program.cast());
        }
        if match_kind == MatchKind::MatchStrPos && list.is_null() && !ret.data.list.is_null() {
            let output = ret.data.list;
            list_item_remove(output, (*first(output)).next);
        }
        crate::allocation::xfree(free.cast());
    }
}

pub mod builtins;

pub mod eval_host {
    pub use super::vars::retired::eval_host_fns::*;
    use super::*;

    pub(crate) use crate::value::window::{
        reovim_find_tabpage as find_tab, reovim_goto_tabpage_tp as goto_tab,
        reovim_valid_tabpage as valid_tab,
    };
    pub(crate) fn scope_dict(a0: i32) -> *mut Dict {
        // SAFETY: main-thread editor globals and scope dicts are initialized during evaluation.
        unsafe {
            match a0 as u8 {
                b'b' => reovim_state::typed_refs::BufferRef::from_raw_unchecked(*current_buffer())
                    .read(reovim_state::typed_refs::buf::VARS)
                    .cast::<Dict>(),
                b'w' => reovim_state::typed_refs::WindowRef::from_raw_unchecked(*current_window())
                    .read(reovim_state::typed_refs::win::VARS)
                    .cast::<Dict>(),
                b't' => reovim_state::typed_refs::TabpageRef::from_raw_unchecked(*current_tab())
                    .read(reovim_state::typed_refs::tab::VARS)
                    .cast::<Dict>(),
                b'a' => userfunc::reovim_user_get_funccal_args_dict(),
                b'l' => userfunc::reovim_user_get_funccal_local_dict(),
                _ => std::process::abort(),
            }
        }
    }
    pub(crate) use userfunc::reovim_user_find_var_in_scoped_ht as scoped_var;
    pub(crate) fn variable_slot(a0: i32) -> *mut DictItem {
        // SAFETY: `a0` is a valid `v:` variable index into the static vimvars table.
        unsafe {
            ptr::addr_of_mut!(
                (*super::vars::retired::var_runtime_host::vimvars().add(a0 as usize)).item
            )
            .cast::<DictItem>()
        }
    }
    pub(crate) use userfunc::reovim_user_function_exists as function_exists;
    pub(crate) fn ends_command(a0: i32) -> bool {
        crate::completion::user::reovim_ends_excmd(a0) != 0
    }
    pub(crate) use crate::upcalls_l4_eval::reovim_upcall_l4e_cmd_check_nextcmd as next_command;
    pub(crate) fn isalnum(a0: i32) -> i32 {
        i32::from((0..=127).contains(&a0) && (a0 as u8).is_ascii_alphanumeric())
    }
    pub(crate) use crate::environment::reovim_vim_getenv as getenv;
    pub(crate) use parser::reovim_eval_one_expr_in_str as interp_expr;
    pub use userfunc::reovim_user_call_func as call_func;
    pub(crate) use userfunc::reovim_user_func_ptr_unref as function_unref;
    pub(crate) use userfunc::{
        reovim_user_call_simple_func as simple_func, reovim_user_call_simple_luafunc as simple_lua,
    };
    pub(crate) fn cursor_line() -> i32 {
        // SAFETY: `current_window()` is non-null on the main thread.
        unsafe {
            reovim_state::typed_refs::WindowRef::from_raw_unchecked(*current_window())
                .read(reovim_state::typed_refs::win::CURSOR)
                .line
        }
    }
    pub(crate) use crate::autocmd::context::{
        reovim_autocmd_prepare as prepare_buffer, reovim_autocmd_restore as restore_buffer,
    };
    pub(crate) use crate::environment::reovim_os_env_exists as environment_exists;
    pub(crate) use crate::options::lookup::reovim_find_option as option_find;
    pub(crate) use crate::regex::{
        reovim_reg_submatch as submatch_string, reovim_reg_submatch_list as submatch_list,
    };
    pub(crate) use crate::upcalls_l4_eval::reovim_upcall_l4e_write_secure as secure;
    pub(crate) use crate::value::control::reovim_value_bool_checked as bool_check;
    pub(crate) use crate::value::window::reovim_buflist_findnr as find_buffer;
    pub(crate) use parser::reovim_check_luafunc_name as lua_name_check;
    pub(crate) use parser::reovim_encode_vim_list_to_buf as encode_list_buffer;
    pub(crate) use userfunc::reovim_user_emsg_funcname as function_error;
    pub(crate) use vars::reovim_vars_complete as variable_completion;
    pub(crate) use vars::reovim_vars_set as set_var;
    /// Pure Safe Rust formatter for a single `%d` integer template into a NUL-terminated buffer.
    pub(super) fn format_single_i32_template_into(out: &mut [u8], tmpl: &[u8], val: i32) -> usize {
        if out.is_empty() {
            return 0;
        }
        let limit = out.len() - 1;
        let mut pos = 0usize;
        let mut push = |chunk: &[u8]| {
            let take = chunk.len().min(limit.saturating_sub(pos));
            out[pos..pos + take].copy_from_slice(&chunk[..take]);
            pos += take;
        };
        if let Some(idx) = tmpl.windows(2).position(|w| w == b"%d") {
            push(&tmpl[..idx]);
            let num = val.to_string();
            push(num.as_bytes());
            push(&tmpl[idx + 2..]);
        } else {
            push(tmpl);
        }
        out[pos] = 0;
        pos
    }
    pub(crate) use crate::allocation::reovim_free_block as free_block;
    pub(crate) use crate::storage::memline::reovim_ml_get_buf as get_buffer_line;
    pub(crate) use crate::value::control::{
        reovim_value_check_buffer as check_buffer_arg, reovim_value_check_lnum as check_lnum_arg,
    };
    pub(crate) use parser::reovim_encode_tv2string as encode_string;
    pub(crate) use parser::{
        reovim_encode_init_lrstate as list_reader_init, reovim_encode_read_from_list as list_read,
    };
    pub(crate) use userfunc::reovim_user_translated_function_exists as translated_exists;
}

pub mod direct {
    pub use super::{
        reovim_get_copyID as get_copy_id, reovim_set_vim_var_list as set_vim_var_list,
        reovim_set_vim_var_string as set_vim_var_string,
    };
}
#[cfg(test)]
mod plain_name_tests {
    use super::{
        EvalArg, HashItem, eval_host, is_empty_slot, is_evaluating, plain_name_length_bytes,
    };
    use core::ptr;

    #[test]
    fn plain_name_length_fast_paths_and_fallbacks() {
        assert_eq!(plain_name_length_bytes(b"v:val + 1"), Some(5));
        assert_eq!(plain_name_length_bytes(b"v:key)"), Some(5));
        assert_eq!(plain_name_length_bytes(b"v:val_extra"), Some(11));
        assert_eq!(plain_name_length_bytes(b"g:foo#bar "), Some(9));
        assert_eq!(plain_name_length_bytes(b"x:bad"), Some(1));
        assert_eq!(plain_name_length_bytes(b"foo{bar}"), None);
        assert_eq!(plain_name_length_bytes(b"123"), None);
        assert_eq!(plain_name_length_bytes(b""), None);
    }

    #[test]
    fn is_evaluating_checks_option_and_flag_bit() {
        assert!(!is_evaluating(None));
        let mut arg = EvalArg::parsing();
        assert!(!is_evaluating(Some(&arg)));
        arg.flags = 1;
        assert!(is_evaluating(Some(&arg)));
    }

    #[test]
    fn is_empty_slot_recognizes_null_key() {
        let null_item = HashItem {
            hash: 0,
            key: ptr::null_mut(),
        };
        assert!(is_empty_slot(&null_item));
    }

    #[test]
    fn format_single_i32_template_into_formats_and_truncates_safely() {
        let mut buf = [0xAAu8; 32];
        let n = eval_host::format_single_i32_template_into(&mut buf, b"item %d!", -42);
        assert_eq!(&buf[..n], b"item -42!");
        assert_eq!(buf[n], 0);

        let mut tiny = [0xAAu8; 6];
        let n2 = eval_host::format_single_i32_template_into(&mut tiny, b"idx=%d", 12345);
        assert_eq!(n2, 5);
        assert_eq!(&tiny[..6], b"idx=1\0");
    }

    #[test]
    fn skip_ascii_whitespace_and_digits_scan_byte_slices() {
        assert_eq!(super::skip_ascii_whitespace_bytes(b" \t  abc"), 4);
        assert_eq!(super::skip_ascii_whitespace_bytes(b"abc"), 0);
        assert_eq!(super::skip_ascii_whitespace_bytes(b"   "), 3);
        assert_eq!(super::skip_ascii_digits_bytes(b"12345abc"), 5);
        assert_eq!(super::skip_ascii_digits_bytes(b"abc"), 0);
        assert_eq!(super::skip_ascii_digits_bytes(b"09"), 2);
    }

    #[test]
    fn simple_func_call_and_var_target_prefix_classifiers() {
        use super::{
            SimpleFuncCallKind, VarTargetPrefix, classify_simple_func_call,
            classify_var_target_prefix,
        };
        assert_eq!(
            classify_simple_func_call(b"v:lua.foo.bar()  "),
            Some(SimpleFuncCallKind::Lua {
                name_start: 6,
                name_len: 7
            })
        );
        assert_eq!(classify_simple_func_call(b"v:lua.()"), None);
        assert_eq!(
            classify_simple_func_call(b"<SNR>42_Foo()\t"),
            Some(SimpleFuncCallKind::Regular {
                scan_start: 7,
                parens_off: 11
            })
        );
        assert_eq!(
            classify_simple_func_call(b"Foo()"),
            Some(SimpleFuncCallKind::Regular {
                scan_start: 0,
                parens_off: 3
            })
        );
        assert_eq!(classify_simple_func_call(b"Foo() + 1"), None);
        assert_eq!(classify_simple_func_call(b"Foo(1)"), None);

        assert_eq!(
            classify_var_target_prefix(b"@a"),
            VarTargetPrefix::Register(2)
        );
        assert_eq!(
            classify_var_target_prefix(b"@"),
            VarTargetPrefix::NameScan(0)
        );
        assert_eq!(
            classify_var_target_prefix(b"$HOME"),
            VarTargetPrefix::NameScan(1)
        );
        assert_eq!(
            classify_var_target_prefix(b"&tabstop"),
            VarTargetPrefix::NameScan(1)
        );
        assert_eq!(
            classify_var_target_prefix(b"g:foo"),
            VarTargetPrefix::NameScan(0)
        );
    }

    #[test]
    fn compare_op_parsing_and_ordering() {
        use super::{CaseOverride, CompareOp, ParsedCompareOp, parse_compare_op};

        assert_eq!(
            parse_compare_op(b"==# 1"),
            Some(ParsedCompareOp {
                op: CompareOp::Eq,
                len: 3,
                case_override: CaseOverride::Match,
            })
        );
        assert_eq!(
            parse_compare_op(b"!=? 'a'"),
            Some(ParsedCompareOp {
                op: CompareOp::Ne,
                len: 3,
                case_override: CaseOverride::Ignore,
            })
        );
        assert_eq!(
            parse_compare_op(b"=~ 'pat'"),
            Some(ParsedCompareOp {
                op: CompareOp::Match,
                len: 2,
                case_override: CaseOverride::Default,
            })
        );
        assert_eq!(
            parse_compare_op(b"!~# 'pat'"),
            Some(ParsedCompareOp {
                op: CompareOp::NoMatch,
                len: 3,
                case_override: CaseOverride::Match,
            })
        );
        assert_eq!(
            parse_compare_op(b">= 0"),
            Some(ParsedCompareOp {
                op: CompareOp::Ge,
                len: 2,
                case_override: CaseOverride::Default,
            })
        );
        assert_eq!(
            parse_compare_op(b"> 0"),
            Some(ParsedCompareOp {
                op: CompareOp::Gt,
                len: 1,
                case_override: CaseOverride::Default,
            })
        );
        assert_eq!(
            parse_compare_op(b"<= 0"),
            Some(ParsedCompareOp {
                op: CompareOp::Le,
                len: 2,
                case_override: CaseOverride::Default,
            })
        );
        assert_eq!(
            parse_compare_op(b"< 0"),
            Some(ParsedCompareOp {
                op: CompareOp::Lt,
                len: 1,
                case_override: CaseOverride::Default,
            })
        );
        assert_eq!(
            parse_compare_op(b"is x"),
            Some(ParsedCompareOp {
                op: CompareOp::Is,
                len: 2,
                case_override: CaseOverride::Default,
            })
        );
        assert_eq!(
            parse_compare_op(b"isnot# x"),
            Some(ParsedCompareOp {
                op: CompareOp::IsNot,
                len: 6,
                case_override: CaseOverride::Match,
            })
        );
        assert_eq!(parse_compare_op(b"is_var"), None);
        assert_eq!(parse_compare_op(b"isnot2"), None);
        assert_eq!(parse_compare_op(b"= 1"), None);
        assert_eq!(parse_compare_op(b""), None);

        assert!(CompareOp::Eq.apply_ord(5, 5));
        assert!(CompareOp::Ne.apply_ord(5, 6));
        assert!(CompareOp::Gt.apply_ord(6, 5));
        assert!(CompareOp::Ge.apply_ord(5, 5));
        assert!(CompareOp::Lt.apply_ord(4, 5));
        assert!(CompareOp::Le.apply_ord(5, 5));
        assert!(CompareOp::Is.apply_ord(7, 7));
        assert!(CompareOp::IsNot.apply_ord(7, 8));
        assert!(!CompareOp::Match.apply_ord(1, 1));
    }

    #[test]
    fn float_blob_unary_funcref_and_arity_helpers() {
        use super::{
            MatchKind, UnaryValue, adjust_partial_arity, apply_unary_leaders, is_all_zero_ascii,
            looks_like_float_literal, parse_blob_hex_literal, requires_capital_funcref_name,
        };

        assert!(looks_like_float_literal(b"1.5"));
        assert!(looks_like_float_literal(b"123.456e-7 + 1"));
        assert!(looks_like_float_literal(b"0.0E+2"));
        assert!(!looks_like_float_literal(b"1."));
        assert!(!looks_like_float_literal(b"1.5e+"));
        assert!(!looks_like_float_literal(b"1.5.2"));
        assert!(!looks_like_float_literal(b"1.5a"));
        assert!(!looks_like_float_literal(b"42"));

        assert_eq!(
            parse_blob_hex_literal(b"de.ad.BE.ef + 1", true),
            Some((vec![0xde, 0xad, 0xbe, 0xef], 11))
        );
        assert_eq!(
            parse_blob_hex_literal(b"deadbeef", false),
            Some((vec![], 8))
        );
        assert_eq!(parse_blob_hex_literal(b"abc", true), None);
        assert_eq!(parse_blob_hex_literal(b"", true), Some((vec![], 0)));

        assert_eq!(
            apply_unary_leaders(b"!--", UnaryValue::Number(5), false),
            (UnaryValue::Number(0), 0)
        );
        assert_eq!(
            apply_unary_leaders(b"-!", UnaryValue::Float(0.0), false),
            (UnaryValue::Number(-1), 0)
        );
        assert_eq!(
            apply_unary_leaders(b"!--", UnaryValue::Number(5), true),
            (UnaryValue::Number(5), 1)
        );

        assert!(requires_capital_funcref_name(b"foo"));
        assert!(!requires_capital_funcref_name(b"Foo"));
        assert!(!requires_capital_funcref_name(b"s:foo"));
        assert!(!requires_capital_funcref_name(b"b:foo"));
        assert!(!requires_capital_funcref_name(b"g:Foo"));
        assert!(requires_capital_funcref_name(b"g:foo"));
        assert!(!requires_capital_funcref_name(b"auto#foo"));

        assert!(is_all_zero_ascii(b"0"));
        assert!(is_all_zero_ascii(b"000"));
        assert!(!is_all_zero_ascii(b""));
        assert!(!is_all_zero_ascii(b"01"));
        assert!(!is_all_zero_ascii(b"abc"));

        assert_eq!(adjust_partial_arity(2, 3, 1), (1, 3));
        assert_eq!(adjust_partial_arity(2, 3, 3), (0, 2));
        assert_eq!(adjust_partial_arity(2, 3, 5), (0, 0));
        assert_eq!(adjust_partial_arity(2, 3, 7), (0, 0));

        assert_eq!(MatchKind::from_raw(0), MatchKind::Match);
        assert_eq!(MatchKind::from_raw(1), MatchKind::MatchEnd);
        assert_eq!(MatchKind::from_raw(2), MatchKind::MatchList);
        assert_eq!(MatchKind::from_raw(3), MatchKind::MatchStr);
        assert_eq!(MatchKind::from_raw(4), MatchKind::MatchStrPos);
    }
}
