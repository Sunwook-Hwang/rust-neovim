//! Recursive expression dispatch and literal/subscript parsing stay in Rust.
use super::userfunc::{OwnedXString, empty_value};
use super::vars::retired::var_host_fns as var_host;
use super::*;
pub use crate::value::abi_types::SavedEvent;
pub use crate::value::expr_types::{
    ConversionArguments, ConversionDict, ConversionList, ConversionPartial, ConversionPayload,
    ConversionValue,
};
#[repr(C)]
pub struct SavedCall {
    top: *mut c_void,
    next: *mut SavedCall,
}
impl Default for SavedCall {
    #[inline]
    fn default() -> Self {
        Self {
            top: ptr::null_mut(),
            next: ptr::null_mut(),
        }
    }
}
pub type ParserHost = u8;
const RECURSION_LIMIT: i32 = if cfg!(target_env = "msvc") { 300 } else { 1000 };
const INVALID_OPTION: i32 = -1;

/// Safe RAII guard for `parser_recurse` depth counter in `eval7`.
struct ParserRecurseGuard;

impl ParserRecurseGuard {
    #[inline]
    fn enter() -> Option<Self> {
        let cur = super::retired::hosts::parser_recurse_get();
        if cur == RECURSION_LIMIT {
            return None;
        }
        super::retired::hosts::parser_recurse_set(cur + 1);
        Some(Self)
    }
}

impl Drop for ParserRecurseGuard {
    #[inline]
    fn drop(&mut self) {
        super::retired::hosts::parser_recurse_set(super::retired::hosts::parser_recurse_get() - 1);
    }
}

/// Safe RAII guard for `parser_copy_recurse` depth counter in `var_item_copy`.
struct CopyRecurseGuard;

impl CopyRecurseGuard {
    #[inline]
    fn enter() -> Option<Self> {
        let cur = super::retired::hosts::parser_copy_recurse_get();
        if cur >= 100 {
            return None;
        }
        super::retired::hosts::parser_copy_recurse_set(cur + 1);
        Some(Self)
    }
}

impl Drop for CopyRecurseGuard {
    #[inline]
    fn drop(&mut self) {
        super::retired::hosts::parser_copy_recurse_set(
            super::retired::hosts::parser_copy_recurse_get() - 1,
        );
    }
}

/// RAII wrapper for a stack-allocated `Value` initialized to `UNKNOWN` and cleared on drop.
#[repr(transparent)]
struct OwnedValue(Value);

impl OwnedValue {
    #[inline]
    const fn empty() -> Self {
        Self(empty_value())
    }

    #[inline]
    fn as_value(&self) -> &Value {
        &self.0
    }

    #[inline]
    fn as_mut(&mut self) -> &mut Value {
        &mut self.0
    }

    #[inline]
    fn as_ptr(&self) -> *const Value {
        &self.0
    }

    #[inline]
    fn as_mut_ptr(&mut self) -> *mut Value {
        &mut self.0
    }

    #[inline]
    fn take(mut self) -> Value {
        core::mem::replace(&mut self.0, empty_value())
    }
}

impl Drop for OwnedValue {
    #[inline]
    fn drop(&mut self) {
        if self.0.kind != UNKNOWN {
            TypvalMut::from_mut(&mut self.0).clear();
        }
    }
}

/// RAII byte-accumulating `GArray` (itemsize = 1).
struct OwnedByteGArray(GArray);

impl OwnedByteGArray {
    #[inline]
    const fn new(growsize: i32) -> Self {
        Self(GArray {
            len: 0,
            maxlen: 0,
            itemsize: 1,
            growsize,
            data: ptr::null_mut(),
        })
    }

    #[inline]
    fn as_mut_ptr(&mut self) -> *mut GArray {
        &mut self.0
    }

    #[inline]
    fn append(&mut self, bytes: &[u8]) {
        append_garray(&mut self.0, bytes);
    }

    #[inline]
    fn len(&self) -> usize {
        self.0.len as usize
    }

    #[inline]
    fn clear(&mut self) {
        // SAFETY: `self.0` is an exclusively owned `GArray`.
        unsafe { garray::clear(&mut self.0) };
    }

    #[inline]
    fn into_raw(mut self) -> *mut u8 {
        let ptr = self.0.data;
        self.0.data = ptr::null_mut();
        self.0.len = 0;
        self.0.maxlen = 0;
        ptr
    }
}

impl Drop for OwnedByteGArray {
    #[inline]
    fn drop(&mut self) {
        self.clear();
    }
}

/// Runs `f` with the current `funccal` saved on this stack frame and guaranteed restored on return.
#[inline]
fn with_saved_funccal<R>(f: impl FnOnce() -> R) -> R {
    let mut saved = SavedCall::default();
    struct RestoreFunccal;
    impl Drop for RestoreFunccal {
        #[inline]
        fn drop(&mut self) {
            userfunc::reovim_user_restore_funccal();
        }
    }
    // SAFETY: `saved` remains pinned on this stack frame until after `_restore` drops.
    unsafe { userfunc::reovim_user_save_funccal(ptr::addr_of_mut!(saved).cast()) };
    let _restore = RestoreFunccal;
    f()
}

/// RAII guard for `sandbox`, `textlock`, optional `emsg_off`, and optional `ScriptContext`.
struct EvalLockGuard {
    sandbox: bool,
    emsg_off: bool,
    saved_sctx: Option<ScriptContext>,
}

impl EvalLockGuard {
    #[inline]
    fn enter(sandbox: bool, emsg_off: bool, new_sctx: Option<ScriptContext>) -> Self {
        if emsg_off {
            reovim_base::editor_globals::add_emsg_off(1);
        }
        // SAFETY: Global `sandbox`, `textlock`, and `current_sctx` pointers are live editor state.
        let saved_sctx = unsafe {
            let saved = new_sctx.map(|next| {
                let slot = super::retired::hosts::current_sctx
                    .get()
                    .cast::<ScriptContext>();
                let prev = ptr::read(slot);
                ptr::write(slot, next);
                prev
            });
            if sandbox {
                reovim_base::editor_globals::adjust_sandbox(1);
            }
            *eval_host::textlock() += 1;
            saved
        };
        Self {
            sandbox,
            emsg_off,
            saved_sctx,
        }
    }
}

impl Drop for EvalLockGuard {
    #[inline]
    fn drop(&mut self) {
        if self.emsg_off {
            reovim_base::editor_globals::add_emsg_off(-1);
        }
        // SAFETY: Restores the counters and `ScriptContext` saved in `EvalLockGuard::enter`.
        unsafe {
            if self.sandbox {
                reovim_base::editor_globals::adjust_sandbox(-1);
            }
            *eval_host::textlock() -= 1;
            if let Some(prev) = self.saved_sctx {
                ptr::write(
                    super::retired::hosts::current_sctx
                        .get()
                        .cast::<ScriptContext>(),
                    prev,
                );
            }
        }
    }
}

/// Pure Safe Rust decoder for single-letter Vimscript double-quoted string escapes.
#[inline]
pub fn decode_simple_escape(ch: u8) -> Option<u8> {
    match ch {
        b'b' => Some(8),
        b'e' => Some(27),
        b'f' => Some(12),
        b'n' => Some(10),
        b'r' => Some(13),
        b't' => Some(9),
        _ => None,
    }
}

/// Pure Safe Rust hex escape parser for `\x`/`\X` (2), `\u` (4), and `\U` (8) digits.
/// Returns `Some((value, digits_consumed))` if at least one hex digit is present.
#[inline]
pub fn parse_hex_escape(bytes: &[u8], max_digits: usize) -> Option<(u32, usize)> {
    let mut val = 0u32;
    let mut used = 0usize;
    for &b in bytes.iter().take(max_digits) {
        let digit = match b {
            b'0'..=b'9' => u32::from(b - b'0'),
            b'a'..=b'f' => u32::from(b - b'a' + 10),
            b'A'..=b'F' => u32::from(b - b'A' + 10),
            _ => break,
        };
        val = val.wrapping_shl(4).wrapping_add(digit);
        used += 1;
    }
    (used > 0).then_some((val, used))
}

/// Pure Safe Rust octal escape parser (`\0`..`\7`, up to 3 digits).
/// `bytes` must start at the first octal digit.
#[inline]
pub fn parse_octal_escape(bytes: &[u8]) -> (u8, usize) {
    let mut val = 0u8;
    let mut used = 0usize;
    for &b in bytes.iter().take(3) {
        if !(b'0'..=b'7').contains(&b) {
            break;
        }
        val = val.wrapping_shl(3).wrapping_add(b - b'0');
        used += 1;
    }
    (val, used)
}

/// Pure Safe Rust byte-slice index resolver for Vimscript `str[n1]` and `str[n1:n2]`.
#[inline]
pub fn resolve_byte_slice_range(
    len: usize,
    range: bool,
    mut n1: i64,
    mut n2: i64,
) -> Option<core::ops::Range<usize>> {
    let len_i64 = len as i64;
    if range {
        if n1 < 0 {
            n1 = (len_i64 + n1).max(0);
        }
        if n2 < 0 {
            n2 += len_i64;
        } else if n2 >= len_i64 {
            n2 = len_i64 - 1;
        }
        if n1 >= len_i64 || n2 < 0 || n1 > n2 {
            None
        } else {
            Some(n1 as usize..(n2 as usize + 1))
        }
    } else if n1 < 0 || n1 >= len_i64 {
        None
    } else {
        Some(n1 as usize..(n1 as usize + 1))
    }
}

/// Pure Safe Rust check for arithmetic `:let` operators disallowed on strings/env/registers.
#[inline]
pub fn is_invalid_string_let_op(op: u8) -> bool {
    matches!(op, b'+' | b'-' | b'*' | b'/' | b'%')
}

/// Pure Safe Rust NUL-terminated concatenation of two byte slices.
#[inline]
pub fn concat_cstr_bytes(prefix: &[u8], suffix: &[u8]) -> Vec<u8> {
    let mut owned = Vec::with_capacity(prefix.len() + suffix.len() + 1);
    owned.extend_from_slice(prefix);
    owned.extend_from_slice(suffix);
    owned.push(0);
    owned
}

/// Pure Safe Rust register name resolution for `:let @x` (`@@` maps to `"`).
#[inline]
pub fn resolve_register_code(ch: u8) -> i32 {
    if ch == b'@' {
        i32::from(b'"')
    } else {
        i32::from(ch as i8)
    }
}

/// Pure Safe Rust normalization for `v:register` (0 or space maps to `"`).
#[inline]
pub fn normalize_reg_var_byte(register: i32) -> u8 {
    if register == 0 || register == i32::from(b' ') {
        b'"'
    } else {
        register as u8
    }
}

