//! Autocommand API controllers retain the separate editor autocmd service owner.
#![allow(clippy::too_many_arguments)]
use super::{helpers, vim};
use crate::{
    allocation::Arena,
    decoration::{
        ApiArray as Array, ApiData, ApiDict as Dict, ApiError as Error, ApiObject as Object,
        ApiPair as Pair, ApiString as String,
    },
    lua::converter::executor,
    value::{
        Callback, CallbackPayload,
        expression::{self, ExpressionHost, evaluator::parser::ScriptContext},
    },
};
use core::{
    ffi::{CStr, c_void},
    mem, ptr,
};
#[repr(C)]
pub struct ClearOptions {
    pub present: u64,
    pub buffer: i32,
    pub buf: i32,
    pub event: Object,
    pub group: Object,
    pub pattern: Object,
}
#[repr(C)]
pub struct CreateOptions {
    pub present: u64,
    pub buffer: i32,
    pub buf: i32,
    pub callback: Object,
    pub command: String,
    pub desc: String,
    pub group: Object,
    pub nested: bool,
    pub once: bool,
    pub pattern: Object,
}
#[repr(C)]
pub struct ExecOptions {
    pub present: u64,
    pub buffer: i32,
    pub buf: i32,
    pub group: Object,
    pub modeline: bool,
    pub pattern: Object,
    pub data: Object,
}
#[repr(C)]
pub struct GetOptions {
    pub present: u64,
    pub event: Object,
    pub group: Object,
    pub pattern: Object,
    pub buffer: Object,
    pub buf: Object,
    pub id: i64,
}
#[repr(C)]
pub struct GroupOptions {
    pub present: u64,
    pub clear: bool,
}
#[repr(C)]
pub struct Pattern {
    pub refs: usize,
    pub pattern: *mut u8,
    pub regex: *mut c_void,
    pub group: i32,
    pub len: i32,
    pub buffer: i32,
    pub allow_dirs: i8,
}
#[repr(C)]
pub struct Command {
    pub pattern: *mut Pattern,
    pub id: i64,
    pub desc: *mut u8,
    pub command: *mut u8,
    pub callback: Callback,
    pub script: ScriptContext,
    pub once: bool,
    pub nested: bool,
}
#[repr(C)]
pub struct Commands {
    pub size: usize,
    pub capacity: usize,
    pub items: *mut Command,
}
#[repr(C)]
pub struct Host {
    pub api: *const vim::Host,
    pub expression: *const ExpressionHost,
    pub next_id: *mut i64,
    pub events: i32,
    pub default_group: i32,
    pub error_group: i32,
    pub all_groups: i32,
    pub no_ref: i32,
    pub clear_bits: [u64; 5],
    pub create_bits: [u64; 9],
    pub exec_bits: [u64; 6],
    pub get_bits: [u64; 6],
    pub group_clear: u64,
    pub group_find: unsafe extern "C-unwind" fn(*const u8) -> i32,
    pub group_name: unsafe extern "C-unwind" fn(i32) -> *mut u8,
    pub group_exists: unsafe extern "C-unwind" fn(*const u8) -> bool,
    pub group_add: unsafe extern "C-unwind" fn(*const u8) -> i32,
    pub group_delete: unsafe extern "C-unwind" fn(*mut u8, bool),
    pub delete_group_event: unsafe extern "C-unwind" fn(i32, i32),
    pub event_number: unsafe extern "C-unwind" fn(String) -> i32,
    pub event_name: unsafe extern "C-unwind" fn(i32) -> *const u8,
    pub commands: unsafe extern "C-unwind" fn(i32) -> *mut Commands,
    pub span: unsafe extern "C-unwind" fn(*const u8, *mut *const u8) -> usize,
    pub is_local: unsafe extern "C-unwind" fn(*const u8, i32) -> bool,
    pub local_number: unsafe extern "C-unwind" fn(*const u8, i32) -> i32,
    pub normalize: unsafe extern "C-unwind" fn(*mut u8, *const u8, i32, i32),
    pub register: unsafe extern "C-unwind" fn(
        i64,
        i32,
        *const u8,
        i32,
        i32,
        bool,
        bool,
        *const u8,
        *const u8,
        *mut Callback,
    ) -> i32,
    pub delete_id: unsafe extern "C-unwind" fn(i64) -> bool,
    pub clear_event:
        unsafe extern "C-unwind" fn(i32, *const u8, bool, i32, *const u8, bool, i32) -> i32,
    pub apply: unsafe extern "C-unwind" fn(
        i32,
        *mut u8,
        *mut u8,
        bool,
        i32,
        *mut c_void,
        *mut c_void,
        *mut Object,
    ) -> bool,
    pub windows: *const crate::value::window::WindowHost,
}
unsafe fn helper(h: &Host) -> &helpers::Host {
    unsafe { &*(*h.api).helpers }
}
unsafe fn expect(h: &Host, e: *mut Error, key: &CStr, want: &CStr, kind: i32) {
    unsafe {
        helpers::expected(
            helper(h),
            e,
            key.as_ptr().cast(),
            want.as_ptr().cast(),
            helpers::reovim_api_api_typename(kind),
        )
    }
}
unsafe fn invalid(h: &Host, e: *mut Error, key: &CStr, text: *const u8, n: i64) {
    unsafe { helpers::invalid(helper(h), e, key.as_ptr().cast(), text, n, true) }
}
unsafe fn conflict(h: &Host, e: *mut Error, a: &CStr, b: &CStr) {
    unsafe {
        helpers::reovim_api_api_err_conflict(
            (*h.api).helpers,
            e,
            a.as_ptr().cast(),
            b.as_ptr().cast(),
        )
    }
}
unsafe fn required(h: &Host, e: *mut Error, key: &CStr) {
    unsafe { helpers::reovim_api_api_err_required((*h.api).helpers, e, key.as_ptr().cast()) }
}
unsafe fn fail(h: &Host, e: *mut Error, text: &[u8]) {
    unsafe { helpers::set_error(helper(h), e, 0, text) }
}
fn obj_string(s: String) -> Object {
    Object {
        kind: 4,
        data: ApiData { string: s },
    }
}
fn integer(n: i64) -> Object {
    Object {
        kind: 2,
        data: ApiData { integer: n },
    }
}
fn boolean(b: bool) -> Object {
    Object {
        kind: 1,
        data: ApiData { boolean: b },
    }
}
unsafe fn borrowed(p: *const u8) -> String {
    unsafe { helpers::reovim_api_cstr_as_string(p) }
}
unsafe fn put(d: &mut Dict, k: &CStr, v: Object) {
    unsafe {
        d.items.add(d.size).write(Pair {
            key: String {
                data: k.as_ptr().cast_mut().cast(),
                size: k.to_bytes().len(),
            },
            value: v,
        });
        d.size += 1
    }
}
unsafe fn array_from(h: &Host, a: *mut Arena, values: &[Object]) -> Array {
    unsafe {
        let mut out = helpers::arena_array(helper(h), a, values.len());
        if !values.is_empty() {
            ptr::copy_nonoverlapping(values.as_ptr(), out.items, values.len());
        }
        out.size = values.len();
        out
    }
}
unsafe fn unpack(
    h: &Host,
    v: Object,
    k: *const u8,
    required_value: bool,
    a: *mut Arena,
    e: *mut Error,
) -> Array {
    unsafe {
        match v.kind {
            4 => array_from(h, a, &[v]),
            5 => {
                if helpers::reovim_api_check_string_array(
                    (*h.api).helpers,
                    v.data.array,
                    k,
                    true,
                    e,
                ) {
                    v.data.array
                } else {
                    helpers::empty_array()
                }
            }
            _ => {
                if required_value || v.kind != 0 {
                    helpers::expected(
                        helper(h),
                        e,
                        k,
                        c"Array or String".as_ptr().cast(),
                        helpers::reovim_api_api_typename(v.kind),
                    );
                }
                helpers::empty_array()
            }
        }
    }
}
unsafe fn group(h: &Host, v: Object, e: *mut Error) -> i32 {
    unsafe {
        match v.kind {
            0 => h.default_group,
            4 => {
                let id = (h.group_find)(v.data.string.data);
                if id == h.error_group {
                    invalid(h, e, c"group", v.data.string.data, 0);
                }
                id
            }
            2 => {
                let id = v.data.integer as i32;
                let name = if id == 0 {
                    ptr::null_mut()
                } else {
                    (h.group_name)(id)
                };
                if !(h.group_exists)(name) {
                    invalid(h, e, c"group", ptr::null(), id as i64);
                    h.error_group
                } else {
                    id
                }
            }
            _ => {
                expect(h, e, c"group", c"String or Integer", v.kind);
                h.error_group
            }
        }
    }
}
unsafe fn event(h: &Host, v: Object, e: *mut Error) -> i32 {
    unsafe {
        let id = (h.event_number)(v.data.string);
        if id >= h.events {
            invalid(h, e, c"event", v.data.string.data, 0);
        }
        id
    }
}
unsafe fn local_pattern(h: &Host, a: *mut Arena, buf: i32, e: *mut Error) -> Object {
    unsafe {
        let b = helpers::reovim_api_find_buffer_by_handle((*h.api).helpers, buf, e);
        if (*e).kind != -1 {
            return helpers::nil();
        }
        let id = ptr::read(b.cast::<u8>().add(helper(h).buffer_handle).cast::<i32>());
        let mut number = [0u8; 11];
        let mut n = id.unsigned_abs();
        let mut begin = number.len();
        loop {
            begin -= 1;
            number[begin] = b'0' + (n % 10) as u8;
            n /= 10;
            if n == 0 {
                break;
            }
        }
        if id < 0 {
            begin -= 1;
            number[begin] = b'-';
        }
        let mut text = [0u8; 25];
        text[..8].copy_from_slice(b"<buffer=");
        let digits = &number[begin..];
        text[8..8 + digits.len()].copy_from_slice(digits);
        text[8 + digits.len()] = b'>';
        obj_string(helpers::arena_string(
            helper(h),
            a,
            String {
                data: text.as_mut_ptr(),
                size: 9 + digits.len(),
            },
        ))
    }
}
unsafe fn patterns(
    h: &Host,
    pattern: Object,
    has_buf: bool,
    buf: i32,
    fallback: *const u8,
    a: *mut Arena,
    e: *mut Error,
) -> Array {
    unsafe {
        let mut inline_output: [Object; 4] = mem::zeroed();
        let mut overflow_output = Vec::new();
        let mut output_count = 0;
        let mut push_output = |value| {
            if output_count < inline_output.len() {
                inline_output[output_count] = value;
            } else {
                if overflow_output.is_empty() {
                    overflow_output.extend_from_slice(&inline_output);
                }
                overflow_output.push(value);
            }
            output_count += 1;
        };
        let mut single = [pattern];
        if pattern.kind != 0 {
            let input = if pattern.kind == 4 {
                Array {
                    size: 1,
                    capacity: 1,
                    items: single.as_mut_ptr(),
                }
            } else if pattern.kind == 5 {
                if !helpers::reovim_api_check_string_array(
                    (*h.api).helpers,
                    pattern.data.array,
                    c"pattern".as_ptr().cast(),
                    true,
                    e,
                ) {
                    return helpers::empty_array();
                }
                pattern.data.array
            } else {
                expect(h, e, c"pattern", c"String or Table", pattern.kind);
                return helpers::empty_array();
            };
            for i in 0..input.size {
                let mut pat = (*input.items.add(i)).data.string.data.cast_const();
                let mut len = (h.span)(pat, &mut pat);
                while len > 0 {
                    push_output(obj_string(helpers::arena_string(
                        helper(h),
                        a,
                        String {
                            data: pat.cast_mut(),
                            size: len,
                        },
                    )));
                    len = (h.span)(pat.add(len), &mut pat);
                }
            }
        } else if has_buf {
            let value = local_pattern(h, a, buf, e);
            if (*e).kind != -1 {
                return helpers::empty_array();
            }
            push_output(value);
        }
        if output_count == 0 && !fallback.is_null() {
            return array_from(h, a, &[obj_string(borrowed(fallback))]);
        }
        let output = if output_count <= inline_output.len() {
            &inline_output[..output_count]
        } else {
            overflow_output.as_slice()
        };
        array_from(h, a, output)
    }
}
unsafe fn clear_one(h: &Host, event: i32, pat: *const u8, group: i32, e: *mut Error) -> bool {
    unsafe {
        if (h.clear_event)(event, pat, false, 0, c"".as_ptr().cast(), true, group) == 0 {
            fail(h, e, b"Failed to clear autocmd");
            false
        } else {
            true
        }
    }
}
unsafe fn del(h: &Host, id: i64, e: *mut Error) {
    unsafe {
        if id <= 0 {
            invalid(h, e, c"autocmd id", ptr::null(), id);
            return;
        }
        if !(h.delete_id)(id) {
            fail(h, e, b"Failed to delete autocmd");
        }
    }
}
unsafe fn group_del_name(h: &Host, name: String, e: *mut Error) {
    unsafe {
        let mut saved = mem::zeroed();
        helpers::reovim_api_try_enter((*h.api).helpers, &mut saved);
        (h.group_delete)(name.data, false);
        helpers::reovim_api_try_leave((*h.api).helpers, &saved, e);
    }
}
unsafe fn group_del_id(h: &Host, id: i64, e: *mut Error) {
    unsafe {
        let mut saved = mem::zeroed();
        helpers::reovim_api_try_enter((*h.api).helpers, &mut saved);
        let name = if id == 0 {
            ptr::null_mut()
        } else {
            (h.group_name)(id as i32)
        };
        (h.group_delete)(name, false);
        helpers::reovim_api_try_leave((*h.api).helpers, &saved, e);
    }
}
unsafe fn group_create(
    h: &Host,
    channel: u64,
    name: String,
    o: *const GroupOptions,
    e: *mut Error,
) -> i64 {
    unsafe {
        let clear = (*o).present & h.group_clear == 0 || (*o).clear;
        let old = helpers::reovim_api_api_set_sctx((*h.api).helpers, channel);
        let id = (h.group_add)(name.data);
        if id == h.error_group {
            fail(h, e, b"Failed to set augroup");
            return -1;
        } // Original early return bypasses WITH_SCRIPT_CONTEXT restoration.
        if clear {
            for event in 0..h.events {
                (h.delete_group_event)(event, id);
            }
        }
        *helper(h).script = old;
        id as i64
    }
}
unsafe fn create(
    h: &Host,
    channel: u64,
    ev: Object,
    o: *mut CreateOptions,
    a: *mut Arena,
    e: *mut Error,
) -> i64 {
    unsafe {
        let o = &mut *o;
        let mut id = -1;
        let mut command = ptr::null_mut();
        let mut callback = Callback {
            data: CallbackPayload {
                pointer: ptr::null_mut(),
            },
            kind: 0,
        };
        'create: {
            let events = unpack(h, ev, c"event".as_ptr().cast(), true, a, e);
            if (*e).kind != -1 {
                break 'create;
            }
            let has = |n: usize| o.present & h.create_bits[n] != 0;
            if has(2) && has(3) {
                conflict(h, e, c"callback", c"command");
                break 'create;
            }
            if has(2) {
                match o.callback.kind {
                    7 => {
                        let reference = o.callback.data.lua_ref;
                        if reference == h.no_ref {
                            invalid(h, e, c"callback", c"<no value>".as_ptr().cast(), 0);
                            break 'create;
                        }
                        if !executor::reovim_lua_ref_is_function(reference, (*h.api).lua) {
                            invalid(h, e, c"callback", c"<not a function>".as_ptr().cast(), 0);
                            break 'create;
                        }
                        callback.kind = 3;
                        callback.data.lua_ref = reference;
                        o.callback.data.lua_ref = h.no_ref;
                    }
                    4 => {
                        callback.kind = 1;
                        callback.data.pointer = helpers::reovim_api_string_to_cstr(
                            (*h.api).helpers,
                            o.callback.data.string,
                        )
                        .cast();
                    }
                    _ => {
                        expect(
                            h,
                            e,
                            c"callback",
                            c"Lua function or Vim function name",
                            o.callback.kind,
                        );
                        break 'create;
                    }
                }
            } else if has(3) {
                command = helpers::reovim_api_string_to_cstr((*h.api).helpers, o.command);
            } else {
                required(h, e, c"'command' or 'callback'");
                break 'create;
            }
            let group = group(h, o.group, e);
            if group == h.error_group {
                break 'create;
            }
            let has = |n: usize| o.present & h.create_bits[n] != 0;
            let has_buf = has(0) || has(1);
            let buf = if has(1) { o.buf } else { o.buffer };
            if has(0) && has(1) {
                conflict(h, e, c"buf", c"buffer");
                break 'create;
            }
            if has(8) && has_buf {
                conflict(h, e, c"pattern", c"buf");
                break 'create;
            }
            let pats = patterns(h, o.pattern, has_buf, buf, c"*".as_ptr().cast(), a, e);
            if (*e).kind != -1 {
                break 'create;
            }
            let desc = if has(4) { o.desc.data } else { ptr::null_mut() };
            if events.size == 0 {
                required(h, e, c"event");
                break 'create;
            }
            id = *h.next_id;
            *h.next_id = (*h.next_id).wrapping_add(1);
            for i in 0..events.size {
                let event = event(h, *events.items.add(i), e);
                if (*e).kind != -1 {
                    break 'create;
                }
                for j in 0..pats.size {
                    let pat = (*pats.items.add(j)).data.string;
                    let old = helpers::reovim_api_api_set_sctx((*h.api).helpers, channel);
                    let result = (h.register)(
                        id,
                        event,
                        pat.data,
                        pat.size as i32,
                        group,
                        o.once,
                        o.nested,
                        desc,
                        command,
                        &mut callback,
                    );
                    *helper(h).script = old;
                    if result == 0 {
                        fail(h, e, b"Failed to set autocmd");
                        break 'create;
                    }
                }
            }
        }
        if !command.is_null() {
            crate::allocation::reovim_xfree(command.cast(), helper(h).allocation);
        } else {
            expression::reovim_callback_free(h.expression, &mut callback);
        }
        id
    }
}
unsafe fn clear(h: &Host, o: *const ClearOptions, a: *mut Arena, e: *mut Error) {
    unsafe {
        let o = &*o;
        let events = unpack(h, o.event, c"event".as_ptr().cast(), false, a, e);
        if (*e).kind != -1 {
            return;
        }
        let has = |n: usize| o.present & h.clear_bits[n] != 0;
        let has_buf = has(0) || has(1);
        let buf = if has(1) { o.buf } else { o.buffer };
        if has(0) && has(1) {
            conflict(h, e, c"buf", c"buffer");
            return;
        }
        if has(4) && has_buf {
            conflict(h, e, c"pattern", c"buf");
            return;
        }
        let group = group(h, o.group, e);
        if group == h.error_group {
            return;
        }
        let pats = patterns(h, o.pattern, has_buf, buf, c"".as_ptr().cast(), a, e);
        if (*e).kind != -1 {
            return;
        }
        if events.size == 0 {
            for event in 0..h.events {
                for j in 0..pats.size {
                    if !clear_one(h, event, (*pats.items.add(j)).data.string.data, group, e) {
                        return;
                    }
                }
            }
        } else {
            for i in 0..events.size {
                let event = event(h, *events.items.add(i), e);
                if (*e).kind != -1 {
                    return;
                }
                for j in 0..pats.size {
                    if !clear_one(h, event, (*pats.items.add(j)).data.string.data, group, e) {
                        return;
                    }
                }
            }
        }
    }
}
unsafe fn execute(h: &Host, ev: Object, o: *mut ExecOptions, a: *mut Arena, e: *mut Error) {
    unsafe {
        let o = &mut *o;
        let events = unpack(h, ev, c"event".as_ptr().cast(), true, a, e);
        if (*e).kind != -1 {
            return;
        }
        let group = if o.group.kind == 0 {
            h.all_groups
        } else {
            group(h, o.group, e)
        };
        if group == h.error_group {
            return;
        }
        let has = |n: usize| o.present & h.exec_bits[n] != 0;
        let has_buf = has(0) || has(1);
        let buf = if has(1) { o.buf } else { o.buffer };
        let mut b = *helper(h).current_buffer;
        if has(0) && has(1) {
            conflict(h, e, c"buf", c"buffer");
            return;
        }
        if has_buf {
            if has(4) {
                conflict(h, e, c"pattern", c"buf");
                return;
            }
            b = helpers::reovim_api_find_buffer_by_handle((*h.api).helpers, buf, e);
            if (*e).kind != -1 {
                return;
            }
        }
        let pats = patterns(h, o.pattern, has_buf, buf, c"".as_ptr().cast(), a, e);
        if (*e).kind != -1 {
            return;
        }
        let data = if has(5) {
            ptr::addr_of_mut!(o.data)
        } else {
            ptr::null_mut()
        };
        let modeline = !has(3) || o.modeline;
        let mut did = false;
        for i in 0..events.size {
            let event = event(h, *events.items.add(i), e);
            if (*e).kind != -1 {
                return;
            }
            for j in 0..pats.size {
                let fname = if has_buf {
                    ptr::null_mut()
                } else {
                    (*pats.items.add(j)).data.string.data
                };
                did |= (h.apply)(
                    event,
                    fname,
                    ptr::null_mut(),
                    true,
                    group,
                    b,
                    ptr::null_mut(),
                    data,
                );
            }
        }
        if did && modeline {
            crate::value::window::reovim_do_modelines(0, h.windows);
        }
    }
}
unsafe fn get(h: &Host, o: *const GetOptions, a: *mut Arena, e: *mut Error) -> Array {
    unsafe {
        let o = &*o;
        let mut output = Vec::new();
        'query: {
            let group = match o.group.kind {
                0 => 0,
                4 => {
                    let id = (h.group_find)(o.group.data.string.data);
                    if id < 0 {
                        invalid(h, e, c"group", o.group.data.string.data, 0);
                        break 'query;
                    }
                    id
                }
                2 => {
                    let id = o.group.data.integer as i32;
                    let name = if id == 0 {
                        ptr::null_mut()
                    } else {
                        (h.group_name)(id)
                    };
                    if !(h.group_exists)(name) {
                        invalid(h, e, c"group", ptr::null(), o.group.data.integer);
                        break 'query;
                    }
                    id
                }
                _ => {
                    expect(h, e, c"group", c"String or Integer", o.group.kind);
                    break 'query;
                }
            };
            let has = |n: usize| o.present & h.get_bits[n] != 0;
            let id = if has(5) { o.id as i32 } else { -1 };
            let check_event = has(0);
            let mut inline_events = [false; 256];
            let mut overflow_events = Vec::new();
            let event_set = if check_event && h.events as usize > inline_events.len() {
                overflow_events.resize(h.events as usize, false);
                overflow_events.as_mut_slice()
            } else {
                &mut inline_events[..]
            };
            if check_event {
                match o.event.kind {
                    4 => {
                        let nr = event(h, o.event, e);
                        if (*e).kind != -1 {
                            break 'query;
                        }
                        event_set[nr as usize] = true;
                    }
                    5 => {
                        let input = o.event.data.array;
                        for i in 0..input.size {
                            let value = *input.items.add(i);
                            if value.kind != 4 {
                                expect(h, e, c"event item", c"String", value.kind);
                                break 'query;
                            }
                            let nr = event(h, value, e);
                            if (*e).kind != -1 {
                                break 'query;
                            }
                            event_set[nr as usize] = true;
                        }
                    }
                    _ => {
                        helpers::expected(
                            helper(h),
                            e,
                            c"event".as_ptr().cast(),
                            c"String or Array".as_ptr().cast(),
                            ptr::null(),
                        );
                        break 'query;
                    }
                }
            }
            let has_buf = has(3) || has(4);
            let buf = if has(4) { o.buf } else { o.buffer };
            if has(3) && has(4) {
                conflict(h, e, c"buf", c"buffer");
                break 'query;
            }
            if has(2) && has_buf {
                conflict(h, e, c"pattern", c"buf");
                break 'query;
            }
            let mut filters = [ptr::null::<u8>(); 256];
            let mut count = 0;
            if has(2) {
                match o.pattern.kind {
                    4 => {
                        filters[0] = o.pattern.data.string.data;
                        count = 1;
                    }
                    5 => {
                        let input = o.pattern.data.array;
                        if input.size > 256 {
                            helpers::set_error(
                                helper(h),
                                e,
                                1,
                                b"Too many patterns (maximum of 256)",
                            );
                            break 'query;
                        }
                        for i in 0..input.size {
                            let value = *input.items.add(i);
                            if value.kind != 4 {
                                expect(h, e, c"pattern", c"String", value.kind);
                                break 'query;
                            }
                            filters[count] = value.data.string.data;
                            count += 1;
                        }
                    }
                    _ => {
                        expect(h, e, c"pattern", c"String or Array", o.pattern.kind);
                        break 'query;
                    }
                }
            }
            if matches!(buf.kind, 2 | 8) {
                let value = local_pattern(h, a, buf.data.integer as i32, e);
                if (*e).kind != -1 {
                    break 'query;
                }
                filters[count] = value.data.string.data;
                count += 1;
            } else if buf.kind == 5 {
                let input = buf.data.array;
                if input.size > 256 {
                    helpers::set_error(helper(h), e, 1, b"Too many buffers (maximum of 256)");
                    break 'query;
                }
                for i in 0..input.size {
                    let value = *input.items.add(i);
                    if !matches!(value.kind, 2 | 8) {
                        expect(h, e, c"buffer", c"Integer", value.kind);
                        break 'query;
                    }
                    let pat = local_pattern(h, a, value.data.integer as i32, e);
                    if (*e).kind != -1 {
                        break 'query;
                    }
                    filters[count] = pat.data.string.data;
                    count += 1;
                }
            } else if has_buf {
                expect(h, e, c"buffer", c"Integer or Array", buf.kind);
                break 'query;
            }
            for filter in &mut filters[..count] {
                let n = CStr::from_ptr((*filter).cast()).to_bytes().len() as i32;
                if (h.is_local)(*filter, n) {
                    let mut local = [0u8; 25];
                    (h.normalize)(local.as_mut_ptr(), *filter, n, (h.local_number)(*filter, n));
                    *filter = helpers::arena_string(helper(h), a, borrowed(local.as_ptr())).data;
                }
            }
            for ev in 0..h.events {
                if check_event && !event_set[ev as usize] {
                    continue;
                }
                let commands = &*(h.commands)(ev);
                for i in 0..commands.size {
                    let ac = &*commands.items.add(i);
                    if ac.pattern.is_null() {
                        continue;
                    }
                    let ap = &*ac.pattern;
                    if id != -1 && ac.id != id as i64 {
                        continue;
                    }
                    if group != 0 && ap.group != group {
                        continue;
                    }
                    if count > 0 {
                        unsafe extern "C" {
                            fn strcmp(left: *const u8, right: *const u8) -> i32;
                        }
                        let matched = filters[..count]
                            .iter()
                            .any(|&pat| strcmp(ap.pattern, pat) == 0);
                        if !matched {
                            continue;
                        }
                    }
                    let mut info = helpers::arena_dict(helper(h), a, 12);
                    if ap.group != h.default_group {
                        put(&mut info, c"group", integer(ap.group as i64));
                        put(
                            &mut info,
                            c"group_name",
                            obj_string(borrowed((h.group_name)(ap.group))),
                        );
                    }
                    if ac.id > 0 {
                        put(&mut info, c"id", integer(ac.id));
                    }
                    if !ac.desc.is_null() {
                        put(&mut info, c"desc", obj_string(borrowed(ac.desc)));
                    }
                    if !ac.command.is_null() {
                        put(&mut info, c"command", obj_string(borrowed(ac.command)));
                    } else {
                        put(&mut info, c"command", obj_string(helpers::empty_string()));
                        let cb = ptr::addr_of!(ac.callback).cast_mut();
                        match ac.callback.kind {
                            3 => {
                                if executor::reovim_lua_ref_is_function(
                                    ac.callback.data.lua_ref,
                                    (*h.api).lua,
                                ) {
                                    put(
                                        &mut info,
                                        c"callback",
                                        Object {
                                            kind: 7,
                                            data: ApiData {
                                                lua_ref: executor::reovim_lua_copy_ref(
                                                    ac.callback.data.lua_ref,
                                                    (*h.api).lua,
                                                ),
                                            },
                                        },
                                    );
                                }
                            }
                            1 | 2 => {
                                put(
                                    &mut info,
                                    c"callback",
                                    obj_string(borrowed(expression::reovim_callback_to_string(
                                        h.expression,
                                        cb,
                                        a.cast(),
                                    ))),
                                );
                            }
                            0 => std::process::abort(),
                            _ => {}
                        }
                    }
                    put(&mut info, c"pattern", obj_string(borrowed(ap.pattern)));
                    put(
                        &mut info,
                        c"event",
                        obj_string(borrowed((h.event_name)(ev))),
                    );
                    put(&mut info, c"once", boolean(ac.once));
                    put(&mut info, c"buflocal", boolean(ap.buffer != 0));
                    if ap.buffer != 0 {
                        put(&mut info, c"buf", integer(ap.buffer as i64));
                        put(&mut info, c"buffer", integer(ap.buffer as i64));
                    }
                    output.push(Object {
                        kind: 6,
                        data: ApiData { dict: info },
                    });
                }
            }
        }
        array_from(h, a, &output)
    }
}
// `api/autocmd.c` is not compiled under REOVIM_RUST_CORE: its Host table, autocmd id counter
// and API entry points live here.
static mut NEXT_AUTOCMD_ID: i64 = 1;
unsafe extern "C" {
    static reovim_expression_host: ExpressionHost;
    static reovim_window_host: crate::value::window::WindowHost;
    // Same signature as the other crate declarations (`clashing_extern_declarations`).
    fn apply_autocmds_group(
        event: i32,
        name: *const u8,
        io: *const u8,
        force: bool,
        group: i32,
        buf: *mut c_void,
        eap: *mut c_void,
        data: *mut Object,
    ) -> bool;
}
unsafe extern "C-unwind" {
    fn augroup_find(name: *const u8) -> i32;
    fn augroup_name(group: i32) -> *mut u8;
    fn augroup_exists(name: *const u8) -> bool;
    fn augroup_add(name: *const u8) -> i32;
    fn augroup_del(name: *mut u8, stupid_legacy_mode: bool);
    fn aucmd_del_for_event_and_group(event: i32, group: i32);
    fn event_name2nr_str(name: String) -> i32;
    fn event_nr2name(event: i32) -> *const u8;
    fn au_get_autocmds_for_event(event: i32) -> *mut Commands;
    fn aucmd_span_pattern(pattern: *const u8, end: *mut *const u8) -> usize;
    fn aupat_is_buflocal(pattern: *const u8, len: i32) -> bool;
    fn aupat_get_buflocal_nr(pattern: *const u8, len: i32) -> i32;
    fn aupat_normalize_buflocal_pat(dest: *mut u8, pattern: *const u8, len: i32, buflocal: i32);
    fn autocmd_register(
        id: i64,
        event: i32,
        pattern: *const u8,
        len: i32,
        group: i32,
        once: bool,
        nested: bool,
        desc: *const u8,
        command: *const u8,
        callback: *mut Callback,
    ) -> i32;
    fn autocmd_delete_id(id: i64) -> bool;
    fn do_autocmd_event(
        event: i32,
        pattern: *const u8,
        once: bool,
        nested: i32,
        command: *const u8,
        delete: bool,
        group: i32,
    ) -> i32;
}
type ApplyHost = unsafe extern "C-unwind" fn(
    i32,
    *mut u8,
    *mut u8,
    bool,
    i32,
    *mut c_void,
    *mut c_void,
    *mut Object,
) -> bool;
type ApplyGroup = unsafe extern "C" fn(
    i32,
    *const u8,
    *const u8,
    bool,
    i32,
    *mut c_void,
    *mut c_void,
    *mut Object,
) -> bool;
unsafe impl Sync for Host {}
#[unsafe(no_mangle)]
#[allow(non_upper_case_globals)]
pub static reovim_api_autocmd_host: Host = Host {
    api: &raw const crate::api::vim::reovim_api_vim_host,
    expression: &raw const reovim_expression_host,
    next_id: &raw mut NEXT_AUTOCMD_ID,
    // NUM_EVENTS, AUGROUP_DEFAULT, AUGROUP_ERROR, AUGROUP_ALL, LUA_NOREF
    events: 145,
    default_group: -1,
    error_group: -2,
    all_groups: -3,
    no_ref: -2,
    // 1 << KEYSET_OPTIDX_clear_autocmds__{buffer,buf,event,group,pattern}
    clear_bits: [1 << 4, 1 << 1, 1 << 2, 1 << 3, 1 << 5],
    // 1 << KEYSET_OPTIDX_create_autocmd__{buffer,buf,callback,command,desc,group,nested,once,
    // pattern}
    create_bits: [
        1 << 5,
        1 << 1,
        1 << 9,
        1 << 7,
        1 << 2,
        1 << 4,
        1 << 6,
        1 << 3,
        1 << 8,
    ],
    // 1 << KEYSET_OPTIDX_exec_autocmds__{buffer,buf,group,modeline,pattern,data}
    exec_bits: [1 << 4, 1 << 1, 1 << 3, 1 << 6, 1 << 5, 1 << 2],
    // 1 << KEYSET_OPTIDX_get_autocmds__{event,group,pattern,buffer,buf,id}
    get_bits: [1 << 3, 1 << 4, 1 << 6, 1 << 5, 1 << 2, 1 << 1],
    // 1 << KEYSET_OPTIDX_create_augroup__clear
    group_clear: 1 << 1,
    group_find: augroup_find,
    group_name: augroup_name,
    group_exists: augroup_exists,
    group_add: augroup_add,
    group_delete: augroup_del,
    delete_group_event: aucmd_del_for_event_and_group,
    event_number: event_name2nr_str,
    event_name: event_nr2name,
    commands: au_get_autocmds_for_event,
    span: aucmd_span_pattern,
    is_local: aupat_is_buflocal,
    local_number: aupat_get_buflocal_nr,
    normalize: aupat_normalize_buflocal_pat,
    register: autocmd_register,
    delete_id: autocmd_delete_id,
    clear_event: do_autocmd_event,
    // SAFETY: identical C ABI; only pointer mutability and the unwind ABI marker differ.
    apply: unsafe { mem::transmute::<ApplyGroup, ApplyHost>(apply_autocmds_group) },
    windows: &raw const reovim_window_host,
};
macro_rules! entry{($symbol:literal,$name:ident,$f:ident,($($arg:ident:$ty:ty),*)->$result:ty)=>{
 /// # Safety
 /// Retains Neovim's `api/autocmd.c` C entry point contract.
 #[unsafe(export_name=$symbol)]pub unsafe extern "C-unwind" fn $name($($arg:$ty),*)->$result{unsafe{$f(&crate::api::autocmd::reovim_api_autocmd_host,$($arg),*)}}
};}
entry!("nvim_get_autocmds",entry_nvim_get_autocmds,get,(o:*const GetOptions,a:*mut Arena,e:*mut Error)->Array);
entry!("nvim_create_autocmd",entry_nvim_create_autocmd,create,(channel:u64,ev:Object,o:*mut CreateOptions,a:*mut Arena,e:*mut Error)->i64);
entry!("nvim_del_autocmd",entry_nvim_del_autocmd,del,(id:i64,e:*mut Error)->());
entry!("nvim_clear_autocmds",entry_nvim_clear_autocmds,clear,(o:*const ClearOptions,a:*mut Arena,e:*mut Error)->());
entry!("nvim_create_augroup",entry_nvim_create_augroup,group_create,(channel:u64,name:String,o:*const GroupOptions,e:*mut Error)->i64);
entry!("nvim_del_augroup_by_id",entry_nvim_del_augroup_by_id,group_del_id,(id:i64,e:*mut Error)->());
entry!("nvim_del_augroup_by_name",entry_nvim_del_augroup_by_name,group_del_name,(name:String,e:*mut Error)->());
entry!("nvim_exec_autocmds",entry_nvim_exec_autocmds,execute,(ev:Object,o:*mut ExecOptions,a:*mut Arena,e:*mut Error)->());

