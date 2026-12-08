//! Legacy API adapters retain old indexing, option scope and partial-result contracts.
#![allow(clippy::too_many_arguments)]
use super::{buffer, dispatch, extmark, helpers, vimscript};
use crate::{
    allocation::{self, Arena},
    decoration::{
        self, ApiArray as Array, ApiData, ApiDict as Dict, ApiError as Error, ApiObject as Object,
        ApiString as String, NativeVec, VirtText,
    },
    highlight_group, options, upcalls as executor,
    value::Dict as VimDict,
};
use core::{
    cell::RefCell,
    ffi::{CStr, c_void},
    mem, ptr,
};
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
use super::helpers::set_validation as fail;
use crate::screen::load as fields;
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum VarScope {
    Buffer,
    Window,
    Tabpage,
    Global,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(i32)]
enum OptionScope {
    Global = 0,
    Window = 1,
    Buffer = 2,
}

impl OptionScope {
    const fn get_flags(self) -> i32 {
        match self {
            Self::Global => 1,
            Self::Window | Self::Buffer => 2,
        }
    }

    const fn set_flags(self, has_global_scope: bool) -> i32 {
        match self {
            Self::Window if !has_global_scope => 0,
            Self::Global => 1,
            Self::Window | Self::Buffer => 2,
        }
    }
}

