//! Expression evaluation keeps C storage and services but owns parsing/control in Rust.
//! Calls and C-owned mutable state remain on Neovim's main thread.
use super::*;
pub use crate::value::expr_types::{EvalArg, FuncExec};
use crate::value::expression::safe_tv;
use crate::value::{DictMut, DictRef, ListMut, ValueMut, ValueRef, duplicate_bytes};
use core::ffi::CStr;
use reovim_features::safe_facade::{ListRef, TypvalMut, TypvalRef};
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
#[inline]
fn skip_ascii_whitespace_bytes(bytes: &[u8]) -> usize {
    bytes
        .iter()
        .position(|b| !matches!(b, b' ' | b'\t'))
        .unwrap_or(bytes.len())
}

#[inline]
fn str2float_prefix(bytes: &[u8]) -> (bool, usize) {
    let ws1 = skip_ascii_whitespace_bytes(bytes);
    let rest = &bytes[ws1..];
    let negative = rest.first() == Some(&b'-');
    let after_sign = if matches!(rest.first(), Some(b'+' | b'-')) {
        let after = &rest[1..];
        &after[skip_ascii_whitespace_bytes(after)..]
    } else {
        rest
    };
    (negative, bytes.len() - after_sign.len())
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

/// RAII compiled Vim regex that holds empty `cpoptions` and frees the program on drop.
struct CompiledRegex {
    _cpo: CpoptionsGuard,
    reg: RegMatch,
}

impl CompiledRegex {
    #[inline]
    fn compile(pattern: &CStr, ignorecase: bool) -> Option<Self> {
        let cpo = CpoptionsGuard::enter_empty();
        // SAFETY: `pattern` is a valid NUL-terminated CStr; non-null program is owned by `Self`.
        let program = unsafe {
            crate::regex::reovim_vim_regcomp(pattern.as_ptr().cast(), 3).cast::<c_void>()
        };
        if program.is_null() {
            None
        } else {
            Some(Self {
                _cpo: cpo,
                reg: RegMatch::new(program, ignorecase),
            })
        }
    }

    #[inline]
    fn exec_captures_at(
        &mut self,
        base: &CStr,
        offset: usize,
        col: i32,
    ) -> Option<[Option<(usize, usize)>; 10]> {
        let bytes_len = base.to_bytes().len();
        if offset > bytes_len {
            return None;
        }
        // SAFETY: `base` is NUL-terminated and `offset <= bytes_len`, so `base_ptr.add(offset)`
        // stays within `base`; returned `start[i]`/`end[i]` pointers lie within the same string.
        unsafe {
            let base_ptr = base.as_ptr().cast::<u8>();
            let line = base_ptr.add(offset);
            if !crate::regex::boundaries::reovim_regex_exec_newlines(
                ptr::addr_of_mut!(self.reg).cast(),
                line,
                col,
            ) {
                return None;
            }
            let mut caps = [None; 10];
            for i in 0..10 {
                let s = self.reg.start[i];
                let e = self.reg.end[i];
                if !s.is_null() && !e.is_null() {
                    let start_off = s.cast_const().offset_from(base_ptr) as usize;
                    let end_off = e.cast_const().offset_from(base_ptr) as usize;
                    caps[i] = Some((start_off, end_off));
                }
            }
            Some(caps)
        }
    }

    #[inline]
    fn exec_at(&mut self, base: &CStr, offset: usize, col: i32) -> Option<(usize, usize)> {
        self.exec_captures_at(base, offset, col).and_then(|c| c[0])
    }
}

impl Drop for CompiledRegex {
    #[inline]
    fn drop(&mut self) {
        // SAFETY: `self.reg.program` was allocated by `reovim_vim_regcomp` and is freed once here.
        unsafe {
            crate::regex::boundaries::reovim_regex_free_program(self.reg.program.cast());
        }
    }
}

#[inline]
fn check_list_arg(args: &[Value], idx: usize) -> bool {
    args.get(idx).is_some_and(|v| {
        argument::<{ 1 << LIST }, false>(v, idx as i32, c"E1211: List required for argument %d")
            != 0
    })
}

#[inline]
fn check_string_or_number_arg(args: &[Value], idx: usize) -> bool {
    args.get(idx).is_some_and(|v| {
        argument::<{ (1 << STRING) | (1 << NUMBER) }, false>(
            v,
            idx as i32,
            c"E1220: String or Number required for argument %d",
        ) != 0
    })
}

#[inline]
fn as_dict_ref(v: &Value) -> Option<DictRef<'_>> {
    ValueRef::from_value(v).as_dict()
}

#[inline]
fn as_list_ref(v: &Value) -> Option<ListRef<'_>> {
    safe_tv::list_ref(v).map(ListRef::from_ref)
}

#[inline]
fn cluster_len_cstr(bytes_with_nul: &[u8]) -> usize {
    let Some(&first) = bytes_with_nul.first() else {
        return 0;
    };
    if first == 0 {
        return 1;
    }
    if first < 0x80 {
        let second = bytes_with_nul.get(1).copied().unwrap_or(0);
        if second < 0x80 && !(first == b'\r' && second == b'\n') {
            return 1;
        }
    }
    let max_len = if bytes_with_nul.last() == Some(&0) {
        bytes_with_nul.len().saturating_sub(1)
    } else {
        bytes_with_nul.len()
    };
    reovim_base::grapheme::cluster_len_slice::<false>(
        bytes_with_nul,
        crate::value::mbyte::arabic_shaping(),
        |a, b, state| reovim_base::utf8proc::grapheme_break_stateful(a, b, Some(state)),
    )
    .min(max_len)
    .max(1)
}

#[inline]
fn cluster_at(base: &CStr, offset: usize) -> usize {
    let bytes_with_nul = base.to_bytes_with_nul();
    let clamped = offset.min(bytes_with_nul.len().saturating_sub(1));
    cluster_len_cstr(&bytes_with_nul[clamped..])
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
        let before = e.expression.with_did_emsg(|d| *d);
        let called = reovim_base::editor_globals::called_emsg();
        let mut p = whitespace(arg);
        let result = eval1(e, &mut p, ret, context);
        let trailing = result != 0 && !eval_host::ends_command(i32::from(*p));
        if result == 0 || trailing {
            if result != 0 {
                safe_tv::clear_val(&mut *ret);
            }
            if !safe_tv::is_aborting()
                && e.expression.with_did_emsg(|d| *d) == before
                && reovim_base::editor_globals::called_emsg() == called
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
                if parser::skip_luafunc_name_bytes(&bytes[name_start..]) == name_len {
                    return eval_host::simple_lua(arg.add(name_start), name_len, ret);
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
unsafe fn eval0_simple_funccal(
    e: &EvaluatorFrame,
    arg: *mut u8,
    ret: *mut Value,
    command: *mut c_void,
    context: *mut EvalArg,
) -> i32 {
    // SAFETY: NOTDONE alone falls back to the parser; actual errors stay errors.
    unsafe {
        let result = may_call_simple_func(e, arg, ret);
        if result == 2 {
            eval0(e, arg, ret, command, context)
        } else {
            result
        }
    }
}
evaluation!(eval1, reovim_eval1, (e, arg: *mut *mut u8, ret: *mut Value, context: *mut EvalArg) -> i32, {
    // SAFETY: recursive ternary parsing restores flags and transfers only the selected value.
    unsafe {
        let ret_ref = &mut *ret;
        *ret_ref = empty_value();
        if eval_logical::<false>(e, arg, ret_ref, context) == 0 {
            return 0;
        }
        if **arg != b'?' {
            return 1;
        }
        let falsy = *(*arg).add(1) == b'?';
        let mut local = EvalArg::parsing();
        let used = context.as_mut().unwrap_or(&mut local);
        let flags = used.flags;
        let evaluate = flags & 1 != 0;
        let mut result = false;
        if evaluate {
            let mut error = false;
            result = if falsy {
                value_bool(ret_ref)
            } else {
                let (n, err) = safe_tv::get_number_checked(ret_ref);
                error = err;
                n != 0
            };
            if error || !falsy || !result {
                TypvalMut::from_mut(ret_ref).clear();
            }
            if error {
                return 0;
            }
        }
        *arg = whitespace((*arg).add(if falsy { 2 } else { 1 }));
        used.flags = if if falsy { !result } else { result } {
            flags
        } else {
            flags & !1
        };
        let mut second = empty_value();
        if eval1(e, arg, &mut second, used) == 0 {
            used.flags = flags;
            return 0;
        }
        if !falsy || !result {
            *ret_ref = second;
        }
        if !falsy {
            if **arg != b':' {
                safe_tv::emit_error(c"E109: Missing ':' after '?'");
                if evaluate && result {
                    TypvalMut::from_mut(ret_ref).clear();
                }
                used.flags = flags;
                return 0;
            }
            *arg = whitespace((*arg).add(1));
            used.flags = if !result { flags } else { flags & !1 };
            if eval1(e, arg, &mut second, used) == 0 {
                if evaluate && result {
                    TypvalMut::from_mut(ret_ref).clear();
                }
                used.flags = flags;
                return 0;
            }
            if evaluate && !result {
                *ret_ref = second;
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
        let parse = if AND { eval4 } else { eval_logical::<true> };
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
            let (n, error) = safe_tv::get_number_checked(&*ret);
            result = n != 0;
            TypvalMut::from_mut(&mut *ret).clear();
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
                let (n, error) = safe_tv::get_number_checked(&second);
                result = n != 0;
                TypvalMut::from_mut(&mut second).clear();
                if error {
                    return 0;
                }
            }
            if evaluate {
                ValueMut::from_value(&mut *ret).set_number(i64::from(result));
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
unsafe fn eval4(
    e: &EvaluatorFrame,
    arg: *mut *mut u8,
    ret: *mut Value,
    context: *mut EvalArg,
) -> i32 {
    // SAFETY: operator suffixes preserve locale-aware name boundaries and case options.
    unsafe {
        if eval5(e, arg, ret, context) == 0 {
            return 0;
        }
        let p = *arg;
        let bytes = CStr::from_ptr(p.cast()).to_bytes();
        let Some(parsed) = parse_compare_op(bytes) else {
            return 1;
        };
        let ic = match parsed.case_override {
            CaseOverride::Ignore => true,
            CaseOverride::Match => false,
            CaseOverride::Default => userfunc::host_ignorecase(),
        };
        *arg = whitespace(p.add(parsed.len));
        let mut second = empty_value();
        if eval5(e, arg, &mut second, context) == 0 {
            TypvalMut::from_mut(&mut *ret).clear();
            return 0;
        }
        if is_evaluating(context.as_ref()) {
            let result = typval_compare(e, ret, &mut second, parsed.op as i32, ic);
            TypvalMut::from_mut(&mut second).clear();
            return result;
        }
        1
    }
}
#[inline]
fn eval5_check_lhs(lhs: &Value, op: u8) -> bool {
    match op {
        b'.' => safe_tv::check_str(lhs),
        b'+' if matches!(lhs.kind, LIST | BLOB | FLOAT) => true,
        b'-' if lhs.kind == FLOAT => true,
        _ => safe_tv::check_num(lhs),
    }
}

unsafe fn eval5(
    e: &EvaluatorFrame,
    arg: *mut *mut u8,
    ret: *mut Value,
    context: *mut EvalArg,
) -> i32 {
    // SAFETY: validation precedes parsing RHS when its side effects must be suppressed.
    unsafe {
        let ret_ref = &mut *ret;
        if eval6(e, arg, ret_ref, context, false) == 0 {
            return 0;
        }
        loop {
            let op = **arg;
            if !matches!(op, b'+' | b'-' | b'.') {
                break;
            }
            let evaluate = is_evaluating(context.as_ref());
            if evaluate && !eval5_check_lhs(ret_ref, op) {
                TypvalMut::from_mut(ret_ref).clear();
                return 0;
            }
            *arg = whitespace((*arg).add(if op == b'.' && *(*arg).add(1) == b'.' {
                2
            } else {
                1
            }));
            let mut second = empty_value();
            if eval6(e, arg, &mut second, context, op == b'.') == 0 {
                TypvalMut::from_mut(ret_ref).clear();
                return 0;
            }
            if evaluate {
                let rhs = &mut second;
                let result = if op == b'.' {
                    eval_concat_str(&e.expression, ret_ref, rhs)
                } else if op == b'+' && ret_ref.kind == BLOB && rhs.kind == BLOB {
                    eval_addblob(&e.expression, ret_ref, rhs);
                    1
                } else if op == b'+' && ret_ref.kind == LIST && rhs.kind == LIST {
                    eval_addlist(&e.expression, ret_ref, rhs)
                } else {
                    eval_addsub_number_val(ret_ref, rhs, i32::from(op))
                };
                if result == 0 {
                    return 0;
                }
                TypvalMut::from_mut(rhs).clear();
            }
        }
        1
    }
}
unsafe fn eval6(
    e: &EvaluatorFrame,
    arg: *mut *mut u8,
    ret: *mut Value,
    context: *mut EvalArg,
    want_string: bool,
) -> i32 {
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
            if evaluate && eval_multdiv_number_val(&mut *ret, &mut second, i32::from(op)) == 0 {
                return 0;
            }
        }
        1
    }
}
fn eval_addsub_number_val(a: &mut Value, b: &mut Value, op: i32) -> i32 {
    let mut fa = 0.0;
    let mut fb = 0.0;
    let is_float = a.kind == FLOAT || b.kind == FLOAT;
    let na = if let Some(f) = safe_tv::as_float(a) {
        fa = f;
        0
    } else {
        let (n, error) = safe_tv::get_number_checked(a);
        if error {
            TypvalMut::from_mut(a).clear();
            TypvalMut::from_mut(b).clear();
            return 0;
        }
        if b.kind == FLOAT {
            fa = n as f64;
        }
        n
    };
    let nb = if let Some(f) = safe_tv::as_float(b) {
        fb = f;
        0
    } else {
        let (n, error) = safe_tv::get_number_checked(b);
        if error {
            TypvalMut::from_mut(a).clear();
            TypvalMut::from_mut(b).clear();
            return 0;
        }
        if a.kind == FLOAT {
            fb = n as f64;
        }
        n
    };
    TypvalMut::from_mut(a).clear();
    if is_float {
        let res = if op == i32::from(b'+') {
            fa + fb
        } else {
            fa - fb
        };
        safe_tv::set_float(a, res);
    } else {
        let res = if op == i32::from(b'+') {
            na.wrapping_add(nb)
        } else {
            na.wrapping_sub(nb)
        };
        ValueMut::from_value(a).set_number(res);
    }
    1
}
evaluation!(eval_addsub_number, reovim_eval_addsub_number, (_e, a: *mut Value, b: *mut Value, op: i32) -> i32, {
    // SAFETY: `a` and `b` are live mutable `Value` pointers supplied by the caller.
    unsafe { eval_addsub_number_val(&mut *a, &mut *b, op) }
});
fn eval_multdiv_number_val(a: &mut Value, b: &mut Value, op: i32) -> i32 {
    let mut floating = false;
    let mut fa = 0.0;
    let mut error = false;
    let na = if let Some(f) = safe_tv::as_float(a) {
        floating = true;
        fa = f;
        0
    } else {
        let (n, err) = safe_tv::get_number_checked(a);
        error = err;
        n
    };
    TypvalMut::from_mut(a).clear();
    if error {
        TypvalMut::from_mut(b).clear();
        return 0;
    }
    let nb;
    let fb;
    if let Some(f) = safe_tv::as_float(b) {
        if !floating {
            fa = na as f64;
            floating = true;
        }
        fb = f;
        nb = 0;
    } else {
        let (n, err) = safe_tv::get_number_checked(b);
        TypvalMut::from_mut(b).clear();
        if err {
            return 0;
        }
        nb = n;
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
                safe_tv::emit_error(c"E804: Cannot use '%' with Float");
                return 0;
            }
        };
        safe_tv::set_float(a, fa);
    } else {
        let res = match op {
            42 => na.wrapping_mul(nb),
            47 => vim_num_divide(na, nb),
            _ => vim_num_modulus(na, nb),
        };
        ValueMut::from_value(a).set_number(res);
    }
    1
}
evaluation!(eval_multdiv_number, reovim_eval_multdiv_number, (_e, a: *mut Value, b: *mut Value, op: i32) -> i32, {
    // SAFETY: `a` and `b` are live mutable `Value` pointers supplied by the caller.
    unsafe { eval_multdiv_number_val(&mut *a, &mut *b, op) }
});
evaluation!(eval7_leader, reovim_eval7_leader, (_e, ret: *mut Value, numeric_only: bool, start: *const u8, end: *mut *const u8) -> i32, {
    // SAFETY: reverse traversal stops within the original source span, preserving float-to-bool behavior.
    unsafe {
        let p = *end;
        let ret_ref = &mut *ret;
        let initial = if let Some(f) = safe_tv::as_float(ret_ref) {
            UnaryValue::Float(f)
        } else {
            let (n, error) = safe_tv::get_number_checked(ret_ref);
            if error {
                TypvalMut::from_mut(ret_ref).clear();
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
        TypvalMut::from_mut(ret_ref).clear();
        match result {
            UnaryValue::Float(f) => safe_tv::set_float(ret_ref, f),
            UnaryValue::Number(n) => ValueMut::from_value(ret_ref).set_number(n),
        }
        *end = start.add(remaining);
        1
    }
});
fn check_can_index_val(ret: &Value, evaluate: bool, verbose: bool) -> i32 {
    let message = match ret.kind {
        FUNC | PARTIAL => c"E695: Cannot index a Funcref",
        FLOAT => c"E806: Using a Float as a String",
        BOOL | SPECIAL => c"E909: Cannot index a special variable",
        UNKNOWN => {
            if !evaluate {
                return 1;
            }
            safe_tv::emit_error(c"E909: Cannot index a special variable");
            return 0;
        }
        _ => return 1,
    };
    if verbose {
        safe_tv::emit_error(message);
    }
    0
}
unsafe fn check_can_index(
    _e: &EvaluatorFrame,
    ret: *mut Value,
    evaluate: bool,
    verbose: bool,
) -> i32 {
    // SAFETY: `ret` is a live `Value` pointer supplied by the caller.
    unsafe { check_can_index_val(&*ret, evaluate, verbose) }
}
unsafe fn eval_env_var(
    e: &EvaluatorFrame,
    arg: *mut *mut u8,
    ret: *mut Value,
    evaluate: i32,
) -> i32 {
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
                string =
                    crate::value::expression::evaluator::vars::retired::reovim_evaluator_expand_env(
                        name.sub(1),
                    );
                if !string.is_null() && *string == b'$' {
                    crate::allocation::xfree(string.cast());
                    string = ptr::null_mut();
                }
            }
            *name.add(len as usize) = last;
            ValueMut::from_value(&mut *ret).set_owned_string(string);
            (*ret).lock = 0;
        }
        1
    }
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum NumberLiteralPrefix {
    Float,
    BlobHex,
    SingleDigit(i64),
    General,
}

#[inline]
fn classify_number_literal(bytes: &[u8], want_string: bool) -> NumberLiteralPrefix {
    if !want_string && looks_like_float_literal(bytes) {
        NumberLiteralPrefix::Float
    } else if bytes.len() >= 2 && bytes[0] == b'0' && matches!(bytes[1], b'z' | b'Z') {
        NumberLiteralPrefix::BlobHex
    } else if bytes.first().is_some_and(u8::is_ascii_digit)
        && !bytes
            .get(1)
            .is_some_and(|&b| b.is_ascii_alphanumeric() || b == b'\'')
    {
        NumberLiteralPrefix::SingleDigit(i64::from(bytes[0] - b'0'))
    } else {
        NumberLiteralPrefix::General
    }
}

unsafe fn eval_number(
    e: &EvaluatorFrame,
    arg: *mut *mut u8,
    ret: *mut Value,
    evaluate: bool,
    want_string: bool,
) -> i32 {
    // SAFETY: strict float grammar and blob hex pairs preserve failure/advance semantics.
    unsafe {
        let bytes = core::ffi::CStr::from_ptr((*arg).cast()).to_bytes();
        match classify_number_literal(bytes, want_string) {
            NumberLiteralPrefix::Float => {
                let mut f = 0.0;
                *arg = (*arg).add(string2float(&e.expression, *arg, &mut f));
                if evaluate {
                    safe_tv::set_float(&mut *ret, f);
                }
            }
            NumberLiteralPrefix::BlobHex => match parse_blob_hex_literal(&bytes[2..], evaluate) {
                None => {
                    if evaluate {
                        safe_tv::emit_error(
                            c"E973: Blob literal should have an even number of hex characters",
                        );
                    }
                    return 0;
                }
                Some((decoded, consumed)) => {
                    if evaluate {
                        let blob = (*ret).alloc_blob();
                        if let Ok(len) = i32::try_from(decoded.len())
                            && len > 0
                        {
                            garray::grow(ptr::addr_of_mut!(blob.array), len);
                            blob.array.len = len;
                            safe_tv::blob_bytes_mut(blob).copy_from_slice(&decoded);
                        }
                    }
                    *arg = (*arg).add(2 + consumed);
                }
            },
            NumberLiteralPrefix::SingleDigit(digit) => {
                // No prefix, separator or overflow is possible for a single decimal digit.
                if evaluate {
                    ValueMut::from_value(&mut *ret).set_number(digit);
                }
                *arg = (*arg).add(1);
            }
            NumberLiteralPrefix::General => {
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
                        (crate::value::typval_retired::reovim_value_string_error)(
                            eval_host::invexpr(),
                            *arg,
                        );
                    }
                    return 0;
                }
                *arg = (*arg).add(len as usize);
                if evaluate {
                    ValueMut::from_value(&mut *ret).set_number(n);
                }
            }
        }
        1
    }
}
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
fn typval2string(_e: &EvaluatorFrame, tv: &mut Value, join: bool) -> *mut u8 {
    if join && tv.kind == LIST {
        let mut out = Vec::new();
        if let Some(list) = safe_tv::list_ref(tv)
            && list.len > 0
        {
            for (i, item) in safe_tv::ListIter::from_val(tv).enumerate() {
                if safe_tv::got_int_flag() {
                    break;
                }
                if with_encoded_echo(item, |encoded| {
                    if i != 0 {
                        out.push(b'\n');
                    }
                    out.extend_from_slice(encoded.to_bytes());
                })
                .is_none()
                {
                    out.clear();
                    break;
                }
                safe_tv::fast_breakcheck();
            }
            out.push(b'\n');
        }
        duplicate_bytes(&out)
    } else if matches!(tv.kind, LIST | DICT) {
        // SAFETY: `tv` is a live `Value` on the editor main thread.
        unsafe { eval_host::encode_string(tv, ptr::null_mut()) }
    } else {
        let mut buf = [0u8; 65];
        let s = safe_tv::get_string_buf(tv, &mut buf).unwrap_or(c"");
        duplicate_bytes(s.to_bytes())
    }
}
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
        let before = e.expression.with_did_emsg(|d| *d);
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
            && !safe_tv::is_aborting()
            && e.expression.with_did_emsg(|d| *d) == before
            && reovim_base::editor_globals::called_emsg() == called
        {
            (crate::value::typval_retired::reovim_value_string_error)(eval_host::invexpr(), start);
        }
        clear_evalarg(e, &mut context, command);
        result
    }
});
#[derive(Debug, PartialEq, Eq)]
enum LitStringOutcome {
    Parsed {
        consumed: usize,
        start: usize,
        end: usize,
        unescaped: Option<Vec<u8>>,
    },
    StrayCurly,
    MissingQuote,
}

