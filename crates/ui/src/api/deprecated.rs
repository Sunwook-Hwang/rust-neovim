//! Legacy API adapters retain old indexing, option scope and partial-result contracts.
#![allow(clippy::too_many_arguments)]
use super::helpers::{ApiOwned, OwnedObject};
use super::{buffer, dispatch, extmark, helpers, vimscript};
use crate::script::{
    Call, Keep,
    api_value::{array_items, string_bytes},
};
use crate::{
    allocation::{self, Arena},
    decoration::{
        self, ApiArray as Array, ApiData, ApiDict as Dict, ApiError as Error, ApiObject as Object,
        ApiString as String, NativeVec, VirtText,
    },
    highlight_group, options, upcalls as executor,
};
use core::{
    cell::RefCell,
    ffi::{CStr, c_void},
    mem, ptr,
};
use reovim_state::script::{api_object::ApiArena, keyset::KeyDict_empty as EmptyOptions};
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
use super::{helpers::set_validation as fail, variables::Scope};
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

fn invalid(e: &mut Error, key: &CStr, text: Option<&[u8]>, n: i64, is_string: bool) {
    helpers::invalid_cstr(e, key, text, n, is_string);
}
fn expect(e: &mut Error, key: &CStr, want: &[u8], kind: i32) {
    let actual = helpers::ApiObjectKind::from_raw(kind)
        .unwrap_or_else(|| std::process::abort())
        .type_name()
        .to_bytes();
    helpers::expect_cstr_bytes(e, key, want, Some(actual));
}
fn exec(id: u64, src: String, output: bool, e: &mut Error) -> ApiOwned<String> {
    vimscript::exec_impl(id, src, &vimscript::ExecOptions { output }, e)
}
fn command_output(id: u64, src: String, e: &mut Error) -> ApiOwned<String> {
    exec(id, src, true, e)
}
fn lua(code: String, args: Array, a: Option<&mut Arena>, e: &mut Error) -> Object {
    Call::new(array_items(&args), Keep::First).chunk_in(string_bytes(&code), a, e)
}
fn number(id: i32, e: &mut Error) -> i64 {
    helpers::find_buffer_live(id, e).map_or(0, |b| i64::from(b.number()))
}
fn src2ns(source: &mut i64) -> u32 {
    if *source == 0 {
        *source = extmark::create_namespace(String {
            data: ptr::null_mut(),
            size: 0,
        });
    }
    if *source < 0 {
        (1u32 << 31) - 1
    } else {
        *source as u32
    }
}
use extmark::clear;
fn highlight(
    b: i32,
    mut ns: i64,
    name: String,
    line: i64,
    start: i64,
    mut end: i64,
    e: &mut Error,
) -> i64 {
    let Some(buf) = helpers::find_buffer_live(b, e) else {
        return 0;
    };
    if line < 0 || line >= crate::api::helpers::helpers_hf::max_line() {
        invalid(e, c"line number", Some(b"out of range"), 0, false);
        return 0;
    }
    if start < 0 || start > crate::api::helpers::helpers_hf::max_column() {
        invalid(e, c"column", Some(b"out of range"), 0, false);
        return 0;
    }
    if end < 0 || end > crate::api::helpers::helpers_hf::max_column() {
        end = crate::api::helpers::helpers_hf::max_column();
    }
    let namespace = src2ns(&mut ns);
    if line >= buf.line_count() as i64 {
        return ns;
    }
    if name.size == 0 {
        return ns;
    }
    let group = highlight_group::check_group(super::helpers::string_bytes(&name));
    // SAFETY: `buf` is a live `buf_T` and `extmark_set` runs on the main thread.
    unsafe {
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
        let mark = crate::extmark::NewMark {
            start: (line as i32, start as i32),
            end: Some((end_line, end as i32)),
            decor,
            decor_flags: MT_FLAG_DECOR_HL,
            right: true,
            end_right: false,
            no_undo: false,
            invalidate: false,
        };
        crate::extmark::extmark_set(
            &mut reovim_base::typed_refs::LiveBufferMut::from_raw(buf.as_ptr())
                .expect("a live buffer"),
            namespace,
            0,
            &mark,
        );
        ns
    }
}
fn virtual_text(b: i32, mut source: i64, line: i64, chunks: Array, e: &mut Error) -> i64 {
    let Some(buf) = helpers::find_buffer_live(b, e) else {
        return 0;
    };
    if line < 0 || line >= crate::api::helpers::helpers_hf::max_line() {
        fail(e, b"Line number outside range");
        return 0;
    }
    let ns = src2ns(&mut source);
    let mut width = 0;
    let text = extmark::parse_text(chunks, e, Some(&mut width));
    if e.kind != -1 {
        return 0;
    }
    // SAFETY: `buf` is a live `buf_T`, virt-text allocation and `extmark_set` run on the main thread.
    unsafe {
        let buf_ptr = buf.as_ptr();
        let existing = decoration::reovim_decor_find_virttext(buf_ptr, line as i32, ns as u64);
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
        let mark = crate::extmark::NewMark {
            start: (line as i32, 0),
            end: None,
            decor,
            decor_flags: 0,
            right: true,
            end_right: false,
            no_undo: false,
            invalidate: false,
        };
        crate::extmark::extmark_set(
            &mut reovim_base::typed_refs::LiveBufferMut::from_raw(buf_ptr).expect("a live buffer"),
            ns,
            0,
            &mark,
        );
        source
    }
}
fn hl_id(id: i64, rgb: bool, a: Option<&mut Arena>, e: &mut Error) -> Dict {
    if highlight_group::boundary::reovim_group_syn_get_final_id(id as i32) == 0 {
        invalid(e, c"highlight id", None, id, false);
        return helpers::empty_dict();
    }
    let attr = highlight_group::boundary::reovim_group_syn_id2attr(id as i32);
    crate::highlight::core::hl_get_attr_by_id_safe(attr as i64, rgb, a, e)
}
fn hl_name(name: String, rgb: bool, a: Option<&mut Arena>, e: &mut Error) -> Dict {
    let name_bytes = helpers::text_bytes(&name);
    let id = highlight_group::lookup_slice(name_bytes);
    if id == 0 {
        invalid(e, c"highlight name", Some(name_bytes), 0, true);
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
fn insert(b: i32, line: i64, lines: Array, a: Option<&mut Arena>, e: &mut Error) {
    buffer::set_lines(0, b, line, line, true, lines, a, e)
}
fn get_slice(
    b: i32,
    start: i64,
    end: i64,
    include_start: bool,
    include_end: bool,
    a: Option<&mut Arena>,
    e: &mut Error,
) -> Array {
    buffer::get_lines(
        0,
        b,
        index(start).wrapping_add(i64::from(!include_start)),
        index(end).wrapping_add(i64::from(include_end)),
        false,
        a,
        None::<&mut buffer::NoTable>,
        e,
    )
}
fn set_slice(
    b: i32,
    start: i64,
    end: i64,
    include_start: bool,
    include_end: bool,
    lines: Array,
    a: Option<&mut Arena>,
    e: &mut Error,
) {
    buffer::set_lines(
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
fn set_scope_var(
    scope: Scope,
    name: String,
    v: Object,
    a: Option<&mut Arena>,
    e: &mut Error,
) -> Object {
    let Some(mut variables) = scope.variables(e) else {
        return NIL;
    };
    variables.set(&name, v, true, a, e)
}
fn del_scope_var(scope: Scope, name: String, a: Option<&mut Arena>, e: &mut Error) -> Object {
    let Some(mut variables) = scope.variables(e) else {
        return NIL;
    };
    variables.remove(&name, true, a, e)
}
fn option_info(name: String, a: Option<&mut Arena>, e: &mut Error) -> Dict {
    let curbuf = crate::value::window::host::curbuf_live().map_or(
        ptr::null_mut(),
        reovim_state::typed_refs::LiveBuffer::as_ptr,
    );
    let curwin = crate::value::window::host::curwin_live().map_or(
        ptr::null_mut(),
        reovim_state::typed_refs::LiveWindow::as_ptr,
    );
    // SAFETY: `curbuf`/`curwin` and `reovim_get_vimoption` run on the main thread.
    unsafe {
        options::reovim_get_vimoption(
            options::OptionString {
                data: name.data,
                size: name.size,
            },
            1,
            curbuf,
            curwin,
            helpers::arena_ptr(a).cast(),
            e,
        )
    }
}
fn get_option(from: *mut c_void, scope: OptionScope, name: String, e: &mut Error) -> OwnedObject {
    if name.size == 0 {
        invalid(e, c"option name", Some(b"<empty>"), 0, true);
        return OwnedObject::default();
    }
    let name_bytes = helpers::text_bytes(&name);
    let idx = options::lookup::find(name_bytes);
    if idx == -1 {
        invalid(e, c"option name", Some(name_bytes), 0, true);
        return OwnedObject::default();
    }
    // SAFETY: `idx` is a valid option index and `from` matches `scope` on the main thread.
    unsafe {
        let mut value = options::OptionValue {
            kind: -1,
            data: options::OptionData { number: 0 },
        };
        if options::reovim_option_has_scope(idx, scope as i32) {
            value =
                options::reovim_get_option_value_for(idx, scope.get_flags(), scope as i32, from, e);
            if e.kind != -1 {
                return OwnedObject::default();
            }
        }
        if value.kind == -1 {
            invalid(e, c"option name", Some(name_bytes), 0, true);
            return OwnedObject::default();
        }
        OwnedObject::from_raw(options::reovim_optval_as_object(value))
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
        invalid(e, c"option name", Some(b"<empty>"), 0, true);
        return;
    }
    let name_bytes = helpers::text_bytes(&name);
    let idx = options::lookup::find(name_bytes);
    if idx == -1 {
        invalid(e, c"option name", Some(name_bytes), 0, true);
        return;
    }
    // SAFETY: `name.data` is NUL-terminated, `idx` is valid, and option mutation runs on the main thread.
    unsafe {
        let mut invalid_type = false;
        let value_ = options::reovim_object_as_optval(value, &mut invalid_type);
        if invalid_type {
            expect(e, c"value", b"valid option type", value.kind);
            return;
        }
        let flags = scope.set_flags(options::reovim_option_has_scope(idx, 0));
        let context = helpers::sctx(id);
        options::reovim_set_option_value_for(name.data, idx, value_, flags, scope as i32, to, e);
        *crate::api::helpers::helpers_hf::script() = context;
    }
}
fn global_get_option(name: String, e: &mut Error) -> OwnedObject {
    get_option(ptr::null_mut(), OptionScope::Global, name, e)
}
fn global_set_option(id: u64, name: String, value: Object, e: &mut Error) {
    set_option(id, ptr::null_mut(), OptionScope::Global, name, value, e)
}
macro_rules! local_options {
    ($get:ident,$set:ident,$find:path,$scope:expr) => {
        fn $get(id: i32, name: String, e: &mut Error) -> OwnedObject {
            match $find(id, e) {
                Some(p) => get_option(p.as_ptr(), $scope, name, e),
                None => OwnedObject::default(),
            }
        }
        fn $set(c: u64, id: i32, name: String, value: Object, e: &mut Error) {
            if let Some(p) = $find(id, e) {
                set_option(c, p.as_ptr(), $scope, name, value, e);
            }
        }
    };
}
local_options!(
    buffer_get_option,
    buffer_set_option,
    helpers::find_buffer_live,
    OptionScope::Buffer
);
local_options!(
    window_get_option,
    window_set_option,
    helpers::find_window_live,
    OptionScope::Window
);
fn atomic(id: u64, calls: Array, mut a: Option<&mut Arena>, e: &mut Error) -> Array {
    // SAFETY: Caller supplies valid `calls` array and `a` arena on the main thread.
    unsafe {
        let mut results = Vec::with_capacity(calls.size);
        let mut nested = Error {
            kind: -1,
            message: ptr::null_mut(),
        };
        let call_items = helpers::array_items(&calls);
        let mut failed_idx = 0usize;
        let mut scratch = None;
        let mut malformed = false;
        for (i, item) in call_items.iter().enumerate() {
            failed_idx = i;
            let Some(call) = helpers::expect_array(item, c"'calls' item", e) else {
                malformed = true;
                break;
            };
            let [name, args] = helpers::array_items(call) else {
                helpers::expect_cstr_bytes(e, c"'calls' item", b"2-item Array", None);
                malformed = true;
                break;
            };
            let Some(name) = helpers::expect_string(name, c"name", e) else {
                malformed = true;
                break;
            };
            let Some(args) = helpers::expect_array(args, c"call args", e) else {
                malformed = true;
                break;
            };
            let handler = dispatch::lookup(helpers::string_bytes(name), &mut nested);
            if nested.kind != -1 {
                break;
            }
            let result = handler.function.expect("resolved API handler")(
                id,
                args,
                match a.as_deref_mut() {
                    Some(arena) => arena,
                    None => scratch.get_or_insert_with(ApiArena::new).arena_mut(),
                },
                &mut nested,
            );
            if nested.kind != -1 {
                break;
            }
            results.push(helpers::copy_value(&result, a.as_deref_mut()));
            if handler.allocated {
                drop(helpers::OwnedObject::from_raw(result));
            }
        }
        let mut rv = Vec::with_capacity(2);
        if !malformed {
            rv.push(array(helpers::arena_array_of(a.as_deref_mut(), &results)));
            if nested.kind != -1 {
                let text = CStr::from_ptr(nested.message.cast()).to_bytes();
                let error = [
                    integer(failed_idx as i64),
                    integer(nested.kind as i64),
                    string(helpers::arena_bytes(a.as_deref_mut(), text)),
                ];
                rv.push(array(helpers::arena_array_of(a.as_deref_mut(), &error)));
            } else {
                rv.push(NIL);
            }
        }
        helpers::clear_error(&mut nested);
        helpers::arena_array_of(a, &rv)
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
        // No borrow of `slot` is held here: the message functions may write to it again.
        let text = core::ffi::CStr::from_bytes_until_nul(&line).unwrap_or_default();
        if error {
            crate::message::emsg_cstr(text);
        } else {
            crate::message::msg_cstr(text, 0);
        }
        if reovim_base::editor_globals::msg_silent() == 0 {
            reovim_base::editor_globals::set_msg_didout(true);
        }
        slot.with_borrow_mut(|lb| lb.recycle(line));
    }
}

fn write(message: String, error: bool, writeln: bool) {
    reovim_base::editor_globals::adjust_no_wait_return(1);
    let bytes = helpers::string_bytes(&message);
    for &byte in bytes {
        if reovim_base::editor_globals::got_int() {
            break;
        }
        emit_byte(error, byte);
    }
    if writeln {
        emit_byte(error, b'\n');
    }
    reovim_base::editor_globals::adjust_no_wait_return(-1);
    crate::message::reovim_msg_end();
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
fn notify(msg: String, level: i64, opts: Dict, a: Option<&mut Arena>, e: &mut Error) -> Object {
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
        /// Entry point of the retired `api/deprecated.c`.
        pub extern "C-unwind" fn $rust($($arg:$ty),*) -> $ret {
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
        /// Retains the retired C entry point's ABI with no caller safety preconditions.
        #[unsafe(export_name=$symbol)]
        pub extern "C-unwind" fn $rust($($arg:$ty),*) -> $ret {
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
entry!(entry_nvim_exec="nvim_exec",safe,(id:u64,src:String,output:bool,e:&mut Error)->ApiOwned<String>,exec(id,src,output,e));
entry!(entry_nvim_command_output="nvim_command_output",safe,(id:u64,src:String,e:&mut Error)->ApiOwned<String>,command_output(id,src,e));
entry_export!(entry_nvim_execute_lua="nvim_execute_lua",safe,(code:String,args:Array,a:Option<&mut Arena>,e:&mut Error)->Object,lua(code,args,a,e));
entry!(entry_nvim_buf_get_number="nvim_buf_get_number",safe,(id:i32,e:&mut Error)->i64,number(id,e));
entry!(entry_nvim_buf_clear_highlight="nvim_buf_clear_highlight",safe,(b:i32,ns:i64,start:i64,end:i64,e:&mut Error)->(),clear(b,ns,start,end,e));
entry!(entry_nvim_buf_add_highlight="nvim_buf_add_highlight",safe,(b:i32,ns:i64,name:String,line:i64,start:i64,end:i64,e:&mut Error)->i64,highlight(b,ns,name,line,start,end,e));
entry!(entry_nvim_buf_set_virtual_text="nvim_buf_set_virtual_text",safe,(b:i32,source:i64,line:i64,chunks:Array,_o:&EmptyOptions,e:&mut Error)->i64,virtual_text(b,source,line,chunks,e));
entry!(entry_nvim_get_hl_by_id="nvim_get_hl_by_id",safe,(id:i64,rgb:bool,a:Option<&mut Arena>,e:&mut Error)->Dict,hl_id(id,rgb,a,e));
entry!(entry_nvim_get_hl_by_name="nvim_get_hl_by_name",safe,(name:String,rgb:bool,a:Option<&mut Arena>,e:&mut Error)->Dict,hl_name(name,rgb,a,e));
entry_export!(entry_buffer_insert="buffer_insert",safe,(b:i32,line:i64,lines:Array,a:Option<&mut Arena>,e:&mut Error)->(),insert(b,line,lines,a,e));
entry_export!(entry_buffer_get_line_slice="buffer_get_line_slice",safe,(b:i32,start:i64,end:i64,include_start:bool,include_end:bool,a:Option<&mut Arena>,e:&mut Error)->Array,get_slice(b,start,end,include_start,include_end,a,e));
entry_export!(entry_buffer_set_line_slice="buffer_set_line_slice",safe,(b:i32,start:i64,end:i64,include_start:bool,include_end:bool,lines:Array,a:Option<&mut Arena>,e:&mut Error)->(),set_slice(b,start,end,include_start,include_end,lines,a,e));
entry_export!(entry_buffer_set_var="buffer_set_var",safe,(b:i32,name:String,value:Object,a:Option<&mut Arena>,e:&mut Error)->Object,set_scope_var(Scope::Buffer(b),name,value,a,e));
entry_export!(entry_buffer_del_var="buffer_del_var",safe,(b:i32,name:String,a:Option<&mut Arena>,e:&mut Error)->Object,del_scope_var(Scope::Buffer(b),name,a,e));
entry_export!(entry_window_set_var="window_set_var",safe,(w:i32,name:String,value:Object,a:Option<&mut Arena>,e:&mut Error)->Object,set_scope_var(Scope::Window(w),name,value,a,e));
entry_export!(entry_window_del_var="window_del_var",safe,(w:i32,name:String,a:Option<&mut Arena>,e:&mut Error)->Object,del_scope_var(Scope::Window(w),name,a,e));
entry_export!(entry_tabpage_set_var="tabpage_set_var",safe,(t:i32,name:String,value:Object,a:Option<&mut Arena>,e:&mut Error)->Object,set_scope_var(Scope::Tabpage(t),name,value,a,e));
entry_export!(entry_tabpage_del_var="tabpage_del_var",safe,(t:i32,name:String,a:Option<&mut Arena>,e:&mut Error)->Object,del_scope_var(Scope::Tabpage(t),name,a,e));
entry_export!(entry_vim_set_var="vim_set_var",safe,(name:String,value:Object,a:Option<&mut Arena>,e:&mut Error)->Object,set_scope_var(Scope::Global,name,value,a,e));
entry_export!(entry_vim_del_var="vim_del_var",safe,(name:String,a:Option<&mut Arena>,e:&mut Error)->Object,del_scope_var(Scope::Global,name,a,e));
entry!(entry_nvim_get_option_info="nvim_get_option_info",safe,(name:String,a:Option<&mut Arena>,e:&mut Error)->Dict,option_info(name,a,e));
entry!(entry_nvim_set_option="nvim_set_option",safe,(id:u64,name:String,value:Object,e:&mut Error)->(),global_set_option(id,name,value,e));
entry!(entry_nvim_get_option="nvim_get_option",safe,(name:String,e:&mut Error)->OwnedObject,global_get_option(name,e));
entry!(entry_nvim_buf_get_option="nvim_buf_get_option",safe,(b:i32,name:String,e:&mut Error)->OwnedObject,buffer_get_option(b,name,e));
entry!(entry_nvim_buf_set_option="nvim_buf_set_option",safe,(id:u64,b:i32,name:String,value:Object,e:&mut Error)->(),buffer_set_option(id,b,name,value,e));
entry!(entry_nvim_win_get_option="nvim_win_get_option",safe,(w:i32,name:String,e:&mut Error)->OwnedObject,window_get_option(w,name,e));
entry!(entry_nvim_win_set_option="nvim_win_set_option",safe,(id:u64,w:i32,name:String,value:Object,e:&mut Error)->(),window_set_option(id,w,name,value,e));
entry_export!(entry_nvim_call_atomic="nvim_call_atomic",safe,(id:u64,calls:Array,a:Option<&mut Arena>,e:&mut Error)->Array,atomic(id,calls,a,e));
entry_export!(entry_nvim_subscribe="nvim_subscribe",safe,(id:u64,event:String)->(),noop(id,event));
entry_export!(entry_nvim_unsubscribe="nvim_unsubscribe",safe,(id:u64,event:String)->(),noop(id,event));
entry!(entry_nvim_out_write="nvim_out_write",safe,(s:String)->(),out(s));
entry!(entry_nvim_err_write="nvim_err_write",safe,(s:String)->(),err(s));
entry!(entry_nvim_err_writeln="nvim_err_writeln",safe,(s:String)->(),errln(s));
entry!(entry_nvim_notify="nvim_notify",safe,(msg:String,level:i64,opts:Dict,a:Option<&mut Arena>,e:&mut Error)->Object,notify(msg,level,opts,a,e));
// The three legacy line entries were thin relays into the buffer API's Rust kernels.
entry_export!(entry_buffer_get_line="buffer_get_line",safe,(b:i32,index:i64,a:Option<&mut Arena>,e:&mut Error)->String,buffer::legacy_get(b,index,a,e));
entry_export!(entry_buffer_set_line="buffer_set_line",safe,(b:i32,index:i64,line:String,a:Option<&mut Arena>,e:&mut Error)->(),buffer::legacy_set(b,index,line,a,e));
entry_export!(entry_buffer_del_line="buffer_del_line",safe,(b:i32,index:i64,a:Option<&mut Arena>,e:&mut Error)->(),buffer::legacy_del(b,index,a,e));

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