fn invalid(e: &mut Error, key: &CStr, text: *const u8, n: i64, is_string: bool) {
    // SAFETY: `key` is a valid C string and `text` is either null or a valid NUL-terminated string.
    unsafe { helpers::invalid(e, key.as_ptr().cast(), text, n, is_string) }
}
fn expect(e: &mut Error, key: &CStr, want: *const u8, kind: i32) {
    // SAFETY: `key` and `want` are valid NUL-terminated C strings.
    unsafe {
        helpers::expected(
            e,
            key.as_ptr().cast(),
            want,
            helpers::reovim_api_api_typename(kind),
        )
    }
}
unsafe fn add(a: &mut Array, o: Object) {
    // SAFETY: Caller pre-allocated `a.items` with `a.size < a.capacity`.
    unsafe {
        a.items.add(a.size).write(o);
        a.size += 1;
    }
}
use super::helpers::reovim_api_find_buffer_by_handle as buffer;
use super::helpers::reovim_api_find_window_by_handle as window;
fn exec(id: u64, src: String, output: bool, e: &mut Error) -> String {
    // SAFETY: Caller supplies a valid API `src` string and `e` out-param on the main thread.
    unsafe { vimscript::exec_impl(id, src, &vimscript::ExecOptions { output }, e) }
}
fn command_output(id: u64, src: String, e: &mut Error) -> String {
    exec(id, src, true, e)
}
fn lua(code: String, args: Array, a: *mut Arena, e: &mut Error) -> Object {
    // SAFETY: Caller supplies valid `code`/`args` API values and `a` arena on the main thread.
    unsafe { executor::reovim_lua_exec(code, ptr::null(), args, 0, a, e) }
}
fn number(id: i32, e: &mut Error) -> i64 {
    // SAFETY: Buffer handle lookup and field read run on the main thread.
    unsafe {
        let b = buffer(id, e);
        if b.is_null() {
            0
        } else {
            i64::from(fields::<i32>(b, crate::api::helpers::BUFFER_HANDLE))
        }
    }
}
fn src2ns(source: &mut i64) -> u32 {
    if *source == 0 {
        // SAFETY: Creating an anonymous namespace runs on the main thread.
        *source = unsafe {
            extmark::reovim_api_create_namespace(String {
                data: ptr::null_mut(),
                size: 0,
            })
        };
    }
    if *source < 0 {
        (1u32 << 31) - 1
    } else {
        *source as u32
    }
}
use extmark::reovim_api_clear_namespace as clear;
fn highlight(
    b: i32,
    mut ns: i64,
    name: String,
    line: i64,
    start: i64,
    mut end: i64,
    e: &mut Error,
) -> i64 {
    // SAFETY: Buffer lookup, highlight group lookup, and `extmark_set` run on the main thread.
    unsafe {
        let buf = buffer(b, e);
        if buf.is_null() {
            return 0;
        }
        if line < 0 || line >= crate::api::helpers::helpers_hf::max_line() {
            invalid(e, c"line number", c"out of range".as_ptr().cast(), 0, false);
            return 0;
        }
        if start < 0 || start > crate::api::helpers::helpers_hf::max_column() {
            invalid(e, c"column", c"out of range".as_ptr().cast(), 0, false);
            return 0;
        }
        if end < 0 || end > crate::api::helpers::helpers_hf::max_column() {
            end = crate::api::helpers::helpers_hf::max_column();
        }
        let namespace = src2ns(&mut ns);
        if line >= fields::<i32>(buf, crate::api::helpers::BUFFER_LINES) as i64 {
            return ns;
        }
        if name.size == 0 {
            return ns;
        }
        let group = highlight_group::reovim_syn_check_group(name.data, name.size);
        let mut end_line = line as i32;
        if end == crate::api::helpers::helpers_hf::max_column() {
            end = 0;
            end_line += 1;
        }
        let decor = decoration::InlineDecoration {
            ext: false,
            data: decoration::InlineData {
                highlight: decoration::InlineHighlight {
                    flags: 0,
                    priority: 0x1000,
                    highlight: group,
                    conceal_char: 0,
                },
            },
        };
        crate::extmark::extmark_set(
            buf,
            namespace,
            ptr::null_mut(),
            line as i32,
            start as i32,
            end_line,
            end as i32,
            decor,
            MT_FLAG_DECOR_HL,
            true,
            false,
            false,
            false,
            ptr::null_mut(),
        );
        ns
    }
}
fn virtual_text(
    b: i32,
    mut source: i64,
    line: i64,
    chunks: Array,
    _o: *const u8,
    e: &mut Error,
) -> i64 {
    // SAFETY: Buffer lookup, virt-text parsing, and `extmark_set` run on the main thread.
    unsafe {
        let buf = buffer(b, e);
        if buf.is_null() {
            return 0;
        }
        if line < 0 || line >= crate::api::helpers::helpers_hf::max_line() {
            fail(e, b"Line number outside range");
            return 0;
        }
        let ns = src2ns(&mut source);
        let mut width = 0;
        let text = extmark::reovim_api_parse_virt_text(chunks, e, &mut width);
        if e.kind != -1 {
            return 0;
        }
        let existing = decoration::reovim_decor_find_virttext(buf, line as i32, ns as u64);
        if !existing.is_null() {
            decoration::reovim_clear_virttext(ptr::addr_of_mut!((*existing).data.text));
            (*existing).data.text = text;
            (*existing).width = width;
            return source;
        }
        let vt = allocation::reovim_xcalloc(1, mem::size_of::<VirtText>()).cast::<VirtText>();
        (*vt).data.text = text;
        (*vt).width = width;
        let decor = decoration::InlineDecoration {
            ext: true,
            data: decoration::InlineData {
                ext: decoration::ExtDecoration {
                    sign_index: u32::MAX,
                    virtual_text: vt,
                },
            },
        };
        crate::extmark::extmark_set(
            buf,
            ns,
            ptr::null_mut(),
            line as i32,
            0,
            -1,
            -1,
            decor,
            0,
            true,
            false,
            false,
            false,
            ptr::null_mut(),
        );
        source
    }
}
fn hl_id(id: i64, rgb: bool, a: *mut Arena, e: &mut Error) -> Dict {
    // SAFETY: Highlight table lookup and attribute dict construction run on the main thread.
    unsafe {
        let empty = Dict {
            size: 0,
            capacity: 0,
            items: ptr::null_mut(),
        };
        if highlight_group::boundary::reovim_group_syn_get_final_id(id as i32) == 0 {
            invalid(e, c"highlight id", ptr::null(), id, false);
            return empty;
        }
        let attr = highlight_group::boundary::reovim_group_syn_id2attr(id as i32);
        crate::highlight::core::abi::reovim_hlcore_hl_get_attr_by_id(attr as i64, rgb, a, e)
    }
}
fn hl_name(name: String, rgb: bool, a: *mut Arena, e: &mut Error) -> Dict {
    // SAFETY: `name.data` is NUL-terminated and highlight lookup runs on the main thread.
    let id = unsafe {
        let length = CStr::from_ptr(name.data.cast()).count_bytes();
        highlight_group::reovim_syn_name2id_len(name.data, length)
    };
    if id == 0 {
        invalid(e, c"highlight name", name.data, 0, true);
        return Dict {
            size: 0,
            capacity: 0,
            items: ptr::null_mut(),
        };
    }
    hl_id(id as i64, rgb, a, e)
}
fn index(index: i64) -> i64 {
    if index < 0 {
        index.wrapping_sub(1)
    } else {
        index
    }
}
fn insert(b: i32, line: i64, lines: Array, a: *mut Arena, e: &mut Error) {
    // SAFETY: Caller supplies valid `lines` array and `a` arena on the main thread.
    unsafe { buffer::reovim_api_buffer_set_lines(0, b, line, line, true, lines, a, e) }
}
fn get_slice(
    b: i32,
    start: i64,
    end: i64,
    include_start: bool,
    include_end: bool,
    a: *mut Arena,
    e: &mut Error,
) -> Array {
    // SAFETY: Caller supplies valid `a` arena on the main thread.
    unsafe {
        buffer::reovim_api_buffer_get_lines(
            0,
            b,
            index(start).wrapping_add(i64::from(!include_start)),
            index(end).wrapping_add(i64::from(include_end)),
            false,
            a,
            ptr::null_mut(),
            e,
        )
    }
}
fn set_slice(
    b: i32,
    start: i64,
    end: i64,
    include_start: bool,
    include_end: bool,
    lines: Array,
    a: *mut Arena,
    e: &mut Error,
) {
    // SAFETY: Caller supplies valid `lines` array and `a` arena on the main thread.
    unsafe {
        buffer::reovim_api_buffer_set_lines(
            0,
            b,
            index(start).wrapping_add(i64::from(!include_start)),
            index(end).wrapping_add(i64::from(include_end)),
            false,
            lines,
            a,
            e,
        )
    }
}
fn vars(
    scope: VarScope,
    id: i32,
    name: String,
    value: Object,
    delete: bool,
    a: *mut Arena,
    e: &mut Error,
) -> Object {
    // SAFETY: Handle lookups, dict field loads, and `dict_set_var` run on the main thread.
    unsafe {
        let d = match scope {
            VarScope::Buffer => {
                let p = buffer(id, e);
                if p.is_null() {
                    return NIL;
                }
                fields::<*mut VimDict>(p, crate::value::window::BUFFER_VARS)
            }
            VarScope::Window => {
                let p = window(id, e);
                if p.is_null() {
                    return NIL;
                }
                fields::<*mut VimDict>(p, crate::value::window::WIN_VARS)
            }
            VarScope::Tabpage => {
                let p = helpers::reovim_api_find_tab_by_handle(id, e);
                if p.is_null() {
                    return NIL;
                }
                fields::<*mut VimDict>(p, crate::value::window::TAB_VARS)
            }
            VarScope::Global => crate::value::expression::evaluator::eval_host::global_dict(),
        };
        helpers::reovim_api_dict_set_var(d, name, value, delete, true, a, e)
    }
}
macro_rules! scope_vars {
    ($set:ident,$del:ident,$scope:expr) => {
        fn $set(id: i32, name: String, value: Object, a: *mut Arena, e: &mut Error) -> Object {
            vars($scope, id, name, value, false, a, e)
        }
        fn $del(id: i32, name: String, a: *mut Arena, e: &mut Error) -> Object {
            vars($scope, id, name, NIL, true, a, e)
        }
    };
}
scope_vars!(buffer_set_var, buffer_del_var, VarScope::Buffer);
scope_vars!(window_set_var, window_del_var, VarScope::Window);
scope_vars!(tab_set_var, tab_del_var, VarScope::Tabpage);
fn global_set_var(name: String, value: Object, a: *mut Arena, e: &mut Error) -> Object {
    vars(VarScope::Global, 0, name, value, false, a, e)
}
fn global_del_var(name: String, a: *mut Arena, e: &mut Error) -> Object {
    vars(VarScope::Global, 0, name, NIL, true, a, e)
}
fn option_info(name: String, a: *mut Arena, e: &mut Error) -> Dict {
    // SAFETY: `current_buffer`/`current_window` and `reovim_get_vimoption` run on the main thread.
    unsafe {
        options::reovim_get_vimoption(
            options::OptionString {
                data: name.data,
                size: name.size,
            },
            1,
            *crate::api::helpers::helpers_hf::current_buffer(),
            *crate::api::helpers::helpers_hf::current_window(),
            a.cast(),
            e,
        )
    }
}
fn get_option(from: *mut c_void, scope: OptionScope, name: String, e: &mut Error) -> Object {
    if name.size == 0 {
        invalid(e, c"option name", c"<empty>".as_ptr().cast(), 0, true);
        return NIL;
    }
    // SAFETY: `name.data` is NUL-terminated and option lookups run on the main thread.
    unsafe {
        let idx = options::lookup::reovim_find_option(name.data);
        if idx == -1 {
            invalid(e, c"option name", name.data, 0, true);
            return NIL;
        }
        let mut value = options::OptionValue {
            kind: -1,
            data: options::OptionData { number: 0 },
        };
        if options::reovim_option_has_scope(idx, scope as i32) {
            value =
                options::reovim_get_option_value_for(idx, scope.get_flags(), scope as i32, from, e);
            if e.kind != -1 {
                return NIL;
            }
        }
        if value.kind == -1 {
            invalid(e, c"option name", name.data, 0, true);
            return NIL;
        }
        options::reovim_optval_as_object(value)
    }
}
fn set_option(
    id: u64,
    to: *mut c_void,
    scope: OptionScope,
    name: String,
    value: Object,
    e: &mut Error,
) {
    if name.size == 0 {
        invalid(e, c"option name", c"<empty>".as_ptr().cast(), 0, true);
        return;
    }
    // SAFETY: `name.data` is NUL-terminated and option mutation runs on the main thread.
    unsafe {
        let idx = options::lookup::reovim_find_option(name.data);
        if idx == -1 {
            invalid(e, c"option name", name.data, 0, true);
            return;
        }
        let mut invalid_type = false;
        let value_ = options::reovim_object_as_optval(value, &mut invalid_type);
        if invalid_type {
            expect(
                e,
                c"value",
                c"valid option type".as_ptr().cast(),
                value.kind,
            );
            return;
        }
        let flags = scope.set_flags(options::reovim_option_has_scope(idx, 0));
        let context = helpers::reovim_api_api_set_sctx(id);
        options::reovim_set_option_value_for(name.data, idx, value_, flags, scope as i32, to, e);
        *crate::api::helpers::helpers_hf::script() = context;
    }
}
fn global_get_option(name: String, e: &mut Error) -> Object {
    get_option(ptr::null_mut(), OptionScope::Global, name, e)
}
fn global_set_option(id: u64, name: String, value: Object, e: &mut Error) {
    set_option(id, ptr::null_mut(), OptionScope::Global, name, value, e)
}
macro_rules! local_options {
    ($get:ident,$set:ident,$find:ident,$scope:expr) => {
        fn $get(id: i32, name: String, e: &mut Error) -> Object {
            // SAFETY: Handle lookup runs on the main thread.
            let p = unsafe { $find(id, e) };
            if p.is_null() {
                NIL
            } else {
                get_option(p, $scope, name, e)
            }
        }
        fn $set(c: u64, id: i32, name: String, value: Object, e: &mut Error) {
            // SAFETY: Handle lookup runs on the main thread.
            let p = unsafe { $find(id, e) };
            if !p.is_null() {
                set_option(c, p, $scope, name, value, e);
            }
        }
    };
}
local_options!(
    buffer_get_option,
    buffer_set_option,
    buffer,
    OptionScope::Buffer
);
local_options!(
    window_get_option,
    window_set_option,
    window,
    OptionScope::Window
);
fn atomic(id: u64, calls: Array, a: *mut Arena, e: &mut Error) -> Array {
    // SAFETY: Caller supplies valid `calls` array and `a` arena on the main thread.
    unsafe {
        let mut rv = helpers::arena_array(a, 2);
        let mut results = helpers::arena_array(a, calls.size);
        let mut nested = Error {
            kind: -1,
            message: ptr::null_mut(),
        };
        let call_items = if calls.size > 0 && !calls.items.is_null() {
            core::slice::from_raw_parts(calls.items, calls.size)
        } else {
            &[]
        };
        let mut failed_idx = 0usize;
        let mut malformed = false;
        for (i, &item) in call_items.iter().enumerate() {
            failed_idx = i;
            if item.kind != 5 {
                expect(
                    e,
                    c"'calls' item",
                    helpers::reovim_api_api_typename(5),
                    item.kind,
                );
                malformed = true;
                break;
            }
            let call = item.data.array;
            if call.size != 2 {
                helpers::expected(
                    e,
                    c"'calls' item".as_ptr().cast(),
                    c"2-item Array".as_ptr().cast(),
                    ptr::null(),
                );
                malformed = true;
                break;
            }
            let pair = core::slice::from_raw_parts(call.items, 2);
            let name = pair[0];
            let args = pair[1];
            if name.kind != 4 {
                expect(e, c"name", helpers::reovim_api_api_typename(4), name.kind);
                malformed = true;
                break;
            }
            if args.kind != 5 {
                expect(
                    e,
                    c"call args",
                    helpers::reovim_api_api_typename(5),
                    args.kind,
                );
                malformed = true;
                break;
            }
            let handler = dispatch::reovim_api_dispatch_native(
                name.data.string.data,
                name.data.string.size,
                &mut nested,
            );
            if nested.kind != -1 {
                break;
            }
            let result = handler.function.expect("resolved API handler")(
                id,
                args.data.array,
                a,
                &mut nested,
            );
            if nested.kind != -1 {
                break;
            }
            add(&mut results, helpers::reovim_api_copy_object(result, a));
            if handler.allocated {
                helpers::free_object(result);
            }
        }
        if !malformed {
            add(&mut rv, array(results));
            if nested.kind != -1 {
                let mut error = helpers::arena_array(a, 3);
                add(&mut error, integer(failed_idx as i64));
                add(&mut error, integer(nested.kind as i64));
                let text = CStr::from_ptr(nested.message.cast()).to_bytes();
                add(
                    &mut error,
                    string(helpers::arena_string(
                        a,
                        String {
                            data: nested.message,
                            size: text.len(),
                        },
                    )),
                );
                add(&mut rv, array(error));
            } else {
                add(&mut rv, NIL);
            }
        }
        helpers::reovim_api_api_clear_error_native(&mut nested);
        rv
    }
}
fn noop(_id: u64, _event: String) {}
const LINE_BUFFER_STEADY_CAP: usize = 4096;