fn parse_lit_string_cstr(input: &CStr, evaluate: bool, interpolate: bool) -> LitStringOutcome {
    let bytes = input.to_bytes();
    let start = usize::from(!interpolate);
    let mut pos = start;
    let mut has_escapes = false;
    while pos < bytes.len() {
        match bytes[pos] {
            b'\'' => {
                if bytes.get(pos + 1) != Some(&b'\'') {
                    break;
                }
                has_escapes = true;
                pos += 1;
            }
            b'{' if interpolate => {
                if bytes.get(pos + 1) != Some(&b'{') {
                    break;
                }
                has_escapes = true;
                pos += 1;
            }
            b'}' if interpolate => {
                pos += 1;
                if bytes.get(pos) != Some(&b'}') {
                    return LitStringOutcome::StrayCurly;
                }
                has_escapes = true;
            }
            _ => {}
        }
        pos += cluster_at(input, pos).max(1);
    }
    let term = bytes.get(pos).copied().unwrap_or(0);
    if term != b'\'' && !(interpolate && term == b'{') {
        return LitStringOutcome::MissingQuote;
    }
    let end = pos;
    let consumed = pos + start;
    if !evaluate || !has_escapes {
        return LitStringOutcome::Parsed {
            consumed,
            start,
            end,
            unescaped: None,
        };
    }
    let mut out = Vec::with_capacity(end - start);
    let mut i = start;
    while i < end {
        if bytes[i] == b'\'' || (interpolate && matches!(bytes[i], b'{' | b'}')) {
            i += 1;
        }
        let step = cluster_at(input, i).max(1);
        let next = (i + step).min(end);
        out.extend_from_slice(&bytes[i..next]);
        i = next;
    }
    LitStringOutcome::Parsed {
        consumed,
        start,
        end,
        unescaped: Some(out),
    }
}