/// Pure Safe Rust copy that translates embedded NUL bytes to Vim's internal `\n` representation.
#[inline]
pub fn copy_replacing_nul_with_nl(src: &[u8], dst: &mut [u8]) {
    debug_assert_eq!(src.len(), dst.len());
    for (out, &b) in dst.iter_mut().zip(src) {
        *out = if b == 0 { b'\n' } else { b };
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(i32)]
enum EncodeKind {
    String = 0,
    Echo = 1,
    Json = 2,
}

#[inline]
fn fresh_frame() -> EvaluatorFrame {
    EvaluatorFrame {
        expression: ExpressionFrame {
            variables: [
                std::cell::Cell::new(ptr::null_mut()),
                std::cell::Cell::new(ptr::null_mut()),
            ],
        },
    }
}

macro_rules! parser {
    ($name:ident, ($e:ident $(, $arg:ident: $ty:ty)*) -> $ret:ty, $body:block) => {
        #[allow(clippy::too_many_arguments, unused_variables)]
        pub(super) unsafe fn $name($e: &EvaluatorFrame, $($arg: $ty),*) -> $ret $body
    };
}
#[inline]
fn is_lua_partial_ref(
    tv: reovim_features::safe_facade::TypvalRef<'_>,
    lua_partial: *const Partial,
) -> bool {
    tv.as_partial_ptr()
        .is_some_and(|p| core::ptr::eq(p.cast::<Partial>(), lua_partial))
}
/// Pure Safe Rust scanner skipping unary `!`, `-`, `+` prefix operators and trailing
/// horizontal ASCII whitespace (`' '` / `'\t'`) in an expression slice.
#[inline]
fn skip_unary_leader_prefix(bytes: &[u8]) -> usize {
    let mut pos = 0usize;
    while matches!(bytes.get(pos), Some(b'!' | b'-' | b'+')) {
        pos += 1 + skip_ascii_horiz_ws(&bytes[pos + 1..]);
    }
    pos
}

/// One operand with its leading `!`/`-`/`+` and trailing subscripts, calls and method calls.
pub(super) fn eval7(
    e: &EvaluatorFrame,
    cursor: &mut Cursor<'_>,
    ret: &mut Value,
    mut context: Option<&mut EvalArg>,
    want_string: bool,
) -> bool {
    let evaluate = is_evaluating(context.as_deref());
    *ret = empty_value();
    let start = *cursor;
    cursor.advance(skip_unary_leader_prefix(cursor.bytes()));
    let mut leaders = cursor.since(start);
    let Some(_recurse) = ParserRecurseGuard::enter() else {
        safe_tv::emit_string_error(c"E1169: Expression too recursive: %s", cursor.rest());
        return false;
    };
    let literal = match cursor.peek() {
        b'0'..=b'9' => Some(
            eval_number(cursor, ret, evaluate, want_string)
                && (!evaluate || leaders.is_empty() || eval7_leader(ret, true, &mut leaders)),
        ),
        b'"' => Some(eval_string(cursor, ret, evaluate)),
        b'\'' => Some(eval_lit_string(cursor, ret, evaluate)),
        b'[' => Some(eval_list(e, cursor, ret, context.as_deref_mut())),
        b'#' if cursor.peek_at(1) == b'{' => {
            cursor.advance(1);
            eval_dict(e, cursor, ret, context.as_deref_mut(), true)
        }
        b'{' => userfunc::get_lambda_tv(cursor, ret, evaluate)
            .or_else(|| eval_dict(e, cursor, ret, context.as_deref_mut(), false)),
        b'&' => Some(eval_option(e, cursor, Some(&mut *ret), evaluate)),
        b'$' if matches!(cursor.peek_at(1), b'"' | b'\'') => {
            eval_interp_string(e, cursor, ret, evaluate);
            Some(true)
        }
        b'$' => Some(eval_env_var(cursor, ret, evaluate)),
        b'@' => {
            cursor.advance(1);
            if evaluate {
                ValueMut::from_value(ret).set_owned_string(register_contents(cursor.peek()));
            }
            cursor.advance(1);
            Some(true)
        }
        b'(' => {
            cursor.advance_white(1);
            let parsed = eval1(e, cursor, ret, context.as_deref_mut());
            let closed = cursor.peek() == b')';
            if closed {
                cursor.advance(1);
            } else if parsed {
                safe_tv::emit_error(c"E110: Missing ')'");
                safe_tv::clear_val(ret);
            }
            Some(parsed && closed)
        }
        _ => None,
    };
    let parsed =
        literal.unwrap_or_else(|| eval_name(e, cursor, ret, context.as_deref_mut(), evaluate));
    cursor.skip_white();
    parsed
        && handle_subscript(e, cursor, ret, context, true)
        && (!evaluate || leaders.is_empty() || eval7_leader(ret, false, &mut leaders))
}
/// The contents of a register as an owned string, null when it is empty.
fn register_contents(name: u8) -> *mut u8 {
    // SAFETY: any register name is allowed; the result is NULL or an owned C string.
    unsafe {
        crate::upcalls_l5_input::reovim_upcall_l5i_reg_get_contents(i32::from(name as i8), 2).cast()
    }
}
/// The `v:lua` value, whose only use is a call of `v:lua.name()`.
fn lua_callable() -> Value {
    let mut value = empty_value();
    // SAFETY: the partial behind `v:lua` lives as long as the editor.
    unsafe {
        let partial = super::vars::reovim_vars_get_partial(101_i32);
        if !partial.is_null() {
            (*partial).refs += 1;
            value.kind = PARTIAL;
            value.data.pointer = partial.cast();
        }
    }
    value
}
pub(super) fn is_lua_callable(value: &Value) -> bool {
    // SAFETY: only the address is used.
    let lua = unsafe { super::vars::reovim_vars_get_partial(101_i32) };
    is_lua_partial_ref(TypvalRef::from_ref(value), lua)
}
/// A variable, or a call of a function by name.
fn eval_name(
    e: &EvaluatorFrame,
    cursor: &mut Cursor<'_>,
    ret: &mut Value,
    context: Option<&mut EvalArg>,
    evaluate: bool,
) -> bool {
    let Ok(name) = read_name(e, cursor, evaluate, true) else {
        return false;
    };
    let (text, len) = (name.as_cstr(), name.len());
    if cursor.peek_after_white() == b'(' {
        cursor.skip_white();
        return eval_func(e, cursor, context, (text, len), ret, None);
    }
    if evaluate {
        return variable_value(e, (text, len), ret, true, false);
    }
    note_local_use(text, len);
    if text.to_bytes().starts_with(b"v:lua.") {
        *ret = lua_callable();
    }
    true
}
/// Reads the variable named by the first `len` bytes of `text`.
pub(super) fn variable_value(
    e: &EvaluatorFrame,
    (text, len): (&CStr, usize),
    ret: &mut Value,
    verbose: bool,
    no_autoload: bool,
) -> bool {
    let name = text.as_ptr().cast();
    // SAFETY: `text` is NUL-terminated and at least `len` bytes long.
    unsafe {
        eval_variable(
            e,
            name,
            len as i32,
            ret,
            ptr::null_mut(),
            verbose,
            no_autoload,
        ) != 0
    }
}
/// Tells the lambda being parsed, if any, that its body names this variable or function.
fn note_local_use(text: &CStr, len: usize) {
    // SAFETY: `text` is NUL-terminated and at least `len` bytes long.
    unsafe { vars::reovim_vars_check(text.as_ptr().cast(), len) };
}
/// Calls the function `name` with the arguments at the cursor; `base` is a method's receiver.
fn eval_func(
    e: &EvaluatorFrame,
    cursor: &mut Cursor<'_>,
    context: Option<&mut EvalArg>,
    (text, len): (&CStr, usize),
    ret: &mut Value,
    base: Option<&mut Value>,
) -> bool {
    let evaluate = is_evaluating(context.as_deref());
    if !evaluate {
        note_local_use(text, len);
    }
    let mut length = len as i32;
    let mut partial = ptr::null_mut();
    let mut found_var = false;
    // SAFETY: `text` holds at least `len` bytes; the name found is `length` bytes long and is
    // copied before anything can free the variable that holds it.
    let name = OwnedXString::from_raw(unsafe {
        let found = deref_func_name(
            e,
            text.as_ptr().cast(),
            &mut length,
            &mut partial,
            !evaluate,
            &mut found_var,
        );
        crate::value::duplicate_bytes(core::slice::from_raw_parts(found, length as usize))
    });
    let line = eval_host::cursor_line();
    let mut call = FuncExec {
        firstline: line,
        lastline: line,
        evaluate,
        partial,
        basetv: base.map_or(ptr::null_mut(), ptr::from_mut),
        found_var,
        ..FuncExec::evaluated()
    };
    let name = name.as_cstr().unwrap_or(c"");
    let called = get_func_tv(e, (name, length), ret, cursor, context, &mut call);
    if !evaluate && ret.kind == UNKNOWN && cursor.peek() == b'(' {
        ret.kind = FUNC;
        ret.data.string = crate::value::host::empty().cast_mut();
    }
    if evaluate && safe_tv::is_aborting() {
        if called {
            safe_tv::clear_val(ret);
        }
        return false;
    }
    called
}
/// `->{lambda}(args)`.
fn eval_lambda(
    e: &EvaluatorFrame,
    cursor: &mut Cursor<'_>,
    ret: &mut Value,
    context: Option<&mut EvalArg>,
    verbose: bool,
) -> bool {
    let evaluate = is_evaluating(context.as_deref());
    cursor.advance(2);
    let mut base = core::mem::replace(ret, empty_value());
    let called = if userfunc::get_lambda_tv(cursor, ret, evaluate) != Some(true) {
        false
    } else if cursor.peek() == b'(' {
        let site = CallSite {
            selfdict: ptr::null_mut(),
            base: Some(&mut base),
            lua_name: None,
        };
        call_func_rettv(e, cursor, context, ret, site)
    } else {
        if verbose {
            if cursor.peek_after_white() == b'(' {
                safe_tv::emit_error(c"E274: No white space allowed before parenthesis");
            } else {
                safe_tv::emit_string_error(c"E107: Missing parentheses: %s", c"lambda");
            }
        }
        safe_tv::clear_val(ret);
        false
    };
    if evaluate {
        safe_tv::clear_val(&mut base);
    }
    called
}
/// Pure Safe Rust cluster length over a slice `bytes` (clamped to `1..=bytes.len()`, `0` if empty).
#[inline]
fn cluster_len_slice_bytes(bytes: &[u8], arabic: bool) -> usize {
    let Some(&first) = bytes.first() else {
        return 0;
    };
    if first == 0 {
        return 1;
    }
    if first < 0x80 {
        let second = bytes.get(1).copied().unwrap_or(0);
        if second < 0x80 && !(first == b'\r' && second == b'\n') {
            return 1;
        }
    }
    reovim_base::grapheme::cluster_len_slice::<false>(bytes, arabic, |a, b, state| {
        reovim_base::utf8proc::grapheme_break_stateful(a, b, Some(state))
    })
    .min(bytes.len())
    .max(1)
}

/// Pure Safe Rust horizontal ASCII whitespace (`' '` or `'\t'`) prefix length.
#[inline]
fn skip_ascii_horiz_ws(bytes: &[u8]) -> usize {
    bytes
        .iter()
        .position(|&b| !matches!(b, b' ' | b'\t'))
        .unwrap_or(bytes.len())
}

fn has_non_ws_tail(bytes: &[u8]) -> bool {
    skip_ascii_horiz_ws(bytes) < bytes.len()
}

/// Pure Safe Rust decoder for backslash escapes inside double-quoted Vimscript strings
/// (`\b`, `\e`, `\f`, `\n`, `\r`, `\t`, `\xHH`, `\XHH`, `\uHHHH`, `\UHHHHHHHH`, and octal `\0`..`\7`).
/// `rest` starts immediately after `\`. Returns `Some(consumed)` when handled without `\<special>`
/// or literal cluster fallback (`Some(0)` preserves the original behavior when no hex digits follow).
fn decode_string_backslash_escape(rest: &[u8], out: &mut Vec<u8>) -> Option<usize> {
    let Some(&esc) = rest.first() else {
        return Some(0);
    };
    if let Some(decoded) = decode_simple_escape(esc) {
        out.push(decoded);
        return Some(1);
    }
    if matches!(esc, b'X' | b'x' | b'u' | b'U') {
        let is_hex = matches!(esc, b'x' | b'X');
        let max_digits = if is_hex {
            2
        } else if esc == b'u' {
            4
        } else {
            8
        };
        if let Some((val, used)) = parse_hex_escape(&rest[1..], max_digits) {
            if is_hex {
                out.push(val as u8);
            } else {
                let mut utf_buf = [0u8; 7];
                out.extend_from_slice(safe_tv::encode_utf_char(val as i32, &mut utf_buf));
            }
            return Some(1 + used);
        }
        return Some(0);
    }
    if (b'0'..=b'7').contains(&esc) {
        let (val, used) = parse_octal_escape(rest);
        out.push(val);
        return Some(used);
    }
    None
}

/// Pure Safe Rust flag builder for `\<special>` keycode scanning (`FKEY_CODE | ...`).
#[inline]
fn special_key_scan_flags(rest_after_lt: &[u8]) -> i32 {
    5 | if rest_after_lt.first() != Some(&b'*') {
        8
    } else {
        0
    }
}

/// Pure Safe Rust terminator check for Vimscript double-quoted or interpolated strings.
#[inline]
fn is_valid_string_terminator(bytes: &[u8], idx: usize, interpolate: bool) -> bool {
    bytes.get(idx) == Some(&b'"') || (interpolate && bytes.get(idx) == Some(&b'{'))
}

/// Length of the `<Key>` at the start of `bytes` (`<` included), `None` when it is no special key.
fn special_key_len(bytes: &[u8]) -> Option<usize> {
    let mut end = bytes.as_ptr();
    let mut modifiers = 0;
    let flags = special_key_scan_flags(&bytes[1..]);
    // SAFETY: at most `bytes.len()` bytes are read and `end` stays inside them.
    unsafe {
        let key = crate::keycodes::reovim_find_special_key(
            &mut end,
            bytes.len(),
            &mut modifiers,
            flags,
            ptr::null_mut(),
        );
        (key != 0).then(|| end.offset_from(bytes.as_ptr()) as usize)
    }
}

/// Appends the key code of the `<Key>` at the start of `bytes`; returns its length in the source.
fn push_special_key(bytes: &[u8], out: &mut Vec<u8>) -> Option<usize> {
    let mut end = bytes.as_ptr();
    let mut code = [0u8; 32];
    let flags = special_key_scan_flags(&bytes[1..]);
    // SAFETY: as in `special_key_len`; a key code needs far less than 32 bytes.
    let (len, used) = unsafe {
        let len = crate::keycodes::reovim_trans_special(
            &mut end,
            bytes.len(),
            code.as_mut_ptr(),
            flags,
            false,
            ptr::null_mut(),
        );
        (len as usize, end.offset_from(bytes.as_ptr()) as usize)
    };
    out.extend_from_slice(&code[..len]);
    (len != 0).then_some(used)
}

/// `"text"`.
fn eval_string(cursor: &mut Cursor<'_>, ret: &mut Value, evaluate: bool) -> bool {
    if !evaluate {
        return read_string(cursor, None, false);
    }
    let mut text = Vec::new();
    let valid = read_string(cursor, Some(&mut text), false);
    if valid {
        safe_tv::set_string_bytes(ret, &text);
    }
    valid
}

/// Moves over `"text"`, or with `interpolate` over the part of `$"text{expr}"` up to the next `{`
/// or the end, and appends the text to `out`.
pub(super) fn read_string(
    cursor: &mut Cursor<'_>,
    out: Option<&mut Vec<u8>>,
    interpolate: bool,
) -> bool {
    let source = cursor.bytes();
    let arabic = crate::value::mbyte::arabic_shaping();
    let off = usize::from(!interpolate);
    let mut idx = off;
    while idx < source.len() && source[idx] != b'"' {
        let b = source[idx];
        if b == b'\\' && idx + 1 < source.len() {
            idx += 1;
            if source[idx] == b'<'
                && let Some(len) = special_key_len(&source[idx..])
            {
                idx += len.saturating_sub(1);
            }
        } else if interpolate && matches!(b, b'{' | b'}') {
            if b == b'{' && source.get(idx + 1) != Some(&b'{') {
                break;
            }
            idx += 1;
            if b == b'}' && source.get(idx) != Some(&b'}') {
                safe_tv::emit_string_error(STRAY_CURLY, cursor.rest());
                return false;
            }
        }
        idx += cluster_len_slice_bytes(&source[idx..], arabic);
    }
    if !is_valid_string_terminator(source, idx, interpolate) {
        safe_tv::emit_string_error(c"E114: Missing quote: %s", cursor.rest());
        return false;
    }
    let Some(out) = out else {
        cursor.advance(idx + off);
        return true;
    };
    out.reserve(idx.saturating_sub(off));
    let mut pos = off;
    while pos < source.len() && source[pos] != b'"' {
        match source[pos] {
            b'\\' => {
                pos += 1;
                if let Some(consumed) = decode_string_backslash_escape(&source[pos..], out) {
                    pos += consumed;
                    continue;
                }
                if source[pos] == b'<'
                    && let Some(consumed) = push_special_key(&source[pos..], out)
                {
                    pos += consumed;
                    continue;
                }
            }
            b'{' if interpolate && source.get(pos + 1) != Some(&b'{') => break,
            b'{' | b'}' if interpolate => pos += 1,
            _ => {}
        }
        let step = cluster_len_slice_bytes(&source[pos..], arabic);
        out.extend_from_slice(&source[pos..pos + step]);
        pos += step;
    }
    if source.get(pos) == Some(&b'"') && !interpolate {
        pos += 1;
    }
    cursor.advance(pos);
    true
}
/// Pure Safe Rust option scope prefix parser (`g:` -> `(2, 1)`, `l:` -> `(2, 2)`, else `(0, 0)`).
#[inline]
pub fn parse_option_scope_prefix(bytes: &[u8]) -> (usize, i32) {
    match bytes {
        [b'g', b':', ..] => (2, 1),
        [b'l', b':', ..] => (2, 2),
        _ => (0, 0),
    }
}

/// An option in an expression: `&name`, `&g:name` or `&l:name` (also with `+` for exists()).
struct OptionName<'a> {
    name: &'a [u8],
    /// Index in the option table, [`INVALID_OPTION`] when there is no such option.
    index: i32,
    /// Which value is meant: `0` the effective one, else the global or the local one.
    scope: i32,
}

/// Reads the option at the cursor; `None` leaves the cursor in place when no name follows.
fn read_option_name<'a>(cursor: &mut Cursor<'a>) -> Option<OptionName<'a>> {
    let mut end = *cursor;
    end.advance(1);
    let (skip, scope) = parse_option_scope_prefix(end.bytes());
    end.advance(skip);
    let start = end;
    let first = start.rest().as_ptr().cast::<u8>();
    let mut index = 0;
    // SAFETY: `first` starts a NUL-terminated string; the end found is NULL or inside it.
    let len = unsafe {
        let last = crate::options::reovim_find_option_end(first, &mut index);
        (!last.is_null()).then(|| last.offset_from(first) as usize)
    }?;
    end.advance(len);
    *cursor = end;
    Some(OptionName {
        name: end.since(start),
        index,
        scope,
    })
}

/// # Safety
/// `*arg` points to `&` or `+` in a NUL-terminated string; `index` and `flags` are writable.
pub unsafe extern "C-unwind" fn reovim_find_option_var_end(
    arg: *mut *const u8,
    index: *mut i32,
    flags: *mut i32,
) -> *const u8 {
    // SAFETY: forwarded from the caller.
    unsafe {
        let mut cursor = Cursor::new(CStr::from_ptr((*arg).cast()));
        let Some(option) = read_option_name(&mut cursor) else {
            return ptr::null();
        };
        *index = option.index;
        *flags = option.scope;
        let end = (*arg).add(cursor.pos());
        *arg = end.sub(option.name.len());
        end
    }
}

/// The value of an option, `ret` being `None` when only its existence matters.
pub(super) fn eval_option(
    e: &EvaluatorFrame,
    cursor: &mut Cursor<'_>,
    ret: Option<&mut Value>,
    evaluate: bool,
) -> bool {
    let working = cursor.peek() == b'+';
    let Some(OptionName { name, index, scope }) = read_option_name(cursor) else {
        if ret.is_some() {
            safe_tv::emit_string_error(c"E112: Option name missing: %s", cursor.rest());
        }
        return false;
    };
    if !evaluate {
        return true;
    }
    let Ok(name) = CString::new(name) else {
        return false;
    };
    // SAFETY: `name` is NUL-terminated.
    let tty = unsafe {
        crate::value::expression::evaluator::vars::retired::reovim_evaluator_option_tty(
            name.as_ptr().cast(),
        )
    };
    if index == INVALID_OPTION && !tty {
        if ret.is_some() {
            safe_tv::emit_string_error(c"E113: Unknown option: %s", &name);
        }
        return false;
    }
    let Some(ret) = ret else {
        // SAFETY: `index` is a valid option index here unless `tty`.
        return !(working && !tty && unsafe { super::retired::hosts::is_option_hidden(index) });
    };
    // SAFETY: `name`/`index` were just resolved; both option value types share one C layout.
    *ret = unsafe {
        let value = core::mem::transmute::<crate::options::OptionValue, OptionValue>(if tty {
            crate::options::reovim_get_tty_option(name.as_ptr().cast())
        } else {
            crate::options::reovim_get_option_value(index, scope)
        });
        debug_assert!(value.kind != -1);
        optval_as_tv(e, value, true)
    };
    true
}

/// Pure Safe Rust parser for `.key` dictionary subscript syntax (`rest` begins immediately after `.`).
/// Returns `Some((key_len, after_ws_offset))` when at least one valid dictionary key byte is present.
#[inline]
fn parse_dot_dict_key(rest: &[u8]) -> Option<(usize, usize)> {
    let key_len = rest
        .iter()
        .take_while(|&&b| is_dict_char(i32::from(b as i8)))
        .count();
    if key_len == 0 {
        return None;
    }
    let after_ws = key_len + skip_ascii_horiz_ws(&rest[key_len..]);
    Some((key_len, after_ws))
}

/// `.key`, `[expr]` or `[first : last]` after a value.
fn eval_index(
    e: &EvaluatorFrame,
    cursor: &mut Cursor<'_>,
    ret: &mut Value,
    mut context: Option<&mut EvalArg>,
    verbose: bool,
) -> bool {
    let evaluate = is_evaluating(context.as_deref());
    if check_can_index_val(ret, evaluate, verbose) == 0 {
        return false;
    }
    if cursor.peek() == b'.' {
        // Without a key the cursor stays on the dot: ":let d." quotes it in E488.
        let rest = &cursor.bytes()[1..];
        let Some((len, next)) = parse_dot_dict_key(rest) else {
            return false;
        };
        cursor.advance(1 + next);
        return !evaluate
            || eval_index_inner(ret, false, None, None, false, Some(&rest[..len]), verbose);
    }
    let mut bound = |cursor: &mut Cursor<'_>, value: &mut OwnedValue| {
        eval1(e, cursor, value.as_mut(), context.as_deref_mut())
            && (!evaluate || safe_tv::check_str(value.as_value()))
    };
    let mut first = OwnedValue::empty();
    let mut second = OwnedValue::empty();
    cursor.advance_white(1);
    let has_first = cursor.peek() != b':';
    if has_first && !bound(cursor, &mut first) {
        return false;
    }
    let range = cursor.peek() == b':';
    let mut has_second = false;
    if range {
        cursor.advance_white(1);
        has_second = cursor.peek() != b']';
        if has_second && !bound(cursor, &mut second) {
            return false;
        }
    }
    if cursor.peek() != b']' {
        if verbose {
            safe_tv::emit_error(c"E111: Missing ']'");
        }
        return false;
    }
    cursor.advance_white(1);
    let first = has_first.then_some(first.as_value());
    let second = has_second.then_some(second.as_value());
    !evaluate || eval_index_inner(ret, range, first, second, false, None, verbose)
}
/// Pure Safe Rust subscript range resolver for `eval_index_inner`.
/// Rejects dictionary slicing (`E719`) when `range` is true and computes `(n1, n2)`.
fn resolve_index_bounds(
    kind: i32,
    first: Option<&Value>,
    second: Option<&Value>,
    range: bool,
    verbose: bool,
) -> Option<(i64, i64)> {
    let n1 = if kind != DICT {
        first.map_or(0, safe_tv::number_or_zero)
    } else {
        0
    };
    let n2 = if range {
        if kind == DICT {
            if verbose {
                safe_tv::emit_error(c"E719: Cannot slice a Dictionary");
            }
            return None;
        }
        second.map_or(i64::MAX, safe_tv::number_or_zero)
    } else {
        0
    };
    Some((n1, n2))
}

/// Pure Safe Rust inclusive byte-slicing of a `NUMBER`/`STRING` `Value` in place.
fn slice_string_or_number_inclusive(ret: &mut Value, range: bool, n1: i64, n2: i64) {
    let mut buf = [0u8; 65];
    let s = safe_tv::get_string_buf(ret, &mut buf).unwrap_or(c"");
    let bytes = s.to_bytes();
    let out = if let Some(slice_range) = resolve_byte_slice_range(bytes.len(), range, n1, n2) {
        crate::value::duplicate_bytes(&bytes[slice_range])
    } else {
        ptr::null_mut()
    };
    safe_tv::clear_val(ret);
    ValueMut::from_value(ret).set_owned_string(out);
}

/// Pure Safe Rust temporary copy + replacement into `ret`.
#[inline]
fn replace_with_copy(ret: &mut Value, src: &Value) {
    let mut tmp = empty_value();
    safe_tv::copy_temporary(src, &mut tmp);
    safe_tv::clear_val(ret);
    *ret = tmp;
}

