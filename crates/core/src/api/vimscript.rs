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
use core::{
    ffi::CStr,
    mem::{self, MaybeUninit},
    ptr,
};
#[repr(C)]
pub struct ExecOptions {
    pub output: bool,
}
#[repr(C)]
pub struct Host {
    pub helpers: *const helpers::Host,
    pub services: *const crate::command::services::ServiceHost,
    pub arrays: *const garray::ArrayHost,
    pub reader: *const viml::Host,
    pub parser: *const ast::Host,
    pub names: [*const *const u8; 4],
    pub source: unsafe extern "C-unwind" fn(*mut u8, *mut u8),
    pub capture: *mut *mut GArray,
    pub silent: *mut i32,
    pub redirect_off: *mut bool,
    pub column: *mut i32,
    pub suppress_throw: *mut bool,
    pub eval_depth: *mut i32,
    pub call_depth: *mut i32,
    pub evalarg: *mut EvalArg,
    pub cursor_line: unsafe extern "C" fn() -> i32,
    pub max_args: usize,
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
unsafe fn helper(h: &Host) -> &helpers::Host {
    unsafe { &*h.helpers }
}
unsafe fn cstr(p: *const u8) -> String {
    unsafe {
        String {
            data: p.cast_mut(),
            size: CStr::from_ptr(p.cast()).count_bytes(),
        }
    }
}
unsafe fn borrowed(key: &CStr) -> String {
    String {
        data: key.as_ptr().cast_mut().cast(),
        size: key.to_bytes().len(),
    }
}
unsafe fn put(d: &mut Dict, key: &CStr, value: Object) {
    unsafe {
        d.items.add(d.size).write(Pair {
            key: borrowed(key),
            value,
        });
        d.size += 1;
    }
}
unsafe fn add(a: &mut Array, value: Object) {
    unsafe {
        a.items.add(a.size).write(value);
        a.size += 1;
    }
}
unsafe fn begin(h: &Host, state: *mut helpers::TryState) {
    unsafe { helpers::reovim_api_try_enter(h.helpers, state) }
}
unsafe fn end(h: &Host, s: &helpers::TryState, e: *mut Error) {
    unsafe { helpers::reovim_api_try_leave(h.helpers, s, e) }
}
unsafe fn clear(h: &Host, v: *mut Value) {
    unsafe { ((*helper(h).values).clear)(v) }
}
unsafe fn reset(h: &Host, depth: *mut i32) {
    unsafe {
        if *depth == 0 {
            *helper(h).force_abort = false;
            *h.suppress_throw = false;
            *helper(h).throwing = false;
            *helper(h).emsg = 0;
        }
        *depth += 1;
    }
}
unsafe fn exec_impl(
    h: &Host,
    id: u64,
    src: String,
    o: *const ExecOptions,
    e: *mut Error,
) -> String {
    unsafe {
        let output = (*o).output;
        let (silent, redirect, capture, column) =
            (*h.silent, *h.redirect_off, *h.capture, *h.column);
        let mut local = GArray {
            len: 0,
            maxlen: 0,
            itemsize: 1,
            growsize: 80,
            data: ptr::null_mut(),
        };
        if output {
            *h.capture = &mut local;
        }
        let mut state = mem::zeroed();
        begin(h, &mut state);
        if output {
            *h.silent += 1;
            *h.redirect_off = false;
            *h.column = 0;
        }
        let context = helpers::reovim_api_api_set_sctx(h.helpers, id);
        (h.source)(src.data, c"nvim_exec2()".as_ptr().cast_mut().cast());
        if output {
            *h.capture = capture;
            *h.silent = silent;
            *h.redirect_off = redirect;
            *h.column = column;
        }
        *helper(h).script = context;
        end(h, &state, e);
        if (*e).kind == -1 && output && local.len > 1 {
            let mut size = local.len as usize;
            if *local.data == b'\n' {
                ptr::copy(local.data.add(1), local.data, size - 1);
                size -= 1;
                *local.data.add(size) = 0;
            }
            String {
                data: local.data,
                size,
            }
        } else {
            if output {
                garray::reovim_ga_clear(h.arrays, &mut local);
            }
            String {
                data: ptr::null_mut(),
                size: 0,
            }
        }
    }
}
unsafe fn exec(h: &Host, id: u64, src: String, o: *const ExecOptions, e: *mut Error) -> Dict {
    unsafe {
        let text = exec_impl(h, id, src, o, e);
        let mut d = Dict {
            size: 0,
            capacity: 0,
            items: ptr::null_mut(),
        };
        if (*e).kind == -1 && (*o).output {
            d.items =
                allocation::reovim_xmalloc(mem::size_of::<Pair>(), helper(h).allocation).cast();
            d.capacity = 1;
            // This result is heap-owned and api_free_dict frees its keys too.
            // AST arena dictionaries below deliberately use borrowed static keys.
            let key = helpers::arena_string(helper(h), ptr::null_mut(), borrowed(c"output"));
            d.items.write(Pair {
                key,
                value: string(text),
            });
            d.size = 1;
        }
        d
    }
}
unsafe fn command(h: &Host, cmd: String, e: *mut Error) {
    unsafe {
        let mut s = mem::zeroed();
        begin(h, &mut s);
        crate::command::services::reovim_do_cmdline_cmd(cmd.data, h.services);
        end(h, &s, e)
    }
}
unsafe fn eval(h: &Host, expr: String, a: *mut Arena, e: *mut Error) -> Object {
    unsafe {
        reset(h, h.eval_depth);
        let mut value: Value = mem::zeroed();
        let mut s = mem::zeroed();
        begin(h, &mut s);
        let ok = evaluator::reovim_eval0(
            helper(h).evaluator,
            expr.data,
            &mut value,
            ptr::null_mut(),
            h.evalarg,
        );
        evaluator::reovim_clear_evalarg(helper(h).evaluator, h.evalarg, ptr::null_mut());
        end(h, &s, e);
        let result = if (*e).kind != -1 {
            NIL
        } else if ok == 0 {
            let text = CStr::from_ptr(expr.data.cast()).to_bytes();
            let prefix = b"Failed to evaluate expression: '";
            let length = text.len().min(256);
            let mut message = [0u8; 288];
            message[..prefix.len()].copy_from_slice(prefix);
            message[prefix.len()..prefix.len() + length].copy_from_slice(&text[..length]);
            message[prefix.len() + length] = b'\'';
            helpers::set_error(helper(h), e, 0, &message[..prefix.len() + length + 1]);
            NIL
        } else {
            converter::vim_to_object(helper(h), &mut value, a, false)
        };
        clear(h, &mut value);
        *h.eval_depth -= 1;
        result
    }
}
unsafe fn call(
    h: &Host,
    name: String,
    args: Array,
    selfdict: *mut VimDict,
    a: *mut Arena,
    e: *mut Error,
) -> Object {
    unsafe {
        if args.size > h.max_args {
            helpers::set_error(helper(h), e, 1, b"Function called with too many arguments");
            return NIL;
        }
        let mut values: [Value; 21] = mem::zeroed();
        for (i, v) in values.iter_mut().enumerate().take(args.size) {
            converter::reovim_api_object_to_vim(h.helpers, *args.items.add(i), v, e);
        }
        reset(h, h.call_depth);
        let mut value: Value = mem::zeroed();
        let mut execution = evaluator::FuncExec::evaluated();
        let line = (h.cursor_line)();
        execution.firstline = line;
        execution.lastline = line;
        execution.selfdict = selfdict;
        let mut s = mem::zeroed();
        begin(h, &mut s);
        evaluator::userfunc::reovim_user_call_func(
            helper(h).user,
            name.data,
            name.size as i32,
            &mut value,
            args.size as i32,
            values.as_mut_ptr(),
            &mut execution,
        );
        end(h, &s, e);
        let result = if (*e).kind == -1 {
            converter::vim_to_object(helper(h), &mut value, a, false)
        } else {
            NIL
        };
        clear(h, &mut value);
        *h.call_depth -= 1;
        for v in values[..args.size].iter_mut().rev() {
            clear(h, v);
        }
        result
    }
}
unsafe fn call_function(
    h: &Host,
    name: String,
    args: Array,
    a: *mut Arena,
    e: *mut Error,
) -> Object {
    unsafe { call(h, name, args, ptr::null_mut(), a, e) }
}
unsafe fn call_dict(
    h: &Host,
    input: Object,
    mut name: String,
    args: Array,
    a: *mut Arena,
    e: *mut Error,
) -> Object {
    unsafe {
        let mut value: Value = mem::zeroed();
        let mustfree = input.kind == 4;
        match input.kind {
            4 => {
                let mut s = mem::zeroed();
                begin(h, &mut s);
                let ok = evaluator::reovim_eval0(
                    helper(h).evaluator,
                    input.data.string.data,
                    &mut value,
                    ptr::null_mut(),
                    h.evalarg,
                );
                evaluator::reovim_clear_evalarg(helper(h).evaluator, h.evalarg, ptr::null_mut());
                end(h, &s, e);
                if (*e).kind != -1 {
                    return NIL;
                }
                assert!(ok != 0);
            }
            6 => converter::reovim_api_object_to_vim(h.helpers, input, &mut value, e),
            _ => {
                helpers::expected(
                    helper(h),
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
                helpers::set_error(helper(h), e, 1, b"dict not found");
                break 'result NIL;
            }
            if !name.data.is_null() && name.size > 0 && input.kind != 6 {
                let item = value::reovim_tv_dict_find(
                    helper(h).values,
                    selfdict,
                    name.data,
                    name.size as isize,
                );
                if item.is_null() {
                    let mut text = b"Not found: ".to_vec();
                    text.extend_from_slice(CStr::from_ptr(name.data.cast()).to_bytes());
                    helpers::set_error(helper(h), e, 1, &text);
                    break 'result NIL;
                }
                if (*item).value.kind == 9 {
                    helpers::set_error(helper(h), e, 1, b"partial function not supported");
                    break 'result NIL;
                }
                if (*item).value.kind != 3 {
                    let mut text = b"Not a function: ".to_vec();
                    text.extend_from_slice(CStr::from_ptr(name.data.cast()).to_bytes());
                    helpers::set_error(helper(h), e, 1, &text);
                    break 'result NIL;
                }
                name = cstr((*item).value.data.string);
            }
            if name.data.is_null() || name.size < 1 {
                helpers::set_error(helper(h), e, 1, b"Invalid function name: (empty)");
                break 'result NIL;
            }
            call(h, name, args, selfdict, a, e)
        };
        if mustfree {
            clear(h, &mut value);
        }
        result
    }
}
#[derive(Clone, Copy)]
struct Convert {
    node: *mut *mut ast::Node,
    output: *mut Object,
}
unsafe fn copied(h: &Host, a: *mut Arena, p: *const u8, n: usize) -> Object {
    unsafe {
        string(helpers::arena_string(
            helper(h),
            a,
            String {
                data: p.cast_mut(),
                size: n,
            },
        ))
    }
}
unsafe fn parse(
    h: &Host,
    expr: String,
    flags: String,
    highlight: bool,
    a: *mut Arena,
    e: *mut Error,
) -> Dict {
    unsafe {
        let empty = Dict {
            size: 0,
            capacity: 0,
            items: ptr::null_mut(),
        };
        let mut bits = 0;
        for i in 0..flags.size {
            let flag = *flags.data.add(i);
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
                    helpers::set_error(helper(h), e, 1, &text);
                    return empty;
                }
            }
        }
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
        let mut tree = ast::reovim_viml_parse(state.as_mut_ptr(), bits, h.parser);
        let mut ret = helpers::arena_dict(
            helper(h),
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
            let mut d = helpers::arena_dict(helper(h), a, 2);
            let text = cstr(tree.error.message);
            put(&mut d, c"message", copied(h, a, text.data, text.size));
            put(
                &mut d,
                c"arg",
                copied(h, a, tree.error.argument, tree.error.length as usize),
            );
            put(&mut ret, c"error", dict(d));
        }
        if highlight {
            let mut output = helpers::arena_array(helper(h), a, (*colors.as_ptr()).size);
            for i in 0..(*colors.as_ptr()).size {
                let v = *(*colors.as_ptr()).items.add(i);
                let mut row = helpers::arena_array(helper(h), a, 4);
                add(&mut row, integer(v.start.line as i64));
                add(&mut row, integer(v.start.column as i64));
                add(&mut row, integer(v.end as i64));
                add(&mut row, string(cstr(v.group)));
                add(&mut output, array(row));
            }
            put(&mut ret, c"highlight", array(output));
        }
        viml::destroy(colors.as_mut_ptr(), &*h.reader);
        let mut stack = MaybeUninit::<viml::Vector<Convert, 16>>::uninit();
        viml::initialize(stack.as_mut_ptr());
        let stack = stack.as_mut_ptr();
        let mut output = NIL;
        viml::push(
            stack,
            Convert {
                node: ptr::addr_of_mut!(tree.root),
                output: &mut output,
            },
            &*h.reader,
        );
        while (*stack).size != 0 {
            let cur = *(*stack).items.add((*stack).size - 1);
            let node = *cur.node;
            if node.is_null() {
                assert!((*stack).size == 1);
                (*stack).size -= 1;
                continue;
            }
            let kind = (*node).kind;
            if (*cur.output).kind == 0 {
                let n = 3
                    + usize::from(!(*node).children.is_null())
                    + usize::from(matches!(kind, 11 | 36))
                    + usize::from(matches!(kind, 11 | 12 | 36 | 37))
                    + usize::from(kind == 4)
                    + 3 * usize::from(kind == 21)
                    + usize::from(matches!(kind, 24 | 25 | 26 | 27 | 38));
                cur.output.write(dict(helpers::arena_dict(helper(h), a, n)));
            }
            let d = &mut (*cur.output).data.dict;
            if !(*node).children.is_null() {
                let count = 1 + usize::from(!(*(*node).children).next.is_null());
                let mut children = helpers::arena_array(helper(h), a, count);
                for _ in 0..count {
                    add(&mut children, NIL);
                }
                put(d, c"children", array(children));
                viml::push(
                    stack,
                    Convert {
                        node: ptr::addr_of_mut!((*node).children),
                        output: children.items,
                    },
                    &*h.reader,
                );
            } else if !(*node).next.is_null() {
                viml::push(
                    stack,
                    Convert {
                        node: ptr::addr_of_mut!((*node).next),
                        output: cur.output.add(1),
                    },
                    &*h.reader,
                );
            } else {
                (*stack).size -= 1;
                put(d, c"type", string(cstr(*h.names[0].add(kind as usize))));
                let mut start = helpers::arena_array(helper(h), a, 2);
                add(&mut start, integer((*node).start.line as i64));
                add(&mut start, integer((*node).start.column as i64));
                put(d, c"start", array(start));
                put(d, c"len", integer((*node).length as i64));
                match kind {
                    26 | 27 => {
                        let s = (*node).data.string;
                        put(d, c"svalue", copied(h, a, s.value, s.size));
                        allocation::reovim_xfree(s.value.cast(), helper(h).allocation);
                    }
                    36 => {
                        let v = (*node).data.option;
                        put(d, c"scope", integer(v.scope as i64));
                        put(d, c"ident", copied(h, a, v.name, v.length));
                    }
                    11 | 12 => {
                        let v = (*node).data.variable;
                        if kind == 11 {
                            put(d, c"scope", integer(v.scope as i64));
                        }
                        put(d, c"ident", copied(h, a, v.identifier, v.length));
                    }
                    37 => {
                        let v = (*node).data.environment;
                        put(d, c"ident", copied(h, a, v.identifier, v.length));
                    }
                    4 => put(d, c"name", integer((*node).data.scalar as i64)),
                    21 => {
                        let v = (*node).data.comparison;
                        put(
                            d,
                            c"cmp_type",
                            string(cstr(*h.names[1].add(v.kind as usize))),
                        );
                        put(
                            d,
                            c"ccs_strategy",
                            string(cstr(*h.names[2].add(v.case as usize))),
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
                                cstr(*h.names[3].add(n as usize))
                            }),
                        );
                    }
                    _ => {}
                }
                assert!(d.size == d.capacity);
                allocation::reovim_xfree(node.cast(), helper(h).allocation);
                *cur.node = ptr::null_mut();
            }
        }
        viml::destroy(stack, &*h.reader);
        put(&mut ret, c"ast", output);
        assert!(ret.size == ret.capacity);
        ast::reovim_viml_free_ast(tree, h.parser);
        viml::reovim_viml_destroy(state.as_mut_ptr(), h.reader);
        ret
    }
}
macro_rules! export {($symbol:ident,$f:ident,($($arg:ident:$ty:ty),*)->$ret:ty)=>{
    /// # Safety
    /// Native Host, input lifetimes, globals and output ownership obey the API contract.
    #[unsafe(no_mangle)]pub unsafe extern "C-unwind" fn $symbol(host:*const Host,$($arg:$ty),*)->$ret{unsafe{$f(&*host,$($arg),*)}}
};}
export!(reovim_api_vimscript_exec,exec,(id:u64,src:String,o:*const ExecOptions,e:*mut Error)->Dict);
export!(reovim_api_vimscript_exec_impl,exec_impl,(id:u64,src:String,o:*const ExecOptions,e:*mut Error)->String);
export!(reovim_api_vimscript_command,command,(cmd:String,e:*mut Error)->());
export!(reovim_api_vimscript_eval,eval,(expr:String,a:*mut Arena,e:*mut Error)->Object);
export!(reovim_api_vimscript_call,call,(name:String,args:Array,selfdict:*mut VimDict,a:*mut Arena,e:*mut Error)->Object);
export!(reovim_api_vimscript_call_function,call_function,(name:String,args:Array,a:*mut Arena,e:*mut Error)->Object);
export!(reovim_api_vimscript_call_dict,call_dict,(input:Object,name:String,args:Array,a:*mut Arena,e:*mut Error)->Object);
export!(reovim_api_vimscript_parse,parse,(expr:String,flags:String,highlight:bool,a:*mut Arena,e:*mut Error)->Dict);

