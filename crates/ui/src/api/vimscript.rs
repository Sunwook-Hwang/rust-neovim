//! Vimscript API execution and AST object conversion share canonical Rust owners.
use super::{converter, helpers};
use crate::{
    allocation::{self, Arena},
    decoration::{
        ApiArray as Array, ApiData, ApiDict as Dict, ApiError as Error, ApiObject as Object,
        ApiPair as Pair, ApiString as String,
    },
    garray::{self, GArray},
    value::{
        self, Dict as VimDict, Value,
        expression::evaluator::{self, EvalArg},
    },
    viml::{self, expressions as ast},
};
use core::cell::Cell;
use core::{
    ffi::CStr,
    mem::{self, MaybeUninit},
    ptr,
};
#[repr(C)]
pub struct ExecOptions {
    pub output: bool,
}
const NIL: Object = Object {
    kind: 0,
    data: ApiData { integer: 0 },
};
fn integer(n: i64) -> Object {
    Object {
        kind: 2,
        data: ApiData { integer: n },
    }
}
fn string(s: String) -> Object {
    Object {
        kind: 4,
        data: ApiData { string: s },
    }
}
fn array(a: Array) -> Object {
    Object {
        kind: 5,
        data: ApiData { array: a },
    }
}
fn dict(d: Dict) -> Object {
    Object {
        kind: 6,
        data: ApiData { dict: d },
    }
}
unsafe fn cstr(p: *const u8) -> String {
    // SAFETY: Caller passes a valid NUL-terminated C string.
    unsafe {
        String {
            data: p.cast_mut(),
            size: CStr::from_ptr(p.cast()).count_bytes(),
        }
    }
}

fn borrowed(key: &CStr) -> String {
    String {
        data: key.as_ptr().cast_mut().cast(),
        size: key.to_bytes().len(),
    }
}

fn put(d: &mut Dict, key: &CStr, value: Object) {
    assert!(!d.items.is_null() && d.size < d.capacity);
    // SAFETY: `d.items` is non-null and `d.size < d.capacity` is checked above.
    unsafe {
        d.items.add(d.size).write(Pair {
            key: borrowed(key),
            value,
        });
        d.size += 1;
    }
}

fn add(a: &mut Array, value: Object) {
    assert!(!a.items.is_null() && a.size < a.capacity);
    // SAFETY: `a.items` is non-null and `a.size < a.capacity` is checked above.
    unsafe {
        a.items.add(a.size).write(value);
        a.size += 1;
    }
}
use super::helpers::{try_enter as begin, try_leave as end};
use crate::value::typval_retired::entry_tv_clear as clear;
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