/// Replaces `ret` by its item at `first` or `key`, or by its slice from `first` to `second`.
#[allow(clippy::too_many_arguments)]
fn eval_index_inner(
    ret: &mut Value,
    range: bool,
    first: Option<&Value>,
    second: Option<&Value>,
    exclusive: bool,
    key: Option<&[u8]>,
    verbose: bool,
) -> bool {
    let Some((n1, n2)) = resolve_index_bounds(ret.kind, first, second, range, verbose) else {
        return false;
    };
    match ret.kind {
        NUMBER | STRING if exclusive => {
            let mut buf = [0u8; 65];
            let text = safe_tv::get_string_buf(ret, &mut buf).unwrap_or(c"");
            let out = if range {
                string_slice_cstr(text, n1, n2, true)
            } else {
                char_from_string_cstr(text, n1)
            };
            safe_tv::clear_val(ret);
            ValueMut::from_value(ret).set_owned_string(out);
        }
        NUMBER | STRING => slice_string_or_number_inclusive(ret, range, n1, n2),
        BLOB => {
            // SAFETY: a `BLOB` value holds a live blob or NULL.
            unsafe { blob_slice_index(ret.data.blob, range, n1, n2, exclusive, ret) };
        }
        LIST => {
            let list = TypvalRef::from_ref(ret).as_list_ptr();
            let list = list.unwrap_or(ptr::null_mut());
            // SAFETY: `list` is NULL or the live list in `ret`.
            return unsafe { list_slice_index(list, range, n1, n2, exclusive, ret, verbose) != 0 };
        }
        DICT => {
            let mut buf = [0u8; 65];
            let key = match key {
                Some(key) => key,
                None => match first.and_then(|v| safe_tv::get_string_buf(v, &mut buf)) {
                    Some(key) => key.to_bytes(),
                    None => return false,
                },
            };
            // SAFETY: a `DICT` value holds a live dictionary or NULL.
            let dict = TypvalRef::from_ref(ret)
                .as_dict_ptr()
                .map(|d| unsafe { &*d });
            let Some(value) = dict.and_then(|d| d.find_value(key)) else {
                if verbose && let Ok(key) = CString::new(key) {
                    safe_tv::emit_string_error(
                        c"E716: Key not present in Dictionary: \"%s\"",
                        &key,
                    );
                }
                return false;
            };
            if is_lua_callable(value) {
                return false;
            }
            replace_with_copy(ret, value);
        }
        _ => {}
    }
    true
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum SubscriptAction {
    Call,
    Lambda,
    Method,
    Index,
}

/// Pure Safe Rust parser for `.field(` after `v:lua` in `handle_subscript`.
/// Returns `Ok((name_start_offset, total_consumed))` when `rest` starts with `.` followed
/// by a valid `v:lua.<name>(` sequence, or `Err(consumed)` on invalid `v:lua` syntax.
#[inline]
fn parse_lua_subscript_call(rest: &[u8]) -> Result<(usize, usize), usize> {
    if rest.first() != Some(&b'.') {
        return Err(0);
    }
    let len = check_luafunc_name_bytes(&rest[1..], true);
    if len == 0 {
        Err(1)
    } else {
        Ok((1, 1 + len as usize))
    }
}

/// Pure Safe Rust classifier for the next subscript, call, lambda, or method step.
#[inline]
fn classify_subscript_step(
    next: &[u8],
    prev_is_horiz_ws: bool,
    ret_kind: i32,
    evaluate: bool,
) -> Option<SubscriptAction> {
    let first = *next.first()?;
    if first == b'-' && next.get(1) == Some(&b'>') {
        return Some(if next.get(2) == Some(&b'{') {
            SubscriptAction::Lambda
        } else {
            SubscriptAction::Method
        });
    }
    if prev_is_horiz_ws {
        return None;
    }
    match first {
        b'(' if !evaluate || matches!(ret_kind, FUNC | PARTIAL) => Some(SubscriptAction::Call),
        b'[' => Some(SubscriptAction::Index),
        b'.' if ret_kind == DICT => Some(SubscriptAction::Index),
        _ => None,
    }
}

/// A counted reference to the Dictionary that the last subscript was taken from.
struct SelfDict(*mut Dict);

impl SelfDict {
    const NONE: Self = Self(ptr::null_mut());

    fn retain(value: &Value) -> Self {
        let dict = TypvalRef::from_ref(value).as_dict_ptr();
        if let Some(dict) = dict {
            // SAFETY: `dict` is the live dictionary in `value`.
            unsafe { (*dict).refs += 1 };
        }
        Self(dict.unwrap_or(ptr::null_mut()))
    }
}

impl Drop for SelfDict {
    fn drop(&mut self) {
        // SAFETY: gives back the reference taken in `retain`; NULL is ignored.
        unsafe { dict_unref(self.0) };
    }
}

/// Everything that can follow a value: calls, indexes, `.key`, `->method()` and `->{lambda}()`.
/// On failure `ret` is cleared where the failing step does not do so itself.
pub(super) fn handle_subscript(
    e: &EvaluatorFrame,
    cursor: &mut Cursor<'_>,
    ret: &mut Value,
    mut context: Option<&mut EvalArg>,
    verbose: bool,
) -> bool {
    let evaluate = is_evaluating(context.as_deref());
    let mut dict = SelfDict::NONE;
    let mut lua_name = None;
    if is_lua_callable(ret) {
        if !evaluate {
            safe_tv::clear_val(ret);
        }
        let parsed = parse_lua_subscript_call(cursor.bytes());
        if let Ok((name_off, consumed)) = parsed {
            let mut name = *cursor;
            name.advance(name_off);
            lua_name = Some(name);
            cursor.advance(consumed);
        } else if let Err(consumed) = parsed {
            cursor.advance(consumed);
            safe_tv::clear_val(ret);
            return false;
        }
    }
    let mut ok = true;
    while ok {
        let after_white = matches!(cursor.previous(), b' ' | b'\t');
        let action = classify_subscript_step(cursor.bytes(), after_white, ret.kind, evaluate);
        let Some(action) = action else {
            break;
        };
        let context = context.as_deref_mut();
        match action {
            SubscriptAction::Call => {
                let site = CallSite {
                    selfdict: dict.0,
                    base: None,
                    lua_name,
                };
                ok = call_func_rettv(e, cursor, context, ret, site);
                if safe_tv::is_aborting() {
                    if ok {
                        safe_tv::clear_val(ret);
                    }
                    ok = false;
                }
                dict = SelfDict::NONE;
            }
            SubscriptAction::Lambda => ok = eval_lambda(e, cursor, ret, context, verbose),
            SubscriptAction::Method => ok = eval_method(e, cursor, ret, context, verbose),
            SubscriptAction::Index => {
                dict = SelfDict::retain(ret);
                ok = eval_index(e, cursor, ret, context, verbose);
                if !ok {
                    safe_tv::clear_val(ret);
                }
            }
        }
    }
    if !dict.0.is_null() && matches!(ret.kind, FUNC | PARTIAL) {
        // SAFETY: both are live; the callable takes its own reference.
        unsafe { set_selfdict(e, ret, dict.0) };
    }
    ok
}
parser!(set_selfdict, (e, ret: *mut Value, dict: *mut Dict) -> (), {
    // SAFETY: `ret` is a live `Value` and `dict` is a live `Dict`.
    unsafe {
        let _ = e;
        if let Some(partial_ptr) = TypvalRef::from_ref(&*ret).as_partial_ptr() {
            let partial = partial_ptr.cast::<Partial>();
            if !(*partial).auto && !(*partial).dict.is_null() {
                return;
            }
        }
        userfunc::reovim_user_make_partial(dict, ret);
    }
});
parser!(var_item_copy, (e, conversion: *const c_void, source: *const Value, target: *mut Value, deep: bool, copy_id: i32) -> i32, {
    // SAFETY: `source` is a live `Value`, `target` is writable, and optional `conversion` is live.
    unsafe {
        let Some(_recurse) = CopyRecurseGuard::enter() else {
            safe_tv::emit_error(c"E698: Variable nested too deep for making a copy");
            return 0;
        };
        let mut result = 1;
        match (*source).kind {
            NUMBER | FLOAT | FUNC | PARTIAL | BOOL | SPECIAL => {
                safe_tv::copy_temporary(&*source, &mut *target);
            }
            STRING => {
                let src_ref = &*source;
                let dst_ref = &mut *target;
                if let Some(str_ptr) = TypvalRef::from_ref(src_ref).as_str_ptr()
                    && !conversion.is_null()
                    && (*conversion.cast::<crate::value::mbyte::Conversion>()).kind != 0
                {
                    let mut s = crate::value::mbyte::reovim_string_convert_ext(
                        conversion.cast(),
                        str_ptr.cast_mut(),
                        ptr::null_mut(),
                        ptr::null_mut(),
                    );
                    if s.is_null() {
                        s = TypvalRef::from_ref(src_ref)
                            .as_nonnull_str_bytes()
                            .map_or(ptr::null_mut(), crate::value::duplicate_bytes);
                    }
                    ValueMut::from_value(dst_ref).set_owned_string(s);
                } else {
                    safe_tv::copy_temporary(src_ref, dst_ref);
                }
            }
            LIST => {
                let list = TypvalRef::from_ref(&*source).as_list_ptr();
                (*target).kind = LIST;
                (*target).lock = 0;
                let out = match list {
                    None => ptr::null_mut(),
                    Some(l) if copy_id != 0 && (*l).copy_id == copy_id => {
                        let copy = (*l).copy_list;
                        if !copy.is_null() {
                            (*copy).refs += 1;
                        }
                        copy
                    }
                    Some(l) => list_copy(conversion, l, deep, copy_id),
                };
                (*target).data.list = out;
                if out.is_null() && list.is_some() {
                    result = 0;
                }
            }
            BLOB => blob_copy((*source).data.blob, target),
            DICT => {
                let dict = TypvalRef::from_ref(&*source).as_dict_ptr();
                (*target).kind = DICT;
                (*target).lock = 0;
                let out = match dict {
                    None => ptr::null_mut(),
                    Some(d) if copy_id != 0 && (*d).copy_id == copy_id => {
                        let copy = (*d).copy_dict;
                        (*copy).refs += 1;
                        copy
                    }
                    Some(d) => dict_copy(conversion, d, deep, copy_id),
                };
                (*target).data.dict = out;
                if out.is_null() && dict.is_some() {
                    result = 0;
                }
            }
            _ => {
                safe_tv::emit_internal_error(c"var_item_copy(UNKNOWN)");
                result = 0;
            }
        }
        result
    }
});
/// Pure Safe Rust prefix length of a `v:lua.*` callable identifier (`[A-Za-z0-9_.\-']*`).
#[inline]
pub fn skip_luafunc_name_bytes(source: &[u8]) -> usize {
    source
        .iter()
        .take_while(|&&b| b.is_ascii_alphanumeric() || matches!(b, b'_' | b'-' | b'.' | b'\''))
        .count()
}

/// Pure Safe Rust `check_luafunc_name`: returns byte length when `source` ends with `(` (if `paren`)
/// or end-of-slice (if `!paren`), else `0`.
#[inline]
pub fn check_luafunc_name_bytes(source: &[u8], paren: bool) -> i32 {
    let n = skip_luafunc_name_bytes(source);
    let ok = if paren {
        source.get(n) == Some(&b'(')
    } else {
        n == source.len()
    };
    if ok { n as i32 } else { 0 }
}

/// # Safety
/// `source` is a valid NUL-terminated C string per caller contract.
pub unsafe extern "C-unwind" fn reovim_skip_luafunc_name(source: *const u8) -> *const u8 {
    // SAFETY: `source` is a valid NUL-terminated C string per caller contract.
    unsafe {
        let bytes = core::ffi::CStr::from_ptr(source.cast()).to_bytes();
        source.add(skip_luafunc_name_bytes(bytes))
    }
}

/// # Safety
/// `source` is a valid NUL-terminated C string per caller contract.
pub unsafe extern "C-unwind" fn reovim_check_luafunc_name(source: *const u8, paren: bool) -> i32 {
    // SAFETY: `source` is a valid NUL-terminated C string per caller contract.
    let bytes = unsafe { core::ffi::CStr::from_ptr(source.cast()).to_bytes() };
    check_luafunc_name_bytes(bytes, paren)
}
/// Pure Safe Rust variable flavour classification matching Vim's `var_flavour`:
/// - `1` (`VAR_FLAVOUR_DEFAULT`): does not start with an ASCII uppercase letter
/// - `2` (`VAR_FLAVOUR_SESSION`): starts with uppercase and contains at least one lowercase letter
/// - `4` (`VAR_FLAVOUR_SHADA`): starts with uppercase and contains no lowercase letters
#[inline]
pub fn classify_variable_bytes(source: &[u8]) -> i32 {
    let Some((&first, rest)) = source.split_first() else {
        return 1;
    };
    if !first.is_ascii_uppercase() {
        return 1;
    }
    if rest.iter().any(u8::is_ascii_lowercase) {
        2
    } else {
        4
    }
}

/// # Safety
/// `source` is a valid NUL-terminated C string per the caller contract.
pub unsafe extern "C-unwind" fn classify_variable(source: *const u8) -> i32 {
    // SAFETY: `source` is a valid NUL-terminated C string per the caller contract.
    let bytes = unsafe { core::ffi::CStr::from_ptr(source.cast()).to_bytes() };
    classify_variable_bytes(bytes)
}
pub use classify_variable as reovim_var_flavour;
parser!(get_v_event, (e, saved: *mut SavedEvent) -> *mut Dict, {
    // SAFETY: `saved` is a writable `SavedEvent`; `v:event` dict is initialized by runtime.
    unsafe {
        let _ = e;
        let event = vars::reovim_vars_get_dict(*super::vars::retired::var_runtime_host::init_indices().add(4));
        let table = ptr::addr_of_mut!((*event).table);
        (*saved).saved = (*table).used > 0;
        if (*saved).saved {
            ptr::copy_nonoverlapping(table, ptr::addr_of_mut!((*saved).table), 1);
            crate::hashtab::reovim_hash_init(table);
        }
        event
    }
});
parser!(restore_v_event, (e, event: *mut Dict, saved: *mut SavedEvent) -> (), {
    // SAFETY: `event` and `saved` match a prior `get_v_event` call.
    unsafe {
        dict_free_contents(event);
        let table = ptr::addr_of_mut!((*event).table);
        if (*saved).saved {
            ptr::copy_nonoverlapping(ptr::addr_of!((*saved).table), table, 1);
        } else {
            crate::hashtab::reovim_hash_init(table);
        }
    }
});
parser!(eval_expr_ext, (e, source: *mut u8, command: *mut c_void, simple: bool) -> *mut Value, {
    // SAFETY: `source` is a NUL-terminated expression and `command` is NULL or a live `ExCommand`.
    unsafe {
        let tv = crate::allocation::xmalloc(size_of::<Value>()).cast();
        let mut context = EvalArg::parsing();
        fill_evalarg_from_eap(
            e,
            &mut context,
            command,
            !command.is_null() && (*command.cast::<userfunc::ExCommand>()).skip != 0,
        );
        let result = if simple {
            eval0_simple_funccal(e, source, tv, command, &mut context)
        } else {
            eval0(e, source, tv, command, &mut context)
        };
        let out = if result == 0 {
            crate::allocation::xfree(tv.cast());
            ptr::null_mut()
        } else {
            tv
        };
        clear_evalarg(e, &mut context, command);
        out
    }
});
/// Calls a Vimscript function into an owned `Value`, returning `None` on failure.
#[inline]
fn call_vim_func_owned(name: *const u8, argc: i32, args: *mut Value) -> Option<OwnedValue> {
    let mut ret = OwnedValue::empty();
    let frame = fresh_frame();
    // SAFETY: `name` is a NUL-terminated function name and `args` holds `argc` live `Value`s.
    if unsafe { call_vim_function(&frame, name, argc, args, ret.as_mut_ptr()) } == 0 {
        None
    } else {
        Some(ret)
    }
}

/// # Safety
/// `name` is a NUL-terminated function name and `args` holds `argc` live `Value`s.
pub unsafe extern "C-unwind" fn reovim_call_func_retstr(
    name: *const u8,
    argc: i32,
    args: *mut Value,
) -> *mut c_void {
    let Some(ret) = call_vim_func_owned(name, argc, args) else {
        return ptr::null_mut();
    };
    let mut buf = [0u8; 65];
    let s = safe_tv::get_string_buf(ret.as_value(), &mut buf).unwrap_or(c"");
    crate::value::duplicate_bytes(s.to_bytes()).cast()
}

/// # Safety
/// `name` is a NUL-terminated function name and `args` holds `argc` live `Value`s.
pub unsafe extern "C-unwind" fn reovim_call_func_retlist(
    name: *const u8,
    argc: i32,
    args: *mut Value,
) -> *mut c_void {
    let Some(ret) = call_vim_func_owned(name, argc, args) else {
        return ptr::null_mut();
    };
    let taken = ret.take();
    TypvalRef::from_ref(&taken)
        .as_list_ptr()
        .unwrap_or(ptr::null_mut())
        .cast()
}
/// Pure Safe Rust byte-index to character-index conversion on a line slice (`buf_byteidx_to_charidx`).
pub fn byteidx_to_charidx_bytes(
    line: &[u8],
    byte: i32,
    cluster_len: impl Fn(&[u8]) -> usize,
) -> i32 {
    if line.is_empty() {
        return 0;
    }
    let mut offset = 0usize;
    let mut count = 0i32;
    while offset < line.len() && (offset as isize) <= (byte as isize) {
        let step = cluster_len(&line[offset..]).max(1).min(line.len() - offset);
        offset += step;
        count += 1;
    }
    if offset == line.len() && byte != 0 && (offset as isize) == (byte as isize) {
        count += 1;
    }
    count - 1
}

/// Pure Safe Rust character-index to byte-index conversion on a line slice (`buf_charidx_to_byteidx`).
pub fn charidx_to_byteidx_bytes(
    line: &[u8],
    mut character: i32,
    cluster_len: impl Fn(&[u8]) -> usize,
) -> i32 {
    let mut offset = 0usize;
    while offset < line.len() {
        character = character.wrapping_sub(1);
        if character <= 0 {
            break;
        }
        let step = cluster_len(&line[offset..]).max(1).min(line.len() - offset);
        offset += step;
    }
    offset as i32
}

/// Borrows a buffer's line bytes and `'arabicshape'` state for index conversions.
fn with_buf_line_bytes(buffer: *mut c_void, line: i32, f: impl FnOnce(&[u8], bool) -> i32) -> i32 {
    let arabic = crate::value::mbyte::arabic_shaping();
    // SAFETY: `buffer` is NULL or a valid `buf_T*` with live memfile/line storage.
    let bytes = unsafe {
        let Some(buf_ref) = reovim_state::typed_refs::BufferRef::from_raw(buffer) else {
            return -1;
        };
        if buf_ref
            .read(reovim_state::typed_refs::buf::MEMFILE)
            .is_null()
        {
            return -1;
        }
        let line = line.min(buf_ref.read(reovim_state::typed_refs::buf::LINES));
        let s = crate::storage::memline::reovim_ml_get_buf(buffer, line);
        core::ffi::CStr::from_ptr(s.cast()).to_bytes()
    };
    f(bytes, arabic)
}

/// # Safety
/// `buffer` is NULL or a valid `buf_T*` with live memfile/line storage.
pub unsafe extern "C-unwind" fn reovim_buf_byteidx_to_charidx(
    buffer: *mut c_void,
    line: i32,
    byte: i32,
) -> i32 {
    with_buf_line_bytes(buffer, line, |bytes, arabic| {
        byteidx_to_charidx_bytes(bytes, byte, |rest| cluster_len_slice_bytes(rest, arabic))
    })
}

/// # Safety
/// `buffer` is NULL or a valid `buf_T*` with live memfile/line storage.
pub unsafe extern "C-unwind" fn reovim_buf_charidx_to_byteidx(
    buffer: *mut c_void,
    line: i32,
    character: i32,
) -> i32 {
    with_buf_line_bytes(buffer, line, |bytes, arabic| {
        charidx_to_byteidx_bytes(bytes, character, |rest| {
            cluster_len_slice_bytes(rest, arabic)
        })
    })
}
/// Pure Safe Rust formatter for `typval_tostring` when `tv` is already borrowed.
#[inline]
fn typval_to_string_owned(tv: Option<&mut Value>, quotes: bool) -> *mut u8 {
    let Some(tv) = tv else {
        return crate::value::duplicate_bytes(b"(does not exist)");
    };
    if !quotes && let Some(bytes) = TypvalRef::from_ref(tv).as_str_bytes() {
        crate::value::duplicate_bytes(bytes)
    } else {
        encode_result(tv, None, EncodeKind::String)
    }
}

/// # Safety
/// `tv` is NULL or a live `Value`.
pub unsafe extern "C-unwind" fn reovim_typval_tostring(tv: *mut Value, quotes: bool) -> *mut u8 {
    // SAFETY: `tv` is NULL or a live `Value`.
    typval_to_string_owned(unsafe { tv.as_mut() }, quotes)
}
parser!(var_set_global, (e, name: *const u8, value: Value) -> (), {
    let mut value = value;
    with_saved_funccal(|| {
        // SAFETY: `name` is a NUL-terminated variable name; `value` is a valid `Value`.
        unsafe { eval_host::set_var(name, garray::string_len(name), &mut value, false) };
    });
});
#[inline]
pub(super) fn append_garray(array: &mut GArray, bytes: &[u8]) {
    if bytes.is_empty() {
        return;
    }
    // SAFETY: `array` is a live byte `GArray` and `bytes` is a valid slice.
    unsafe {
        garray::grow(array, bytes.len() as i32);
        ptr::copy_nonoverlapping(
            bytes.as_ptr(),
            array.data.add(array.len as usize),
            bytes.len(),
        );
        array.len += bytes.len() as i32;
    }
}
#[inline]
fn watched(dict: Option<&Dict>) -> bool {
    let Some(dict) = dict else {
        return false;
    };
    !ptr::eq(dict.watchers.next.cast_const(), &dict.watchers)
}
/// Appends the string value of the `{expr}` at the cursor to `out` and moves behind the `}`.
/// On failure the error is reported and the cursor stays at the `{`.
pub(super) fn eval_interp_expr(
    e: &EvaluatorFrame,
    cursor: &mut Cursor<'_>,
    out: &mut Vec<u8>,
    evaluate: bool,
) -> bool {
    let mut end = *cursor;
    end.advance_white(1);
    let start = end;
    let opened = start.peek() != 0;
    if opened && !skip_expression(e, &mut end) {
        return false;
    }
    end.skip_white();
    if !opened || end.peek() != b'}' {
        safe_tv::emit_string_error(c"E1279: Missing '}': %s", cursor.rest());
        return false;
    }
    if evaluate {
        let value = CString::new(end.since(start))
            .ok()
            .and_then(|expr| eval_to_string(e, &expr));
        let Some(value) = value.as_ref().and_then(OwnedXString::as_cstr) else {
            return false;
        };
        out.extend_from_slice(value.to_bytes());
    }
    end.advance(1);
    *cursor = end;
    true
}
/// Pure Safe Rust classification of the next chunk in an interpolated string.
#[derive(Debug, PartialEq, Eq)]
enum InterpScan<'a> {
    Literal(&'a [u8]),
    Escaped {
        prefix: &'a [u8],
        next_offset: usize,
    },
    Expr {
        prefix: &'a [u8],
        expr_offset: usize,
    },
    StrayCurly,
}

/// Scans `bytes` for the next `{`, `}`, `{{`, or `}}` interpolation boundary.
fn scan_interp_chunk(bytes: &[u8]) -> InterpScan<'_> {
    let Some(pos) = bytes.iter().position(|&b| matches!(b, b'{' | b'}')) else {
        return InterpScan::Literal(bytes);
    };
    let ch = bytes[pos];
    if bytes.get(pos + 1) == Some(&ch) {
        InterpScan::Escaped {
            prefix: &bytes[..pos + 1],
            next_offset: pos + 2,
        }
    } else if ch == b'}' {
        InterpScan::StrayCurly
    } else {
        InterpScan::Expr {
            prefix: &bytes[..pos],
            expr_offset: pos,
        }
    }
}