/// Safe Rust line accumulator for `nvim_out_write` / `nvim_err_write` / `nvim_err_writeln`.
/// Translates embedded NULs to `\n` and flushes NUL-terminated lines on `\n`, recycling
/// steady-state capacity without holding a borrow across reentrant message callbacks.
struct LineBuffer {
    buf: Vec<u8>,
}

impl LineBuffer {
    const fn new() -> Self {
        Self { buf: Vec::new() }
    }

    fn push_byte(&mut self, c: u8) -> Option<Vec<u8>> {
        if c == b'\n' {
            self.buf.push(0);
            Some(mem::take(&mut self.buf))
        } else {
            if self.buf.capacity() == 0 {
                self.buf.reserve(LINE_BUFFER_STEADY_CAP);
            }
            self.buf.push(if c == 0 { b'\n' } else { c });
            None
        }
    }

    fn recycle(&mut self, mut flushed: Vec<u8>) {
        if self.buf.is_empty() && flushed.capacity() <= LINE_BUFFER_STEADY_CAP {
            flushed.clear();
            self.buf = flushed;
        }
    }
}

std::thread_local! {
    static OUTPUT: RefCell<LineBuffer> = const { RefCell::new(LineBuffer::new()) };
    static ERRORS: RefCell<LineBuffer> = const { RefCell::new(LineBuffer::new()) };
}