// The api/vimscript.c host table now lives here; api/deprecated.c takes its address only.
unsafe extern "C" {
    static reovim_ex_service_host: crate::command::services::ServiceHost;
    static reovim_array_host: garray::ArrayHost;
    static reovim_viml_reader_host: viml::Host;
    static reovim_viml_expression_host: ast::Host;
    static reovim_window_host: value::window::WindowHost;
    static east_node_type_tab: *const u8;
    static eltkn_cmp_type_tab: *const u8;
    static ccs_tab: *const u8;
    static expr_asgn_type_tab: *const u8;
    static mut capture_ga: *mut GArray;
    static mut msg_silent: i32;
    static mut redir_off: bool;
    static mut msg_col: i32;
    static mut suppress_errthrow: bool;
    static mut EVALARG_EVALUATE: EvalArg;
}
static mut EVAL_DEPTH: i32 = 0;
static mut CALL_DEPTH: i32 = 0;
unsafe extern "C-unwind" fn source_text(source: *mut u8, name: *mut u8) {
    unsafe {
        crate::runtime::reovim_do_source_str(source, name);
    }
}
unsafe extern "C" fn cursor_line() -> i32 {
    // curwin->w_cursor.lnum (pos_T starts with lnum).
    unsafe {
        let w = &reovim_window_host;
        (*w.current_win).byte_add(w.win_cursor).cast::<i32>().read()
    }
}
unsafe impl Sync for Host {}
#[unsafe(no_mangle)]
#[allow(non_upper_case_globals)]
pub static reovim_api_vimscript_host: Host = Host {
    helpers: &raw const helpers::reovim_api_helpers_host,
    services: &raw const reovim_ex_service_host,
    arrays: &raw const reovim_array_host,
    reader: &raw const reovim_viml_reader_host,
    parser: &raw const reovim_viml_expression_host,
    names: [
        &raw const east_node_type_tab,
        &raw const eltkn_cmp_type_tab,
        &raw const ccs_tab,
        &raw const expr_asgn_type_tab,
    ],
    source: source_text,
    capture: &raw mut capture_ga,
    silent: &raw mut msg_silent,
    redirect_off: &raw mut redir_off,
    column: &raw mut msg_col,
    suppress_throw: &raw mut suppress_errthrow,
    eval_depth: &raw mut EVAL_DEPTH,
    call_depth: &raw mut CALL_DEPTH,
    evalarg: &raw mut EVALARG_EVALUATE,
    cursor_line,
    // C MAX_FUNC_ARGS; `call` keeps a fixed 21-slot argument scratch.
    max_args: 20,
};
macro_rules! api_entry {($name:literal,$fn:ident,$f:ident,($($arg:ident:$ty:ty),*)->$ret:ty)=>{
    /// # Safety
    /// Retains the Neovim API entry point contract of the retired api/vimscript.c.
    #[unsafe(export_name = $name)]pub unsafe extern "C-unwind" fn $fn($($arg:$ty),*)->$ret{unsafe{$f(&reovim_api_vimscript_host,$($arg),*)}}
};}
api_entry!("nvim_exec2",nvim_exec2,exec,(id:u64,src:String,o:*const ExecOptions,e:*mut Error)->Dict);
api_entry!("exec_impl",entry_exec_impl,exec_impl,(id:u64,src:String,o:*const ExecOptions,e:*mut Error)->String);
api_entry!("nvim_command",nvim_command,command,(cmd:String,e:*mut Error)->());
api_entry!("nvim_eval",nvim_eval,eval,(expr:String,a:*mut Arena,e:*mut Error)->Object);
api_entry!("nvim_call_function",nvim_call_function,call_function,(name:String,args:Array,a:*mut Arena,e:*mut Error)->Object);
api_entry!("nvim_call_dict_function",nvim_call_dict_function,call_dict,(input:Object,name:String,args:Array,a:*mut Arena,e:*mut Error)->Object);
api_entry!("nvim_parse_expression",nvim_parse_expression,parse,(expr:String,flags:String,highlight:bool,a:*mut Arena,e:*mut Error)->Dict);