/// Replaces the `{expr}` parts of a heredoc line; `None` when one failed (which it has reported).
pub(super) fn eval_all_expr_in_str(text: &CStr) -> Option<Vec<u8>> {
    let frame = fresh_frame();
    let mut cursor = Cursor::new(text);
    let mut out = Vec::new();
    while cursor.peek() != 0 {
        match scan_interp_chunk(cursor.bytes()) {
            InterpScan::Literal(rest) => {
                out.extend_from_slice(rest);
                break;
            }
            InterpScan::Escaped {
                prefix,
                next_offset,
            } => {
                out.extend_from_slice(prefix);
                cursor.advance(next_offset);
            }
            InterpScan::StrayCurly => {
                safe_tv::emit_string_error(STRAY_CURLY, text);
                return None;
            }
            InterpScan::Expr {
                prefix,
                expr_offset,
            } => {
                out.extend_from_slice(prefix);
                cursor.advance(expr_offset);
                if !eval_interp_expr(&frame, &mut cursor, &mut out, true) {
                    return None;
                }
            }
        }
    }
    Some(out)
}

/// Pure Safe Rust predicate checking whether `next_byte` is an allowed terminator in `endchars`.
#[inline]
fn is_allowed_let_endchar(endchars: Option<&[u8]>, next_byte: u8) -> bool {
    endchars.is_none_or(|allowed| allowed.contains(&next_byte))
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum LetStringOp {
    Assign,
    Concat,
}

/// Pure Safe Rust classifier for `:let` assignment operators on string targets (`$ENV`, `@reg`).
#[inline]
fn parse_let_string_op_bytes(op: Option<&[u8]>) -> Result<LetStringOp, ()> {
    let Some(first) = op.and_then(|bytes| bytes.first().copied()) else {
        return Ok(LetStringOp::Assign);
    };
    if is_invalid_string_let_op(first) {
        Err(())
    } else if first == b'.' {
        Ok(LetStringOp::Concat)
    } else {
        Ok(LetStringOp::Assign)
    }
}

/// Validates and classifies `:let` operators on string targets (`$ENV`, `@reg`), emitting `E734`
/// for arithmetic operators.
fn check_let_string_target_op(operation: Option<&CStr>) -> Option<LetStringOp> {
    match parse_let_string_op_bytes(operation.map(CStr::to_bytes)) {
        Ok(kind) => Some(kind),
        Err(()) => {
            if let Some(op) = operation {
                safe_tv::emit_string_error(c"E734: Wrong variable type for %s=", op);
            }
            None
        }
    }
}

/// Pure Safe Rust check for trailing characters against `endchars` in `:let`.
fn check_let_endchars(endchars: Option<&[u8]>, next_byte: u8) -> bool {
    if !is_allowed_let_endchar(endchars, next_byte) {
        safe_tv::emit_error(c"E18: Unexpected characters in :let");
        return false;
    }
    true
}

/// Pure Safe Rust helper resolving the RHS string for `:let $ENV` / `:let @reg`,
/// concatenating `prev` when `.=` append mode is active.
fn resolve_let_string_rhs<'a>(
    tv: &'a Value,
    buf: &'a mut [u8; 65],
    prev: Option<&[u8]>,
    scratch: &'a mut Vec<u8>,
) -> Option<&'a CStr> {
    let cur = safe_tv::get_string_buf(tv, buf)?;
    if let Some(prev_bytes) = prev {
        *scratch = concat_cstr_bytes(prev_bytes, cur.to_bytes());
        CStr::from_bytes_with_nul(scratch).ok()
    } else {
        Some(cur)
    }
}

parser!(ex_let_env, (e, source: *mut u8, tv: *const Value, constant: bool, endchars: *const u8, operation: *const u8) -> *mut u8, {
    // SAFETY: `source` points to `$VAR`, `tv` is a live `Value`, `endchars`/`operation` are NULL or NUL-terminated.
    unsafe {
        if constant {
            safe_tv::emit_error(c"E996: Cannot lock an environment variable");
            return ptr::null_mut();
        }
        let mut arg = source.add(1).cast_const();
        let name = arg;
        let len = get_env_len(&e.expression, &mut arg);
        if len == 0 {
            safe_tv::emit_string_error(
                c"E475: Invalid argument: %s",
                CStr::from_ptr(source.cast()),
            );
            return ptr::null_mut();
        }
        let op_cstr = (!operation.is_null()).then(|| CStr::from_ptr(operation.cast()));
        let Some(let_op) = check_let_string_target_op(op_cstr) else {
            return ptr::null_mut();
        };
        let end_slice = (!endchars.is_null()).then(|| CStr::from_ptr(endchars.cast()).to_bytes());
        if !check_let_endchars(end_slice, *whitespace(arg.cast_mut())) {
            return ptr::null_mut();
        }
        if safe_tv::is_secure() {
            return ptr::null_mut();
        }
        let end = name.add(len as usize).cast_mut();
        let saved = *end;
        *end = 0;
        let previous = if let_op == LetStringOp::Concat {
            OwnedXString::from_raw(eval_host::getenv(name))
        } else {
            OwnedXString::null()
        };
        let prev_bytes = (!previous.is_null())
            .then(|| CStr::from_ptr(previous.as_ptr().cast()).to_bytes());
        let mut buf = [0u8; 65];
        let mut scratch = Vec::new();
        let out = if let Some(s) = resolve_let_string_rhs(&*tv, &mut buf, prev_bytes, &mut scratch)
        {
            crate::environment::access::reovim_vim_setenv_ext(name, s.as_ptr().cast());
            arg.cast_mut()
        } else {
            ptr::null_mut()
        };
        *end = saved;
        out
    }
});
parser!(ex_let_register, (e, source: *mut u8, tv: *const Value, constant: bool, endchars: *const u8, operation: *const u8) -> *mut u8, {
    // SAFETY: `source` points to `@reg`, `tv` is a live `Value`, `endchars`/`operation` are NULL or NUL-terminated.
    unsafe {
        if constant {
            safe_tv::emit_error(c"E996: Cannot lock a register");
            return ptr::null_mut();
        }
        let arg = source.add(1);
        let op_cstr = (!operation.is_null()).then(|| CStr::from_ptr(operation.cast()));
        let Some(let_op) = check_let_string_target_op(op_cstr) else {
            return ptr::null_mut();
        };
        let end_slice = (!endchars.is_null()).then(|| CStr::from_ptr(endchars.cast()).to_bytes());
        if !check_let_endchars(end_slice, *whitespace(arg.add(1))) {
            return ptr::null_mut();
        }
        let register = resolve_register_code(*arg);
        let previous = if let_op == LetStringOp::Concat {
            OwnedXString::from_raw(
                crate::upcalls_l5_input::reovim_upcall_l5i_reg_get_contents(register, 2).cast(),
            )
        } else {
            OwnedXString::null()
        };
        let prev_bytes = (!previous.is_null())
            .then(|| CStr::from_ptr(previous.as_ptr().cast()).to_bytes());
        let mut buf = [0u8; 65];
        let mut scratch = Vec::new();
        if let Some(s) = resolve_let_string_rhs(&*tv, &mut buf, prev_bytes, &mut scratch) {
            let bytes = s.to_bytes();
            crate::upcalls_l5_input::reovim_upcall_l5i_reg_write_contents(
                register,
                bytes.as_ptr(),
                bytes.len() as isize,
                0,
            );
            arg.add(1)
        } else {
            ptr::null_mut()
        }
    }
});
parser!(do_unlet_var, (e, value: *mut LValue, name_end: *mut u8, command: *mut c_void, _deep: i32) -> i32, {
    // SAFETY: `value` is a live `LValue`, `name_end` points into its mutable name buffer, `command` is a live `ExCommand`.
    unsafe {
        if (*value).tv.is_null() {
            let saved = *name_end;
            *name_end = 0;
            let result = if *(*value).name == b'$' {
                crate::environment::access::reovim_vim_unsetenv_ext((*value).name.add(1));
                1
            } else if !(*value).blob.is_null() {
                let force = (*command.cast::<userfunc::ExCommand>()).force != 0;
                if !force {
                    safe_tv::emit_string_error(
                        c"E108: No such variable: \"%s\"",
                        CStr::from_ptr((*value).name.cast()),
                    );
                }
                i32::from(force)
            } else {
                do_unlet(
                    e,
                    (*value).name,
                    (*value).len,
                    (*command.cast::<userfunc::ExCommand>()).force != 0,
                )
            };
            *name_end = saved;
            return result;
        }
        if (!(*value).list.is_null()
            && value_check_lock(
                &e.expression,
                (*(*value).list).lock,
                (*value).name,
                (*value).len,
            ))
            || (!(*value).dict.is_null()
                && value_check_lock(
                    &e.expression,
                    (*(*value).dict).lock,
                    (*value).name,
                    (*value).len,
                ))
        {
            return 0;
        }
        if (*value).range {
            tv_list_unlet_range(
                e,
                (*value).list,
                (*value).item,
                (*value).first,
                !(*value).empty_end,
                (*value).last,
            );
        } else if !(*value).list.is_null() {
            list_item_remove((*value).list, (*value).item);
        } else {
            let dict = (*value).dict;
            debug_assert!(!dict.is_null());
            let item = (*value).dict_item;
            let is_watched = watched(dict.as_ref());
            let mut old = OwnedValue::empty();
            let mut key = OwnedXString::null();
            if is_watched {
                safe_tv::copy_temporary(&(*item).value, old.as_mut());
                let source = ptr::addr_of!((*item).key).cast::<u8>();
                key = OwnedXString::from_raw(crate::value::duplicate_bytes(
                    CStr::from_ptr(source.cast()).to_bytes(),
                ));
            }
            dict_item_remove(dict, item);
            if is_watched {
                tv_dict_watcher_notify(
                    &e.expression,
                    dict,
                    key.as_ptr(),
                    ptr::null_mut(),
                    old.as_mut_ptr(),
                );
            }
        }
        1
    }
});
parser!(do_unlet, (e, name: *const u8, len: usize, force: bool) -> i32, {
    // SAFETY: `name` is a NUL-terminated variable name valid for `len` bytes.
    unsafe {
        let mut varname = ptr::null();
        let mut dict = ptr::null_mut();
        let mut table = find_var_ht_dict(e, name, len, &mut varname, &mut dict);
        if !table.is_null() && *varname != 0 {
            let mut d = userfunc::reovim_user_get_current_funccal_dict(table);
            if d.is_null() {
                d = if table == ptr::addr_of_mut!((*eval_host::global_dict()).table) {
                    eval_host::global_dict()
                } else if table == eval_host::compat_table() {
                    eval_host::vim_dict()
                } else {
                    let item =
                        find_var_in_ht(e, table, i32::from(*name as i8), c"".as_ptr().cast(), 0, 0);
                    TypvalRef::from_ref(&(*item).value)
                        .as_dict_ptr()
                        .unwrap_or(ptr::null_mut())
                };
                if d.is_null() {
                    safe_tv::emit_internal_error(c"do_unlet()");
                    return 0;
                }
            }
            let mut slot = crate::hashtab::reovim_hash_find(
                (*table).array,
                (*table).mask,
                varname,
                crate::value::host::removed(),
            );
            if !(*slot).is_live(crate::value::host::removed()) {
                slot = userfunc::reovim_user_find_hi_in_scoped_ht(name, &mut table);
            }
            if !slot.is_null() && (*slot).is_live(crate::value::host::removed()) {
                let item = dict_slot_item(slot);
                if var_check_fixed(e, i32::from((*item).flags), name, usize::MAX)
                    || var_check_ro(e, i32::from((*item).flags), name, usize::MAX)
                    || value_check_lock(&e.expression, (*d).lock, name, usize::MAX)
                {
                    return 0;
                }
                let is_watched = watched(dict.as_ref());
                let mut old = OwnedValue::empty();
                if is_watched {
                    safe_tv::copy_temporary(&(*item).value, old.as_mut());
                }
                vars::reovim_vars_delete(table, slot);
                if is_watched {
                    tv_dict_watcher_notify(
                        &e.expression,
                        dict,
                        varname,
                        ptr::null_mut(),
                        old.as_mut_ptr(),
                    );
                }
                return 1;
            }
        }
        if force {
            1
        } else {
            safe_tv::emit_string_error(
                c"E108: No such variable: \"%s\"",
                core::ffi::CStr::from_ptr(name.cast()),
            );
            0
        }
    }
});
#[derive(Clone, Copy)]
enum VimVarSlot {
    Register = 0,
    Exception = 1,
    Throwpoint = 2,
    PrevCount = 3,
    Count = 4,
    Count1 = 5,
}

#[inline]
fn with_vim_var<R>(slot: VimVarSlot, f: impl FnOnce(i32, &mut Value) -> R) -> R {
    // SAFETY: `slot` indexes the static 6-element `var_host::indices()` table of live `v:` slots.
    let (index, value) = unsafe {
        let index = *var_host::indices().add(slot as usize);
        let item = eval_host::variable_slot(index);
        (index, &mut (*item).value)
    };
    f(index, value)
}

pub(super) fn set_reg_var(register: i32) {
    with_vim_var(VimVarSlot::Register, |_, value| {
        let matches = TypvalRef::from_ref(value)
            .as_nonnull_str_bytes()
            .is_some_and(|b| i32::from(b.first().copied().unwrap_or(0) as i8) == register);
        if !matches {
            safe_tv::clear_val(value);
            safe_tv::set_string_bytes(value, &[normalize_reg_var_byte(register)]);
        }
    });
}

/// Pure Safe Rust reader/replacer for a runtime-owned `STRING` `Value` slot.
#[inline]
fn swap_string_value_slot(value: &mut Value, old: *mut u8) -> *mut u8 {
    if old.is_null() {
        TypvalRef::from_ref(value)
            .as_str_ptr()
            .map_or(ptr::null_mut(), <*const u8>::cast_mut)
    } else {
        ValueMut::from_value(value).set_owned_string(old);
        ptr::null_mut()
    }
}

#[inline]
fn swap_vim_var_string(slot: VimVarSlot, old: *mut u8) -> *mut u8 {
    with_vim_var(slot, |_, value| swap_string_value_slot(value, old))
}
fn set_vcount(count: i64, count1: i64, previous: bool) {
    if previous {
        let cur = with_vim_var(VimVarSlot::Count, |_, value| {
            TypvalRef::from_ref(value).as_number().unwrap_or(0)
        });
        with_vim_var(VimVarSlot::PrevCount, |_, value| {
            ValueMut::from_value(value).set_number(cur);
        });
    }
    with_vim_var(VimVarSlot::Count, |_, value| {
        ValueMut::from_value(value).set_number(count);
    });
    with_vim_var(VimVarSlot::Count1, |_, value| {
        ValueMut::from_value(value).set_number(count1);
    });
}
/// Whether `text` names a variable that exists, with any subscripts.
pub(super) fn var_exists(e: &EvaluatorFrame, text: &CStr) -> bool {
    let mut cursor = Cursor::new(text);
    let Ok(name) = read_name(e, &mut cursor, true, false) else {
        return false;
    };
    let mut value = OwnedValue::empty();
    let name = (name.as_cstr(), name.len());
    variable_value(e, name, value.as_mut(), false, true)
        && with_evaluate_context(|context| {
            handle_subscript(e, &mut cursor, value.as_mut(), Some(context), false)
        })
        && cursor.peek() == 0
}
parser!(var_redir_start, (e, name: *mut u8, append_value: bool) -> i32, {
    // SAFETY: `name` is a NUL-terminated lvalue expression; `var_host` globals are live.
    unsafe {
        if !is_name_start_char(i32::from(*name as i8)) {
            safe_tv::emit_error(c"E474: Invalid argument");
            return 0;
        }
        *var_host::redir_name() =
            crate::value::duplicate_bytes(CStr::from_ptr(name.cast()).to_bytes());
        *var_host::redir_value() = crate::allocation::xcalloc(1, size_of::<LValue>()).cast();
        *var_host::redir_array() = empty_byte_garray(500);
        *var_host::redir_end() = lvalue::get_lval(
            *var_host::redir_name(),
            ptr::null_mut(),
            *var_host::redir_value(),
            false,
            false,
            0,
            2,
        );
        let end = *var_host::redir_end();
        if end.is_null() || (**var_host::redir_value()).name.is_null() || *end != 0 {
            lvalue::clear_lval(&mut **var_host::redir_value());
            if !end.is_null() && *end != 0 {
                safe_tv::emit_string_error(
                    CStr::from_ptr(eval_host::trailing_arg().cast()),
                    CStr::from_ptr(end.cast()),
                );
            } else {
                safe_tv::emit_string_error(
                    c"E475: Invalid argument: %s",
                    core::ffi::CStr::from_ptr(name.cast()),
                );
            }
            *var_host::redir_end() = ptr::null_mut();
            var_redir_stop(e);
            return 0;
        }
        let before = reovim_base::editor_globals::called_emsg();
        reovim_base::editor_globals::set_did_emsg(0);
        let mut tv = Value {
            kind: STRING,
            lock: 0,
            data: Payload {
                string: crate::value::host::empty().cast_mut(),
            },
        };
        lvalue::set_var_lval(
            *var_host::redir_value(),
            end,
            &mut tv,
            true,
            false,
            if append_value {
                c".".as_ptr().cast()
            } else {
                c"=".as_ptr().cast()
            },
        );
        lvalue::clear_lval(&mut **var_host::redir_value());
        if reovim_base::editor_globals::called_emsg() > before {
            *var_host::redir_end() = ptr::null_mut();
            var_redir_stop(e);
            return 0;
        }
        1
    }
});
parser!(var_redir_str, (e, source: *const u8, length: i32) -> (), {
    // SAFETY: `source` is NUL-terminated (if `length == -1`) or readable for `length` bytes.
    unsafe {
        if (*var_host::redir_value()).is_null() {
            return;
        }
        let len = if length == -1 {
            garray::string_len(source)
        } else {
            length as usize
        };
        append_garray(
            &mut *var_host::redir_array(),
            core::slice::from_raw_parts(source, len),
        );
    }
});
pub(super) fn var_redir_stop(_e: &EvaluatorFrame) {
    // SAFETY: `var_host` redir pointers were initialized by `var_redir_start` or are NULL.
    unsafe {
        if !(*var_host::redir_value()).is_null() {
            if !(*var_host::redir_end()).is_null() {
                append_garray(&mut *var_host::redir_array(), b"\0");
                let mut tv = empty_value();
                ValueMut::from_value(&mut tv).set_owned_string((*var_host::redir_array()).data);
                *var_host::redir_end() = lvalue::get_lval(
                    *var_host::redir_name(),
                    ptr::null_mut(),
                    *var_host::redir_value(),
                    false,
                    false,
                    0,
                    2,
                );
                if !(*var_host::redir_end()).is_null()
                    && !(**var_host::redir_value()).name.is_null()
                {
                    lvalue::set_var_lval(
                        *var_host::redir_value(),
                        *var_host::redir_end(),
                        &mut tv,
                        false,
                        false,
                        c".".as_ptr().cast(),
                    );
                }
                lvalue::clear_lval(&mut **var_host::redir_value());
            }
            crate::allocation::xfree((*var_host::redir_array()).data.cast());
            (*var_host::redir_array()).data = ptr::null_mut();
            crate::allocation::xfree((*var_host::redir_value()).cast());
            *var_host::redir_value() = ptr::null_mut();
        }
        crate::allocation::xfree((*var_host::redir_name()).cast());
        *var_host::redir_name() = ptr::null_mut();
    }
}
/// Pure Safe Rust formatter writing `<prefix>:<name>\0` into `dst`.
#[inline]
fn write_prefixed_varname(prefix: u8, name: &[u8], dst: &mut [u8]) {
    debug_assert_eq!(dst.len(), name.len() + 3);
    dst[0] = prefix;
    dst[1] = b':';
    dst[2..2 + name.len()].copy_from_slice(name);
    dst[2 + name.len()] = 0;
}