fn emit_byte(error: bool, c: u8) {
    let slot = if error { &ERRORS } else { &OUTPUT };
    let flushed = slot.with_borrow_mut(|lb| lb.push_byte(c));
    if let Some(line) = flushed {
        // SAFETY: `line` is NUL-terminated by `LineBuffer::push_byte`, and no borrow on
        // `slot` is held while `reovim_emsg`/`reovim_msg` may reentrantly write.
        unsafe {
            if error {
                crate::message::reovim_emsg(line.as_ptr());
            } else {
                crate::message::reovim_msg(line.as_ptr(), 0);
            }
        }
        if reovim_base::editor_globals::msg_silent() == 0 {
            reovim_base::editor_globals::set_msg_didout(true);
        }
        slot.with_borrow_mut(|lb| lb.recycle(line));
    }
}

fn write(message: String, error: bool, writeln: bool) {
    // SAFETY: Caller supplies a valid `message` slice (`message.data` readable for `message.size`)
    // on the main editor thread.
    unsafe {
        *crate::api::vim::vim_hf::no_wait_return() += 1;
        let bytes = if message.size == 0 {
            &[]
        } else {
            core::slice::from_raw_parts(message.data, message.size)
        };
        for &byte in bytes {
            if *crate::message::host::interrupt() {
                break;
            }
            emit_byte(error, byte);
        }
        if writeln {
            emit_byte(error, b'\n');
        }
        *crate::api::vim::vim_hf::no_wait_return() -= 1;
        crate::message::reovim_msg_end();
    }
}
fn out(s: String) {
    write(s, false, false)
}
fn err(s: String) {
    write(s, true, false)
}
fn errln(s: String) {
    write(s, true, true)
}
/// Calls Lua `vim.notify`, which users may override.
fn notify(msg: String, level: i64, opts: Dict, a: *mut Arena, e: &mut Error) -> Object {
    let mut items = [
        string(msg),
        integer(level),
        Object {
            kind: 6,
            data: ApiData { dict: opts },
        },
    ];
    let args = Array {
        size: 3,
        capacity: 3,
        items: items.as_mut_ptr(),
    };
    let code = c"return vim.notify(...)";
    lua(
        String {
            data: code.as_ptr().cast_mut().cast(),
            size: code.to_bytes().len(),
        },
        args,
        a,
        e,
    )
}
/// `MT_FLAG_DECOR_HL` (`marktree.h`: `((uint16_t)1) << 8`).
const MT_FLAG_DECOR_HL: u16 = 1 << 8;
// Retired `api/deprecated.c` entry points: exact C names and ABI, calling the Rust kernels
// directly with the Rust-owned Host table.
macro_rules! entry {
    ($rust:ident=$symbol:literal,safe,($($arg:ident:$ty:ty),*)->$ret:ty,$body:expr) => {
        /// # Safety
        /// Retains the retired C entry point's argument, ownership and lifetime contract.
        pub unsafe extern "C-unwind" fn $rust($($arg:$ty),*) -> $ret {
            $body
        }
    };
    ($rust:ident=$symbol:literal,($($arg:ident:$ty:ty),*)->$ret:ty,$body:expr) => {
        /// # Safety
        /// Retains the retired C entry point's argument, ownership and lifetime contract.
        pub unsafe extern "C-unwind" fn $rust($($arg:$ty),*) -> $ret {
            // SAFETY: C API caller satisfies Neovim's `api/deprecated.c` entry-point contract.
            unsafe { $body }
        }
    };
}
macro_rules! entry_export {
    ($rust:ident=$symbol:literal,safe,($($arg:ident:$ty:ty),*)->$ret:ty,$body:expr) => {
        /// # Safety
        /// Retains the retired C entry point's argument, ownership and lifetime contract.
        #[unsafe(export_name=$symbol)]
        pub unsafe extern "C-unwind" fn $rust($($arg:$ty),*) -> $ret {
            $body
        }
    };
    ($rust:ident=$symbol:literal,($($arg:ident:$ty:ty),*)->$ret:ty,$body:expr) => {
        /// # Safety
        /// Retains the retired C entry point's argument, ownership and lifetime contract.
        #[unsafe(export_name=$symbol)]
        pub unsafe extern "C-unwind" fn $rust($($arg:$ty),*) -> $ret {
            // SAFETY: C API caller satisfies Neovim's `api/deprecated.c` entry-point contract.
            unsafe { $body }
        }
    };
}
entry!(entry_nvim_exec="nvim_exec",(id:u64,src:String,output:bool,e:*mut Error)->String,exec(id,src,output,&mut *e));
entry!(entry_nvim_command_output="nvim_command_output",(id:u64,src:String,e:*mut Error)->String,command_output(id,src,&mut *e));
entry_export!(entry_nvim_execute_lua="nvim_execute_lua",(code:String,args:Array,a:*mut Arena,e:*mut Error)->Object,lua(code,args,a,&mut *e));
entry!(entry_nvim_buf_get_number="nvim_buf_get_number",(id:i32,e:*mut Error)->i64,number(id,&mut *e));
entry!(entry_nvim_buf_clear_highlight="nvim_buf_clear_highlight",(b:i32,ns:i64,start:i64,end:i64,e:*mut Error)->(),clear(b,ns,start,end,e));
entry!(entry_nvim_buf_add_highlight="nvim_buf_add_highlight",(b:i32,ns:i64,name:String,line:i64,start:i64,end:i64,e:*mut Error)->i64,highlight(b,ns,name,line,start,end,&mut *e));
entry!(entry_nvim_buf_set_virtual_text="nvim_buf_set_virtual_text",(b:i32,source:i64,line:i64,chunks:Array,o:*const u8,e:*mut Error)->i64,virtual_text(b,source,line,chunks,o,&mut *e));
entry!(entry_nvim_get_hl_by_id="nvim_get_hl_by_id",(id:i64,rgb:bool,a:*mut Arena,e:*mut Error)->Dict,hl_id(id,rgb,a,&mut *e));
entry!(entry_nvim_get_hl_by_name="nvim_get_hl_by_name",(name:String,rgb:bool,a:*mut Arena,e:*mut Error)->Dict,hl_name(name,rgb,a,&mut *e));
entry_export!(entry_buffer_insert="buffer_insert",(b:i32,line:i64,lines:Array,a:*mut Arena,e:*mut Error)->(),insert(b,line,lines,a,&mut *e));
entry_export!(entry_buffer_get_line_slice="buffer_get_line_slice",(b:i32,start:i64,end:i64,include_start:bool,include_end:bool,a:*mut Arena,e:*mut Error)->Array,get_slice(b,start,end,include_start,include_end,a,&mut *e));
entry_export!(entry_buffer_set_line_slice="buffer_set_line_slice",(b:i32,start:i64,end:i64,include_start:bool,include_end:bool,lines:Array,a:*mut Arena,e:*mut Error)->(),set_slice(b,start,end,include_start,include_end,lines,a,&mut *e));
entry_export!(entry_buffer_set_var="buffer_set_var",(b:i32,name:String,value:Object,a:*mut Arena,e:*mut Error)->Object,buffer_set_var(b,name,value,a,&mut *e));
entry_export!(entry_buffer_del_var="buffer_del_var",(b:i32,name:String,a:*mut Arena,e:*mut Error)->Object,buffer_del_var(b,name,a,&mut *e));
entry_export!(entry_window_set_var="window_set_var",(w:i32,name:String,value:Object,a:*mut Arena,e:*mut Error)->Object,window_set_var(w,name,value,a,&mut *e));
entry_export!(entry_window_del_var="window_del_var",(w:i32,name:String,a:*mut Arena,e:*mut Error)->Object,window_del_var(w,name,a,&mut *e));
entry_export!(entry_tabpage_set_var="tabpage_set_var",(t:i32,name:String,value:Object,a:*mut Arena,e:*mut Error)->Object,tab_set_var(t,name,value,a,&mut *e));
entry_export!(entry_tabpage_del_var="tabpage_del_var",(t:i32,name:String,a:*mut Arena,e:*mut Error)->Object,tab_del_var(t,name,a,&mut *e));
entry_export!(entry_vim_set_var="vim_set_var",(name:String,value:Object,a:*mut Arena,e:*mut Error)->Object,global_set_var(name,value,a,&mut *e));
entry_export!(entry_vim_del_var="vim_del_var",(name:String,a:*mut Arena,e:*mut Error)->Object,global_del_var(name,a,&mut *e));
entry!(entry_nvim_get_option_info="nvim_get_option_info",(name:String,a:*mut Arena,e:*mut Error)->Dict,option_info(name,a,&mut *e));
entry!(entry_nvim_set_option="nvim_set_option",(id:u64,name:String,value:Object,e:*mut Error)->(),global_set_option(id,name,value,&mut *e));
entry!(entry_nvim_get_option="nvim_get_option",(name:String,e:*mut Error)->Object,global_get_option(name,&mut *e));
entry!(entry_nvim_buf_get_option="nvim_buf_get_option",(b:i32,name:String,e:*mut Error)->Object,buffer_get_option(b,name,&mut *e));
entry!(entry_nvim_buf_set_option="nvim_buf_set_option",(id:u64,b:i32,name:String,value:Object,e:*mut Error)->(),buffer_set_option(id,b,name,value,&mut *e));
entry!(entry_nvim_win_get_option="nvim_win_get_option",(w:i32,name:String,e:*mut Error)->Object,window_get_option(w,name,&mut *e));
entry!(entry_nvim_win_set_option="nvim_win_set_option",(id:u64,w:i32,name:String,value:Object,e:*mut Error)->(),window_set_option(id,w,name,value,&mut *e));
entry_export!(entry_nvim_call_atomic="nvim_call_atomic",(id:u64,calls:Array,a:*mut Arena,e:*mut Error)->Array,atomic(id,calls,a,&mut *e));
entry_export!(entry_nvim_subscribe="nvim_subscribe",safe,(id:u64,event:String)->(),noop(id,event));
entry_export!(entry_nvim_unsubscribe="nvim_unsubscribe",safe,(id:u64,event:String)->(),noop(id,event));
entry!(entry_nvim_out_write="nvim_out_write",safe,(s:String)->(),out(s));
entry!(entry_nvim_err_write="nvim_err_write",safe,(s:String)->(),err(s));
entry!(entry_nvim_err_writeln="nvim_err_writeln",safe,(s:String)->(),errln(s));
entry!(entry_nvim_notify="nvim_notify",(msg:String,level:i64,opts:Dict,a:*mut Arena,e:*mut Error)->Object,notify(msg,level,opts,a,&mut *e));
// The three legacy line entries were thin relays into the buffer API's Rust kernels.
macro_rules! buffer_entry{($rust:ident=$symbol:literal,$f:ident,($($arg:ident:$ty:ty),*)->$ret:ty)=>{
 /// # Safety
 /// Retains the retired C entry point's argument, ownership and lifetime contract.
 #[unsafe(export_name=$symbol)]pub unsafe extern "C-unwind" fn $rust($($arg:$ty),*)->$ret{unsafe{buffer::$f($($arg),*)}}
};}
buffer_entry!(entry_buffer_get_line="buffer_get_line",reovim_api_buffer_legacy_get_line,(b:i32,index:i64,a:*mut Arena,e:*mut Error)->String);
buffer_entry!(entry_buffer_set_line="buffer_set_line",reovim_api_buffer_legacy_set_line,(b:i32,index:i64,line:String,a:*mut Arena,e:*mut Error)->());
buffer_entry!(entry_buffer_del_line="buffer_del_line",reovim_api_buffer_legacy_del_line,(b:i32,index:i64,a:*mut Arena,e:*mut Error)->());