unsafe fn eval_lit_string(
    _e: &EvaluatorFrame,
    arg: *mut *mut u8,
    ret: *mut Value,
    evaluate: bool,
    interpolate: bool,
) -> i32 {
    // SAFETY: `*arg` is a valid NUL-terminated string and `ret` is writable when `evaluate` is true.
    unsafe {
        let input = CStr::from_ptr((*arg).cast());
        match parse_lit_string_cstr(input, evaluate, interpolate) {
            LitStringOutcome::StrayCurly => {
                (crate::value::typval_retired::reovim_value_string_error)(
                    eval_host::stray_curly(),
                    *arg,
                );
                0
            }
            LitStringOutcome::MissingQuote => {
                safe_tv::emit_string_error(c"E115: Missing quote: %s", input);
                0
            }
            LitStringOutcome::Parsed {
                consumed,
                start,
                end,
                unescaped,
            } => {
                if evaluate {
                    let bytes = match &unescaped {
                        Some(v) => v.as_slice(),
                        None => &input.to_bytes()[start..end],
                    };
                    safe_tv::set_string_bytes(&mut *ret, bytes);
                }
                *arg = (*arg).add(consumed);
                1
            }
        }
    }
}
unsafe fn eval_list(
    e: &EvaluatorFrame,
    arg: *mut *mut u8,
    ret: *mut Value,
    context: *mut EvalArg,
) -> i32 {
    // SAFETY: unlinked parsed values transfer ownership only after success; failures release the partial list.
    unsafe {
        let evaluate = is_evaluating(context.as_ref());
        let mut list = if evaluate {
            List::alloc_new(-2)
        } else {
            None
        };
        *arg = whitespace((*arg).add(1));
        let mut failed = false;
        while **arg != b']' && **arg != 0 {
            let mut tv = empty_value();
            if eval1(e, arg, &mut tv, context) == 0 {
                failed = true;
                break;
            }
            if let Some(list_ref) = list.as_deref_mut() {
                tv.lock = 0;
                list_ref.append_owned(tv);
            }
            let comma = **arg == b',';
            if comma {
                *arg = whitespace((*arg).add(1));
            }
            if **arg == b']' {
                break;
            }
            if !comma {
                (crate::value::typval_retired::reovim_value_string_error)(
                    c"E696: Missing comma in List: %s".as_ptr().cast(),
                    *arg,
                );
                failed = true;
                break;
            }
        }
        if !failed && **arg != b']' {
            (crate::value::typval_retired::reovim_value_string_error)(eval_host::list_end(), *arg);
            failed = true;
        }
        if failed {
            if let Some(list_ref) = list {
                list_free(list_ref);
            }
            return 0;
        }
        *arg = whitespace((*arg).add(1));
        if let Some(list_ref) = list {
            list_ref.refs += 1;
            (*ret).kind = LIST;
            (*ret).data.list = list_ref;
        }
        1
    }
}
unsafe fn eval_dict(
    e: &EvaluatorFrame,
    arg: *mut *mut u8,
    ret: *mut Value,
    context: *mut EvalArg,
    literal: bool,
) -> i32 {
    // SAFETY: probe curly expressions without evaluation, then move parsed values into C-owned hash items.
    unsafe {
        let evaluate = is_evaluating(context.as_ref());
        let mut curly = whitespace((*arg).add(1));
        let mut tv = empty_value();
        if *curly != b'}'
            && !literal
            && eval1(e, &mut curly, &mut tv, ptr::null_mut()) != 0
            && *whitespace(curly) == b'}'
        {
            return 2;
        }
        let mut dict = if evaluate {
            Dict::alloc_new(0)
        } else {
            None
        };
        tv.kind = UNKNOWN;
        let mut keytv = empty_value();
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
                TypvalMut::from_mut(&mut keytv).clear();
                failed = true;
                break;
            }
            let mut buf = [0u8; 65];
            let key_cstr = if evaluate {
                safe_tv::get_string_buf(&keytv, &mut buf)
            } else {
                None
            };
            if evaluate && key_cstr.is_none() {
                TypvalMut::from_mut(&mut keytv).clear();
                failed = true;
                break;
            }
            *arg = whitespace((*arg).add(1));
            if eval1(e, arg, &mut tv, context) == 0 {
                TypvalMut::from_mut(&mut keytv).clear();
                failed = true;
                break;
            }
            if let (Some(dict_ref), Some(key)) = (dict.as_deref_mut(), key_cstr) {
                let key_bytes = key.to_bytes();
                if dict_ref.find_item(key_bytes).is_some() {
                    safe_tv::emit_string_error(c"E721: Duplicate key in Dictionary: \"%s\"", key);
                    TypvalMut::from_mut(&mut keytv).clear();
                    TypvalMut::from_mut(&mut tv).clear();
                    failed = true;
                    break;
                }
                let item = dict_item_alloc(key.as_ptr().cast(), key_bytes.len());
                tv.lock = 0;
                (*item).value = tv;
                if dict_add(dict_ref, item) == 0 {
                    dict_item_free(item);
                }
            }
            TypvalMut::from_mut(&mut keytv).clear();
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
            if let Some(dict_ref) = dict {
                dict_free(dict_ref);
            }
            return 0;
        }
        *arg = whitespace((*arg).add(1));
        if let Some(dict_ref) = dict {
            dict_ref.refs += 1;
            (*ret).kind = DICT;
            (*ret).data.dict = dict_ref;
        }
        1
    }
}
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
                TypvalMut::from_mut(&mut tv).clear();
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
fn eval_expr_callable(
    e: &EvaluatorFrame,
    expr: &Value,
    argv: *mut Value,
    argc: i32,
    ret: &mut Value,
) -> i32 {
    let mut buf = [0u8; 65];
    let mut partial = ptr::null_mut();
    // SAFETY: `expr` discriminates `PARTIAL`/`FUNC`; `name` stays live through `call_func`.
    unsafe {
        let name = if expr.kind == PARTIAL {
            partial = TypvalRef::from_ref(expr)
                .as_partial_ptr()
                .unwrap_or(ptr::null_mut())
                .cast::<Partial>();
            if partial.is_null() {
                return 0;
            }
            partial_name(e, partial).cast_const()
        } else if expr.kind == FUNC {
            expr.data.string.cast_const()
        } else {
            safe_tv::get_string_buf(expr, &mut buf).map_or(ptr::null(), |s| s.as_ptr().cast())
        };
        if name.is_null() || *name == 0 {
            return 0;
        }
        let mut call = FuncExec {
            partial,
            ..FuncExec::evaluated()
        };
        i32::from(eval_host::call_func(name, -1, ret, argc, argv, &mut call) != 0)
    }
}
fn eval_expr_string(e: &EvaluatorFrame, expr: &Value, ret: &mut Value) -> i32 {
    let mut buf = [0u8; 65];
    let Some(s) = safe_tv::get_string_buf(expr, &mut buf) else {
        return 0;
    };
    // SAFETY: `s` is a valid NUL-terminated CStr; `eval1_emsg` parses within it.
    unsafe {
        let mut p = whitespace(s.as_ptr().cast::<u8>().cast_mut());
        if eval1_emsg(e, &mut p, ret, ptr::null_mut()) == 0 {
            return 0;
        }
        if *whitespace(p) != 0 {
            TypvalMut::from_mut(ret).clear();
            safe_tv::emit_string_error(
                c"E15: Invalid expression: \"%s\"",
                CStr::from_ptr(p.cast()),
            );
            return 0;
        }
        1
    }
}
evaluation!(eval_expr_typval, reovim_eval_expr_typval, (e, expr: *const Value, want_func: bool, argv: *mut Value, argc: i32, ret: *mut Value) -> i32, {
    // SAFETY: `expr` and `ret` are live `Value` pointers supplied by the caller.
    unsafe {
        let expr_ref = &*expr;
        let ret_ref = &mut *ret;
        if expr_ref.kind == PARTIAL || expr_ref.kind == FUNC || want_func {
            eval_expr_callable(e, expr_ref, argv, argc, ret_ref)
        } else {
            eval_expr_string(e, expr_ref, ret_ref)
        }
    }
});
#[inline]
fn eval_expr_valid_arg_val(tv: &Value) -> bool {
    let r = TypvalRef::from_ref(tv);
    !r.is_unknown() && r.as_str_bytes() != Some(b"")
}
evaluation!(eval_expr_valid_arg, reovim_eval_expr_valid_arg, (_e, tv: *const Value) -> bool, {
    // SAFETY: `tv` is a live `Value` pointer supplied by the caller.
    unsafe { eval_expr_valid_arg_val(&*tv) }
});
evaluation!(eval_expr_to_bool, reovim_eval_expr_to_bool, (e, expr: *const Value, error: *mut bool) -> bool, {
    let mut argv = empty_value();
    let mut ret = empty_value();
    // SAFETY: `expr` and `error` are live pointers; `ret` is cleared after conversion.
    unsafe {
        if eval_expr_typval(e, expr, false, &mut argv, 0, &mut ret) == 0 {
            *error = true;
            return false;
        }
        let (n, err) = safe_tv::get_number_checked(&ret);
        *error = err;
        TypvalMut::from_mut(&mut ret).clear();
        n != 0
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
            let n = safe_tv::get_number(&ret);
            TypvalMut::from_mut(&mut ret).clear();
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
                let (n, err) = safe_tv::get_number_checked(&ret);
                *error = err;
                boolean = n != 0;
                TypvalMut::from_mut(&mut ret).clear();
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
            TypvalMut::from_mut(&mut ret).clear();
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
                let p = safe_tv::get_string_buf(&ret, &mut buf).unwrap_or(c"");
                let s = duplicate_bytes(p.to_bytes());
                TypvalMut::from_mut(&mut ret).clear();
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
unsafe fn partial_free(_e: &EvaluatorFrame, partial: *mut Partial) {
    // SAFETY: owned argument array, dictionary and function references are released before the partial.
    unsafe {
        if (*partial).argc > 0 && !(*partial).argv.is_null() {
            let argv = core::slice::from_raw_parts_mut((*partial).argv, (*partial).argc as usize);
            for arg in argv {
                TypvalMut::from_mut(arg).clear();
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
}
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
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum ContainerKind {
    Blob,
    List,
    Dict,
}

impl ContainerKind {
    #[inline]
    const fn from_pair(a_kind: i32, b_kind: i32) -> Option<Self> {
        if a_kind == BLOB || b_kind == BLOB {
            Some(Self::Blob)
        } else if a_kind == LIST || b_kind == LIST {
            Some(Self::List)
        } else if a_kind == DICT || b_kind == DICT {
            Some(Self::Dict)
        } else {
            None
        }
    }

    #[inline]
    const fn mismatch_or_op_error(self, kind_mismatch: bool) -> &'static CStr {
        match (self, kind_mismatch) {
            (Self::Blob, true) => c"E977: Can only compare Blob with Blob",
            (Self::Blob, false) => c"E978: Invalid operation for Blob",
            (Self::List, true) => c"E691: Can only compare List with List",
            (Self::List, false) => c"E692: Invalid operation for List",
            (Self::Dict, true) => c"E735: Can only compare Dictionary with Dictionary",
            (Self::Dict, false) => c"E736: Invalid operation for Dictionary",
        }
    }
}

#[inline]
fn compare_number_values(a: &Value, b: &Value, op: Option<CompareOp>) -> bool {
    let na = safe_tv::get_number(a);
    let nb = safe_tv::get_number(b);
    op.is_some_and(|o| o.apply_ord(na, nb))
}

#[inline]
fn compare_regex_cstr(sa: &CStr, sb: &CStr, op: Option<CompareOp>, ic: bool) -> bool {
    let matches = pattern_match_cstr(sb, sa, ic);
    if op == Some(CompareOp::NoMatch) {
        !matches
    } else {
        matches
    }
}

evaluation!(typval_compare, reovim_typval_compare, (e, a: *mut Value, b: *mut Value, kind: i32, ic: bool) -> i32, {
    // SAFETY: container identity and value comparisons use active union members; operand a is released once.
    unsafe {
        let a_ref = &*a;
        let b_ref = &*b;
        let op = CompareOp::from_raw(kind);
        let identity = op.is_some_and(CompareOp::is_identity);
        let mut n;
        if identity && a_ref.kind != b_ref.kind {
            n = op == Some(CompareOp::IsNot);
        } else if let Some(container) = ContainerKind::from_pair(a_ref.kind, b_ref.kind) {
            if identity {
                n = a_ref.kind == b_ref.kind && a_ref.data.pointer == b_ref.data.pointer;
                if op == Some(CompareOp::IsNot) {
                    n = !n;
                }
            } else if a_ref.kind != b_ref.kind || !matches!(op, Some(CompareOp::Eq | CompareOp::Ne)) {
                safe_tv::emit_error(container.mismatch_or_op_error(a_ref.kind != b_ref.kind));
                TypvalMut::from_mut(&mut *a).clear();
                return 0;
            } else {
                n = match container {
                    ContainerKind::Blob => blob_equal(a_ref.data.blob, b_ref.data.blob),
                    ContainerKind::List => list_equal(a_ref.data.list, b_ref.data.list, ic),
                    ContainerKind::Dict => dict_equal(a_ref.data.dict, b_ref.data.dict, ic),
                };
                if op == Some(CompareOp::Ne) {
                    n = !n;
                }
            }
        } else if matches!(a_ref.kind, FUNC | PARTIAL) || matches!(b_ref.kind, FUNC | PARTIAL) {
            if !matches!(
                op,
                Some(CompareOp::Eq | CompareOp::Ne | CompareOp::Is | CompareOp::IsNot)
            ) {
                safe_tv::emit_error(c"E694: Invalid operation for Funcrefs");
                TypvalMut::from_mut(&mut *a).clear();
                return 0;
            }
            let a_partial = TypvalRef::from_ref(a_ref).as_partial_ptr();
            let b_partial = TypvalRef::from_ref(b_ref).as_partial_ptr();
            if (a_ref.kind == PARTIAL && a_partial.is_none())
                || (b_ref.kind == PARTIAL && b_partial.is_none())
            {
                n = a_ref.data.pointer == b_ref.data.pointer;
            } else if identity {
                n = if a_ref.kind == FUNC && b_ref.kind == FUNC {
                    safe_tv::values_equal(a_ref, b_ref, ic)
                } else {
                    a_ref.kind == PARTIAL && b_ref.kind == PARTIAL && a_partial == b_partial
                };
            } else {
                n = safe_tv::values_equal(a_ref, b_ref, ic);
            }
            if matches!(op, Some(CompareOp::Ne | CompareOp::IsNot)) {
                n = !n;
            }
        } else if (a_ref.kind == FLOAT || b_ref.kind == FLOAT) && !op.is_some_and(CompareOp::is_regex) {
            n = op.is_some_and(|o| o.apply_ord(value_float(a), value_float(b)));
        } else if (a_ref.kind == NUMBER || b_ref.kind == NUMBER) && !op.is_some_and(CompareOp::is_regex) {
            n = compare_number_values(a_ref, b_ref, op);
        } else {
            let mut ba = [0u8; 65];
            let mut bb = [0u8; 65];
            let sa = safe_tv::get_string_buf(a_ref, &mut ba).unwrap_or(c"");
            let sb = safe_tv::get_string_buf(b_ref, &mut bb).unwrap_or(c"");
            n = if op.is_some_and(CompareOp::is_regex) {
                compare_regex_cstr(sa, sb, op, ic)
            } else {
                let cmp = crate::value::mbyte::retired::mb_strcmp_ic(
                    ic,
                    sa.as_ptr().cast(),
                    sb.as_ptr().cast(),
                );
                op.is_some_and(|o| o.apply_ord(cmp, 0))
            };
        }
        TypvalMut::from_mut(&mut *a).clear();
        ValueMut::from_value(&mut *a).set_number(i64::from(n));
        1
    }
});
evaluation!(func_equal, reovim_func_equal, (e, a: *mut Value, b: *mut Value, ic: bool) -> bool, {
    // SAFETY: existing contract excludes NULL partials; compare captured names, dicts and argument arrays.
    unsafe {
        let a_ref = &*a;
        let b_ref = &*b;
        let a_partial = TypvalRef::from_ref(a_ref)
            .as_partial_ptr()
            .map(|p| &*p.cast::<Partial>());
        let b_partial = TypvalRef::from_ref(b_ref)
            .as_partial_ptr()
            .map(|p| &*p.cast::<Partial>());
        let name_bytes = |tv: &Value, partial: Option<&Partial>| -> Option<&[u8]> {
            let p = if tv.kind == FUNC {
                TypvalRef::from_ref(tv).as_str_ptr()?
            } else {
                partial_name(e, ptr::from_ref(partial?).cast_mut()).cast_const()
            };
            if p.is_null() {
                return None;
            }
            let bytes = CStr::from_ptr(p.cast()).to_bytes();
            (!bytes.is_empty()).then_some(bytes)
        };
        if name_bytes(a_ref, a_partial) != name_bytes(b_ref, b_partial) {
            return false;
        }
        let da = a_partial.map_or(ptr::null_mut(), |p| p.dict);
        let db = b_partial.map_or(ptr::null_mut(), |p| p.dict);
        if da.is_null() || db.is_null() {
            if da != db {
                return false;
            }
        } else if !dict_equal(da, db, ic) {
            return false;
        }
        let na = a_partial.map_or(0, |p| p.argc);
        let nb = b_partial.map_or(0, |p| p.argc);
        if na != nb {
            return false;
        }
        let args_slice = |partial: Option<&Partial>| -> &[Value] {
            match partial {
                Some(p) if p.argc > 0 && !p.argv.is_null() => {
                    core::slice::from_raw_parts(p.argv, p.argc as usize)
                }
                _ => &[],
            }
        };
        args_slice(a_partial)
            .iter()
            .zip(args_slice(b_partial).iter())
            .all(|(va, vb)| safe_tv::values_equal(va, vb, ic))
    }
});
#[inline]
fn pattern_match_cstr(pattern: &CStr, text: &CStr, ic: bool) -> bool {
    CompiledRegex::compile(pattern, ic).is_some_and(|mut reg| reg.exec_at(text, 0, 0).is_some())
}

evaluation!(pattern_match, reovim_pattern_match, (_e, pattern: *const u8, text: *const u8, ic: bool) -> i32, {
    // SAFETY: `pattern` and `text` are valid NUL-terminated C strings per the caller contract.
    let (pat, txt) = unsafe { (CStr::from_ptr(pattern.cast()), CStr::from_ptr(text.cast())) };
    i32::from(pattern_match_cstr(pat, txt, ic))
});

#[inline]
fn lookup(table: &HashTable, key: &[u8]) -> *mut HashItem {
    // SAFETY: `table` is a valid `HashTable` and `key` is a readable byte slice of `key.len()` bytes.
    unsafe {
        crate::hashtab::reovim_hash_find_len(
            table.array,
            table.mask,
            key.as_ptr(),
            key.len(),
            crate::value::host::removed(),
        )
    }
}
#[inline]
fn is_empty_slot(item: &HashItem) -> bool {
    item.key.is_null() || item.key == crate::value::host::removed()
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum VarScope {
    Buffer,
    Window,
    Tab,
    Args,
    Local,
    Global,
    Vim,
    Script,
}

impl VarScope {
    #[inline]
    const fn from_byte(b: u8) -> Option<Self> {
        match b {
            b'b' => Some(Self::Buffer),
            b'w' => Some(Self::Window),
            b't' => Some(Self::Tab),
            b'a' => Some(Self::Args),
            b'l' => Some(Self::Local),
            b'g' => Some(Self::Global),
            b'v' => Some(Self::Vim),
            b's' => Some(Self::Script),
            _ => None,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum VarNameParse<'a> {
    Bare(&'a [u8]),
    Scoped {
        scope: Option<VarScope>,
        varname_offset: usize,
        invalid_suffix: bool,
    },
}

fn parse_var_name(bytes: &[u8]) -> Option<VarNameParse<'_>> {
    let &first = bytes.first()?;
    if bytes.len() == 1 || bytes[1] != b':' {
        if matches!(first, b':' | b'#') {
            return None;
        }
        Some(VarNameParse::Bare(bytes))
    } else {
        let scope = VarScope::from_byte(first);
        let suffix = &bytes[2..];
        let invalid_suffix =
            scope != Some(VarScope::Global) && suffix.iter().any(|&c| matches!(c, b':' | b'#'));
        Some(VarNameParse::Scoped {
            scope,
            varname_offset: 2,
            invalid_suffix,
        })
    }
}

evaluation!(find_var_ht_dict, reovim_find_var_ht_dict, (e, name: *const u8, len: usize, varname: *mut *const u8, dict: *mut *mut Dict) -> *mut HashTable, {
    // SAFETY: scope resolution borrows current C dictionaries; script setup may update the current SID.
    unsafe {
        *dict = ptr::null_mut();
        if len == 0 {
            return ptr::null_mut();
        }
        let bytes = core::slice::from_raw_parts(name, len);
        match parse_var_name(bytes) {
            None => return ptr::null_mut(),
            Some(VarNameParse::Bare(bare)) => {
                *varname = name;
                let item = lookup(&*eval_host::compat_table(), bare);
                if !is_empty_slot(&*item) {
                    return eval_host::compat_table();
                }
                *dict = eval_host::scope_dict(i32::from(b'l'));
                if (*dict).is_null() {
                    *dict = eval_host::global_dict();
                }
            }
            Some(VarNameParse::Scoped {
                scope,
                varname_offset,
                invalid_suffix,
            }) => {
                *varname = name.add(varname_offset);
                if invalid_suffix {
                    return ptr::null_mut();
                }
                match scope {
                    Some(VarScope::Global) => *dict = eval_host::global_dict(),
                    Some(
                        VarScope::Buffer
                        | VarScope::Window
                        | VarScope::Tab
                        | VarScope::Args
                        | VarScope::Local,
                    ) => {
                        *dict = eval_host::scope_dict(i32::from(*name));
                    }
                    Some(VarScope::Vim) => *dict = eval_host::vim_dict(),
                    Some(VarScope::Script) => {
                        let sid = *eval_host::script_id();
                        if (sid > 0
                            || sid == crate::value::expression::evaluator::vars::retired::SID_STR
                            || sid == crate::value::expression::evaluator::vars::retired::SID_LUA)
                            && sid <= *eval_host::script_count()
                        {
                            crate::value::expression::evaluator::vars::retired::reovim_evaluator_resolve_context();
                            if *eval_host::script_id()
                                == crate::value::expression::evaluator::vars::retired::SID_STR
                                || *eval_host::script_id()
                                    == crate::value::expression::evaluator::vars::retired::SID_LUA
                            {
                                crate::value::expression::evaluator::vars::retired::reovim_evaluator_new_script(eval_host::script_id());
                            }
                            *dict = crate::value::expression::evaluator::vars::retired::reovim_evaluator_script_dict(*eval_host::script_id());
                        }
                    }
                    None => {}
                }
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
            return match VarScope::from_byte(scope as u8) {
                Some(VarScope::Buffer) => {
                    crate::value::window::host::curbuf_live().map_or(ptr::null_mut(), |b| {
                        b.field_ptr(reovim_state::typed_refs::buf::SCOPE_VARIABLE)
                            .cast::<DictItem>()
                    })
                }
                Some(VarScope::Window) => {
                    crate::value::window::host::curwin_live().map_or(ptr::null_mut(), |w| {
                        w.field_ptr(reovim_state::typed_refs::win::WINVAR)
                            .cast::<DictItem>()
                    })
                }
                Some(VarScope::Tab) => {
                    crate::value::window::host::curtab_live().map_or(ptr::null_mut(), |t| {
                        t.field_ptr(reovim_state::typed_refs::tab::WINVAR)
                            .cast::<DictItem>()
                    })
                }
                Some(VarScope::Global) => vars::retired::var_runtime_host::global_scope(),
                Some(VarScope::Vim) => vars::retired::var_runtime_host::vim_scope(),
                Some(VarScope::Args) => userfunc::reovim_user_get_funccal_args_var(),
                Some(VarScope::Local) => userfunc::reovim_user_get_funccal_local_var(),
                Some(VarScope::Script) => {
                    vars::retired::reovim_evaluator_script_dict(*eval_host::script_id())
                        .byte_sub(offset_of!(vars::ScriptVars, dict))
                        .byte_add(offset_of!(vars::ScriptVars, item))
                        .cast::<DictItem>()
                }
                None => ptr::null_mut(),
            };
        }
        let key_bytes = core::slice::from_raw_parts(name, len);
        let mut item = lookup(&*table, key_bytes);
        if is_empty_slot(&*item) {
            if table == ptr::addr_of_mut!((*eval_host::global_dict()).table) && no_autoload == 0 {
                if !crate::runtime::retired::c_script_autoload(name, len, false)
                    || safe_tv::is_aborting()
                {
                    return ptr::null_mut();
                }
                item = lookup(&*table, key_bytes);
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
            safe_tv::copy_temporary(&(*item).value, &mut *ret);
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
enum VarErrName<'a> {
    Bytes(&'a [u8]),
    CStr(&'a CStr),
    Translate(&'a CStr),
}

#[inline]
fn variable_error(message: &CStr, name: VarErrName<'_>) {
    // SAFETY: `message` and `name` pointers are valid NUL-terminated or length-bounded strings on the main thread.
    unsafe {
        let (ptr, len) = match name {
            VarErrName::Bytes(bytes) => (bytes.as_ptr(), bytes.len()),
            VarErrName::CStr(cstr) => (cstr.as_ptr().cast(), cstr.to_bytes().len()),
            VarErrName::Translate(label) => {
                let translated =
                    crate::value::typval_retired::reovim_value_translate(label.as_ptr().cast());
                (translated, garray::string_len(translated))
            }
        };
        crate::value::expression::evaluator::retired::hosts::reovim_expression_prefix_error(
            message.as_ptr().cast(),
            len as i32,
            ptr,
        );
    }
}

#[inline]
unsafe fn variable_error_raw(message: *const u8, name: *const u8, len: usize) {
    // SAFETY: caller guarantees `message` is a valid CStr and `name`/`len` follow `TV_TRANSLATE`/`TV_CSTRING` or byte-len contract.
    unsafe {
        let msg = CStr::from_ptr(message.cast());
        let var_name = if len == crate::value::TV_TRANSLATE {
            VarErrName::Translate(CStr::from_ptr(name.cast()))
        } else if len == crate::value::TV_CSTRING {
            VarErrName::CStr(CStr::from_ptr(name.cast()))
        } else {
            VarErrName::Bytes(if len == 0 {
                &[]
            } else {
                core::slice::from_raw_parts(name, len)
            })
        };
        variable_error(msg, var_name);
    }
}

evaluation!(var_check_fixed, reovim_var_check_fixed, (e, flags: i32, name: *const u8, len: usize) -> bool, {
    // SAFETY: fixed flag precedes all name conversion and error formatting.
    unsafe {
        if flags & 4 == 0 {
            false
        } else {
            variable_error_raw(eval_host::fixed_var(), name, len);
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
        variable_error_raw(message, name, len);
        true
    }
});
evaluation!(var_check_lock, reovim_var_check_lock, (e, flags: i32, name: *const u8, len: usize) -> bool, {
    // SAFETY: lock flag alone controls the diagnostic.
    unsafe {
        if flags & 8 == 0 {
            false
        } else {
            variable_error_raw(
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
                        TypvalMut::from_mut(&mut (*item).value).clear();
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
unsafe fn tv_list_unlet_range(
    _e: &EvaluatorFrame,
    list: *mut List,
    begin: *mut ListItem,
    index: i32,
    has_end: bool,
    end: i32,
) {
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
}
evaluation!(set_vim_var_string, reovim_set_vim_var_string, (_e, index: i32, string: *const u8, len: isize) -> (), {
    // SAFETY: old ownership clears before duplication; explicit length matches xstrndup's NUL bound.
    unsafe {
        let tv = &mut (*eval_host::variable_slot(index)).value;
        TypvalMut::from_mut(tv).clear();
        tv.kind = STRING;
        tv.data.string = if string.is_null() {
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
evaluation!(set_vim_var_list, reovim_set_vim_var_list, (_e, index: i32, list: *mut List) -> (), {
    // SAFETY: references are changed in C order, including self-assignment behavior.
    unsafe {
        let tv = &mut (*eval_host::variable_slot(index)).value;
        TypvalMut::from_mut(tv).clear();
        tv.kind = LIST;
        tv.data.list = list;
        if !list.is_null() {
            (*list).refs += 1;
        }
    }
});
evaluation!(set_vim_var_dict, reovim_set_vim_var_dict, (_e, index: i32, dict: *mut Dict) -> (), {
    // SAFETY: retained dictionary keys become readonly after installing the value.
    unsafe {
        let tv = &mut (*eval_host::variable_slot(index)).value;
        TypvalMut::from_mut(tv).clear();
        tv.kind = DICT;
        tv.data.dict = dict;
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
        let key = CStr::from_ptr(ptr::addr_of!((*item).key).cast());
        let slot = lookup(&*table, key.to_bytes());
        if is_empty_slot(&*slot) {
            safe_tv::emit_internal_error(c"restore_vimvar()");
        } else {
            crate::foundations::hashtab_retired::entry_hash_remove(table, slot);
        }
    }
});
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum VVarSideEffect {
    SearchForward(i32),
    HlSearch { no_hlsearch: bool },
    None,
}

#[inline]
fn classify_vvar_side_effect(name: &[u8], number: i64) -> VVarSideEffect {
    match name {
        b"searchforward" => VVarSideEffect::SearchForward(if number != 0 { 47 } else { 63 }),
        b"hlsearch" => VVarSideEffect::HlSearch {
            no_hlsearch: number == 0,
        },
        _ => VVarSideEffect::None,
    }
}

evaluation!(before_set_vvar, reovim_before_set_vvar, (e, name: *const u8, item: *mut DictItem, tv: *mut Value, copy: bool, watched: bool, type_error: *mut bool) -> bool, {
    // SAFETY: callback notifications retain old values; diagnostics may reentrantly replace v:errmsg.
    unsafe {
        let target = ptr::addr_of_mut!((*item).value);
        if matches!((*target).kind, STRING | NUMBER) {
            let mut old = empty_value();
            if watched {
                safe_tv::copy_temporary(&*target, &mut old);
            }
            if (*target).kind == STRING {
                crate::allocation::xfree((*target).data.string.cast());
                (*target).data.string = ptr::null_mut();
                if copy || (*tv).kind != STRING {
                    let mut buf = [0u8; 65];
                    let s = safe_tv::get_string_buf(&*tv, &mut buf).unwrap_or(c"");
                    if (*target).data.string.is_null() {
                        (*target).data.string = duplicate_bytes(s.to_bytes());
                    }
                } else {
                    (*target).data.string = (*tv).data.string;
                    (*tv).data.string = ptr::null_mut();
                }
            } else {
                let num = safe_tv::get_number(&*tv);
                (*target).data.number = num;
                let bytes = CStr::from_ptr(name.cast()).to_bytes();
                match classify_vvar_side_effect(bytes, num) {
                    VVarSideEffect::SearchForward(dir) => {
                        crate::value::expression::evaluator::vars::retired::reovim_evaluator_search_direction(dir);
                    }
                    VVarSideEffect::HlSearch { no_hlsearch } => {
                        reovim_base::editor_globals::set_no_hlsearch(no_hlsearch);
                        crate::value::expression::evaluator::vars::retired::reovim_evaluator_redraw_some();
                    }
                    VVarSideEffect::None => {}
                }
            }
            if watched {
                tv_dict_watcher_notify(&e.expression, eval_host::vim_dict(), name, target, &mut old);
                TypvalMut::from_mut(&mut old).clear();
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
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct NameEndSpan {
    end: usize,
    expr_start: Option<usize>,
    expr_end: Option<usize>,
}

fn find_name_end_bytes(bytes_with_nul: &[u8], flags: i32) -> NameEndSpan {
    let mut span = NameEndSpan {
        end: 0,
        expr_start: None,
        expr_end: None,
    };
    let first = bytes_with_nul.first().copied().unwrap_or(0);
    if flags & 2 != 0 && !is_name_start_char(i32::from(first as i8)) && first != b'{' {
        return span;
    }
    let mut magic = 0i32;
    let mut bracket = 0i32;
    let mut pos = 0usize;
    while let Some(&b) = bytes_with_nul.get(pos) {
        if b == 0 {
            break;
        }
        let next = bytes_with_nul.get(pos + 1).copied().unwrap_or(0);
        let keep_going = is_name_char(i32::from(b as i8))
            || b == b'{'
            || (flags & 1 != 0
                && (b == b'[' || (b == b'.' && is_dict_char(i32::from(next as i8)))))
            || magic != 0
            || bracket != 0;
        if !keep_going {
            break;
        }
        if b == b'\'' {
            pos += 1;
            while pos < bytes_with_nul.len() && !matches!(bytes_with_nul[pos], 0 | b'\'') {
                pos += cluster_len_cstr(&bytes_with_nul[pos..]);
            }
            if bytes_with_nul.get(pos).copied().unwrap_or(0) == 0 {
                break;
            }
        } else if b == b'"' {
            pos += 1;
            while pos < bytes_with_nul.len() && !matches!(bytes_with_nul[pos], 0 | b'"') {
                if bytes_with_nul[pos] == b'\\'
                    && bytes_with_nul.get(pos + 1).copied().unwrap_or(0) != 0
                {
                    pos += 1;
                }
                pos += cluster_len_cstr(&bytes_with_nul[pos..]);
            }
            if bytes_with_nul.get(pos).copied().unwrap_or(0) == 0 {
                break;
            }
        } else if bracket == 0
            && magic == 0
            && b == b':'
            && ((pos > 1 && bytes_with_nul[pos - 1] != b'}')
                || (pos == 1 && !b"abglstvw".contains(&bytes_with_nul[0])))
        {
            break;
        }
        let cur = bytes_with_nul[pos];
        if magic == 0 {
            if cur == b'[' {
                bracket = bracket.wrapping_add(1);
            } else if cur == b']' {
                bracket = bracket.wrapping_sub(1);
            }
        }
        if bracket == 0 {
            if cur == b'{' {
                magic = magic.wrapping_add(1);
                if span.expr_start.is_none() {
                    span.expr_start = Some(pos);
                }
            } else if cur == b'}' {
                magic = magic.wrapping_sub(1);
                if magic == 0 && span.expr_end.is_none() {
                    span.expr_end = Some(pos);
                }
            }
        }
        pos += cluster_len_cstr(&bytes_with_nul[pos..]);
    }
    span.end = pos;
    span
}

evaluation!(find_name_end, reovim_find_name_end, (_e, arg: *const u8, expr_start: *mut *const u8, expr_end: *mut *const u8, flags: i32) -> *const u8, {
    // SAFETY: `arg` is a valid NUL-terminated C string; optional output pointers are valid when non-null.
    unsafe {
        let span = find_name_end_bytes(CStr::from_ptr(arg.cast()).to_bytes_with_nul(), flags);
        if !expr_start.is_null() {
            *expr_start = span.expr_start.map_or(ptr::null(), |off| arg.add(off));
            *expr_end = span.expr_end.map_or(ptr::null(), |off| arg.add(off));
        }
        arg.add(span.end)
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
        let raw_bytes = core::ffi::CStr::from_ptr((*arg).cast()).to_bytes();
        if raw_bytes.starts_with(&[0x80, 253, 82]) {
            *arg = (*arg).add(3);
            return get_id_len(&e.expression, arg) + 3;
        }
        let mut len = parser::eval_fname_script_bytes(raw_bytes);
        if len > 0 {
            *arg = (*arg).add(len as usize);
        }
        let arg_bytes = &raw_bytes[len as usize..];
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

fn skip_var_one_bytes(bytes_with_nul: &[u8]) -> usize {
    let bytes = bytes_with_nul
        .split(|&b| b == 0)
        .next()
        .unwrap_or(bytes_with_nul);
    match classify_var_target_prefix(bytes) {
        VarTargetPrefix::Register(advance) => advance,
        VarTargetPrefix::NameScan(offset) => {
            offset + find_name_end_bytes(&bytes_with_nul[offset..], 3).end
        }
    }
}

#[derive(Debug, PartialEq, Eq)]
enum SkipVarListError {
    InvArg(usize),
    DoubleSemicolon,
}

fn skip_var_list_bytes(
    bytes_with_nul: &[u8],
    count: &mut i32,
    semicolon: &mut i32,
) -> Result<usize, SkipVarListError> {
    if bytes_with_nul.first().copied() != Some(b'[') {
        return Ok(skip_var_one_bytes(bytes_with_nul));
    }
    let mut pos = 0usize;
    loop {
        pos += 1;
        pos += skip_ascii_whitespace_bytes(&bytes_with_nul[pos..]);
        let offset = skip_var_one_bytes(&bytes_with_nul[pos..]);
        if offset == 0 {
            return Err(SkipVarListError::InvArg(pos));
        }
        *count = (*count).wrapping_add(1);
        pos += offset;
        pos += skip_ascii_whitespace_bytes(&bytes_with_nul[pos..]);
        match bytes_with_nul.get(pos).copied().unwrap_or(0) {
            b']' => return Ok(pos + 1),
            b';' => {
                if *semicolon == 1 {
                    return Err(SkipVarListError::DoubleSemicolon);
                }
                *semicolon = 1;
            }
            b',' => {}
            _ => return Err(SkipVarListError::InvArg(pos)),
        }
    }
}

evaluation!(skip_var_list, reovim_skip_var_list, (_e, arg: *const u8, count: *mut i32, semicolon: *mut i32, silent: bool) -> *const u8, {
    // SAFETY: `arg` is NUL-terminated and `count`/`semicolon` are valid writable out-pointers.
    unsafe {
        let bytes_with_nul = CStr::from_ptr(arg.cast()).to_bytes_with_nul();
        match skip_var_list_bytes(bytes_with_nul, &mut *count, &mut *semicolon) {
            Ok(offset) => arg.add(offset),
            Err(SkipVarListError::DoubleSemicolon) => {
                if !silent {
                    (crate::value::typval_retired::reovim_value_message)(eval_host::double_semicolon());
                }
                ptr::null()
            }
            Err(SkipVarListError::InvArg(err_off)) => {
                if !silent {
                    (crate::value::typval_retired::reovim_value_string_error)(
                        eval_host::invarg(),
                        arg.add(err_off),
                    );
                }
                ptr::null()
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
            safe_tv::emit_error(c"E921: Invalid callback argument");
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
                    name_len = parser::check_luafunc_name_bytes(&bytes[6..], false);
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
            len = parser::check_luafunc_name_bytes(&bytes[6..], false);
            if len == 0 {
                TypvalMut::from_mut(&mut *ret).clear();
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
            TypvalMut::from_mut(&mut *ret).clear();
        }
        result
    }
});
#[allow(clippy::too_many_arguments)]
unsafe fn call_func_rettv(
    e: &EvaluatorFrame,
    arg: *mut *mut u8,
    context: *mut EvalArg,
    ret: *mut Value,
    evaluate: bool,
    dict: *mut Dict,
    base: *mut Value,
    lua_name: *const u8,
) -> i32 {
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
                    safe_tv::emit_error(c"E1192: Empty function name");
                    TypvalMut::from_mut(&mut function).clear();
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
        let result = parser::get_func_tv(
            e,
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
            TypvalMut::from_mut(&mut function).clear();
        }
        result
    }
}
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
evaluation!(get_list_line, reovim_get_list_line, (_e, _character: i32, cookie: *mut c_void, _indent: i32, _concat: bool) -> *mut u8, {
    // SAFETY: advance the original list cookie even when checked conversion fails.
    unsafe {
        let cookie = cookie.cast::<ListLineCookie>();
        let item = (*cookie).item;
        if item.is_null() {
            return ptr::null_mut();
        }
        let mut buf = [0u8; 65];
        let s = safe_tv::get_string_buf(&(*item).value, &mut buf);
        (*cookie).item = (*item).next;
        s.map_or(ptr::null_mut(), |c| duplicate_bytes(c.to_bytes()))
    }
});
#[inline]
fn escape_mask_bytes(esc: &[u8]) -> [u64; 4] {
    let mut mask = [0u64; 4];
    for i in 0..esc.len() {
        let b = esc[i];
        let c = if b < 128 {
            Some(b)
        } else if matches!(b, 0xc2 | 0xc3) && i + 1 < esc.len() && esc[i + 1] & 0xc0 == 0x80 {
            Some(((b & 3) << 6) | (esc[i + 1] & 63))
        } else {
            None
        };
        if let Some(c) = c {
            mask[usize::from(c) >> 6] |= 1u64 << (c & 63);
        }
    }
    mask
}

#[inline]
const fn mask_contains(mask: &[u64; 4], b: u8) -> bool {
    mask[(b as usize) >> 6] & (1u64 << (b & 63)) != 0
}

#[inline]
fn cluster_len_bytes(bytes: &[u8], arabic: bool) -> usize {
    reovim_base::grapheme::cluster_len_slice::<true>(bytes, arabic, |a, b, state| {
        reovim_base::utf8proc::grapheme_break_stateful(a, b, Some(state))
    })
    .max(1)
}

fn escape_bytes_with(src: &[u8], escapes: &[u8], arabic: bool) -> Vec<u8> {
    let mask = escape_mask_bytes(escapes);
    if mask == [0; 4] {
        return src.to_vec();
    }
    let mut out = Vec::with_capacity(src.len());
    if mask[2] | mask[3] == 0 {
        let mut run = 0usize;
        for pos in 0..src.len() {
            let b = src[pos];
            let selected = b < 128
                && mask_contains(&mask, b)
                && (src.get(pos + 1).copied().unwrap_or(0) < 128
                    || cluster_len_bytes(&src[pos..], arabic) == 1);
            if selected {
                out.extend_from_slice(&src[run..pos]);
                out.push(b'\\');
                run = pos;
            }
        }
        out.extend_from_slice(&src[run..]);
        return out;
    }
    let mut pos = 0usize;
    while pos < src.len() {
        let n = cluster_len_bytes(&src[pos..], arabic);
        if n == 1 && mask_contains(&mask, src[pos]) {
            out.push(b'\\');
        }
        out.extend_from_slice(&src[pos..pos + n]);
        pos += n;
    }
    out
}

pub fn reovim_f_char2nr(args: &mut [Value], ret: &mut Value) {
    if let Some(arg1) = args.get(1)
        && arg1.kind != UNKNOWN
        && !safe_tv::check_num(arg1)
    {
        return;
    }
    let mut buf = [0u8; 65];
    let s = safe_tv::get_string_buf(&args[0], &mut buf).unwrap_or(c"");
    let ch = crate::utf8::decode_with_length_slice(s.to_bytes()).1;
    safe_tv::set_number(ret, i64::from(ch));
}

pub(crate) fn reovim_f_escape(args: &mut [Value], ret: &mut Value) {
    let mut first = [0u8; 65];
    let mut second = [0u8; 65];
    let s = args
        .first()
        .and_then(|v| safe_tv::get_string_buf(v, &mut first))
        .unwrap_or(c"");
    let escapes = args
        .get(1)
        .and_then(|v| safe_tv::get_string_buf(v, &mut second))
        .unwrap_or(c"");
    let out = escape_bytes_with(
        s.to_bytes(),
        escapes.to_bytes(),
        crate::value::mbyte::arabic_shaping(),
    );
    ValueMut::from_value(ret).set_bytes(&out);
}

pub(crate) fn reovim_f_eval(args: &mut [Value], ret: &mut Value) {
    let frame = EvaluatorFrame::new();
    let mut buf = [0u8; 65];
    let s = args
        .first()
        .and_then(|v| safe_tv::get_string_buf(v, &mut buf));
    // SAFETY: `s` is a valid NUL-terminated CStr; `eval1` parses/evaluates within it and `ret` is writable.
    unsafe {
        let mut p = match s {
            Some(cstr) => whitespace(cstr.as_ptr().cast::<u8>().cast_mut()),
            None => ptr::null_mut(),
        };
        let start = p;
        if s.is_none() || eval1(&frame, &mut p, ret, eval_host::evaluate_context()) == 0 {
            if !start.is_null() && !safe_tv::is_aborting() {
                (crate::value::typval_retired::reovim_value_string_error)(
                    eval_host::invexpr(),
                    start,
                );
            }
            *eval_host::need_clear_eos() = false;
            ValueMut::from_value(ret).set_number(0);
        } else if *p != 0 {
            (crate::value::typval_retired::reovim_value_string_error)(eval_host::trailing_arg(), p);
        }
    }
}

pub(crate) fn reovim_f_printf(args: &mut [Value], ret: &mut Value) {
    ValueMut::from_value(ret).set_empty_string();
    let mut buf = [0u8; 65];
    let fmt = args
        .first()
        .and_then(|v| safe_tv::get_string_buf(v, &mut buf))
        .unwrap_or(c"");
    let mut tvs = [empty_value(); 21];
    let rest = args.get(1..).unwrap_or(&[]);
    let n = rest.len().min(20);
    tvs[..n].copy_from_slice(&rest[..n]);
    let frame = EvaluatorFrame::new();
    // SAFETY: `fmt` is NUL-terminated and `tvs` is `UNKNOWN`-terminated; two formatting passes preserve `did_emsg`.
    unsafe {
        let saved = frame.expression.with_did_emsg(|d| {
            let prev = *d;
            *d = 0;
            prev
        });
        let len = crate::format::output::reovim_vsnprintf_typval(
            ptr::null_mut(),
            0,
            fmt.as_ptr().cast(),
            ptr::null_mut(),
            tvs.as_mut_ptr(),
        );
        if frame.expression.with_did_emsg(|d| *d == 0) {
            let out =
                crate::value::expression::evaluator::retired::hosts::xmalloc(len as usize + 1);
            ValueMut::from_value(ret).set_owned_string(out);
            crate::format::output::reovim_vsnprintf_typval(
                out,
                len as usize + 1,
                fmt.as_ptr().cast(),
                ptr::null_mut(),
                tvs.as_mut_ptr(),
            );
        }
        frame.expression.with_did_emsg(|d| *d |= saved);
    }
}
pub fn reovim_f_str2float(args: &mut [Value], ret: &mut Value) {
    use super::safe_tv;
    let mut buf = [0u8; 65];
    let s = safe_tv::get_string_buf(&args[0], &mut buf).unwrap_or(c"");
    let (negative, offset) = str2float_prefix(s.to_bytes());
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
            ValueMut::from_value(ret).set_owned_string(eval_host::submatch_string(index));
        } else {
            ret.kind = LIST;
            ret.data.list = eval_host::submatch_list(index);
        }
    }
}

pub(crate) fn reovim_f_substitute(args: &mut [Value], ret: &mut Value) {
    let mut textbuf = [0u8; 65];
    let mut patbuf = [0u8; 65];
    let mut subbuf = [0u8; 65];
    let mut flagbuf = [0u8; 65];
    let (head, tail) = args.split_at_mut(args.len().min(2));
    let (sub_slice, flag_slice) = tail.split_at_mut(tail.len().min(1));
    let text = head
        .first()
        .and_then(|v| safe_tv::get_string_buf(v, &mut textbuf));
    let pat = head
        .get(1)
        .and_then(|v| safe_tv::get_string_buf(v, &mut patbuf));
    let flags = flag_slice
        .first()
        .and_then(|v| safe_tv::get_string_buf(v, &mut flagbuf));
    let function = sub_slice
        .first()
        .is_some_and(|v| matches!(v.kind, FUNC | PARTIAL));
    let out = if let (Some(text), Some(pat), Some(flags)) = (text, pat, flags) {
        let (sub_ptr, expr_ptr) = if function {
            (ptr::null(), &mut sub_slice[0] as *mut Value)
        } else if let Some(sub) = sub_slice
            .first()
            .and_then(|v| safe_tv::get_string_buf(v, &mut subbuf))
        {
            (sub.as_ptr().cast::<u8>(), ptr::null_mut())
        } else {
            (ptr::null(), ptr::null_mut())
        };
        if function || !sub_ptr.is_null() {
            let frame = EvaluatorFrame::new();
            // SAFETY: `text`, `pat`, `flags`, and `sub_ptr` (or `expr_ptr`) stay live for `do_string_sub`.
            unsafe {
                parser::do_string_sub(
                    &frame,
                    text.as_ptr().cast::<u8>().cast_mut(),
                    text.to_bytes().len(),
                    pat.as_ptr().cast::<u8>().cast_mut(),
                    sub_ptr.cast_mut(),
                    expr_ptr,
                    flags.as_ptr().cast::<u8>().cast_mut(),
                    ptr::null_mut(),
                )
            }
        } else {
            ptr::null_mut()
        }
    } else {
        ptr::null_mut()
    };
    ValueMut::from_value(ret).set_owned_string(out);
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum ExistsTarget<'a> {
    Env { full: &'a CStr, name: &'a CStr },
    Option(&'a CStr),
    LuaFunc(&'a CStr),
    Func(&'a CStr),
    Command(&'a CStr),
    AutocmdEvent(&'a CStr),
    Autocmd(&'a CStr),
    Var(&'a CStr),
}

fn classify_exists_target(cstr: &CStr) -> ExistsTarget<'_> {
    let bytes_with_nul = cstr.to_bytes_with_nul();
    let slice_from =
        |offset: usize| CStr::from_bytes_with_nul(&bytes_with_nul[offset..]).unwrap_or(c"");
    let bytes = cstr.to_bytes();
    match bytes.first().copied() {
        Some(b'$') => ExistsTarget::Env {
            full: cstr,
            name: slice_from(1),
        },
        Some(b'&' | b'+') => ExistsTarget::Option(cstr),
        Some(b'*') => {
            if bytes.starts_with(b"*v:lua.") {
                ExistsTarget::LuaFunc(slice_from(7))
            } else {
                ExistsTarget::Func(slice_from(1))
            }
        }
        Some(b':') => ExistsTarget::Command(slice_from(1)),
        Some(b'#') => {
            if bytes.get(1) == Some(&b'#') {
                ExistsTarget::AutocmdEvent(slice_from(2))
            } else {
                ExistsTarget::Autocmd(slice_from(1))
            }
        }
        _ => ExistsTarget::Var(cstr),
    }
}

pub(crate) fn reovim_f_exists(args: &mut [Value], ret: &mut Value) {
    let mut buf = [0u8; 65];
    let cstr = args
        .first()
        .and_then(|v| safe_tv::get_string_buf(v, &mut buf))
        .unwrap_or(c"");
    let target = classify_exists_target(cstr);
    let frame = EvaluatorFrame::new();
    // SAFETY: `target` holds valid NUL-terminated `&CStr` slices derived from `cstr`.
    let n = unsafe {
        match target {
            ExistsTarget::Env { full, name } => {
                if eval_host::environment_exists(name.as_ptr().cast(), false) {
                    1
                } else {
                    let expanded =
                        crate::value::expression::evaluator::vars::retired::reovim_evaluator_expand_env(
                            full.as_ptr().cast(),
                        );
                    let exists = !expanded.is_null() && *expanded != b'$';
                    crate::allocation::xfree(expanded.cast());
                    i32::from(exists)
                }
            }
            ExistsTarget::Option(opt) => {
                let mut cursor = opt.as_ptr().cast::<u8>();
                let result = parser::eval_option(&frame, &mut cursor, ptr::null_mut(), true);
                i32::from(result != 0 && *whitespace(cursor.cast_mut()) == 0)
            }
            ExistsTarget::LuaFunc(name) => i32::from(
                crate::value::expression::evaluator::vars::retired::reovim_evaluator_lua_exists(
                    name.as_ptr().cast(),
                ),
            ),
            ExistsTarget::Func(name) => {
                i32::from(eval_host::function_exists(name.as_ptr().cast(), false))
            }
            ExistsTarget::Command(cmd) => {
                crate::value::expression::evaluator::vars::retired::reovim_evaluator_command_exists(
                    cmd.as_ptr().cast(),
                )
            }
            ExistsTarget::AutocmdEvent(ev) => i32::from(
                crate::autocmd::retired::autocmd_supported(ev.as_ptr().cast()),
            ),
            ExistsTarget::Autocmd(pat) => {
                i32::from(crate::autocmd::retired::au_exists(pat.as_ptr().cast()))
            }
            ExistsTarget::Var(var) => i32::from(parser::var_exists(&frame, var.as_ptr().cast())),
        }
    };
    ValueMut::from_value(ret).set_number(i64::from(n));
}

pub(crate) fn reovim_f_dictwatcheradd(args: &mut [Value], _ret: &mut Value) {
    if safe_tv::is_secure() {
        return;
    }
    if args[0].kind != DICT {
        safe_tv::emit_string_error(c"E475: Invalid argument: %s", c"dict");
        return;
    }
    let frame = EvaluatorFrame::new();
    let Some(dict) = TypvalRef::from_ref(&args[0]).as_dict_ptr() else {
        variable_error(
            c"E46: Cannot change read-only variable \"%.*s\"",
            VarErrName::Translate(c"dictwatcheradd() argument"),
        );
        return;
    };
    if !matches!(args[1].kind, STRING | NUMBER) {
        safe_tv::emit_string_error(c"E475: Invalid argument: %s", c"key");
        return;
    }
    let mut buf = [0u8; 65];
    let Some(key) = safe_tv::get_string_buf(&args[1], &mut buf) else {
        return;
    };
    let mut callback = empty_callback();
    // SAFETY: `dict` is a non-null live `Dict`, `key` is NUL-terminated, and `&args[2]` is live.
    unsafe {
        if !callback_from_typval(&frame, &mut callback, &args[2]) {
            safe_tv::emit_string_error(c"E475: Invalid argument: %s", c"funcref");
            return;
        }
        tv_dict_watcher_add(
            &frame.expression,
            dict,
            key.as_ptr().cast(),
            key.to_bytes().len(),
            &callback,
        );
    }
}

pub(crate) fn reovim_f_dictwatcherdel(args: &mut [Value], _ret: &mut Value) {
    if safe_tv::is_secure() {
        return;
    }
    if args[0].kind != DICT {
        safe_tv::emit_string_error(c"E475: Invalid argument: %s", c"dict");
        return;
    }
    if !matches!(args[2].kind, FUNC | STRING) {
        safe_tv::emit_string_error(c"E475: Invalid argument: %s", c"funcref");
        return;
    }
    let mut buf = [0u8; 65];
    let Some(key) = safe_tv::get_string_buf(&args[1], &mut buf) else {
        return;
    };
    let frame = EvaluatorFrame::new();
    let mut callback = empty_callback();
    // SAFETY: `args[0]` was validated as `DICT`, `key` is NUL-terminated, and `callback` is freed.
    let removed = unsafe {
        if !callback_from_typval(&frame, &mut callback, &args[2]) {
            return;
        }
        let ok = tv_dict_watcher_remove(
            &frame.expression,
            TypvalRef::from_ref(&args[0])
                .as_dict_ptr()
                .unwrap_or(ptr::null_mut()),
            key.as_ptr().cast(),
            key.to_bytes().len(),
            &callback,
        );
        callback_free(&frame.expression, &mut callback);
        ok
    };
    if !removed {
        safe_tv::emit_error(c"Couldn't find a watcher matching key and callback");
    }
}

pub(crate) fn reovim_f_call(args: &mut [Value], ret: &mut Value) {
    if !check_list_arg(args, 1) || TypvalRef::from_ref(&args[1]).as_list_ptr().is_none() {
        return;
    }
    let frame = EvaluatorFrame::new();
    let mut buf = [0u8; 65];
    let mut owned = false;
    let mut partial = ptr::null_mut();
    // SAFETY: `args[0]` union/C lookup and translated name ownership are released before return.
    unsafe {
        let mut name = match args[0].kind {
            FUNC => args[0].data.string,
            PARTIAL => {
                partial = args[0].data.pointer.cast::<Partial>();
                partial_name(&frame, partial)
            }
            _ => {
                if crate::value::expression::evaluator::vars::retired::reovim_evaluator_lua_table(
                    &args[0],
                ) {
                    owned = true;
                    crate::value::expression::evaluator::vars::retired::reovim_evaluator_lua_register_table(&args[0])
                } else {
                    safe_tv::get_string_buf(&args[0], &mut buf)
                        .unwrap_or(c"")
                        .as_ptr()
                        .cast::<u8>()
                        .cast_mut()
                }
            }
        };
        if name.is_null() || *name == 0 {
            return;
        }
        let mut free = ptr::null_mut();
        if args[0].kind == STRING {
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
        let mut call_dict = ptr::null_mut();
        let valid = if let Some(d_arg) = args.get(2).filter(|v| v.kind != UNKNOWN) {
            if safe_tv::check_dict_arg(args, 2) {
                call_dict = TypvalRef::from_ref(d_arg)
                    .as_dict_ptr()
                    .unwrap_or(ptr::null_mut());
                true
            } else {
                false
            }
        } else {
            true
        };
        if valid {
            parser::func_call(&frame, name, &args[1], partial, call_dict, ret);
        }
        if owned {
            (crate::value::typval_retired::reovim_value_func_unref)(name);
        }
        crate::allocation::xfree(free.cast());
    }
}

pub(crate) fn reovim_f_luaeval(args: &mut [Value], ret: &mut Value) {
    let mut buf = [0u8; 65];
    let (arg0_slice, rest_args) = args.split_at_mut(args.len().min(1));
    let Some(text) = arg0_slice
        .first()
        .and_then(|v| safe_tv::get_string_buf(v, &mut buf))
    else {
        return;
    };
    let mut fallback = empty_value();
    let arg_val = rest_args.first_mut().unwrap_or(&mut fallback);
    // SAFETY: `text` is a valid CStr with exact byte length; `arg_val` and `ret` are live mutable `Value`s.
    unsafe {
        crate::value::expression::evaluator::vars::retired::reovim_evaluator_lua_eval(
            text.as_ptr().cast(),
            text.to_bytes().len(),
            arg_val,
            ret,
        );
    }
}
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
fn list2fpos_val(
    arg: &Value,
    position: &mut Position,
    number: Option<&mut i32>,
    wanted: Option<&mut i32>,
    curbuf_nr: i32,
    resolve_charcol: Option<&dyn Fn(i32, i32, i32) -> Option<i32>>,
) -> bool {
    let Some(list) = as_list_ref(arg) else {
        return false;
    };
    let has_buffer = number.is_some();
    let (min_len, max_len) = if has_buffer { (3, 5) } else { (2, 4) };
    if list.len() < min_len || list.len() > max_len {
        return false;
    }
    let mut iter = list.iter();
    let mut next_nr = || {
        iter.next()
            .map_or(-1, |v| safe_tv::get_number(v.as_raw()) as i32)
    };
    let mut buf_nr = curbuf_nr;
    if let Some(num_out) = number {
        let mut n = next_nr();
        if n < 0 {
            return false;
        }
        if n == 0 {
            n = curbuf_nr;
        }
        *num_out = n;
        buf_nr = n;
    }
    let line = next_nr();
    if line < 0 {
        return false;
    }
    position.line = line;
    let mut column = next_nr();
    if column < 0 {
        return false;
    }
    if let Some(resolve) = resolve_charcol {
        let Some(byte_col) = resolve(buf_nr, line, column) else {
            return false;
        };
        column = byte_col;
    }
    position.column = column;
    position.added = next_nr().max(0);
    if let Some(wanted_out) = wanted {
        *wanted_out = next_nr();
    }
    true
}

evaluation!(list2fpos, reovim_list2fpos, (_e, arg: *mut Value, position: *mut Position, number: *mut i32, wanted: *mut i32, charcol: bool) -> i32, {
    // SAFETY: `arg`, `position`, and optional `number`/`wanted` pointers satisfy the C contract.
    unsafe {
        let curbuf_nr = crate::value::window::host::curbuf_live().map_or(0, |b| b.number());
        let resolve = |buf_nr: i32, line: i32, column: i32| -> Option<i32> {
            let buffer = eval_host::find_buffer(buf_nr);
            let buf_ref = reovim_state::typed_refs::BufferRef::from_raw(buffer)?;
            if buf_ref.read(reovim_state::typed_refs::buf::MEMFILE).is_null() {
                return None;
            }
            let target_line = if line == 0 {
                eval_host::cursor_line()
            } else {
                line
            };
            Some(parser::reovim_buf_charidx_to_byteidx(buffer, target_line, column).wrapping_add(1))
        };
        i32::from(list2fpos_val(
            &*arg,
            &mut *position,
            number.as_mut(),
            wanted.as_mut(),
            curbuf_nr,
            charcol.then_some(&resolve as &dyn Fn(i32, i32, i32) -> Option<i32>),
        ))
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
#[inline]
fn is_valid_rand_seed(arg: &Value) -> bool {
    safe_tv::list_ref(arg).is_some_and(|l| {
        if l.len != 4 {
            return false;
        }
        let mut count = 0usize;
        for v in safe_tv::ListIter::from_val(arg) {
            if v.kind != NUMBER {
                return false;
            }
            count += 1;
        }
        count == 4
    })
}

pub(crate) fn reovim_f_rand(args: &mut [Value], ret: &mut Value) {
    let seed_arg = args.first().filter(|v| v.kind != UNKNOWN);
    let result = match seed_arg {
        None => {
            // SAFETY: RNG state belongs to the single-threaded editor runtime.
            unsafe {
                let state = eval_host::random();
                if !(*state).initialized {
                    let mut seed = safe_tv::random_seed_u32();
                    for word in &mut (*state).words {
                        *word = super::splitmix32_step(&mut seed);
                    }
                    (*state).initialized = true;
                }
                super::xoshiro128starstar_step(&mut (*state).words)
            }
        }
        Some(arg) => {
            let stepped = if is_valid_rand_seed(arg) {
                let list = TypvalRef::from_ref(arg)
                    .as_list_ptr()
                    .unwrap_or(ptr::null_mut());
                // SAFETY: `is_valid_rand_seed` verified `list` is non-null with 4 `NUMBER` items; update them in place.
                unsafe {
                    let mut seed = [0u32; 4];
                    let mut slots = [ptr::null_mut::<Value>(); 4];
                    let mut item = first(list);
                    for i in 0..4 {
                        slots[i] = ptr::addr_of_mut!((*item).value);
                        seed[i] = safe_tv::get_number(&*slots[i]) as u32;
                        item = (*item).next;
                    }
                    let val = super::xoshiro128starstar_step(&mut seed);
                    for i in 0..4 {
                        safe_tv::set_number(&mut *slots[i], i64::from(seed[i]));
                    }
                    Some(val)
                }
            } else {
                None
            };
            match stepped {
                Some(val) => val,
                None => {
                    let mut buf = [0u8; 65];
                    safe_tv::emit_string_error(
                        c"E475: Invalid argument: %s",
                        safe_tv::get_string_buf(arg, &mut buf).unwrap_or(c""),
                    );
                    ValueMut::from_value(ret).set_number(-1);
                    return;
                }
            }
        }
    };
    ValueMut::from_value(ret).set_number(i64::from(result));
}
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
#[inline]
const fn coerce_optval_bool(n: i64) -> i32 {
    if n == 0 {
        0
    } else if n >= 1 {
        1
    } else {
        -1
    }
}

#[inline]
fn optval_bool_to_value(boolean: i32, numeric_bool: bool) -> Value {
    if numeric_bool {
        Value {
            kind: NUMBER,
            lock: 0,
            data: Payload {
                number: i64::from(boolean),
            },
        }
    } else if boolean != -1 {
        Value {
            kind: BOOL,
            lock: 0,
            data: Payload {
                small: i32::from(boolean == 1),
            },
        }
    } else {
        Value {
            kind: SPECIAL,
            lock: 0,
            data: Payload { number: 0 },
        }
    }
}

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
                let (v, err) = safe_tv::get_number_checked(&*tv);
                failed = err;
                v
            } else {
                let (v, err) = safe_tv::get_bool_checked(&*tv);
                failed = err;
                v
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
                        boolean: coerce_optval_bool(n),
                    },
                }
            };
        } else if string {
            if !matches!((*tv).kind, BOOL | SPECIAL) {
                let mut buf = [0u8; 65];
                let s = safe_tv::get_string_buf(&*tv, &mut buf);
                failed = s.is_none();
                let (data, len) = match s {
                    Some(c) => {
                        let bytes = c.to_bytes();
                        (duplicate_bytes(bytes), bytes.len())
                    }
                    None => (ptr::null_mut(), 0),
                };
                result = OptionValue {
                    kind: 2,
                    data: OptionData {
                        string: NativeString { data, len },
                    },
                };
            } else if !tty {
                failed = true;
                safe_tv::emit_error(c"E928: String required");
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
        match value.kind {
            -1 => Value {
                kind: SPECIAL,
                lock: 0,
                data: Payload { number: 0 },
            },
            0 => optval_bool_to_value(value.data.boolean, numeric_bool),
            1 => Value {
                kind: NUMBER,
                lock: 0,
                data: Payload {
                    number: value.data.number,
                },
            },
            2 => Value {
                kind: STRING,
                lock: 0,
                data: Payload {
                    string: value.data.string.data,
                },
            },
            _ => unreachable!(),
        }
    }
});
fn set_option_from_tv(e: &EvaluatorFrame, name: &CStr, tv: &mut Value) {
    let name_ptr = name.as_ptr().cast::<u8>();
    // SAFETY: `name` is a valid NUL-terminated CStr and `tv` is a live `Value`; owned option storage is freed on all paths.
    unsafe {
        let index = eval_host::option_find(name_ptr);
        if index == -1 {
            (crate::value::typval_retired::reovim_value_string_error)(
                eval_host::unknown_option(),
                name_ptr,
            );
            return;
        }
        let mut failed = false;
        let value = tv_to_optval(e, tv, index, name_ptr, &mut failed);
        if !failed {
            let message = crate::options::reovim_set_option_value_handle_tty(
                name_ptr,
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
}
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
fn strip_option_prefix(name: &CStr) -> Option<&CStr> {
    let opt_bytes = name.to_bytes_with_nul().strip_prefix(b"&")?;
    CStr::from_bytes_with_nul(opt_bytes).ok()
}

#[inline]
fn format_scoped_var_name<'a>(
    scope: u8,
    name_bytes: &[u8],
    stack: &'a mut [u8; 128],
    heap: &'a mut Vec<u8>,
) -> &'a [u8] {
    let full_len = name_bytes.len() + 2;
    if full_len < stack.len() {
        stack[0] = scope;
        stack[1] = b':';
        stack[2..full_len].copy_from_slice(name_bytes);
        stack[full_len] = 0;
        &stack[..full_len]
    } else {
        heap.clear();
        heap.reserve(full_len + 1);
        heap.push(scope);
        heap.push(b':');
        heap.extend_from_slice(name_bytes);
        heap.push(0);
        &heap[..full_len]
    }
}

#[inline]
fn set_scoped_variable(_e: &EvaluatorFrame, scope: u8, name_bytes: &[u8], tv: &mut Value) {
    let mut stack = [0u8; 128];
    let mut heap = Vec::new();
    let full = format_scoped_var_name(scope, name_bytes, &mut stack, &mut heap);
    // SAFETY: `full` is backed by a live NUL-terminated buffer of length `full.len()` across `set_var`.
    unsafe { eval_host::set_var(full.as_ptr(), full.len(), tv, true) };
}
evaluation!(f_setbufvar, reovim_f_setbufvar, (e, args: *mut Value, _ret: *mut Value) -> (), {
    // SAFETY: buffer context changes restore after option/variable callbacks, exactly in C order.
    unsafe {
        if safe_tv::is_secure() || !crate::value::expression::check_str_or_nr_val(&*args) {
            return;
        }
        let mut buf = [0u8; 65];
        let Some(name_cstr) = safe_tv::get_string_buf(&*args.add(1), &mut buf) else {
            return;
        };
        let buffer = crate::value::expression::evaluator::vars::retired::reovim_evaluator_value_buffer(args, false);
        if buffer.is_null() {
            return;
        }
        if let Some(opt_name) = strip_option_prefix(name_cstr) {
            let mut saved = empty_autocmd_save();
            eval_host::prepare_buffer(&mut saved, buffer);
            set_option_from_tv(e, opt_name, &mut *args.add(2));
            eval_host::restore_buffer(&mut saved);
        } else {
            let original = *eval_host::current_buffer();
            *eval_host::current_buffer() = buffer;
            set_scoped_variable(e, b'b', name_cstr.to_bytes(), &mut *args.add(2));
            *eval_host::current_buffer() = original;
        }
    }
});
evaluation!(f_settabvar, reovim_f_settabvar, (e, args: *mut Value, _ret: *mut Value) -> (), {
    // SAFETY: saved tabs are restored only if still live after variable callbacks.
    unsafe {
        if safe_tv::is_secure() {
            return;
        }
        let tab = eval_host::find_tab(safe_tv::get_number(&*args) as i32);
        let mut buf = [0u8; 65];
        let Some(name_cstr) = safe_tv::get_string_buf(&*args.add(1), &mut buf) else {
            return;
        };
        if tab.is_null() {
            return;
        }
        let original =
            crate::value::window::host::curtab_live().map_or(ptr::null_mut(), |t| t.as_ptr());
        let last = *eval_host::last_tab();
        eval_host::goto_tab(tab, false, false);
        set_scoped_variable(e, b't', name_cstr.to_bytes(), &mut *args.add(2));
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
        if safe_tv::is_secure() {
            return;
        }
        let tab = if offset == 1 {
            eval_host::find_tab(safe_tv::get_number(&*args) as i32)
        } else {
            crate::value::window::host::curtab_live().map_or(ptr::null_mut(), |t| t.as_ptr())
        };
        let win = crate::value::window::reovim_find_win_by_nr(args.add(offset as usize), tab);
        let mut buf = [0u8; 65];
        let Some(name_cstr) = safe_tv::get_string_buf(&*args.add(offset as usize + 1), &mut buf) else {
            return;
        };
        let tv = args.add(offset as usize + 2);
        if win.is_null() {
            return;
        }
        let curtab =
            crate::value::window::host::curtab_live().map_or(ptr::null_mut(), |t| t.as_ptr());
        let curwin =
            crate::value::window::host::curwin_live().map_or(ptr::null_mut(), |w| w.as_ptr());
        let switch = tab != curtab || win != curwin;
        let mut saved = WindowSwitch::default();
        if !switch || crate::value::window::reovim_switch_win(ptr::addr_of_mut!(saved).cast(), win, tab, true) != 0 {
            if let Some(opt_name) = strip_option_prefix(name_cstr) {
                set_option_from_tv(e, opt_name, &mut *tv);
            } else {
                set_scoped_variable(e, b'w', name_cstr.to_bytes(), &mut *tv);
            }
        }
        if switch {
            crate::value::window::reovim_restore_win(ptr::addr_of_mut!(saved).cast(), true);
        }
    }
});
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum ScopedContainerKind {
    Buffer,
    Window,
    Tab,
}

impl ScopedContainerKind {
    #[inline]
    const fn from_scope(scope: i32) -> Self {
        match scope as u8 {
            b'b' => Self::Buffer,
            b'w' => Self::Window,
            _ => Self::Tab,
        }
    }
}

evaluation!(get_var_from, reovim_get_var_from, (e, name: *const u8, ret: *mut Value, default: *mut Value, scope: i32, tab: *mut c_void, win: *mut c_void, buffer: *mut c_void) -> (), {
    // SAFETY: optional context switching brackets all lookups and restores even when a lookup fails.
    unsafe {
        let kind = ScopedContainerKind::from_scope(scope);
        let mut done = false;
        let change_buffer = !buffer.is_null() && kind == ScopedContainerKind::Buffer;
        let _emsg_off = EmsgOffGuard::enter();
        (*ret).kind = STRING;
        (*ret).data.string = ptr::null_mut();
        if !name.is_null()
            && !tab.is_null()
            && !win.is_null()
            && (kind != ScopedContainerKind::Buffer || !buffer.is_null())
        {
            let curtab =
                crate::value::window::host::curtab_live().map_or(ptr::null_mut(), |t| t.as_ptr());
            let curwin =
                crate::value::window::host::curwin_live().map_or(ptr::null_mut(), |w| w.as_ptr());
            let switch = (tab != curtab || win != curwin) && !change_buffer;
            let mut saved = WindowSwitch::default();
            if !switch || crate::value::window::reovim_switch_win(ptr::addr_of_mut!(saved).cast(), win, tab, true) != 0 {
                if *name == b'&' && kind != ScopedContainerKind::Tab {
                    let original = *eval_host::current_buffer();
                    if change_buffer {
                        *eval_host::current_buffer() = buffer;
                    }
                    if *name.add(1) == 0 {
                        let dict = crate::options::reovim_get_winbuf_options(i32::from(
                            kind == ScopedContainerKind::Buffer,
                        ));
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
                    let target = match kind {
                        ScopedContainerKind::Buffer => buffer,
                        ScopedContainerKind::Window => win,
                        ScopedContainerKind::Tab => tab,
                    };
                    if *name == 0 {
                        let item = match kind {
                            ScopedContainerKind::Buffer => {
                                reovim_state::typed_refs::BufferRef::from_raw_unchecked(target)
                                    .field(reovim_state::typed_refs::buf::SCOPE_VARIABLE)
                                    .cast::<DictItem>()
                            }
                            ScopedContainerKind::Window => {
                                reovim_state::typed_refs::WindowRef::from_raw_unchecked(target)
                                    .field(reovim_state::typed_refs::win::WINVAR)
                                    .cast::<DictItem>()
                            }
                            ScopedContainerKind::Tab => {
                                reovim_state::typed_refs::TabpageRef::from_raw_unchecked(target)
                                    .field(reovim_state::typed_refs::tab::WINVAR)
                                    .cast::<DictItem>()
                            }
                        };
                        safe_tv::copy_temporary(&(*item).value, &mut *ret);
                        done = true;
                    } else {
                        let dict = match kind {
                            ScopedContainerKind::Buffer => {
                                reovim_state::typed_refs::BufferRef::from_raw_unchecked(target)
                                    .read(reovim_state::typed_refs::buf::VARS)
                                    .cast::<Dict>()
                            }
                            ScopedContainerKind::Window => {
                                reovim_state::typed_refs::WindowRef::from_raw_unchecked(target)
                                    .read(reovim_state::typed_refs::win::VARS)
                                    .cast::<Dict>()
                            }
                            ScopedContainerKind::Tab => {
                                reovim_state::typed_refs::TabpageRef::from_raw_unchecked(target)
                                    .read(reovim_state::typed_refs::tab::VARS)
                                    .cast::<Dict>()
                            }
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
                            safe_tv::copy_temporary(&(*item).value, &mut *ret);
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
            safe_tv::copy_temporary(&*default, &mut *ret);
        }
    }
});
evaluation!(getwinvar, reovim_getwinvar, (e, args: *mut Value, ret: *mut Value, offset: i32) -> (), {
    // SAFETY: target resolution retains C's tab-number narrowing and checked name conversion.
    unsafe {
        let tab = if offset == 1 {
            eval_host::find_tab(safe_tv::get_number(&*args) as i32)
        } else {
            crate::value::window::host::curtab_live().map_or(ptr::null_mut(), |t| t.as_ptr())
        };
        let win = crate::value::window::reovim_find_win_by_nr(args.add(offset as usize), tab);
        let mut buf = [0u8; 65];
        let name = safe_tv::get_string_buf(&*args.add(offset as usize + 1), &mut buf)
            .map_or(ptr::null(), |s| s.as_ptr().cast());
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
        let name = safe_tv::get_string_buf(&*args.add(1), &mut buf)
            .map_or(ptr::null(), |s| s.as_ptr().cast());
        let tab = eval_host::find_tab(safe_tv::get_number(&*args) as i32);
        let curtab =
            crate::value::window::host::curtab_live().map_or(ptr::null_mut(), |t| t.as_ptr());
        let win = if let Some(tab_ref) = reovim_state::typed_refs::TabpageRef::from_raw(tab) {
            let first = tab_ref.read(reovim_state::typed_refs::tab::FIRST);
            if tab == curtab || first.is_null() {
                crate::value::window::host::firstwin_live().map_or(ptr::null_mut(), |w| w.as_ptr())
            } else {
                first
            }
        } else {
            ptr::null_mut()
        };
        get_var_from(e, name, ret, args.add(2), 116, tab, win, ptr::null_mut());
    }
});
pub(crate) fn reovim_f_json_decode(args: &mut [Value], ret: &mut Value) {
    let mut buf = [0u8; 65];
    let owned_list_bytes: Vec<u8>;
    let text_bytes: &[u8] = if args[0].kind == LIST {
        if let Some(list_ref) = as_list_ref(&args[0]) {
            let Some(encoded) = parser::encode_vim_list_ref_to_vec(list_ref) else {
                safe_tv::emit_error(c"E474: Failed to convert list to string");
                return;
            };
            owned_list_bytes = encoded;
            if owned_list_bytes.is_empty() {
                b""
            } else {
                &owned_list_bytes
            }
        } else {
            b""
        }
    } else {
        let Some(s) = safe_tv::get_string_buf(&args[0], &mut buf) else {
            return;
        };
        s.to_bytes()
    };
    // SAFETY: `text_bytes` is valid for `text_bytes.len()` bytes across `reovim_evaluator_json_decode` and `%.*s`.
    unsafe {
        if crate::value::expression::evaluator::vars::retired::reovim_evaluator_json_decode(
            text_bytes.as_ptr(),
            text_bytes.len(),
            ret,
        ) == 0
        {
            crate::value::expression::evaluator::retired::hosts::reovim_expression_prefix_error(
                c"E474: Failed to parse %.*s".as_ptr().cast(),
                text_bytes.len() as i32,
                text_bytes.as_ptr(),
            );
            ValueMut::from_value(ret).set_number(0);
        }
        debug_assert_ne!(ret.kind, UNKNOWN);
    }
}
#[repr(C)]
pub struct PackerBuffer {
    pub(crate) start: *mut u8,
    pub(crate) position: *mut u8,
    pub(crate) end: *mut u8,
    pub(crate) data: *mut c_void,
    pub(crate) number: i64,
    pub(crate) flush: unsafe extern "C" fn(*mut PackerBuffer),
}
pub(crate) fn reovim_f_msgpackdump(args: &mut [Value], ret: &mut Value) {
    if args[0].kind != LIST {
        safe_tv::emit_string_error(c"E686: Argument of %s must be a List", c"msgpackdump()");
        return;
    }
    let mut namebuf = [0u8; 65];
    let blob = args
        .get(1)
        .filter(|v| v.kind != UNKNOWN)
        .and_then(|v| safe_tv::get_string_buf(v, &mut namebuf))
        .is_some_and(|s| s.to_bytes() == b"B");
    let frame = EvaluatorFrame::new();
    // SAFETY: packer buffer ownership transfers to blob or is freed after list encoding.
    unsafe {
        let mut packer = core::mem::transmute::<crate::event::packer::Buffer, PackerBuffer>(
            crate::event::packer::reovim_rpc_packer_string_buffer(),
        );
        let msg = crate::value::typval_retired::reovim_value_translate(
            c"msgpackdump() argument, index %i".as_ptr().cast(),
        );
        let mut buf = [0u8; b"msgpackdump() argument, index \0".len() * 4 + 65];
        let tmpl = CStr::from_ptr(msg.cast()).to_bytes();
        for (index, item) in safe_tv::ListIter::from_val(&args[0]).enumerate() {
            let _ = eval_host::format_single_i32_template_into(&mut buf, tmpl, index as i32);
            if parser::encoding::encode(
                &frame,
                ptr::addr_of_mut!(packer).cast(),
                ptr::from_ref(item).cast_mut(),
                buf.as_ptr(),
                3,
            ) == 0
            {
                break;
            }
        }
        let data = packer.start;
        let len = packer.position.offset_from(data) as usize;
        if blob {
            let b = ret.alloc_blob();
            b.array.data = data;
            b.array.len = len as i32;
            b.array.maxlen = packer.end.offset_from(packer.start) as i32;
        } else if let Some(mut list) = ValueMut::from_value(ret).alloc_list(-3) {
            crate::value::expression::evaluator::retired::hosts::encode_list_write(
                list.as_ptr().cast(),
                data,
                len,
            );
            crate::allocation::xfree(data.cast());
        } else {
            crate::allocation::xfree(data.cast());
        }
    }
}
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
pub(crate) fn reovim_f_msgpackparse(args: &mut [Value], ret: &mut Value) {
    if !matches!(args[0].kind, LIST | BLOB) {
        safe_tv::emit_string_error(
            c"E899: Argument of %s must be a List or Blob",
            c"msgpackparse()",
        );
        return;
    }
    let mut ret_val = ValueMut::from_value(ret);
    let Some(mut list) = ret_val.alloc_list(-3) else {
        return;
    };
    if args[0].kind == LIST {
        msgpackparse_unpack_list(&args[0], &mut list);
    } else {
        msgpackparse_unpack_blob(&args[0], &mut list);
    }
}
fn emsg_mpack_error(status: i32) {
    let detail = match status {
        2 => c"Failed to parse msgpack string",
        1 => c"Incomplete msgpack string",
        3 => c"object was too deep to unpack",
        _ => return,
    };
    safe_tv::emit_string_error(c"E475: Invalid argument: %s", detail);
}
fn msgpackparse_unpack_blob(blob_val: &Value, output: &mut ListMut<'_>) {
    let bytes = safe_tv::blob_bytes(blob_val);
    if bytes.is_empty() {
        return;
    }
    let mut data = bytes.as_ptr();
    let mut remaining = bytes.len();
    while remaining != 0 {
        let mut tv = empty_value();
        // SAFETY: `data` stays within `bytes` for `remaining` bytes; unpacked `tv` transfers ownership to `output`.
        let status = unsafe {
            let s =
                crate::value::expression::evaluator::vars::retired::reovim_evaluator_unpack_value(
                    &mut data,
                    &mut remaining,
                    &mut tv,
                );
            if s == 0 {
                list_append_owned(output.as_ptr(), tv);
            }
            s
        };
        if status != 0 {
            emsg_mpack_error(status);
            return;
        }
    }
}
fn msgpackparse_unpack_list(list_val: &Value, output: &mut ListMut<'_>) {
    let Some(first_item) = safe_tv::ListIter::from_val(list_val).next() else {
        return;
    };
    if first_item.kind != STRING {
        safe_tv::emit_string_error(c"E475: Invalid argument: %s", c"List item is not a string");
        return;
    }
    let Some(list) = TypvalRef::from_ref(list_val).as_list_ptr() else {
        return;
    };
    // SAFETY: parser and token storage stay on the stack; partial read/parse states retain the same compaction and cleanup branches.
    unsafe {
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
            let result =
                eval_host::list_read(&mut reader, buffer.add(size), 4096 - size, &mut read);
            if result == 0 {
                safe_tv::emit_string_error(
                    c"E475: Invalid argument: %s",
                    c"List item is not a string",
                );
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
                    list_append_owned(output.as_ptr(), current);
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
            emsg_mpack_error(status);
        }
        eval_host::free_block(buffer.cast());
    }
}
#[inline]
fn get_blob_byte(bytes: &[u8], idx_i64: i64) -> Option<u8> {
    let len = bytes.len() as i32;
    let mut idx = idx_i64 as i32;
    if idx < 0 {
        idx = len.wrapping_add(idx);
    }
    if idx < 0 || idx >= len {
        None
    } else {
        Some(bytes[idx as usize])
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum PartialQuery {
    Func,
    Name,
    Dict,
    Args,
    Arity,
}

impl PartialQuery {
    #[inline]
    fn from_bytes(bytes: &[u8]) -> Option<Self> {
        match bytes {
            b"func" => Some(Self::Func),
            b"name" => Some(Self::Name),
            b"dict" => Some(Self::Dict),
            b"args" => Some(Self::Args),
            b"arity" => Some(Self::Arity),
            _ => None,
        }
    }
}

pub(crate) fn reovim_f_get(args: &mut [Value], ret: &mut Value) {
    let frame = EvaluatorFrame::new();
    let mut source: Option<&Value> = None;
    let mut found = false;
    match args[0].kind {
        BLOB => {
            let (idx_i64, error) = safe_tv::get_number_checked(&args[1]);
            if !error {
                match get_blob_byte(safe_tv::blob_bytes(&args[0]), idx_i64) {
                    Some(byte) => {
                        ValueMut::from_value(ret).set_number(i64::from(byte));
                        found = true;
                    }
                    None => ValueMut::from_value(ret).set_number(-1),
                }
            }
        }
        LIST => {
            let (idx, error) = safe_tv::get_number_checked(&args[1]);
            if !error
                && let Some(val) =
                    safe_tv::ListIter::from_index(&args[0], idx as i32).and_then(|mut it| it.next())
            {
                source = Some(val);
            }
        }
        DICT => {
            if let Some(d) = as_dict_ref(&args[0]) {
                let mut buf = [0u8; 65];
                let name = safe_tv::get_string_buf(&args[1], &mut buf).unwrap_or(c"");
                if let Some(val) = d.find_value(name.to_bytes()) {
                    source = Some(parser::value_ref_inner(val));
                }
            }
        }
        FUNC | PARTIAL => {
            let mut buf = [0u8; 65];
            let what_cstr = safe_tv::get_string_buf(&args[1], &mut buf).unwrap_or(c"");
            let query = PartialQuery::from_bytes(what_cstr.to_bytes());
            let mut temporary = empty_partial(ptr::null_mut());
            // SAFETY: `args[0]` is `FUNC` or `PARTIAL`; partial and dict/func refs stay valid through `ret` assignment.
            let (handled, is_dict) = unsafe {
                let partial = if args[0].kind == PARTIAL {
                    args[0].data.pointer.cast::<Partial>()
                } else {
                    temporary.name = args[0].data.string;
                    &mut temporary
                };
                if partial.is_null() {
                    (false, false)
                } else {
                    let mut is_dict = false;
                    match query {
                        Some(PartialQuery::Func | PartialQuery::Name) => {
                            let mut name = partial_name(&frame, partial).cast_const();
                            let is_func = query == Some(PartialQuery::Func);
                            ret.kind = if is_func { FUNC } else { STRING };
                            if is_func {
                                (crate::value::typval_retired::reovim_value_func_ref)(name);
                            } else if (*partial).name.is_null() && !(*partial).func.is_null() {
                                name = userfunc::reovim_user_printable_func_name(
                                    (*partial).func.cast(),
                                )
                                .cast_const();
                            }
                            ret.data.string = duplicate(name, garray::string_len(name));
                        }
                        Some(PartialQuery::Dict) => {
                            let dict = (*partial).dict;
                            if !dict.is_null() {
                                ret.kind = DICT;
                                ret.data.dict = dict;
                                (*dict).refs += 1;
                            } else {
                                is_dict = true;
                            }
                        }
                        Some(PartialQuery::Args) => {
                            if let Some(mut list) =
                                ValueMut::from_value(ret).alloc_list((*partial).argc as isize)
                                && (*partial).argc > 0
                                && !(*partial).argv.is_null()
                            {
                                let argv = core::slice::from_raw_parts_mut(
                                    (*partial).argv,
                                    (*partial).argc as usize,
                                );
                                for arg in argv {
                                    safe_tv::list_append_val(&mut list, arg);
                                }
                            }
                        }
                        Some(PartialQuery::Arity) => {
                            let mut required = 0i32;
                            let mut optional = 0i32;
                            let mut varargs = false;
                            parser::get_func_arity(
                                &frame,
                                partial_name(&frame, partial),
                                &mut required,
                                &mut optional,
                                &mut varargs,
                            );
                            let (required, optional) =
                                adjust_partial_arity(required, optional, (*partial).argc);
                            if let Some(mut dict) = ValueMut::from_value(ret).alloc_dict() {
                                dict.add_number(b"required", i64::from(required));
                                dict.add_number(b"optional", i64::from(optional));
                                dict_add_bool(
                                    dict.as_ptr(),
                                    c"varargs".as_ptr().cast(),
                                    7,
                                    i32::from(varargs),
                                );
                            }
                        }
                        None => {
                            safe_tv::emit_string_error(c"E475: Invalid argument: %s", what_cstr);
                        }
                    }
                    (true, is_dict)
                }
            };
            if handled && !is_dict {
                return;
            }
        }
        _ => {
            safe_tv::emit_string_error(
                c"E896: Argument of %s must be a List, Dictionary or Blob",
                c"get()",
            );
        }
    }
    let src_ref = source.or_else(|| {
        (!found)
            .then(|| args.get(2).filter(|v| v.kind != UNKNOWN))
            .flatten()
    });
    if let Some(src) = src_ref {
        safe_tv::copy_temporary(src, ret);
    }
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum CommonFuncArgError {
    InvalidDict,
    NotListOrDict,
    TooManyArgs,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct CommonFuncArgsPlan {
    arg_index: Option<usize>,
    dict_index: Option<usize>,
    list_len: i32,
}

fn plan_common_function_args(args: &[Value]) -> Result<CommonFuncArgsPlan, CommonFuncArgError> {
    if args.len() < 2 {
        return Ok(CommonFuncArgsPlan {
            arg_index: None,
            dict_index: None,
            list_len: 0,
        });
    }
    let (mut arg_index, mut dict_index) = if args.len() >= 3 {
        (Some(1), Some(2))
    } else if args[1].kind == DICT {
        (None, Some(1))
    } else {
        (Some(1), None)
    };
    if let Some(d_idx) = dict_index {
        if !safe_tv::check_dict_arg(args, d_idx) {
            return Err(CommonFuncArgError::InvalidDict);
        }
        if safe_tv::dict_ref(&args[d_idx]).is_none() {
            dict_index = None;
        }
    }
    let mut list_len = 0i32;
    if let Some(a_idx) = arg_index {
        if args[a_idx].kind != LIST {
            return Err(CommonFuncArgError::NotListOrDict);
        }
        list_len = safe_tv::list_ref(&args[a_idx]).map_or(0, |l| l.len);
        if list_len == 0 {
            arg_index = None;
        } else if list_len > 20 {
            return Err(CommonFuncArgError::TooManyArgs);
        }
    }
    Ok(CommonFuncArgsPlan {
        arg_index,
        dict_index,
        list_len,
    })
}

fn common_function(e: &EvaluatorFrame, args: &mut [Value], ret: &mut Value, funcref: bool) {
    // SAFETY: partials acquire independent copied argument, dict and function references; `OwnedXString` balances owned names.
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
                safe_tv::get_string_buf(&args[0], &mut buf)
                    .unwrap_or(c"")
                    .as_ptr()
                    .cast::<u8>()
                    .cast_mut()
            }
        };
        let mut translated = userfunc::OwnedXString::null();
        if (string && !CStr::from_ptr(name.cast()).to_bytes().contains(&b'#')) || funcref {
            let mut p = name;
            translated = userfunc::OwnedXString::from_raw(
                userfunc::reovim_user_save_function_name(&mut p, false, 15, ptr::null_mut()),
            );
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
                safe_tv::get_string_buf(&args[0], &mut buf)
                    .unwrap_or(c"")
                    .as_ptr()
                    .cast()
            } else {
                name
            };
            (crate::value::typval_retired::reovim_value_string_error)(eval_host::invarg(), detail);
        } else if !translated.is_null()
            && if funcref {
                userfunc::reovim_user_find_func(translated.as_ptr())
                    .cast::<c_void>()
                    .is_null()
            } else {
                !eval_host::translated_exists(translated.as_ptr())
            }
        {
            (crate::value::typval_retired::reovim_value_string_error)(
                c"E700: Unknown function: %s".as_ptr().cast(),
                name,
            );
        } else {
            let bytes = CStr::from_ptr(name.cast()).to_bytes();
            let owned = if bytes.starts_with(b"s:") || bytes.starts_with(b"<SID>") {
                userfunc::OwnedXString::from_raw(userfunc::reovim_user_get_scriptlocal_funcname(
                    name,
                ))
            } else {
                userfunc::OwnedXString::from_raw(duplicate_bytes(bytes))
            };
            let plan = match plan_common_function_args(args) {
                Ok(plan) => Some(plan),
                Err(CommonFuncArgError::InvalidDict) => None,
                Err(CommonFuncArgError::NotListOrDict) => {
                    safe_tv::emit_error(
                        c"E923: Second argument of function() must be a list or a dict",
                    );
                    None
                }
                Err(CommonFuncArgError::TooManyArgs) => {
                    eval_host::function_error(eval_host::too_many_args(), name);
                    None
                }
            };
            if let Some(plan) = plan {
                if plan.dict_index.is_some()
                    || plan.arg_index.is_some()
                    || !arg_partial.is_null()
                    || funcref
                {
                    let partial =
                        crate::allocation::xcalloc(1, size_of::<Partial>()).cast::<Partial>();
                    if plan.arg_index.is_some()
                        || (!arg_partial.is_null() && (*arg_partial).argc > 0)
                    {
                        let old = if arg_partial.is_null() {
                            0
                        } else {
                            (*arg_partial).argc
                        };
                        (*partial).argc = old.wrapping_add(plan.list_len);
                        (*partial).argv = crate::allocation::xmalloc(
                            size_of::<Value>() * (*partial).argc as usize,
                        )
                        .cast();
                        let dst_argv = core::slice::from_raw_parts_mut(
                            (*partial).argv,
                            (*partial).argc as usize,
                        );
                        let mut index = 0usize;
                        if !arg_partial.is_null() && old > 0 {
                            let src_argv =
                                core::slice::from_raw_parts((*arg_partial).argv, old as usize);
                            for (src, dst) in src_argv.iter().zip(dst_argv.iter_mut()) {
                                safe_tv::copy_temporary(src, dst);
                            }
                            index = src_argv.len();
                        }
                        if let Some(a_idx) = plan.arg_index {
                            for (item, dst) in safe_tv::ListIter::from_val(&args[a_idx])
                                .zip(dst_argv[index..].iter_mut())
                            {
                                safe_tv::copy_temporary(item, dst);
                            }
                        }
                    }
                    if let Some(d_idx) = plan.dict_index {
                        (*partial).dict = args[d_idx].data.dict;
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
                    } else if funcref {
                        (*partial).func =
                            userfunc::reovim_user_find_func(translated.as_ptr()).cast::<c_void>();
                        userfunc::reovim_user_func_ptr_ref((*partial).func.cast());
                    } else {
                        let raw_owned = owned.into_raw();
                        (*partial).name = raw_owned;
                        (crate::value::typval_retired::reovim_value_func_ref)(raw_owned);
                    }
                    ret.kind = PARTIAL;
                    ret.data.pointer = partial.cast();
                } else {
                    let raw_owned = owned.into_raw();
                    ret.kind = FUNC;
                    ret.data.string = raw_owned;
                    (crate::value::typval_retired::reovim_value_func_ref)(raw_owned);
                }
            }
        }
    }
}
pub(crate) fn reovim_f_split(args: &mut [Value], ret: &mut Value) {
    let mut buf = [0u8; 65];
    let mut patbuf = [0u8; 65];
    let text_cstr = args
        .first()
        .and_then(|v| safe_tv::get_string_buf(v, &mut buf))
        .unwrap_or(c"");
    let text_bytes = text_cstr.to_bytes();
    let mut error = false;
    let mut keep = false;
    let mut pat_opt: Option<&CStr> = None;
    if let Some(arg1) = args.get(1).filter(|v| v.kind != UNKNOWN) {
        pat_opt = safe_tv::get_string_buf(arg1, &mut patbuf);
        if pat_opt.is_none() {
            error = true;
        }
        if let Some(arg2) = args.get(2).filter(|v| v.kind != UNKNOWN) {
            let (v, err) = safe_tv::get_bool_checked(arg2);
            if err {
                error = true;
            } else {
                keep = v != 0;
            }
        }
    }
    let pattern = pat_opt
        .filter(|p| !p.to_bytes().is_empty())
        .unwrap_or(c"[\\x01- ]\\+");
    let mut ret_val = ValueMut::from_value(ret);
    let Some(mut list) = ret_val.alloc_list(-3) else {
        return;
    };
    if error {
        return;
    }
    let Some(mut reg) = CompiledRegex::compile(pattern, false) else {
        return;
    };
    let mut pos = 0usize;
    let mut column = 0i32;
    let mut has_items = false;
    while pos < text_bytes.len() || keep {
        let matched = if pos < text_bytes.len() {
            reg.exec_at(text_cstr, pos, column)
        } else {
            None
        };
        let end = matched.map_or(text_bytes.len(), |(m_start, _)| m_start);
        let match_end = matched.map_or(pos, |(_, m_end)| m_end);
        if keep
            || end > pos
            || (has_items && pos < text_bytes.len() && matched.is_some() && end < match_end)
        {
            list.append_bytes(&text_bytes[pos..end]);
            has_items = true;
        }
        let Some((_, m_end)) = matched else {
            break;
        };
        column = if m_end > pos {
            0
        } else {
            cluster_at(text_cstr, m_end) as i32
        };
        pos = m_end;
    }
}
#[inline]
fn submatches(opt: Option<&Value>) -> Result<bool, ()> {
    let Some(opt) = opt.filter(|v| v.kind != UNKNOWN) else {
        return Ok(false);
    };
    let Some(raw_dict) = safe_tv::dict_ref(opt) else {
        return Ok(false);
    };
    let dict = reovim_features::safe_facade::DictRef::from_ref(raw_dict);
    let Some(val) = dict.find("submatches") else {
        return Ok(false);
    };
    if val.as_raw().kind != BOOL {
        safe_tv::emit_string_error(c"E475: Invalid value for argument %s", c"submatches");
        return Err(());
    }
    Ok(matches!(
        val.as_raw().scalar_snapshot(),
        Some(crate::value::ScalarSnapshot::Bool(1))
    ))
}
fn get_matches_in_str(
    text: &CStr,
    reg: &mut CompiledRegex,
    output: &mut ListMut<'_>,
    index: i32,
    submatches: bool,
    buffer: bool,
) {
    let bytes = text.to_bytes();
    let mut start = 0i32;
    while let Some(caps) = reg.exec_captures_at(text, 0, start) {
        let Some((m_start, m_end)) = caps[0] else {
            break;
        };
        let Some(mut dict) = DictMut::alloc() else {
            break;
        };
        let key: &[u8] = if buffer { b"lnum" } else { b"idx" };
        dict.add_number(key, i64::from(index));
        dict.add_number(b"byteidx", m_start as i64);
        safe_tv::dict_add_bytes(&mut dict, b"text", &bytes[m_start..m_end]);
        if submatches {
            dict.add_new_list(b"submatches", 9, |list| {
                for cap in &caps[1..10] {
                    match *cap {
                        Some((s, e)) => list.append_bytes(&bytes[s..e]),
                        None => list.append_bytes(&[]),
                    }
                }
            });
        }
        output.append_dict(dict);
        start = m_end as i32;
        if start >= bytes.len() as i32 || m_end <= m_start {
            break;
        }
    }
}
pub(crate) fn reovim_f_matchstrlist(args: &mut [Value], ret: &mut Value) {
    ValueMut::from_value(ret).set_number(-1);
    if !check_list_arg(args, 0)
        || !safe_tv::check_string_arg(args, 1)
        || (args.get(2).is_some_and(|v| v.kind != UNKNOWN) && !safe_tv::check_dict_arg(args, 2))
    {
        return;
    }
    let mut ret_val = ValueMut::from_value(ret);
    let Some(mut output) = ret_val.alloc_list(-1) else {
        return;
    };
    let Some(list) = as_list_ref(&args[0]) else {
        return;
    };
    let mut buf = [0u8; 65];
    let Some(pattern) = safe_tv::get_string_buf(&args[1], &mut buf) else {
        return;
    };
    let Some(mut reg) = CompiledRegex::compile(pattern, userfunc::host_ignorecase()) else {
        return;
    };
    let Ok(sub) = submatches(args.get(2)) else {
        return;
    };
    let mut index = 0i32;
    for item in list.iter() {
        if item.as_str_ptr().is_some() {
            let text = safe_tv::get_string(item.as_raw());
            get_matches_in_str(text, &mut reg, &mut output, index, sub, false);
        }
        index = index.wrapping_add(1);
    }
}
pub(crate) fn reovim_f_matchbufline(args: &mut [Value], ret: &mut Value) {
    ValueMut::from_value(ret).set_number(-1);
    if !check_string_or_number_arg(args, 0)
        || !safe_tv::check_string_arg(args, 1)
        || !check_string_or_number_arg(args, 2)
        || !check_string_or_number_arg(args, 3)
        || (args.get(4).is_some_and(|v| v.kind != UNKNOWN) && !safe_tv::check_dict_arg(args, 4))
    {
        return;
    }
    let mut ret_val = ValueMut::from_value(ret);
    let Some(mut output) = ret_val.alloc_list(-1) else {
        return;
    };
    let frame = EvaluatorFrame::new();
    let mut patbuf = [0u8; 65];
    let pattern = safe_tv::get_string_buf(&args[1], &mut patbuf).unwrap_or(c"");
    let Ok(sub) = submatches(args.get(4)) else {
        return;
    };
    // SAFETY: buffer and line numbers are validated before reading buffer lines for regex matching.
    let (buffer, mut start, end) = unsafe {
        let before = frame.expression.with_did_emsg(|d| *d);
        let buffer =
            crate::value::expression::evaluator::vars::retired::reovim_evaluator_value_buffer(
                &args[0], false,
            );
        if buffer.is_null() {
            if frame.expression.with_did_emsg(|d| *d) == before {
                let mut buf = [0u8; 65];
                safe_tv::emit_string_error(
                    c"E158: Invalid buffer name: %s",
                    safe_tv::get_string_buf(&args[0], &mut buf).unwrap_or(c""),
                );
            }
            return;
        }
        if reovim_state::typed_refs::BufferRef::from_raw(buffer)
            .is_some_and(|b| b.read(reovim_state::typed_refs::buf::MEMFILE).is_null())
        {
            safe_tv::emit_error(c"E681: Buffer is not loaded");
            return;
        }
        let before = frame.expression.with_did_emsg(|d| *d);
        let start = tv_get_lnum_buf(&frame.expression, &args[2], buffer);
        if frame.expression.with_did_emsg(|d| *d) > before {
            return;
        }
        if start < 1 {
            safe_tv::emit_string_error(c"E475: Invalid value for argument %s", c"lnum");
            return;
        }
        let mut end = tv_get_lnum_buf(&frame.expression, &args[3], buffer);
        if frame.expression.with_did_emsg(|d| *d) > before {
            return;
        }
        if end < 1 || end < start {
            safe_tv::emit_string_error(c"E475: Invalid value for argument %s", c"end_lnum");
            return;
        }
        end = end.min(
            crate::value::expression::evaluator::retired::hosts::reovim_expression_line_count(
                buffer,
            ) as i32,
        );
        (buffer, start, end)
    };
    let Some(mut reg) = CompiledRegex::compile(pattern, userfunc::host_ignorecase()) else {
        return;
    };
    while start <= end {
        // SAFETY: `buffer` is loaded and `1 <= start <= line_count`, so `get_buffer_line` returns a live NUL-terminated line.
        let text = unsafe {
            let p = eval_host::get_buffer_line(buffer, start);
            if p.is_null() {
                c""
            } else {
                CStr::from_ptr(p.cast())
            }
        };
        get_matches_in_str(text, &mut reg, &mut output, start, sub, true);
        start = start.wrapping_add(1);
    }
}
fn with_encoded_echo<R>(v: &Value, f: impl FnOnce(&CStr) -> R) -> Option<R> {
    // SAFETY: `v` is a live `Value`; `reovim_encode_tv2echo` returns a NUL-terminated `xmalloc` buffer owned by `OwnedXString`.
    let (owned, text) = unsafe {
        let ptr = parser::reovim_encode_tv2echo(ptr::from_ref(v).cast_mut(), ptr::null_mut());
        let owned = userfunc::OwnedXString::from_raw(ptr);
        if owned.is_null() {
            return None;
        }
        let text = CStr::from_ptr(owned.as_ptr().cast());
        (owned, text)
    };
    let result = f(text);
    drop(owned);
    Some(result)
}

enum MatchHit<'a> {
    ListItem {
        item: &'a Value,
        index: i32,
        caps: [Option<(usize, usize)>; 10],
        encoded_bytes: Vec<u8>,
    },
    Str {
        caps: [Option<(usize, usize)>; 10],
        bytes: &'a [u8],
    },
}

fn write_match_outcome(
    ret: &mut Value,
    match_kind: MatchKind,
    is_nonnull_list: bool,
    hit: Option<MatchHit<'_>>,
) {
    match match_kind {
        MatchKind::MatchList => {
            if let Some(mut out) = ValueMut::from_value(ret).alloc_list(-3)
                && let Some(hit) = hit
            {
                let (caps, bytes) = match &hit {
                    MatchHit::ListItem {
                        caps,
                        encoded_bytes,
                        ..
                    } => (caps, encoded_bytes.as_slice()),
                    MatchHit::Str { caps, bytes } => (caps, *bytes),
                };
                for cap in caps {
                    match *cap {
                        Some((s, e)) => out.append_bytes(&bytes[s..e]),
                        None => out.append_bytes(b""),
                    }
                }
            }
        }
        MatchKind::MatchStrPos => {
            let cap_len = if is_nonnull_list { 4 } else { 3 };
            if let Some(mut out) = ValueMut::from_value(ret).alloc_list(cap_len) {
                match hit {
                    Some(MatchHit::ListItem {
                        index,
                        caps,
                        encoded_bytes,
                        ..
                    }) => {
                        let (s, e) = caps[0].unwrap_or((0, 0));
                        out.append_bytes(&encoded_bytes[s..e]);
                        out.append_number(i64::from(index));
                        out.append_number(s as i64);
                        out.append_number(e as i64);
                    }
                    Some(MatchHit::Str { caps, bytes }) => {
                        let (s, e) = caps[0].unwrap_or((0, 0));
                        out.append_bytes(&bytes[s..e]);
                        if is_nonnull_list {
                            out.append_number(-1);
                        }
                        out.append_number(s as i64);
                        out.append_number(e as i64);
                    }
                    None => {
                        out.append_bytes(b"");
                        if is_nonnull_list {
                            out.append_number(-1);
                        }
                        out.append_number(-1);
                        out.append_number(-1);
                    }
                }
            }
        }
        MatchKind::MatchStr => match hit {
            Some(MatchHit::ListItem { item, .. }) => safe_tv::copy_temporary(item, ret),
            Some(MatchHit::Str { caps, bytes }) => {
                let (s, e) = caps[0].unwrap_or((0, 0));
                safe_tv::set_string_bytes(ret, &bytes[s..e]);
            }
            None => ValueMut::from_value(ret).set_empty_string(),
        },
        MatchKind::Match | MatchKind::MatchEnd => {
            let num = match hit {
                Some(MatchHit::ListItem { index, .. }) => i64::from(index),
                Some(MatchHit::Str { caps, .. }) => {
                    let (s, e) = caps[0].unwrap_or((0, 0));
                    if match_kind == MatchKind::Match {
                        s as i64
                    } else {
                        e as i64
                    }
                }
                None => -1,
            };
            ValueMut::from_value(ret).set_number(num);
        }
    }
}

fn find_some_match(_e: &EvaluatorFrame, args: &mut [Value], ret: &mut Value, kind: i32) {
    let match_kind = MatchKind::from_raw(kind);
    let list_len_opt = (args[0].kind == LIST)
        .then(|| safe_tv::list_ref(&args[0]).map(|l| l.len))
        .flatten();
    let is_nonnull_list = list_len_opt.is_some();

    let mut textbuf = [0u8; 65];
    let mut patbuf = [0u8; 65];
    let text_cstr = if args[0].kind == LIST {
        c""
    } else {
        safe_tv::get_string_buf(&args[0], &mut textbuf).unwrap_or(c"")
    };
    let text_bytes = text_cstr.to_bytes();

    let mut index = 0i32;
    let mut start_offset = 0usize;
    let mut column = 0i32;
    let mut nth = 1i64;
    let mut valid = args[0].kind != LIST || is_nonnull_list;

    let pat_cstr = if valid {
        match safe_tv::get_string_buf(&args[1], &mut patbuf) {
            Some(pat) => Some(pat),
            None => {
                valid = false;
                None
            }
        }
    } else {
        None
    };

    if valid && let Some(arg2) = args.get(2) {
        let (mut start, error) = safe_tv::get_number_checked(arg2);
        if error {
            valid = false;
        } else if let Some(length) = list_len_opt {
            let mut n = start as i32;
            if n < 0 {
                n = n.wrapping_add(length);
            }
            if n < 0 || n >= length {
                valid = false;
            } else {
                index = n;
            }
        } else {
            if start < 0 {
                start = 0;
            }
            if start > text_bytes.len() as i64 {
                valid = false;
            } else if args.len() >= 4 {
                column = start as i32;
            } else {
                start_offset = start as usize;
            }
        }
        if valid && let Some(arg3) = args.get(3) {
            let (v, err) = safe_tv::get_number_checked(arg3);
            nth = v;
            if err {
                valid = false;
            }
        }
    }

    let mut reg_opt = if valid {
        pat_cstr.and_then(|pat| CompiledRegex::compile(pat, userfunc::host_ignorecase()))
    } else {
        None
    };

    let hit = if let Some(reg) = reg_opt.as_mut() {
        if is_nonnull_list {
            let mut matched_hit = None;
            if let Some(iter) = safe_tv::ListIter::from_index(&args[0], index) {
                for item in iter {
                    let outcome = with_encoded_echo(item, |encoded| {
                        let caps = reg.exec_captures_at(encoded, 0, column)?;
                        let bytes = if matches!(
                            match_kind,
                            MatchKind::MatchList | MatchKind::MatchStrPos
                        ) {
                            encoded.to_bytes().to_vec()
                        } else {
                            Vec::new()
                        };
                        Some((caps, bytes))
                    });
                    let Some(res) = outcome else {
                        break;
                    };
                    if let Some((caps, encoded_bytes)) = res {
                        nth = nth.wrapping_sub(1);
                        if nth <= 0 {
                            matched_hit = Some(MatchHit::ListItem {
                                item,
                                index,
                                caps,
                                encoded_bytes,
                            });
                            break;
                        }
                    }
                    index = index.wrapping_add(1);
                }
            }
            matched_hit
        } else {
            let mut matched_hit = None;
            while let Some(caps) = reg.exec_captures_at(text_cstr, start_offset, column) {
                nth = nth.wrapping_sub(1);
                if nth <= 0 {
                    matched_hit = Some(MatchHit::Str {
                        caps,
                        bytes: text_bytes,
                    });
                    break;
                }
                let begin_off = caps[0].map_or(start_offset, |(s, _)| s);
                let step = cluster_at(text_cstr, begin_off);
                let next_off = begin_off + step;
                if next_off > text_bytes.len() || step == 0 {
                    break;
                }
                column = (next_off - start_offset) as i32;
            }
            matched_hit
        }
    } else {
        None
    };

    write_match_outcome(ret, match_kind, is_nonnull_list, hit);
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
        match a0 as u8 {
            b'b' => crate::value::window::host::curbuf_live().map_or(ptr::null_mut(), |b| {
                b.read(reovim_state::typed_refs::buf::VARS).cast()
            }),
            b'w' => crate::value::window::host::curwin_live().map_or(ptr::null_mut(), |w| {
                w.read(reovim_state::typed_refs::win::VARS).cast()
            }),
            b't' => crate::value::window::host::curtab_live().map_or(ptr::null_mut(), |t| {
                t.read(reovim_state::typed_refs::tab::VARS).cast()
            }),
            b'a' => userfunc::reovim_user_get_funccal_args_dict(),
            b'l' => userfunc::reovim_user_get_funccal_local_dict(),
            _ => std::process::abort(),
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
        crate::value::window::host::curwin_live()
            .map_or(0, |w| w.read(reovim_state::typed_refs::win::CURSOR).line)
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

    #[test]
    fn safe_eval_arithmetic_and_validation_helpers() {
        use super::{
            FLOAT, NUMBER, Payload, STRING, Value, check_can_index_val, eval_addsub_number_val,
            eval_expr_valid_arg_val, eval_multdiv_number_val,
        };

        let num = |n: i64| Value {
            kind: NUMBER,
            lock: 0,
            data: Payload { number: n },
        };
        let flt = |f: f64| Value {
            kind: FLOAT,
            lock: 0,
            data: Payload { float: f },
        };

        let mut a = num(10);
        let mut b = num(25);
        assert_eq!(eval_addsub_number_val(&mut a, &mut b, i32::from(b'+')), 1);
        assert_eq!(a.kind, NUMBER);
        assert_eq!(crate::value::expression::safe_tv::get_number(&a), 35);

        let mut fa = flt(1.5);
        let mut nb = num(2);
        assert_eq!(eval_addsub_number_val(&mut fa, &mut nb, i32::from(b'-')), 1);
        assert_eq!(fa.kind, FLOAT);
        assert_eq!(crate::value::expression::safe_tv::as_float(&fa), Some(-0.5));

        let mut ma = num(6);
        let mut mb = num(7);
        assert_eq!(
            eval_multdiv_number_val(&mut ma, &mut mb, i32::from(b'*')),
            1
        );
        assert_eq!(crate::value::expression::safe_tv::get_number(&ma), 42);

        let mut fdiv = flt(3.0);
        let mut z = flt(0.0);
        assert_eq!(
            eval_multdiv_number_val(&mut fdiv, &mut z, i32::from(b'/')),
            1
        );
        assert_eq!(
            crate::value::expression::safe_tv::as_float(&fdiv),
            Some(f64::INFINITY)
        );

        let unk = Value::unknown();
        assert!(!eval_expr_valid_arg_val(&unk));
        let empty_str = Value {
            kind: STRING,
            lock: 0,
            data: Payload {
                string: core::ptr::null_mut(),
            },
        };
        assert!(!eval_expr_valid_arg_val(&empty_str));
        assert!(eval_expr_valid_arg_val(&num(0)));

        assert_eq!(check_can_index_val(&unk, false, false), 1);
        assert_eq!(check_can_index_val(&flt(1.0), true, false), 0);
        assert_eq!(check_can_index_val(&num(1), true, true), 1);
    }

    #[test]
    fn eval5_lhs_and_lit_string_and_common_func_arg_plan_helpers() {
        use super::{
            BLOB, CommonFuncArgError, CommonFuncArgsPlan, FLOAT, LIST, LitStringOutcome, NUMBER,
            Payload, STRING, Value, eval5_check_lhs, parse_lit_string_cstr,
            plan_common_function_args,
        };

        let num = Value {
            kind: NUMBER,
            lock: 0,
            data: Payload { number: 1 },
        };
        let flt = Value {
            kind: FLOAT,
            lock: 0,
            data: Payload { float: 1.5 },
        };
        let null_list = Value {
            kind: LIST,
            lock: 0,
            data: Payload {
                list: core::ptr::null_mut(),
            },
        };
        let null_blob = Value {
            kind: BLOB,
            lock: 0,
            data: Payload {
                blob: core::ptr::null_mut(),
            },
        };
        let empty_str = Value {
            kind: STRING,
            lock: 0,
            data: Payload {
                string: core::ptr::null_mut(),
            },
        };

        assert!(eval5_check_lhs(&num, b'+'));
        assert!(eval5_check_lhs(&flt, b'+'));
        assert!(eval5_check_lhs(&flt, b'-'));
        assert!(eval5_check_lhs(&null_list, b'+'));
        assert!(eval5_check_lhs(&null_blob, b'+'));
        assert!(eval5_check_lhs(&empty_str, b'.'));
        assert!(eval5_check_lhs(&flt, b'.'));

        assert_eq!(
            parse_lit_string_cstr(c"'hello'", true, false),
            LitStringOutcome::Parsed {
                consumed: 7,
                start: 1,
                end: 6,
                unescaped: None,
            }
        );
        assert_eq!(
            parse_lit_string_cstr(c"'a''b'", true, false),
            LitStringOutcome::Parsed {
                consumed: 6,
                start: 1,
                end: 5,
                unescaped: Some(b"a'b".to_vec()),
            }
        );
        assert_eq!(
            parse_lit_string_cstr(c"'unterminated", true, false),
            LitStringOutcome::MissingQuote
        );
        assert_eq!(
            parse_lit_string_cstr(c"a{{b}}c{d}", true, true),
            LitStringOutcome::Parsed {
                consumed: 7,
                start: 0,
                end: 7,
                unescaped: Some(b"a{b}c".to_vec()),
            }
        );
        assert_eq!(
            parse_lit_string_cstr(c"bad}brace'", true, true),
            LitStringOutcome::StrayCurly
        );

        assert_eq!(
            plan_common_function_args(&[empty_str]),
            Ok(CommonFuncArgsPlan {
                arg_index: None,
                dict_index: None,
                list_len: 0,
            })
        );
        assert_eq!(
            plan_common_function_args(&[empty_str, null_list]),
            Ok(CommonFuncArgsPlan {
                arg_index: None,
                dict_index: None,
                list_len: 0,
            })
        );
        assert_eq!(
            plan_common_function_args(&[empty_str, num]),
            Err(CommonFuncArgError::NotListOrDict)
        );
    }

    #[test]
    fn safe_name_end_cluster_number_and_blob_helpers() {
        use super::{
            LIST, NUMBER, NumberLiteralPrefix, Payload, Value, classify_number_literal, cluster_at,
            cluster_len_cstr, find_name_end_bytes, format_scoped_var_name, get_blob_byte,
            is_valid_rand_seed, str2float_prefix, strip_option_prefix,
        };

        assert_eq!(cluster_len_cstr(b""), 0);
        assert_eq!(cluster_len_cstr(b"\0"), 1);
        assert_eq!(cluster_at(c"abc", 0), 1);
        assert_eq!(cluster_at(c"abc", 99), 1);
        assert_eq!(cluster_at(c"e\u{0301}x", 0), 3);

        let simple = find_name_end_bytes(b"g:foo#bar + 1\0", 3);
        assert_eq!(simple.end, 9);
        assert_eq!(simple.expr_start, None);
        assert_eq!(simple.expr_end, None);

        let curly = find_name_end_bytes(b"s:pre_{a + 1}.key['x'] \0", 3);
        assert_eq!(curly.end, 22);
        assert_eq!(curly.expr_start, Some(6));
        assert_eq!(curly.expr_end, Some(12));

        let invalid_start = find_name_end_bytes(b"1abc\0", 2);
        assert_eq!(invalid_start.end, 0);

        let no_dict = find_name_end_bytes(b"foo.bar\0", 0);
        assert_eq!(no_dict.end, 3);

        assert_eq!(str2float_prefix(b" \t- \t12.5"), (true, 5));
        assert_eq!(str2float_prefix(b"+3.0"), (false, 1));
        assert_eq!(str2float_prefix(b"1.0"), (false, 0));

        assert_eq!(
            classify_number_literal(b"1.5", false),
            NumberLiteralPrefix::Float
        );
        assert_eq!(
            classify_number_literal(b"1.5", true),
            NumberLiteralPrefix::SingleDigit(1)
        );
        assert_eq!(
            classify_number_literal(b"0zdead", false),
            NumberLiteralPrefix::BlobHex
        );
        assert_eq!(
            classify_number_literal(b"7 + 1", false),
            NumberLiteralPrefix::SingleDigit(7)
        );
        assert_eq!(
            classify_number_literal(b"42", false),
            NumberLiteralPrefix::General
        );

        assert_eq!(strip_option_prefix(c"&tabstop"), Some(c"tabstop"));
        assert_eq!(strip_option_prefix(c"foo"), None);

        let mut stack = [0u8; 128];
        let mut heap = Vec::new();
        assert_eq!(
            format_scoped_var_name(b'b', b"foo", &mut stack, &mut heap),
            b"b:foo"
        );
        assert_eq!(stack[5], 0);
        let long_name = vec![b'x'; 140];
        let long_out = format_scoped_var_name(b'w', &long_name, &mut stack, &mut heap);
        assert_eq!(&long_out[..2], b"w:");
        assert_eq!(&long_out[2..], long_name.as_slice());

        assert_eq!(get_blob_byte(b"\x10\x20\x30", 1), Some(0x20));
        assert_eq!(get_blob_byte(b"\x10\x20\x30", -1), Some(0x30));
        assert_eq!(get_blob_byte(b"\x10\x20\x30", 3), None);
        assert_eq!(get_blob_byte(b"\x10\x20\x30", -4), None);

        let num = Value {
            kind: NUMBER,
            lock: 0,
            data: Payload { number: 1 },
        };
        assert!(!is_valid_rand_seed(&num));
        let null_list = Value {
            kind: LIST,
            lock: 0,
            data: Payload {
                list: core::ptr::null_mut(),
            },
        };
        assert!(!is_valid_rand_seed(&null_list));
    }

    #[test]
    fn exists_target_container_kind_and_partial_query_helpers() {
        use super::{
            BLOB, CompareOp, ContainerKind, DICT, ExistsTarget, LIST, NUMBER, PartialQuery,
            Payload, Value, classify_exists_target, compare_number_values,
        };

        assert_eq!(
            classify_exists_target(c"$HOME"),
            ExistsTarget::Env {
                full: c"$HOME",
                name: c"HOME",
            }
        );
        assert_eq!(
            classify_exists_target(c"&tabstop"),
            ExistsTarget::Option(c"&tabstop")
        );
        assert_eq!(
            classify_exists_target(c"+incsearch"),
            ExistsTarget::Option(c"+incsearch")
        );
        assert_eq!(
            classify_exists_target(c"*v:lua.my_mod.fn"),
            ExistsTarget::LuaFunc(c"my_mod.fn")
        );
        assert_eq!(
            classify_exists_target(c"*MyFunc"),
            ExistsTarget::Func(c"MyFunc")
        );
        assert_eq!(
            classify_exists_target(c":MyCmd"),
            ExistsTarget::Command(c"MyCmd")
        );
        assert_eq!(
            classify_exists_target(c"##BufEnter"),
            ExistsTarget::AutocmdEvent(c"BufEnter")
        );
        assert_eq!(
            classify_exists_target(c"#MyGroup"),
            ExistsTarget::Autocmd(c"MyGroup")
        );
        assert_eq!(
            classify_exists_target(c"g:foo"),
            ExistsTarget::Var(c"g:foo")
        );
        assert_eq!(classify_exists_target(c""), ExistsTarget::Var(c""));

        assert_eq!(
            ContainerKind::from_pair(BLOB, NUMBER),
            Some(ContainerKind::Blob)
        );
        assert_eq!(
            ContainerKind::from_pair(NUMBER, LIST),
            Some(ContainerKind::List)
        );
        assert_eq!(
            ContainerKind::from_pair(DICT, DICT),
            Some(ContainerKind::Dict)
        );
        assert_eq!(ContainerKind::from_pair(NUMBER, NUMBER), None);
        assert_eq!(
            ContainerKind::Blob.mismatch_or_op_error(true),
            c"E977: Can only compare Blob with Blob"
        );
        assert_eq!(
            ContainerKind::List.mismatch_or_op_error(false),
            c"E692: Invalid operation for List"
        );
        assert_eq!(
            ContainerKind::Dict.mismatch_or_op_error(true),
            c"E735: Can only compare Dictionary with Dictionary"
        );

        assert!(CompareOp::Lt.apply_ord(3i64, 7i64));
        assert!(!CompareOp::Gt.apply_ord(3i64, 7i64));
        assert!(CompareOp::Eq.apply_ord(5i64, 5i64));

        assert_eq!(PartialQuery::from_bytes(b"func"), Some(PartialQuery::Func));
        assert_eq!(PartialQuery::from_bytes(b"name"), Some(PartialQuery::Name));
        assert_eq!(PartialQuery::from_bytes(b"dict"), Some(PartialQuery::Dict));
        assert_eq!(PartialQuery::from_bytes(b"args"), Some(PartialQuery::Args));
        assert_eq!(
            PartialQuery::from_bytes(b"arity"),
            Some(PartialQuery::Arity)
        );
        assert_eq!(PartialQuery::from_bytes(b"other"), None);
    }

    #[test]
    fn safe_escape_var_scope_vvar_and_optval_helpers() {
        use super::{
            BOOL, NUMBER, SPECIAL, ScopedContainerKind, VVarSideEffect, VarNameParse, VarScope,
            classify_vvar_side_effect, coerce_optval_bool, escape_bytes_with, optval_bool_to_value,
            parse_var_name,
        };

        assert_eq!(escape_bytes_with(b"hello", b"", false), b"hello");
        assert_eq!(escape_bytes_with(b"a\\b c", b"\\ ", false), b"a\\\\b\\ c");
        assert_eq!(
            escape_bytes_with("e\u{0301}!".as_bytes(), b"e!", false),
            "e\u{0301}\\!".as_bytes()
        );
        assert_eq!(
            escape_bytes_with(b"\xe9!", "\u{00e9}".as_bytes(), false),
            b"\\\xe9!"
        );
        assert_eq!(
            escape_bytes_with("\u{00e9}!".as_bytes(), "\u{00e9}".as_bytes(), false),
            "\u{00e9}!".as_bytes()
        );

        assert_eq!(parse_var_name(b"foo"), Some(VarNameParse::Bare(b"foo")));
        assert_eq!(parse_var_name(b":foo"), None);
        assert_eq!(parse_var_name(b"#foo"), None);
        assert_eq!(
            parse_var_name(b"g:auto#fn"),
            Some(VarNameParse::Scoped {
                scope: Some(VarScope::Global),
                varname_offset: 2,
                invalid_suffix: false,
            })
        );
        assert_eq!(
            parse_var_name(b"b:auto#fn"),
            Some(VarNameParse::Scoped {
                scope: Some(VarScope::Buffer),
                varname_offset: 2,
                invalid_suffix: true,
            })
        );
        assert_eq!(VarScope::from_byte(b's'), Some(VarScope::Script));
        assert_eq!(VarScope::from_byte(b'x'), None);

        assert_eq!(
            classify_vvar_side_effect(b"searchforward", 1),
            VVarSideEffect::SearchForward(47)
        );
        assert_eq!(
            classify_vvar_side_effect(b"searchforward", 0),
            VVarSideEffect::SearchForward(63)
        );
        assert_eq!(
            classify_vvar_side_effect(b"hlsearch", 0),
            VVarSideEffect::HlSearch { no_hlsearch: true }
        );
        assert_eq!(
            classify_vvar_side_effect(b"errmsg", 1),
            VVarSideEffect::None
        );

        assert_eq!(coerce_optval_bool(0), 0);
        assert_eq!(coerce_optval_bool(42), 1);
        assert_eq!(coerce_optval_bool(-1), -1);

        let num_bool = optval_bool_to_value(-1, true);
        assert_eq!(num_bool.kind, NUMBER);
        assert_eq!(crate::value::expression::safe_tv::get_number(&num_bool), -1);

        let unset_bool = optval_bool_to_value(-1, false);
        assert_eq!(unset_bool.kind, SPECIAL);

        let true_bool = optval_bool_to_value(1, false);
        assert_eq!(true_bool.kind, BOOL);

        assert_eq!(
            ScopedContainerKind::from_scope(i32::from(b'b')),
            ScopedContainerKind::Buffer
        );
        assert_eq!(
            ScopedContainerKind::from_scope(i32::from(b'w')),
            ScopedContainerKind::Window
        );
        assert_eq!(
            ScopedContainerKind::from_scope(i32::from(b't')),
            ScopedContainerKind::Tab
        );
    }

    #[test]
    fn skip_var_list_bytes_and_list2fpos_val_are_pure_safe() {
        use super::{
            LIST, NUMBER, Payload, Position, SkipVarListError, Value, list2fpos_val,
            skip_var_list_bytes,
        };

        let mut count = 0;
        let mut semicolon = 0;
        assert_eq!(
            skip_var_list_bytes(b"g:foo + 1\0", &mut count, &mut semicolon),
            Ok(5)
        );
        assert_eq!((count, semicolon), (0, 0));

        assert_eq!(
            skip_var_list_bytes(b"[ a , b ; rest ] = x\0", &mut count, &mut semicolon),
            Ok(16)
        );
        assert_eq!((count, semicolon), (3, 1));

        let mut s2 = 0;
        let mut c2 = 0;
        assert_eq!(
            skip_var_list_bytes(b"[a; b; c]\0", &mut c2, &mut s2),
            Err(SkipVarListError::DoubleSemicolon)
        );
        assert_eq!(
            skip_var_list_bytes(b"[a 1]\0", &mut c2, &mut s2),
            Err(SkipVarListError::InvArg(3))
        );

        let mut pos = Position::default();
        let num = Value {
            kind: NUMBER,
            lock: 0,
            data: Payload { number: 1 },
        };
        let null_list = Value {
            kind: LIST,
            lock: 0,
            data: Payload {
                list: core::ptr::null_mut(),
            },
        };
        assert!(!list2fpos_val(&num, &mut pos, None, None, 1, None));
        assert!(!list2fpos_val(&null_list, &mut pos, None, None, 1, None));
    }
}
