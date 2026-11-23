//! Legacy API adapters retain old indexing, option scope and partial-result contracts.
#![allow(clippy::too_many_arguments)]
use super::{buffer, dispatch, extmark, helpers, vim, vimscript};
use crate::{
    allocation::{self, Arena},
    decoration::{
        self, ApiArray as Array, ApiData, ApiDict as Dict, ApiError as Error, ApiObject as Object,
        ApiString as String, NativeVec, VirtText,
    },
    highlight_group,
    lua::converter::executor,
    options,
    value::Dict as VimDict,
};
use core::{
    ffi::{CStr, c_void},
    mem, ptr,
};
#[repr(C)]
pub struct Host {
    pub api: *const vim::Host,
    pub buffers: *const buffer::Host,
    pub script: *const vimscript::Host,
    pub extmarks: *const extmark::Host,
    pub groups: *const highlight_group::boundary::BoundaryHost,
    pub output: *mut NativeVec<u8>,
    pub errors: *mut NativeVec<u8>,
    pub did_output: *mut bool,
    pub highlight_flag: u16,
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
unsafe fn helper(h: &Host) -> &helpers::Host {
    unsafe { &*(*h.api).helpers }
}
unsafe fn fields<T: Copy>(p: *mut c_void, o: usize) -> T {
    unsafe { p.byte_add(o).cast::<T>().read() }
}
unsafe fn windows(h: &Host) -> &crate::value::window::WindowHost {
    unsafe { &*(*h.api).windows }
}
unsafe fn options(h: &Host) -> *const options::OptionHost {
    unsafe { (*(*h.api).grids).options }
}
unsafe fn fail(h: &Host, e: *mut Error, text: &[u8]) {
    unsafe { helpers::set_error(helper(h), e, 1, text) }
}
unsafe fn invalid(h: &Host, e: *mut Error, key: &CStr, text: *const u8, n: i64, is_string: bool) {
    unsafe { helpers::invalid(helper(h), e, key.as_ptr().cast(), text, n, is_string) }
}
unsafe fn expect(h: &Host, e: *mut Error, key: &CStr, want: *const u8, kind: i32) {
    unsafe {
        helpers::expected(
            helper(h),
            e,
            key.as_ptr().cast(),
            want,
            helpers::reovim_api_api_typename(kind),
        )
    }
}
unsafe fn add(a: &mut Array, o: Object) {
    unsafe {
        a.items.add(a.size).write(o);
        a.size += 1;
    }
}
unsafe fn buffer(h: &Host, id: i32, e: *mut Error) -> *mut c_void {
    unsafe { helpers::reovim_api_find_buffer_by_handle((*h.api).helpers, id, e) }
}
unsafe fn window(h: &Host, id: i32, e: *mut Error) -> *mut c_void {
    unsafe { helpers::reovim_api_find_window_by_handle((*h.api).helpers, id, e) }
}
unsafe fn exec(h: &Host, id: u64, src: String, output: bool, e: *mut Error) -> String {
    unsafe {
        vimscript::reovim_api_vimscript_exec_impl(
            h.script,
            id,
            src,
            &vimscript::ExecOptions { output },
            e,
        )
    }
}
unsafe fn command_output(h: &Host, id: u64, src: String, e: *mut Error) -> String {
    unsafe { exec(h, id, src, true, e) }
}
unsafe fn lua(h: &Host, code: String, args: Array, a: *mut Arena, e: *mut Error) -> Object {
    unsafe { executor::reovim_lua_exec(code, ptr::null(), args, 0, a, e, (*h.api).lua) }
}
unsafe fn number(h: &Host, id: i32, e: *mut Error) -> i64 {
    unsafe {
        let b = buffer(h, id, e);
        if b.is_null() {
            0
        } else {
            i64::from(fields::<i32>(b, helper(h).buffer_handle))
        }
    }
}
unsafe fn src2ns(h: &Host, source: *mut i64) -> u32 {
    unsafe {
        if *source == 0 {
            *source = extmark::reovim_api_create_namespace(
                h.extmarks,
                String {
                    data: ptr::null_mut(),
                    size: 0,
                },
            );
        }
        if *source < 0 {
            (1u32 << 31) - 1
        } else {
            *source as u32
        }
    }
}
unsafe fn clear(h: &Host, b: i32, ns: i64, start: i64, end: i64, e: *mut Error) {
    unsafe { extmark::reovim_api_clear_namespace(h.extmarks, b, ns, start, end, e) }
}
unsafe fn highlight(
    h: &Host,
    b: i32,
    mut ns: i64,
    name: String,
    line: i64,
    start: i64,
    mut end: i64,
    e: *mut Error,
) -> i64 {
    unsafe {
        let buf = buffer(h, b, e);
        if buf.is_null() {
            return 0;
        }
        if line < 0 || line >= helper(h).max_line {
            invalid(
                h,
                e,
                c"line number",
                c"out of range".as_ptr().cast(),
                0,
                false,
            );
            return 0;
        }
        if start < 0 || start > helper(h).max_column {
            invalid(h, e, c"column", c"out of range".as_ptr().cast(), 0, false);
            return 0;
        }
        if end < 0 || end > helper(h).max_column {
            end = helper(h).max_column;
        }
        let namespace = src2ns(h, &mut ns);
        if line >= fields::<i32>(buf, helper(h).buffer_lines) as i64 {
            return ns;
        }
        if name.size == 0 {
            return ns;
        }
        let group =
            highlight_group::reovim_syn_check_group(name.data, name.size, (*h.api).highlights);
        let mut end_line = line as i32;
        if end == helper(h).max_column {
            end = 0;
            end_line += 1;
        }
        let mut decor: decoration::InlineDecoration = mem::zeroed();
        decor.data.highlight = decoration::InlineHighlight {
            flags: 0,
            priority: 0x1000,
            highlight: group,
            conceal_char: 0,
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
            h.highlight_flag,
            true,
            false,
            false,
            false,
            ptr::null_mut(),
            &*(*h.extmarks).marks,
        );
        ns
    }
}
unsafe fn virtual_text(
    h: &Host,
    b: i32,
    mut source: i64,
    line: i64,
    chunks: Array,
    _o: *const u8,
    e: *mut Error,
) -> i64 {
    unsafe {
        let buf = buffer(h, b, e);
        if buf.is_null() {
            return 0;
        }
        if line < 0 || line >= helper(h).max_line {
            fail(h, e, b"Line number outside range");
            return 0;
        }
        let ns = src2ns(h, &mut source);
        let mut width = 0;
        let text = extmark::reovim_api_parse_virt_text(h.extmarks, chunks, e, &mut width);
        if (*e).kind != -1 {
            return 0;
        }
        let existing = decoration::reovim_decor_find_virttext(
            buf,
            line as i32,
            ns as u64,
            (*h.extmarks).decorations,
        );
        if !existing.is_null() {
            decoration::reovim_clear_virttext(
                ptr::addr_of_mut!((*existing).data.text),
                (*h.extmarks).decorations,
            );
            (*existing).data.text = text;
            (*existing).width = width;
            return source;
        }
        let vt = allocation::reovim_xcalloc(1, mem::size_of::<VirtText>(), helper(h).allocation)
            .cast::<VirtText>();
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
            &*(*h.extmarks).marks,
        );
        source
    }
}
unsafe fn hl_id(h: &Host, id: i64, rgb: bool, a: *mut Arena, e: *mut Error) -> Dict {
    unsafe {
        let empty = Dict {
            size: 0,
            capacity: 0,
            items: ptr::null_mut(),
        };
        if highlight_group::boundary::reovim_group_syn_get_final_id(id as i32, h.groups) == 0 {
            invalid(h, e, c"highlight id", ptr::null(), id, false);
            return empty;
        }
        let attr = highlight_group::boundary::reovim_group_syn_id2attr(id as i32, h.groups);
        crate::highlight::core::abi::reovim_hlcore_hl_get_attr_by_id(
            attr as i64,
            rgb,
            a,
            e,
            (*h.api).highlight_core,
        )
    }
}
unsafe fn hl_name(h: &Host, name: String, rgb: bool, a: *mut Arena, e: *mut Error) -> Dict {
    unsafe {
        let length = CStr::from_ptr(name.data.cast()).count_bytes();
        let id = highlight_group::reovim_syn_name2id_len(name.data, length, (*h.api).highlights);
        if id == 0 {
            invalid(h, e, c"highlight name", name.data, 0, true);
            return Dict {
                size: 0,
                capacity: 0,
                items: ptr::null_mut(),
            };
        }
        hl_id(h, id as i64, rgb, a, e)
    }
}
unsafe fn index(_h: &Host, index: i64) -> i64 {
    if index < 0 {
        index.wrapping_sub(1)
    } else {
        index
    }
}
unsafe fn insert(h: &Host, b: i32, line: i64, lines: Array, a: *mut Arena, e: *mut Error) {
    unsafe { buffer::reovim_api_buffer_set_lines(h.buffers, 0, b, line, line, true, lines, a, e) }
}
unsafe fn get_slice(
    h: &Host,
    b: i32,
    start: i64,
    end: i64,
    include_start: bool,
    include_end: bool,
    a: *mut Arena,
    e: *mut Error,
) -> Array {
    unsafe {
        buffer::reovim_api_buffer_get_lines(
            h.buffers,
            0,
            b,
            index(h, start).wrapping_add(i64::from(!include_start)),
            index(h, end).wrapping_add(i64::from(include_end)),
            false,
            a,
            ptr::null_mut(),
            e,
        )
    }
}
unsafe fn set_slice(
    h: &Host,
    b: i32,
    start: i64,
    end: i64,
    include_start: bool,
    include_end: bool,
    lines: Array,
    a: *mut Arena,
    e: *mut Error,
) {
    unsafe {
        buffer::reovim_api_buffer_set_lines(
            h.buffers,
            0,
            b,
            index(h, start).wrapping_add(i64::from(!include_start)),
            index(h, end).wrapping_add(i64::from(include_end)),
            false,
            lines,
            a,
            e,
        )
    }
}
unsafe fn vars(
    h: &Host,
    scope: i32,
    id: i32,
    name: String,
    value: Object,
    delete: bool,
    a: *mut Arena,
    e: *mut Error,
) -> Object {
    unsafe {
        let d = match scope {
            0 => {
                let p = buffer(h, id, e);
                if p.is_null() {
                    return NIL;
                }
                fields::<*mut VimDict>(p, windows(h).buffer_vars)
            }
            1 => {
                let p = window(h, id, e);
                if p.is_null() {
                    return NIL;
                }
                fields::<*mut VimDict>(p, windows(h).win_vars)
            }
            2 => {
                let p = helpers::reovim_api_find_tab_by_handle((*h.api).helpers, id, e);
                if p.is_null() {
                    return NIL;
                }
                fields::<*mut VimDict>(p, windows(h).tab_vars)
            }
            _ => (*helper(h).evaluator).global_dict,
        };
        helpers::reovim_api_dict_set_var((*h.api).helpers, d, name, value, delete, true, a, e)
    }
}
macro_rules! scope_vars {
    ($set:ident,$del:ident,$scope:expr) => {
        unsafe fn $set(
            h: &Host,
            id: i32,
            name: String,
            value: Object,
            a: *mut Arena,
            e: *mut Error,
        ) -> Object {
            unsafe { vars(h, $scope, id, name, value, false, a, e) }
        }
        unsafe fn $del(h: &Host, id: i32, name: String, a: *mut Arena, e: *mut Error) -> Object {
            unsafe { vars(h, $scope, id, name, NIL, true, a, e) }
        }
    };
}
scope_vars!(buffer_set_var, buffer_del_var, 0);
scope_vars!(window_set_var, window_del_var, 1);
scope_vars!(tab_set_var, tab_del_var, 2);
unsafe fn global_set_var(
    h: &Host,
    name: String,
    value: Object,
    a: *mut Arena,
    e: *mut Error,
) -> Object {
    unsafe { vars(h, 3, 0, name, value, false, a, e) }
}
unsafe fn global_del_var(h: &Host, name: String, a: *mut Arena, e: *mut Error) -> Object {
    unsafe { vars(h, 3, 0, name, NIL, true, a, e) }
}
unsafe fn option_info(h: &Host, name: String, a: *mut Arena, e: *mut Error) -> Dict {
    unsafe {
        options::reovim_get_vimoption(
            options::OptionString {
                data: name.data,
                size: name.size,
            },
            1,
            *helper(h).current_buffer,
            *helper(h).current_window,
            a.cast(),
            e,
            options(h),
        )
    }
}
unsafe fn get_option(
    h: &Host,
    from: *mut c_void,
    scope: i32,
    name: String,
    e: *mut Error,
) -> Object {
    unsafe {
        if name.size == 0 {
            invalid(h, e, c"option name", c"<empty>".as_ptr().cast(), 0, true);
            return NIL;
        }
        let idx = options::lookup::reovim_find_option(name.data);
        if idx == -1 {
            invalid(h, e, c"option name", name.data, 0, true);
            return NIL;
        }
        let o = options(h);
        let mut value = options::OptionValue {
            kind: -1,
            data: options::OptionData { number: 0 },
        };
        if options::reovim_option_has_scope(idx, scope, o) {
            value = options::reovim_get_option_value_for(
                idx,
                if scope == 0 { 1 } else { 2 },
                scope,
                from,
                e,
                o,
            );
            if (*e).kind != -1 {
                return NIL;
            }
        }
        if value.kind == -1 {
            invalid(h, e, c"option name", name.data, 0, true);
            return NIL;
        }
        options::reovim_optval_as_object(value, o)
    }
}
unsafe fn set_option(
    h: &Host,
    id: u64,
    to: *mut c_void,
    scope: i32,
    name: String,
    value: Object,
    e: *mut Error,
) {
    unsafe {
        if name.size == 0 {
            invalid(h, e, c"option name", c"<empty>".as_ptr().cast(), 0, true);
            return;
        }
        let idx = options::lookup::reovim_find_option(name.data);
        if idx == -1 {
            invalid(h, e, c"option name", name.data, 0, true);
            return;
        }
        let o = options(h);
        let mut invalid_type = false;
        let value_ = options::reovim_object_as_optval(value, &mut invalid_type, o);
        if invalid_type {
            expect(
                h,
                e,
                c"value",
                c"valid option type".as_ptr().cast(),
                value.kind,
            );
            return;
        }
        let flags = if scope == 1 && !options::reovim_option_has_scope(idx, 0, o) {
            0
        } else if scope == 0 {
            1
        } else {
            2
        };
        let context = helpers::reovim_api_api_set_sctx((*h.api).helpers, id);
        options::reovim_set_option_value_for(name.data, idx, value_, flags, scope, to, e, o);
        *helper(h).script = context;
    }
}
unsafe fn global_get_option(h: &Host, name: String, e: *mut Error) -> Object {
    unsafe { get_option(h, ptr::null_mut(), 0, name, e) }
}
unsafe fn global_set_option(h: &Host, id: u64, name: String, value: Object, e: *mut Error) {
    unsafe { set_option(h, id, ptr::null_mut(), 0, name, value, e) }
}
macro_rules! local_options {
    ($get:ident,$set:ident,$find:ident,$scope:expr) => {
        unsafe fn $get(h: &Host, id: i32, name: String, e: *mut Error) -> Object {
            unsafe {
                let p = $find(h, id, e);
                if p.is_null() {
                    NIL
                } else {
                    get_option(h, p, $scope, name, e)
                }
            }
        }
        unsafe fn $set(h: &Host, c: u64, id: i32, name: String, value: Object, e: *mut Error) {
            unsafe {
                let p = $find(h, id, e);
                if !p.is_null() {
                    set_option(h, c, p, $scope, name, value, e);
                }
            }
        }
    };
}
local_options!(buffer_get_option, buffer_set_option, buffer, 2);
local_options!(window_get_option, window_set_option, window, 1);
unsafe fn atomic(h: &Host, id: u64, calls: Array, a: *mut Arena, e: *mut Error) -> Array {
    unsafe {
        let mut rv = helpers::arena_array(helper(h), a, 2);
        let mut results = helpers::arena_array(helper(h), a, calls.size);
        let mut nested = Error {
            kind: -1,
            message: ptr::null_mut(),
        };
        let mut i = 0;
        let mut malformed = false;
        while i < calls.size {
            let item = *calls.items.add(i);
            if item.kind != 5 {
                expect(
                    h,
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
                    helper(h),
                    e,
                    c"'calls' item".as_ptr().cast(),
                    c"2-item Array".as_ptr().cast(),
                    ptr::null(),
                );
                malformed = true;
                break;
            }
            let name = *call.items;
            let args = *call.items.add(1);
            if name.kind != 4 {
                expect(
                    h,
                    e,
                    c"name",
                    helpers::reovim_api_api_typename(4),
                    name.kind,
                );
                malformed = true;
                break;
            }
            if args.kind != 5 {
                expect(
                    h,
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
            add(
                &mut results,
                helpers::reovim_api_copy_object((*h.api).helpers, result, a),
            );
            if handler.allocated {
                helpers::free_object(helper(h), result);
            }
            i += 1;
        }
        if !malformed {
            add(&mut rv, array(results));
            if nested.kind != -1 {
                let mut error = helpers::arena_array(helper(h), a, 3);
                add(&mut error, integer(i as i64));
                add(&mut error, integer(nested.kind as i64));
                let text = CStr::from_ptr(nested.message.cast()).to_bytes();
                add(
                    &mut error,
                    string(helpers::arena_string(
                        helper(h),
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
unsafe fn noop(_h: &Host, _id: u64, _event: String) {}
unsafe fn resize(h: &Host, v: *mut NativeVec<u8>, n: usize) {
    unsafe {
        (*v).capacity = n;
        (*v).items = allocation::reovim_xrealloc((*v).items.cast(), n, helper(h).allocation).cast();
    }
}
unsafe fn push(h: &Host, v: *mut NativeVec<u8>, c: u8) {
    unsafe {
        if (*v).size == (*v).capacity {
            resize(
                h,
                v,
                if (*v).capacity == 0 {
                    8
                } else {
                    (*v).capacity * 2
                },
            );
        }
        (*v).items.add((*v).size).write(c);
        (*v).size += 1;
    }
}
unsafe fn write_char(h: &Host, v: *mut NativeVec<u8>, c: u8, error: bool) {
    unsafe {
        if (*v).capacity == 0 {
            resize(h, v, 4096);
        }
        if c == b'\n' {
            push(h, v, 0);
            if error {
                crate::message::reovim_emsg((*v).items, (*h.api).messages);
            } else {
                crate::message::reovim_msg((*v).items, 0, (*h.api).messages);
            }
            if *(*(*h.api).messages).silent == 0 {
                *h.did_output = true;
            }
            (*v).size = 0;
            // Reload after the message callback; reentrant writes may have grown the vector.
            if (*v).capacity != 4096 {
                resize(h, v, 4096);
            }
        } else {
            push(h, v, if c == 0 { b'\n' } else { c });
        }
    }
}
unsafe fn write(h: &Host, message: String, error: bool, writeln: bool) {
    unsafe {
        let v = if error { h.errors } else { h.output };
        *(*h.api).no_wait_return += 1;
        let mut i = 0u32;
        while (i as usize) < message.size {
            if *(*(*h.api).messages).interrupt {
                break;
            }
            write_char(h, v, *message.data.add(i as usize), error);
            i = i.wrapping_add(1);
        }
        if writeln {
            write_char(h, v, b'\n', error);
        }
        *(*h.api).no_wait_return -= 1;
        crate::message::reovim_msg_end((*h.api).messages);
    }
}
unsafe fn out(h: &Host, s: String) {
    unsafe { write(h, s, false, false) }
}
unsafe fn err(h: &Host, s: String) {
    unsafe { write(h, s, true, false) }
}
unsafe fn errln(h: &Host, s: String) {
    unsafe { write(h, s, true, true) }
}
unsafe fn notify(
    h: &Host,
    msg: String,
    level: i64,
    opts: Dict,
    a: *mut Arena,
    e: *mut Error,
) -> Object {
    unsafe {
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
            h,
            String {
                data: code.as_ptr().cast_mut().cast(),
                size: code.to_bytes().len(),
            },
            args,
            a,
            e,
        )
    }
}
macro_rules! export{($symbol:ident,$f:ident,($($arg:ident:$ty:ty),*)->$ret:ty)=>{
 /// # Safety
 /// Actual Native Host, borrowed inputs, callbacks and result ownership obey API contracts.
 #[unsafe(no_mangle)]pub unsafe extern "C-unwind" fn $symbol(host:*const Host,$($arg:$ty),*)->$ret{unsafe{self::$f(&*host,$($arg),*)}}
};}
export!(reovim_api_deprecated_exec,exec,(id:u64,src:String,output:bool,e:*mut Error)->String);
export!(reovim_api_deprecated_command_output,command_output,(id:u64,src:String,e:*mut Error)->String);
export!(reovim_api_deprecated_lua,lua,(code:String,args:Array,a:*mut Arena,e:*mut Error)->Object);
export!(reovim_api_deprecated_number,number,(id:i32,e:*mut Error)->i64);
export!(reovim_api_deprecated_src2ns,src2ns,(source:*mut i64)->u32);
export!(reovim_api_deprecated_clear,clear,(b:i32,ns:i64,start:i64,end:i64,e:*mut Error)->());
export!(reovim_api_deprecated_highlight,highlight,(b:i32,ns:i64,name:String,line:i64,start:i64,end:i64,e:*mut Error)->i64);
export!(reovim_api_deprecated_virtual_text,virtual_text,(b:i32,source:i64,line:i64,chunks:Array,o:*const u8,e:*mut Error)->i64);
export!(reovim_api_deprecated_hl_id,hl_id,(id:i64,rgb:bool,a:*mut Arena,e:*mut Error)->Dict);
export!(reovim_api_deprecated_hl_name,hl_name,(name:String,rgb:bool,a:*mut Arena,e:*mut Error)->Dict);
export!(reovim_api_deprecated_insert,insert,(b:i32,line:i64,lines:Array,a:*mut Arena,e:*mut Error)->());
export!(reovim_api_deprecated_get_slice,get_slice,(b:i32,start:i64,end:i64,include_start:bool,include_end:bool,a:*mut Arena,e:*mut Error)->Array);
export!(reovim_api_deprecated_set_slice,set_slice,(b:i32,start:i64,end:i64,include_start:bool,include_end:bool,lines:Array,a:*mut Arena,e:*mut Error)->());
export!(reovim_api_deprecated_buffer_set_var,buffer_set_var,(b:i32,name:String,value:Object,a:*mut Arena,e:*mut Error)->Object);
export!(reovim_api_deprecated_buffer_del_var,buffer_del_var,(b:i32,name:String,a:*mut Arena,e:*mut Error)->Object);
export!(reovim_api_deprecated_window_set_var,window_set_var,(w:i32,name:String,value:Object,a:*mut Arena,e:*mut Error)->Object);
export!(reovim_api_deprecated_window_del_var,window_del_var,(w:i32,name:String,a:*mut Arena,e:*mut Error)->Object);
export!(reovim_api_deprecated_tab_set_var,tab_set_var,(t:i32,name:String,value:Object,a:*mut Arena,e:*mut Error)->Object);
export!(reovim_api_deprecated_tab_del_var,tab_del_var,(t:i32,name:String,a:*mut Arena,e:*mut Error)->Object);
export!(reovim_api_deprecated_global_set_var,global_set_var,(name:String,value:Object,a:*mut Arena,e:*mut Error)->Object);
export!(reovim_api_deprecated_global_del_var,global_del_var,(name:String,a:*mut Arena,e:*mut Error)->Object);
export!(reovim_api_deprecated_index,index,(index:i64)->i64);
export!(reovim_api_deprecated_option_info,option_info,(name:String,a:*mut Arena,e:*mut Error)->Dict);
export!(reovim_api_deprecated_global_set_option,global_set_option,(id:u64,name:String,value:Object,e:*mut Error)->());
export!(reovim_api_deprecated_global_get_option,global_get_option,(name:String,e:*mut Error)->Object);
export!(reovim_api_deprecated_buffer_get_option,buffer_get_option,(b:i32,name:String,e:*mut Error)->Object);
export!(reovim_api_deprecated_buffer_set_option,buffer_set_option,(id:u64,b:i32,name:String,value:Object,e:*mut Error)->());
export!(reovim_api_deprecated_window_get_option,window_get_option,(w:i32,name:String,e:*mut Error)->Object);
export!(reovim_api_deprecated_window_set_option,window_set_option,(id:u64,w:i32,name:String,value:Object,e:*mut Error)->());
export!(reovim_api_deprecated_get_option,get_option,(from:*mut c_void,scope:i32,name:String,e:*mut Error)->Object);
export!(reovim_api_deprecated_set_option,set_option,(id:u64,to:*mut c_void,scope:i32,name:String,value:Object,e:*mut Error)->());
export!(reovim_api_deprecated_atomic,atomic,(id:u64,calls:Array,a:*mut Arena,e:*mut Error)->Array);
export!(reovim_api_deprecated_subscribe,noop,(id:u64,event:String)->());
export!(reovim_api_deprecated_unsubscribe,noop,(id:u64,event:String)->());
export!(reovim_api_deprecated_write,write,(message:String,error:bool,writeln:bool)->());
export!(reovim_api_deprecated_out,out,(s:String)->());
export!(reovim_api_deprecated_err,err,(s:String)->());
export!(reovim_api_deprecated_errln,errln,(s:String)->());
export!(reovim_api_deprecated_notify,notify,(msg:String,level:i64,opts:Dict,a:*mut Arena,e:*mut Error)->Object);

/// `Sync` wrapper for the immutable exported Host table.
// SAFETY: The table is immutable after link time;its pointers name process-global Native state
// owned by the single editor thread, matching the retired C `const ReovimApiDeprecatedHost`.
unsafe impl Sync for Host {}
unsafe extern "C" {
    static reovim_highlight_group_boundary_host: highlight_group::boundary::BoundaryHost;
    static mut msg_didout: bool;
}
/// Retired `api/deprecated.c` `static StringBuilder reovim_deprecated_output,reovim_deprecated_errors`.
static mut OUTPUT: NativeVec<u8> = NativeVec {
    size: 0,
    capacity: 0,
    items: ptr::null_mut(),
};
static mut ERRORS: NativeVec<u8> = NativeVec {
    size: 0,
    capacity: 0,
    items: ptr::null_mut(),
};
/// `MT_FLAG_DECOR_HL` (`marktree.h`: `((uint16_t)1) << 8`).
const MT_FLAG_DECOR_HL: u16 = 1 << 8;
/// Retired `api/deprecated.c` `const ReovimApiDeprecatedHost reovim_api_deprecated_host`.
#[unsafe(no_mangle)]
#[allow(non_upper_case_globals)]
pub static reovim_api_deprecated_host: Host = Host {
    api: &raw const crate::api::vim::reovim_api_vim_host,
    buffers: &raw const crate::api::buffer::reovim_api_buffer_host,
    script: &raw const crate::api::vimscript::reovim_api_vimscript_host,
    extmarks: &raw const crate::api::extmark::reovim_api_extmark_host,
    groups: &raw const reovim_highlight_group_boundary_host,
    output: &raw mut OUTPUT,
    errors: &raw mut ERRORS,
    did_output: &raw mut msg_didout,
    highlight_flag: MT_FLAG_DECOR_HL,
};
// Retired `api/deprecated.c` entry points: exact C names and ABI, calling the Rust kernels
// directly with the Rust-owned Host table.
macro_rules! entry{($rust:ident=$symbol:literal,$f:ident,($($arg:ident:$ty:ty),*)->$ret:ty)=>{
 /// # Safety
 /// Retains the retired C entry point's argument, ownership and lifetime contract.
 #[unsafe(export_name=$symbol)]pub unsafe extern "C-unwind" fn $rust($($arg:$ty),*)->$ret{unsafe{self::$f(&crate::api::deprecated::reovim_api_deprecated_host,$($arg),*)}}
};}
entry!(entry_nvim_exec="nvim_exec",exec,(id:u64,src:String,output:bool,e:*mut Error)->String);
entry!(entry_nvim_command_output="nvim_command_output",command_output,(id:u64,src:String,e:*mut Error)->String);
entry!(entry_nvim_execute_lua="nvim_execute_lua",lua,(code:String,args:Array,a:*mut Arena,e:*mut Error)->Object);
entry!(entry_nvim_buf_get_number="nvim_buf_get_number",number,(id:i32,e:*mut Error)->i64);
entry!(entry_nvim_buf_clear_highlight="nvim_buf_clear_highlight",clear,(b:i32,ns:i64,start:i64,end:i64,e:*mut Error)->());
entry!(entry_nvim_buf_add_highlight="nvim_buf_add_highlight",highlight,(b:i32,ns:i64,name:String,line:i64,start:i64,end:i64,e:*mut Error)->i64);
entry!(entry_nvim_buf_set_virtual_text="nvim_buf_set_virtual_text",virtual_text,(b:i32,source:i64,line:i64,chunks:Array,o:*const u8,e:*mut Error)->i64);
entry!(entry_nvim_get_hl_by_id="nvim_get_hl_by_id",hl_id,(id:i64,rgb:bool,a:*mut Arena,e:*mut Error)->Dict);
entry!(entry_nvim_get_hl_by_name="nvim_get_hl_by_name",hl_name,(name:String,rgb:bool,a:*mut Arena,e:*mut Error)->Dict);
entry!(entry_buffer_insert="buffer_insert",insert,(b:i32,line:i64,lines:Array,a:*mut Arena,e:*mut Error)->());
entry!(entry_buffer_get_line_slice="buffer_get_line_slice",get_slice,(b:i32,start:i64,end:i64,include_start:bool,include_end:bool,a:*mut Arena,e:*mut Error)->Array);
entry!(entry_buffer_set_line_slice="buffer_set_line_slice",set_slice,(b:i32,start:i64,end:i64,include_start:bool,include_end:bool,lines:Array,a:*mut Arena,e:*mut Error)->());
entry!(entry_buffer_set_var="buffer_set_var",buffer_set_var,(b:i32,name:String,value:Object,a:*mut Arena,e:*mut Error)->Object);
entry!(entry_buffer_del_var="buffer_del_var",buffer_del_var,(b:i32,name:String,a:*mut Arena,e:*mut Error)->Object);
entry!(entry_window_set_var="window_set_var",window_set_var,(w:i32,name:String,value:Object,a:*mut Arena,e:*mut Error)->Object);
entry!(entry_window_del_var="window_del_var",window_del_var,(w:i32,name:String,a:*mut Arena,e:*mut Error)->Object);
entry!(entry_tabpage_set_var="tabpage_set_var",tab_set_var,(t:i32,name:String,value:Object,a:*mut Arena,e:*mut Error)->Object);
entry!(entry_tabpage_del_var="tabpage_del_var",tab_del_var,(t:i32,name:String,a:*mut Arena,e:*mut Error)->Object);
entry!(entry_vim_set_var="vim_set_var",global_set_var,(name:String,value:Object,a:*mut Arena,e:*mut Error)->Object);
entry!(entry_vim_del_var="vim_del_var",global_del_var,(name:String,a:*mut Arena,e:*mut Error)->Object);
entry!(entry_nvim_get_option_info="nvim_get_option_info",option_info,(name:String,a:*mut Arena,e:*mut Error)->Dict);
entry!(entry_nvim_set_option="nvim_set_option",global_set_option,(id:u64,name:String,value:Object,e:*mut Error)->());
entry!(entry_nvim_get_option="nvim_get_option",global_get_option,(name:String,e:*mut Error)->Object);
entry!(entry_nvim_buf_get_option="nvim_buf_get_option",buffer_get_option,(b:i32,name:String,e:*mut Error)->Object);
entry!(entry_nvim_buf_set_option="nvim_buf_set_option",buffer_set_option,(id:u64,b:i32,name:String,value:Object,e:*mut Error)->());
entry!(entry_nvim_win_get_option="nvim_win_get_option",window_get_option,(w:i32,name:String,e:*mut Error)->Object);
entry!(entry_nvim_win_set_option="nvim_win_set_option",window_set_option,(id:u64,w:i32,name:String,value:Object,e:*mut Error)->());
entry!(entry_nvim_call_atomic="nvim_call_atomic",atomic,(id:u64,calls:Array,a:*mut Arena,e:*mut Error)->Array);
entry!(entry_nvim_subscribe="nvim_subscribe",noop,(id:u64,event:String)->());
entry!(entry_nvim_unsubscribe="nvim_unsubscribe",noop,(id:u64,event:String)->());
entry!(entry_nvim_out_write="nvim_out_write",out,(s:String)->());
entry!(entry_nvim_err_write="nvim_err_write",err,(s:String)->());
entry!(entry_nvim_err_writeln="nvim_err_writeln",errln,(s:String)->());
entry!(entry_nvim_notify="nvim_notify",notify,(msg:String,level:i64,opts:Dict,a:*mut Arena,e:*mut Error)->Object);
// The three legacy line entries were thin relays into the buffer API's Rust kernels.
macro_rules! buffer_entry{($rust:ident=$symbol:literal,$f:ident,($($arg:ident:$ty:ty),*)->$ret:ty)=>{
 /// # Safety
 /// Retains the retired C entry point's argument, ownership and lifetime contract.
 #[unsafe(export_name=$symbol)]pub unsafe extern "C-unwind" fn $rust($($arg:$ty),*)->$ret{unsafe{buffer::$f(&raw const crate::api::buffer::reovim_api_buffer_host,$($arg),*)}}
};}
buffer_entry!(entry_buffer_get_line="buffer_get_line",reovim_api_buffer_legacy_get_line,(b:i32,index:i64,a:*mut Arena,e:*mut Error)->String);
buffer_entry!(entry_buffer_set_line="buffer_set_line",reovim_api_buffer_legacy_set_line,(b:i32,index:i64,line:String,a:*mut Arena,e:*mut Error)->());
buffer_entry!(entry_buffer_del_line="buffer_del_line",reovim_api_buffer_legacy_del_line,(b:i32,index:i64,a:*mut Arena,e:*mut Error)->());

/// # Safety
/// `out` has room for `capacity` usize values.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_api_deprecated_layout(out: *mut usize, capacity: usize) -> usize {
    let values = [
        mem::size_of::<Host>(),
        mem::align_of::<Host>(),
        mem::offset_of!(Host, api),
        mem::offset_of!(Host, buffers),
        mem::offset_of!(Host, script),
        mem::offset_of!(Host, extmarks),
        mem::offset_of!(Host, groups),
        mem::offset_of!(Host, output),
        mem::offset_of!(Host, errors),
        mem::offset_of!(Host, did_output),
        mem::offset_of!(Host, highlight_flag),
        mem::size_of::<NativeVec<u8>>(),
        mem::align_of::<NativeVec<u8>>(),
        mem::offset_of!(NativeVec<u8>, size),
        mem::offset_of!(NativeVec<u8>, capacity),
        mem::offset_of!(NativeVec<u8>, items),
    ];
    if capacity < values.len() {
        return values.len();
    }
    unsafe { ptr::copy_nonoverlapping(values.as_ptr(), out, values.len()) };
    values.len()
}
