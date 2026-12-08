//! Vimscript API execution and AST object conversion share canonical Rust owners.
use super::helpers::{try_enter as begin, try_leave as end};
use super::{converter, helpers};
use crate::{
    allocation::{self, Arena},
    decoration::{
        ApiArray as Array, ApiData, ApiDict as Dict, ApiError as Error, ApiObject as Object,
        ApiPair as Pair, ApiString as String,
    },
    garray::{self, GArray},
    runtime::reovim_do_source_str as source_text,
    script::api_object::{boolean, cstring, dictionary, integer, string},
    value::{
        self, Dict as VimDict, Value,
        expression::evaluator::{self, EvalArg},
        typval_retired::entry_tv_clear as clear,
    },
    viml::{self, expressions as ast},
};
use core::{cell::Cell, ffi::CStr, mem::MaybeUninit, ptr};

#[repr(C)]
pub struct ExecOptions {
    pub output: bool,
}

fn array(a: Array) -> Object {
    Object {
        kind: 5,
        data: ApiData { array: a },
    }
}

fn borrowed(key: &CStr) -> String {
    String {
        data: key.as_ptr().cast_mut().cast(),
        size: key.to_bytes().len(),
    }
}

fn arena_dict_from_pairs(
    a: Option<&mut Arena>,
    capacity: usize,
    pairs: &[(&'static CStr, Object)],
) -> Dict {
    assert!(pairs.len() <= capacity);
    let arena = a.map_or(ptr::null_mut(), core::ptr::from_mut);
    // SAFETY: `arena` is null or a live `Arena`, `arena_dict` allocates `capacity` writable
    // `ApiPair` slots, and `pairs.len() <= capacity` is asserted above.
    unsafe {
        let mut d = helpers::arena_dict(arena, capacity);
        if !pairs.is_empty() && !d.items.is_null() {
            let dst = core::slice::from_raw_parts_mut(d.items, pairs.len());
            for (slot, &(key, value)) in dst.iter_mut().zip(pairs.iter()) {
                *slot = Pair {
                    key: borrowed(key),
                    value,
                };
            }
            d.size = pairs.len();
        }
        d
    }
}

fn arena_array_slice(a: Option<&mut Arena>, items: &[Object]) -> Array {
    let arena = a.map_or(ptr::null_mut(), core::ptr::from_mut);
    // SAFETY: `arena` is null or a live `Arena` and `items` is a valid Rust slice.
    unsafe { helpers::arena_array_from_slice(arena, items) }
}

fn copied_bytes(a: Option<&mut Arena>, bytes: &[u8]) -> Object {
    let arena = a.map_or(ptr::null_mut(), core::ptr::from_mut);
    let slice = String {
        data: bytes.as_ptr().cast_mut(),
        size: bytes.len(),
    };
    // SAFETY: `arena` is null or a live `Arena` and `slice` points to `bytes.len()` readable bytes.
    string(unsafe { helpers::arena_string(arena, slice) })
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum VimscriptDepthKind {
    Eval,
    Call,
}

std::thread_local! {
    static EVAL_DEPTH: Cell<i32> = const { Cell::new(0) };
    static CALL_DEPTH: Cell<i32> = const { Cell::new(0) };
}

/// Unwind-safe RAII guard for Vimscript `eval`/`call` reentrancy depth,
/// replacing `EVAL_DEPTH`/`CALL_DEPTH` `SyncCell<i32>` globals.
struct VimscriptDepthGuard {
    kind: VimscriptDepthKind,
}

impl VimscriptDepthGuard {
    /// Increments depth and returns `(guard, was_outermost)`.
    fn enter(kind: VimscriptDepthKind) -> (Self, bool) {
        let cell = match kind {
            VimscriptDepthKind::Eval => &EVAL_DEPTH,
            VimscriptDepthKind::Call => &CALL_DEPTH,
        };
        let was_outermost = cell.with(|d| {
            let prev = d.get();
            d.set(prev + 1);
            prev == 0
        });
        (Self { kind }, was_outermost)
    }
}

impl Drop for VimscriptDepthGuard {
    fn drop(&mut self) {
        let cell = match self.kind {
            VimscriptDepthKind::Eval => &EVAL_DEPTH,
            VimscriptDepthKind::Call => &CALL_DEPTH,
        };
        cell.with(|d| d.set(d.get() - 1));
    }
}

fn enter_depth_and_reset(kind: VimscriptDepthKind) -> VimscriptDepthGuard {
    let (guard, was_outermost) = VimscriptDepthGuard::enter(kind);
    if was_outermost {
        // SAFETY: Runs on the main editor thread where Vimscript error globals are live.
        unsafe {
            *crate::api::helpers::helpers_hf::force_abort() = false;
            *crate::startup::globals_retired::suppress_errthrow
                .get()
                .cast::<bool>() = false;
            *crate::api::helpers::helpers_hf::throwing() = false;
            *crate::api::helpers::helpers_hf::emsg() = 0;
        }
    }
    guard
}

/// Unwind-safe RAII guard for `exec_impl` message capture, redirect state, script context,
/// try-state restoration, and captured `GArray` ownership.
struct ExecCaptureGuard<'a> {
    output: bool,
    capture: *mut GArray,
    silent: i32,
    redirect: bool,
    column: i32,
    context: crate::value::abi_types::ScriptContext,
    state: &'a helpers::TryState,
    err: &'a mut Error,
    local: *mut GArray,
    result: &'a mut String,
    completed: bool,
}

impl<'a> ExecCaptureGuard<'a> {
    fn enter(
        id: u64,
        output: bool,
        local: *mut GArray,
        state: &'a helpers::TryState,
        err: &'a mut Error,
        result: &'a mut String,
    ) -> Self {
        let silent = reovim_base::editor_globals::msg_silent();
        let column = reovim_base::editor_globals::msg_col();
        let context = helpers::sctx(id);
        // SAFETY: Main-thread execution; `capture_ga`/`redir_off` are live globals and
        // `local` points to the caller's pinned stack `GArray` for the guard's lifetime.
        let (capture, redirect) = unsafe {
            let capture = *crate::startup::globals_retired::capture_ga
                .get()
                .cast_const()
                .cast::<*mut GArray>();
            let redirect = *crate::startup::globals_retired::redir_off
                .get()
                .cast_const()
                .cast::<bool>();
            if output {
                *crate::startup::globals_retired::capture_ga
                    .get()
                    .cast::<*mut GArray>() = local;
                *crate::startup::globals_retired::redir_off
                    .get()
                    .cast::<bool>() = false;
            }
            (capture, redirect)
        };
        if output {
            reovim_base::editor_globals::add_msg_silent(1);
            reovim_base::editor_globals::set_msg_col(0);
        }
        Self {
            output,
            capture,
            silent,
            redirect,
            column,
            context,
            state,
            err,
            local,
            result,
            completed: false,
        }
    }
}

impl Drop for ExecCaptureGuard<'_> {
    fn drop(&mut self) {
        if self.output {
            reovim_base::editor_globals::set_msg_silent(self.silent);
            reovim_base::editor_globals::set_msg_col(self.column);
        }
        // SAFETY: Restores main-thread globals saved by `ExecCaptureGuard::enter` and either
        // transfers trimmed captured output to `*self.result` or frees `self.local`.
        unsafe {
            if self.output {
                *crate::startup::globals_retired::capture_ga
                    .get()
                    .cast::<*mut GArray>() = self.capture;
                *crate::startup::globals_retired::redir_off
                    .get()
                    .cast::<bool>() = self.redirect;
            }
            *crate::api::helpers::helpers_hf::script() = self.context;
            end(self.state, self.err);
            if self.completed && self.err.kind == -1 && self.output && (*self.local).len > 1 {
                let slice =
                    core::slice::from_raw_parts_mut((*self.local).data, (*self.local).len as usize);
                let size = trim_leading_newline_cstr(slice);
                *self.result = String {
                    data: (*self.local).data,
                    size,
                };
            } else if self.output {
                garray::reovim_ga_clear(self.local);
            }
        }
    }
}

pub(crate) fn exec_impl(id: u64, src: String, o: &ExecOptions, e: &mut Error) -> String {
    let mut local = GArray {
        len: 0,
        maxlen: 0,
        itemsize: 1,
        growsize: 80,
        data: ptr::null_mut(),
    };
    let mut state = helpers::TryState::default();
    begin(&mut state);
    let mut result = helpers::empty_string();
    {
        let mut guard =
            ExecCaptureGuard::enter(id, o.output, &mut local, &state, e, &mut result);
        // SAFETY: `src.data` is a NUL-terminated caller string on the main thread.
        unsafe { source_text(src.data, c"nvim_exec2()".as_ptr().cast_mut().cast()) };
        guard.completed = true;
    }
    result
}

fn exec(id: u64, src: String, o: &ExecOptions, e: &mut Error) -> Dict {
    let text = exec_impl(id, src, o, e);
    if e.kind == -1 && o.output {
        // SAFETY: Allocates a 1-entry heap `Dict` and writes its single `"output"` pair.
        // This result is heap-owned and `free_dict` frees its keys too;
        // AST arena dictionaries below deliberately use borrowed static keys.
        unsafe {
            let mut d = helpers::arena_dict(ptr::null_mut(), 1);
            let key = helpers::arena_string(ptr::null_mut(), borrowed(c"output"));
            let slot = core::slice::from_raw_parts_mut(d.items, 1);
            slot[0] = Pair {
                key,
                value: string(text),
            };
            d.size = 1;
            return d;
        }
    }
    helpers::empty_dict()
}

pub(crate) fn command(cmd: String, e: &mut Error) {
    let mut s = helpers::TryState::default();
    begin(&mut s);
    // SAFETY: Main-thread command execution with valid `ApiString` `cmd`.
    unsafe {
        crate::command::services::reovim_do_cmdline_cmd(cmd.data);
    }
    end(&s, e);
}

const EVAL_ERROR_PREFIX: &[u8] = b"Failed to evaluate expression: '";
const EVAL_ERROR_MAX_EXPR_BYTES: usize = 256;
const EVAL_ERROR_BUF_LEN: usize = EVAL_ERROR_PREFIX.len() + EVAL_ERROR_MAX_EXPR_BYTES + 1;

fn format_eval_error(expr: &[u8], out: &mut [u8; EVAL_ERROR_BUF_LEN]) -> usize {
    let length = expr.len().min(EVAL_ERROR_MAX_EXPR_BYTES);
    out[..EVAL_ERROR_PREFIX.len()].copy_from_slice(EVAL_ERROR_PREFIX);
    out[EVAL_ERROR_PREFIX.len()..EVAL_ERROR_PREFIX.len() + length].copy_from_slice(&expr[..length]);
    out[EVAL_ERROR_PREFIX.len() + length] = b'\'';
    EVAL_ERROR_PREFIX.len() + length + 1
}

const fn empty_value() -> Value {
    Value {
        kind: 0,
        lock: 0,
        data: crate::value::Payload { number: 0 },
    }
}

fn clear_value(v: &mut Value) {
    // SAFETY: `v` is an initialized Vimscript `Value` on the main editor thread.
    unsafe {
        clear(v);
    }
}

/// RAII owner that clears a Vimscript `Value` (`typval_T`) on drop when `must_free` is set.
struct OwnedValue {
    value: Value,
    must_free: bool,
}

impl OwnedValue {
    const fn new(must_free: bool) -> Self {
        Self {
            value: empty_value(),
            must_free,
        }
    }
}

impl Drop for OwnedValue {
    fn drop(&mut self) {
        if self.must_free {
            clear_value(&mut self.value);
        }
    }
}

/// Evaluates an expression `Object` (`kind == 4`) into an owned `Value` via `reovim_eval0`.
fn eval_expr_to_value(expr_obj: Object, format_error: bool, e: &mut Error) -> Option<OwnedValue> {
    let mut owned = OwnedValue::new(true);
    let mut s = helpers::TryState::default();
    begin(&mut s);
    // SAFETY: Caller passes a valid string `ApiObject` (`kind == 4`) and `EVALARG_EVALUATE` is live
    // on the main editor thread.
    let (ok, expr_slice) = unsafe {
        let expr = expr_obj.data.string;
        let ok = evaluator::reovim_eval0(
            expr.data,
            &mut owned.value,
            ptr::null_mut(),
            crate::startup::globals_retired::EVALARG_EVALUATE
                .get()
                .cast::<EvalArg>(),
        );
        evaluator::reovim_clear_evalarg(
            crate::startup::globals_retired::EVALARG_EVALUATE
                .get()
                .cast::<EvalArg>(),
            ptr::null_mut(),
        );
        let expr_bytes = if ok == 0 && format_error && !expr.data.is_null() {
            helpers::bytes(expr.data)
        } else {
            &[][..]
        };
        (ok, expr_bytes)
    };
    end(&s, e);
    if e.kind != -1 {
        return None;
    }
    if ok == 0 {
        if format_error {
            let mut message = [0u8; EVAL_ERROR_BUF_LEN];
            let message_len = format_eval_error(expr_slice, &mut message);
            helpers::set_error(e, 0, &message[..message_len]);
        } else {
            assert!(ok != 0);
        }
        return None;
    }
    Some(owned)
}

fn eval(expr: String, a: Option<&mut Arena>, e: &mut Error) -> Object {
    let _depth = enter_depth_and_reset(VimscriptDepthKind::Eval);
    let Some(mut owned) = eval_expr_to_value(string(expr), true, e) else {
        return helpers::nil();
    };
    let arena = a.map_or(ptr::null_mut(), core::ptr::from_mut);
    converter::vim_to_object(&mut owned.value, arena, false)
}

/// Invoke a Vimscript function directly with caller-owned `Value` (`typval_T`) arguments.
///
/// # Safety
/// Must be called on the main editor thread. `name` must be a valid NUL-terminated
/// byte slice (`name.data` NUL-terminated at `name.size`), `values` must point to `count`
/// initialized `Value` slots (`count <= 20`) followed by a `VAR_UNKNOWN` (`kind == 0`)
/// sentinel at `values[count]`, `out` must point to writable `Value` memory,
/// and `e` must point to an initialized `Error` (`kind == -1`).
pub unsafe fn call_function_typvals(
    name: String,
    values: *mut Value,
    count: usize,
    selfdict: *mut VimDict,
    out: *mut Value,
    e: *mut Error,
) {
    let _depth = enter_depth_and_reset(VimscriptDepthKind::Call);
    let mut execution = evaluator::FuncExec::evaluated();
    let line = cursor_line();
    execution.firstline = line;
    execution.lastline = line;
    execution.selfdict = selfdict;
    let mut s = helpers::TryState::default();
    begin(&mut s);
    // SAFETY: Caller upholds the documented main-thread `Value`, `name`, `out`, and `e` contracts.
    unsafe {
        *out = empty_value();
        evaluator::userfunc::reovim_user_call_func(
            name.data,
            name.size as i32,
            out,
            count as i32,
            values,
            &mut execution,
        );
        end(&s, &mut *e);
    }
}

fn call(
    name: String,
    args: Array,
    selfdict: Option<&mut VimDict>,
    a: Option<&mut Arena>,
    e: &mut Error,
) -> Object {
    if args.size > 20usize {
        helpers::set_error(e, 1, b"Function called with too many arguments");
        return helpers::nil();
    }
    let selfdict: *mut VimDict = selfdict.map_or(ptr::null_mut(), core::ptr::from_mut);
    let arena: *mut Arena = a.map_or(ptr::null_mut(), core::ptr::from_mut);
    let mut values = [empty_value(); 21];
    let mut out = OwnedValue::new(true);
    // SAFETY: `name`/`args` are valid API values (`args.size <= 20` is checked above),
    // `values` has 21 slots leaving a `VAR_UNKNOWN` sentinel at `values[args.size]`, and `selfdict`/`e` are valid.
    unsafe {
        if args.size > 0 && !args.items.is_null() {
            for (v, &item) in values
                .iter_mut()
                .zip(core::slice::from_raw_parts(args.items, args.size))
            {
                let mut item = item;
                converter::object_to_vim(&mut item, v, false);
            }
        }
        call_function_typvals(
            name,
            values.as_mut_ptr(),
            args.size,
            selfdict,
            &mut out.value,
            e,
        );
    }
    let result = if e.kind == -1 {
        converter::vim_to_object(&mut out.value, arena, false)
    } else {
        helpers::nil()
    };
    values[..args.size].iter_mut().rev().for_each(clear_value);
    result
}

fn call_function(name: String, args: Array, a: Option<&mut Arena>, e: &mut Error) -> Object {
    call(name, args, None, a, e)
}

fn format_prefixed_error(prefix: &[u8], name: &[u8], e: &mut Error) {
    let mut text = Vec::with_capacity(prefix.len() + name.len());
    text.extend_from_slice(prefix);
    text.extend_from_slice(name);
    helpers::set_error(e, 1, &text);
}

fn call_dict(
    input: Object,
    mut name: String,
    args: Array,
    a: Option<&mut Arena>,
    e: &mut Error,
) -> Object {
    let owned = match input.kind {
        4 => match eval_expr_to_value(input, false, e) {
            Some(v) => v,
            None => return helpers::nil(),
        },
        6 => {
            let mut input = input;
            let mut v = OwnedValue::new(false);
            converter::object_to_vim(&mut input, &mut v.value, false);
            v
        }
        _ => {
            helpers::expect_cstr_bytes(e, c"dict argument", b"String or Dict", None);
            return helpers::nil();
        }
    };
    // SAFETY: `owned.value` is a live `Value` (`kind == 5` selects `data.dict`), `name` is a valid
    // `ApiString`, and `selfdict` remains valid until `owned` drops after `call`.
    let selfdict_ref = unsafe {
        let selfdict = owned.value.data.dict;
        if owned.value.kind != 5 || selfdict.is_null() {
            helpers::set_error(e, 1, b"dict not found");
            return helpers::nil();
        }
        if !name.data.is_null() && name.size > 0 && input.kind != 6 {
            let item = value::reovim_tv_dict_find(selfdict, name.data, name.size as isize);
            if item.is_null() {
                format_prefixed_error(b"Not found: ", helpers::bytes(name.data), e);
                return helpers::nil();
            }
            if (*item).value.kind == 9 {
                helpers::set_error(e, 1, b"partial function not supported");
                return helpers::nil();
            }
            if (*item).value.kind != 3 {
                format_prefixed_error(b"Not a function: ", helpers::bytes(name.data), e);
                return helpers::nil();
            }
            name = cstring((*item).value.data.string);
        }
        if name.data.is_null() || name.size < 1 {
            helpers::set_error(e, 1, b"Invalid function name: (empty)");
            return helpers::nil();
        }
        selfdict.as_mut()
    };
    call(name, args, selfdict_ref, a, e)
}

/// Pure Safe Rust parser for `nvim_parse_expression` flag string (`"m"`, `"E"`, `"l"`).
fn parse_viml_flags(flags: &[u8]) -> Result<i32, Vec<u8>> {
    let mut bits = 0;
    for &flag in flags {
        match flag {
            b'm' => bits |= 1,
            b'E' => bits |= 2,
            b'l' => bits |= 4,
            _ => {
                let mut text = b"Invalid flag: '".to_vec();
                if flag == 0 {
                    text.extend_from_slice(b"\\0");
                } else {
                    text.push(flag);
                }
                text.extend_from_slice(b"' (");
                text.extend_from_slice((flag as i8 as u32).to_string().as_bytes());
                text.push(b')');
                return Err(text);
            }
        }
    }
    Ok(bits)
}

/// Pure Safe Rust exact key count for an AST node dictionary produced by `nvim_parse_expression`.
const fn ast_node_dict_capacity(kind: i32, has_children: bool) -> usize {
    3 + (has_children as usize)
        + (matches!(kind, 11 | 36) as usize)
        + (matches!(kind, 11 | 12 | 36 | 37) as usize)
        + ((kind == 4) as usize)
        + 3 * ((kind == 21) as usize)
        + (matches!(kind, 24 | 25 | 26 | 27 | 38) as usize)
}

const AST_NODE_TYPES: [&CStr; 39] = [
    c"Missing",
    c"OpMissing",
    c"Ternary",
    c"TernaryValue",
    c"Register",
    c"Subscript",
    c"ListLiteral",
    c"UnaryPlus",
    c"BinaryPlus",
    c"Nested",
    c"Call",
    c"PlainIdentifier",
    c"PlainKey",
    c"ComplexIdentifier",
    c"UnknownFigure",
    c"Lambda",
    c"DictLiteral",
    c"CurlyBracesIdentifier",
    c"Comma",
    c"Colon",
    c"Arrow",
    c"Comparison",
    c"Concat",
    c"ConcatOrSubscript",
    c"Integer",
    c"Float",
    c"SingleQuotedString",
    c"DoubleQuotedString",
    c"Or",
    c"And",
    c"UnaryMinus",
    c"BinaryMinus",
    c"Not",
    c"Multiplication",
    c"Division",
    c"Mod",
    c"Option",
    c"Environment",
    c"Assignment",
];

const CMP_TYPES: [&CStr; 5] = [
    c"Equal",
    c"Matches",
    c"Greater",
    c"GreaterOrEqual",
    c"Identical",
];

const ASGN_TYPES: [&CStr; 4] = [c"Plain", c"Add", c"Subtract", c"Concat"];

fn ast_node_type_name(kind: i32) -> &'static CStr {
    usize::try_from(kind)
        .ok()
        .and_then(|idx| AST_NODE_TYPES.get(idx).copied())
        .unwrap_or_else(|| panic!("invalid VimL AST node kind: {kind}"))
}

