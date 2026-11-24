//! Expression evaluation keeps C storage and services but owns parsing/control in Rust.
//! Calls and C-owned mutable state remain on Neovim's main thread.
use super::*;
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
pub(crate) mod retired;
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
#[repr(C)]
#[derive(Clone, Copy)]
pub struct EvalArg {
    flags: i32,
    getline: Option<unsafe extern "C" fn(i32, *mut c_void, i32, bool) -> *mut u8>,
    cookie: *mut c_void,
    tofree: *mut u8,
}
impl EvalArg {
    const fn parsing() -> Self {
        Self {
            flags: 0,
            getline: None,
            cookie: ptr::null_mut(),
            tofree: ptr::null_mut(),
        }
    }
}
#[repr(C)]
pub struct EvaluatorHost {
    pub(crate) window_owner: *const crate::value::window::WindowHost,
    continuation: *const parser::ContinuationHost,
    pub(crate) expression: *const ExpressionHost,
    compat_table: *mut HashTable,
    pub(crate) global_dict: *mut Dict,
    pub(crate) vim_dict: *mut Dict,
    script_id: *mut i32,
    script_count: *const i32,
    script_dict: unsafe extern "C" fn(i32) -> *mut Dict,
    resolve_context: unsafe extern "C" fn(),
    new_script: unsafe extern "C" fn(*mut i32),
    script_anonymous: i32,
    script_lua: i32,
    autoload: unsafe extern "C" fn(*const u8, usize, bool) -> bool,
    sandbox: *const i32,
    illvar: *const u8,
    fixed_var: *const u8,
    readonly_var: *const u8,
    sandbox_var: *const u8,
    search_direction: unsafe extern "C" fn(i32),
    no_hlsearch: *mut bool,
    redraw_some: unsafe extern "C" fn(),
    command_sourcing: unsafe extern "C" fn(*const c_void) -> bool,
    aborting: unsafe extern "C" fn() -> bool,
    ignorecase: *const i32,
    emsg_skip: *mut i32,
    textlock: *mut i32,
    invexpr: *const u8,
    trailing_arg: *const u8,
    index_funcref: *const u8,
    index_float: *const u8,
    index_special: *const u8,
    stray_curly: *const u8,
    expand_env: unsafe extern "C" fn(*const u8) -> *mut u8,
    emsg_off: *mut i32,
    evaluate_context: *mut EvalArg,
    list_end: *const u8,
    compare_string: unsafe extern "C" fn(bool, *const u8, *const u8) -> i32,
    cpoptions: *mut *mut u8,
    empty_option: *mut u8,
    pub(crate) gc: *const gc::GcHost,
    double_semicolon: *const u8,
    invarg: *const u8,
    pub(crate) callback_depth: *mut i32,
    max_callback_depth: *const i64,
    lua_callback: unsafe extern "C" fn(i32) -> bool,
    lua_table: unsafe extern "C" fn(*const Value) -> bool,
    lua_register_table: unsafe extern "C" fn(*const Value) -> *mut u8,
    empty_func: *const u8,
    command_recursive: *const u8,
    builtin: unsafe extern "C" fn(*const u8) -> *const Builtin,
    too_many_args: *const u8,
    too_few_args: *const u8,
    need_clear_eos: *mut bool,
    lua_exists: unsafe extern "C" fn(*const u8) -> bool,
    command_exists: unsafe extern "C" fn(*const u8) -> i32,
    autocmd_supported: unsafe extern "C" fn(*const u8) -> bool,
    autocmd_exists: unsafe extern "C" fn(*const u8) -> bool,
    lua_eval: unsafe extern "C" fn(*const u8, usize, *mut Value, *mut Value),
    unknown_func: *const u8,
    random: *mut RandomState,
    function_completion: unsafe extern "C" fn(*mut c_void, i32) -> *mut u8,
    command_lock: unsafe extern "C" fn(*const c_void) -> bool,
    item_lock: unsafe extern "C" fn(*mut Value, i32, bool, bool),
    lock_unlock: *const u8,
    option_tty: unsafe extern "C" fn(*const u8) -> bool,
    option_type: unsafe extern "C" fn(i32, i32) -> bool,
    option_func: unsafe extern "C" fn(i32) -> bool,
    unknown_option: *const u8,
    string_required: *const u8,
    current_buffer: *mut *mut c_void,
    current_window: *mut *mut c_void,
    current_tab: *mut *mut c_void,
    last_tab: *mut *mut c_void,
    first_window: *mut *mut c_void,
    value_buffer: unsafe extern "C" fn(*const Value, bool) -> *mut c_void,
    json_decode: unsafe extern "C" fn(*const u8, usize, *mut Value) -> i32,
    list_argument: *const u8,
    list_blob_argument: *const u8,
    parser_init: unsafe extern "C" fn(*mut MpackParser, u32),
    unpack_value: unsafe extern "C" fn(*mut *const u8, *mut usize, *mut Value) -> i32,
    parse_value: unsafe extern "C" fn(*mut MpackParser, *mut *const u8, *mut usize) -> i32,
    parser_error_free: unsafe extern "C" fn(*mut MpackParser),
    list_dict_blob: *const u8,
    invalid_argument_value: *const u8,
    invalid_buffer_name: *const u8,
    buffer_not_loaded: *const u8,
}
struct EvaluatorFrame<'a> {
    host: &'a EvaluatorHost,
    expression: ExpressionFrame<'a>,
}
impl std::ops::Deref for EvaluatorFrame<'_> {
    type Target = EvaluatorHost;
    fn deref(&self) -> &Self::Target {
        self.host
    }
}
impl EvaluatorFrame<'_> {
    #[inline]
    unsafe fn values(&self) -> &ValueHost {
        // SAFETY: both static host tables outlive the call.
        unsafe { values(&self.expression) }
    }
}
macro_rules! evaluation {
    ($name:ident, $export:ident, ($host:ident: *const EvaluatorHost $(, $arg:ident: $ty:ty)*) -> $ret:ty, $body:block) => {
        #[allow(clippy::too_many_arguments, non_snake_case)]
        unsafe fn $name($host: &EvaluatorFrame<'_>, $($arg: $ty),*) -> $ret $body
        /// # Safety
        /// Borrowed tables and arguments satisfy the original C function contract.
        #[allow(non_snake_case)]
        #[unsafe(no_mangle)]
        pub unsafe extern "C" fn $export($host: *const EvaluatorHost, $($arg: $ty),*) -> $ret {
            // SAFETY: tables are immutable and disjoint from all mutable argument values.
            unsafe {
                let frame = EvaluatorFrame {
                    host: &*$host,
                    expression: ExpressionFrame {
                        host: &*(*$host).expression,
                        variables: [std::cell::Cell::new(ptr::null_mut()), std::cell::Cell::new(ptr::null_mut())],
                    },
                };
                $name(&frame, $($arg),*)
            }
        }
    };
}
#[inline]
unsafe fn whitespace(mut p: *mut u8) -> *mut u8 {
    // SAFETY: terminated command buffer; skipwhite recognizes ASCII space/tab only.
    unsafe {
        while matches!(*p, b' ' | b'\t') {
            p = p.add(1);
        }
    }
    p
}
#[inline]
unsafe fn digits(mut p: *mut u8) -> *mut u8 {
    // SAFETY: terminated source buffer.
    unsafe {
        while (*p).is_ascii_digit() {
            p = p.add(1);
        }
    }
    p
}
#[inline]
unsafe fn evaluating(arg: *const EvalArg) -> bool {
    // SAFETY: nullable borrowed evaluation context.
    unsafe { !arg.is_null() && (*arg).flags & 1 != 0 }
}
evaluation!(fill_evalarg_from_eap, reovim_fill_evalarg_from_eap, (e: *const EvaluatorHost, arg: *mut EvalArg, command: *mut c_void, skip: bool) -> (), {
    // SAFETY: initialize the full context before borrowing optional command fields.
    unsafe {
        ptr::write(
            arg,
            EvalArg {
                flags: i32::from(!skip),
                ..EvalArg::parsing()
            },
        );
        if !command.is_null() && (e.command_sourcing)(command) {
            e.command_fill(command, arg);
        }
    }
});
evaluation!(clear_evalarg, reovim_clear_evalarg, (e: *const EvaluatorHost, arg: *mut EvalArg, command: *mut c_void) -> (), {
    // SAFETY: transfer or release the owned source line exactly once.
    unsafe {
        if arg.is_null() {
            return;
        }
        let line = (*arg).tofree;
        if !line.is_null() {
            if command.is_null() {
                (e.values().free)(line.cast());
            } else {
                e.command_restore(command, line);
            }
            (*arg).tofree = ptr::null_mut();
        }
    }
});
evaluation!(eval0, reovim_eval0, (e: *const EvaluatorHost, arg: *mut u8, ret: *mut Value, command: *mut c_void, context: *mut EvalArg) -> i32, {
    // SAFETY: recursive kernels advance the borrowed source; errors retain original command boundaries.
    unsafe {
        let before = *e.expression.did_emsg;
        let called = *e.expression.called_emsg;
        let mut p = whitespace(arg);
        let result = eval1(e, &mut p, ret, context);
        let trailing = result != 0 && !e.ends_command(i32::from(*p));
        if result == 0 || trailing {
            if result != 0 {
                clear_value(e.values(), ret);
            }
            if !(e.aborting)()
                && *e.expression.did_emsg == before
                && *e.expression.called_emsg == called
            {
                (e.values().string_error)(
                    if trailing { e.trailing_arg } else { e.invexpr },
                    if trailing { p } else { arg },
                );
            }
            if !command.is_null() && !p.is_null() {
                let next = e.next_command(p);
                if !next.is_null() && *next != b'|' {
                    e.command_next(command, next);
                }
            }
            return 0;
        }
        if !command.is_null() {
            e.command_next(command, e.next_command(p));
        }
        result
    }
});
evaluation!(may_call_simple_func, reovim_may_call_simple_func, (e: *const EvaluatorHost, arg: *const u8, ret: *mut Value) -> i32, {
    // SAFETY: only the first empty-argument suffix is considered, as in strstr("()").
    unsafe {
        let bytes = std::ffi::CStr::from_ptr(arg.cast()).to_bytes();
        let Some(offset) = bytes.windows(2).position(|s| s == b"()") else {
            return 2;
        };
        let parens = arg.add(offset);
        if *whitespace(parens.add(2).cast_mut()) != 0 {
            return 2;
        }
        if bytes.starts_with(b"v:lua.") {
            let p = arg.add(6);
            if p != parens && parser::skip_luafunc_name(e, p) == parens {
                return e.simple_lua(p, parens.offset_from(p) as usize, ret);
            }
        } else {
            let p = if bytes.starts_with(b"<SNR>") {
                digits(arg.add(5).cast_mut()).cast_const()
            } else {
                arg
            };
            if to_name_end(&e.expression, p, true) == parens {
                return e.simple_func(arg, offset, ret);
            }
        }
        2
    }
});
evaluation!(eval0_simple_funccal, reovim_eval0_simple_funccal, (e: *const EvaluatorHost, arg: *mut u8, ret: *mut Value, command: *mut c_void, context: *mut EvalArg) -> i32, {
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
evaluation!(eval1, reovim_eval1, (e: *const EvaluatorHost, arg: *mut *mut u8, ret: *mut Value, context: *mut EvalArg) -> i32, {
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
                value_bool(e.values(), ret)
            } else {
                value_number(e.values(), ret, &mut error) != 0
            };
            if error || !falsy || !result {
                clear_value(e.values(), ret);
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
        let mut second = core::mem::MaybeUninit::<Value>::uninit();
        if eval1(e, arg, second.as_mut_ptr(), used) == 0 {
            (*used).flags = flags;
            return 0;
        }
        if !falsy || !result {
            ptr::copy_nonoverlapping(second.as_ptr(), ret, 1);
        }
        if !falsy {
            if **arg != b':' {
                (e.values().message)(c"E109: Missing ':' after '?'".as_ptr().cast());
                if evaluate && result {
                    clear_value(e.values(), ret);
                }
                (*used).flags = flags;
                return 0;
            }
            *arg = whitespace((*arg).add(1));
            (*used).flags = if !result { flags } else { flags & !1 };
            if eval1(e, arg, second.as_mut_ptr(), used) == 0 {
                if evaluate && result {
                    clear_value(e.values(), ret);
                }
                (*used).flags = flags;
                return 0;
            }
            if evaluate && !result {
                ptr::copy_nonoverlapping(second.as_ptr(), ret, 1);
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
    e: &EvaluatorFrame<'_>,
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
            let n = value_number(e.values(), ret, &mut error);
            result = n != 0;
            clear_value(e.values(), ret);
            if error {
                return 0;
            }
        }
        while *p == op && *p.add(1) == op {
            *arg = whitespace((*arg).add(2));
            (*used).flags = if result == AND { flags } else { flags & !1 };
            let mut second = core::mem::MaybeUninit::<Value>::uninit();
            // Preserve the original failure exit: flags are restored on success only.
            if parse(e, arg, second.as_mut_ptr(), used) == 0 {
                return 0;
            }
            if evaluate && result == AND {
                let mut error = false;
                result = value_number(e.values(), second.as_ptr(), &mut error) != 0;
                clear_value(e.values(), second.as_mut_ptr());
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
evaluation!(eval2, reovim_eval2, (e: *const EvaluatorHost, arg: *mut *mut u8, ret: *mut Value, context: *mut EvalArg) -> i32, {
    // SAFETY: shared traversal specializes OR once before entering its loop.
    unsafe { eval_logical::<false>(e, arg, ret, context) }
});
evaluation!(eval3, reovim_eval3, (e: *const EvaluatorHost, arg: *mut *mut u8, ret: *mut Value, context: *mut EvalArg) -> i32, {
    // SAFETY: shared traversal specializes AND once before entering its loop.
    unsafe { eval_logical::<true>(e, arg, ret, context) }
});
evaluation!(eval4, reovim_eval4, (e: *const EvaluatorHost, arg: *mut *mut u8, ret: *mut Value, context: *mut EvalArg) -> i32, {
    // SAFETY: operator suffixes preserve locale-aware name boundaries and case options.
    unsafe {
        if eval5(e, arg, ret, context) == 0 {
            return 0;
        }
        let p = *arg;
        let mut len = 2usize;
        let kind = match *p {
            b'=' => match *p.add(1) {
                b'=' => 1,
                b'~' => 7,
                _ => 0,
            },
            b'!' => match *p.add(1) {
                b'=' => 2,
                b'~' => 8,
                _ => 0,
            },
            b'>' => {
                if *p.add(1) == b'=' {
                    4
                } else {
                    len = 1;
                    3
                }
            }
            b'<' => {
                if *p.add(1) == b'=' {
                    6
                } else {
                    len = 1;
                    5
                }
            }
            b'i' => {
                if *p.add(1) != b's' {
                    0
                } else {
                    if *p.add(2) == b'n' && *p.add(3) == b'o' && *p.add(4) == b't' {
                        len = 5;
                    }
                    if e.isalnum(i32::from(*p.add(len))) == 0 && *p.add(len) != b'_' {
                        if len == 2 { 9 } else { 10 }
                    } else {
                        0
                    }
                }
            }
            _ => 0,
        };
        if kind == 0 {
            return 1;
        }
        let ic = match *p.add(len) {
            b'?' => {
                len += 1;
                true
            }
            b'#' => {
                len += 1;
                false
            }
            _ => *e.ignorecase != 0,
        };
        *arg = whitespace(p.add(len));
        let mut second = core::mem::MaybeUninit::<Value>::uninit();
        if eval5(e, arg, second.as_mut_ptr(), context) == 0 {
            clear_value(e.values(), ret);
            return 0;
        }
        if evaluating(context) {
            let result = typval_compare(e, ret, second.as_mut_ptr(), kind, ic);
            clear_value(e.values(), second.as_mut_ptr());
            return result;
        }
        1
    }
});
evaluation!(eval5, reovim_eval5, (e: *const EvaluatorHost, arg: *mut *mut u8, ret: *mut Value, context: *mut EvalArg) -> i32, {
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
            let evaluate = evaluating(context);
            if (op != b'+' || !matches!((*ret).kind, LIST | BLOB))
                && (op == b'.' || (*ret).kind != FLOAT)
                && evaluate
                && (if op == b'.' {
                    !tv_check_str(&e.expression, ret)
                } else {
                    !tv_check_num(&e.expression, ret)
                })
            {
                clear_value(e.values(), ret);
                return 0;
            }
            *arg = whitespace((*arg).add(if op == b'.' && *(*arg).add(1) == b'.' {
                2
            } else {
                1
            }));
            let mut second = core::mem::MaybeUninit::<Value>::uninit();
            if eval6(e, arg, second.as_mut_ptr(), context, op == b'.') == 0 {
                clear_value(e.values(), ret);
                return 0;
            }
            if evaluate {
                let rhs = second.as_mut_ptr();
                let result = if op == b'.' {
                    eval_concat_str(&e.expression, ret, rhs)
                } else if op == b'+' && (*ret).kind == BLOB && (*rhs).kind == BLOB {
                    eval_addblob(&e.expression, ret, rhs);
                    1
                } else if op == b'+' && (*ret).kind == LIST && (*rhs).kind == LIST {
                    eval_addlist(&e.expression, ret, rhs)
                } else {
                    eval_addsub_number(e, ret, rhs, i32::from(op))
                };
                if result == 0 {
                    return 0;
                }
                clear_value(e.values(), rhs);
            }
        }
        1
    }
});
evaluation!(eval6, reovim_eval6, (e: *const EvaluatorHost, arg: *mut *mut u8, ret: *mut Value, context: *mut EvalArg, want_string: bool) -> i32, {
    // SAFETY: recursive syntax and arithmetic share the same borrowed Rust frame.
    unsafe {
        if parser::eval7(e, arg, ret, context, want_string) == 0 {
            return 0;
        }
        while matches!(**arg, b'*' | b'/' | b'%') {
            let op = **arg;
            let evaluate = evaluating(context);
            *arg = whitespace((*arg).add(1));
            let mut second = core::mem::MaybeUninit::<Value>::uninit();
            if parser::eval7(e, arg, second.as_mut_ptr(), context, false) == 0 {
                return 0;
            }
            if evaluate && eval_multdiv_number(e, ret, second.as_mut_ptr(), i32::from(op)) == 0 {
                return 0;
            }
        }
        1
    }
});
evaluation!(eval_addsub_number, reovim_eval_addsub_number, (e: *const EvaluatorHost, a: *mut Value, b: *mut Value, op: i32) -> i32, {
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
            na = value_number(e.values(), a, &mut error);
            if error {
                clear_value(e.values(), a);
                clear_value(e.values(), b);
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
            nb = value_number(e.values(), b, &mut error);
            if error {
                clear_value(e.values(), a);
                clear_value(e.values(), b);
                return 0;
            }
            if (*a).kind == FLOAT {
                fb = nb as f64;
            }
        }
        clear_value(e.values(), a);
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
evaluation!(eval_multdiv_number, reovim_eval_multdiv_number, (e: *const EvaluatorHost, a: *mut Value, b: *mut Value, op: i32) -> i32, {
    // SAFETY: cleanup and float-error order match C, including explicit signed division sentinels.
    unsafe {
        let mut error = false;
        let mut floating = (*a).kind == FLOAT;
        let mut fa = if floating { (*a).data.float } else { 0.0 };
        let na = if floating {
            0
        } else {
            value_number(e.values(), a, &mut error)
        };
        clear_value(e.values(), a);
        if error {
            clear_value(e.values(), b);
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
            nb = value_number(e.values(), b, &mut error);
            clear_value(e.values(), b);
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
                    (e.values().message)(c"E804: Cannot use '%' with Float".as_ptr().cast());
                    return 0;
                }
            };
            (*a).kind = FLOAT;
            (*a).data.float = fa;
        } else {
            (*a).kind = NUMBER;
            (*a).data.number = match op {
                42 => na.wrapping_mul(nb),
                47 => num_divide(&e.expression, na, nb),
                _ => num_modulus(&e.expression, na, nb),
            };
        }
        1
    }
});
evaluation!(eval7_leader, reovim_eval7_leader, (e: *const EvaluatorHost, ret: *mut Value, numeric_only: bool, start: *const u8, end: *mut *const u8) -> i32, {
    // SAFETY: reverse traversal stops within the original source span, preserving float-to-bool behavior.
    unsafe {
        let mut p = *end;
        let mut error = false;
        let mut n = 0;
        let mut f = 0.0;
        if (*ret).kind == FLOAT {
            f = (*ret).data.float;
        } else {
            n = value_number(e.values(), ret, &mut error);
        }
        if error {
            clear_value(e.values(), ret);
            *end = p;
            return 0;
        }
        while p > start {
            p = p.sub(1);
            if *p == b'!' {
                if numeric_only {
                    p = p.add(1);
                    break;
                }
                if (*ret).kind == FLOAT {
                    (*ret).kind = BOOL;
                    n = i64::from(f == 0.0);
                } else {
                    n = i64::from(n == 0);
                }
            } else if *p == b'-' {
                if (*ret).kind == FLOAT {
                    f = -f;
                } else {
                    n = n.wrapping_neg();
                }
            }
        }
        if (*ret).kind == FLOAT {
            clear_value(e.values(), ret);
            (*ret).data.float = f;
        } else {
            clear_value(e.values(), ret);
            (*ret).kind = NUMBER;
            (*ret).data.number = n;
        }
        *end = p;
        1
    }
});
evaluation!(check_can_index, reovim_check_can_index, (e: *const EvaluatorHost, ret: *mut Value, evaluate: bool, verbose: bool) -> i32, {
    // SAFETY: only initialized type metadata is needed for validation.
    unsafe {
        let message = match (*ret).kind {
            FUNC | PARTIAL => e.index_funcref,
            FLOAT => e.index_float,
            BOOL | SPECIAL => e.index_special,
            UNKNOWN => {
                if !evaluate {
                    return 1;
                }
                (e.values().message)(e.index_special);
                return 0;
            }
            _ => return 1,
        };
        if verbose {
            (e.values().message)(message);
        }
        0
    }
});
evaluation!(eval_env_var, reovim_eval_env_var, (e: *const EvaluatorHost, arg: *mut *mut u8, ret: *mut Value, evaluate: i32) -> i32, {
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
            let mut string = e.getenv(name);
            if string.is_null() || *string == 0 {
                (e.values().free)(string.cast());
                string = (e.expand_env)(name.sub(1));
                if !string.is_null() && *string == b'$' {
                    (e.values().free)(string.cast());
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
evaluation!(eval_number, reovim_eval_number, (e: *const EvaluatorHost, arg: *mut *mut u8, ret: *mut Value, evaluate: bool, want_string: bool) -> i32, {
    // SAFETY: strict float grammar and blob hex pairs preserve failure/advance semantics.
    unsafe {
        // Float lookahead is unused when concatenation requires an integer.
        let mut p = if want_string { *arg } else { digits((*arg).add(1)) };
        let mut floating = false;
        if !want_string && *p == b'.' && (*p.add(1)).is_ascii_digit() {
            floating = true;
            p = digits(p.add(2));
            if matches!(*p, b'e' | b'E') {
                p = p.add(1);
                if matches!(*p, b'+' | b'-') {
                    p = p.add(1);
                }
                if !(*p).is_ascii_digit() {
                    floating = false;
                } else {
                    p = digits(p.add(1));
                }
            }
            if (*p).is_ascii_alphabetic() || *p == b'.' {
                floating = false;
            }
        }
        if floating {
            let mut f = 0.0;
            *arg = (*arg).add(string2float(&e.expression, *arg, &mut f));
            if evaluate {
                (*ret).kind = FLOAT;
                (*ret).data.float = f;
            }
        } else if **arg == b'0' && matches!(*(*arg).add(1), b'z' | b'Z') {
            let blob = if evaluate {
                blob_alloc(e.values())
            } else {
                ptr::null_mut()
            };
            p = (*arg).add(2);
            while (*p).is_ascii_hexdigit() {
                if !(*p.add(1)).is_ascii_hexdigit() {
                    if !blob.is_null() {
                        (e.values().message)(
                            c"E973: Blob literal should have an even number of hex characters"
                                .as_ptr()
                                .cast(),
                        );
                        garray::reovim_ga_clear(e.values().array, ptr::addr_of_mut!((*blob).array));
                        (e.values().free)(blob.cast());
                    }
                    return 0;
                }
                if !blob.is_null() {
                    let hex = |c: u8| {
                        if c.is_ascii_digit() {
                            c - b'0'
                        } else {
                            (c | 32) - b'a' + 10
                        }
                    };
                    garray::reovim_ga_append(
                        e.values().array,
                        ptr::addr_of_mut!((*blob).array),
                        (hex(*p) << 4) + hex(*p.add(1)),
                    );
                }
                if *p.add(2) == b'.' && (*p.add(3)).is_ascii_hexdigit() {
                    p = p.add(1);
                }
                p = p.add(2);
            }
            if !blob.is_null() {
                blob_set_ret(ret, blob);
            }
            *arg = p;
        } else if (**arg).is_ascii_digit()
            && !(*(*arg).add(1)).is_ascii_alphanumeric()
            && *(*arg).add(1) != b'\''
        {
            // No prefix, separator or overflow is possible for a single decimal digit.
            if evaluate {
                (*ret).kind = NUMBER;
                (*ret).data.number = i64::from(**arg - b'0');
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
                    (e.values().string_error)(e.invexpr, *arg);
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
evaluation!(skip_expr, reovim_skip_expr, (e: *const EvaluatorHost, arg: *mut *mut u8, context: *mut EvalArg) -> i32, {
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
        let mut ret = core::mem::MaybeUninit::<Value>::uninit();
        let result = eval1(e, arg, ret.as_mut_ptr(), ptr::null_mut());
        if !context.is_null() {
            (*context).flags = flags;
        }
        result
    }
});
evaluation!(typval2string, reovim_typval2string, (e: *const EvaluatorHost, tv: *mut Value, join: bool) -> *mut u8, {
    // SAFETY: returned storage is owned; list joining includes the original final newline.
    unsafe {
        if join && (*tv).kind == LIST {
            let mut ga = core::mem::MaybeUninit::<GArray>::uninit();
            garray::reovim_ga_init(e.values().array, ga.as_mut_ptr(), 1, 80);
            let mut ga = ga.assume_init();
            let list = (*tv).data.list;
            if !list.is_null() {
                tv_list_join(&e.expression, &mut ga, list, c"\n".as_ptr().cast());
                if list_len(list) > 0 {
                    garray::reovim_ga_append(e.values().array, &mut ga, b'\n');
                }
            }
            garray::reovim_ga_append(e.values().array, &mut ga, 0);
            ga.data
        } else if matches!((*tv).kind, LIST | DICT) {
            e.encode_string(tv, ptr::null_mut())
        } else {
            let mut buf = [0u8; 65];
            let s = value_string(e.values(), tv, buf.as_mut_ptr());
            duplicate(
                e.values(),
                if s.is_null() { e.values().empty } else { s },
                garray::string_len(if s.is_null() { e.values().empty } else { s }),
            )
        }
    }
});
#[repr(C)]
pub struct FuncExec {
    argv_func: Option<unsafe extern "C" fn(i32, *mut Value, i32, *mut c_void) -> i32>,
    pub(crate) firstline: i32,
    pub(crate) lastline: i32,
    doesrange: *mut bool,
    evaluate: bool,
    pub(crate) partial: *mut Partial,
    pub(crate) selfdict: *mut Dict,
    basetv: *mut Value,
    found_var: bool,
}
impl FuncExec {
    pub(crate) const fn evaluated() -> Self {
        Self {
            argv_func: None,
            firstline: 0,
            lastline: 0,
            doesrange: ptr::null_mut(),
            evaluate: true,
            partial: ptr::null_mut(),
            selfdict: ptr::null_mut(),
            basetv: ptr::null_mut(),
            found_var: false,
        }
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
evaluation!(eval1_emsg, reovim_eval1_emsg, (e: *const EvaluatorHost, arg: *mut *mut u8, ret: *mut Value, command: *mut c_void) -> i32, {
    // SAFETY: context owns temporary source lines; diagnostics are emitted only when none were raised.
    unsafe {
        let start = *arg;
        let before = *e.expression.did_emsg;
        let called = *e.expression.called_emsg;
        let mut context = EvalArg::parsing();
        fill_evalarg_from_eap(
            e,
            &mut context,
            command,
            !command.is_null() && e.command_skip(command),
        );
        let result = eval1(e, arg, ret, &mut context);
        if result == 0
            && !(e.aborting)()
            && *e.expression.did_emsg == before
            && *e.expression.called_emsg == called
        {
            (e.values().string_error)(e.invexpr, start);
        }
        clear_evalarg(e, &mut context, command);
        result
    }
});
evaluation!(eval_lit_string, reovim_eval_lit_string, (e: *const EvaluatorHost, arg: *mut *mut u8, ret: *mut Value, evaluate: bool, interpolate: bool) -> i32, {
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
                        (e.values().string_error)(e.stray_curly, *arg);
                        return 0;
                    }
                    reduce += 1;
                }
            }
            p = p.add(cluster(&e.expression, p));
        }
        if *p != b'\'' && !(interpolate && *p == b'{') {
            (e.values().string_error)(c"E115: Missing quote: %s".as_ptr().cast(), *arg);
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
evaluation!(eval_list, reovim_eval_list, (e: *const EvaluatorHost, arg: *mut *mut u8, ret: *mut Value, context: *mut EvalArg) -> i32, {
    // SAFETY: unlinked parsed values transfer ownership only after success; failures release the partial list.
    unsafe {
        let evaluate = evaluating(context);
        let list = if evaluate {
            list_alloc(e.values(), -2)
        } else {
            ptr::null_mut()
        };
        *arg = whitespace((*arg).add(1));
        let mut failed = false;
        while **arg != b']' && **arg != 0 {
            let mut tv = core::mem::MaybeUninit::<Value>::uninit();
            if eval1(e, arg, tv.as_mut_ptr(), context) == 0 {
                failed = true;
                break;
            }
            if evaluate {
                (*tv.as_mut_ptr()).lock = 0;
                list_append_owned(e.values(), list, tv.assume_init());
            }
            let comma = **arg == b',';
            if comma {
                *arg = whitespace((*arg).add(1));
            }
            if **arg == b']' {
                break;
            }
            if !comma {
                (e.values().string_error)(c"E696: Missing comma in List: %s".as_ptr().cast(), *arg);
                failed = true;
                break;
            }
        }
        if !failed && **arg != b']' {
            (e.values().string_error)(e.list_end, *arg);
            failed = true;
        }
        if failed {
            if evaluate {
                list_free(e.values(), list);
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
evaluation!(eval_dict, reovim_eval_dict, (e: *const EvaluatorHost, arg: *mut *mut u8, ret: *mut Value, context: *mut EvalArg, literal: bool) -> i32, {
    // SAFETY: probe curly expressions without evaluation, then move parsed values into C-owned hash items.
    unsafe {
        let evaluate = evaluating(context);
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
            dict_alloc(e.values())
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
                (e.values().string_error)(
                    c"E720: Missing colon in Dictionary: %s".as_ptr().cast(),
                    *arg,
                );
                clear_value(e.values(), &mut keytv);
                failed = true;
                break;
            }
            let mut buf = [0u8; 65];
            let key = if evaluate {
                value_string(e.values(), &keytv, buf.as_mut_ptr())
            } else {
                ptr::null()
            };
            if evaluate && key.is_null() {
                clear_value(e.values(), &mut keytv);
                failed = true;
                break;
            }
            *arg = whitespace((*arg).add(1));
            if eval1(e, arg, &mut tv, context) == 0 {
                clear_value(e.values(), &mut keytv);
                failed = true;
                break;
            }
            if evaluate {
                if !dict_find(e.values(), dict, key, -1).is_null() {
                    (e.values().string_error)(
                        c"E721: Duplicate key in Dictionary: \"%s\"".as_ptr().cast(),
                        key,
                    );
                    clear_value(e.values(), &mut keytv);
                    clear_value(e.values(), &mut tv);
                    failed = true;
                    break;
                }
                let item = dict_item_alloc(e.values(), key, garray::string_len(key));
                ptr::copy_nonoverlapping(&tv, ptr::addr_of_mut!((*item).value), 1);
                (*item).value.lock = 0;
                if dict_add(e.values(), dict, item) == 0 {
                    dict_item_free(e.values(), item);
                }
            }
            clear_value(e.values(), &mut keytv);
            let comma = **arg == b',';
            if comma {
                *arg = whitespace((*arg).add(1));
            }
            if **arg == b'}' {
                break;
            }
            if !comma {
                (e.values().string_error)(
                    c"E722: Missing comma in Dictionary: %s".as_ptr().cast(),
                    *arg,
                );
                failed = true;
                break;
            }
        }
        if !failed && **arg != b'}' {
            (e.values().string_error)(
                c"E723: Missing end of Dictionary '}': %s".as_ptr().cast(),
                *arg,
            );
            failed = true;
        }
        if failed {
            if !dict.is_null() {
                dict_free(e.values(), dict);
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
evaluation!(eval_interp_string, reovim_eval_interp_string, (e: *const EvaluatorHost, arg: *mut *mut u8, ret: *mut Value, evaluate: bool) -> i32, {
    // SAFETY: segments own strings until appended; preserve C's final OK even after a segment diagnostic.
    unsafe {
        let mut ga = core::mem::MaybeUninit::<GArray>::uninit();
        garray::reovim_ga_init(e.values().array, ga.as_mut_ptr(), 1, 80);
        let mut ga = ga.assume_init();
        *arg = (*arg).add(1);
        let quote = **arg;
        *arg = (*arg).add(1);
        let mut result;
        loop {
            let mut tv = core::mem::MaybeUninit::<Value>::uninit();
            result = if quote == b'"' {
                parser::eval_string(e, arg, tv.as_mut_ptr(), evaluate, true)
            } else {
                eval_lit_string(e, arg, tv.as_mut_ptr(), evaluate, true)
            };
            if result == 0 {
                break;
            }
            if evaluate {
                let s = (*tv.as_ptr()).data.string;
                garray::concat(e.values().array, &mut ga, s, garray::string_len(s));
                clear_value(e.values(), tv.as_mut_ptr());
            }
            if **arg != b'{' {
                *arg = (*arg).add(1);
                break;
            }
            let next = e.interp_expr(*arg, &mut ga, evaluate);
            if next.is_null() {
                result = 0;
                break;
            }
            *arg = next;
        }
        (*ret).kind = STRING;
        if result != 0 && evaluate {
            garray::reovim_ga_append(e.values().array, &mut ga, 0);
        }
        (*ret).data.string = ga.data;
        1
    }
});
evaluation!(eval_expr_partial, reovim_eval_expr_partial, (e: *const EvaluatorHost, expr: *const Value, argv: *mut Value, argc: i32, ret: *mut Value) -> i32, {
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
        i32::from(e.call_func(name, -1, ret, argc, argv, &mut call) != 0)
    }
});
evaluation!(eval_expr_func, reovim_eval_expr_func, (e: *const EvaluatorHost, expr: *const Value, argv: *mut Value, argc: i32, ret: *mut Value) -> i32, {
    // SAFETY: union selection and checked string conversion precede function dispatch.
    unsafe {
        let mut buf = [0u8; 65];
        let name = if (*expr).kind == FUNC {
            (*expr).data.string
        } else {
            value_string(e.values(), expr, buf.as_mut_ptr()).cast_mut()
        };
        if name.is_null() || *name == 0 {
            return 0;
        }
        let mut call = FuncExec::evaluated();
        i32::from(e.call_func(name, -1, ret, argc, argv, &mut call) != 0)
    }
});
evaluation!(eval_expr_string, reovim_eval_expr_string, (e: *const EvaluatorHost, expr: *const Value, ret: *mut Value) -> i32, {
    // SAFETY: string storage stays live through parsing and trailing-character checks.
    unsafe {
        let mut buf = [0u8; 65];
        let s = value_string(e.values(), expr, buf.as_mut_ptr());
        if s.is_null() {
            return 0;
        }
        let mut p = whitespace(s.cast_mut());
        if eval1_emsg(e, &mut p, ret, ptr::null_mut()) == 0 {
            return 0;
        }
        if *whitespace(p) != 0 {
            clear_value(e.values(), ret);
            (e.values().string_error)(e.invexpr, p);
            return 0;
        }
        1
    }
});
evaluation!(eval_expr_typval, reovim_eval_expr_typval, (e: *const EvaluatorHost, expr: *const Value, want_func: bool, argv: *mut Value, argc: i32, ret: *mut Value) -> i32, {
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
evaluation!(eval_expr_valid_arg, reovim_eval_expr_valid_arg, (_e: *const EvaluatorHost, tv: *const Value) -> bool, {
    // SAFETY: only a string's active member is examined for empty expressions.
    unsafe {
        (*tv).kind != UNKNOWN
            && ((*tv).kind != STRING || (!(*tv).data.string.is_null() && *(*tv).data.string != 0))
    }
});
evaluation!(eval_expr_to_bool, reovim_eval_expr_to_bool, (e: *const EvaluatorHost, expr: *const Value, error: *mut bool) -> bool, {
    // SAFETY: result ownership is released after checked number conversion.
    unsafe {
        let mut argv = core::mem::MaybeUninit::<Value>::uninit();
        let mut ret = core::mem::MaybeUninit::<Value>::uninit();
        if eval_expr_typval(e, expr, false, argv.as_mut_ptr(), 0, ret.as_mut_ptr()) == 0 {
            *error = true;
            return false;
        }
        let result = value_number(e.values(), ret.as_ptr(), error) != 0;
        clear_value(e.values(), ret.as_mut_ptr());
        result
    }
});
evaluation!(eval_to_number, reovim_eval_to_number, (e: *const EvaluatorHost, expr: *mut u8, simple: bool) -> i64, {
    // SAFETY: suppression counter covers both fast dispatch and parsing and is balanced on return.
    unsafe {
        let mut ret = core::mem::MaybeUninit::<Value>::uninit();
        let mut p = whitespace(expr);
        *e.emsg_off += 1;
        let mut result = if simple {
            may_call_simple_func(e, expr, ret.as_mut_ptr())
        } else {
            2
        };
        if result == 2 {
            result = eval1(e, &mut p, ret.as_mut_ptr(), e.evaluate_context);
        }
        let number = if result == 0 {
            -1
        } else {
            let n = value_number(e.values(), ret.as_ptr(), ptr::null_mut());
            clear_value(e.values(), ret.as_mut_ptr());
            n
        };
        *e.emsg_off -= 1;
        number
    }
});
evaluation!(eval_to_bool, reovim_eval_to_bool, (e: *const EvaluatorHost, arg: *mut u8, error: *mut bool, command: *mut c_void, skip: bool, simple: bool) -> bool, {
    // SAFETY: skip suppresses evaluation while retaining syntax diagnostics and next-command handling.
    unsafe {
        let mut ret = core::mem::MaybeUninit::<Value>::uninit();
        let mut context = EvalArg::parsing();
        fill_evalarg_from_eap(e, &mut context, command, skip);
        if skip {
            *e.emsg_skip += 1;
        }
        let result = if simple {
            eval0_simple_funccal(e, arg, ret.as_mut_ptr(), command, &mut context)
        } else {
            eval0(e, arg, ret.as_mut_ptr(), command, &mut context)
        };
        let mut boolean = false;
        *error = result == 0;
        if result != 0 && !skip {
            boolean = value_number(e.values(), ret.as_ptr(), error) != 0;
            clear_value(e.values(), ret.as_mut_ptr());
        }
        if skip {
            *e.emsg_skip -= 1;
        }
        clear_evalarg(e, &mut context, command);
        boolean
    }
});
evaluation!(eval_to_string_eap, reovim_eval_to_string_eap, (e: *const EvaluatorHost, arg: *mut u8, join: bool, command: *mut c_void, simple: bool) -> *mut u8, {
    // SAFETY: evaluation context owns only its source line; returned string retains separate ownership.
    unsafe {
        let mut ret = core::mem::MaybeUninit::<Value>::uninit();
        let mut context = EvalArg::parsing();
        fill_evalarg_from_eap(
            e,
            &mut context,
            command,
            !command.is_null() && e.command_skip(command),
        );
        let result = if simple {
            eval0_simple_funccal(e, arg, ret.as_mut_ptr(), ptr::null_mut(), &mut context)
        } else {
            eval0(e, arg, ret.as_mut_ptr(), ptr::null_mut(), &mut context)
        };
        let string = if result == 0 {
            ptr::null_mut()
        } else {
            let s = typval2string(e, ret.as_mut_ptr(), join);
            clear_value(e.values(), ret.as_mut_ptr());
            s
        };
        clear_evalarg(e, &mut context, ptr::null_mut());
        string
    }
});
evaluation!(eval_to_string_skip, reovim_eval_to_string_skip, (e: *const EvaluatorHost, arg: *mut u8, command: *mut c_void, skip: bool) -> *mut u8, {
    // SAFETY: suppressed parse never reads an unevaluated value; live values are duplicated before release.
    unsafe {
        let mut ret = core::mem::MaybeUninit::<Value>::uninit();
        let mut context = EvalArg::parsing();
        fill_evalarg_from_eap(e, &mut context, command, skip);
        if skip {
            *e.emsg_skip += 1;
        }
        let result = eval0(e, arg, ret.as_mut_ptr(), command, &mut context);
        let string = if result == 0 || skip {
            ptr::null_mut()
        } else {
            let mut buf = [0u8; 65];
            let p = value_string(e.values(), ret.as_ptr(), buf.as_mut_ptr());
            let p = if p.is_null() { e.values().empty } else { p };
            let s = duplicate(e.values(), p, garray::string_len(p));
            clear_value(e.values(), ret.as_mut_ptr());
            s
        };
        if skip {
            *e.emsg_skip -= 1;
        }
        clear_evalarg(e, &mut context, command);
        string
    }
});
evaluation!(partial_name, reovim_partial_name, (e: *const EvaluatorHost, partial: *mut Partial) -> *mut u8, {
    // SAFETY: partial and function storage remain alive for the borrowed name.
    unsafe {
        if !partial.is_null() {
            if !(*partial).name.is_null() {
                return (*partial).name;
            }
            if !(*partial).func.is_null() {
                return e.function_name((*partial).func);
            }
        }
        e.values().empty.cast_mut()
    }
});
evaluation!(partial_free, reovim_partial_free, (e: *const EvaluatorHost, partial: *mut Partial) -> (), {
    // SAFETY: owned argument array, dictionary and function references are released before the partial.
    unsafe {
        for i in 0..(*partial).argc {
            clear_value(e.values(), (*partial).argv.add(i as usize));
        }
        (e.values().free)((*partial).argv.cast());
        dict_unref(e.values(), (*partial).dict);
        if !(*partial).name.is_null() {
            (e.values().func_unref)((*partial).name);
            (e.values().free)((*partial).name.cast());
        } else {
            e.function_unref((*partial).func);
        }
        (e.values().free)(partial.cast());
    }
});
evaluation!(partial_unref, reovim_partial_unref, (e: *const EvaluatorHost, partial: *mut Partial) -> (), {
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
#[inline]
fn ordered<T: PartialEq + PartialOrd>(a: T, b: T, kind: i32) -> bool {
    match kind {
        1 | 9 => a == b,
        2 | 10 => a != b,
        3 => a > b,
        4 => a >= b,
        5 => a < b,
        6 => a <= b,
        _ => false,
    }
}
evaluation!(typval_compare, reovim_typval_compare, (e: *const EvaluatorHost, a: *mut Value, b: *mut Value, kind: i32, ic: bool) -> i32, {
    // SAFETY: container identity and value comparisons use active union members; operand a is released once.
    unsafe {
        let identity = matches!(kind, 9 | 10);
        let mut n;
        if identity && (*a).kind != (*b).kind {
            n = kind == 10;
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
                if kind == 10 {
                    n = !n;
                }
            } else if (*a).kind != (*b).kind || !matches!(kind, 1 | 2) {
                let message = match (container, (*a).kind != (*b).kind) {
                    (BLOB, true) => c"E977: Can only compare Blob with Blob",
                    (BLOB, false) => c"E978: Invalid operation for Blob",
                    (LIST, true) => c"E691: Can only compare List with List",
                    (LIST, false) => c"E692: Invalid operation for List",
                    (_, true) => c"E735: Can only compare Dictionary with Dictionary",
                    (_, false) => c"E736: Invalid operation for Dictionary",
                };
                (e.values().message)(message.as_ptr().cast());
                clear_value(e.values(), a);
                return 0;
            } else {
                n = match container {
                    BLOB => blob_equal(e.values(), (*a).data.blob, (*b).data.blob),
                    LIST => list_equal(e.values(), (*a).data.list, (*b).data.list, ic),
                    _ => dict_equal(e.values(), (*a).data.dict, (*b).data.dict, ic),
                };
                if kind == 2 {
                    n = !n;
                }
            }
        } else if matches!((*a).kind, FUNC | PARTIAL) || matches!((*b).kind, FUNC | PARTIAL) {
            if !matches!(kind, 1 | 2 | 9 | 10) {
                (e.values().message)(c"E694: Invalid operation for Funcrefs".as_ptr().cast());
                clear_value(e.values(), a);
                return 0;
            }
            if ((*a).kind == PARTIAL && (*a).data.pointer.is_null())
                || ((*b).kind == PARTIAL && (*b).data.pointer.is_null())
            {
                n = (*a).data.pointer == (*b).data.pointer;
            } else if identity {
                n = if (*a).kind == FUNC && (*b).kind == FUNC {
                    value_equal(e.values(), a, b, ic)
                } else {
                    (*a).kind == PARTIAL
                        && (*b).kind == PARTIAL
                        && (*a).data.pointer == (*b).data.pointer
                };
            } else {
                n = value_equal(e.values(), a, b, ic);
            }
            if matches!(kind, 2 | 10) {
                n = !n;
            }
        } else if ((*a).kind == FLOAT || (*b).kind == FLOAT) && !matches!(kind, 7 | 8) {
            n = ordered(value_float(e.values(), a), value_float(e.values(), b), kind);
        } else if ((*a).kind == NUMBER || (*b).kind == NUMBER) && !matches!(kind, 7 | 8) {
            let na = value_number(e.values(), a, ptr::null_mut());
            let nb = value_number(e.values(), b, ptr::null_mut());
            n = ordered(na, nb, kind);
        } else {
            let mut ba = [0u8; 65];
            let mut bb = [0u8; 65];
            let sa = value_string(e.values(), a, ba.as_mut_ptr());
            let sb = value_string(e.values(), b, bb.as_mut_ptr());
            let sa = if sa.is_null() { e.values().empty } else { sa };
            let sb = if sb.is_null() { e.values().empty } else { sb };
            n = if matches!(kind, 7 | 8) {
                let matches = pattern_match(e, sb, sa, ic) != 0;
                if kind == 8 { !matches } else { matches }
            } else {
                ordered((e.compare_string)(ic, sa, sb), 0, kind)
            };
        }
        clear_value(e.values(), a);
        (*a).kind = NUMBER;
        (*a).data.number = i64::from(n);
        1
    }
});
evaluation!(func_equal, reovim_func_equal, (e: *const EvaluatorHost, a: *mut Value, b: *mut Value, ic: bool) -> bool, {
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
        } else if !dict_equal(e.values(), da, db, ic) {
            return false;
        }
        let na = if (*a).kind == FUNC { 0 } else { (*pa).argc };
        let nb = if (*b).kind == FUNC { 0 } else { (*pb).argc };
        if na != nb {
            return false;
        }
        for i in 0..na {
            if !value_equal(
                e.values(),
                (*pa).argv.add(i as usize),
                (*pb).argv.add(i as usize),
                ic,
            ) {
                return false;
            }
        }
        true
    }
});
evaluation!(pattern_match, reovim_pattern_match, (e: *const EvaluatorHost, pattern: *const u8, text: *const u8, ic: bool) -> i32, {
    // SAFETY: temporary option override and regex ownership follow C's compile/execute/free order.
    unsafe {
        let saved = *e.cpoptions;
        *e.cpoptions = e.empty_option;
        let program = e.regex_compile(pattern, 3);
        let mut matches = false;
        if !program.is_null() {
            let mut reg = core::mem::MaybeUninit::<RegMatch>::uninit();
            (*reg.as_mut_ptr()).program = program;
            (*reg.as_mut_ptr()).ignorecase = ic;
            matches = e.regex_exec(reg.as_mut_ptr(), text, 0);
            e.regex_free((*reg.as_ptr()).program);
        }
        *e.cpoptions = saved;
        i32::from(matches)
    }
});
#[inline]
unsafe fn lookup(
    e: &EvaluatorFrame<'_>,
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
            e.values().removed,
        )
    }
}
#[inline]
unsafe fn empty_slot(e: &EvaluatorFrame<'_>, item: *const HashItem) -> bool {
    // SAFETY: live hash slot, including the original removed-key sentinel.
    unsafe { (*item).key.is_null() || (*item).key == e.values().removed }
}
evaluation!(find_var_ht_dict, reovim_find_var_ht_dict, (e: *const EvaluatorHost, name: *const u8, len: usize, varname: *mut *const u8, dict: *mut *mut Dict) -> *mut HashTable, {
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
            let item = lookup(e, e.compat_table, name, len);
            if !empty_slot(e, item) {
                return e.compat_table;
            }
            *dict = e.scope_dict(i32::from(b'l'));
            if (*dict).is_null() {
                *dict = e.global_dict;
            }
        } else {
            *varname = name.add(2);
            if *name == b'g' {
                *dict = e.global_dict;
            } else if len > 2
                && core::slice::from_raw_parts(name.add(2), len - 2)
                    .iter()
                    .any(|&c| matches!(c, b':' | b'#'))
            {
                return ptr::null_mut();
            }
            match *name {
                b'b' | b'w' | b't' | b'a' | b'l' => *dict = e.scope_dict(i32::from(*name)),
                b'v' => *dict = e.vim_dict,
                b's' => {
                    let sid = *e.script_id;
                    if (sid > 0 || sid == e.script_anonymous || sid == e.script_lua)
                        && sid <= *e.script_count
                    {
                        (e.resolve_context)();
                        if *e.script_id == e.script_anonymous || *e.script_id == e.script_lua {
                            (e.new_script)(e.script_id);
                        }
                        *dict = (e.script_dict)(*e.script_id);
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
evaluation!(find_var_in_ht, reovim_find_var_in_ht, (e: *const EvaluatorHost, table: *mut HashTable, scope: i32, name: *const u8, len: usize, no_autoload: i32) -> *mut DictItem, {
    // SAFETY: autoload invalidates old hash slots, so lookup is repeated after success.
    unsafe {
        if len == 0 {
            return if matches!(scope, 115 | 103 | 118 | 98 | 119 | 116 | 108 | 97) {
                e.scope_item(scope)
            } else {
                ptr::null_mut()
            };
        }
        let mut item = lookup(e, table, name, len);
        if empty_slot(e, item) {
            if table == ptr::addr_of_mut!((*e.global_dict).table) && no_autoload == 0 {
                if !(e.autoload)(name, len, false) || (e.aborting)() {
                    return ptr::null_mut();
                }
                item = lookup(e, table, name, len);
            }
            if empty_slot(e, item) {
                return ptr::null_mut();
            }
        }
        (*item).key.sub(offset_of!(DictItem, key)).cast_mut().cast()
    }
});
evaluation!(find_var, reovim_find_var, (e: *const EvaluatorHost, name: *const u8, len: usize, table_out: *mut *mut HashTable, no_autoload: i32) -> *mut DictItem, {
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
            e.scoped_var(name, len, blocked)
        }
    }
});
evaluation!(eval_variable, reovim_eval_variable, (e: *const EvaluatorHost, name: *const u8, len: i32, ret: *mut Value, item_out: *mut *mut DictItem, verbose: bool, no_autoload: bool) -> i32, {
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
            copy_temporary(e.values(), ptr::addr_of!((*item).value), ret);
        }
        1
    }
});
evaluation!(valid_varname, reovim_valid_varname, (e: *const EvaluatorHost, name: *const u8) -> bool, {
    // SAFETY: ASCII variable grammar retains autoload '#' and rejects a leading digit.
    unsafe {
        const NAME_BYTE: [bool; 256] = {
            let mut table = [false; 256];
            let mut i = 0;
            while i < table.len() {
                table[i] = (i as u8).is_ascii_alphanumeric() || i == b'_' as usize || i == b'#' as usize;
                i += 1;
            }
            table
        };
        let mut p = name;
        if !(*p).is_ascii_digit() {
            while NAME_BYTE[*p as usize] {
                p = p.add(1);
            }
            if *p == 0 {
                return true;
            }
        }
        (e.values().string_error)(e.illvar, name);
        false
    }
});
#[inline]
unsafe fn variable_error(e: &EvaluatorFrame<'_>, message: *const u8, name: *const u8, len: usize) {
    // SAFETY: original sentinels distinguish translated labels from raw names.
    unsafe {
        let mut name = name;
        let mut len = len;
        if len == e.values().translate {
            name = (e.values().translate_text)(name);
            len = garray::string_len(name);
        } else if len == e.values().cstring {
            len = garray::string_len(name);
        }
        crate::value::expression::evaluator::retired::hosts::reovim_expression_prefix_error(
            message, len as i32, name,
        );
    }
}
evaluation!(var_check_fixed, reovim_var_check_fixed, (e: *const EvaluatorHost, flags: i32, name: *const u8, len: usize) -> bool, {
    // SAFETY: fixed flag precedes all name conversion and error formatting.
    unsafe {
        if flags & 4 == 0 {
            false
        } else {
            variable_error(e, e.fixed_var, name, len);
            true
        }
    }
});
evaluation!(var_check_ro, reovim_var_check_ro, (e: *const EvaluatorHost, flags: i32, name: *const u8, len: usize) -> bool, {
    // SAFETY: readonly has precedence over sandbox readonly, matching C diagnostics.
    unsafe {
        let message = if flags & 1 != 0 {
            e.readonly_var
        } else if flags & 2 != 0 && *e.sandbox != 0 {
            e.sandbox_var
        } else {
            return false;
        };
        variable_error(e, message, name, len);
        true
    }
});
evaluation!(var_check_lock, reovim_var_check_lock, (e: *const EvaluatorHost, flags: i32, name: *const u8, len: usize) -> bool, {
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
evaluation!(var_wrong_func_name, reovim_var_wrong_func_name, (e: *const EvaluatorHost, name: *const u8, new_var: bool) -> bool, {
    // SAFETY: namespace and autoload exceptions are checked before looking for a function conflict.
    unsafe {
        let scoped = b"wbst".contains(&*name) && *name.add(1) == b':';
        let first = if *name != 0 && *name.add(1) == b':' {
            *name.add(2)
        } else {
            *name
        };
        let autoload = std::ffi::CStr::from_ptr(name.cast())
            .to_bytes()
            .contains(&b'#');
        if !scoped && !first.is_ascii_uppercase() && !autoload {
            (e.values().string_error)(
                c"E704: Funcref variable name must start with a capital: %s"
                    .as_ptr()
                    .cast(),
                name,
            );
            return true;
        }
        if new_var && e.function_exists(name, false) {
            (e.values().string_error)(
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
evaluation!(init_var_dict, reovim_init_var_dict, (e: *const EvaluatorHost, dict: *mut Dict, item: *mut DictItem, scope: i32) -> (), {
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
evaluation!(vars_clear_ext, reovim_vars_clear_ext, (e: *const EvaluatorHost, table: *mut HashTable, free_value: bool) -> (), {
    // SAFETY: locked slots remain stable; items are freed without resizing, then the whole hash allocation is cleared.
    unsafe {
        crate::hashtab::reovim_hash_lock(table);
        let mut todo = (*table).used as i32;
        let mut slot = (*table).array;
        while todo > 0 {
            if !empty_slot(e, slot) {
                todo -= 1;
                let item = (*slot)
                    .key
                    .sub(offset_of!(DictItem, key))
                    .cast_mut()
                    .cast::<DictItem>();
                if free_value {
                    clear_value(e.values(), ptr::addr_of_mut!((*item).value));
                }
                if (*item).flags & 16 != 0 {
                    (e.values().free)(item.cast());
                }
            }
            slot = slot.add(1);
        }
        (e.values().hash_clear)(table);
        crate::hashtab::reovim_hash_init(table);
    }
});
evaluation!(tv_list_unlet_range, reovim_tv_list_unlet_range, (e: *const EvaluatorHost, list: *mut List, begin: *mut ListItem, index: i32, has_end: bool, end: i32) -> (), {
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
        list_remove_items(e.values(), list, begin, last);
    }
});
evaluation!(set_vim_var_string, reovim_set_vim_var_string, (e: *const EvaluatorHost, index: i32, string: *const u8, len: isize) -> (), {
    // SAFETY: old ownership clears before duplication; explicit length matches xstrndup's NUL bound.
    unsafe {
        let tv = ptr::addr_of_mut!((*e.variable_slot(index)).value);
        clear_value(e.values(), tv);
        (*tv).kind = STRING;
        (*tv).data.string = if string.is_null() {
            ptr::null_mut()
        } else {
            let n = if len == -1 {
                garray::string_len(string)
            } else {
                unsafe extern "C" {
                    fn strnlen(text: *const core::ffi::c_char, limit: usize) -> usize;
                }
                strnlen(string.cast(), len as usize)
            };
            duplicate(e.values(), string, n)
        };
    }
});
evaluation!(set_vim_var_list, reovim_set_vim_var_list, (e: *const EvaluatorHost, index: i32, list: *mut List) -> (), {
    // SAFETY: references are changed in C order, including self-assignment behavior.
    unsafe {
        let tv = ptr::addr_of_mut!((*e.variable_slot(index)).value);
        clear_value(e.values(), tv);
        (*tv).kind = LIST;
        (*tv).data.list = list;
        if !list.is_null() {
            (*list).refs += 1;
        }
    }
});
evaluation!(set_vim_var_dict, reovim_set_vim_var_dict, (e: *const EvaluatorHost, index: i32, dict: *mut Dict) -> (), {
    // SAFETY: retained dictionary keys become readonly after installing the value.
    unsafe {
        let tv = ptr::addr_of_mut!((*e.variable_slot(index)).value);
        clear_value(e.values(), tv);
        (*tv).kind = DICT;
        (*tv).data.dict = dict;
        if !dict.is_null() {
            (*dict).refs += 1;
            dict_readonly(e.values(), dict);
        }
    }
});
evaluation!(prepare_vimvar, reovim_prepare_vimvar, (e: *const EvaluatorHost, index: i32, saved: *mut Value) -> (), {
    // SAFETY: save value bytes without decrementing refs, then ensure UNKNOWN variables are discoverable.
    unsafe {
        let item = e.variable_slot(index);
        ptr::copy_nonoverlapping(ptr::addr_of!((*item).value), saved, 1);
        (*item).value.data.pointer = ptr::null_mut();
        if (*item).value.kind == UNKNOWN {
            (e.values().hash_add)(
                ptr::addr_of_mut!((*e.vim_dict).table),
                ptr::addr_of!((*item).key).cast(),
            );
        }
    }
});
evaluation!(restore_vimvar, reovim_restore_vimvar, (e: *const EvaluatorHost, index: i32, saved: *const Value) -> (), {
    // SAFETY: restored UNKNOWN removes its temporary slot; missing slot retains the original internal error.
    unsafe {
        let item = e.variable_slot(index);
        ptr::copy_nonoverlapping(saved, ptr::addr_of_mut!((*item).value), 1);
        if (*item).value.kind != UNKNOWN {
            return;
        }
        let table = ptr::addr_of_mut!((*e.vim_dict).table);
        let key = ptr::addr_of!((*item).key).cast::<u8>();
        let slot = lookup(e, table, key, garray::string_len(key));
        if empty_slot(e, slot) {
            crate::value::expression::evaluator::retired::hosts::internal_error(c"restore_vimvar()".as_ptr().cast());
        } else {
            (e.values().hash_remove)(table, slot);
        }
    }
});
evaluation!(before_set_vvar, reovim_before_set_vvar, (e: *const EvaluatorHost, name: *const u8, item: *mut DictItem, tv: *mut Value, copy: bool, watched: bool, type_error: *mut bool) -> bool, {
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
                copy_temporary(e.values(), target, &mut old);
            }
            if (*target).kind == STRING {
                (e.values().free)((*target).data.string.cast());
                (*target).data.string = ptr::null_mut();
                if copy || (*tv).kind != STRING {
                    let mut buf = [0u8; 65];
                    let s = value_string(e.values(), tv, buf.as_mut_ptr());
                    let s = if s.is_null() { e.values().empty } else { s };
                    if (*target).data.string.is_null() {
                        (*target).data.string = duplicate(e.values(), s, garray::string_len(s));
                    }
                } else {
                    (*target).data.string = (*tv).data.string;
                    (*tv).data.string = ptr::null_mut();
                }
            } else {
                (*target).data.number = value_number(e.values(), tv, ptr::null_mut());
                let bytes = std::ffi::CStr::from_ptr(name.cast()).to_bytes();
                if bytes == b"searchforward" {
                    (e.search_direction)(if (*target).data.number != 0 { 47 } else { 63 });
                } else if bytes == b"hlsearch" {
                    *e.no_hlsearch = (*target).data.number == 0;
                    (e.redraw_some)();
                }
            }
            if watched {
                tv_dict_watcher_notify(&e.expression, e.vim_dict, name, target, &mut old);
                clear_value(e.values(), &mut old);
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
evaluation!(find_name_end, reovim_find_name_end, (e: *const EvaluatorHost, arg: *const u8, expr_start: *mut *const u8, expr_end: *mut *const u8, flags: i32) -> *const u8, {
    // SAFETY: source is terminated; quote skipping and brace nesting retain byte/grapheme boundaries.
    unsafe {
        if !expr_start.is_null() {
            *expr_start = ptr::null();
            *expr_end = ptr::null();
        }
        if flags & 2 != 0 && !eval_isnamec1(&e.expression, i32::from(*arg as i8)) && *arg != b'{' {
            return arg;
        }
        let mut magic = 0i32;
        let mut bracket = 0i32;
        let mut p = arg;
        while *p != 0
            && (eval_isnamec(&e.expression, i32::from(*p as i8))
                || *p == b'{'
                || (flags & 1 != 0
                    && (*p == b'['
                        || (*p == b'.'
                            && eval_isdictc(&e.expression, i32::from(*p.add(1) as i8)))))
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
#[inline]
unsafe fn plain_name_length(start: *const u8) -> Option<usize> {
    // SAFETY: scan only ASCII names; Unicode and curly expansion keep the full parser.
    unsafe {
        // The fixed v:val/v:key names dominate map/filter expression parsing.
        // Short-circuit byte checks stay inside the terminated input; suffixes
        // needing a longer name or Unicode/curly parsing keep the general path.
        if *start == b'v' && *start.add(1) == b':' {
            let fixed = (*start.add(2) == b'v' && *start.add(3) == b'a' && *start.add(4) == b'l')
                || (*start.add(2) == b'k' && *start.add(3) == b'e' && *start.add(4) == b'y');
            if fixed {
                let next = *start.add(5);
                if next < 128
                    && next != b'{'
                    && !next.is_ascii_alphanumeric()
                    && !matches!(next, b'_' | b'#')
                {
                    return Some(5);
                }
            }
        }

        if !(*start).is_ascii_alphabetic() && *start != b'_' {
            return None;
        }
        let mut p = start;
        while (*p).is_ascii_alphanumeric() || matches!(*p, b'_' | b':' | b'#') {
            let len = p.offset_from(start) as usize;
            if *p == b':' && (len > 1 || (len == 1 && !b"abglstvw".contains(&*start))) {
                break;
            }
            p = p.add(1);
        }
        if *p >= 128 || *p == b'{' {
            None
        } else {
            Some(p.offset_from(start) as usize)
        }
    }
}
evaluation!(get_name_len, reovim_get_name_len, (e: *const EvaluatorHost, arg: *mut *const u8, alias: *mut *mut u8, evaluate: bool, verbose: bool) -> i32, {
    // SAFETY: script prefixes and temporary curly expansion preserve original pointer advancement.
    unsafe {
        *alias = ptr::null_mut();
        if **arg == 0x80 && *(*arg).add(1) == 253 && *(*arg).add(2) == 82 {
            *arg = (*arg).add(3);
            return get_id_len(&e.expression, arg) + 3;
        }
        let mut len = parser::eval_fname_script(e, *arg);
        if len > 0 {
            *arg = (*arg).add(len as usize);
        }
        if let Some(plain_len) = plain_name_length(*arg) {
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
            (e.values().string_error)(e.invexpr, *arg);
        }
        len
    }
});
evaluation!(make_expanded_name, reovim_make_expanded_name, (e: *const EvaluatorHost, begin: *const u8, expr_start: *mut u8, expr_end: *mut u8, end: *mut u8) -> *mut u8, {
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
        (e.values().free)(temp.cast());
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
                (e.values().free)(result.cast());
                result = next;
            }
        }
        result
    }
});
evaluation!(skip_var_one, reovim_skip_var_one, (e: *const EvaluatorHost, arg: *const u8) -> *const u8, {
    // SAFETY: registers consume one name byte; other targets share the full bracket/name traversal.
    unsafe {
        if *arg == b'@' && *arg.add(1) != 0 {
            arg.add(2)
        } else {
            find_name_end(
                e,
                if matches!(*arg, b'$' | b'&') {
                    arg.add(1)
                } else {
                    arg
                },
                ptr::null_mut(),
                ptr::null_mut(),
                3,
            )
        }
    }
});
evaluation!(skip_var_list, reovim_skip_var_list, (e: *const EvaluatorHost, arg: *const u8, count: *mut i32, semicolon: *mut i32, silent: bool) -> *const u8, {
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
                    (e.values().string_error)(e.invarg, p);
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
                            (e.values().message)(e.double_semicolon);
                        }
                        return ptr::null();
                    }
                    *semicolon = 1;
                }
                b',' => {}
                _ => {
                    if !silent {
                        (e.values().string_error)(e.invarg, p);
                    }
                    return ptr::null();
                }
            }
        }
    }
});
evaluation!(get_copyID, reovim_get_copyID, (_e: *const EvaluatorHost) -> i32, {
    static COPY_ID: std::sync::atomic::AtomicI32 = std::sync::atomic::AtomicI32::new(0);
    COPY_ID
        .fetch_add(2, std::sync::atomic::Ordering::Relaxed)
        .wrapping_add(2)
});
#[repr(C)]
pub struct CallbackReader {
    pub(crate) callback: Callback,
    pub(crate) dict: *mut Dict,
    pub(crate) buffer: GArray,
    pub(crate) eof: bool,
    pub(crate) buffered: bool,
    pub(crate) forward_error: bool,
    pub(crate) kind: *const u8,
}
evaluation!(set_ref_in_callback, reovim_set_ref_in_callback, (e: *const EvaluatorHost, callback: *mut Callback, copy_id: i32, hash_stack: *mut *mut c_void, list_stack: *mut *mut c_void) -> bool, {
    // SAFETY: only partial callbacks carry a GC value; Lua remains the original impossible branch.
    unsafe {
        match (*callback).kind {
            0 | 1 => false,
            2 => {
                let mut tv = core::mem::MaybeUninit::<Value>::uninit();
                (*tv.as_mut_ptr()).kind = PARTIAL;
                (*tv.as_mut_ptr()).data.pointer = (*callback).data.pointer;
                gc::reovim_gc_item(e.gc, tv.as_mut_ptr(), copy_id, hash_stack.cast(), list_stack.cast())
            }
            _ => std::process::abort(),
        }
    }
});
evaluation!(set_ref_in_callback_reader, reovim_set_ref_in_callback_reader, (e: *const EvaluatorHost, reader: *mut CallbackReader, copy_id: i32, hash_stack: *mut *mut c_void, list_stack: *mut *mut c_void) -> bool, {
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
            let mut tv = core::mem::MaybeUninit::<Value>::uninit();
            (*tv.as_mut_ptr()).kind = DICT;
            (*tv.as_mut_ptr()).data.dict = (*reader).dict;
            gc::reovim_gc_item(e.gc, tv.as_mut_ptr(), copy_id, hash_stack.cast(), list_stack.cast())
        }
    }
});
evaluation!(callback_from_typval, reovim_callback_from_typval, (e: *const EvaluatorHost, callback: *mut Callback, arg: *const Value) -> bool, {
    // SAFETY: callback union writes use the selected kind and retain existing C/Lua registration ownership.
    unsafe {
        let mut valid = true;
        if (*arg).kind == PARTIAL && !(*arg).data.pointer.is_null() {
            (*callback).data.pointer = (*arg).data.pointer;
            (*(*arg).data.pointer.cast::<Partial>()).refs += 1;
            (*callback).kind = 2;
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
                (*callback).kind = 0;
                (*callback).data.pointer = ptr::null_mut();
            } else {
                (*callback).data.pointer = ptr::null_mut();
                if (*arg).kind == STRING {
                    (*callback).data.pointer = e.scriptlocal_name(name).cast();
                }
                if (*callback).data.pointer.is_null() {
                    (*callback).data.pointer =
                        duplicate(e.values(), name, garray::string_len(name)).cast();
                }
                (e.values().func_ref)((*callback).data.pointer.cast());
                (*callback).kind = 1;
            }
        } else if (e.lua_table)(arg) {
            let name = (e.lua_register_table)(arg);
            if !name.is_null() {
                (*callback).data.pointer =
                    duplicate(e.values(), name, garray::string_len(name)).cast();
                (*callback).kind = 1;
            } else {
                valid = false;
            }
        } else if (*arg).kind == SPECIAL || ((*arg).kind == NUMBER && (*arg).data.number == 0) {
            (*callback).kind = 0;
            (*callback).data.pointer = ptr::null_mut();
        } else {
            valid = false;
        }
        if !valid {
            (e.values().message)(c"E921: Invalid callback argument".as_ptr().cast());
        }
        valid
    }
});
evaluation!(callback_call, reovim_callback_call, (e: *const EvaluatorHost, callback: *mut Callback, argc: i32, argv: *mut Value, ret: *mut Value) -> bool, {
    // SAFETY: callback depth is balanced across C dispatch; Lua callbacks keep their separate truthiness service.
    unsafe {
        if i64::from(*e.callback_depth) > *e.max_callback_depth {
            (e.values().message)(e.command_recursive);
            return false;
        }
        let partial;
        let mut name;
        let mut name_len = -1;
        match (*callback).kind {
            1 => {
                name = (*callback).data.pointer.cast::<u8>();
                // Stop on the first mismatch, including NUL; no full-name scan.
                if b"v:lua."
                    .iter()
                    .enumerate()
                    .all(|(i, &byte)| *name.add(i) == byte)
                {
                    name = name.add(6);
                    name_len = parser::check_luafunc_name(e, name, false);
                    if name_len == 0 {
                        return false;
                    }
                    partial = e.lua_partial();
                } else {
                    partial = ptr::null_mut();
                }
            }
            2 => {
                partial = (*callback).data.pointer.cast::<Partial>();
                name = partial_name(e, partial);
            }
            3 => return (e.lua_callback)((*callback).data.lua_ref),
            0 => return false,
            _ => unreachable!(),
        }
        let line = e.cursor_line();
        let mut call = FuncExec {
            firstline: line,
            lastline: line,
            partial,
            ..FuncExec::evaluated()
        };
        *e.callback_depth += 1;
        let result = e.call_func(name, name_len, ret, argc, argv, &mut call);
        *e.callback_depth -= 1;
        result != 0
    }
});
evaluation!(call_vim_function, reovim_call_vim_function, (e: *const EvaluatorHost, name: *const u8, argc: i32, argv: *mut Value, ret: *mut Value) -> i32, {
    // SAFETY: invalid Lua names follow C's cleanup path; dispatch initializes result before any evaluation.
    unsafe {
        let mut name = name;
        let len;
        let mut partial = ptr::null_mut();
        if b"v:lua.".iter().enumerate().all(|(i, &byte)| *name.add(i) == byte) {
            name = name.add(6);
            len = parser::check_luafunc_name(e, name, false);
            if len == 0 {
                clear_value(e.values(), ret);
                return 0;
            }
            partial = e.lua_partial();
        } else {
            len = garray::string_len(name) as i32;
        }
        (*ret).kind = UNKNOWN;
        let line = e.cursor_line();
        let mut call = FuncExec {
            firstline: line,
            lastline: line,
            partial,
            ..FuncExec::evaluated()
        };
        let result = e.call_func(name, len, ret, argc, argv, &mut call);
        if result == 0 {
            clear_value(e.values(), ret);
        }
        result
    }
});
evaluation!(call_func_rettv, reovim_call_func_rettv, (e: *const EvaluatorHost, arg: *mut *mut u8, context: *mut EvalArg, ret: *mut Value, evaluate: bool, dict: *mut Dict, base: *mut Value, lua_name: *const u8) -> i32, {
    // SAFETY: retain the original funcref bytes until argument evaluation finishes, then release them.
    unsafe {
        let mut function = core::mem::MaybeUninit::<Value>::uninit();
        let mut partial = ptr::null_mut();
        let mut lua = false;
        let name;
        if evaluate {
            ptr::copy_nonoverlapping(ret, function.as_mut_ptr(), 1);
            (*ret).kind = UNKNOWN;
            if (*function.as_ptr()).kind == PARTIAL {
                partial = (*function.as_ptr()).data.pointer.cast::<Partial>();
                lua = e.is_lua_partial(partial);
                name = if lua {
                    lua_name
                } else {
                    partial_name(e, partial)
                };
            } else {
                name = (*function.as_ptr()).data.string;
                if name.is_null() || *name == 0 {
                    (e.values().message)(e.empty_func);
                    clear_value(e.values(), function.as_mut_ptr());
                    return 0;
                }
            }
        } else {
            name = e.values().empty;
        }
        let line = e.cursor_line();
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
            clear_value(e.values(), function.as_mut_ptr());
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
    function: unsafe extern "C" fn(*mut Value, *mut Value, BuiltinData),
    data: BuiltinData,
}
evaluation!(check_internal_func, reovim_check_internal_func, (e: *const EvaluatorHost, function: *const Builtin, argc: i32) -> i32, {
    // SAFETY: only immutable function metadata is read before diagnostics.
    unsafe {
        let message = if argc < i32::from((*function).min) {
            e.too_few_args
        } else if argc > i32::from((*function).max) {
            e.too_many_args
        } else {
            return i32::from((*function).base);
        };
        (e.values().string_error)(message, (*function).name);
        -1
    }
});
evaluation!(call_internal_func, reovim_call_internal_func, (e: *const EvaluatorHost, name: *const u8, argc: i32, args: *mut Value, ret: *mut Value) -> i32, {
    // SAFETY: original argument terminator and function-data union pass through unchanged.
    unsafe {
        let f = (e.builtin)(name);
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
evaluation!(call_internal_method, reovim_call_internal_method, (e: *const EvaluatorHost, name: *const u8, argc: i32, args: *const Value, ret: *mut Value, base: *const Value) -> i32, {
    // SAFETY: construct borrowed argv on the stack; base insertion does not acquire or release references.
    unsafe {
        let f = (e.builtin)(name);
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
        let mut argv = core::mem::MaybeUninit::<[Value; 21]>::uninit();
        let out = argv.as_mut_ptr().cast::<Value>();
        ptr::copy_nonoverlapping(args, out, index as usize);
        ptr::copy_nonoverlapping(base, out.add(index as usize), 1);
        ptr::copy_nonoverlapping(
            args.add(index as usize),
            out.add(index as usize + 1),
            (argc - index) as usize,
        );
        (*out.add(argc as usize + 1)).kind = UNKNOWN;
        ((*f).function)(out, ret, (*f).data);
        5
    }
});
#[repr(C)]
pub struct ListLineCookie {
    list: *const List,
    item: *const ListItem,
}
evaluation!(get_list_line, reovim_get_list_line, (e: *const EvaluatorHost, _character: i32, cookie: *mut c_void, _indent: i32, _concat: bool) -> *mut u8, {
    // SAFETY: advance the original list cookie even when checked conversion fails.
    unsafe {
        let cookie = cookie.cast::<ListLineCookie>();
        let item = (*cookie).item;
        if item.is_null() {
            return ptr::null_mut();
        }
        let mut buf = [0u8; 65];
        let s = value_string(e.values(), ptr::addr_of!((*item).value), buf.as_mut_ptr());
        (*cookie).item = (*item).next;
        if s.is_null() {
            ptr::null_mut()
        } else {
            duplicate(e.values(), s, garray::string_len(s))
        }
    }
});
#[inline]
unsafe fn unchecked_string(e: &EvaluatorFrame<'_>, tv: *const Value, buf: *mut u8) -> *const u8 {
    // SAFETY: C's unchecked getter turns conversion failure into the immutable empty string.
    unsafe {
        let s = value_string(e.values(), tv, buf);
        if s.is_null() { e.values().empty } else { s }
    }
}
evaluation!(f_char2nr, reovim_f_char2nr, (e: *const EvaluatorHost, args: *mut Value, ret: *mut Value) -> (), {
    // SAFETY: optional numeric validation precedes conversion of the required string.
    unsafe {
        if (*args.add(1)).kind != UNKNOWN && !tv_check_num(&e.expression, args.add(1)) {
            return;
        }
        let mut buf = [0u8; 65];
        let s = unchecked_string(e, args, buf.as_mut_ptr());
        (*ret).data.number = i64::from(crate::utf8::reovim_utf_ptr2char(s));
    }
});
unsafe extern "C" fn evaluator_escape_remove(p: *const u8) -> bool {
    unsafe { crate::value::expression::text::reovim_rem_backslash(lifecycle::text_host(), p) }
}
evaluation!(f_escape, reovim_f_escape, (e: *const EvaluatorHost, args: *mut Value, ret: *mut Value) -> (), {
    // SAFETY: both temporary number buffers stay live through the directly connected Rust escape kernel.
    unsafe {
        let mut first = [0u8; 65];
        let mut second = [0u8; 65];
        let s = unchecked_string(e, args, first.as_mut_ptr());
        let escapes = unchecked_string(e, args.add(1), second.as_mut_ptr());
        (*ret).data.string = crate::text_unicode::reovim_text_escape(
            s,
            escapes,
            92,
            false,
            evaluator_escape_remove,
            crate::value::expression::evaluator::retired::hosts::utf8proc_grapheme_break_stateful,
            *e.expression.arabic != 0 && *e.expression.termbidi == 0,
            crate::value::expression::evaluator::retired::hosts::xmalloc,
        );
        (*ret).kind = STRING;
    }
});
evaluation!(f_eval, reovim_f_eval, (e: *const EvaluatorHost, args: *mut Value, ret: *mut Value) -> (), {
    // SAFETY: restore the defined numeric default on failure, retaining the parser's diagnostic order.
    unsafe {
        let mut buf = [0u8; 65];
        let s = value_string(e.values(), args, buf.as_mut_ptr());
        let mut p = if s.is_null() {
            ptr::null_mut()
        } else {
            whitespace(s.cast_mut())
        };
        let start = p;
        if s.is_null() || eval1(e, &mut p, ret, e.evaluate_context) == 0 {
            if !start.is_null() && !(e.aborting)() {
                (e.values().string_error)(e.invexpr, start);
            }
            *e.need_clear_eos = false;
            (*ret).kind = NUMBER;
            (*ret).data.number = 0;
        } else if *p != 0 {
            (e.values().string_error)(e.trailing_arg, p);
        }
    }
});
evaluation!(f_printf, reovim_f_printf, (e: *const EvaluatorHost, args: *mut Value, ret: *mut Value) -> (), {
    // SAFETY: two formatting passes share a live format buffer; preexisting error state is merged after both passes.
    unsafe {
        (*ret).kind = STRING;
        (*ret).data.string = ptr::null_mut();
        let saved = *e.expression.did_emsg;
        *e.expression.did_emsg = 0;
        let mut buf = [0u8; 65];
        let fmt = unchecked_string(e, args, buf.as_mut_ptr());
        let len = e.format_values(ptr::null_mut(), 0, fmt, args.add(1));
        if *e.expression.did_emsg == 0 {
            let out = crate::value::expression::evaluator::retired::hosts::xmalloc(len as usize + 1);
            (*ret).data.string = out;
            e.format_values(out, len as usize + 1, fmt, args.add(1));
        }
        *e.expression.did_emsg |= saved;
    }
});
evaluation!(f_str2float, reovim_f_str2float, (e: *const EvaluatorHost, args: *mut Value, ret: *mut Value) -> (), {
    // SAFETY: sign is handled outside string2float exactly as in the builtin.
    unsafe {
        let mut buf = [0u8; 65];
        let mut p = whitespace(unchecked_string(e, args, buf.as_mut_ptr()).cast_mut());
        let negative = *p == b'-';
        if matches!(*p, b'+' | b'-') {
            p = whitespace(p.add(1));
        }
        string2float(&e.expression, p, ptr::addr_of_mut!((*ret).data.float));
        if negative {
            (*ret).data.float *= -1.0;
        }
        (*ret).kind = FLOAT;
    }
});
evaluation!(f_submatch, reovim_f_submatch, (e: *const EvaluatorHost, args: *mut Value, ret: *mut Value) -> (), {
    // SAFETY: checked indexes are narrowed with C int semantics before dispatching string or list ownership.
    unsafe {
        let mut error = false;
        let index = value_number(e.values(), args, &mut error) as i32;
        if error {
            return;
        }
        if !(0..10).contains(&index) {
            crate::value::expression::evaluator::retired::hosts::reovim_expression_argument_error(
                c"E935: Invalid submatch number: %d".as_ptr().cast(),
                index,
            );
            return;
        }
        let list = if (*args.add(1)).kind != UNKNOWN {
            value_number(e.values(), args.add(1), &mut error) as i32
        } else {
            0
        };
        if error {
            return;
        }
        if list == 0 {
            (*ret).kind = STRING;
            (*ret).data.string = e.submatch_string(index);
        } else {
            (*ret).kind = LIST;
            (*ret).data.list = e.submatch_list(index);
        }
    }
});
evaluation!(f_substitute, reovim_f_substitute, (e: *const EvaluatorHost, args: *mut Value, ret: *mut Value) -> (), {
    // SAFETY: conversions retain all buffers until substitution service returns; callback expressions remain borrowed.
    unsafe {
        let mut textbuf = [0u8; 65];
        let mut patbuf = [0u8; 65];
        let mut subbuf = [0u8; 65];
        let mut flagbuf = [0u8; 65];
        let text = value_string(e.values(), args, textbuf.as_mut_ptr());
        let pat = value_string(e.values(), args.add(1), patbuf.as_mut_ptr());
        let flags = value_string(e.values(), args.add(3), flagbuf.as_mut_ptr());
        let function = matches!((*args.add(2)).kind, FUNC | PARTIAL);
        let expr = if function {
            args.add(2)
        } else {
            ptr::null_mut()
        };
        let sub = if function {
            ptr::null()
        } else {
            value_string(e.values(), args.add(2), subbuf.as_mut_ptr())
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
evaluation!(f_exists, reovim_f_exists, (e: *const EvaluatorHost, args: *mut Value, ret: *mut Value) -> (), {
    // SAFETY: each namespace preserves original expansion/lookup and trailing-input handling.
    unsafe {
        let mut buf = [0u8; 65];
        let mut p = unchecked_string(e, args, buf.as_mut_ptr());
        let n = match *p {
            b'$' => {
                if e.environment_exists(p.add(1), false) {
                    1
                } else {
                    let expanded = (e.expand_env)(p);
                    let exists = !expanded.is_null() && *expanded != b'$';
                    (e.values().free)(expanded.cast());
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
                    (e.lua_exists)(p.add(7))
                } else {
                    e.function_exists(p.add(1), false)
                })
            }
            b':' => (e.command_exists)(p.add(1)),
            b'#' => i32::from(if *p.add(1) == b'#' {
                (e.autocmd_supported)(p.add(2))
            } else {
                (e.autocmd_exists)(p.add(1))
            }),
            _ => i32::from(parser::var_exists(e, p)),
        };
        (*ret).data.number = i64::from(n);
    }
});
evaluation!(f_dictwatcheradd, reovim_f_dictwatcheradd, (e: *const EvaluatorHost, args: *mut Value, _ret: *mut Value) -> (), {
    // SAFETY: validate each argument in C order and transfer callback ownership into the watcher.
    unsafe {
        if e.secure() {
            return;
        }
        if (*args).kind != DICT {
            (e.values().string_error)(e.invarg, c"dict".as_ptr().cast());
            return;
        }
        if (*args).data.dict.is_null() {
            variable_error(
                e,
                e.readonly_var,
                c"dictwatcheradd() argument".as_ptr().cast(),
                e.values().translate,
            );
            return;
        }
        if !matches!((*args.add(1)).kind, STRING | NUMBER) {
            (e.values().string_error)(e.invarg, c"key".as_ptr().cast());
            return;
        }
        let mut buf = [0u8; 65];
        let key = value_string(e.values(), args.add(1), buf.as_mut_ptr());
        if key.is_null() {
            return;
        }
        let mut callback = core::mem::MaybeUninit::<Callback>::uninit();
        if !callback_from_typval(e, callback.as_mut_ptr(), args.add(2)) {
            (e.values().string_error)(e.invarg, c"funcref".as_ptr().cast());
            return;
        }
        tv_dict_watcher_add(
            &e.expression,
            (*args).data.dict,
            key,
            garray::string_len(key),
            callback.as_ptr(),
        );
    }
});
evaluation!(f_dictwatcherdel, reovim_f_dictwatcherdel, (e: *const EvaluatorHost, args: *mut Value, _ret: *mut Value) -> (), {
    // SAFETY: temporary callback owns its reference through matching and is freed whether or not a watcher exists.
    unsafe {
        if e.secure() {
            return;
        }
        if (*args).kind != DICT {
            (e.values().string_error)(e.invarg, c"dict".as_ptr().cast());
            return;
        }
        if !matches!((*args.add(2)).kind, FUNC | STRING) {
            (e.values().string_error)(e.invarg, c"funcref".as_ptr().cast());
            return;
        }
        let mut buf = [0u8; 65];
        let key = value_string(e.values(), args.add(1), buf.as_mut_ptr());
        if key.is_null() {
            return;
        }
        let mut callback = core::mem::MaybeUninit::<Callback>::uninit();
        if !callback_from_typval(e, callback.as_mut_ptr(), args.add(2)) {
            return;
        }
        if !tv_dict_watcher_remove(
            &e.expression,
            (*args).data.dict,
            key,
            garray::string_len(key),
            callback.as_ptr(),
        ) {
            (e.values().message)(
                c"Couldn't find a watcher matching key and callback"
                    .as_ptr()
                    .cast(),
            );
        }
        callback_free(&e.expression, callback.as_mut_ptr());
    }
});
evaluation!(f_call, reovim_f_call, (e: *const EvaluatorHost, args: *mut Value, ret: *mut Value) -> (), {
    // SAFETY: translated function names and Lua registrations retain original ownership until dispatch completes.
    unsafe {
        if tv_check_for_list_arg(&e.expression, args, 1) == 0 || (*args.add(1)).data.list.is_null()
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
                if (e.lua_table)(args) {
                    owned = true;
                    (e.lua_register_table)(args)
                } else {
                    unchecked_string(e, args, buf.as_mut_ptr()).cast_mut()
                }
            }
        };
        if name.is_null() || *name == 0 {
            return;
        }
        let mut free = ptr::null_mut();
        if (*args).kind == STRING {
            let mut p = name;
            free = e.translate_function(&mut p, false, 3);
            if free.is_null() {
                e.function_error(e.unknown_func, name);
                return;
            }
            name = free;
        }
        let mut dict = ptr::null_mut();
        let valid = if (*args.add(2)).kind != UNKNOWN {
            let valid = tv_check_for_dict_arg(&e.expression, args, 2) != 0;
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
            (e.values().func_unref)(name);
        }
        (e.values().free)(free.cast());
    }
});
evaluation!(f_luaeval, reovim_f_luaeval, (e: *const EvaluatorHost, args: *mut Value, ret: *mut Value) -> (), {
    // SAFETY: checked source converts into the exact borrowed String span accepted by Lua.
    unsafe {
        let mut buf = [0u8; 65];
        let text = value_string(e.values(), args, buf.as_mut_ptr());
        if !text.is_null() {
            (e.lua_eval)(text, garray::string_len(text), args.add(1), ret);
        }
    }
});
#[repr(C)]
#[derive(Clone, Copy)]
pub struct Position {
    line: i32,
    column: i32,
    added: i32,
}
evaluation!(list2fpos, reovim_list2fpos, (e: *const EvaluatorHost, arg: *mut Value, position: *mut Position, number: *mut i32, wanted: *mut i32, charcol: bool) -> i32, {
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
            let mut n = list_find_nr(e.values(), list, i, ptr::null_mut()) as i32;
            i += 1;
            if n < 0 {
                return 0;
            }
            if n == 0 {
                n = e.buffer_number();
            }
            *number = n;
        }
        let line = list_find_nr(e.values(), list, i, ptr::null_mut()) as i32;
        i += 1;
        if line < 0 {
            return 0;
        }
        (*position).line = line;
        let mut column = list_find_nr(e.values(), list, i, ptr::null_mut()) as i32;
        i += 1;
        if column < 0 {
            return 0;
        }
        if charcol {
            let buffer = e.find_buffer(if has_buffer {
                *number
            } else {
                e.buffer_number()
            });
            if buffer.is_null() || !e.buffer_loaded(buffer) {
                return 0;
            }
            column = parser::buf_charidx_to_byteidx(e,
                buffer,
                if line == 0 { e.cursor_line() } else { line },
                column,
            )
            .wrapping_add(1);
        }
        (*position).column = column;
        let extra = list_find_nr(e.values(), list, i, ptr::null_mut()) as i32;
        (*position).added = extra.max(0);
        if !wanted.is_null() {
            *wanted = list_find_nr(e.values(), list, i + 1, ptr::null_mut()) as i32;
        }
        1
    }
});
evaluation!(get_expr_name, reovim_get_expr_name, (e: *const EvaluatorHost, expand: *mut c_void, index: i32) -> *mut u8, {
    static mut VARIABLE_INDEX: i32 = -1;
    // SAFETY: completion is serialized on the editor thread; static index follows the original cursor protocol.
    unsafe {
        let cursor = ptr::addr_of_mut!(VARIABLE_INDEX);
        if index == 0 {
            *cursor = -1;
        }
        if *cursor < 0 {
            let name = (e.function_completion)(expand, index);
            if !name.is_null() {
                return name;
            }
        }
        *cursor = (*cursor).wrapping_add(1);
        e.variable_completion(expand, *cursor)
    }
});
#[repr(C)]
pub struct RandomState {
    words: [u32; 4],
    initialized: bool,
}
evaluation!(f_rand, reovim_f_rand, (e: *const EvaluatorHost, args: *mut Value, ret: *mut Value) -> (), {
    // SAFETY: RNG state belongs to the main editor thread; user seeds retain original list lookup/cache effects.
    unsafe {
        let result;
        if (*args).kind == UNKNOWN {
            let state = e.random;
            if !(*state).initialized {
                let mut seed = 0;
                crate::value::expression::evaluator::retired::hosts::reovim_expression_seed(&mut seed);
                for i in 0..4 {
                    (*state).words[i] = splitmix32(&e.expression, &mut seed);
                }
                (*state).initialized = true;
            }
            let p = ptr::addr_of_mut!((*state).words).cast::<u32>();
            result = shuffle_xoshiro128starstar(&e.expression, p, p.add(1), p.add(2), p.add(3));
        } else if (*args).kind == LIST && list_len((*args).data.list) == 4 {
            let list = (*args).data.list;
            let mut slots = [ptr::null_mut(); 4];
            let mut seed = [0u32; 4];
            for (i, slot) in slots.iter_mut().enumerate() {
                let item = list_find(e.values(), list, i as i32);
                *slot = ptr::addr_of_mut!((*item).value);
            }
            if slots.iter().all(|&v| (*v).kind == NUMBER) {
                for i in 0..4 {
                    seed[i] = (*slots[i]).data.number as u32;
                }
                let p = seed.as_mut_ptr();
                result = shuffle_xoshiro128starstar(&e.expression, p, p.add(1), p.add(2), p.add(3));
                for i in 0..4 {
                    (*slots[i]).data.number = i64::from(seed[i]);
                }
            } else {
                let mut buf = [0u8; 65];
                (e.values().string_error)(e.invarg, unchecked_string(e, args, buf.as_mut_ptr()));
                (*ret).kind = NUMBER;
                (*ret).data.number = -1;
                return;
            }
        } else {
            let mut buf = [0u8; 65];
            (e.values().string_error)(e.invarg, unchecked_string(e, args, buf.as_mut_ptr()));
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
evaluation!(do_lock_var, reovim_do_lock_var, (e: *const EvaluatorHost, value: *mut LValue, _name_end: *mut u8, command: *mut c_void, deep: i32) -> i32, {
    // SAFETY: list range indices and variable flags are updated in original callback order.
    unsafe {
        let lock = (e.command_lock)(command);
        if (*value).tv.is_null() {
            let name = (*value).name;
            if *name == b'$' {
                (e.values().string_error)(e.lock_unlock, name);
                return 0;
            }
            let item = find_var(e, name, (*value).len, ptr::null_mut(), 1);
            if item.is_null() {
                return 0;
            }
            if (*item).flags & 4 != 0 && !matches!((*item).value.kind, DICT | LIST) {
                (e.values().string_error)(e.lock_unlock, name);
                return 0;
            }
            if lock {
                (*item).flags |= 8;
            } else {
                (*item).flags &= !8;
            }
            if deep != 0 {
                (e.item_lock)(ptr::addr_of_mut!((*item).value), deep, lock, false);
            }
        } else if deep != 0 {
            if (*value).range {
                let mut item = (*value).item;
                while !item.is_null() && ((*value).empty_end || (*value).last >= (*value).first) {
                    (e.item_lock)(ptr::addr_of_mut!((*item).value), deep, lock, false);
                    item = (*item).next;
                    (*value).first = (*value).first.wrapping_add(1);
                }
            } else if !(*value).list.is_null() {
                (e.item_lock)(ptr::addr_of_mut!((*(*value).item).value), deep, lock, false);
            } else {
                (e.item_lock)(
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
#[repr(C)]
#[derive(Clone, Copy)]
pub struct NativeString {
    data: *mut u8,
    len: usize,
}
#[repr(C)]
#[derive(Clone, Copy)]
pub union OptionData {
    boolean: i32,
    number: i64,
    string: NativeString,
}
#[repr(C)]
#[derive(Clone, Copy)]
pub struct OptionValue {
    kind: i32,
    data: OptionData,
}
evaluation!(tv_to_optval, reovim_tv_to_optval, (e: *const EvaluatorHost, tv: *mut Value, index: i32, option: *const u8, error: *mut bool) -> OptionValue, {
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
        let tty = (e.option_tty)(option);
        let boolean = !tty && (e.option_type)(index, 0);
        let number = !tty && (e.option_type)(index, 1);
        let string = tty || (e.option_type)(index, 2);
        if !tty && (e.option_func)(index) && matches!((*tv).kind, FUNC | PARTIAL) {
            let data = e.encode_string(tv, ptr::null_mut());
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
                value_number(e.values(), tv, &mut failed)
            } else {
                e.bool_check(tv, &mut failed)
            };
            if !failed && (*tv).kind == STRING && n == 0 {
                let s = (*tv).data.string;
                let mut idx = 0;
                if !s.is_null() {
                    while *s.add(idx) == b'0' {
                        idx += 1;
                    }
                }
                if idx == 0 || *s.add(idx) != 0 {
                    failed = true;
                    e.two_string_error(
                        c"E521: Number required: &%s = '%s'".as_ptr().cast(),
                        option,
                        if s.is_null() { e.values().empty } else { s },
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
                let s = value_string(e.values(), tv, buf.as_mut_ptr());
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
                                duplicate(e.values(), s, len)
                            },
                            len,
                        },
                    },
                };
            } else if !tty {
                failed = true;
                (e.values().message)(e.string_required);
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
evaluation!(optval_as_tv, reovim_optval_as_tv, (_e: *const EvaluatorHost, value: OptionValue, numeric_bool: bool) -> Value, {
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
evaluation!(set_option_from_tv, reovim_set_option_from_tv, (e: *const EvaluatorHost, name: *const u8, tv: *mut Value) -> (), {
    // SAFETY: owned option storage is released after set, including error paths.
    unsafe {
        let index = e.option_find(name);
        if index == -1 {
            (e.values().string_error)(e.unknown_option, name);
            return;
        }
        let mut failed = false;
        let value = tv_to_optval(e, tv, index, name, &mut failed);
        if !failed {
            let message = e.option_set(name, index, value);
            if !message.is_null() {
                (e.values().message)(message);
            }
        }
        e.option_free(value);
    }
});
#[repr(C)]
pub struct BufferReference {
    pub(crate) buffer: *mut c_void,
    pub(crate) number: i32,
    pub(crate) free_count: i32,
}
#[repr(C)]
pub struct AutoCommandSave {
    pub(crate) window_index: i32,
    pub(crate) window_handle: i32,
    pub(crate) new_window: i32,
    pub(crate) previous_window: i32,
    pub(crate) buffer: BufferReference,
    pub(crate) tab_dir: *mut u8,
    pub(crate) global_dir: *mut u8,
    pub(crate) visual: bool,
    pub(crate) prompt: i32,
}
#[repr(C)]
pub struct WindowSwitch {
    window: *mut c_void,
    tab: *mut c_void,
    same: bool,
    visual: bool,
}
#[inline]
unsafe fn set_scoped_variable(e: &EvaluatorFrame<'_>, scope: u8, name: *const u8, tv: *mut Value) {
    // SAFETY: prefix buffer has space for scope, ':', the full name and NUL.
    unsafe {
        let len = garray::string_len(name);
        let full = crate::value::expression::evaluator::retired::hosts::xmalloc(len + 3);
        *full = scope;
        *full.add(1) = b':';
        ptr::copy_nonoverlapping(name, full.add(2), len + 1);
        e.set_var(full, len + 2, tv, true);
        (e.values().free)(full.cast());
    }
}
evaluation!(f_setbufvar, reovim_f_setbufvar, (e: *const EvaluatorHost, args: *mut Value, _ret: *mut Value) -> (), {
    // SAFETY: buffer context changes restore after option/variable callbacks, exactly in C order.
    unsafe {
        if e.secure() || !tv_check_str_or_nr(&e.expression, args) {
            return;
        }
        let mut buf = [0u8; 65];
        let name = value_string(e.values(), args.add(1), buf.as_mut_ptr());
        let buffer = (e.value_buffer)(args, false);
        if buffer.is_null() || name.is_null() {
            return;
        }
        if *name == b'&' {
            let mut saved = core::mem::MaybeUninit::<AutoCommandSave>::uninit();
            e.prepare_buffer(saved.as_mut_ptr(), buffer);
            set_option_from_tv(e, name.add(1), args.add(2));
            e.restore_buffer(saved.as_mut_ptr());
        } else {
            let original = *e.current_buffer;
            *e.current_buffer = buffer;
            set_scoped_variable(e, b'b', name, args.add(2));
            *e.current_buffer = original;
        }
    }
});
evaluation!(f_settabvar, reovim_f_settabvar, (e: *const EvaluatorHost, args: *mut Value, _ret: *mut Value) -> (), {
    // SAFETY: saved tabs are restored only if still live after variable callbacks.
    unsafe {
        if e.secure() {
            return;
        }
        let tab = e.find_tab(value_number(e.values(), args, ptr::null_mut()) as i32);
        let mut buf = [0u8; 65];
        let name = value_string(e.values(), args.add(1), buf.as_mut_ptr());
        if name.is_null() || tab.is_null() {
            return;
        }
        let original = *e.current_tab;
        let last = *e.last_tab;
        e.goto_tab(tab, false, false);
        set_scoped_variable(e, b't', name, args.add(2));
        if e.valid_tab(original) {
            e.goto_tab(original, false, false);
            if e.valid_tab(last) {
                *e.last_tab = last;
            }
        }
    }
});
evaluation!(setwinvar, reovim_setwinvar, (e: *const EvaluatorHost, args: *mut Value, offset: i32) -> (), {
    // SAFETY: window switching can fail; the saved switch state is restored whenever a switch was attempted.
    unsafe {
        if e.secure() {
            return;
        }
        let tab = if offset == 1 {
            e.find_tab(value_number(e.values(), args, ptr::null_mut()) as i32)
        } else {
            *e.current_tab
        };
        let win = e.find_window(args.add(offset as usize), tab);
        let mut buf = [0u8; 65];
        let name = value_string(e.values(), args.add(offset as usize + 1), buf.as_mut_ptr());
        let tv = args.add(offset as usize + 2);
        if win.is_null() || name.is_null() {
            return;
        }
        let switch = tab != *e.current_tab || win != *e.current_window;
        let mut saved = core::mem::MaybeUninit::<WindowSwitch>::uninit();
        if !switch || e.switch_window(saved.as_mut_ptr(), win, tab, true) != 0 {
            if *name == b'&' {
                set_option_from_tv(e, name.add(1), tv);
            } else {
                set_scoped_variable(e, b'w', name, tv);
            }
        }
        if switch {
            e.restore_window(saved.as_mut_ptr(), true);
        }
    }
});
evaluation!(get_var_from, reovim_get_var_from, (e: *const EvaluatorHost, name: *const u8, ret: *mut Value, default: *mut Value, scope: i32, tab: *mut c_void, win: *mut c_void, buffer: *mut c_void) -> (), {
    // SAFETY: optional context switching brackets all lookups and restores even when a lookup fails.
    unsafe {
        let mut done = false;
        let change_buffer = !buffer.is_null() && scope == 98;
        *e.emsg_off += 1;
        (*ret).kind = STRING;
        (*ret).data.string = ptr::null_mut();
        if !name.is_null() && !tab.is_null() && !win.is_null() && (scope != 98 || !buffer.is_null())
        {
            let switch = (tab != *e.current_tab || win != *e.current_window) && !change_buffer;
            let mut saved = core::mem::MaybeUninit::<WindowSwitch>::uninit();
            if !switch || e.switch_window(saved.as_mut_ptr(), win, tab, true) != 0 {
                if *name == b'&' && scope != 116 {
                    let original = *e.current_buffer;
                    if change_buffer {
                        *e.current_buffer = buffer;
                    }
                    if *name.add(1) == 0 {
                        let dict = e.buffer_window_options(scope == 98);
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
                    *e.current_buffer = original;
                } else {
                    let target = if scope == 98 {
                        buffer
                    } else if scope == 119 {
                        win
                    } else {
                        tab
                    };
                    if *name == 0 {
                        let item = e.target_item(scope, target);
                        copy_temporary(e.values(), ptr::addr_of!((*item).value), ret);
                        done = true;
                    } else {
                        let dict = e.target_dict(scope, target);
                        let item = find_var_in_ht(
                            e,
                            ptr::addr_of_mut!((*dict).table),
                            scope,
                            name,
                            garray::string_len(name),
                            0,
                        );
                        if !item.is_null() {
                            copy_temporary(e.values(), ptr::addr_of!((*item).value), ret);
                            done = true;
                        }
                    }
                }
            }
            if switch {
                e.restore_window(saved.as_mut_ptr(), true);
            }
        }
        if !done && (*default).kind != UNKNOWN {
            copy_temporary(e.values(), default, ret);
        }
        *e.emsg_off -= 1;
    }
});
evaluation!(getwinvar, reovim_getwinvar, (e: *const EvaluatorHost, args: *mut Value, ret: *mut Value, offset: i32) -> (), {
    // SAFETY: target resolution retains C's tab-number narrowing and checked name conversion.
    unsafe {
        let tab = if offset == 1 {
            e.find_tab(value_number(e.values(), args, ptr::null_mut()) as i32)
        } else {
            *e.current_tab
        };
        let win = e.find_window(args.add(offset as usize), tab);
        let mut buf = [0u8; 65];
        let name = value_string(e.values(), args.add(offset as usize + 1), buf.as_mut_ptr());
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
evaluation!(f_gettabvar, reovim_f_gettabvar, (e: *const EvaluatorHost, args: *mut Value, ret: *mut Value) -> (), {
    // SAFETY: choose firstwin for current or empty tab as C does before scoped lookup.
    unsafe {
        let mut buf = [0u8; 65];
        let name = value_string(e.values(), args.add(1), buf.as_mut_ptr());
        let tab = e.find_tab(value_number(e.values(), args, ptr::null_mut()) as i32);
        let win = if tab.is_null() {
            ptr::null_mut()
        } else {
            let first = e.first_tab_window(tab);
            if tab == *e.current_tab || first.is_null() {
                *e.first_window
            } else {
                first
            }
        };
        get_var_from(e, name, ret, args.add(2), 116, tab, win, ptr::null_mut());
    }
});
evaluation!(f_json_decode, reovim_f_json_decode, (e: *const EvaluatorHost, args: *mut Value, ret: *mut Value) -> (), {
    // SAFETY: list encoding owns a temporary buffer; checked string buffers remain borrowed until decoding finishes.
    unsafe {
        let mut buf = [0u8; 65];
        let mut free = ptr::null_mut();
        let mut len = 0;
        let text;
        if (*args).kind == LIST {
            if !e.encode_list_buffer((*args).data.list, &mut len, &mut free) {
                (e.values().message)(c"E474: Failed to convert list to string".as_ptr().cast());
                return;
            }
            text = if free.is_null() {
                debug_assert_eq!(len, 0);
                e.values().empty
            } else {
                free
            };
        } else {
            let s = value_string(e.values(), args, buf.as_mut_ptr());
            if s.is_null() {
                return;
            }
            text = s;
            len = garray::string_len(s);
        }
        if (e.json_decode)(text, len, ret) == 0 {
            crate::value::expression::evaluator::retired::hosts::reovim_expression_prefix_error(
                c"E474: Failed to parse %.*s".as_ptr().cast(),
                len as i32,
                text,
            );
            (*ret).kind = NUMBER;
            (*ret).data.number = 0;
        }
        debug_assert_ne!((*ret).kind, UNKNOWN);
        (e.values().free)(free.cast());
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
evaluation!(f_msgpackdump, reovim_f_msgpackdump, (e: *const EvaluatorHost, args: *mut Value, ret: *mut Value) -> (), {
    // SAFETY: packer buffer ownership transfers to blob or is released after list encoding.
    unsafe {
        if (*args).kind != LIST {
            (e.values().string_error)(e.list_argument, c"msgpackdump()".as_ptr().cast());
            return;
        }
        let mut packer = e.packer_init();
        let msg = (e.values().translate_text)(c"msgpackdump() argument, index %i".as_ptr().cast());
        let mut buf = [0u8; b"msgpackdump() argument, index \0".len() * 4 + 65];
        let mut index = 0i32;
        let mut item = first((*args).data.list);
        while !item.is_null() {
            e.format_index(buf.as_mut_ptr(), buf.len(), msg, index);
            index = index.wrapping_add(1);
            if parser::encode_messagepack(e, &mut packer, ptr::addr_of_mut!((*item).value), buf.as_ptr()) == 0 {
                break;
            }
            item = (*item).next;
        }
        let data = packer.start;
        let len = packer.position.offset_from(data) as usize;
        let mut namebuf = [0u8; 65];
        let blob = (*args.add(1)).kind != UNKNOWN
            && std::ffi::CStr::from_ptr(
                unchecked_string(e, args.add(1), namebuf.as_mut_ptr()).cast(),
            )
            .to_bytes()
                == b"B";
        if blob {
            let b = blob_alloc_ret(e.values(), ret);
            (*b).array.data = data;
            (*b).array.len = len as i32;
            (*b).array.maxlen = packer.end.offset_from(packer.start) as i32;
        } else {
            let list = list_alloc_ret(e.values(), ret, -3);
            crate::value::expression::evaluator::retired::hosts::encode_list_write(list.cast(), data, len);
            (e.values().free)(data.cast());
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
pub struct Token {
    kind: i32,
    len: u32,
    data: TokenData,
}
#[repr(C)]
pub struct TokenBuffer {
    pending: [u8; 9],
    token: Token,
    position: usize,
    len: usize,
    passthrough: u32,
}
#[repr(C)]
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
#[repr(C)]
pub struct ListReader {
    list: *const List,
    item: *const ListItem,
    offset: usize,
    len: usize,
}
evaluation!(f_msgpackparse, reovim_f_msgpackparse, (e: *const EvaluatorHost, args: *mut Value, ret: *mut Value) -> (), {
    // SAFETY: return list is allocated after validation, and parser kernels append owned complete values.
    unsafe {
        if !matches!((*args).kind, LIST | BLOB) {
            (e.values().string_error)(e.list_blob_argument, c"msgpackparse()".as_ptr().cast());
            return;
        }
        let list = list_alloc_ret(e.values(), ret, -3);
        if (*args).kind == LIST {
            msgpackparse_unpack_list(e, (*args).data.list, list);
        } else {
            msgpackparse_unpack_blob(e, (*args).data.blob, list);
        }
    }
});
evaluation!(emsg_mpack_error, reovim_emsg_mpack_error, (e: *const EvaluatorHost, status: i32) -> (), {
    // SAFETY: only documented parser failures produce diagnostics; other statuses are ignored.
    unsafe {
        let detail = match status {
            2 => c"Failed to parse msgpack string",
            1 => c"Incomplete msgpack string",
            3 => c"object was too deep to unpack",
            _ => return,
        };
        (e.values().string_error)(e.invarg, detail.as_ptr().cast());
    }
});
evaluation!(msgpackparse_unpack_blob, reovim_msgpackparse_unpack_blob, (e: *const EvaluatorHost, blob: *const Blob, output: *mut List) -> (), {
    // SAFETY: input spans remain live through external msgpack parsing, then complete value ownership moves to the output.
    unsafe {
        let len = blob_len(blob);
        if len == 0 {
            return;
        }
        let mut data = (*blob).array.data.cast_const();
        let mut remaining = len as usize;
        while remaining != 0 {
            let mut tv = core::mem::MaybeUninit::<Value>::uninit();
            let status = (e.unpack_value)(&mut data, &mut remaining, tv.as_mut_ptr());
            if status != 0 {
                emsg_mpack_error(e, status);
                return;
            }
            list_append_owned(e.values(), output, tv.assume_init());
        }
    }
});
evaluation!(msgpackparse_unpack_list, reovim_msgpackparse_unpack_list, (e: *const EvaluatorHost, list: *const List, output: *mut List) -> (), {
    // SAFETY: parser and token storage stay on the stack; partial read/parse states retain the same compaction and cleanup branches.
    unsafe {
        if list_len(list) == 0 {
            return;
        }
        if (*first(list)).value.kind != STRING {
            (e.values().string_error)(e.invarg, c"List item is not a string".as_ptr().cast());
            return;
        }
        let mut reader = e.list_reader_init(list);
        let buffer = e.alloc_block();
        let mut size = 0usize;
        let mut current = Value {
            kind: UNKNOWN,
            lock: 0,
            data: Payload { number: 0 },
        };
        let mut parser = core::mem::MaybeUninit::<MpackParser>::uninit();
        (e.parser_init)(parser.as_mut_ptr(), 0);
        (*parser.as_mut_ptr()).data.pointer = ptr::addr_of_mut!(current).cast();
        let mut status = 0;
        let mut read_failed = false;
        loop {
            let mut read = 0;
            let result = e.list_read(&mut reader, buffer.add(size), 4096 - size, &mut read);
            if result == 0 {
                (e.values().string_error)(e.invarg, c"List item is not a string".as_ptr().cast());
                read_failed = true;
                break;
            }
            size += read;
            let mut p = buffer.cast_const();
            while size != 0 {
                status = (e.parse_value)(parser.as_mut_ptr(), &mut p, &mut size);
                if status == 0 {
                    list_append_owned(e.values(), output, current);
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
            (e.parser_error_free)(parser.as_mut_ptr());
            emsg_mpack_error(e, status);
        }
        e.free_block(buffer);
    }
});
evaluation!(f_get, reovim_f_get, (e: *const EvaluatorHost, args: *mut Value, ret: *mut Value) -> (), {
    // SAFETY: preserve default precedence, partial identity and owning argument-array copies.
    unsafe {
        let mut source = ptr::null_mut();
        match (*args).kind {
            BLOB => {
                let mut error = false;
                let mut idx = value_number(e.values(), args.add(1), &mut error) as i32;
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
                    let idx = value_number(e.values(), args.add(1), &mut error) as i32;
                    let item = list_find(e.values(), l, idx);
                    if !error && !item.is_null() {
                        source = ptr::addr_of_mut!((*item).value);
                    }
                }
            }
            DICT => {
                let d = (*args).data.dict;
                if !d.is_null() {
                    let mut buf = [0u8; 65];
                    let name = unchecked_string(e, args.add(1), buf.as_mut_ptr());
                    let item = dict_find(e.values(), d, name, -1);
                    if !item.is_null() {
                        source = ptr::addr_of_mut!((*item).value);
                    }
                }
            }
            FUNC | PARTIAL => {
                let mut temporary = core::mem::MaybeUninit::<Partial>::zeroed();
                let partial = if (*args).kind == PARTIAL {
                    (*args).data.pointer.cast::<Partial>()
                } else {
                    (*temporary.as_mut_ptr()).name = (*args).data.string;
                    temporary.as_mut_ptr()
                };
                if !partial.is_null() {
                    let mut buf = [0u8; 65];
                    let what = unchecked_string(e, args.add(1), buf.as_mut_ptr());
                    let bytes = std::ffi::CStr::from_ptr(what.cast()).to_bytes();
                    let mut is_dict = false;
                    match bytes {
                        b"func" | b"name" => {
                            let mut name = partial_name(e, partial).cast_const();
                            (*ret).kind = if *what == b'f' { FUNC } else { STRING };
                            if (*ret).kind == FUNC {
                                (e.values().func_ref)(name);
                            }
                            if *what == b'n'
                                && (*partial).name.is_null()
                                && !(*partial).func.is_null()
                            {
                                name = e.printable_function((*partial).func);
                            }
                            (*ret).data.string =
                                duplicate(e.values(), name, garray::string_len(name));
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
                            let list = list_alloc_ret(e.values(), ret, (*partial).argc as isize);
                            for i in 0..(*partial).argc {
                                list_append_tv(e.values(), list, (*partial).argv.add(i as usize));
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
                            dict_alloc_ret(e.values(), ret);
                            let dict = (*ret).data.dict;
                            let supplied = (*partial).argc;
                            if supplied >= required.wrapping_add(optional) {
                                required = 0;
                                optional = 0;
                            } else if supplied > required {
                                optional = optional.wrapping_sub(supplied.wrapping_sub(required));
                                required = 0;
                            } else {
                                required = required.wrapping_sub(supplied);
                            }
                            dict_add_nr(
                                e.values(),
                                dict,
                                c"required".as_ptr().cast(),
                                8,
                                i64::from(required),
                            );
                            dict_add_nr(
                                e.values(),
                                dict,
                                c"optional".as_ptr().cast(),
                                8,
                                i64::from(optional),
                            );
                            dict_add_bool(
                                e.values(),
                                dict,
                                c"varargs".as_ptr().cast(),
                                7,
                                i32::from(varargs),
                            );
                        }
                        _ => {
                            (e.values().string_error)(e.invarg, what);
                        }
                    }
                    if !is_dict {
                        return;
                    }
                }
            }
            _ => {
                (e.values().string_error)(e.list_dict_blob, c"get()".as_ptr().cast());
            }
        }
        if source.is_null() {
            if (*args.add(2)).kind != UNKNOWN {
                copy_temporary(e.values(), args.add(2), ret);
            }
        } else {
            copy_temporary(e.values(), source, ret);
        }
    }
});
evaluation!(common_function, reovim_common_function, (e: *const EvaluatorHost, args: *mut Value, ret: *mut Value, funcref: bool) -> (), {
    // SAFETY: partials acquire independent copied argument, dict and function references; all owned names are balanced.
    unsafe {
        let mut arg_partial = ptr::null_mut();
        let mut string = false;
        let mut buf = [0u8; 65];
        let mut name = match (*args).kind {
            FUNC => (*args).data.string,
            PARTIAL if !(*args).data.pointer.is_null() => {
                arg_partial = (*args).data.pointer.cast::<Partial>();
                partial_name(e, arg_partial)
            }
            _ => {
                string = true;
                unchecked_string(e, args, buf.as_mut_ptr()).cast_mut()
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
            translated = e.save_function(&mut p, false, 15);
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
                unchecked_string(e, args, buf.as_mut_ptr())
            } else {
                name
            };
            (e.values().string_error)(e.invarg, detail);
        } else if !translated.is_null()
            && if funcref {
                e.find_function(translated).is_null()
            } else {
                !e.translated_exists(translated)
            }
        {
            (e.values().string_error)(c"E700: Unknown function: %s".as_ptr().cast(), name);
        } else {
            let bytes = std::ffi::CStr::from_ptr(name.cast()).to_bytes();
            let owned = if bytes.starts_with(b"s:") || bytes.starts_with(b"<SID>") {
                e.scriptlocal_name(name)
            } else {
                duplicate(e.values(), name, bytes.len())
            };
            let mut dict_index = 0;
            let mut arg_index = 0;
            let mut list = ptr::null_mut();
            let mut valid = true;
            if (*args.add(1)).kind != UNKNOWN {
                if (*args.add(2)).kind != UNKNOWN {
                    arg_index = 1;
                    dict_index = 2;
                } else if (*args.add(1)).kind == DICT {
                    dict_index = 1;
                } else {
                    arg_index = 1;
                }
                if dict_index > 0 {
                    if tv_check_for_dict_arg(&e.expression, args, dict_index) == 0 {
                        valid = false;
                    } else if (*args.add(dict_index as usize)).data.dict.is_null() {
                        dict_index = 0;
                    }
                }
                if valid && arg_index > 0 {
                    if (*args.add(arg_index as usize)).kind != LIST {
                        (e.values().message)(
                            c"E923: Second argument of function() must be a list or a dict"
                                .as_ptr()
                                .cast(),
                        );
                        valid = false;
                    } else {
                        list = (*args.add(arg_index as usize)).data.list;
                        let len = list_len(list);
                        if len == 0 {
                            arg_index = 0;
                        } else if len > 20 {
                            e.function_error(e.too_many_args, name);
                            valid = false;
                        }
                    }
                }
            }
            if !valid {
                (e.values().free)(owned.cast());
            } else if dict_index > 0 || arg_index > 0 || !arg_partial.is_null() || funcref {
                let partial = (e.values().calloc)(1, size_of::<Partial>()).cast::<Partial>();
                if arg_index > 0 || (!arg_partial.is_null() && (*arg_partial).argc > 0) {
                    let old = if arg_partial.is_null() {
                        0
                    } else {
                        (*arg_partial).argc
                    };
                    let len = list_len(list);
                    (*partial).argc = old.wrapping_add(len);
                    (*partial).argv =
                        (e.values().malloc)(size_of::<Value>() * (*partial).argc as usize).cast();
                    let mut index = 0;
                    while index < old {
                        copy_temporary(
                            e.values(),
                            (*arg_partial).argv.add(index as usize),
                            (*partial).argv.add(index as usize),
                        );
                        index += 1;
                    }
                    if len > 0 {
                        let mut item = first(list);
                        while !item.is_null() {
                            copy_temporary(
                                e.values(),
                                ptr::addr_of!((*item).value),
                                (*partial).argv.add(index as usize),
                            );
                            index += 1;
                            item = (*item).next;
                        }
                    }
                }
                if dict_index > 0 {
                    (*partial).dict = (*args.add(dict_index as usize)).data.dict;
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
                    e.function_ref((*partial).func);
                    (e.values().free)(owned.cast());
                } else if funcref {
                    (*partial).func = e.find_function(translated);
                    e.function_ref((*partial).func);
                    (e.values().free)(owned.cast());
                } else {
                    (*partial).name = owned;
                    (e.values().func_ref)(owned);
                }
                (*ret).kind = PARTIAL;
                (*ret).data.pointer = partial.cast();
            } else {
                (*ret).kind = FUNC;
                (*ret).data.string = owned;
                (e.values().func_ref)(owned);
            }
        }
        (e.values().free)(translated.cast());
    }
});
evaluation!(f_split, reovim_f_split, (e: *const EvaluatorHost, args: *mut Value, ret: *mut Value) -> (), {
    // SAFETY: regex buffer stays live while advancing zero-width matches by graphemes; cpoptions always restores.
    unsafe {
        let saved = *e.cpoptions;
        *e.cpoptions = e.empty_option;
        let mut buf = [0u8; 65];
        let mut patbuf = [0u8; 65];
        let mut text = unchecked_string(e, args, buf.as_mut_ptr());
        let mut pattern = ptr::null();
        let mut error = false;
        let mut keep = false;
        if (*args.add(1)).kind != UNKNOWN {
            pattern = value_string(e.values(), args.add(1), patbuf.as_mut_ptr());
            if pattern.is_null() {
                error = true;
            }
            if (*args.add(2)).kind != UNKNOWN {
                keep = e.bool_check(args.add(2), &mut error) != 0;
            }
        }
        if pattern.is_null() || *pattern == 0 {
            pattern = c"[\\x01- ]\\+".as_ptr().cast();
        }
        let list = list_alloc_ret(e.values(), ret, -3);
        if !error {
            let program = e.regex_compile(pattern, 3);
            if !program.is_null() {
                let mut reg = RegMatch {
                    program,
                    start: [ptr::null_mut(); 10],
                    end: [ptr::null_mut(); 10],
                    column: 0,
                    ignorecase: false,
                };
                let mut column = 0;
                while *text != 0 || keep {
                    let matches = *text != 0 && e.regex_exec(&mut reg, text, column);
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
                        list_append_string(e.values(), list, text, end.offset_from(text));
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
                e.regex_free(reg.program);
            }
        }
        *e.cpoptions = saved;
    }
});
#[inline]
unsafe fn submatches(e: &EvaluatorFrame<'_>, args: *const Value, index: usize) -> Result<bool, ()> {
    // SAFETY: optional dict key accepts BOOL exclusively, unlike general numeric truth conversion.
    unsafe {
        if (*args.add(index)).kind != UNKNOWN {
            let dict = (*args.add(index)).data.dict;
            if !dict.is_null() {
                let item = dict_find(e.values(), dict, c"submatches".as_ptr().cast(), 10);
                if !item.is_null() {
                    if (*item).value.kind != BOOL {
                        (e.values().string_error)(
                            e.invalid_argument_value,
                            c"submatches".as_ptr().cast(),
                        );
                        return Err(());
                    }
                    return Ok((*item).value.data.small == 1);
                }
            }
        }
        Ok(false)
    }
}
evaluation!(get_matches_in_str, reovim_get_matches_in_str, (e: *const EvaluatorHost, text: *const u8, reg: *mut RegMatch, output: *mut List, index: i32, submatches: bool, buffer: bool) -> (), {
    // SAFETY: match pointers borrow text; dictionaries and submatch lists transfer retained ownership to output.
    unsafe {
        let len = garray::string_len(text);
        let mut start = 0i32;
        loop {
            if !e.regex_exec(reg, text, start) {
                break;
            }
            let dict = dict_alloc(e.values());
            list_append_dict(e.values(), output, dict);
            let key = if buffer { c"lnum" } else { c"idx" };
            dict_add_nr(
                e.values(),
                dict,
                key.as_ptr().cast(),
                key.to_bytes().len(),
                i64::from(index),
            );
            dict_add_nr(
                e.values(),
                dict,
                c"byteidx".as_ptr().cast(),
                7,
                i64::from((*reg).start[0].offset_from(text) as i32),
            );
            dict_add_str_len(
                e.values(),
                dict,
                c"text".as_ptr().cast(),
                4,
                (*reg).start[0],
                (*reg).end[0].offset_from((*reg).start[0]) as i32,
            );
            if submatches {
                let list = list_alloc(e.values(), 9);
                dict_add_list(e.values(), dict, c"submatches".as_ptr().cast(), 10, list);
                for i in 1..10 {
                    if (*reg).end[i].is_null() {
                        list_append_string(e.values(), list, e.values().empty, 0);
                    } else {
                        list_append_string(
                            e.values(),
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
evaluation!(f_matchstrlist, reovim_f_matchstrlist, (e: *const EvaluatorHost, args: *mut Value, ret: *mut Value) -> (), {
    // SAFETY: validation precedes option override; list traversal preserves original index gaps for nonstring items.
    unsafe {
        (*ret).data.number = -1;
        let output = list_alloc_ret(e.values(), ret, -1);
        if tv_check_for_list_arg(&e.expression, args, 0) == 0
            || tv_check_for_string_arg(&e.expression, args, 1) == 0
            || ((*args.add(2)).kind != UNKNOWN
                && tv_check_for_dict_arg(&e.expression, args, 2) == 0)
        {
            return;
        }
        let list = (*args).data.list;
        if list.is_null() {
            return;
        }
        let mut buf = [0u8; 65];
        let pattern = value_string(e.values(), args.add(1), buf.as_mut_ptr());
        if pattern.is_null() {
            return;
        }
        let saved = *e.cpoptions;
        *e.cpoptions = e.empty_option;
        let program = e.regex_compile(pattern, 3);
        if !program.is_null() {
            let mut reg = core::mem::MaybeUninit::<RegMatch>::uninit();
            (*reg.as_mut_ptr()).program = program;
            (*reg.as_mut_ptr()).ignorecase = *e.ignorecase != 0;
            if let Ok(sub) = submatches(e, args, 2) {
                let mut index = 0i32;
                let mut item = first(list);
                while !item.is_null() {
                    let value = ptr::addr_of!((*item).value);
                    if (*value).kind == STRING && !(*value).data.string.is_null() {
                        get_matches_in_str(
                            e,
                            (*value).data.string,
                            reg.as_mut_ptr(),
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
            e.regex_free((*reg.as_ptr()).program);
        }
        *e.cpoptions = saved;
    }
});
evaluation!(f_matchbufline, reovim_f_matchbufline, (e: *const EvaluatorHost, args: *mut Value, ret: *mut Value) -> (), {
    // SAFETY: validate loaded buffer and line bounds before compiling; match results retain byte indexes and submatch ownership.
    unsafe {
        (*ret).data.number = -1;
        let output = list_alloc_ret(e.values(), ret, -1);
        if e.check_buffer_arg(args, 0) == 0
            || tv_check_for_string_arg(&e.expression, args, 1) == 0
            || e.check_lnum_arg(args, 2) == 0
            || e.check_lnum_arg(args, 3) == 0
            || ((*args.add(4)).kind != UNKNOWN
                && tv_check_for_dict_arg(&e.expression, args, 4) == 0)
        {
            return;
        }
        let before = *e.expression.did_emsg;
        let buffer = (e.value_buffer)(args, false);
        if buffer.is_null() {
            if *e.expression.did_emsg == before {
                let mut buf = [0u8; 65];
                (e.values().string_error)(
                    e.invalid_buffer_name,
                    unchecked_string(e, args, buf.as_mut_ptr()),
                );
            }
            return;
        }
        if !e.buffer_loaded(buffer) {
            (e.values().message)(e.buffer_not_loaded);
            return;
        }
        let mut buf = [0u8; 65];
        let pattern = unchecked_string(e, args.add(1), buf.as_mut_ptr());
        let before = *e.expression.did_emsg;
        let mut start = tv_get_lnum_buf(&e.expression, args.add(2), buffer);
        if *e.expression.did_emsg > before {
            return;
        }
        if start < 1 {
            (e.values().string_error)(e.invalid_argument_value, c"lnum".as_ptr().cast());
            return;
        }
        let mut end = tv_get_lnum_buf(&e.expression, args.add(3), buffer);
        if *e.expression.did_emsg > before {
            return;
        }
        if end < 1 || end < start {
            (e.values().string_error)(e.invalid_argument_value, c"end_lnum".as_ptr().cast());
            return;
        }
        end = end.min(crate::value::expression::evaluator::retired::hosts::reovim_expression_line_count(buffer) as i32);
        let Ok(sub) = submatches(e, args, 4) else {
            return;
        };
        let saved = *e.cpoptions;
        *e.cpoptions = e.empty_option;
        let program = e.regex_compile(pattern, 3);
        if !program.is_null() {
            let mut reg = core::mem::MaybeUninit::<RegMatch>::uninit();
            (*reg.as_mut_ptr()).program = program;
            (*reg.as_mut_ptr()).ignorecase = *e.ignorecase != 0;
            while start <= end {
                let text = e.get_buffer_line(buffer, start);
                get_matches_in_str(e, text, reg.as_mut_ptr(), output, start, sub, true);
                start = start.wrapping_add(1);
            }
            e.regex_free((*reg.as_ptr()).program);
        }
        *e.cpoptions = saved;
    }
});
evaluation!(find_some_match, reovim_find_some_match, (e: *const EvaluatorHost, args: *mut Value, ret: *mut Value, kind: i32) -> (), {
    // SAFETY: selected regex pointers borrow live input/encoded item storage; all option overrides and owned temporaries restore on exit.
    unsafe {
        let saved = *e.cpoptions;
        *e.cpoptions = e.empty_option;
        (*ret).data.number = -1;
        match kind {
            2 => {
                list_alloc_ret(e.values(), ret, -3);
            }
            4 => {
                let list = list_alloc_ret(e.values(), ret, 4);
                list_append_string(e.values(), list, e.values().empty, 0);
                for _ in 0..3 {
                    list_append_number(e.values(), list, -1);
                }
            }
            3 => {
                (*ret).kind = STRING;
                (*ret).data.string = ptr::null_mut();
            }
            _ => {}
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
            if (*args).kind == LIST {
                list = (*args).data.list;
                if list.is_null() {
                    break 'work;
                }
                item = first(list);
                text = ptr::null();
                expr = ptr::null();
            } else {
                text = unchecked_string(e, args, textbuf.as_mut_ptr());
                expr = text;
                len = garray::string_len(text) as i64;
            }
            let pattern = value_string(e.values(), args.add(1), patbuf.as_mut_ptr());
            if pattern.is_null() {
                break 'work;
            }
            let mut column = 0i32;
            let mut nth = 1i64;
            if (*args.add(2)).kind != UNKNOWN {
                let mut error = false;
                let mut start = value_number(e.values(), args.add(2), &mut error);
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
                    item = list_find(e.values(), list, index);
                } else {
                    if start < 0 {
                        start = 0;
                    }
                    if start > len {
                        break 'work;
                    }
                    if (*args.add(3)).kind != UNKNOWN {
                        column = start as i32;
                    } else {
                        text = text.add(start as usize);
                        len -= start;
                    }
                }
                if (*args.add(3)).kind != UNKNOWN {
                    nth = value_number(e.values(), args.add(3), &mut error);
                }
                if error {
                    break 'work;
                }
            }
            let program = e.regex_compile(pattern, 3);
            if program.is_null() {
                break 'work;
            }
            let mut reg = core::mem::MaybeUninit::<RegMatch>::uninit();
            (*reg.as_mut_ptr()).program = program;
            (*reg.as_mut_ptr()).ignorecase = *e.ignorecase != 0;
            let regp = reg.as_mut_ptr();
            let mut matched;
            loop {
                if !list.is_null() {
                    if item.is_null() {
                        matched = false;
                        break;
                    }
                    (e.values().free)(free.cast());
                    free = parser::encode_tv2echo(e,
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
                matched = e.regex_exec(regp, text, column);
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
                    let begin = (*regp).start[0];
                    column = begin.add(cluster(&e.expression, begin)).offset_from(text) as i32;
                    if column > len as i32 || text.offset(column as isize) <= begin.cast_const() {
                        matched = false;
                        break;
                    }
                }
            }
            if matched {
                match kind {
                    4 => {
                        let output = (*ret).data.list;
                        let first = first(output);
                        let second = (*first).next;
                        let third = (*second).next;
                        let fourth = (*third).next;
                        (e.values().free)((*first).value.data.string.cast());
                        let begin = (*regp).start[0];
                        let end = (*regp).end[0];
                        (*first).value.data.string =
                            duplicate(e.values(), begin, end.offset_from(begin) as usize);
                        (*third).value.data.number = begin.offset_from(expr) as i64;
                        (*fourth).value.data.number = end.offset_from(expr) as i64;
                        if !list.is_null() {
                            (*second).value.data.number = i64::from(index);
                        }
                    }
                    2 => {
                        for i in 0..10 {
                            let end = (*regp).end[i];
                            if end.is_null() {
                                list_append_string(e.values(), (*ret).data.list, ptr::null(), 0);
                            } else {
                                let start = (*regp).start[i];
                                list_append_string(
                                    e.values(),
                                    (*ret).data.list,
                                    start,
                                    end.offset_from(start),
                                );
                            }
                        }
                    }
                    3 => {
                        if !list.is_null() {
                            copy_temporary(e.values(), ptr::addr_of!((*item).value), ret);
                        } else {
                            let start = (*regp).start[0];
                            (*ret).data.string = duplicate(
                                e.values(),
                                start,
                                (*regp).end[0].offset_from(start) as usize,
                            );
                        }
                    }
                    _ => {
                        (*ret).data.number = if !list.is_null() {
                            i64::from(index)
                        } else {
                            let matchp = if kind == 0 {
                                (*regp).start[0]
                            } else {
                                (*regp).end[0]
                            };
                            (matchp.offset_from(text) as i64)
                                .wrapping_add(text.offset_from(expr) as i64)
                        };
                    }
                }
            }
            e.regex_free((*regp).program);
        }
        if kind == 4 && list.is_null() && !(*ret).data.list.is_null() {
            let output = (*ret).data.list;
            list_item_remove(e.values(), output, (*first(output)).next);
        }
        (e.values().free)(free.cast());
        *e.cpoptions = saved;
    }
});

/// # Safety
/// out is writable for capacity entries whenever capacity covers the layout.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_evaluator_layout(out: *mut usize, capacity: usize) -> usize {
    const LAYOUT: &[usize] = &[
        size_of::<EvalArg>(),
        core::mem::align_of::<EvalArg>(),
        offset_of!(EvalArg, flags),
        offset_of!(EvalArg, getline),
        offset_of!(EvalArg, cookie),
        offset_of!(EvalArg, tofree),
        size_of::<EvaluatorHost>(),
        offset_of!(EvaluatorHost, continuation),
        core::mem::align_of::<EvaluatorHost>(),
        offset_of!(EvaluatorHost, window_owner),
        offset_of!(EvaluatorHost, expression),
        offset_of!(EvaluatorHost, compat_table),
        offset_of!(EvaluatorHost, global_dict),
        offset_of!(EvaluatorHost, vim_dict),
        offset_of!(EvaluatorHost, script_id),
        offset_of!(EvaluatorHost, script_count),
        offset_of!(EvaluatorHost, script_dict),
        offset_of!(EvaluatorHost, resolve_context),
        offset_of!(EvaluatorHost, new_script),
        offset_of!(EvaluatorHost, script_anonymous),
        offset_of!(EvaluatorHost, script_lua),
        offset_of!(EvaluatorHost, autoload),
        offset_of!(EvaluatorHost, sandbox),
        offset_of!(EvaluatorHost, illvar),
        offset_of!(EvaluatorHost, fixed_var),
        offset_of!(EvaluatorHost, readonly_var),
        offset_of!(EvaluatorHost, sandbox_var),
        offset_of!(EvaluatorHost, search_direction),
        offset_of!(EvaluatorHost, no_hlsearch),
        offset_of!(EvaluatorHost, redraw_some),
        offset_of!(EvaluatorHost, command_sourcing),
        offset_of!(EvaluatorHost, aborting),
        offset_of!(EvaluatorHost, ignorecase),
        offset_of!(EvaluatorHost, emsg_skip),
        offset_of!(EvaluatorHost, textlock),
        offset_of!(EvaluatorHost, invexpr),
        offset_of!(EvaluatorHost, trailing_arg),
        offset_of!(EvaluatorHost, index_funcref),
        offset_of!(EvaluatorHost, index_float),
        offset_of!(EvaluatorHost, index_special),
        offset_of!(EvaluatorHost, stray_curly),
        offset_of!(EvaluatorHost, expand_env),
        offset_of!(EvaluatorHost, emsg_off),
        offset_of!(EvaluatorHost, evaluate_context),
        offset_of!(EvaluatorHost, list_end),
        offset_of!(EvaluatorHost, compare_string),
        offset_of!(EvaluatorHost, cpoptions),
        offset_of!(EvaluatorHost, empty_option),
        offset_of!(EvaluatorHost, gc),
        offset_of!(EvaluatorHost, double_semicolon),
        offset_of!(EvaluatorHost, invarg),
        offset_of!(EvaluatorHost, callback_depth),
        offset_of!(EvaluatorHost, max_callback_depth),
        offset_of!(EvaluatorHost, lua_callback),
        offset_of!(EvaluatorHost, lua_table),
        offset_of!(EvaluatorHost, lua_register_table),
        offset_of!(EvaluatorHost, empty_func),
        offset_of!(EvaluatorHost, command_recursive),
        offset_of!(EvaluatorHost, builtin),
        offset_of!(EvaluatorHost, too_many_args),
        offset_of!(EvaluatorHost, too_few_args),
        offset_of!(EvaluatorHost, need_clear_eos),
        offset_of!(EvaluatorHost, lua_exists),
        offset_of!(EvaluatorHost, command_exists),
        offset_of!(EvaluatorHost, autocmd_supported),
        offset_of!(EvaluatorHost, autocmd_exists),
        offset_of!(EvaluatorHost, lua_eval),
        offset_of!(EvaluatorHost, unknown_func),
        offset_of!(EvaluatorHost, random),
        offset_of!(EvaluatorHost, function_completion),
        offset_of!(EvaluatorHost, command_lock),
        offset_of!(EvaluatorHost, item_lock),
        offset_of!(EvaluatorHost, lock_unlock),
        offset_of!(EvaluatorHost, option_tty),
        offset_of!(EvaluatorHost, option_type),
        offset_of!(EvaluatorHost, option_func),
        offset_of!(EvaluatorHost, unknown_option),
        offset_of!(EvaluatorHost, string_required),
        offset_of!(EvaluatorHost, current_buffer),
        offset_of!(EvaluatorHost, current_window),
        offset_of!(EvaluatorHost, current_tab),
        offset_of!(EvaluatorHost, last_tab),
        offset_of!(EvaluatorHost, first_window),
        offset_of!(EvaluatorHost, value_buffer),
        offset_of!(EvaluatorHost, json_decode),
        offset_of!(EvaluatorHost, list_argument),
        offset_of!(EvaluatorHost, list_blob_argument),
        offset_of!(EvaluatorHost, parser_init),
        offset_of!(EvaluatorHost, unpack_value),
        offset_of!(EvaluatorHost, parse_value),
        offset_of!(EvaluatorHost, parser_error_free),
        offset_of!(EvaluatorHost, list_dict_blob),
        offset_of!(EvaluatorHost, invalid_argument_value),
        offset_of!(EvaluatorHost, invalid_buffer_name),
        offset_of!(EvaluatorHost, buffer_not_loaded),
        size_of::<FuncExec>(),
        core::mem::align_of::<FuncExec>(),
        offset_of!(FuncExec, argv_func),
        offset_of!(FuncExec, firstline),
        offset_of!(FuncExec, lastline),
        offset_of!(FuncExec, doesrange),
        offset_of!(FuncExec, evaluate),
        offset_of!(FuncExec, partial),
        offset_of!(FuncExec, selfdict),
        offset_of!(FuncExec, basetv),
        offset_of!(FuncExec, found_var),
        size_of::<RegMatch>(),
        core::mem::align_of::<RegMatch>(),
        offset_of!(RegMatch, program),
        offset_of!(RegMatch, start),
        offset_of!(RegMatch, end),
        offset_of!(RegMatch, column),
        offset_of!(RegMatch, ignorecase),
        size_of::<CallbackReader>(),
        core::mem::align_of::<CallbackReader>(),
        offset_of!(CallbackReader, callback),
        offset_of!(CallbackReader, dict),
        offset_of!(CallbackReader, buffer),
        offset_of!(CallbackReader, eof),
        offset_of!(CallbackReader, buffered),
        offset_of!(CallbackReader, forward_error),
        offset_of!(CallbackReader, kind),
        size_of::<BuiltinData>(),
        core::mem::align_of::<BuiltinData>(),
        offset_of!(BuiltinData, float),
        offset_of!(BuiltinData, handler),
        offset_of!(BuiltinData, null),
        size_of::<Builtin>(),
        core::mem::align_of::<Builtin>(),
        offset_of!(Builtin, name),
        offset_of!(Builtin, min),
        offset_of!(Builtin, max),
        offset_of!(Builtin, base),
        offset_of!(Builtin, fast),
        offset_of!(Builtin, function),
        offset_of!(Builtin, data),
        size_of::<ListLineCookie>(),
        core::mem::align_of::<ListLineCookie>(),
        offset_of!(ListLineCookie, list),
        offset_of!(ListLineCookie, item),
        size_of::<Position>(),
        core::mem::align_of::<Position>(),
        offset_of!(Position, line),
        offset_of!(Position, column),
        offset_of!(Position, added),
        size_of::<RandomState>(),
        core::mem::align_of::<RandomState>(),
        offset_of!(RandomState, words),
        offset_of!(RandomState, initialized),
        size_of::<LValue>(),
        core::mem::align_of::<LValue>(),
        offset_of!(LValue, name),
        offset_of!(LValue, len),
        offset_of!(LValue, expanded),
        offset_of!(LValue, tv),
        offset_of!(LValue, item),
        offset_of!(LValue, list),
        offset_of!(LValue, range),
        offset_of!(LValue, empty_end),
        offset_of!(LValue, first),
        offset_of!(LValue, last),
        offset_of!(LValue, dict),
        offset_of!(LValue, dict_item),
        offset_of!(LValue, key),
        offset_of!(LValue, blob),
        size_of::<NativeString>(),
        core::mem::align_of::<NativeString>(),
        offset_of!(NativeString, data),
        offset_of!(NativeString, len),
        size_of::<OptionData>(),
        core::mem::align_of::<OptionData>(),
        offset_of!(OptionData, boolean),
        offset_of!(OptionData, number),
        offset_of!(OptionData, string),
        size_of::<OptionValue>(),
        core::mem::align_of::<OptionValue>(),
        offset_of!(OptionValue, kind),
        offset_of!(OptionValue, data),
        size_of::<BufferReference>(),
        core::mem::align_of::<BufferReference>(),
        offset_of!(BufferReference, buffer),
        offset_of!(BufferReference, number),
        offset_of!(BufferReference, free_count),
        size_of::<AutoCommandSave>(),
        core::mem::align_of::<AutoCommandSave>(),
        offset_of!(AutoCommandSave, window_index),
        offset_of!(AutoCommandSave, window_handle),
        offset_of!(AutoCommandSave, new_window),
        offset_of!(AutoCommandSave, previous_window),
        offset_of!(AutoCommandSave, buffer),
        offset_of!(AutoCommandSave, tab_dir),
        offset_of!(AutoCommandSave, global_dir),
        offset_of!(AutoCommandSave, visual),
        offset_of!(AutoCommandSave, prompt),
        size_of::<WindowSwitch>(),
        core::mem::align_of::<WindowSwitch>(),
        offset_of!(WindowSwitch, window),
        offset_of!(WindowSwitch, tab),
        offset_of!(WindowSwitch, same),
        offset_of!(WindowSwitch, visual),
        size_of::<PackerBuffer>(),
        core::mem::align_of::<PackerBuffer>(),
        offset_of!(PackerBuffer, start),
        offset_of!(PackerBuffer, position),
        offset_of!(PackerBuffer, end),
        offset_of!(PackerBuffer, data),
        offset_of!(PackerBuffer, number),
        offset_of!(PackerBuffer, flush),
        size_of::<MpackData>(),
        core::mem::align_of::<MpackData>(),
        offset_of!(MpackData, pointer),
        offset_of!(MpackData, unsigned),
        offset_of!(MpackData, signed),
        offset_of!(MpackData, float),
        size_of::<TokenData>(),
        core::mem::align_of::<TokenData>(),
        offset_of!(TokenData, value),
        offset_of!(TokenData, chunk),
        offset_of!(TokenData, extension),
        size_of::<Token>(),
        core::mem::align_of::<Token>(),
        offset_of!(Token, kind),
        offset_of!(Token, len),
        offset_of!(Token, data),
        size_of::<TokenBuffer>(),
        core::mem::align_of::<TokenBuffer>(),
        offset_of!(TokenBuffer, pending),
        offset_of!(TokenBuffer, token),
        offset_of!(TokenBuffer, position),
        offset_of!(TokenBuffer, len),
        offset_of!(TokenBuffer, passthrough),
        size_of::<MpackNode>(),
        core::mem::align_of::<MpackNode>(),
        offset_of!(MpackNode, token),
        offset_of!(MpackNode, position),
        offset_of!(MpackNode, key_visited),
        offset_of!(MpackNode, data),
        size_of::<MpackParser>(),
        core::mem::align_of::<MpackParser>(),
        offset_of!(MpackParser, data),
        offset_of!(MpackParser, size),
        offset_of!(MpackParser, capacity),
        offset_of!(MpackParser, status),
        offset_of!(MpackParser, exiting),
        offset_of!(MpackParser, buffer),
        offset_of!(MpackParser, items),
        size_of::<ListReader>(),
        core::mem::align_of::<ListReader>(),
        offset_of!(ListReader, list),
        offset_of!(ListReader, item),
        offset_of!(ListReader, offset),
        offset_of!(ListReader, len),
    ];
    if capacity >= LAYOUT.len() {
        // SAFETY: caller provides the declared writable capacity.
        unsafe {
            ptr::copy_nonoverlapping(LAYOUT.as_ptr(), out, LAYOUT.len());
        }
    }
    LAYOUT.len()
}

pub mod builtins;

impl EvaluatorHost {
    #[inline]
    pub(crate) unsafe fn find_tab(&self, a0: i32) -> *mut c_void {
        unsafe { crate::value::window::reovim_find_tabpage(a0, self.window_owner) }
    }
    #[inline]
    pub(crate) unsafe fn valid_tab(&self, a0: *mut c_void) -> bool {
        unsafe { crate::value::window::reovim_valid_tabpage(a0, self.window_owner) }
    }
    #[inline]
    pub(crate) unsafe fn goto_tab(&self, a0: *mut c_void, a1: bool, a2: bool) {
        unsafe { crate::value::window::reovim_goto_tabpage_tp(a0, a1, a2, self.window_owner) }
    }
    pub(crate) unsafe fn scope_dict(&self, a0: i32) -> *mut Dict {
        unsafe {
            match a0 as u8 {
                b'b' => *(*self.current_buffer)
                    .byte_add((*self.window_owner).buffer_vars)
                    .cast::<*mut Dict>(),
                b'w' => *(*self.current_window)
                    .byte_add((*self.window_owner).win_vars)
                    .cast::<*mut Dict>(),
                b't' => *(*self.current_tab)
                    .byte_add((*self.window_owner).tab_vars)
                    .cast::<*mut Dict>(),
                b'a' => userfunc::reovim_user_get_funccal_args_dict((*self.gc).user),
                b'l' => userfunc::reovim_user_get_funccal_local_dict((*self.gc).user),
                _ => std::process::abort(),
            }
        }
    }
    pub(crate) unsafe fn scope_item(&self, a0: i32) -> *mut DictItem {
        unsafe {
            match a0 as u8 {
                b'b' => (*self.current_buffer)
                    .byte_add((*(*self.gc).root).buffer_offsets[1])
                    .cast::<DictItem>(),
                b'w' => (*self.current_window)
                    .byte_add((*self.window_owner).win_winvar)
                    .cast::<DictItem>(),
                b't' => (*self.current_tab)
                    .byte_add((*self.window_owner).tab_winvar)
                    .cast::<DictItem>(),
                b'g' => (*lifecycle::var_runtime_host()).global_scope,
                b'v' => (*lifecycle::var_runtime_host()).vim_scope,
                b'a' => userfunc::reovim_user_get_funccal_args_var((*self.gc).user),
                b'l' => userfunc::reovim_user_get_funccal_local_var((*self.gc).user),
                b's' => (self.script_dict)(*self.script_id)
                    .byte_sub(offset_of!(vars::ScriptVars, dict))
                    .byte_add(offset_of!(vars::ScriptVars, item))
                    .cast::<DictItem>(),
                _ => std::process::abort(),
            }
        }
    }
    pub(crate) unsafe fn scoped_var(&self, a0: *const u8, a1: usize, a2: i32) -> *mut DictItem {
        unsafe { userfunc::reovim_user_find_var_in_scoped_ht((*self.gc).user, a0, a1, a2) }
    }
    pub(crate) unsafe fn variable_slot(&self, a0: i32) -> *mut DictItem {
        unsafe {
            ptr::addr_of_mut!((*(*lifecycle::var_runtime_host()).vimvars.add(a0 as usize)).item)
                .cast::<DictItem>()
        }
    }
    pub(crate) unsafe fn function_exists(&self, a0: *const u8, a1: bool) -> bool {
        unsafe { userfunc::reovim_user_function_exists((*self.gc).user, a0, a1) }
    }
    pub(crate) unsafe fn command_fill(&self, a0: *mut c_void, a1: *mut EvalArg) {
        unsafe {
            let ea = a0.cast::<userfunc::ExCommand>();
            (*a1).getline = (*ea).getline;
            (*a1).cookie = (*ea).cookie;
        }
    }
    pub(crate) unsafe fn command_restore(&self, a0: *mut c_void, a1: *mut u8) {
        unsafe {
            let ea = a0.cast::<userfunc::ExCommand>();
            crate::allocation::xfree((*ea).command_line_free.cast());
            (*ea).command_line_free = *(*ea).command_line;
            *(*ea).command_line = a1;
        }
    }
    pub(crate) unsafe fn command_next(&self, a0: *mut c_void, a1: *mut u8) {
        unsafe {
            (*a0.cast::<userfunc::ExCommand>()).next = a1;
        }
    }
    pub(crate) unsafe fn command_skip(&self, a0: *const c_void) -> bool {
        unsafe { (*a0.cast::<userfunc::ExCommand>()).skip != 0 }
    }
    pub(crate) unsafe fn ends_command(&self, a0: i32) -> bool {
        crate::completion::user::reovim_ends_excmd(a0) != 0
    }
    pub(crate) unsafe fn next_command(&self, a0: *mut u8) -> *mut u8 {
        unsafe { crate::command::arguments::reovim_cmd_check_nextcmd(a0) }
    }
    pub(crate) unsafe fn isalnum(&self, a0: i32) -> i32 {
        i32::from((0..=127).contains(&a0) && (a0 as u8).is_ascii_alphanumeric())
    }
    pub(crate) unsafe fn getenv(&self, a0: *const u8) -> *mut u8 {
        unsafe { crate::environment::reovim_vim_getenv(a0) }
    }
    pub(crate) unsafe fn simple_lua(&self, a0: *const u8, a1: usize, a2: *mut Value) -> i32 {
        unsafe { userfunc::reovim_user_call_simple_luafunc((*self.gc).user, a0, a1, a2) }
    }
    pub(crate) unsafe fn simple_func(&self, a0: *const u8, a1: usize, a2: *mut Value) -> i32 {
        unsafe { userfunc::reovim_user_call_simple_func((*self.gc).user, a0, a1, a2) }
    }
    pub(crate) unsafe fn call_func(
        &self,
        a0: *const u8,
        a1: i32,
        a2: *mut Value,
        a3: i32,
        a4: *mut Value,
        a5: *mut FuncExec,
    ) -> i32 {
        unsafe { userfunc::reovim_user_call_func((*self.gc).user, a0, a1, a2, a3, a4, a5) }
    }
    pub(crate) unsafe fn regex_compile(&self, a0: *const u8, a1: i32) -> *mut c_void {
        unsafe { crate::regex::reovim_vim_regcomp(a0, a1, lifecycle::regex_host()).cast() }
    }
    pub(crate) unsafe fn regex_exec(&self, a0: *mut RegMatch, a1: *const u8, a2: i32) -> bool {
        unsafe {
            crate::regex::boundaries::reovim_regex_exec_newlines(
                a0.cast(),
                a1,
                a2,
                lifecycle::regex_boundary_host(),
            )
        }
    }
    pub(crate) unsafe fn regex_free(&self, a0: *mut c_void) {
        unsafe {
            crate::regex::boundaries::reovim_regex_free_program(
                a0.cast(),
                lifecycle::regex_boundary_host(),
            );
        }
    }
    pub(crate) unsafe fn function_name(&self, a0: *const c_void) -> *mut u8 {
        unsafe {
            ptr::addr_of!((*a0.cast::<userfunc::Function>()).name)
                .cast::<u8>()
                .cast_mut()
        }
    }
    pub(crate) unsafe fn function_unref(&self, a0: *mut c_void) {
        unsafe { userfunc::reovim_user_func_ptr_unref((*self.gc).user, a0.cast()) }
    }
    pub(crate) unsafe fn interp_expr(&self, a0: *mut u8, a1: *mut GArray, a2: bool) -> *mut u8 {
        unsafe { parser::reovim_eval_one_expr_in_str(self, a0, a1, a2) }
    }
    pub(crate) unsafe fn cursor_line(&self) -> i32 {
        unsafe {
            (*(*self.current_window)
                .byte_add((*self.window_owner).win_cursor)
                .cast::<crate::value::mbyte::Position>())
            .line
        }
    }
    pub(crate) unsafe fn lua_name_check(&self, a0: *const u8, a1: bool) -> i32 {
        unsafe { parser::reovim_check_luafunc_name(self, a0, a1) }
    }
    pub(crate) unsafe fn lua_partial(&self) -> *mut Partial {
        unsafe {
            let vr = lifecycle::var_runtime_host();
            vars::reovim_vars_get_partial((*vr).partial_index, vr)
        }
    }
    pub(crate) unsafe fn is_lua_partial(&self, a0: *mut Partial) -> bool {
        unsafe { a0 == self.lua_partial() }
    }
    pub(crate) unsafe fn scriptlocal_name(&self, a0: *const u8) -> *mut u8 {
        unsafe { userfunc::reovim_user_get_scriptlocal_funcname((*self.gc).user, a0.cast_mut()) }
    }
    pub(crate) unsafe fn format_values(
        &self,
        a0: *mut u8,
        a1: usize,
        a2: *const u8,
        a3: *mut Value,
    ) -> i32 {
        unsafe {
            crate::format::output::reovim_vsnprintf_typval(
                a0,
                a1,
                a2,
                ptr::null_mut(),
                a3,
                (*lifecycle::message_host()).formatter,
            )
        }
    }
    pub(crate) unsafe fn submatch_string(&self, a0: i32) -> *mut u8 {
        unsafe { crate::regex::reovim_reg_submatch(a0, lifecycle::regex_host()) }
    }
    pub(crate) unsafe fn submatch_list(&self, a0: i32) -> *mut List {
        unsafe { crate::regex::reovim_reg_submatch_list(a0, lifecycle::regex_host()) }
    }
    pub(crate) unsafe fn secure(&self) -> bool {
        unsafe { crate::command::write_commands::reovim_write_secure(lifecycle::write_host()) }
    }
    pub(crate) unsafe fn environment_exists(&self, a0: *const u8, a1: bool) -> bool {
        unsafe { crate::environment::reovim_os_env_exists(a0, a1) }
    }
    pub(crate) unsafe fn function_error(&self, a0: *const u8, a1: *const u8) {
        unsafe { userfunc::reovim_user_emsg_funcname((*self.gc).user, a0, a1) }
    }
    pub(crate) unsafe fn translate_function(&self, a0: *mut *mut u8, a1: bool, a2: i32) -> *mut u8 {
        unsafe {
            userfunc::reovim_user_trans_function_name(
                (*self.gc).user,
                a0,
                a1,
                a2,
                ptr::null_mut(),
                ptr::null_mut(),
            )
        }
    }
    pub(crate) unsafe fn buffer_number(&self) -> i32 {
        unsafe {
            *(*self.current_buffer)
                .byte_add((*self.window_owner).buf_number)
                .cast::<i32>()
        }
    }
    pub(crate) unsafe fn find_buffer(&self, a0: i32) -> *mut c_void {
        unsafe { crate::value::window::reovim_buflist_findnr(a0, self.window_owner) }
    }
    pub(crate) unsafe fn buffer_loaded(&self, a0: *mut c_void) -> bool {
        unsafe {
            !(*a0
                .byte_add((*self.window_owner).buffer_memfile)
                .cast::<*mut c_void>())
            .is_null()
        }
    }
    pub(crate) unsafe fn variable_completion(&self, a0: *mut c_void, a1: i32) -> *mut u8 {
        unsafe { vars::reovim_vars_complete(a0, a1, lifecycle::var_runtime_host()) }
    }
    pub(crate) unsafe fn option_find(&self, a0: *const u8) -> i32 {
        unsafe { crate::options::lookup::reovim_find_option(a0) }
    }
    pub(crate) unsafe fn bool_check(&self, a0: *const Value, a1: *mut bool) -> i64 {
        unsafe {
            crate::value::control::reovim_value_bool_checked(
                lifecycle::value_control_host(),
                a0,
                a1,
            )
        }
    }
    pub(crate) unsafe fn two_string_error(&self, a0: *const u8, a1: *const u8, a2: *const u8) {
        unsafe {
            let fmt = ((*(*self.expression).value).translate_text)(a0);
            crate::message::semsg_fmt(
                fmt,
                &[
                    crate::message::FormatArg::Str(a1),
                    crate::message::FormatArg::Str(a2),
                ],
            );
        }
    }
    pub(crate) unsafe fn option_set(&self, a0: *const u8, a1: i32, a2: OptionValue) -> *const u8 {
        unsafe {
            crate::options::reovim_set_option_value_handle_tty(
                a0,
                a1,
                core::mem::transmute::<OptionValue, crate::options::OptionValue>(a2),
                2,
                lifecycle::option_host(),
            )
        }
    }
    pub(crate) unsafe fn option_free(&self, a0: OptionValue) {
        unsafe {
            crate::options::reovim_optval_free(
                core::mem::transmute::<OptionValue, crate::options::OptionValue>(a0),
                lifecycle::option_host(),
            );
        }
    }
    pub(crate) unsafe fn find_window(&self, a0: *const Value, a1: *mut c_void) -> *mut c_void {
        unsafe { crate::value::window::reovim_find_win_by_nr(a0.cast_mut(), a1, self.window_owner) }
    }
    pub(crate) unsafe fn first_tab_window(&self, a0: *mut c_void) -> *mut c_void {
        unsafe {
            *a0.byte_add((*self.window_owner).tab_first)
                .cast::<*mut c_void>()
        }
    }
    pub(crate) unsafe fn prepare_buffer(&self, a0: *mut AutoCommandSave, a1: *mut c_void) {
        unsafe {
            crate::autocmd::context::reovim_autocmd_prepare(
                a0,
                a1,
                lifecycle::autocmd_context_host(),
            );
        }
    }
    pub(crate) unsafe fn restore_buffer(&self, a0: *mut AutoCommandSave) {
        unsafe {
            crate::autocmd::context::reovim_autocmd_restore(a0, lifecycle::autocmd_context_host());
        }
    }
    pub(crate) unsafe fn switch_window(
        &self,
        a0: *mut WindowSwitch,
        a1: *mut c_void,
        a2: *mut c_void,
        a3: bool,
    ) -> i32 {
        unsafe { crate::value::window::reovim_switch_win(a0.cast(), a1, a2, a3, self.window_owner) }
    }
    pub(crate) unsafe fn restore_window(&self, a0: *mut WindowSwitch, a1: bool) {
        unsafe {
            crate::value::window::reovim_restore_win(a0.cast(), a1, self.window_owner);
        }
    }
    pub(crate) unsafe fn set_var(&self, a0: *const u8, a1: usize, a2: *mut Value, a3: bool) {
        unsafe { vars::reovim_vars_set(a0, a1, a2, a3, lifecycle::var_runtime_host()) }
    }
    pub(crate) unsafe fn buffer_window_options(&self, a0: bool) -> *mut Dict {
        unsafe {
            crate::options::reovim_get_winbuf_options(i32::from(a0), lifecycle::option_host())
        }
    }
    pub(crate) unsafe fn target_item(&self, a0: i32, a1: *mut c_void) -> *mut DictItem {
        unsafe {
            match a0 as u8 {
                b'b' => a1
                    .byte_add((*(*self.gc).root).buffer_offsets[1])
                    .cast::<DictItem>(),
                b'w' => a1
                    .byte_add((*self.window_owner).win_winvar)
                    .cast::<DictItem>(),
                _ => a1
                    .byte_add((*self.window_owner).tab_winvar)
                    .cast::<DictItem>(),
            }
        }
    }
    pub(crate) unsafe fn target_dict(&self, a0: i32, a1: *mut c_void) -> *mut Dict {
        unsafe {
            match a0 as u8 {
                b'b' => *a1
                    .byte_add((*self.window_owner).buffer_vars)
                    .cast::<*mut Dict>(),
                b'w' => *a1
                    .byte_add((*self.window_owner).win_vars)
                    .cast::<*mut Dict>(),
                _ => *a1
                    .byte_add((*self.window_owner).tab_vars)
                    .cast::<*mut Dict>(),
            }
        }
    }
    pub(crate) unsafe fn encode_list_buffer(
        &self,
        a0: *const List,
        a1: *mut usize,
        a2: *mut *mut u8,
    ) -> bool {
        unsafe { parser::reovim_encode_vim_list_to_buf(self, a0, a1, a2) }
    }
    pub(crate) unsafe fn packer_init(&self) -> PackerBuffer {
        unsafe {
            core::mem::transmute::<crate::event::packer::Buffer, PackerBuffer>(
                crate::event::packer::reovim_rpc_packer_string_buffer(lifecycle::packer_host()),
            )
        }
    }
    pub(crate) unsafe fn format_index(&self, a0: *mut u8, a1: usize, a2: *const u8, a3: i32) {
        unsafe {
            let mut values = [
                Value {
                    kind: NUMBER,
                    lock: 0,
                    data: Payload {
                        number: i64::from(a3),
                    },
                },
                Value {
                    kind: UNKNOWN,
                    lock: 0,
                    data: Payload { number: 0 },
                },
            ];
            crate::format::output::reovim_vsnprintf_typval(
                a0,
                a1,
                a2,
                ptr::null_mut(),
                values.as_mut_ptr(),
                (*lifecycle::message_host()).formatter,
            );
        }
    }
    pub(crate) unsafe fn list_reader_init(&self, a0: *const List) -> ListReader {
        unsafe { parser::reovim_encode_init_lrstate(self, a0) }
    }
    pub(crate) unsafe fn list_read(
        &self,
        a0: *mut ListReader,
        a1: *mut u8,
        a2: usize,
        a3: *mut usize,
    ) -> i32 {
        unsafe { parser::reovim_encode_read_from_list(self, a0, a1, a2, a3) }
    }
    pub(crate) unsafe fn alloc_block(&self) -> *mut u8 {
        unsafe { crate::allocation::reovim_alloc_block(crate::allocation::host()).cast() }
    }
    pub(crate) unsafe fn free_block(&self, a0: *mut u8) {
        unsafe { crate::allocation::reovim_free_block(a0.cast(), crate::allocation::host()) }
    }
    pub(crate) unsafe fn printable_function(&self, a0: *const c_void) -> *const u8 {
        unsafe {
            userfunc::reovim_user_printable_func_name((*self.gc).user, a0.cast_mut().cast())
                .cast_const()
        }
    }
    pub(crate) unsafe fn save_function(&self, a0: *mut *mut u8, a1: bool, a2: i32) -> *mut u8 {
        unsafe {
            userfunc::reovim_user_save_function_name((*self.gc).user, a0, a1, a2, ptr::null_mut())
        }
    }
    pub(crate) unsafe fn find_function(&self, a0: *const u8) -> *mut c_void {
        unsafe { userfunc::reovim_user_find_func((*self.gc).user, a0).cast() }
    }
    pub(crate) unsafe fn translated_exists(&self, a0: *const u8) -> bool {
        unsafe { userfunc::reovim_user_translated_function_exists((*self.gc).user, a0) }
    }
    pub(crate) unsafe fn function_ref(&self, a0: *mut c_void) {
        unsafe { userfunc::reovim_user_func_ptr_ref((*self.gc).user, a0.cast()) }
    }
    pub(crate) unsafe fn get_buffer_line(&self, a0: *mut c_void, a1: i32) -> *const u8 {
        unsafe { crate::storage::memline::reovim_ml_get_buf(a0, a1, lifecycle::memline_host()) }
    }
    pub(crate) unsafe fn check_buffer_arg(&self, a0: *const Value, a1: i32) -> i32 {
        unsafe {
            crate::value::control::reovim_value_check_buffer(
                lifecycle::value_control_host(),
                a0,
                a1,
            )
        }
    }
    pub(crate) unsafe fn check_lnum_arg(&self, a0: *const Value, a1: i32) -> i32 {
        unsafe {
            crate::value::control::reovim_value_check_lnum(lifecycle::value_control_host(), a0, a1)
        }
    }
    pub(crate) unsafe fn encode_string(&self, a0: *mut Value, a1: *mut usize) -> *mut u8 {
        unsafe { parser::reovim_encode_tv2string(self, a0, a1) }
    }
}

pub(crate) mod direct {
    use super::{List, reovim_get_copyID, reovim_set_vim_var_list, reovim_set_vim_var_string};

    pub(crate) unsafe fn get_copy_id() -> i32 {
        unsafe { reovim_get_copyID(crate::host_tables::evaluator()) }
    }

    pub(crate) unsafe fn set_vim_var_list(index: i32, list: *mut List) {
        unsafe { reovim_set_vim_var_list(crate::host_tables::evaluator(), index, list) }
    }

    pub(crate) unsafe fn set_vim_var_string(index: i32, string: *const u8, len: isize) {
        unsafe { reovim_set_vim_var_string(crate::host_tables::evaluator(), index, string, len) }
    }
}