parser!(cat_prefix_varname, (e, prefix: i32, name: *const u8) -> *mut u8, {
    // SAFETY: `name` is a NUL-terminated variable name; `prefix_buffer` is global scratch storage.
    unsafe {
        let name_bytes = core::ffi::CStr::from_ptr(name.cast()).to_bytes();
        let len = name_bytes.len() + 3;
        if len > *var_host::prefix_capacity() {
            crate::allocation::xfree((*var_host::prefix_buffer()).cast());
            *var_host::prefix_capacity() = len + 10;
            *var_host::prefix_buffer() = crate::allocation::xmalloc(len + 10).cast();
        }
        let out = *var_host::prefix_buffer();
        let dst = core::slice::from_raw_parts_mut(out, len);
        write_prefixed_varname(prefix as u8, name_bytes, dst);
        out
    }
});
/// Pure Safe Rust check for whether `name` can denote a Vimscript builtin function:
/// starts with ASCII lowercase, does not have a `:` scope prefix at index 1, and contains no `#`.
#[inline]
pub fn is_builtin_function_bytes(name: &[u8]) -> bool {
    let Some(&first) = name.first() else {
        return false;
    };
    if !first.is_ascii_lowercase() || name.get(1) == Some(&b':') {
        return false;
    }
    !name.contains(&b'#')
}

/// # Safety
/// Caller supplies a NUL-terminated string (if `length == -1`) or `length` readable bytes.
pub unsafe extern "C-unwind" fn reovim_builtin_function(name: *const u8, length: i32) -> bool {
    // SAFETY: Caller supplies a NUL-terminated string (if `length == -1`) or `length` readable bytes.
    let bytes = unsafe {
        if length == -1 {
            core::ffi::CStr::from_ptr(name.cast()).to_bytes()
        } else {
            core::slice::from_raw_parts(name, length as usize)
        }
    };
    is_builtin_function_bytes(bytes)
}
/// Pure Safe Rust script-prefix length (`<SID>`/`<SNR>` case-insensitively -> 5, `s:` -> 2, else 0).
#[inline]
pub fn eval_fname_script_bytes(name: &[u8]) -> i32 {
    if name.len() >= 5
        && name[0] == b'<'
        && (name[1..5].eq_ignore_ascii_case(b"SID>") || name[1..5].eq_ignore_ascii_case(b"SNR>"))
    {
        5
    } else if name.starts_with(b"s:") {
        2
    } else {
        0
    }
}

/// Pure Safe Rust `<SNR><id>_` binary prefix formatter (`[0x80, 0xfd, 0x52, ...]`).
/// Returns `Ok((buf, used))` or `Err(3)` when `script_id <= 0` is required.
#[inline]
fn format_sid_prefix_bytes(name: &[u8], script_id: i32) -> ([u8; 32], usize, Option<i32>) {
    let mut buf = [0u8; 32];
    buf[0] = 128;
    buf[1] = 253;
    buf[2] = 82;
    let mut used = 3;
    let needs_id =
        name.first() == Some(&b's') || name.get(2).is_some_and(|b| b.eq_ignore_ascii_case(&b'I'));
    if !needs_id {
        return (buf, used, None);
    }
    if script_id <= 0 {
        return (buf, used, Some(3));
    }
    let mut digits = [0u8; 16];
    let mut n = script_id as u32;
    let mut i = digits.len();
    while n > 0 {
        i -= 1;
        digits[i] = b'0' + (n % 10) as u8;
        n /= 10;
    }
    let num_slice = &digits[i..];
    buf[used..used + num_slice.len()].copy_from_slice(num_slice);
    used += num_slice.len();
    buf[used] = b'_';
    used += 1;
    (buf, used, None)
}

/// # Safety
/// `name` is a valid NUL-terminated C string.
pub unsafe extern "C-unwind" fn reovim_eval_fname_script(name: *const u8) -> i32 {
    // SAFETY: `name` is a valid NUL-terminated C string.
    let bytes = unsafe { core::ffi::CStr::from_ptr(name.cast()).to_bytes() };
    eval_fname_script_bytes(bytes)
}
/// Pure Safe Rust formatter assembling `<sid_prefix><suffix>\0` into `dst`.
#[inline]
fn write_sid_translated_name(sid_prefix: &[u8], suffix: &[u8], dst: &mut [u8]) {
    let total = sid_prefix.len() + suffix.len();
    debug_assert_eq!(dst.len(), total + 1);
    dst[..sid_prefix.len()].copy_from_slice(sid_prefix);
    dst[sid_prefix.len()..total].copy_from_slice(suffix);
    dst[total] = 0;
}

/// Pure Safe Rust arity computation `(required, optional, has_varargs)` from `Function` counts.
#[inline]
const fn compute_func_arity(args_len: i32, defaults_len: i32, varargs: i32) -> (i32, i32, bool) {
    let min = args_len - defaults_len;
    (min, args_len - min, varargs != 0)
}

parser!(fname_trans_sid, (e, name: *const u8, buffer: *mut u8, owned: *mut *mut u8, error: *mut i32) -> *mut u8, {
    // SAFETY: `name` is NUL-terminated; `buffer` has capacity >= 41 bytes; `owned` and `error` are writable.
    unsafe {
        let name_bytes = core::ffi::CStr::from_ptr(name.cast()).to_bytes();
        let prefix = eval_fname_script_bytes(name_bytes);
        if prefix == 0 {
            return name.cast_mut();
        }
        let suffix = &name_bytes[prefix as usize..];
        let (sid_buf, used, err) = format_sid_prefix_bytes(name_bytes, *eval_host::script_id());
        if let Some(code) = err {
            *error = code;
        }
        let len = used + suffix.len();
        let out = if len < 40 {
            buffer
        } else {
            let alloc = crate::allocation::xmalloc(len + 1).cast::<u8>();
            *owned = alloc;
            alloc
        };
        let dst = core::slice::from_raw_parts_mut(out, len + 1);
        write_sid_translated_name(&sid_buf[..used], suffix, dst);
        out
    }
});
parser!(get_func_arity, (e, name: *const u8, required: *mut i32, optional: *mut i32, varargs: *mut bool) -> i32, {
    // SAFETY: `name` is a NUL-terminated function name; output pointers are writable.
    unsafe {
        let builtin = crate::value::expression::evaluator::vars::retired::builtin_lookup(name);
        let (min, opt, has_varargs) = if !builtin.is_null() {
            (
                i32::from((*builtin).min),
                i32::from((*builtin).max) - i32::from((*builtin).min),
                false,
            )
        } else {
            let mut buffer = [0u8; 41];
            let mut owned = OwnedXString::null();
            let mut error = 5;
            let translated =
                fname_trans_sid(e, name, buffer.as_mut_ptr(), owned.slot_mut(), &mut error);
            let function = if error == 5 {
                userfunc::reovim_user_find_func(translated).cast::<c_void>()
            } else {
                ptr::null_mut()
            };
            drop(owned);
            if function.is_null() {
                return 0;
            }
            let f = &*function.cast::<userfunc::Function>();
            compute_func_arity(f.args.len, f.defaults.len, f.varargs)
        };
        *required = min;
        *optional = opt;
        *varargs = has_varargs;
        1
    }
});
parser!(deref_func_name, (e, name: *const u8, length: *mut i32, partial: *mut *mut Partial, no_autoload: bool, found: *mut bool) -> *mut u8, {
    // SAFETY: `name` is valid for `*length` bytes; optional `partial`/`found` are writable.
    unsafe {
        if !partial.is_null() {
            *partial = ptr::null_mut();
        }
        let item = find_var(
            e,
            name,
            *length as usize,
            ptr::null_mut(),
            i32::from(no_autoload),
        );
        if item.is_null() {
            return name.cast_mut();
        }
        if !found.is_null() {
            *found = true;
        }
        let tv = ptr::addr_of!((*item).value);
        match (*tv).kind {
            FUNC => {
                let name = (*tv).data.string;
                if name.is_null() {
                    *length = 0;
                    crate::value::host::empty().cast_mut()
                } else {
                    *length = garray::string_len(name) as i32;
                    name
                }
            }
            PARTIAL => {
                let Some(p) = TypvalRef::from_ref(&*tv)
                    .as_partial_ptr()
                    .map(<*mut c_void>::cast::<Partial>)
                else {
                    *length = 0;
                    return crate::value::host::empty().cast_mut();
                };
                if !partial.is_null() {
                    *partial = p;
                }
                let name = partial_name(e, p);
                *length = garray::string_len(name) as i32;
                name
            }
            _ => name.cast_mut(),
        }
    }
});
/// Pure Safe Rust helper copying a `LIST` value's elements into `argv` up to `limit` slots.
/// Returns `(argc, valid)`; sets `valid = false` and emits `E699` if the list exceeds `limit`.
fn collect_list_call_args(args: &Value, limit: i32, argv: &mut [Value; 21]) -> (i32, bool) {
    let mut argc = 0i32;
    let mut valid = true;
    for item in safe_tv::ListIter::from_val(args) {
        if argc == limit {
            safe_tv::emit_error(c"E699: Too many arguments");
            valid = false;
            break;
        }
        safe_tv::copy_temporary(item, &mut argv[argc as usize]);
        argc += 1;
    }
    (argc, valid)
}

/// Pure Safe Rust cleanup for `0..argc` initialized slots in a call `argv` buffer.
#[inline]
fn clear_call_argv(argv: &mut [Value; 21], mut argc: i32) {
    while argc > 0 {
        argc -= 1;
        safe_tv::clear_val(&mut argv[argc as usize]);
    }
}

parser!(func_call, (e, name: *mut u8, args: *const Value, partial: *mut Partial, dict: *mut Dict, ret: *mut Value) -> i32, {
    // SAFETY: `name` is NUL-terminated, `args` is a `LIST` `Value`, `ret` is writable, and `partial`/`dict` are NULL or live.
    // Only `0..argc` are caller-owned; slots at `argc..` may be used as scratch space by builtins (e.g. `f_termopen`).
    unsafe {
        let _ = e;
        let mut argv = [empty_value(); 21];
        let mut result = 0;
        let limit = 20 - if partial.is_null() { 0 } else { (*partial).argc };
        let (argc, valid) = collect_list_call_args(&*args, limit, &mut argv);
        if valid {
            let line = eval_host::cursor_line();
            let mut call = FuncExec {
                firstline: line,
                lastline: line,
                partial,
                selfdict: dict,
                ..FuncExec::evaluated()
            };
            result = eval_host::call_func(name, -1, ret, argc, argv.as_mut_ptr(), &mut call);
        }
        clear_call_argv(&mut argv, argc);
        result
    }
});
/// The most arguments a call can have.
const MAX_FUNC_ARGS: usize = 20;

/// Reads the `(arguments)` at the cursor into `argv`, which must hold unset values. Returns how
/// many were read and whether the list was complete.
pub(super) fn get_func_arguments(
    e: &EvaluatorFrame,
    cursor: &mut Cursor<'_>,
    mut context: Option<&mut EvalArg>,
    argv: &mut [Value],
) -> (usize, bool) {
    let mut argc = 0;
    let mut parsed = true;
    for slot in argv {
        cursor.advance_white(1);
        if matches!(cursor.peek(), b')' | b',' | 0) {
            break;
        }
        parsed = eval1(e, cursor, slot, context.as_deref_mut());
        if !parsed {
            break;
        }
        argc += 1;
        if cursor.peek() != b',' {
            break;
        }
    }
    cursor.skip_white();
    let closed = cursor.peek() == b')';
    if closed {
        cursor.advance(1);
    }
    (argc, parsed && closed)
}
/// Lists `args` for `test_garbagecollect_now()`, which must keep them; returns how many.
fn expose_arguments(args: &mut [Value]) -> i32 {
    // SAFETY: the array is a main-thread static of `*mut Value`; the caller takes the entries out
    // again before `args` goes away.
    unsafe {
        if !super::userfunc::retired::reovim_user_testing() {
            return 0;
        }
        let array = super::userfunc::retired::function_arguments();
        if (*array).itemsize == 0 {
            garray::reovim_ga_init(array, size_of::<*mut Value>() as i32, 50);
        }
        for arg in args.iter_mut() {
            garray::grow(array, 1);
            let slots = (*array).data.cast::<*mut Value>();
            slots.add((*array).len as usize).write(arg);
            (*array).len += 1;
        }
    }
    args.len() as i32
}
/// Calls `name` with the arguments at the cursor. `length` is that of the name, `-1` for all of it.
pub(super) fn get_func_tv(
    e: &EvaluatorFrame,
    (name, length): (&CStr, i32),
    ret: &mut Value,
    cursor: &mut Cursor<'_>,
    context: Option<&mut EvalArg>,
    call: &mut FuncExec,
) -> bool {
    let evaluate = is_evaluating(context.as_deref());
    // SAFETY: the partial of a call is live or NULL.
    let bound = unsafe { call.partial.as_ref() }.map_or(0, |p| p.argc as usize);
    let mut argv = [empty_value(); MAX_FUNC_ARGS + 1];
    let slots = &mut argv[..MAX_FUNC_ARGS.saturating_sub(bound)];
    let (argc, parsed) = get_func_arguments(e, cursor, context, slots);
    let mut called = false;
    if parsed {
        let exposed = expose_arguments(&mut argv[..argc]);
        // SAFETY: `name` is NUL-terminated. Only `0..argc` are ours; builtins such as
        // `f_termopen` use the slots behind them as scratch space.
        unsafe {
            let name = name.as_ptr().cast();
            called =
                eval_host::call_func(name, length, ret, argc as i32, argv.as_mut_ptr(), call) != 0;
            (*super::userfunc::retired::function_arguments()).len -= exposed;
        }
    } else if !safe_tv::is_aborting() && evaluate {
        let message = if argc == MAX_FUNC_ARGS {
            c"E740: Too many arguments for function %s"
        } else {
            c"E116: Invalid arguments for function %s"
        };
        // SAFETY: both are NUL-terminated.
        unsafe { eval_host::function_error(message.as_ptr().cast(), name.as_ptr().cast()) };
    }
    clear_call_argv(&mut argv, argc as i32);
    cursor.skip_white();
    called
}
pub type CodecHost = u8;
parser!(encode_list_write, (e, data:*mut c_void, source:*const u8, len:usize)->(), {
    // SAFETY: `data` is a live `List*`; `source` is readable for `len` bytes.
    unsafe {
        if len == 0 {
            return;
        }
        let list = data.cast::<List>();
        let scan_for = |byte: u8, from: usize| {
            let at = source.add(from);
            crate::text::reovim_text_memscan(at, byte as _, len - from).offset_from(at) as usize
        };
        let scan = |from: usize| scan_for(b'\n', from);
        // Command output rarely holds NUL: scan once instead of once per line.
        let has_nul = scan_for(0, 0) < len;
        let mut offset = 0usize;
        let last = (*list).last;
        if !last.is_null() {
            let n = scan(0);
            if n > 0 {
                let old = (*last).value.data.string;
                let old_len = if old.is_null() {
                    0
                } else {
                    garray::string_len(old)
                };
                let out = crate::value::expression::evaluator::retired::hosts::xrealloc(
                    old.cast(),
                    old_len + n + 1,
                )
                .cast::<u8>();
                (*last).value.data.string = out;
                let tail = out.add(old_len);
                ptr::copy_nonoverlapping(source, tail, n);
                *tail.add(n) = 0;
                if has_nul {
                    crate::text::reovim_text_memsub(tail, 0, b'\n' as _, n);
                }
            }
            offset = n + 1;
        }
        while offset < len {
            let start = offset;
            let n = scan(start);
            offset = start + n;
            let out = if n == 0 {
                ptr::null_mut()
            } else {
                let out = crate::value::duplicate_bytes(core::slice::from_raw_parts(
                    source.add(start),
                    n,
                ));
                if has_nul {
                    crate::text::reovim_text_memsub(out, 0, b'\n' as _, n);
                }
                out
            };
            list_append_allocated(list, out);
            offset += 1;
        }
        if offset == len {
            list_append_allocated(list, ptr::null_mut());
        }
    }
});
parser!(encode_init_lrstate, (e, list:*const List)->ListReader, {
    // SAFETY: `list` is a non-empty live `List` whose first item holds a `STRING` `Value`.
    unsafe {
        let _ = e;
        let item = first(list);
        let len = TypvalRef::from_ref(&(*item).value)
            .as_nonnull_str_bytes()
            .map_or(0, <[u8]>::len);
        ListReader {
            list,
            item,
            offset: 0,
            len,
        }
    }
});
/// Pure Safe Rust copy of up to `min(src.len(), dst.len())` bytes from `src` into `dst`,
/// translating Vim's internal `\n` (`0x0a`) line-embedded NUL representation back to `0x00`.
#[inline]
pub fn copy_vim_line_chunk(src: &[u8], dst: &mut [u8]) -> usize {
    let n = src.len().min(dst.len());
    for (out, &b) in dst[..n].iter_mut().zip(&src[..n]) {
        *out = if b == b'\n' { 0 } else { b };
    }
    n
}