/// # Safety
/// `out` has room for `capacity` usize values.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_api_vimscript_layout(out: *mut usize, capacity: usize) -> usize {
    let values = [
        mem::size_of::<Host>(),
        mem::align_of::<Host>(),
        mem::offset_of!(Host, helpers),
        mem::offset_of!(Host, services),
        mem::offset_of!(Host, arrays),
        mem::offset_of!(Host, reader),
        mem::offset_of!(Host, parser),
        mem::offset_of!(Host, names),
        mem::offset_of!(Host, source),
        mem::offset_of!(Host, capture),
        mem::offset_of!(Host, silent),
        mem::offset_of!(Host, redirect_off),
        mem::offset_of!(Host, column),
        mem::offset_of!(Host, suppress_throw),
        mem::offset_of!(Host, eval_depth),
        mem::offset_of!(Host, call_depth),
        mem::offset_of!(Host, evalarg),
        mem::offset_of!(Host, cursor_line),
        mem::offset_of!(Host, max_args),
        mem::size_of::<ExecOptions>(),
        mem::align_of::<ExecOptions>(),
        mem::offset_of!(ExecOptions, output),
        mem::size_of::<viml::Line>(),
        mem::align_of::<viml::Line>(),
        mem::offset_of!(viml::Line, data),
        mem::offset_of!(viml::Line, size),
        mem::offset_of!(viml::Line, allocated),
        mem::size_of::<viml::Position>(),
        mem::align_of::<viml::Position>(),
        mem::offset_of!(viml::Position, line),
        mem::offset_of!(viml::Position, column),
        mem::size_of::<viml::State>(),
        mem::align_of::<viml::State>(),
        mem::offset_of!(viml::State, reader),
        mem::offset_of!(viml::State, position),
        mem::offset_of!(viml::State, stack),
        mem::offset_of!(viml::State, colors),
        mem::offset_of!(viml::State, can_continue),
        mem::size_of::<viml::Highlight>(),
        mem::align_of::<viml::Highlight>(),
        mem::offset_of!(viml::Highlight, start),
        mem::offset_of!(viml::Highlight, end),
        mem::offset_of!(viml::Highlight, group),
        mem::size_of::<ast::Node>(),
        mem::align_of::<ast::Node>(),
        mem::offset_of!(ast::Node, kind),
        mem::offset_of!(ast::Node, children),
        mem::offset_of!(ast::Node, next),
        mem::offset_of!(ast::Node, start),
        mem::offset_of!(ast::Node, length),
        mem::offset_of!(ast::Node, data),
        mem::size_of::<ast::Data>(),
        mem::align_of::<ast::Data>(),
        mem::size_of::<ast::Ast>(),
        mem::align_of::<ast::Ast>(),
        mem::offset_of!(ast::Ast, error),
        mem::offset_of!(ast::Ast, root),
        mem::size_of::<ast::Error>(),
        mem::align_of::<ast::Error>(),
        mem::offset_of!(ast::Error, message),
        mem::offset_of!(ast::Error, argument),
        mem::offset_of!(ast::Error, length),
        mem::size_of::<ast::Variable>(),
        mem::align_of::<ast::Variable>(),
        mem::offset_of!(ast::Variable, scope),
        mem::offset_of!(ast::Variable, identifier),
        mem::offset_of!(ast::Variable, length),
        mem::size_of::<ast::Environment>(),
        mem::align_of::<ast::Environment>(),
        mem::offset_of!(ast::Environment, identifier),
        mem::offset_of!(ast::Environment, length),
        mem::size_of::<ast::StringValue>(),
        mem::align_of::<ast::StringValue>(),
        mem::offset_of!(ast::StringValue, value),
        mem::offset_of!(ast::StringValue, size),
    ];
    if capacity >= values.len() {
        unsafe {
            ptr::copy_nonoverlapping(values.as_ptr(), out, values.len());
        }
    }
    values.len()
}
