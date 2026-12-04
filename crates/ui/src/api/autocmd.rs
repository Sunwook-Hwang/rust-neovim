//! Autocommand API controllers retain the separate editor autocmd service owner.
#![allow(clippy::too_many_arguments)]
use super::helpers;
use crate::{
    allocation::Arena,
    decoration::{
        ApiArray as Array, ApiData, ApiDict as Dict, ApiError as Error, ApiObject as Object,
        ApiPair as Pair, ApiString as String,
    },
    upcalls as executor,
    value::{Callback, CallbackPayload, expression},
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
pub use crate::value::abi_types::{Command, Commands, Pattern};
const NUM_EVENTS: i32 = 145;
const AUGROUP_DEFAULT: i32 = -1;
const AUGROUP_ERROR: i32 = -2;
const AUGROUP_ALL: i32 = -3;
const LUA_NOREF: i32 = -2;
const CLEAR_BITS: [u64; 5] = [
    super::keydict_masks::clear_autocmds::BIT_BUFFER,
    super::keydict_masks::clear_autocmds::BIT_BUF,
    super::keydict_masks::clear_autocmds::BIT_EVENT,
    super::keydict_masks::clear_autocmds::BIT_GROUP,
    super::keydict_masks::clear_autocmds::BIT_PATTERN,
];
const CREATE_BITS: [u64; 9] = [
    super::keydict_masks::create_autocmd::BIT_BUFFER,
    super::keydict_masks::create_autocmd::BIT_BUF,
    super::keydict_masks::create_autocmd::BIT_CALLBACK,
    super::keydict_masks::create_autocmd::BIT_COMMAND,
    super::keydict_masks::create_autocmd::BIT_DESC,
    super::keydict_masks::create_autocmd::BIT_GROUP,
    super::keydict_masks::create_autocmd::BIT_NESTED,
    super::keydict_masks::create_autocmd::BIT_ONCE,
    super::keydict_masks::create_autocmd::BIT_PATTERN,
];
const EXEC_BITS: [u64; 6] = [
    super::keydict_masks::exec_autocmds::BIT_BUFFER,
    super::keydict_masks::exec_autocmds::BIT_BUF,
    super::keydict_masks::exec_autocmds::BIT_GROUP,
    super::keydict_masks::exec_autocmds::BIT_MODELINE,
    super::keydict_masks::exec_autocmds::BIT_PATTERN,
    super::keydict_masks::exec_autocmds::BIT_DATA,
];
const GET_BITS: [u64; 6] = [
    super::keydict_masks::get_autocmds::BIT_EVENT,
    super::keydict_masks::get_autocmds::BIT_GROUP,
    super::keydict_masks::get_autocmds::BIT_PATTERN,
    super::keydict_masks::get_autocmds::BIT_BUFFER,
    super::keydict_masks::get_autocmds::BIT_BUF,
    super::keydict_masks::get_autocmds::BIT_ID,
];
const GROUP_CLEAR: u64 = super::keydict_masks::create_augroup::BIT_CLEAR;
unsafe fn helper() -> &'static helpers::Host {
    unsafe { &*crate::api::vim::vim_hf::helpers() }
}
unsafe fn expect(e: *mut Error, key: &CStr, want: &CStr, kind: i32) {
    unsafe {
        helpers::expected(
            helper(),
            e,
            key.as_ptr().cast(),
            want.as_ptr().cast(),
            helpers::reovim_api_api_typename(kind),
        )
    }
}
unsafe fn invalid(e: *mut Error, key: &CStr, text: *const u8, n: i64) {
    unsafe { helpers::invalid(helper(), e, key.as_ptr().cast(), text, n, true) }
}
unsafe fn conflict(e: *mut Error, a: &CStr, b: &CStr) {
    unsafe {
        helpers::reovim_api_api_err_conflict(
            crate::api::vim::vim_hf::helpers(),
            e,
            a.as_ptr().cast(),
            b.as_ptr().cast(),
        )
    }
}
unsafe fn required(e: *mut Error, key: &CStr) {
    unsafe {
        helpers::reovim_api_api_err_required(
            crate::api::vim::vim_hf::helpers(),
            e,
            key.as_ptr().cast(),
        )
    }
}
unsafe fn fail(e: *mut Error, text: &[u8]) {
    unsafe { helpers::set_error(helper(), e, 0, text) }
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
unsafe fn array_from(a: *mut Arena, values: &[Object]) -> Array {
    unsafe {
        let mut out = helpers::arena_array(helper(), a, values.len());
        if !values.is_empty() {
            ptr::copy_nonoverlapping(values.as_ptr(), out.items, values.len());
        }
        out.size = values.len();
        out
    }
}
unsafe fn unpack(
    v: Object,
    k: *const u8,
    required_value: bool,
    a: *mut Arena,
    e: *mut Error,
) -> Array {
    unsafe {
        match v.kind {
            4 => array_from(a, &[v]),
            5 => {
                if helpers::reovim_api_check_string_array(
                    crate::api::vim::vim_hf::helpers(),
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
                        helper(),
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
unsafe fn group(v: Object, e: *mut Error) -> i32 {
    unsafe {
        match v.kind {
            0 => AUGROUP_DEFAULT,
            4 => {
                let id = augroup_find(v.data.string.data);
                if id == AUGROUP_ERROR {
                    invalid(e, c"group", v.data.string.data, 0);
                }
                id
            }
            2 => {
                let id = v.data.integer as i32;
                let name = if id == 0 {
                    ptr::null_mut()
                } else {
                    augroup_name(id)
                };
                if !augroup_exists(name) {
                    invalid(e, c"group", ptr::null(), id as i64);
                    AUGROUP_ERROR
                } else {
                    id
                }
            }
            _ => {
                expect(e, c"group", c"String or Integer", v.kind);
                AUGROUP_ERROR
            }
        }
    }
}
unsafe fn event(v: Object, e: *mut Error) -> i32 {
    unsafe {
        let id = event_name2nr_str(v.data.string);
        if id >= NUM_EVENTS {
            invalid(e, c"event", v.data.string.data, 0);
        }
        id
    }
}
unsafe fn local_pattern(a: *mut Arena, buf: i32, e: *mut Error) -> Object {
    unsafe {
        let b =
            helpers::reovim_api_find_buffer_by_handle(crate::api::vim::vim_hf::helpers(), buf, e);
        if (*e).kind != -1 {
            return helpers::nil();
        }
        let id = ptr::read(
            b.cast::<u8>()
                .add(crate::api::helpers::BUFFER_HANDLE)
                .cast::<i32>(),
        );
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
            helper(),
            a,
            String {
                data: text.as_mut_ptr(),
                size: 9 + digits.len(),
            },
        ))
    }
}
unsafe fn patterns(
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
                    crate::api::vim::vim_hf::helpers(),
                    pattern.data.array,
                    c"pattern".as_ptr().cast(),
                    true,
                    e,
                ) {
                    return helpers::empty_array();
                }
                pattern.data.array
            } else {
                expect(e, c"pattern", c"String or Table", pattern.kind);
                return helpers::empty_array();
            };
            for i in 0..input.size {
                let mut pat = (*input.items.add(i)).data.string.data.cast_const();
                let mut len = aucmd_span_pattern(pat, &mut pat);
                while len > 0 {
                    push_output(obj_string(helpers::arena_string(
                        helper(),
                        a,
                        String {
                            data: pat.cast_mut(),
                            size: len,
                        },
                    )));
                    len = aucmd_span_pattern(pat.add(len), &mut pat);
                }
            }
        } else if has_buf {
            let value = local_pattern(a, buf, e);
            if (*e).kind != -1 {
                return helpers::empty_array();
            }
            push_output(value);
        }
        if output_count == 0 && !fallback.is_null() {
            return array_from(a, &[obj_string(borrowed(fallback))]);
        }
        let output = if output_count <= inline_output.len() {
            &inline_output[..output_count]
        } else {
            overflow_output.as_slice()
        };
        array_from(a, output)
    }
}
unsafe fn clear_one(event: i32, pat: *const u8, group: i32, e: *mut Error) -> bool {
    unsafe {
        if do_autocmd_event(event, pat, false, 0, c"".as_ptr().cast(), true, group) == 0 {
            fail(e, b"Failed to clear autocmd");
            false
        } else {
            true
        }
    }
}
unsafe fn del(id: i64, e: *mut Error) {
    unsafe {
        if id <= 0 {
            invalid(e, c"autocmd id", ptr::null(), id);
            return;
        }
        if !autocmd_delete_id(id) {
            fail(e, b"Failed to delete autocmd");
        }
    }
}
unsafe fn group_del_name(name: String, e: *mut Error) {
    unsafe {
        let mut saved = mem::zeroed();
        helpers::reovim_api_try_enter(crate::api::vim::vim_hf::helpers(), &mut saved);
        augroup_del(name.data, false);
        helpers::reovim_api_try_leave(crate::api::vim::vim_hf::helpers(), &saved, e);
    }
}
unsafe fn group_del_id(id: i64, e: *mut Error) {
    unsafe {
        let mut saved = mem::zeroed();
        helpers::reovim_api_try_enter(crate::api::vim::vim_hf::helpers(), &mut saved);
        let name = if id == 0 {
            ptr::null_mut()
        } else {
            augroup_name(id as i32)
        };
        augroup_del(name, false);
        helpers::reovim_api_try_leave(crate::api::vim::vim_hf::helpers(), &saved, e);
    }
}
unsafe fn group_create(channel: u64, name: String, o: *const GroupOptions, e: *mut Error) -> i64 {
    unsafe {
        let clear = (*o).present & GROUP_CLEAR == 0 || (*o).clear;
        let old = helpers::reovim_api_api_set_sctx(crate::api::vim::vim_hf::helpers(), channel);
        let id = augroup_add(name.data);
        if id == AUGROUP_ERROR {
            fail(e, b"Failed to set augroup");
            return -1;
        } // Original early return bypasses WITH_SCRIPT_CONTEXT restoration.
        if clear {
            aucmd_del_for_event_and_group(-1, id);
        }
        *crate::api::helpers::helpers_hf::script() = old;
        id as i64
    }
}
unsafe fn create(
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
            let events = unpack(ev, c"event".as_ptr().cast(), true, a, e);
            if (*e).kind != -1 {
                break 'create;
            }
            let has = |n: usize| o.present & CREATE_BITS[n] != 0;
            if has(2) && has(3) {
                conflict(e, c"callback", c"command");
                break 'create;
            }
            if has(2) {
                match o.callback.kind {
                    7 => {
                        let reference = o.callback.data.lua_ref;
                        if reference == LUA_NOREF {
                            invalid(e, c"callback", c"<no value>".as_ptr().cast(), 0);
                            break 'create;
                        }
                        if !executor::reovim_lua_ref_is_function(
                            reference,
                            crate::api::vim::vim_hf::lua(),
                        ) {
                            invalid(e, c"callback", c"<not a function>".as_ptr().cast(), 0);
                            break 'create;
                        }
                        callback.kind = 3;
                        callback.data.lua_ref = reference;
                        o.callback.data.lua_ref = LUA_NOREF;
                    }
                    crate::script::api_object::SCRIPT_REF => {
                        // Native callable: the autocmd takes over the reference,
                        // as with a Lua ref.
                        let Some((engine, id)) =
                            crate::script::api_object::script_ref_parts(&o.callback)
                        else {
                            invalid(e, c"callback", c"<not a function>".as_ptr().cast(), 0);
                            break 'create;
                        };
                        callback.kind = engine.callback_kind();
                        callback.data.lua_ref = id;
                        o.callback = Object {
                            kind: 0,
                            data: ApiData { integer: 0 },
                        };
                    }
                    4 => {
                        callback.kind = 1;
                        callback.data.pointer = helpers::reovim_api_string_to_cstr(
                            crate::api::vim::vim_hf::helpers(),
                            o.callback.data.string,
                        )
                        .cast();
                    }
                    _ => {
                        expect(
                            e,
                            c"callback",
                            c"Lua function or Vim function name",
                            o.callback.kind,
                        );
                        break 'create;
                    }
                }
            } else if has(3) {
                command = helpers::reovim_api_string_to_cstr(
                    crate::api::vim::vim_hf::helpers(),
                    o.command,
                );
            } else {
                required(e, c"'command' or 'callback'");
                break 'create;
            }
            let group = group(o.group, e);
            if group == AUGROUP_ERROR {
                break 'create;
            }
            let has = |n: usize| o.present & CREATE_BITS[n] != 0;
            let has_buf = has(0) || has(1);
            let buf = if has(1) { o.buf } else { o.buffer };
            if has(0) && has(1) {
                conflict(e, c"buf", c"buffer");
                break 'create;
            }
            if has(8) && has_buf {
                conflict(e, c"pattern", c"buf");
                break 'create;
            }
            let pats = patterns(o.pattern, has_buf, buf, c"*".as_ptr().cast(), a, e);
            if (*e).kind != -1 {
                break 'create;
            }
            let desc = if has(4) { o.desc.data } else { ptr::null_mut() };
            if events.size == 0 {
                required(e, c"event");
                break 'create;
            }
            id = NEXT_AUTOCMD_ID;
            NEXT_AUTOCMD_ID = NEXT_AUTOCMD_ID.wrapping_add(1);
            for i in 0..events.size {
                let event = event(*events.items.add(i), e);
                if (*e).kind != -1 {
                    break 'create;
                }
                for j in 0..pats.size {
                    let pat = (*pats.items.add(j)).data.string;
                    let old = helpers::reovim_api_api_set_sctx(
                        crate::api::vim::vim_hf::helpers(),
                        channel,
                    );
                    let result = autocmd_register(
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
                    *crate::api::helpers::helpers_hf::script() = old;
                    if result == 0 {
                        fail(e, b"Failed to set autocmd");
                        break 'create;
                    }
                }
            }
        }
        if !command.is_null() {
            crate::allocation::reovim_xfree(
                command.cast(),
                crate::api::helpers::helpers_hf::allocation(),
            );
        } else {
            expression::reovim_callback_free((&raw const crate::value::expression::evaluator::retired::hosts::reovim_expression_host).cast(), &mut callback);
        }
        id
    }
}
unsafe fn clear(o: *const ClearOptions, a: *mut Arena, e: *mut Error) {
    unsafe {
        let o = &*o;
        let events = unpack(o.event, c"event".as_ptr().cast(), false, a, e);
        if (*e).kind != -1 {
            return;
        }
        let has = |n: usize| o.present & CLEAR_BITS[n] != 0;
        let has_buf = has(0) || has(1);
        let buf = if has(1) { o.buf } else { o.buffer };
        if has(0) && has(1) {
            conflict(e, c"buf", c"buffer");
            return;
        }
        if has(4) && has_buf {
            conflict(e, c"pattern", c"buf");
            return;
        }
        let group = group(o.group, e);
        if group == AUGROUP_ERROR {
            return;
        }
        let pats = patterns(o.pattern, has_buf, buf, c"".as_ptr().cast(), a, e);
        if (*e).kind != -1 {
            return;
        }
        if events.size == 0 {
            for event in 0..NUM_EVENTS {
                for j in 0..pats.size {
                    if !clear_one(event, (*pats.items.add(j)).data.string.data, group, e) {
                        return;
                    }
                }
            }
        } else {
            for i in 0..events.size {
                let event = event(*events.items.add(i), e);
                if (*e).kind != -1 {
                    return;
                }
                for j in 0..pats.size {
                    if !clear_one(event, (*pats.items.add(j)).data.string.data, group, e) {
                        return;
                    }
                }
            }
        }
    }
}
unsafe fn execute(ev: Object, o: *mut ExecOptions, a: *mut Arena, e: *mut Error) {
    unsafe {
        let o = &mut *o;
        let events = unpack(ev, c"event".as_ptr().cast(), true, a, e);
        if (*e).kind != -1 {
            return;
        }
        let group = if o.group.kind == 0 {
            AUGROUP_ALL
        } else {
            group(o.group, e)
        };
        if group == AUGROUP_ERROR {
            return;
        }
        let has = |n: usize| o.present & EXEC_BITS[n] != 0;
        let has_buf = has(0) || has(1);
        let buf = if has(1) { o.buf } else { o.buffer };
        let mut b = *crate::api::helpers::helpers_hf::current_buffer();
        if has(0) && has(1) {
            conflict(e, c"buf", c"buffer");
            return;
        }
        if has_buf {
            if has(4) {
                conflict(e, c"pattern", c"buf");
                return;
            }
            b = helpers::reovim_api_find_buffer_by_handle(
                crate::api::vim::vim_hf::helpers(),
                buf,
                e,
            );
            if (*e).kind != -1 {
                return;
            }
        }
        let pats = patterns(o.pattern, has_buf, buf, c"".as_ptr().cast(), a, e);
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
            let event = event(*events.items.add(i), e);
            if (*e).kind != -1 {
                return;
            }
            for j in 0..pats.size {
                let fname = if has_buf {
                    ptr::null_mut()
                } else {
                    (*pats.items.add(j)).data.string.data
                };
                did |= apply_autocmds_group_direct(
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
            crate::value::window::reovim_do_modelines(
                0,
                (&raw const crate::value::window::eval_retired::REOVIM_WINDOW_HOST)
                    .cast::<crate::value::window::WindowHost>(),
            );
        }
    }
}
unsafe fn get(o: *const GetOptions, a: *mut Arena, e: *mut Error) -> Array {
    unsafe {
        let o = &*o;
        let mut output = Vec::new();
        'query: {
            let group = match o.group.kind {
                0 => 0,
                4 => {
                    let id = augroup_find(o.group.data.string.data);
                    if id < 0 {
                        invalid(e, c"group", o.group.data.string.data, 0);
                        break 'query;
                    }
                    id
                }
                2 => {
                    let id = o.group.data.integer as i32;
                    let name = if id == 0 {
                        ptr::null_mut()
                    } else {
                        augroup_name(id)
                    };
                    if !augroup_exists(name) {
                        invalid(e, c"group", ptr::null(), o.group.data.integer);
                        break 'query;
                    }
                    id
                }
                _ => {
                    expect(e, c"group", c"String or Integer", o.group.kind);
                    break 'query;
                }
            };
            let has = |n: usize| o.present & GET_BITS[n] != 0;
            let id = if has(5) { o.id as i32 } else { -1 };
            let check_event = has(0);
            let mut single_event: i32 = -1;
            let mut inline_events = [false; 256];
            let mut overflow_events = Vec::new();
            let mut event_set: &mut [bool] = &mut [];
            if check_event {
                match o.event.kind {
                    4 => {
                        let nr = event(o.event, e);
                        if (*e).kind != -1 {
                            break 'query;
                        }
                        single_event = nr;
                    }
                    5 => {
                        event_set = if NUM_EVENTS as usize > inline_events.len() {
                            overflow_events.resize(NUM_EVENTS as usize, false);
                            overflow_events.as_mut_slice()
                        } else {
                            &mut inline_events[..]
                        };
                        let input = o.event.data.array;
                        for i in 0..input.size {
                            let value = *input.items.add(i);
                            if value.kind != 4 {
                                expect(e, c"event item", c"String", value.kind);
                                break 'query;
                            }
                            let nr = event(value, e);
                            if (*e).kind != -1 {
                                break 'query;
                            }
                            event_set[nr as usize] = true;
                        }
                    }
                    _ => {
                        helpers::expected(
                            helper(),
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
                conflict(e, c"buf", c"buffer");
                break 'query;
            }
            if has(2) && has_buf {
                conflict(e, c"pattern", c"buf");
                break 'query;
            }
            let mut filters_storage = mem::MaybeUninit::<[*const u8; 256]>::uninit();
            let filters = filters_storage.as_mut_ptr().cast::<*const u8>();
            let mut count = 0;
            if has(2) {
                match o.pattern.kind {
                    4 => {
                        *filters.add(0) = o.pattern.data.string.data;
                        count = 1;
                    }
                    5 => {
                        let input = o.pattern.data.array;
                        if input.size > 256 {
                            helpers::set_error(
                                helper(),
                                e,
                                1,
                                b"Too many patterns (maximum of 256)",
                            );
                            break 'query;
                        }
                        for i in 0..input.size {
                            let value = *input.items.add(i);
                            if value.kind != 4 {
                                expect(e, c"pattern", c"String", value.kind);
                                break 'query;
                            }
                            *filters.add(count) = value.data.string.data;
                            count += 1;
                        }
                    }
                    _ => {
                        expect(e, c"pattern", c"String or Array", o.pattern.kind);
                        break 'query;
                    }
                }
            }
            if matches!(buf.kind, 2 | 8) {
                let value = local_pattern(a, buf.data.integer as i32, e);
                if (*e).kind != -1 {
                    break 'query;
                }
                *filters.add(count) = value.data.string.data;
                count += 1;
            } else if buf.kind == 5 {
                let input = buf.data.array;
                if input.size > 256 {
                    helpers::set_error(helper(), e, 1, b"Too many buffers (maximum of 256)");
                    break 'query;
                }
                for i in 0..input.size {
                    let value = *input.items.add(i);
                    if !matches!(value.kind, 2 | 8) {
                        expect(e, c"buffer", c"Integer", value.kind);
                        break 'query;
                    }
                    let pat = local_pattern(a, value.data.integer as i32, e);
                    if (*e).kind != -1 {
                        break 'query;
                    }
                    *filters.add(count) = pat.data.string.data;
                    count += 1;
                }
            } else if has_buf {
                expect(e, c"buffer", c"Integer or Array", buf.kind);
                break 'query;
            }
            let active_filters = core::slice::from_raw_parts_mut(filters, count);
            for filter in active_filters.iter_mut() {
                let n = CStr::from_ptr((*filter).cast()).to_bytes().len() as i32;
                if aupat_is_buflocal(*filter, n) {
                    let mut local = [0u8; 25];
                    aupat_normalize_buflocal_pat(
                        local.as_mut_ptr(),
                        *filter,
                        n,
                        aupat_get_buflocal_nr(*filter, n),
                    );
                    *filter = helpers::arena_string(helper(), a, borrowed(local.as_ptr())).data;
                }
            }
            let ev_start = if single_event >= 0 { single_event } else { 0 };
            let ev_end = if single_event >= 0 {
                single_event + 1
            } else {
                NUM_EVENTS
            };
            for ev in ev_start..ev_end {
                if check_event && single_event < 0 && !event_set[ev as usize] {
                    continue;
                }
                let commands = &*au_get_autocmds_for_event(ev);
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
                        use crate::ffi::libc_ext::strcmp;
                        let matched = active_filters
                            .iter()
                            .any(|&pat| strcmp(ap.pattern, pat) == 0);
                        if !matched {
                            continue;
                        }
                    }
                    let mut info = helpers::arena_dict(helper(), a, 12);
                    if ap.group != AUGROUP_DEFAULT {
                        put(&mut info, c"group", integer(ap.group as i64));
                        put(
                            &mut info,
                            c"group_name",
                            obj_string(borrowed(augroup_name(ap.group))),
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
                                    crate::api::vim::vim_hf::lua(),
                                ) {
                                    put(
                                        &mut info,
                                        c"callback",
                                        Object {
                                            kind: 7,
                                            data: ApiData {
                                                lua_ref: executor::reovim_lua_copy_ref(
                                                    ac.callback.data.lua_ref,
                                                    crate::api::vim::vim_hf::lua(),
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
                                        (&raw const crate::value::expression::evaluator::retired::hosts::reovim_expression_host).cast(),
                                        cb,
                                        a.cast(),
                                    ))),
                                );
                            }
                            0 => std::process::abort(),
                            5 => {
                                let engine = crate::script::ScriptEngine::from_callback_kind(
                                    ac.callback.kind,
                                )
                                .expect("script kind");
                                put(
                                    &mut info,
                                    c"callback",
                                    crate::script::api_object::script_ref_object(
                                        engine,
                                        crate::script::copy_ref(engine, ac.callback.data.lua_ref),
                                    ),
                                );
                            }
                            _ => {}
                        }
                    }
                    put(&mut info, c"pattern", obj_string(borrowed(ap.pattern)));
                    put(&mut info, c"event", obj_string(borrowed(event_nr2name(ev))));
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
        array_from(a, &output)
    }
}
// `api/autocmd.c` is not compiled under REOVIM_RUST_CORE: its Host table, autocmd id counter
// and API entry points live here.
static mut NEXT_AUTOCMD_ID: i64 = 1;
use crate::autocmd::retired::{
    apply_autocmds_group, au_get_autocmds_for_event, aucmd_del_for_event_and_group,
    aucmd_span_pattern, augroup_add, augroup_del, augroup_exists, augroup_find, augroup_name,
    aupat_get_buflocal_nr, aupat_is_buflocal, aupat_normalize_buflocal_pat, autocmd_delete_id,
    autocmd_register, do_autocmd_event, event_name2nr_str, event_nr2name,
};
unsafe fn apply_autocmds_group_direct(
    event: i32,
    fname: *mut u8,
    fname_io: *mut u8,
    force: bool,
    group: i32,
    buf: *mut c_void,
    eap: *mut c_void,
    data: *mut Object,
) -> bool {
    unsafe { apply_autocmds_group(event, fname, fname_io, force, group, buf, eap, data) }
}
macro_rules! entry{($symbol:literal,$name:ident,$f:ident,($($arg:ident:$ty:ty),*)->$result:ty)=>{
 /// # Safety
 /// Retains Neovim's `api/autocmd.c` C entry point contract.
 pub unsafe extern "C-unwind" fn $name($($arg:$ty),*)->$result{unsafe{$f($($arg),*)}}
};}
macro_rules! entry_export{($symbol:literal,$name:ident,$f:ident,($($arg:ident:$ty:ty),*)->$result:ty)=>{
 /// # Safety
 /// Retains Neovim's `api/autocmd.c` C entry point contract.
 #[unsafe(export_name=$symbol)]pub unsafe extern "C-unwind" fn $name($($arg:$ty),*)->$result{unsafe{$f($($arg),*)}}
};}
entry_export!("nvim_get_autocmds",entry_nvim_get_autocmds,get,(o:*const GetOptions,a:*mut Arena,e:*mut Error)->Array);
entry_export!("nvim_create_autocmd",entry_nvim_create_autocmd,create,(channel:u64,ev:Object,o:*mut CreateOptions,a:*mut Arena,e:*mut Error)->i64);
entry!("nvim_del_autocmd",entry_nvim_del_autocmd,del,(id:i64,e:*mut Error)->());
entry!("nvim_clear_autocmds",entry_nvim_clear_autocmds,clear,(o:*const ClearOptions,a:*mut Arena,e:*mut Error)->());
entry!("nvim_create_augroup",entry_nvim_create_augroup,group_create,(channel:u64,name:String,o:*const GroupOptions,e:*mut Error)->i64);
entry!("nvim_del_augroup_by_id",entry_nvim_del_augroup_by_id,group_del_id,(id:i64,e:*mut Error)->());
entry!("nvim_del_augroup_by_name",entry_nvim_del_augroup_by_name,group_del_name,(name:String,e:*mut Error)->());
entry!("nvim_exec_autocmds",entry_nvim_exec_autocmds,execute,(ev:Object,o:*mut ExecOptions,a:*mut Arena,e:*mut Error)->());

/// Dispatches `DiagnosticChanged` for `buf` with `modeline = false` and `data = NULL` ONLY when
/// every registered `DiagnosticChanged` autocmd is a pure Lua callback (`command == NULL` and
/// `callback.kind == 3`).
///
/// Returns `false` if any non-Lua autocmd (Vimscript command/funcref or native callback) is
/// registered on `DiagnosticChanged`, or if `buf` is invalid, so the caller can fall back to
/// `nvim_exec_autocmds` with full C `Object` `data` marshaling.
///
/// # Safety
/// Must be called on the main editor thread with live Neovim state.
pub unsafe fn exec_diagnostic_changed_lua_only(buf: i32) -> bool {
    // SAFETY: Caller runs on the main editor thread with live autocmd/buffer state.
    unsafe {
        let diag_ev = event_name2nr_str(String {
            data: c"DiagnosticChanged".as_ptr().cast_mut().cast(),
            size: "DiagnosticChanged".len(),
        });
        if !(0..NUM_EVENTS).contains(&diag_ev) {
            return false;
        }
        let commands = &*au_get_autocmds_for_event(diag_ev);
        for i in 0..commands.size {
            let ac = &*commands.items.add(i);
            if ac.pattern.is_null() {
                continue;
            }
            // Fall back to standard C-Object marshaling if ANY non-Lua autocmd is present.
            if !ac.command.is_null() || ac.callback.kind != 3 {
                return false;
            }
        }
        let mut err = Error {
            kind: -1,
            message: ptr::null_mut(),
        };
        let b = helpers::reovim_api_find_buffer_by_handle(
            crate::api::vim::vim_hf::helpers(),
            buf,
            &mut err,
        );
        if err.kind != -1 || b.is_null() {
            if err.kind != -1 {
                helpers::api_clear_error(&mut err);
            }
            return false;
        }
        let _ = apply_autocmds_group_direct(
            diag_ev,
            ptr::null_mut(),
            ptr::null_mut(),
            true,
            AUGROUP_ALL,
            b,
            ptr::null_mut(),
            ptr::null_mut(),
        );
        true
    }
}

fn no_error() -> Error {
    Error {
        kind: -1,
        message: ptr::null_mut(),
    }
}

/// `Ok` when `e` holds no error; otherwise its message (and `e` is cleared).
fn take_error(e: &mut Error) -> Result<(), std::string::String> {
    if e.kind == -1 {
        return Ok(());
    }
    // SAFETY: a set API error owns a NUL-terminated message or null.
    let message = unsafe {
        if e.message.is_null() {
            std::string::String::from("API call failed")
        } else {
            CStr::from_ptr(e.message.cast())
                .to_string_lossy()
                .into_owned()
        }
    };
    // SAFETY: `e` is a live error record.
    unsafe { helpers::api_clear_error(e) };
    Err(message)
}

/// Channel id of internal (Lua/Rust) API calls.
const LUA_INTERNAL_CALL: u64 = (1 << 63) + 1;

/// Options of [`create_autocmd`]; the `nvim_create_autocmd` keys other than
/// `callback`/`command`.
#[derive(Default)]
pub struct AutocmdOptions<'a> {
    /// Augroup name (`Str`) or id (`Int`); `None` is the default group.
    pub group: Option<crate::script::Object>,
    pub pattern: &'a [&'a str],
    pub buffer: Option<i32>,
    pub desc: Option<&'a str>,
    pub once: bool,
    pub nested: bool,
}

/// Safe `nvim_create_autocmd(events, {callback = f, ..})` for Rust callers: the same
/// validation, error messages and callback table as the API. The autocmd takes over
/// `callback` (any engine; `ScriptFn::native(r)` for a Rust closure). Returns the id.
#[allow(dead_code)] // consumers: runtime_rs/{lsp,treesitter} (E, F)
pub fn create_autocmd(
    events: &[&str],
    opts: AutocmdOptions<'_>,
    callback: crate::script::ScriptFn,
) -> Result<i64, std::string::String> {
    use crate::script::Object as ScriptObject;
    let mut arena = crate::script::api_object::ApiArena::new();
    let ev = arena.object(&ScriptObject::Array(
        events
            .iter()
            .map(|e| ScriptObject::Str((*e).to_owned()))
            .collect(),
    ));
    let (engine, id) = callback.into_raw();
    let nil = || Object {
        kind: 0,
        data: ApiData { integer: 0 },
    };
    let empty = String {
        data: ptr::null_mut(),
        size: 0,
    };
    let mut o = CreateOptions {
        present: CREATE_BITS[2],
        buffer: 0,
        buf: 0,
        callback: crate::script::api_object::script_ref_object(engine, id),
        command: empty,
        desc: empty,
        group: nil(),
        nested: opts.nested,
        once: opts.once,
        pattern: nil(),
    };
    if let Some(buffer) = opts.buffer {
        o.present |= CREATE_BITS[0];
        o.buffer = buffer;
    }
    if let Some(desc) = opts.desc {
        o.present |= CREATE_BITS[4];
        let obj = arena.object(&ScriptObject::Str(desc.to_owned()));
        // SAFETY: `obj` is a string object.
        o.desc = unsafe { obj.data.string };
    }
    if let Some(group) = &opts.group {
        o.present |= CREATE_BITS[5];
        o.group = arena.object(group);
    }
    if opts.nested {
        o.present |= CREATE_BITS[6];
    }
    if opts.once {
        o.present |= CREATE_BITS[7];
    }
    if !opts.pattern.is_empty() {
        o.present |= CREATE_BITS[8];
        o.pattern = arena.object(&ScriptObject::Array(
            opts.pattern
                .iter()
                .map(|p| ScriptObject::Str((*p).to_owned()))
                .collect(),
        ));
    }
    let mut e = no_error();
    // SAFETY: every object lives in `arena` for the call. `create` takes over the
    // callback ref by clearing `o.callback`; if it bailed out before that, the ref is
    // still ours and is released here.
    unsafe {
        let id = create(LUA_INTERNAL_CALL, ev, &mut o, arena.as_mut_ptr(), &mut e);
        if let Some((engine, id)) = crate::script::api_object::script_ref_parts(&o.callback)
            && !(engine == crate::script::ScriptEngine::Lua && id == LUA_NOREF)
        {
            crate::script::free_ref(engine, id);
        }
        take_error(&mut e).map(|()| id)
    }
}

/// Safe `nvim_create_augroup(name, {clear = clear})`.
#[allow(dead_code)]
pub fn create_augroup(name: &str, clear: bool) -> Result<i64, std::string::String> {
    let mut arena = crate::script::api_object::ApiArena::new();
    let name = arena.object(&crate::script::Object::Str(name.to_owned()));
    let o = GroupOptions {
        present: GROUP_CLEAR,
        clear,
    };
    let mut e = no_error();
    // SAFETY: `name` is a NUL-terminated string in `arena`, alive for the call.
    let id = unsafe { group_create(LUA_INTERNAL_CALL, name.data.string, &o, &mut e) };
    take_error(&mut e).map(|()| id)
}

/// Safe `nvim_del_augroup_by_id(id)`.
#[allow(dead_code)]
pub(crate) fn del_augroup_by_id(id: i64) -> Result<(), std::string::String> {
    let mut e = no_error();
    // SAFETY: as `del_autocmd`.
    unsafe { group_del_id(id, &mut e) };
    take_error(&mut e)
}

/// Safe `nvim_del_augroup_by_name(name)`.
#[allow(dead_code)]
pub(crate) fn del_augroup_by_name(name: &str) -> Result<(), std::string::String> {
    let mut arena = crate::script::api_object::ApiArena::new();
    let name = arena.object(&crate::script::Object::Str(name.to_owned()));
    let mut e = no_error();
    // SAFETY: `name` is a NUL-terminated string in `arena`, alive for the call.
    unsafe { group_del_name(name.data.string, &mut e) };
    take_error(&mut e)
}