parser!(encode_read_from_list, (e, state:*mut ListReader, output:*mut u8, capacity:usize, read:*mut usize)->i32, {
    // SAFETY: `state` is an initialized `ListReader`, `output` is writable for `capacity` bytes, `read` is writable.
    unsafe {
        let _ = e;
        let out_buf = core::slice::from_raw_parts_mut(output, capacity);
        let mut used = 0usize;
        while used < capacity {
            if (*state).offset < (*state).len {
                let line_bytes = TypvalRef::from_ref(&(*(*state).item).value)
                    .as_nonnull_str_bytes()
                    .unwrap_or(&[]);
                let end = (*state).len.min(line_bytes.len());
                let copied = copy_vim_line_chunk(
                    &line_bytes[(*state).offset..end],
                    &mut out_buf[used..],
                );
                (*state).offset += copied;
                used += copied;
            }
            if used < capacity {
                (*state).item = (*(*state).item).next;
                if (*state).item.is_null() {
                    *read = used;
                    return 1;
                }
                out_buf[used] = b'\n';
                used += 1;
                let Some(next_bytes) = TypvalRef::from_ref(&(*(*state).item).value).as_str_bytes()
                else {
                    *read = used;
                    return 0;
                };
                (*state).offset = 0;
                (*state).len = next_bytes.len();
            }
        }
        *read = capacity;
        if (*state).offset < (*state).len || !(*(*state).item).next.is_null() {
            2
        } else {
            1
        }
    }
});
/// Pure Safe Rust encoder for a list of Vimscript lines into `\n`-separated bytes
/// (translating internal `\n` to `\0`). Returns `None` if any item is not a `STRING`.
pub(super) fn encode_vim_list_ref_to_vec(list: ListRef<'_>) -> Option<Vec<u8>> {
    let mut item_count = 0usize;
    let mut total_bytes = 0usize;
    for item in list.iter() {
        let s = item.as_str_bytes()?;
        item_count += 1;
        total_bytes += s.len();
    }
    if item_count == 0 {
        return Some(Vec::new());
    }
    let out_len = total_bytes + (item_count - 1);
    if out_len == 0 {
        return Some(Vec::new());
    }
    let mut out = vec![0u8; out_len];
    let mut pos = 0usize;
    for (i, item) in list.iter().enumerate() {
        if i != 0 {
            out[pos] = b'\n';
            pos += 1;
        }
        let s = item.as_str_bytes()?;
        pos += copy_vim_line_chunk(s, &mut out[pos..]);
    }
    debug_assert_eq!(pos, out_len);
    Some(out)
}

/// # Safety
/// `list` is a live `List`; `len_out` and `buffer` are writable output pointers.
pub unsafe extern "C-unwind" fn reovim_encode_vim_list_to_buf(
    list: *const List,
    len_out: *mut usize,
    buffer: *mut *mut u8,
) -> bool {
    // SAFETY: `list` is NULL or a live `List`; `len_out` and `buffer` are writable output pointers.
    unsafe {
        let Some(list_ref) = ListRef::from_ptr(list) else {
            *len_out = 0;
            *buffer = ptr::null_mut();
            return true;
        };
        let Some(encoded) = encode_vim_list_ref_to_vec(list_ref) else {
            return false;
        };
        *len_out = encoded.len();
        if encoded.is_empty() {
            *buffer = ptr::null_mut();
            return true;
        }
        let out = crate::allocation::xmalloc(encoded.len()).cast::<u8>();
        ptr::copy_nonoverlapping(encoded.as_ptr(), out, encoded.len());
        *buffer = out;
        true
    }
}

#[inline]
fn func_name_bytes(tv: &Value) -> Option<&[u8]> {
    TypvalRef::from_ref(tv).as_func_name().map(CStr::to_bytes)
}

#[inline]
fn encode_result(tv: &mut Value, len: Option<&mut usize>, kind: EncodeKind) -> *mut u8 {
    let mut array = OwnedByteGArray::new(80);
    if kind == EncodeKind::Echo && matches!(tv.kind, STRING | FUNC) {
        let bytes = if tv.kind == STRING {
            TypvalRef::from_ref(tv).as_nonnull_str_bytes()
        } else {
            func_name_bytes(tv)
        };
        if let Some(bytes) = bytes {
            array.append(bytes);
        }
    } else {
        let label = match kind {
            EncodeKind::String => c"encode_tv2string() argument",
            EncodeKind::Echo => c":echo argument",
            EncodeKind::Json => c"encode_tv2json() argument",
        };
        let result = encoding::encode_garray(&mut array.0, tv, label, kind as i32);
        if kind == EncodeKind::Json {
            if result == 0 {
                array.clear();
            }
        } else {
            debug_assert_eq!(result, 1);
        }
    }
    if kind != EncodeKind::Echo {
        encoding::retired::did_echo_string_emsg_set(false);
    }
    if let Some(out_len) = len {
        *out_len = array.len();
    }
    array.append(b"\0");
    array.into_raw()
}
macro_rules! encode_export {
    ($export:ident, $kind:expr) => {
        /// # Safety
        /// `tv` is a live `Value`; `len` is NULL or writable.
        pub unsafe extern "C-unwind" fn $export(tv: *mut Value, len: *mut usize) -> *mut u8 {
            // SAFETY: Caller upholds `encode_result` contract for `tv` and `len`.
            unsafe { encode_result(&mut *tv, len.as_mut(), $kind) }
        }
    };
}
encode_export!(reovim_encode_tv2string, EncodeKind::String);
encode_export!(reovim_encode_tv2echo, EncodeKind::Echo);
encode_export!(reovim_encode_tv2json, EncodeKind::Json);

/// Safe Rust check for whether `tv` is a valid JSON special-dictionary key.
pub(super) fn encode_check_json_key_ref(tv: &Value, msgpack_str_list: *const List) -> bool {
    let tv_ref = TypvalRef::from_ref(tv);
    match tv_ref.kind() {
        reovim_features::safe_facade::TypvalKind::String => return true,
        reovim_features::safe_facade::TypvalKind::Dict => {}
        _ => return false,
    }
    if safe_tv::value_len(tv) != Some(2) {
        return false;
    }
    let Some(dict) = safe_tv::dict_ref(tv) else {
        return false;
    };
    let dict_ref = reovim_features::safe_facade::DictRef::from_ref(dict);
    let Some(tag) = dict_ref.find("_TYPE") else {
        return false;
    };
    if tag.kind() != reovim_features::safe_facade::TypvalKind::List
        || tag.as_list_ptr().map_or(ptr::null(), |p| p.cast_const()) != msgpack_str_list
    {
        return false;
    }
    let Some(value) = dict_ref.find("_VAL") else {
        return false;
    };
    if value.kind() != reovim_features::safe_facade::TypvalKind::List {
        return false;
    }
    let Some(list) = safe_tv::list_ref(value.as_raw()).map(ListRef::from_ref) else {
        return true;
    };
    list.iter()
        .all(|item| item.kind() == reovim_features::safe_facade::TypvalKind::String)
}

#[inline]
pub(super) fn value_ref_inner<'a>(v: crate::value::ValueRef<'a>) -> &'a Value {
    // SAFETY: `ValueRef<'a>` always wraps a valid `&'a Value`.
    unsafe { &*v.as_ptr() }
}

