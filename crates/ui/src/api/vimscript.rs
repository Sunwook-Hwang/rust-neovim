//! Vimscript API execution and AST object conversion share canonical Rust owners.
use super::helpers::{try_enter as begin, try_leave as end};
use super::{
    converter, helpers,
    parsed_expression::{self, Content, Parsed},
};
use crate::{
    allocation::Arena,
    decoration::{
        ApiArray as Array, ApiData, ApiDict as Dict, ApiError as Error, ApiObject as Object,
        ApiPair as Pair, ApiString as String,
    },
    event_args::ApiValue,
    garray::{self, GArray},
    runtime::reovim_do_source_str as source_text,
    script::api_object::{boolean, cstring, dictionary, integer, string},
    value::{
        Value,
        expression::evaluator::{self, EvalArg},
    },
    viml::expressions as ast,
};
use core::{cell::Cell, ffi::CStr, ptr};
use reovim_features::safe_facade::TypvalRef;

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
        reovim_base::editor_globals::set_force_abort(false);
        reovim_base::editor_globals::set_suppress_errthrow(false);
        reovim_base::editor_globals::set_did_throw(false);
        reovim_base::editor_globals::set_did_emsg(0);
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
        // SAFETY: Main-thread execution; `capture_ga` is a live global and
        // `local` points to the caller's pinned stack `GArray` for the guard's lifetime.
        let (capture, redirect) = unsafe {
            let capture = *crate::startup::globals_retired::capture_ga
                .get()
                .cast_const()
                .cast::<*mut GArray>();
            let redirect = reovim_base::editor_globals::redir_off();
            if output {
                *crate::startup::globals_retired::capture_ga
                    .get()
                    .cast::<*mut GArray>() = local;
                reovim_base::editor_globals::set_redir_off(false);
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
                reovim_base::editor_globals::set_redir_off(self.redirect);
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
        let mut guard = ExecCaptureGuard::enter(id, o.output, &mut local, &state, e, &mut result);
        // SAFETY: `src.data` is a NUL-terminated caller string on the main thread.
        unsafe { source_text(src.data, c"nvim_exec2()".as_ptr().cast_mut().cast()) };
        guard.completed = true;
    }
    result
}

fn exec(id: u64, src: String, o: &ExecOptions, e: &mut Error) -> Dict {
    let text = exec_impl(id, src, o, e);
    if e.kind == -1 && o.output {
        // This result is heap-owned and `free_dict` frees its keys too;
        // AST arena dictionaries below deliberately use borrowed static keys.
        let output = Pair {
            key: helpers::arena_bytes(None, b"output"),
            value: string(text),
        };
        return helpers::arena_dict_of(None, 1, &[output]);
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
            self.value.clear();
        }
    }
}