pub(crate) fn exec_impl(id: u64, src: String, o: &ExecOptions, e: &mut Error) -> String {
    // SAFETY: Main-thread Vimscript execution with valid `ApiString` `src` and live `Error` `e`.
    unsafe {
        let output = o.output;
        let (silent, redirect, capture, column) = (
            reovim_base::editor_globals::msg_silent(),
            *crate::startup::globals_retired::redir_off
                .get()
                .cast_const()
                .cast::<bool>(),
            *crate::startup::globals_retired::capture_ga
                .get()
                .cast_const()
                .cast::<*mut GArray>(),
            reovim_base::editor_globals::msg_col(),
        );
        let mut local = GArray {
            len: 0,
            maxlen: 0,
            itemsize: 1,
            growsize: 80,
            data: ptr::null_mut(),
        };
        if output {
            *crate::startup::globals_retired::capture_ga
                .get()
                .cast::<*mut GArray>() = &mut local;
        }
        let mut state = helpers::TryState::default();
        begin(&mut state);
        if output {
            reovim_base::editor_globals::add_msg_silent(1);
            *crate::startup::globals_retired::redir_off
                .get()
                .cast::<bool>() = false;
            reovim_base::editor_globals::set_msg_col(0);
        }
        struct ExecCleanup {
            output: bool,
            capture: *mut GArray,
            silent: i32,
            redirect: bool,
            column: i32,
            context: crate::value::abi_types::ScriptContext,
            state: *const helpers::TryState,
            err: *mut Error,
            local: *mut GArray,
            armed: bool,
        }
        impl Drop for ExecCleanup {
            fn drop(&mut self) {
                if !self.armed {
                    return;
                }
                // SAFETY: Unwind-only cleanup restoring globals that pointed at stack locals in `exec_impl`.
                unsafe {
                    if self.output {
                        *crate::startup::globals_retired::capture_ga
                            .get()
                            .cast::<*mut GArray>() = self.capture;
                        reovim_base::editor_globals::set_msg_silent(self.silent);
                        *crate::startup::globals_retired::redir_off
                            .get()
                            .cast::<bool>() = self.redirect;
                        reovim_base::editor_globals::set_msg_col(self.column);
                    }
                    *crate::api::helpers::helpers_hf::script() = self.context;
                    end(&*self.state, &mut *self.err);
                    if self.output {
                        garray::reovim_ga_clear(self.local);
                    }
                }
            }
        }
        let context = helpers::sctx(id);
        let err_ptr: *mut Error = e;
        let mut cleanup = ExecCleanup {
            output,
            capture,
            silent,
            redirect,
            column,
            context,
            state: &state,
            err: err_ptr,
            local: &mut local,
            armed: true,
        };
        source_text(src.data, c"nvim_exec2()".as_ptr().cast_mut().cast());
        cleanup.armed = false;
        if output {
            *crate::startup::globals_retired::capture_ga
                .get()
                .cast::<*mut GArray>() = capture;
            reovim_base::editor_globals::set_msg_silent(silent);
            *crate::startup::globals_retired::redir_off
                .get()
                .cast::<bool>() = redirect;
            reovim_base::editor_globals::set_msg_col(column);
        }
        *crate::api::helpers::helpers_hf::script() = context;
        end(&state, &mut *err_ptr);
        if (*err_ptr).kind == -1 && output && local.len > 1 {
            let slice = core::slice::from_raw_parts_mut(local.data, local.len as usize);
            let size = trim_leading_newline_cstr(slice);
            String {
                data: local.data,
                size,
            }
        } else {
            if output {
                garray::reovim_ga_clear(&mut local);
            }
            String {
                data: ptr::null_mut(),
                size: 0,
            }
        }
    }
}

fn exec(id: u64, src: String, o: &ExecOptions, e: &mut Error) -> Dict {
    let text = exec_impl(id, src, o, e);
    let mut d = Dict {
        size: 0,
        capacity: 0,
        items: ptr::null_mut(),
    };
    if e.kind == -1 && o.output {
        // SAFETY: Allocates a 1-entry heap `Dict` and writes its single `"output"` pair.
        unsafe {
            d.items = allocation::reovim_xmalloc(mem::size_of::<Pair>()).cast();
            d.capacity = 1;
            // This result is heap-owned and api_free_dict frees its keys too.
            // AST arena dictionaries below deliberately use borrowed static keys.
            let key = helpers::arena_string(ptr::null_mut(), borrowed(c"output"));
            d.items.write(Pair {
                key,
                value: string(text),
            });
            d.size = 1;
        }
    }
    d
}