/// # Safety
/// `tv` is a live `Value`.
pub unsafe extern "C-unwind" fn reovim_encode_check_json_key(tv: *const Value) -> bool {
    // SAFETY: `tv` is a live `Value`.
    let tv_ref = unsafe { &*tv };
    encode_check_json_key_ref(tv_ref, crate::value::decode::msgpack_type_list(4))
}
#[inline]
fn format_json_unicode_escape(c: i32) -> [u8; 6] {
    const HEX: &[u8; 16] = b"0123456789ABCDEF";
    [
        b'\\',
        b'u',
        HEX[((c >> 12) & 15) as usize],
        HEX[((c >> 8) & 15) as usize],
        HEX[((c >> 4) & 15) as usize],
        HEX[(c & 15) as usize],
    ]
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct JsonStringError {
    pub(super) kind: i32,
    pub(super) offset: usize,
}

/// Pure Safe Rust JSON string encoder (`convert_to_json_string`), validating UTF-8
/// and surrogate bounds and escaping control/unprintable characters into a quoted `Vec<u8>`.
fn encode_json_string_bytes(
    source: &[u8],
    decode_bounded: impl Fn(&[u8]) -> Option<(usize, i32)>,
    is_printable: impl Fn(i32) -> bool,
    charlen: impl Fn(i32) -> usize,
) -> Result<Vec<u8>, JsonStringError> {
    let len = source.len();
    let decode_at = |i: usize| {
        let byte = source[i];
        if byte < 0x80 {
            (1, i32::from(byte))
        } else {
            decode_bounded(&source[i..]).unwrap_or((1, i32::from(byte)))
        }
    };
    let mut size = 0usize;
    let mut i = 0usize;
    while i < len {
        let (width, c) = decode_at(i);
        // An overlong NUL advances one byte, as in C.
        let shift = if c == 0 { 1 } else { width };
        let start = i;
        i += shift;
        match c {
            8 | 9 | 10 | 12 | 13 | 34 | 92 => size += 2,
            _ => {
                if c > 127 && shift == 1 {
                    return Err(JsonStringError {
                        kind: 0,
                        offset: start,
                    });
                }
                if (0xd800..=0xdfff).contains(&c) {
                    return Err(JsonStringError {
                        kind: 1,
                        offset: start,
                    });
                }
                size += if c >= 32 && is_printable(c) {
                    shift
                } else {
                    6 * (1 + usize::from(c >= 0x10000))
                };
            }
        }
    }
    let mut out = Vec::with_capacity(size + 2);
    out.push(b'"');
    i = 0;
    let mut span_start = 0usize;
    while i < len {
        let (_, c) = decode_at(i);
        // Output copies source spans. As in C, it advances by the length of
        // the decoded character, which is shorter than an overlong sequence.
        let shift = if c < 0x80 { 1 } else { charlen(c) };
        match c {
            8 | 9 | 10 | 12 | 13 | 34 | 92 => {
                out.extend_from_slice(&source[span_start..i]);
                span_start = i + shift;
                out.push(b'\\');
                out.push(match c {
                    8 => b'b',
                    9 => b't',
                    10 => b'n',
                    12 => b'f',
                    13 => b'r',
                    34 => b'"',
                    _ => b'\\',
                });
            }
            _ => {
                if c < 32 || !is_printable(c) {
                    out.extend_from_slice(&source[span_start..i]);
                    span_start = i + shift;
                    if c < 0x10000 {
                        out.extend_from_slice(&format_json_unicode_escape(c));
                    } else {
                        let tmp = c - 0x10000;
                        out.extend_from_slice(&format_json_unicode_escape(
                            0xd800 + ((tmp >> 10) & 1023),
                        ));
                        out.extend_from_slice(&format_json_unicode_escape(0xdfff + (tmp & 1023)));
                    }
                }
            }
        }
        i += shift;
    }
    if span_start < len {
        out.extend_from_slice(&source[span_start..len]);
    }
    if i > len && span_start <= len {
        // C copies the terminating NUL with a trail byte left over at the end.
        out.push(0);
    }
    out.push(b'"');
    Ok(out)
}

/// Safe Rust JSON string encoder into `array`, returning `JsonStringError` on invalid UTF-8/surrogates.
pub(super) fn append_json_string(array: &mut GArray, slice: &[u8]) -> Result<(), JsonStringError> {
    let encoded = encode_json_string_bytes(
        slice,
        crate::render::decode_bounded_slice,
        crate::unicode::reovim_utf_printable,
        |c| crate::text_unicode::reovim_text_charlen(c) as usize,
    )?;
    append_garray(array, &encoded);
    Ok(())
}

parser!(convert_to_json_string, (e, array:*mut GArray, source:*const u8, len:usize)->i32, {
    let _ = e;
    // SAFETY: `array` is a live `GArray`; `source` is NULL or valid for `len` bytes.
    unsafe {
        if source.is_null() {
            append_garray(&mut *array, b"\"\"");
            return 1;
        }
        let slice = core::slice::from_raw_parts(source, len);
        match append_json_string(&mut *array, slice) {
            Ok(()) => 1,
            Err(err) => {
                encoding::retired::reovim_codec_json_error(
                    err.kind,
                    (len - err.offset) as i32,
                    source.add(err.offset),
                );
                0
            }
        }
    }
});

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum ConvPathSegment<'a> {
    DictKey(&'a [u8]),
    ListIndex(i32),
    SpecialMapEntry { key: &'a [u8], index: i32 },
    Raw(&'a [u8]),
    Argument(i32),
}

/// Pure Safe Rust formatter for one conversion-error path segment.
fn append_conv_path_segment(out: &mut Vec<u8>, seg: ConvPathSegment<'_>) {
    use std::io::Write;
    match seg {
        ConvPathSegment::DictKey(key) => {
            out.extend_from_slice(b"key ");
            out.extend_from_slice(key);
        }
        ConvPathSegment::ListIndex(idx) => {
            let _ = write!(out, "index {idx}");
        }
        ConvPathSegment::SpecialMapEntry { key, index } => {
            out.extend_from_slice(b"key ");
            out.extend_from_slice(key);
            let _ = write!(out, " at index {index} from special map");
        }
        ConvPathSegment::Raw(bytes) => {
            out.extend_from_slice(bytes);
        }
        ConvPathSegment::Argument(idx) => {
            let _ = write!(out, "argument {idx}");
        }
    }
}

/// Pure Safe Rust label key for `PARTIAL` conversion errors (`None` signals `stage == 0` abort).
#[inline]
const fn partial_conv_label_key(stage: i32) -> Option<&'static CStr> {
    match stage {
        0 => None,
        1 => Some(c"partial"),
        _ => Some(c"partial self dictionary"),
    }
}

pub(super) fn conv_error_entries(
    message: &CStr,
    entries: &[ConversionValue],
    object: &CStr,
) -> i32 {
    // SAFETY: `entries` hold valid `ConversionValue` payloads and codec host callbacks are live.
    unsafe {
        let mut out = Vec::with_capacity(80);
        for (i, &v) in entries.iter().enumerate() {
            if i != 0 {
                out.extend_from_slice(b", ");
            }
            match v.kind {
                0 => {
                    let dict = v.data.dict;
                    let slot = if dict.slot.is_null() {
                        (*dict.dict).table.array
                    } else {
                        dict.slot.sub(1)
                    };
                    let mut tv = Value {
                        kind: STRING,
                        lock: 0,
                        data: Payload {
                            string: (*slot).key.cast_mut(),
                        },
                    };
                    let key =
                        OwnedXString::from_raw(encode_result(&mut tv, None, EncodeKind::String));
                    let key_bytes = if key.is_null() {
                        &b""[..]
                    } else {
                        CStr::from_ptr(key.as_ptr().cast()).to_bytes()
                    };
                    append_conv_path_segment(&mut out, ConvPathSegment::DictKey(key_bytes));
                }
                1 | 2 => {
                    let list = v.data.list;
                    let idx = if list.item == first(list.list) {
                        0
                    } else if list.item.is_null() {
                        list_len(list.list) - 1
                    } else {
                        list_idx(list.list, (*list.item).prev)
                    };
                    let item = if list.item.is_null() {
                        (*list.list).last
                    } else {
                        (*list.item).prev
                    };
                    if v.kind == 1
                        || item.is_null()
                        || ((*item).value.kind != LIST && list_len((*item).value.data.list) <= 0)
                    {
                        append_conv_path_segment(&mut out, ConvPathSegment::ListIndex(idx));
                    } else {
                        let first = first((*item).value.data.list);
                        debug_assert!(!first.is_null());
                        let mut tv = (*first).value;
                        let key =
                            OwnedXString::from_raw(encode_result(&mut tv, None, EncodeKind::Echo));
                        let key_bytes = if key.is_null() {
                            &b""[..]
                        } else {
                            CStr::from_ptr(key.as_ptr().cast()).to_bytes()
                        };
                        append_conv_path_segment(
                            &mut out,
                            ConvPathSegment::SpecialMapEntry {
                                key: key_bytes,
                                index: idx,
                            },
                        );
                    }
                }
                3 => {
                    let Some(label) = partial_conv_label_key(v.data.partial.stage) else {
                        std::process::abort();
                    };
                    let translated =
                        crate::value::typval_retired::reovim_value_translate(label.as_ptr().cast());
                    if !translated.is_null() {
                        append_conv_path_segment(
                            &mut out,
                            ConvPathSegment::Raw(CStr::from_ptr(translated.cast()).to_bytes()),
                        );
                    }
                }
                4 => {
                    let args = v.data.arguments;
                    let index = args.argument.offset_from(args.argv) as i32 - 1;
                    append_conv_path_segment(&mut out, ConvPathSegment::Argument(index));
                }
                _ => {}
            }
        }
        out.push(0);
        let fmt = crate::value::typval_retired::reovim_value_translate(message.as_ptr().cast());
        let arg1 = crate::value::typval_retired::reovim_value_translate(object.as_ptr().cast());
        let arg2 = if entries.is_empty() {
            crate::value::typval_retired::reovim_value_translate(c"itself".as_ptr().cast())
        } else {
            out.as_ptr()
        };
        crate::message::semsg_fmt(
            fmt,
            &[
                crate::message::FormatArg::Str(arg1),
                crate::message::FormatArg::Str(arg2),
            ],
        );
        0
    }
}

/// # Safety
/// `message` and `object` are NUL-terminated; `stack` is a live `ConversionStack`.
pub unsafe extern "C-unwind" fn reovim_conv_error(
    message: *const u8,
    stack: *const c_void,
    object: *const u8,
) -> i32 {
    // SAFETY: `message` and `object` are NUL-terminated; `stack` is a live `ConversionStack`.
    let (message, entries, object) = unsafe {
        let mut size = 0usize;
        let ptr = encoding::retired::reovim_codec_stack(stack, &mut size);
        let entries = if size == 0 {
            &[][..]
        } else {
            core::slice::from_raw_parts(ptr, size)
        };
        (
            CStr::from_ptr(message.cast()),
            entries,
            CStr::from_ptr(object.cast()),
        )
    };
    conv_error_entries(message, entries, object)
}
pub use crate::value::abi_types::ScriptContext;
parser!(eval_to_string_safe, (e, source:*mut u8, sandbox:bool, simple:bool)->*mut u8, {
    with_saved_funccal(|| {
        let _lock = EvalLockGuard::enter(sandbox, false, None);
        // SAFETY: `source` is a NUL-terminated expression string.
        eval_to_owned_string(e, unsafe { CStr::from_ptr(source.cast()) }, false, simple)
    })
});
/// Pure Safe Rust extractor converting an evaluated `'foldexpr'` `Value` into `(level, prefix)`.
#[inline]
fn resolve_foldexpr_value(tv: &Value) -> (i32, i32) {
    let value = TypvalRef::from_ref(tv);
    if let Some(n) = value.as_number() {
        (n as i32, 0)
    } else if let Some(bytes) = value.as_nonnull_str_bytes() {
        let (parsed_prefix, level) = parse_foldexpr_string_bytes(bytes);
        (level as i32, parsed_prefix.map_or(0, i32::from))
    } else {
        (0, 0)
    }
}

/// Option indexes of 'foldexpr' / 'foldtext' (upstream passes `kOptFoldexpr` / `kOptFoldtext`).
use crate::options::ids::{K_OPT_FOLDEXPR, K_OPT_FOLDTEXT};
parser!(eval_foldexpr, (e, window:*const c_void, prefix:*mut i32)->i32, {
    // SAFETY: `window` is a live `win_T*` and `prefix` is a writable `i32` out-pointer.
    unsafe {
        let sandbox =
            crate::options::reovim_was_set_insecurely(window.cast_mut(), K_OPT_FOLDEXPR, 2) != 0;
        let source =
            whitespace(super::retired::hosts::reovim_parser_window_expression(window, false));
        let next_sctx = super::retired::hosts::reovim_parser_window_context(window);
        let _lock = EvalLockGuard::enter(sandbox, true, Some(next_sctx));
        let mut tv = OwnedValue::empty();
        let source = CStr::from_ptr(source.cast());
        let evaluated = with_evaluate_context(|context| {
            eval0_simple(e, source, tv.as_mut(), Some(context))
        });
        let (level, parsed_prefix) = if !evaluated {
            (0, 0)
        } else {
            resolve_foldexpr_value(tv.as_value())
        };
        *prefix = parsed_prefix;
        level
    }
});
parser!(eval_foldtext, (e, window:*const c_void, output:*mut c_void)->(), {
    // SAFETY: `window` is a live `win_T*` and `output` is a writable `Object*`.
    unsafe {
        let sandbox =
            crate::options::reovim_was_set_insecurely(window.cast_mut(), K_OPT_FOLDTEXT, 2) != 0;
        let source = super::retired::hosts::reovim_parser_window_expression(window, true);
        with_saved_funccal(|| {
            let _lock = EvalLockGuard::enter(sandbox, false, None);
            let mut tv = OwnedValue::empty();
            let source = CStr::from_ptr(source.cast());
            let evaluated = with_evaluate_context(|context| {
                eval0_simple(e, source, tv.as_mut(), Some(context))
            });
            if !evaluated {
                super::retired::hosts::reovim_parser_empty_object(output);
            } else {
                if TypvalRef::from_ref(tv.as_value()).kind()
                    == reovim_features::safe_facade::TypvalKind::List
                {
                    crate::upcalls_l6_api::reovim_upcall_l6a_reovim_api_indirect_reovim_parser_list_object(
                        tv.as_mut_ptr().cast(),
                        output,
                    );
                } else {
                    let mut buf = [0u8; 65];
                    let s = safe_tv::get_string_buf(tv.as_value(), &mut buf).unwrap_or(c"");
                    crate::upcalls_l6_api::reovim_upcall_l6a_reovim_api_indirect_reovim_parser_string_object(
                        s.as_ptr().cast(),
                        output,
                    );
                }
            }
        });
    }
});
/// Pure Safe Rust parser for `foldexpr` string results (`[prefix]<signed-int>`).
pub fn parse_foldexpr_string_bytes(bytes: &[u8]) -> (Option<u8>, i64) {
    match bytes.first().copied() {
        Some(ch) if !ch.is_ascii_digit() && ch != b'-' => {
            (Some(ch), super::features::parse_c_atol_bytes(&bytes[1..]))
        }
        _ => (None, super::features::parse_c_atol_bytes(bytes)),
    }
}

/// Pure Safe Rust copy up to the first NUL byte in `src` (bounded by `dst.len() - 1`),
/// NUL-padding the remainder of `dst`.
#[inline]
fn copy_nul_padded(src: &[u8], dst: &mut [u8]) {
    debug_assert!(!dst.is_empty());
    let cap = dst.len() - 1;
    let prefix = src
        .iter()
        .position(|&b| b == 0)
        .unwrap_or(src.len())
        .min(cap);
    dst[..prefix].copy_from_slice(&src[..prefix]);
    dst[prefix..].fill(0);
}

parser!(do_string_sub, (e, source:*mut u8, length:usize, pattern:*mut u8, replacement:*mut u8, expression:*mut Value, flags:*const u8, result_len:*mut usize)->*mut u8, {
    // SAFETY: `source` (length `length`), `pattern`, `replacement`, `flags` are valid C strings; `expression`/`result_len` are NULL or live.
    unsafe {
        let saved = *eval_host::cpoptions();
        *eval_host::cpoptions() = eval_host::empty_option();
        let mut array = OwnedByteGArray::new(200);
        let mut reg = RegMatch {
            ignorecase: super::userfunc::host_ignorecase(),
            program: crate::regex::reovim_vim_regcomp(pattern, 3).cast(),
            ..RegMatch::default()
        };
        if !reg.program.is_null() {
            let mut tail = source;
            let end = source.add(length);
            let all = *flags == b'g';
            let mut zero = ptr::null_mut();
            while crate::regex::boundaries::reovim_regex_exec_newlines(
                ptr::addr_of_mut!(reg).cast(),
                source,
                tail.offset_from(source) as i32,
            ) {
                if reg.start[0] == reg.end[0] {
                    if zero == reg.start[0] {
                        let n = cluster(&e.expression, tail);
                        ptr::copy(tail, array.0.data.add(array.0.len as usize), n);
                        array.0.len += n as i32;
                        tail = tail.add(n);
                        continue;
                    }
                    zero = reg.start[0];
                }
                let sublen = crate::regex::reovim_vim_regsub(
                    ptr::addr_of_mut!(reg).cast(),
                    replacement,
                    expression,
                    tail,
                    0,
                    2,
                );
                if sublen <= 0 {
                    array.clear();
                    break;
                }
                let space =
                    end.offset_from(tail) + sublen as isize - reg.end[0].offset_from(reg.start[0]);
                garray::grow(array.as_mut_ptr(), space as i32);
                let prefix = reg.start[0].offset_from(tail) as i32;
                ptr::copy(tail, array.0.data.add(array.0.len as usize), prefix as usize);
                crate::regex::reovim_vim_regsub(
                    ptr::addr_of_mut!(reg).cast(),
                    replacement,
                    expression,
                    array.0.data.add((array.0.len + prefix) as usize),
                    sublen,
                    3,
                );
                array.0.len += prefix + sublen - 1;
                tail = reg.end[0];
                if *tail == 0 || !all {
                    break;
                }
            }
            if !array.0.data.is_null() {
                ptr::copy(
                    tail,
                    array.0.data.add(array.0.len as usize),
                    garray::string_len(tail) + 1,
                );
                array.0.len += end.offset_from(tail) as i32;
            }
            crate::regex::boundaries::reovim_regex_free_program(reg.program.cast());
        }
        let (copy, len) = if array.0.data.is_null() {
            (source, length)
        } else {
            (array.0.data, array.0.len as usize)
        };
        // xstrnsave pads after the first embedded NUL; the caller can still request the logical length.
        let out = crate::allocation::xmalloc(len + 1).cast::<u8>();
        let prefix = garray::string_len(copy).min(len);
        let out_slice = core::slice::from_raw_parts_mut(out, len + 1);
        copy_nul_padded(core::slice::from_raw_parts(copy, prefix), out_slice);
        drop(array);
        if *eval_host::cpoptions() == eval_host::empty_option() {
            *eval_host::cpoptions() = saved;
        } else {
            if **eval_host::cpoptions() == 0 {
                let opt_val: crate::options::OptionValue = core::mem::transmute(OptionValue {
                    kind: 2,
                    data: OptionData {
                        string: NativeString {
                            data: saved,
                            len: garray::string_len(saved),
                        },
                    },
                });
                crate::options::reovim_set_option_value_give_err(
                    crate::options::lookup::reovim_find_option(c"cpoptions".as_ptr().cast()),
                    opt_val,
                    0,
                );
            }
            crate::options::strings::reovim_free_string_option(saved);
        }
        if !result_len.is_null() {
            *result_len = len;
        }
        out
    }
});

macro_rules! parser_export {
    ($name:ident, $export:ident, ($($arg:ident: $ty:ty),*) -> $ret:ty) => {
        /// # Safety
        /// C-owned storage and arguments obey the original function's contract.
        #[allow(clippy::too_many_arguments)]
        pub unsafe extern "C-unwind" fn $export($($arg:$ty),*) -> $ret {
            // SAFETY: tables are immutable; callbacks retain no Rust references to mutable C state.
            unsafe {
                let frame=EvaluatorFrame { expression: ExpressionFrame { variables: [std::cell::Cell::new(ptr::null_mut()), std::cell::Cell::new(ptr::null_mut())] } };
                $name(&frame,$($arg),*)
            }
        }
    };
}
parser_export!(set_selfdict, reovim_set_selfdict, (ret: *mut Value, dict: *mut Dict) -> ());
parser_export!(var_item_copy, reovim_var_item_copy, (conversion: *const c_void, source: *const Value, target: *mut Value, deep: bool, copy_id: i32) -> i32);
parser_export!(get_v_event, reovim_get_v_event, (saved: *mut SavedEvent) -> *mut Dict);
parser_export!(restore_v_event, reovim_restore_v_event, (event: *mut Dict, saved: *mut SavedEvent) -> ());
parser_export!(eval_expr_ext, reovim_eval_expr_ext, (source: *mut u8, command: *mut c_void, simple: bool) -> *mut Value);
parser_export!(var_set_global, reovim_var_set_global, (name: *const u8, value: Value) -> ());
parser_export!(ex_let_env, reovim_ex_let_env, (source: *mut u8, tv: *const Value, constant: bool, endchars: *const u8, operation: *const u8) -> *mut u8);
parser_export!(ex_let_register, reovim_ex_let_register, (source: *mut u8, tv: *const Value, constant: bool, endchars: *const u8, operation: *const u8) -> *mut u8);
parser_export!(do_unlet_var, reovim_do_unlet_var, (value: *mut LValue, name_end: *mut u8, command: *mut c_void, _deep: i32) -> i32);
parser_export!(do_unlet, reovim_do_unlet, (name: *const u8, len: usize, force: bool) -> i32);
/// # Safety
/// Caller upholds `reovim_set_reg_var` contract.
pub unsafe extern "C-unwind" fn reovim_set_reg_var(register: i32) {
    set_reg_var(register);
}
/// # Safety
/// Caller upholds `reovim_v_exception` contract.
pub unsafe extern "C-unwind" fn reovim_v_exception(old: *mut u8) -> *mut u8 {
    swap_vim_var_string(VimVarSlot::Exception, old)
}
/// # Safety
/// Caller upholds `reovim_v_throwpoint` contract.
pub unsafe extern "C-unwind" fn reovim_v_throwpoint(old: *mut u8) -> *mut u8 {
    swap_vim_var_string(VimVarSlot::Throwpoint, old)
}
/// # Safety
/// Caller upholds `reovim_set_vcount` contract.
pub unsafe extern "C-unwind" fn reovim_set_vcount(count: i64, count1: i64, previous: bool) {
    set_vcount(count, count1, previous);
}
parser_export!(var_redir_start, reovim_var_redir_start, (name: *mut u8, append_value: bool) -> i32);
parser_export!(var_redir_str, reovim_var_redir_str, (source: *const u8, length: i32) -> ());
/// # Safety
/// Caller upholds `reovim_var_redir_stop` contract.
pub unsafe extern "C-unwind" fn reovim_var_redir_stop() {
    var_redir_stop(&fresh_frame());
}
parser_export!(cat_prefix_varname, reovim_cat_prefix_varname, (prefix: i32, name: *const u8) -> *mut u8);
parser_export!(fname_trans_sid, reovim_fname_trans_sid, (name: *const u8, buffer: *mut u8, owned: *mut *mut u8, error: *mut i32) -> *mut u8);
parser_export!(get_func_arity, reovim_get_func_arity, (name: *const u8, required: *mut i32, optional: *mut i32, varargs: *mut bool) -> i32);
parser_export!(deref_func_name, reovim_deref_func_name, (name: *const u8, length: *mut i32, partial: *mut *mut Partial, no_autoload: bool, found: *mut bool) -> *mut u8);
parser_export!(func_call, reovim_func_call, (name: *mut u8, args: *const Value, partial: *mut Partial, dict: *mut Dict, ret: *mut Value) -> i32);
parser_export!(encode_list_write, reovim_encode_list_write, (data:*mut c_void, source:*const u8, len:usize) -> ());
parser_export!(encode_init_lrstate, reovim_encode_init_lrstate, (list:*const List) -> ListReader);
parser_export!(encode_read_from_list, reovim_encode_read_from_list, (state:*mut ListReader, output:*mut u8, capacity:usize, read:*mut usize) -> i32);
parser_export!(convert_to_json_string, reovim_convert_to_json_string, (array:*mut GArray, source:*const u8, len:usize) -> i32);
parser_export!(eval_to_string_safe, reovim_eval_to_string_safe, (source:*mut u8, sandbox:bool, simple:bool) -> *mut u8);
parser_export!(eval_foldexpr, reovim_eval_foldexpr, (window:*const c_void, prefix:*mut i32) -> i32);
parser_export!(eval_foldtext, reovim_eval_foldtext, (window:*const c_void, output:*mut c_void) -> ());
parser_export!(do_string_sub, reovim_do_string_sub, (source:*mut u8, length:usize, pattern:*mut u8, replacement:*mut u8, expression:*mut Value, flags:*const u8, result_len:*mut usize) -> *mut u8);

/// # Safety
/// `args` is a live `Value` and `ret` is writable.
pub unsafe extern "C-unwind" fn reovim_f_string(args: *mut Value, ret: *mut Value) {
    // SAFETY: `args` is a live `Value` and `ret` is writable.
    unsafe {
        ValueMut::from_raw(ret).set_owned_string(encode_result(
            &mut *args,
            None,
            EncodeKind::String,
        ));
    }
}

/// Pure Safe Rust parser for `->v:lua.<name>` method targets.
/// `bytes` begins at `v:lua.` and returns the byte length of `<name>` plus trailing horizontal whitespace.
#[inline]
fn parse_lua_method_name(bytes: &[u8]) -> Option<usize> {
    let rest = bytes.strip_prefix(b"v:lua.")?;
    let skipped = skip_luafunc_name_bytes(rest);
    let ws = skip_ascii_horiz_ws(&rest[skipped..]);
    Some(skipped + ws)
}

/// Pure Safe Rust lookahead for an indirect method call's `(` when not already at `(`.
#[inline]
fn find_method_open_paren(bytes: &[u8]) -> Option<usize> {
    if bytes.first() == Some(&b'(') {
        return None;
    }
    bytes.iter().position(|&b| b == b'(')
}

/// Whether a call's `(` is at the cursor, right behind the function `name`.
fn at_call_paren(cursor: &Cursor<'_>, name: &CStr, verbose: bool) -> bool {
    let paren = cursor.peek() == b'(';
    let adjacent = !matches!(cursor.previous(), b' ' | b'\t');
    if verbose && !paren {
        safe_tv::emit_string_error(c"E107: Missing parentheses: %s", name);
    } else if verbose && !adjacent {
        safe_tv::emit_error(c"E274: No white space allowed before parenthesis");
    }
    paren && adjacent
}

/// The name of the function that the method expression `callee` evaluates to; the cursor moves
/// from its start to behind what was parsed.
fn eval_callee(
    e: &EvaluatorFrame,
    callee: &CStr,
    context: Option<&mut EvalArg>,
    verbose: bool,
) -> (usize, Option<CString>) {
    let mut cursor = Cursor::new(callee);
    let mut reference = OwnedValue::empty();
    if !eval7(e, &mut cursor, reference.as_mut(), context, false) {
        return (0, None);
    }
    let end = cursor.pos();
    if has_non_ws_tail(cursor.bytes()) {
        if verbose {
            safe_tv::emit_string_error(TRAILING_CHARACTERS, cursor.rest());
        }
        return (end, None);
    }
    if let Some(name) = func_name_bytes(reference.as_value()) {
        return (end, CString::new(name).ok());
    }
    let Some(partial) = TypvalRef::from_ref(reference.as_value()).as_partial_ptr() else {
        if verbose {
            safe_tv::emit_string_error(c"E1085: Not a callable type: %s", callee);
        }
        return (end, None);
    };
    // SAFETY: `partial` is the live partial in `reference`, and its name lives as long.
    let name = unsafe {
        let partial = partial.cast::<Partial>();
        ((*partial).argc <= 0 && (*partial).dict.is_null())
            .then(|| CStr::from_ptr(partial_name(e, partial).cast()).to_owned())
    };
    if name.is_none() && verbose {
        safe_tv::emit_error(c"E1265: Cannot use a partial here");
    }
    (end, name)
}

/// `->name(args)`, `->v:lua.name(args)` or `->(expression)(args)`, called with `base` first.
fn eval_method_call(
    e: &EvaluatorFrame,
    cursor: &mut Cursor<'_>,
    ret: &mut Value,
    mut context: Option<&mut EvalArg>,
    verbose: bool,
    base: &mut Value,
) -> bool {
    let evaluate = is_evaluating(context.as_deref());
    let start = *cursor;
    if let Some(len) = parse_lua_method_name(start.bytes()) {
        cursor.advance(6);
        let lua_name = *cursor;
        cursor.advance(len);
        if len == 0 {
            if verbose {
                safe_tv::emit_string_error(INVALID_EXPRESSION, start.rest());
            }
            return false;
        }
        if !at_call_paren(cursor, start.rest(), verbose) {
            return false;
        }
        if evaluate {
            *ret = lua_callable();
        }
        let site = CallSite {
            selfdict: ptr::null_mut(),
            base: Some(base),
            lua_name: Some(lua_name),
        };
        return call_func_rettv(e, cursor, context, ret, site);
    }
    let Ok(name) = read_name(e, cursor, evaluate, true) else {
        if verbose {
            safe_tv::emit_error(c"E260: Missing name after ->");
        }
        return false;
    };
    cursor.skip_white();
    let mut target = None;
    if !name.is_expanded()
        && let Some(paren) = find_method_open_paren(cursor.bytes())
    {
        // The method name is an expression of its own, up to the parenthesis.
        let mut end = *cursor;
        end.advance(paren);
        let Ok(callee) = CString::new(end.since(start)) else {
            return false;
        };
        let (used, found) = eval_callee(e, &callee, context.as_deref_mut(), verbose);
        *cursor = start;
        cursor.advance(if used == 0 { name.len() } else { used });
        if found.is_none() {
            return false;
        }
        target = found;
    }
    let (text, len) = match &target {
        Some(target) => (target.as_c_str(), target.as_bytes().len()),
        None => (name.as_cstr(), name.len()),
    };
    at_call_paren(cursor, text, verbose)
        && eval_func(e, cursor, context, (text, len), ret, Some(base))
}

/// A `->` method call; the value in `ret` becomes the first argument.
fn eval_method(
    e: &EvaluatorFrame,
    cursor: &mut Cursor<'_>,
    ret: &mut Value,
    context: Option<&mut EvalArg>,
    verbose: bool,
) -> bool {
    let evaluate = is_evaluating(context.as_deref());
    cursor.advance(2);
    let mut base = core::mem::replace(ret, empty_value());
    let called = eval_method_call(e, cursor, ret, context, verbose, &mut base);
    if evaluate {
        safe_tv::clear_val(&mut base);
    }
    called
}

/// # Safety
/// Caller upholds the Vimscript `slice()` builtin contract.
pub unsafe extern "C-unwind" fn reovim_f_slice(args: *mut Value, ret: *mut Value) {
    // SAFETY: Caller upholds the enclosing unsafe fn and Neovim runtime invariants.
    unsafe {
        if check_can_index_val(&*args, true, false) != 1 {
            return;
        }
        safe_tv::copy_temporary(&*args, &mut *ret);
        let second = Some(&*args.add(2)).filter(|v| v.kind != UNKNOWN);
        let first = Some(&*args.add(1));
        eval_index_inner(&mut *ret, true, first, second, true, None, false);
    }
}

/// # Safety
/// Native blob and input slice remain live for this append operation.
pub unsafe extern "C" fn reovim_encode_blob_write(
    data: *mut c_void,
    buffer: *const u8,
    length: usize,
) -> i32 {
    // SAFETY: `data` is a live `Blob*` and `buffer` is readable for `length` bytes.
    unsafe {
        crate::garray::reovim_ga_concat_len(
            ptr::addr_of_mut!((*data.cast::<Blob>()).array),
            buffer,
            length,
        );
        length as i32
    }
}

pub mod encoding;

pub mod direct {
    pub use super::{
        reovim_get_v_event as get_v_event, reovim_restore_v_event as restore_v_event,
        reovim_set_reg_var as set_reg_var, reovim_var_flavour as var_flavour,
        reovim_var_set_global as var_set_global,
    };
}

#[cfg(test)]
mod fold_option_index_tests {
    #[test]
    fn fold_option_indexes_match_lookup_table() {
        assert_eq!(
            crate::options::lookup::find(b"foldexpr"),
            super::K_OPT_FOLDEXPR
        );
        assert_eq!(
            crate::options::lookup::find(b"foldtext"),
            super::K_OPT_FOLDTEXT
        );
    }

    #[test]
    fn classify_variable_bytes_matches_vim_flavour_rules() {
        assert_eq!(super::classify_variable_bytes(b""), 1);
        assert_eq!(super::classify_variable_bytes(b"foo"), 1);
        assert_eq!(super::classify_variable_bytes(b"Foo"), 2);
        assert_eq!(super::classify_variable_bytes(b"FOO_BAR"), 4);
        assert_eq!(super::classify_variable_bytes(b"FOO_bAR"), 2);
    }

    #[test]
    fn format_json_unicode_escape_matches_uppercase_hex() {
        assert_eq!(&super::format_json_unicode_escape(0x0000), b"\\u0000");
        assert_eq!(&super::format_json_unicode_escape(0x001f), b"\\u001F");
        assert_eq!(&super::format_json_unicode_escape(0x2028), b"\\u2028");
    }

    #[test]
    fn eval_fname_script_and_sid_prefix_match_vim_rules() {
        assert_eq!(super::eval_fname_script_bytes(b"s:foo"), 2);
        assert_eq!(super::eval_fname_script_bytes(b"<SID>foo"), 5);
        assert_eq!(super::eval_fname_script_bytes(b"<sid>foo"), 5);
        assert_eq!(super::eval_fname_script_bytes(b"<SNR>12_foo"), 5);
        assert_eq!(super::eval_fname_script_bytes(b"g:foo"), 0);
        assert_eq!(super::eval_fname_script_bytes(b"s"), 0);

        let (buf, used, err) = super::format_sid_prefix_bytes(b"s:foo", 42);
        assert_eq!(err, None);
        assert_eq!(&buf[..used], b"\x80\xfdR42_");

        let (buf, used, err) = super::format_sid_prefix_bytes(b"<SID>foo", 0);
        assert_eq!(err, Some(3));
        assert_eq!(&buf[..used], b"\x80\xfdR");

        let (buf, used, err) = super::format_sid_prefix_bytes(b"<SNR>7_foo", 0);
        assert_eq!(err, None);
        assert_eq!(&buf[..used], b"\x80\xfdR");
    }

    #[test]
    fn copy_vim_line_chunk_translates_newlines_to_nul_and_respects_capacity() {
        let mut dst = [0xffu8; 4];
        assert_eq!(super::copy_vim_line_chunk(b"a\nb\nc", &mut dst), 4);
        assert_eq!(&dst, b"a\0b\0");

        let mut larger = [0xffu8; 6];
        assert_eq!(super::copy_vim_line_chunk(b"xy", &mut larger), 2);
        assert_eq!(&larger[..2], b"xy");
    }

    #[test]
    fn byteidx_and_charidx_bytes_roundtrip_utf8_lines() {
        let utf8_step = |s: &[u8]| {
            core::str::from_utf8(s)
                .ok()
                .and_then(|t| t.chars().next())
                .map_or(1, char::len_utf8)
        };
        let line = "aé😀z".as_bytes();
        assert_eq!(super::byteidx_to_charidx_bytes(b"", 0, utf8_step), 0);
        assert_eq!(super::byteidx_to_charidx_bytes(line, 0, utf8_step), 0);
        assert_eq!(super::byteidx_to_charidx_bytes(line, 1, utf8_step), 1);
        assert_eq!(super::byteidx_to_charidx_bytes(line, 3, utf8_step), 2);
        assert_eq!(super::byteidx_to_charidx_bytes(line, 7, utf8_step), 3);
        assert_eq!(super::byteidx_to_charidx_bytes(line, 8, utf8_step), 4);
        assert_eq!(super::charidx_to_byteidx_bytes(line, 1, utf8_step), 0);
        assert_eq!(super::charidx_to_byteidx_bytes(line, 2, utf8_step), 1);
        assert_eq!(super::charidx_to_byteidx_bytes(line, 3, utf8_step), 3);
        assert_eq!(super::charidx_to_byteidx_bytes(line, 4, utf8_step), 7);
        assert_eq!(super::charidx_to_byteidx_bytes(line, 5, utf8_step), 8);
    }

    #[test]
    fn encode_json_string_bytes_escapes_controls_and_rejects_invalid_utf8() {
        let decode = |s: &[u8]| {
            core::str::from_utf8(s)
                .ok()
                .and_then(|t| t.chars().next())
                .map(|c| (c.len_utf8(), c as i32))
        };
        let printable = |c: i32| c >= 32;
        let charlen = |c: i32| char::from_u32(c as u32).map_or(1, char::len_utf8);
        assert_eq!(
            super::encode_json_string_bytes(b"a\"b\\c\n\t\x01", decode, printable, charlen),
            Ok(b"\"a\\\"b\\\\c\\n\\t\\u0001\"".to_vec())
        );
        assert_eq!(
            super::encode_json_string_bytes(&[b'a', 0xff], decode, printable, charlen),
            Err(super::JsonStringError { kind: 0, offset: 1 })
        );
    }

    #[test]
    fn string_escape_decoders_match_vimscript_rules() {
        assert_eq!(super::decode_simple_escape(b'b'), Some(8));
        assert_eq!(super::decode_simple_escape(b'e'), Some(27));
        assert_eq!(super::decode_simple_escape(b'f'), Some(12));
        assert_eq!(super::decode_simple_escape(b'n'), Some(10));
        assert_eq!(super::decode_simple_escape(b'r'), Some(13));
        assert_eq!(super::decode_simple_escape(b't'), Some(9));
        assert_eq!(super::decode_simple_escape(b'z'), None);

        assert_eq!(super::parse_hex_escape(b"41z", 2), Some((0x41, 2)));
        assert_eq!(super::parse_hex_escape(b"aZ", 2), Some((0x0a, 1)));
        assert_eq!(super::parse_hex_escape(b"z", 2), None);
        assert_eq!(super::parse_hex_escape(b"00e9!", 4), Some((0x00e9, 4)));
        assert_eq!(super::parse_hex_escape(b"0001F600x", 8), Some((0x1F600, 8)));

        assert_eq!(super::parse_octal_escape(b"101x"), (b'A', 3));
        assert_eq!(super::parse_octal_escape(b"78"), (7, 1));
        assert_eq!(super::parse_octal_escape(b"0"), (0, 1));
    }

    #[test]
    fn resolve_byte_slice_range_handles_single_range_negative_and_bounds() {
        assert_eq!(super::resolve_byte_slice_range(5, false, 0, 0), Some(0..1));
        assert_eq!(super::resolve_byte_slice_range(5, false, 4, 0), Some(4..5));
        assert_eq!(super::resolve_byte_slice_range(5, false, -1, 0), None);
        assert_eq!(super::resolve_byte_slice_range(5, false, 5, 0), None);
        assert_eq!(super::resolve_byte_slice_range(0, false, 0, 0), None);

        assert_eq!(super::resolve_byte_slice_range(5, true, 1, 3), Some(1..4));
        assert_eq!(super::resolve_byte_slice_range(5, true, -2, -1), Some(3..5));
        assert_eq!(
            super::resolve_byte_slice_range(5, true, -99, 99),
            Some(0..5)
        );
        assert_eq!(super::resolve_byte_slice_range(5, true, 3, 1), None);
        assert_eq!(super::resolve_byte_slice_range(0, true, 0, 10), None);
    }

    #[test]
    fn let_env_register_and_nul_line_helpers_match_vim_rules() {
        for &op in b"+-*/%" {
            assert!(super::is_invalid_string_let_op(op));
        }
        assert!(!super::is_invalid_string_let_op(b'.'));
        assert!(!super::is_invalid_string_let_op(b'='));

        assert_eq!(super::concat_cstr_bytes(b"foo", b"bar"), b"foobar\0");
        assert_eq!(super::concat_cstr_bytes(b"", b""), b"\0");

        assert_eq!(super::resolve_register_code(b'@'), i32::from(b'"'));
        assert_eq!(super::resolve_register_code(b'a'), i32::from(b'a'));
        assert_eq!(super::normalize_reg_var_byte(0), b'"');
        assert_eq!(super::normalize_reg_var_byte(i32::from(b' ')), b'"');
        assert_eq!(super::normalize_reg_var_byte(i32::from(b'+')), b'+');

        let mut dst = [0u8; 5];
        super::copy_replacing_nul_with_nl(b"a\0b\0c", &mut dst);
        assert_eq!(&dst, b"a\nb\nc");

        assert!(super::is_allowed_let_endchar(None, b';'));
        assert!(super::is_allowed_let_endchar(Some(b"= \t"), b'='));
        assert!(!super::is_allowed_let_endchar(Some(b"= \t"), b';'));
    }

    #[test]
    fn decode_string_backslash_escape_handles_simple_hex_octal_and_fallback() {
        let mut out = Vec::new();
        assert_eq!(
            super::decode_string_backslash_escape(b"nrest", &mut out),
            Some(1)
        );
        assert_eq!(out, b"\n");

        out.clear();
        assert_eq!(
            super::decode_string_backslash_escape(b"x41z", &mut out),
            Some(3)
        );
        assert_eq!(out, b"A");

        out.clear();
        assert_eq!(
            super::decode_string_backslash_escape(b"xz", &mut out),
            Some(0)
        );
        assert!(out.is_empty());

        out.clear();
        assert_eq!(
            super::decode_string_backslash_escape(b"101!", &mut out),
            Some(3)
        );
        assert_eq!(out, b"A");

        out.clear();
        assert_eq!(
            super::decode_string_backslash_escape(b"<CR>", &mut out),
            None
        );
        assert_eq!(
            super::decode_string_backslash_escape(b"", &mut out),
            Some(0)
        );
    }

    #[test]
    fn scan_interp_chunk_classifies_literals_escapes_exprs_and_stray_braces() {
        use super::InterpScan;
        assert_eq!(
            super::scan_interp_chunk(b"plain text"),
            InterpScan::Literal(b"plain text")
        );
        assert_eq!(
            super::scan_interp_chunk(b"a{{b"),
            InterpScan::Escaped {
                prefix: b"a{",
                next_offset: 3,
            }
        );
        assert_eq!(
            super::scan_interp_chunk(b"a}}b"),
            InterpScan::Escaped {
                prefix: b"a}",
                next_offset: 3,
            }
        );
        assert_eq!(
            super::scan_interp_chunk(b"hi {name}!"),
            InterpScan::Expr {
                prefix: b"hi ",
                expr_offset: 3,
            }
        );
        assert_eq!(
            super::scan_interp_chunk(b"bad } brace"),
            InterpScan::StrayCurly
        );
    }

    #[test]
    fn cluster_len_and_skip_ascii_horiz_ws_match_expected() {
        assert_eq!(super::cluster_len_slice_bytes(b"", false), 0);
        assert_eq!(super::cluster_len_slice_bytes(b"\0x", false), 1);
        assert_eq!(super::cluster_len_slice_bytes(b"abc", false), 1);
        assert_eq!(super::cluster_len_slice_bytes(b"\r\nx", false), 1);
        assert_eq!(
            super::cluster_len_slice_bytes("éx".as_bytes(), false),
            "é".len()
        );
        assert_eq!(
            super::cluster_len_slice_bytes("😀x".as_bytes(), false),
            "😀".len()
        );

        assert_eq!(super::skip_ascii_horiz_ws(b""), 0);
        assert_eq!(super::skip_ascii_horiz_ws(b"foo"), 0);
        assert_eq!(super::skip_ascii_horiz_ws(b" \t foo"), 3);
        assert_eq!(super::skip_ascii_horiz_ws(b"\t\t"), 2);
    }

    #[test]
    fn resolve_foldexpr_value_decodes_numbers_strings_and_unknown() {
        use crate::value::{NUMBER, Payload, STRING, UNKNOWN, Value};

        let num = Value {
            kind: NUMBER,
            lock: 0,
            data: Payload { number: 3 },
        };
        assert_eq!(super::resolve_foldexpr_value(&num), (3, 0));

        let mut s_prefixed = *b">2\0";
        let str_prefixed = Value {
            kind: STRING,
            lock: 0,
            data: Payload {
                string: s_prefixed.as_mut_ptr(),
            },
        };
        assert_eq!(
            super::resolve_foldexpr_value(&str_prefixed),
            (2, i32::from(b'>'))
        );

        let mut s_neg = *b"-1\0";
        let str_neg = Value {
            kind: STRING,
            lock: 0,
            data: Payload {
                string: s_neg.as_mut_ptr(),
            },
        };
        assert_eq!(super::resolve_foldexpr_value(&str_neg), (-1, 0));

        let unk = Value {
            kind: UNKNOWN,
            lock: 0,
            data: Payload { number: 0 },
        };
        assert_eq!(super::resolve_foldexpr_value(&unk), (0, 0));
    }

    #[test]
    fn append_conv_path_segment_formats_all_variants() {
        use super::ConvPathSegment;
        let mut out = Vec::new();
        super::append_conv_path_segment(&mut out, ConvPathSegment::DictKey(b"'foo'"));
        out.extend_from_slice(b", ");
        super::append_conv_path_segment(&mut out, ConvPathSegment::ListIndex(3));
        out.extend_from_slice(b", ");
        super::append_conv_path_segment(
            &mut out,
            ConvPathSegment::SpecialMapEntry {
                key: b"EXT",
                index: 1,
            },
        );
        out.extend_from_slice(b", ");
        super::append_conv_path_segment(&mut out, ConvPathSegment::Raw(b"partial"));
        out.extend_from_slice(b", ");
        super::append_conv_path_segment(&mut out, ConvPathSegment::Argument(2));
        assert_eq!(
            String::from_utf8(out).expect("valid utf8"),
            "key 'foo', index 3, key EXT at index 1 from special map, partial, argument 2"
        );
    }

    #[test]
    fn unary_leader_string_flags_and_dot_key_parsers_match_vim_rules() {
        assert_eq!(super::skip_unary_leader_prefix(b"! - + x"), 6);
        assert_eq!(super::skip_unary_leader_prefix(b"!!foo"), 2);
        assert_eq!(super::skip_unary_leader_prefix(b"foo"), 0);
        assert_eq!(super::skip_unary_leader_prefix(b""), 0);

        assert_eq!(super::special_key_scan_flags(b"CR>"), 13);
        assert_eq!(super::special_key_scan_flags(b"*CR>"), 5);
        assert_eq!(super::special_key_scan_flags(b""), 13);

        assert!(super::is_valid_string_terminator(b"abc\"", 3, false));
        assert!(!super::is_valid_string_terminator(b"abc{", 3, false));
        assert!(super::is_valid_string_terminator(b"abc{", 3, true));
        assert!(!super::is_valid_string_terminator(b"abc", 3, true));

        assert_eq!(super::parse_dot_dict_key(b"foo_1 \t+ 2"), Some((5, 7)));
        assert_eq!(super::parse_dot_dict_key(b"bar"), Some((3, 3)));
        assert_eq!(super::parse_dot_dict_key(b"+bar"), None);
        assert_eq!(super::parse_dot_dict_key(b""), None);
    }

    #[test]
    fn index_bounds_and_subscript_classifiers_handle_all_actions() {
        use super::SubscriptAction;
        use crate::value::{DICT, FUNC, LIST, NUMBER, PARTIAL};

        assert_eq!(
            super::resolve_index_bounds(DICT, None, None, true, false),
            None
        );
        assert_eq!(
            super::resolve_index_bounds(DICT, None, None, false, false),
            Some((0, 0))
        );
        assert_eq!(
            super::resolve_index_bounds(LIST, None, None, true, false),
            Some((0, i64::MAX))
        );
        assert_eq!(
            super::resolve_index_bounds(LIST, None, None, false, false),
            Some((0, 0))
        );

        assert_eq!(super::parse_lua_subscript_call(b".foo("), Ok((1, 4)));
        assert_eq!(super::parse_lua_subscript_call(b".foo"), Err(1));
        assert_eq!(super::parse_lua_subscript_call(b"[0]"), Err(0));

        assert_eq!(
            super::classify_subscript_step(b"->{x -> x}", true, NUMBER, true),
            Some(SubscriptAction::Lambda)
        );
        assert_eq!(
            super::classify_subscript_step(b"->len()", true, LIST, true),
            Some(SubscriptAction::Method)
        );
        assert_eq!(
            super::classify_subscript_step(b"(1)", false, FUNC, true),
            Some(SubscriptAction::Call)
        );
        assert_eq!(
            super::classify_subscript_step(b"(1)", false, NUMBER, false),
            Some(SubscriptAction::Call)
        );
        assert_eq!(
            super::classify_subscript_step(b"(1)", false, NUMBER, true),
            None
        );
        assert_eq!(
            super::classify_subscript_step(b"(1)", true, PARTIAL, true),
            None
        );
        assert_eq!(
            super::classify_subscript_step(b"[0]", false, LIST, true),
            Some(SubscriptAction::Index)
        );
        assert_eq!(
            super::classify_subscript_step(b".key", false, DICT, true),
            Some(SubscriptAction::Index)
        );
        assert_eq!(
            super::classify_subscript_step(b".key", false, LIST, true),
            None
        );
    }

    #[test]
    fn method_parsers_formatters_arity_and_padding_work() {
        assert_eq!(super::parse_lua_method_name(b"v:lua.mod.fn \t("), Some(8));
        assert_eq!(super::parse_lua_method_name(b"v:lua.("), Some(0));
        assert_eq!(super::parse_lua_method_name(b"other()"), None);

        assert_eq!(super::find_method_open_paren(b"(1)"), None);
        assert_eq!(super::find_method_open_paren(b"FnRef(1)"), Some(5));
        assert_eq!(super::find_method_open_paren(b"no_paren"), None);

        let mut prefixed = [0u8; 5];
        super::write_prefixed_varname(b'g', b"xy", &mut prefixed);
        assert_eq!(&prefixed, b"g:xy\0");

        let mut sid_out = [0u8; 10];
        super::write_sid_translated_name(b"\x80\xfdR42_", b"Foo", &mut sid_out);
        assert_eq!(&sid_out, b"\x80\xfdR42_Foo\0");

        assert_eq!(super::compute_func_arity(5, 2, 0), (3, 2, false));
        assert_eq!(super::compute_func_arity(3, 0, 1), (3, 0, true));

        assert_eq!(super::partial_conv_label_key(0), None);
        assert_eq!(super::partial_conv_label_key(1), Some(c"partial"));
        assert_eq!(
            super::partial_conv_label_key(2),
            Some(c"partial self dictionary")
        );

        let mut padded = [0xffu8; 6];
        super::copy_nul_padded(b"ab\0cd", &mut padded);
        assert_eq!(&padded, b"ab\0\0\0\0");

        let mut exact = [0xffu8; 4];
        super::copy_nul_padded(b"abcdef", &mut exact);
        assert_eq!(&exact, b"abc\0");
    }

    #[test]
    fn swap_string_value_slot_and_let_string_op_match_vim_rules() {
        use super::LetStringOp;
        use crate::value::{Payload, STRING, Value};

        assert_eq!(
            super::parse_let_string_op_bytes(None),
            Ok(LetStringOp::Assign)
        );
        assert_eq!(
            super::parse_let_string_op_bytes(Some(b"=")),
            Ok(LetStringOp::Assign)
        );
        assert_eq!(
            super::parse_let_string_op_bytes(Some(b".")),
            Ok(LetStringOp::Concat)
        );
        for op in [b"+".as_slice(), b"-", b"*", b"/", b"%"] {
            assert_eq!(super::parse_let_string_op_bytes(Some(op)), Err(()));
        }

        let mut initial = *b"err1\0";
        let mut next = *b"err2\0";
        let mut slot = Value {
            kind: STRING,
            lock: 0,
            data: Payload {
                string: initial.as_mut_ptr(),
            },
        };
        assert_eq!(
            super::swap_string_value_slot(&mut slot, core::ptr::null_mut()),
            initial.as_mut_ptr()
        );
        assert_eq!(
            super::swap_string_value_slot(&mut slot, next.as_mut_ptr()),
            core::ptr::null_mut()
        );
        assert_eq!(
            super::swap_string_value_slot(&mut slot, core::ptr::null_mut()),
            next.as_mut_ptr()
        );

        let mut null_slot = Value {
            kind: STRING,
            lock: 0,
            data: Payload {
                string: core::ptr::null_mut(),
            },
        };
        assert_eq!(
            super::swap_string_value_slot(&mut null_slot, core::ptr::null_mut()),
            core::ptr::null_mut()
        );
    }
}