#[cfg(test)]
mod deprecated_safe_tests {
    use super::{LINE_BUFFER_STEADY_CAP, LineBuffer, index};

    #[test]
    fn negative_line_index_shifts_by_one_for_legacy_api() {
        assert_eq!(index(0), 0);
        assert_eq!(index(1), 1);
        assert_eq!(index(42), 42);
        assert_eq!(index(-1), -2);
        assert_eq!(index(-5), -6);
        assert_eq!(index(i64::MIN), i64::MAX);
    }

    #[test]
    fn line_buffer_translates_nul_flushes_on_newline_and_recycles() {
        let mut lb = LineBuffer::new();
        assert_eq!(lb.push_byte(b'a'), None);
        assert_eq!(lb.push_byte(0), None);
        assert_eq!(lb.push_byte(b'b'), None);
        let flushed = lb.push_byte(b'\n').expect("flush on newline");
        assert_eq!(flushed, b"a\nb\0");
        lb.recycle(flushed);
        assert!(lb.buf.is_empty());
        assert!(lb.buf.capacity() >= LINE_BUFFER_STEADY_CAP);

        // Oversized flushed buffer is dropped rather than retained.
        let oversized = Vec::with_capacity(LINE_BUFFER_STEADY_CAP * 2);
        let mut lb2 = LineBuffer::new();
        lb2.recycle(oversized);
        assert_eq!(lb2.buf.capacity(), 0);
    }

    #[test]
    fn option_scope_flags_match_legacy_api_contract() {
        use super::OptionScope;
        assert_eq!(OptionScope::Global.get_flags(), 1);
        assert_eq!(OptionScope::Window.get_flags(), 2);
        assert_eq!(OptionScope::Buffer.get_flags(), 2);

        assert_eq!(OptionScope::Global.set_flags(true), 1);
        assert_eq!(OptionScope::Global.set_flags(false), 1);
        assert_eq!(OptionScope::Window.set_flags(false), 0);
        assert_eq!(OptionScope::Window.set_flags(true), 2);
        assert_eq!(OptionScope::Buffer.set_flags(false), 2);
        assert_eq!(OptionScope::Buffer.set_flags(true), 2);
    }
}