pub(crate) fn command(cmd: String, e: &mut Error) {
    // SAFETY: Main-thread command execution with valid `ApiString` `cmd` and live `Error` `e`.
    unsafe {
        let mut s = helpers::TryState::default();
        begin(&mut s);
        crate::command::services::reovim_do_cmdline_cmd(cmd.data);
        end(&s, e)
    }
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

fn eval(expr: String, a: Option<&mut Arena>, e: &mut Error) -> Object {
    let a: *mut Arena = a.map_or(ptr::null_mut(), core::ptr::from_mut);
    // SAFETY: `expr` is a valid API `String`, `a` is an optional live `Arena`, and `e` is a live `Error`.
    unsafe {
        let _depth = enter_depth_and_reset(VimscriptDepthKind::Eval);
        let mut value = empty_value();
        let mut s = helpers::TryState::default();
        begin(&mut s);
        let ok = evaluator::reovim_eval0(
            expr.data,
            &mut value,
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
        end(&s, &mut *e);
        let result = if e.kind != -1 {
            NIL
        } else if ok == 0 {
            let text = if expr.data.is_null() {
                &[][..]
            } else {
                CStr::from_ptr(expr.data.cast()).to_bytes()
            };
            let mut message = [0u8; EVAL_ERROR_BUF_LEN];
            let message_len = format_eval_error(text, &mut message);
            helpers::set_error(e, 0, &message[..message_len]);
            NIL
        } else {
            converter::vim_to_object(&mut value, a, false)
        };
        clear(&mut value);
        result
    }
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
    // SAFETY: Caller upholds the documented main-thread `Value`, `name`, `out`, and `e` contracts.
    unsafe {
        let _depth = enter_depth_and_reset(VimscriptDepthKind::Call);
        *out = empty_value();
        let mut execution = evaluator::FuncExec::evaluated();
        let line = cursor_line();
        execution.firstline = line;
        execution.lastline = line;
        execution.selfdict = selfdict;
        let mut s = helpers::TryState::default();
        begin(&mut s);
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
    let selfdict: *mut VimDict = selfdict.map_or(ptr::null_mut(), core::ptr::from_mut);
    let a: *mut Arena = a.map_or(ptr::null_mut(), core::ptr::from_mut);
    // SAFETY: `name`/`args` are valid API values, `selfdict`/`a` are optional live refs, and `e` is a live `Error`.
    unsafe {
        if args.size > 20usize {
            helpers::set_error(e, 1, b"Function called with too many arguments");
            return NIL;
        }
        let mut values = [empty_value(); 21];
        if args.size > 0 {
            let arg_items = core::slice::from_raw_parts(args.items, args.size);
            for (v, &item) in values.iter_mut().zip(arg_items) {
                let mut item = item;
                converter::object_to_vim(&mut item, &mut *v, false);
            }
        }
        let mut value = empty_value();
        call_function_typvals(
            name,
            values.as_mut_ptr(),
            args.size,
            selfdict,
            &mut value,
            e,
        );
        let result = if e.kind == -1 {
            converter::vim_to_object(&mut value, a, false)
        } else {
            NIL
        };
        clear(&mut value);
        for v in values[..args.size].iter_mut().rev() {
            clear(v);
        }
        result
    }
}

fn call_function(name: String, args: Array, a: Option<&mut Arena>, e: &mut Error) -> Object {
    call(name, args, None, a, e)
}

fn call_dict(
    input: Object,
    mut name: String,
    args: Array,
    a: Option<&mut Arena>,
    e: &mut Error,
) -> Object {
    let a: *mut Arena = a.map_or(ptr::null_mut(), core::ptr::from_mut);
    // SAFETY: `input`/`name`/`args` are valid API values, `a` is an optional live `Arena`, and `e` is a live `Error`.
    unsafe {
        let mut value = empty_value();
        let mustfree = input.kind == 4;
        match input.kind {
            4 => {
                let mut s = helpers::TryState::default();
                begin(&mut s);
                let ok = evaluator::reovim_eval0(
                    input.data.string.data,
                    &mut value,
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
                end(&s, &mut *e);
                if e.kind != -1 {
                    return NIL;
                }
                assert!(ok != 0);
            }
            6 => {
                let mut input = input;
                converter::object_to_vim(&mut input, &mut value, false);
            }
            _ => {
                helpers::expected(
                    e,
                    c"dict argument".as_ptr().cast(),
                    c"String or Dict".as_ptr().cast(),
                    ptr::null(),
                );
                return NIL;
            }
        }
        let result = 'result: {
            let selfdict = value.data.dict;
            if value.kind != 5 || selfdict.is_null() {
                helpers::set_error(e, 1, b"dict not found");
                break 'result NIL;
            }
            if !name.data.is_null() && name.size > 0 && input.kind != 6 {
                let item = value::reovim_tv_dict_find(selfdict, name.data, name.size as isize);
                if item.is_null() {
                    let mut text = b"Not found: ".to_vec();
                    text.extend_from_slice(CStr::from_ptr(name.data.cast()).to_bytes());
                    helpers::set_error(e, 1, &text);
                    break 'result NIL;
                }
                if (*item).value.kind == 9 {
                    helpers::set_error(e, 1, b"partial function not supported");
                    break 'result NIL;
                }
                if (*item).value.kind != 3 {
                    let mut text = b"Not a function: ".to_vec();
                    text.extend_from_slice(CStr::from_ptr(name.data.cast()).to_bytes());
                    helpers::set_error(e, 1, &text);
                    break 'result NIL;
                }
                name = cstr((*item).value.data.string);
            }
            if name.data.is_null() || name.size < 1 {
                helpers::set_error(e, 1, b"Invalid function name: (empty)");
                break 'result NIL;
            }
            call(name, args, selfdict.as_mut(), a.as_mut(), e)
        };
        if mustfree {
            clear(&mut value);
        }
        result
    }
}

#[derive(Clone, Copy)]
struct Convert {
    node: *mut *mut ast::Node,
    output: *mut Object,
}

unsafe fn copied(a: *mut Arena, p: *const u8, n: usize) -> Object {
    // SAFETY: Caller passes valid arena `a` and `n`-byte slice starting at `p`.
    unsafe {
        string(helpers::arena_string(
            a,
            String {
                data: p.cast_mut(),
                size: n,
            },
        ))
    }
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

fn parse(
    expr: String,
    flags: String,
    highlight: bool,
    a: Option<&mut Arena>,
    e: &mut Error,
) -> Dict {
    let a: *mut Arena = a.map_or(ptr::null_mut(), core::ptr::from_mut);
    // SAFETY: `expr`/`flags` are valid API strings, `a` is an optional live `Arena`, and `e` is a live `Error`.
    unsafe {
        let empty = Dict {
            size: 0,
            capacity: 0,
            items: ptr::null_mut(),
        };
        let flag_bytes = if flags.data.is_null() || flags.size == 0 {
            &[]
        } else {
            core::slice::from_raw_parts(flags.data, flags.size)
        };
        let bits = match parse_viml_flags(flag_bytes) {
            Ok(b) => b,
            Err(text) => {
                helpers::set_error(e, 1, &text);
                return empty;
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
        let mut ret = helpers::arena_dict(
            a,
            2 + usize::from(!tree.error.message.is_null()) + usize::from(highlight),
        );
        let pos = (*state.as_ptr()).position;
        put(
            &mut ret,
            c"len",
            integer(if pos.line == 1 { expr.size } else { pos.column } as i64),
        );
        if !tree.error.message.is_null() {
            let mut d = helpers::arena_dict(a, 2);
            let text = cstr(tree.error.message);
            put(&mut d, c"message", copied(a, text.data, text.size));
            put(
                &mut d,
                c"arg",
                copied(a, tree.error.argument, tree.error.length as usize),
            );
            put(&mut ret, c"error", dict(d));
        }
        if highlight {
            let mut output = helpers::arena_array(a, (*colors.as_ptr()).size);
            let hl_items = if (*colors.as_ptr()).items.is_null() || (*colors.as_ptr()).size == 0 {
                &[]
            } else {
                core::slice::from_raw_parts((*colors.as_ptr()).items, (*colors.as_ptr()).size)
            };
            for &v in hl_items {
                let mut row = helpers::arena_array(a, 4);
                add(&mut row, integer(v.start.line as i64));
                add(&mut row, integer(v.start.column as i64));
                add(&mut row, integer(v.end as i64));
                add(&mut row, string(cstr(v.group)));
                add(&mut output, array(row));
            }
            put(&mut ret, c"highlight", array(output));
        }
        viml::destroy(colors.as_mut_ptr());
        let mut stack = Vec::with_capacity(16);
        let mut output = NIL;
        stack.push(Convert {
            node: ptr::addr_of_mut!(tree.root),
            output: &mut output,
        });
        while let Some(&cur) = stack.last() {
            let node = *cur.node;
            if node.is_null() {
                assert!(stack.len() == 1);
                stack.pop();
                continue;
            }
            let kind = (*node).kind;
            if (*cur.output).kind == 0 {
                let n = ast_node_dict_capacity(kind, !(*node).children.is_null());
                cur.output.write(dict(helpers::arena_dict(a, n)));
            }
            let d = &mut (*cur.output).data.dict;
            if !(*node).children.is_null() {
                let count = 1 + usize::from(!(*(*node).children).next.is_null());
                let mut children = helpers::arena_array(a, count);
                for _ in 0..count {
                    add(&mut children, NIL);
                }
                put(d, c"children", array(children));
                stack.push(Convert {
                    node: ptr::addr_of_mut!((*node).children),
                    output: children.items,
                });
            } else if !(*node).next.is_null() {
                stack.push(Convert {
                    node: ptr::addr_of_mut!((*node).next),
                    output: cur.output.add(1),
                });
            } else {
                stack.pop();
                put(
                    d,
                    c"type",
                    string(cstr(
                        *(&raw const east_node_type_tab)
                            .cast::<*const u8>()
                            .add(kind as usize),
                    )),
                );
                let mut start = helpers::arena_array(a, 2);
                add(&mut start, integer((*node).start.line as i64));
                add(&mut start, integer((*node).start.column as i64));
                put(d, c"start", array(start));
                put(d, c"len", integer((*node).length as i64));
                match kind {
                    26 | 27 => {
                        let s = (*node).data.string;
                        put(d, c"svalue", copied(a, s.value, s.size));
                        allocation::reovim_xfree(s.value.cast());
                    }
                    36 => {
                        let v = (*node).data.option;
                        put(d, c"scope", integer(v.scope as i64));
                        put(d, c"ident", copied(a, v.name, v.length));
                    }
                    11 | 12 => {
                        let v = (*node).data.variable;
                        if kind == 11 {
                            put(d, c"scope", integer(v.scope as i64));
                        }
                        put(d, c"ident", copied(a, v.identifier, v.length));
                    }
                    37 => {
                        let v = (*node).data.environment;
                        put(d, c"ident", copied(a, v.identifier, v.length));
                    }
                    4 => put(d, c"name", integer((*node).data.scalar as i64)),
                    21 => {
                        let v = (*node).data.comparison;
                        put(
                            d,
                            c"cmp_type",
                            string(cstr(
                                *(&raw const eltkn_cmp_type_tab)
                                    .cast::<*const u8>()
                                    .add(v.kind as usize),
                            )),
                        );
                        put(
                            d,
                            c"ccs_strategy",
                            string(cstr(
                                *(&raw const ccs_tab)
                                    .cast::<*const u8>()
                                    .add(v.case as usize),
                            )),
                        );
                        put(
                            d,
                            c"invert",
                            Object {
                                kind: 1,
                                data: ApiData {
                                    boolean: v.inverted,
                                },
                            },
                        );
                    }
                    25 => put(
                        d,
                        c"fvalue",
                        Object {
                            kind: 3,
                            data: ApiData {
                                floating: ptr::addr_of!((*node).data).cast::<f64>().read(),
                            },
                        },
                    ),
                    24 => put(
                        d,
                        c"ivalue",
                        integer((*node).data.number.min(i64::MAX as u64) as i64),
                    ),
                    38 => {
                        let n = (*node).data.scalar;
                        put(
                            d,
                            c"augmentation",
                            string(if n == 0 {
                                String {
                                    data: ptr::null_mut(),
                                    size: 0,
                                }
                            } else {
                                cstr(
                                    *(&raw const expr_asgn_type_tab)
                                        .cast::<*const u8>()
                                        .add(n as usize),
                                )
                            }),
                        );
                    }
                    _ => {}
                }
                assert!(d.size == d.capacity);
                allocation::reovim_xfree(node.cast());
                *cur.node = ptr::null_mut();
            }
        }
        put(&mut ret, c"ast", output);
        assert!(ret.size == ret.capacity);
        ast::reovim_viml_free_ast(tree);
        viml::reovim_viml_destroy(state.as_mut_ptr());
        ret
    }
}

// The api/vimscript.c host table now lives here; api/deprecated.c takes its address only.
use crate::runtime::reovim_do_source_str as source_text;
use crate::viml::expressions::retired::{
    ccs_tab, east_node_type_tab, eltkn_cmp_type_tab, expr_asgn_type_tab,
};

fn cursor_line() -> i32 {
    // SAFETY: `curwin` is a live window and `w_cursor` starts with `lnum: i32` on the main thread.
    unsafe {
        (*crate::value::window::host::current_win())
            .byte_add(crate::value::window::host::win_cursor())
            .cast::<i32>()
            .read()
    }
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
}