/// Evaluates the expression `expr` into an owned `Value` via `reovim_eval0`.
fn eval_expr_to_value(expr: &String, format_error: bool, e: &mut Error) -> Option<OwnedValue> {
    let mut owned = OwnedValue::new(true);
    let mut s = helpers::TryState::default();
    begin(&mut s);
    // SAFETY: an API string is NUL-terminated and `EVALARG_EVALUATE` is live on the main editor thread.
    let ok = unsafe {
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
        ok
    };
    end(&s, e);
    if e.kind != -1 {
        return None;
    }
    if ok == 0 {
        if format_error {
            let mut message = [0u8; EVAL_ERROR_BUF_LEN];
            let message_len = format_eval_error(helpers::text_bytes(expr), &mut message);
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
    let Some(mut owned) = eval_expr_to_value(&expr, true, e) else {
        return helpers::nil();
    };
    converter::vim_to_object(&mut owned.value, a, false)
}

/// Arguments of one Vimscript call, cleared last to first.
struct CallArgs {
    /// The slot after the last argument keeps its unknown kind, which ends the list.
    values: [Value; MAX_CALL_ARGS + 1],
    count: usize,
}

const MAX_CALL_ARGS: usize = 20;

impl CallArgs {
    const fn new() -> Self {
        Self {
            values: [empty_value(); MAX_CALL_ARGS + 1],
            count: 0,
        }
    }

    /// Converts `args`, or returns false when they are too many for one call.
    fn fill(&mut self, args: &[Object]) -> bool {
        if args.len() > MAX_CALL_ARGS {
            return false;
        }
        for (value, &item) in self.values.iter_mut().zip(args) {
            let mut item = item;
            converter::object_to_vim(&mut item, value, false);
        }
        self.count = args.len();
        true
    }
}

impl Drop for CallArgs {
    fn drop(&mut self) {
        self.values[..self.count]
            .iter_mut()
            .rev()
            .for_each(Value::clear);
    }
}

fn call(
    name: &String,
    args: &Array,
    selfdict: Option<&mut Value>,
    a: Option<&mut Arena>,
    e: &mut Error,
) -> Object {
    let mut values = CallArgs::new();
    if !values.fill(helpers::array_items(args)) {
        helpers::set_error(e, 1, b"Function called with too many arguments");
        return helpers::nil();
    }
    let mut out = OwnedValue::new(true);
    let _depth = enter_depth_and_reset(VimscriptDepthKind::Call);
    let mut execution = evaluator::FuncExec::evaluated();
    let line = cursor_line();
    execution.firstline = line;
    execution.lastline = line;
    let selfdict = selfdict.filter(|value| value.as_dict().is_some());
    let mut s = helpers::TryState::default();
    begin(&mut s);
    // SAFETY: `name` is an API string, and an unknown value follows the `count` arguments; the
    // arguments, `out` and the value that holds the dictionary stay borrowed until the call returns.
    unsafe {
        if let Some(value) = selfdict {
            execution.selfdict = value.data.dict;
        }
        evaluator::userfunc::reovim_user_call_func(
            name.data,
            name.size as i32,
            &mut out.value,
            values.count as i32,
            values.values.as_mut_ptr(),
            &mut execution,
        );
    }
    end(&s, e);
    if e.kind == -1 {
        converter::vim_to_object(&mut out.value, a, false)
    } else {
        helpers::nil()
    }
}

fn call_function(name: &String, args: &Array, a: Option<&mut Arena>, e: &mut Error) -> Object {
    call(name, args, None, a, e)
}

fn format_prefixed_error(prefix: &[u8], name: &[u8], e: &mut Error) {
    let mut text = Vec::with_capacity(prefix.len() + name.len());
    text.extend_from_slice(prefix);
    text.extend_from_slice(name);
    helpers::set_error(e, 1, &text);
}

fn call_dict(
    mut input: Object,
    mut name: String,
    args: &Array,
    a: Option<&mut Arena>,
    e: &mut Error,
) -> Object {
    let (mut owned, is_expression) = match ApiValue::decode(&input) {
        Some(ApiValue::String(expr)) => match eval_expr_to_value(expr, false, e) {
            Some(v) => (v, true),
            None => return helpers::nil(),
        },
        Some(ApiValue::Dict(_)) => {
            let mut v = OwnedValue::new(false);
            converter::object_to_vim(&mut input, &mut v.value, false);
            (v, false)
        }
        _ => {
            helpers::expect_cstr_bytes(e, c"dict argument", b"String or Dict", None);
            return helpers::nil();
        }
    };
    let Some(dict) = owned.value.as_dict() else {
        helpers::set_error(e, 1, b"dict not found");
        return helpers::nil();
    };
    let key = helpers::string_bytes(&name);
    if is_expression && !key.is_empty() {
        let Some(function) = dict.find_value(key) else {
            format_prefixed_error(b"Not found: ", helpers::text_bytes(&name), e);
            return helpers::nil();
        };
        if function.kind == 9 {
            helpers::set_error(e, 1, b"partial function not supported");
            return helpers::nil();
        }
        if function.kind != 3 {
            format_prefixed_error(b"Not a function: ", helpers::text_bytes(&name), e);
            return helpers::nil();
        }
        // The dictionary keeps the name alive until `owned` is dropped after the call.
        name = TypvalRef::from_ref(function)
            .as_func_name()
            .map_or_else(helpers::empty_string, borrowed);
    }
    if name.size == 0 {
        helpers::set_error(e, 1, b"Invalid function name: (empty)");
        return helpers::nil();
    }
    call(&name, args, Some(&mut owned.value), a, e)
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

/// The dictionary of one node, whose children are already converted. `pairs` is scratch space.
fn ast_node_dict(
    node: &ast::Node,
    children: &[Object],
    pairs: &mut Vec<Pair>,
    mut a: Option<&mut Arena>,
) -> Object {
    pairs.clear();
    if !children.is_empty() {
        let children = helpers::arena_array_of(a.as_deref_mut(), children);
        pairs.push(helpers::pair(c"children", array(children)));
    }
    let start = [
        integer(node.start.line as i64),
        integer(node.start.column as i64),
    ];
    pairs.extend([
        helpers::pair(c"type", string(borrowed(ast_node_type_name(node.kind)))),
        helpers::pair(
            c"start",
            array(helpers::arena_array_of(a.as_deref_mut(), &start)),
        ),
        helpers::pair(c"len", integer(node.length as i64)),
    ]);
    let mut text = |bytes| string(helpers::arena_bytes(a.as_deref_mut(), bytes));
    match Content::of(node) {
        Content::Text(value) => pairs.push(helpers::pair(c"svalue", text(value))),
        Content::Option { scope, name } | Content::Identifier { scope, name } => pairs.extend([
            helpers::pair(c"scope", integer(scope.into())),
            helpers::pair(c"ident", text(name)),
        ]),
        Content::Key(name) | Content::Environment(name) => {
            pairs.push(helpers::pair(c"ident", text(name)));
        }
        Content::Register(name) => pairs.push(helpers::pair(c"name", integer(name.into()))),
        Content::Comparison {
            kind,
            case,
            inverted,
        } => pairs.extend([
            helpers::pair(c"cmp_type", string(borrowed(cmp_type_name(kind)))),
            helpers::pair(c"ccs_strategy", string(borrowed(ccs_strategy_name(case)))),
            helpers::pair(c"invert", boolean(inverted)),
        ]),
        Content::Float(floating) => pairs.push(helpers::pair(
            c"fvalue",
            Object {
                kind: 3,
                data: ApiData { floating },
            },
        )),
        Content::Integer(number) => pairs.push(helpers::pair(
            c"ivalue",
            integer(i64::try_from(number).unwrap_or(i64::MAX)),
        )),
        Content::Assignment(0) => {
            pairs.push(helpers::pair(
                c"augmentation",
                string(helpers::empty_string()),
            ));
        }
        Content::Assignment(kind) => pairs.push(helpers::pair(
            c"augmentation",
            string(borrowed(asgn_type_name(kind))),
        )),
        Content::None => {}
    }
    dictionary(helpers::arena_dict_of(a, pairs.len(), pairs))
}

/// The tree below `root` as nested dictionaries. It walks with a stack of its own, because the
/// nesting of an expression has no limit.
fn ast_dict(root: Option<&ast::Node>, mut a: Option<&mut Arena>) -> Object {
    // A node is visited first to push its children, then with their count to be converted.
    let mut stack: Vec<_> = root.map(|root| (root, None)).into_iter().collect();
    let mut values: Vec<Object> = Vec::new();
    let mut pairs = Vec::new();
    while let Some((node, children)) = stack.pop() {
        let Some(count) = children else {
            let node_at = stack.len();
            stack.push((node, None));
            stack.extend(parsed_expression::children(node).map(|child| (child, None)));
            let children = &mut stack[node_at + 1..];
            children.reverse();
            stack[node_at].1 = Some(stack.len() - node_at - 1);
            continue;
        };
        let first = values.len() - count;
        let value = ast_node_dict(node, &values[first..], &mut pairs, a.as_deref_mut());
        values.truncate(first);
        values.push(value);
    }
    values.pop().unwrap_or_else(helpers::nil)
}

fn parse(
    expr: &String,
    flags: &String,
    highlight: bool,
    mut a: Option<&mut Arena>,
    e: &mut Error,
) -> Dict {
    let bits = match parse_viml_flags(helpers::string_bytes(flags)) {
        Ok(bits) => bits,
        Err(text) => {
            helpers::set_error(e, 1, &text);
            return helpers::empty_dict();
        }
    };
    let parsed = Parsed::new(helpers::string_bytes(expr), bits, highlight);
    let mut pairs: Vec<Pair> = Vec::with_capacity(4);
    pairs.push(helpers::pair(c"len", integer(parsed.length as i64)));
    if let Some(error) = &parsed.error {
        let mut text = |bytes| string(helpers::arena_bytes(a.as_deref_mut(), bytes));
        let error = [
            helpers::pair(c"message", text(error.message.to_bytes())),
            helpers::pair(c"arg", text(error.argument)),
        ];
        let error = helpers::arena_dict_of(a.as_deref_mut(), 2, &error);
        pairs.push(helpers::pair(c"error", dictionary(error)));
    }
    if highlight {
        let rows: Vec<_> = parsed
            .highlights
            .iter()
            .map(|span| {
                let row = [
                    integer(span.start.line as i64),
                    integer(span.start.column as i64),
                    integer(span.end as i64),
                    string(borrowed(span.group)),
                ];
                array(helpers::arena_array_of(a.as_deref_mut(), &row))
            })
            .collect();
        pairs.push(helpers::pair(
            c"highlight",
            array(helpers::arena_array_of(a.as_deref_mut(), &rows)),
        ));
    }
    let tree = ast_dict(parsed.root(), a.as_deref_mut());
    pairs.push(helpers::pair(c"ast", tree));
    helpers::arena_dict_of(a, pairs.len(), &pairs)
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
api_entry!("nvim_call_function",nvim_call_function,(name:String,args:Array,a:*mut Arena,e:*mut Error)->Object,call_function(&name,&args,a.as_mut(),&mut *e));
api_entry!("nvim_call_dict_function",nvim_call_dict_function,(input:Object,name:String,args:Array,a:*mut Arena,e:*mut Error)->Object,call_dict(input,name,&args,a.as_mut(),&mut *e));
api_entry_export!("nvim_parse_expression",nvim_parse_expression,(expr:String,flags:String,highlight:bool,a:*mut Arena,e:*mut Error)->Dict,parse(&expr,&flags,highlight,a.as_mut(),&mut *e));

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
    fn parse_viml_flags_reads_each_flag() {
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

    #[test]
    fn a_parsed_tree_is_read_by_type() {
        use super::{Content, Parsed, parsed_expression};
        let parsed = Parsed::new(b"g:var ==# 12", 0, true);
        assert!(parsed.error.is_none());
        assert_eq!(parsed.length, 12);
        assert_eq!(parsed.highlights.len(), 6);
        let root = parsed.root().expect("a tree");
        let Content::Comparison { case, .. } = Content::of(root) else {
            panic!("not a comparison");
        };
        assert_eq!(case, i32::from(b'#'));
        let children: Vec<_> = parsed_expression::children(root).map(Content::of).collect();
        assert!(matches!(
            children[..],
            [
                Content::Identifier {
                    scope: 103,
                    name: b"var"
                },
                Content::Integer(12)
            ]
        ));
    }

    #[test]
    fn a_parse_error_names_the_rest_of_the_source() {
        use super::Parsed;
        let parsed = Parsed::new(b"1 +)", 0, false);
        let error = parsed.error.as_ref().expect("an error");
        assert_eq!(error.argument, b")");
        assert!(error.message.to_bytes().starts_with(b"E15: "));
        assert!(parsed.highlights.is_empty());
    }

    #[test]
    fn an_empty_source_has_no_error_text() {
        use super::Parsed;
        let parsed = Parsed::new(b"", 0, false);
        assert_eq!(parsed.length, 0);
        assert!(
            parsed
                .error
                .as_ref()
                .is_none_or(|error| error.argument.is_empty())
        );
    }
}