fn cmp_type_name(kind: i32) -> &'static CStr {
    usize::try_from(kind)
        .ok()
        .and_then(|idx| CMP_TYPES.get(idx).copied())
        .unwrap_or_else(|| panic!("invalid VimL comparison kind: {kind}"))
}

fn ccs_strategy_name(case: i32) -> &'static CStr {
    match u8::try_from(case) {
        Ok(0) => c"UseOption",
        Ok(b'#') => c"MatchCase",
        Ok(b'?') => c"IgnoreCase",
        _ => panic!("invalid VimL case-compare strategy: {case}"),
    }
}

fn asgn_type_name(kind: i32) -> &'static CStr {
    usize::try_from(kind)
        .ok()
        .and_then(|idx| ASGN_TYPES.get(idx).copied())
        .unwrap_or_else(|| panic!("invalid VimL assignment kind: {kind}"))
}

struct AstFrame {
    node: *mut ast::Node,
    children_len: Option<usize>,
}

fn parse(
    expr: String,
    flags: String,
    highlight: bool,
    mut a: Option<&mut Arena>,
    e: &mut Error,
) -> Dict {
    // SAFETY: `expr`/`flags` are valid API strings, `a` is an optional live `Arena`,
    // and `viml`/`ast` FFI calls run synchronously on the main editor thread.
    unsafe {
        let flag_bytes = if flags.data.is_null() || flags.size == 0 {
            &[][..]
        } else {
            core::slice::from_raw_parts(flags.data, flags.size)
        };
        let bits = match parse_viml_flags(flag_bytes) {
            Ok(b) => b,
            Err(text) => {
                helpers::set_error(e, 1, &text);
                return helpers::empty_dict();
            }
        };
        let lines = [
            viml::Line {
                data: expr.data,
                size: expr.size,
                allocated: false,
            },
            viml::Line {
                data: ptr::null(),
                size: 0,
                allocated: false,
            },
        ];
        let mut line_cursor = lines.as_ptr();
        let mut colors = MaybeUninit::<viml::Vector<viml::Highlight, 16>>::uninit();
        viml::initialize(colors.as_mut_ptr());
        let mut state = MaybeUninit::<viml::State>::uninit();
        viml::reovim_viml_init(
            state.as_mut_ptr(),
            viml::reovim_viml_simple_line,
            ptr::addr_of_mut!(line_cursor).cast(),
            if highlight {
                colors.as_mut_ptr()
            } else {
                ptr::null_mut()
            },
        );
        let mut tree = ast::reovim_viml_parse(state.as_mut_ptr(), bits);
        let mut ret_pairs: Vec<(&'static CStr, Object)> = Vec::with_capacity(4);
        let pos = (*state.as_ptr()).position;
        ret_pairs.push((
            c"len",
            integer(if pos.line == 1 { expr.size } else { pos.column } as i64),
        ));
        if !tree.error.message.is_null() {
            let msg = copied_bytes(a.as_deref_mut(), helpers::bytes(tree.error.message));
            let arg_bytes = if tree.error.argument.is_null() || tree.error.length <= 0 {
                &[][..]
            } else {
                core::slice::from_raw_parts(tree.error.argument, tree.error.length as usize)
            };
            let arg = copied_bytes(a.as_deref_mut(), arg_bytes);
            let err_dict = arena_dict_from_pairs(
                a.as_deref_mut(),
                2,
                &[(c"message", msg), (c"arg", arg)],
            );
            ret_pairs.push((c"error", dictionary(err_dict)));
        }
        if highlight {
            let colors_ref = &*colors.as_ptr();
            let hl_items = if colors_ref.items.is_null() || colors_ref.size == 0 {
                &[][..]
            } else {
                core::slice::from_raw_parts(colors_ref.items, colors_ref.size)
            };
            let mut hl_rows = Vec::with_capacity(hl_items.len());
            for &v in hl_items {
                let row = [
                    integer(v.start.line as i64),
                    integer(v.start.column as i64),
                    integer(v.end as i64),
                    string(cstring(v.group)),
                ];
                hl_rows.push(array(arena_array_slice(a.as_deref_mut(), &row)));
            }
            ret_pairs.push((
                c"highlight",
                array(arena_array_slice(a.as_deref_mut(), &hl_rows)),
            ));
        }
        viml::destroy(colors.as_mut_ptr());

        let mut stack: Vec<AstFrame> = Vec::with_capacity(16);
        let mut values: Vec<Object> = Vec::with_capacity(16);
        if !tree.root.is_null() {
            stack.push(AstFrame {
                node: tree.root,
                children_len: None,
            });
            tree.root = ptr::null_mut();
        }
        while let Some(frame) = stack.pop() {
            let node = frame.node;
            if frame.children_len.is_none() && !(*node).children.is_null() {
                let mut child_ptrs = Vec::with_capacity(2);
                let mut child = (*node).children;
                while !child.is_null() {
                    child_ptrs.push(child);
                    child = (*child).next;
                }
                stack.push(AstFrame {
                    node,
                    children_len: Some(child_ptrs.len()),
                });
                for &c in child_ptrs.iter().rev() {
                    stack.push(AstFrame {
                        node: c,
                        children_len: None,
                    });
                }
                continue;
            }
            let kind = (*node).kind;
            let has_children = frame.children_len.is_some();
            let capacity = ast_node_dict_capacity(kind, has_children);
            let mut pairs: Vec<(&'static CStr, Object)> = Vec::with_capacity(capacity);
            if let Some(count) = frame.children_len {
                let start_idx = values.len() - count;
                let children = arena_array_slice(a.as_deref_mut(), &values[start_idx..]);
                values.truncate(start_idx);
                pairs.push((c"children", array(children)));
            }
            pairs.push((c"type", string(borrowed(ast_node_type_name(kind)))));
            let start = [
                integer((*node).start.line as i64),
                integer((*node).start.column as i64),
            ];
            pairs.push((c"start", array(arena_array_slice(a.as_deref_mut(), &start))));
            pairs.push((c"len", integer((*node).length as i64)));
            match kind {
                26 | 27 => {
                    let s = (*node).data.string;
                    let bytes = if s.value.is_null() || s.size == 0 {
                        &[][..]
                    } else {
                        core::slice::from_raw_parts(s.value, s.size)
                    };
                    pairs.push((c"svalue", copied_bytes(a.as_deref_mut(), bytes)));
                    allocation::reovim_xfree(s.value.cast());
                }
                36 => {
                    let v = (*node).data.option;
                    pairs.push((c"scope", integer(v.scope as i64)));
                    let bytes = if v.name.is_null() || v.length == 0 {
                        &[][..]
                    } else {
                        core::slice::from_raw_parts(v.name, v.length)
                    };
                    pairs.push((c"ident", copied_bytes(a.as_deref_mut(), bytes)));
                }
                11 | 12 => {
                    let v = (*node).data.variable;
                    if kind == 11 {
                        pairs.push((c"scope", integer(v.scope as i64)));
                    }
                    let bytes = if v.identifier.is_null() || v.length == 0 {
                        &[][..]
                    } else {
                        core::slice::from_raw_parts(v.identifier, v.length)
                    };
                    pairs.push((c"ident", copied_bytes(a.as_deref_mut(), bytes)));
                }
                37 => {
                    let v = (*node).data.environment;
                    let bytes = if v.identifier.is_null() || v.length == 0 {
                        &[][..]
                    } else {
                        core::slice::from_raw_parts(v.identifier, v.length)
                    };
                    pairs.push((c"ident", copied_bytes(a.as_deref_mut(), bytes)));
                }
                4 => pairs.push((c"name", integer((*node).data.scalar as i64))),
                21 => {
                    let v = (*node).data.comparison;
                    pairs.push((c"cmp_type", string(borrowed(cmp_type_name(v.kind)))));
                    pairs.push((
                        c"ccs_strategy",
                        string(borrowed(ccs_strategy_name(v.case))),
                    ));
                    pairs.push((c"invert", boolean(v.inverted)));
                }
                25 => pairs.push((
                    c"fvalue",
                    Object {
                        kind: 3,
                        data: ApiData {
                            floating: f64::from_bits((*node).data.number),
                        },
                    },
                )),
                24 => pairs.push((
                    c"ivalue",
                    integer((*node).data.number.min(i64::MAX as u64) as i64),
                )),
                38 => {
                    let n = (*node).data.scalar;
                    pairs.push((
                        c"augmentation",
                        string(if n == 0 {
                            helpers::empty_string()
                        } else {
                            borrowed(asgn_type_name(n))
                        }),
                    ));
                }
                _ => {}
            }
            assert_eq!(pairs.len(), capacity);
            let node_dict = arena_dict_from_pairs(a.as_deref_mut(), capacity, &pairs);
            allocation::reovim_xfree(node.cast());
            values.push(dictionary(node_dict));
        }
        let output = values.pop().unwrap_or_else(helpers::nil);
        assert!(values.is_empty());
        ret_pairs.push((c"ast", output));
        let ret = arena_dict_from_pairs(a, ret_pairs.len(), &ret_pairs);
        ast::reovim_viml_free_ast(tree);
        viml::reovim_viml_destroy(state.as_mut_ptr());
        ret
    }
}

// The api/vimscript.c host table now lives here; api/deprecated.c takes its address only.

fn cursor_line() -> i32 {
    crate::value::window::host::curwin_live()
        .map_or(0, |w| w.read(reovim_state::typed_refs::win::CURSOR).line)
}

macro_rules! api_entry {($name:literal,$fn:ident,($($arg:ident:$ty:ty),*)->$ret:ty,$body:expr)=>{
    /// # Safety
    /// Retains the Neovim API entry point contract of the retired api/vimscript.c.
    pub unsafe extern "C-unwind" fn $fn($($arg:$ty),*)->$ret{
        // SAFETY: C API caller satisfies Neovim's `api/vimscript.c` entry-point contract.
        unsafe{$body}
    }
};}
macro_rules! api_entry_export {($name:literal,$fn:ident,($($arg:ident:$ty:ty),*)->$ret:ty,$body:expr)=>{
    /// # Safety
    /// Retains the Neovim API entry point contract of the retired api/vimscript.c.
    #[unsafe(export_name = $name)]pub unsafe extern "C-unwind" fn $fn($($arg:$ty),*)->$ret{
        // SAFETY: C API caller satisfies Neovim's `api/vimscript.c` entry-point contract.
        unsafe{$body}
    }
};}
api_entry!("nvim_exec2",nvim_exec2,(id:u64,src:String,o:*const ExecOptions,e:*mut Error)->Dict,exec(id,src,&*o,&mut *e));
api_entry!("exec_impl",entry_exec_impl,(id:u64,src:String,o:*const ExecOptions,e:*mut Error)->String,exec_impl(id,src,&*o,&mut *e));
api_entry_export!("nvim_command",nvim_command,(cmd:String,e:*mut Error)->(),command(cmd,&mut *e));
api_entry_export!("nvim_eval",nvim_eval,(expr:String,a:*mut Arena,e:*mut Error)->Object,eval(expr,a.as_mut(),&mut *e));
api_entry!("nvim_call_function",nvim_call_function,(name:String,args:Array,a:*mut Arena,e:*mut Error)->Object,call_function(name,args,a.as_mut(),&mut *e));
api_entry!("nvim_call_dict_function",nvim_call_dict_function,(input:Object,name:String,args:Array,a:*mut Arena,e:*mut Error)->Object,call_dict(input,name,args,a.as_mut(),&mut *e));
api_entry_export!("nvim_parse_expression",nvim_parse_expression,(expr:String,flags:String,highlight:bool,a:*mut Arena,e:*mut Error)->Dict,parse(expr,flags,highlight,a.as_mut(),&mut *e));

fn trim_leading_newline_cstr(buf: &mut [u8]) -> usize {
    if buf.first() == Some(&b'\n') {
        let new_len = buf.len() - 1;
        buf.copy_within(1.., 0);
        buf[new_len] = 0;
        new_len
    } else {
        buf.len()
    }
}

#[cfg(test)]
mod tests {
    use super::{
        EVAL_ERROR_BUF_LEN, EVAL_ERROR_MAX_EXPR_BYTES, EVAL_ERROR_PREFIX, format_eval_error,
    };

    #[test]
    fn format_eval_error_handles_boundary_lengths() {
        for len in [0usize, 10, 255, 256, 257, 1000] {
            let input = vec![b'!'; len];
            let mut buf = [0u8; EVAL_ERROR_BUF_LEN];
            let written = format_eval_error(&input, &mut buf);
            let expected_expr = len.min(EVAL_ERROR_MAX_EXPR_BYTES);
            assert_eq!(written, EVAL_ERROR_PREFIX.len() + expected_expr + 1);
            assert_eq!(&buf[..EVAL_ERROR_PREFIX.len()], EVAL_ERROR_PREFIX);
            assert_eq!(
                &buf[EVAL_ERROR_PREFIX.len()..EVAL_ERROR_PREFIX.len() + expected_expr],
                &input[..expected_expr]
            );
            assert_eq!(buf[EVAL_ERROR_PREFIX.len() + expected_expr], b'\'');
        }
    }

    #[test]
    fn vimscript_depth_guard_tracks_nesting_and_restores_on_unwind() {
        use super::{CALL_DEPTH, EVAL_DEPTH, VimscriptDepthGuard, VimscriptDepthKind};

        assert_eq!(EVAL_DEPTH.with(core::cell::Cell::get), 0);
        {
            let (_g1, outermost1) = VimscriptDepthGuard::enter(VimscriptDepthKind::Eval);
            assert!(outermost1);
            assert_eq!(EVAL_DEPTH.with(core::cell::Cell::get), 1);
            let (_g2, outermost2) = VimscriptDepthGuard::enter(VimscriptDepthKind::Eval);
            assert!(!outermost2);
            assert_eq!(EVAL_DEPTH.with(core::cell::Cell::get), 2);
        }
        assert_eq!(EVAL_DEPTH.with(core::cell::Cell::get), 0);

        let _ = std::panic::catch_unwind(|| {
            let (_g, outermost) = VimscriptDepthGuard::enter(VimscriptDepthKind::Call);
            assert!(outermost);
            assert_eq!(CALL_DEPTH.with(core::cell::Cell::get), 1);
            panic!("simulated vimscript call panic");
        });
        assert_eq!(CALL_DEPTH.with(core::cell::Cell::get), 0);
    }

    #[test]
    fn trim_leading_newline_cstr_shifts_and_nul_terminates() {
        let mut with_nl = *b"\nhello";
        let len = super::trim_leading_newline_cstr(&mut with_nl);
        assert_eq!(len, 5);
        assert_eq!(&with_nl, b"hello\0");

        let mut without_nl = *b"world";
        let len2 = super::trim_leading_newline_cstr(&mut without_nl);
        assert_eq!(len2, 5);
        assert_eq!(&without_nl, b"world");
    }

    #[test]
    fn empty_value_starts_as_var_unknown() {
        let v = super::empty_value();
        assert_eq!(v.kind, 0);
        assert_eq!(v.lock, 0);
    }

    #[test]
    fn parse_viml_flags_and_ast_node_dict_capacity() {
        assert_eq!(super::parse_viml_flags(b""), Ok(0));
        assert_eq!(super::parse_viml_flags(b"mEl"), Ok(7));
        assert_eq!(super::parse_viml_flags(b"mm"), Ok(1));
        assert_eq!(
            super::parse_viml_flags(b"x"),
            Err(b"Invalid flag: 'x' (120)".to_vec())
        );
        assert_eq!(
            super::parse_viml_flags(b"\0"),
            Err(b"Invalid flag: '\\0' (0)".to_vec())
        );

        assert_eq!(super::ast_node_dict_capacity(0, false), 3);
        assert_eq!(super::ast_node_dict_capacity(0, true), 4);
        assert_eq!(super::ast_node_dict_capacity(11, false), 5);
        assert_eq!(super::ast_node_dict_capacity(21, true), 7);
        assert_eq!(super::ast_node_dict_capacity(24, false), 4);
    }

    #[test]
    fn viml_ast_name_tables_match_canonical_names() {
        assert_eq!(super::ast_node_type_name(0), c"Missing");
        assert_eq!(super::ast_node_type_name(21), c"Comparison");
        assert_eq!(super::ast_node_type_name(38), c"Assignment");
        assert_eq!(super::cmp_type_name(0), c"Equal");
        assert_eq!(super::cmp_type_name(4), c"Identical");
        assert_eq!(super::ccs_strategy_name(0), c"UseOption");
        assert_eq!(super::ccs_strategy_name(i32::from(b'#')), c"MatchCase");
        assert_eq!(super::ccs_strategy_name(i32::from(b'?')), c"IgnoreCase");
        assert_eq!(super::asgn_type_name(1), c"Add");
        assert_eq!(super::asgn_type_name(3), c"Concat");
    }
}