/// # Safety
/// `out` has space for capacity entries;NULL is allowed only for zero capacity.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_api_autocmd_layout(out: *mut usize, capacity: usize) -> usize {
    let values = [
        mem::size_of::<ClearOptions>(),
        mem::align_of::<ClearOptions>(),
        mem::offset_of!(ClearOptions, present),
        mem::offset_of!(ClearOptions, buffer),
        mem::offset_of!(ClearOptions, buf),
        mem::offset_of!(ClearOptions, event),
        mem::offset_of!(ClearOptions, group),
        mem::offset_of!(ClearOptions, pattern),
        mem::size_of::<CreateOptions>(),
        mem::align_of::<CreateOptions>(),
        mem::offset_of!(CreateOptions, present),
        mem::offset_of!(CreateOptions, buffer),
        mem::offset_of!(CreateOptions, buf),
        mem::offset_of!(CreateOptions, callback),
        mem::offset_of!(CreateOptions, command),
        mem::offset_of!(CreateOptions, desc),
        mem::offset_of!(CreateOptions, group),
        mem::offset_of!(CreateOptions, nested),
        mem::offset_of!(CreateOptions, once),
        mem::offset_of!(CreateOptions, pattern),
        mem::size_of::<ExecOptions>(),
        mem::align_of::<ExecOptions>(),
        mem::offset_of!(ExecOptions, present),
        mem::offset_of!(ExecOptions, buffer),
        mem::offset_of!(ExecOptions, buf),
        mem::offset_of!(ExecOptions, group),
        mem::offset_of!(ExecOptions, modeline),
        mem::offset_of!(ExecOptions, pattern),
        mem::offset_of!(ExecOptions, data),
        mem::size_of::<GetOptions>(),
        mem::align_of::<GetOptions>(),
        mem::offset_of!(GetOptions, present),
        mem::offset_of!(GetOptions, event),
        mem::offset_of!(GetOptions, group),
        mem::offset_of!(GetOptions, pattern),
        mem::offset_of!(GetOptions, buffer),
        mem::offset_of!(GetOptions, buf),
        mem::offset_of!(GetOptions, id),
        mem::size_of::<GroupOptions>(),
        mem::align_of::<GroupOptions>(),
        mem::offset_of!(GroupOptions, present),
        mem::offset_of!(GroupOptions, clear),
        mem::size_of::<Host>(),
        mem::align_of::<Host>(),
        mem::offset_of!(Host, api),
        mem::offset_of!(Host, expression),
        mem::offset_of!(Host, next_id),
        mem::offset_of!(Host, events),
        mem::offset_of!(Host, default_group),
        mem::offset_of!(Host, error_group),
        mem::offset_of!(Host, all_groups),
        mem::offset_of!(Host, no_ref),
        mem::offset_of!(Host, clear_bits),
        mem::offset_of!(Host, create_bits),
        mem::offset_of!(Host, exec_bits),
        mem::offset_of!(Host, get_bits),
        mem::offset_of!(Host, group_clear),
        mem::offset_of!(Host, group_find),
        mem::offset_of!(Host, group_name),
        mem::offset_of!(Host, group_exists),
        mem::offset_of!(Host, group_add),
        mem::offset_of!(Host, group_delete),
        mem::offset_of!(Host, delete_group_event),
        mem::offset_of!(Host, event_number),
        mem::offset_of!(Host, event_name),
        mem::offset_of!(Host, commands),
        mem::offset_of!(Host, span),
        mem::offset_of!(Host, is_local),
        mem::offset_of!(Host, local_number),
        mem::offset_of!(Host, normalize),
        mem::offset_of!(Host, register),
        mem::offset_of!(Host, delete_id),
        mem::offset_of!(Host, clear_event),
        mem::offset_of!(Host, apply),
        mem::offset_of!(Host, windows),
        mem::size_of::<Pattern>(),
        mem::align_of::<Pattern>(),
        mem::offset_of!(Pattern, refs),
        mem::offset_of!(Pattern, pattern),
        mem::offset_of!(Pattern, regex),
        mem::offset_of!(Pattern, group),
        mem::offset_of!(Pattern, len),
        mem::offset_of!(Pattern, buffer),
        mem::offset_of!(Pattern, allow_dirs),
        mem::size_of::<Command>(),
        mem::align_of::<Command>(),
        mem::offset_of!(Command, pattern),
        mem::offset_of!(Command, id),
        mem::offset_of!(Command, desc),
        mem::offset_of!(Command, command),
        mem::offset_of!(Command, callback),
        mem::offset_of!(Command, script),
        mem::offset_of!(Command, once),
        mem::offset_of!(Command, nested),
        mem::size_of::<Commands>(),
        mem::align_of::<Commands>(),
        mem::offset_of!(Commands, size),
        mem::offset_of!(Commands, capacity),
        mem::offset_of!(Commands, items),
        mem::size_of::<Callback>(),
        mem::align_of::<Callback>(),
        mem::offset_of!(Callback, data),
        mem::offset_of!(Callback, kind),
        mem::size_of::<ScriptContext>(),
        mem::align_of::<ScriptContext>(),
        mem::offset_of!(ScriptContext, id),
        mem::offset_of!(ScriptContext, sequence),
        mem::offset_of!(ScriptContext, line),
        mem::offset_of!(ScriptContext, channel),
    ];
    if capacity >= values.len() {
        unsafe {
            ptr::copy_nonoverlapping(values.as_ptr(), out, values.len());
        }
    }
    values.len()
}
