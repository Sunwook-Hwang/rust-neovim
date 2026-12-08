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
    ptr,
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
fn expect(e: &mut Error, key: &CStr, want: &CStr, kind: i32) {
    // SAFETY: `key`/`want` are valid `&CStr`s, and `typename` returns a static C string.
    unsafe {
        helpers::expected(
            e,
            key.as_ptr().cast(),
            want.as_ptr().cast(),
            helpers::typename(kind),
        )
    }
}

use super::helpers::{invalid_str as invalid, set_exception as fail};

fn conflict(e: &mut Error, a: &CStr, b: &CStr) {
    helpers::set_conflict(e, a, b);
}

fn required(e: &mut Error, key: &CStr) {
    helpers::set_required(e, key);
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

use super::helpers::reovim_api_cstr_as_string as borrowed;

/// Pure Safe Rust formatter for `<buffer=N>` autocmd patterns.
fn format_buflocal_pattern(id: i32, out: &mut [u8; 25]) -> usize {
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
    let digits = &number[begin..];
    out[..8].copy_from_slice(b"<buffer=");
    out[8..8 + digits.len()].copy_from_slice(digits);
    out[8 + digits.len()] = b'>';
    9 + digits.len()
}

unsafe fn array_slice<'a>(arr: Array) -> &'a [Object] {
    if arr.items.is_null() || arr.size == 0 {
        &[]
    } else {
        // SAFETY: Caller guarantees `arr.items` points to `arr.size` initialized `Object`s.
        unsafe { core::slice::from_raw_parts(arr.items, arr.size) }
    }
}

fn commands_slice(cmds: &Commands) -> &[Command] {
    if cmds.items.is_null() || cmds.size == 0 {
        &[]
    } else {
        // SAFETY: `cmds` is a valid `Commands` buffer returned by `aucmd_get` for `cmds.size` entries.
        unsafe { core::slice::from_raw_parts(cmds.items, cmds.size) }
    }
}

fn put(d: &mut Dict, k: &CStr, v: Object) {
    assert!(!d.items.is_null() && d.size < d.capacity);
    // SAFETY: `d.items` is non-null and `d.size < d.capacity` is checked above.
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

fn array_from(a: Option<&mut Arena>, values: &[Object]) -> Array {
    let a: *mut Arena = a.map_or(ptr::null_mut(), core::ptr::from_mut);
    // SAFETY: `a` is a valid arena pointer (or null for heap allocation) on the main thread.
    unsafe {
        let mut out = helpers::arena_array(a, values.len());
        if !values.is_empty() {
            ptr::copy_nonoverlapping(values.as_ptr(), out.items, values.len());
        }
        out.size = values.len();
        out
    }
}

fn unpack(
    v: Object,
    k: &CStr,
    required_value: bool,
    a: Option<&mut Arena>,
    e: &mut Error,
) -> Array {
    // SAFETY: `v` is a valid API `Object`, `a` is an optional live `Arena`, and `e` is a live `Error`.
    unsafe {
        match v.kind {
            4 => array_from(a, &[v]),
            5 => {
                if helpers::check_strings(v.data.array, k.to_bytes(), true, e) {
                    v.data.array
                } else {
                    helpers::empty_array()
                }
            }
            _ => {
                if required_value || v.kind != 0 {
                    expect(e, k, c"Array or String", v.kind);
                }
                helpers::empty_array()
            }
        }
    }
}

fn group(v: Object, e: &mut Error) -> i32 {
    // SAFETY: Main-thread augroup lookup with valid API `Object` `v` and live `Error` `e`.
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

fn event(v: Object, e: &mut Error) -> i32 {
    // SAFETY: Main-thread event lookup with valid API string `Object` `v` and live `Error` `e`.
    unsafe {
        let id = event_name2nr_str(v.data.string);
        if id >= NUM_EVENTS {
            invalid(e, c"event", v.data.string.data, 0);
        }
        id
    }
}

fn local_pattern(a: Option<&mut Arena>, buf: i32, e: &mut Error) -> Object {
    let a: *mut Arena = a.map_or(ptr::null_mut(), core::ptr::from_mut);
    // SAFETY: `a` is a valid arena pointer (or null) and `e` is a live `Error` on the main thread.
    unsafe {
        let b = helpers::reovim_api_find_buffer_by_handle(buf, e);
        if e.kind != -1 {
            return helpers::nil();
        }
        let id = ptr::read(
            b.cast::<u8>()
                .add(crate::api::helpers::BUFFER_HANDLE)
                .cast::<i32>(),
        );
        let mut text = [0u8; 25];
        let size = format_buflocal_pattern(id, &mut text);
        obj_string(helpers::arena_string(
            a,
            String {
                data: text.as_mut_ptr(),
                size,
            },
        ))
    }
}

fn patterns(
    pattern: Object,
    has_buf: bool,
    buf: i32,
    fallback: Option<&CStr>,
    a: Option<&mut Arena>,
    e: &mut Error,
) -> Array {
    let a: *mut Arena = a.map_or(ptr::null_mut(), core::ptr::from_mut);
    // SAFETY: `pattern` is a valid API `Object`, `a` is an optional live `Arena`, and `e` is a live `Error`.
    unsafe {
        let mut inline_output = [helpers::nil(); 4];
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
                if !helpers::check_strings(pattern.data.array, b"pattern", true, e) {
                    return helpers::empty_array();
                }
                pattern.data.array
            } else {
                expect(e, c"pattern", c"String or Table", pattern.kind);
                return helpers::empty_array();
            };
            for item in array_slice(input) {
                let mut pat = item.data.string.data.cast_const();
                let mut len = aucmd_span_pattern(pat, &mut pat);
                while len > 0 {
                    push_output(obj_string(helpers::arena_string(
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
            let value = local_pattern(a.as_mut(), buf, e);
            if e.kind != -1 {
                return helpers::empty_array();
            }
            push_output(value);
        }
        if output_count == 0
            && let Some(fb) = fallback
        {
            return array_from(a.as_mut(), &[obj_string(borrowed(fb.as_ptr().cast()))]);
        }
        let output = if output_count <= inline_output.len() {
            &inline_output[..output_count]
        } else {
            overflow_output.as_slice()
        };
        array_from(a.as_mut(), output)
    }
}

unsafe fn clear_one(event: i32, pat: *const u8, group: i32, e: &mut Error) -> bool {
    // SAFETY: Caller passes a valid NUL-terminated `pat` and live `Error` `e` on the main thread.
    unsafe {
        if do_autocmd_event(event, pat, false, 0, c"".as_ptr().cast(), true, group) == 0 {
            fail(e, b"Failed to clear autocmd");
            false
        } else {
            true
        }
    }
}

fn del(id: i64, e: &mut Error) {
    // SAFETY: `e` is a live `Error` and autocmd tables are initialized on the main editor thread.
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

fn group_del_name(name: String, e: &mut Error) {
    // SAFETY: Main-thread augroup deletion with valid `ApiString` `name` and live `Error` `e`.
    unsafe {
        let mut saved = helpers::TryState::default();
        helpers::try_enter(&mut saved);
        augroup_del(name.data, false);
        helpers::try_leave(&saved, e);
    }
}

fn group_del_id(id: i64, e: &mut Error) {
    // SAFETY: `e` is a live `Error` and augroup tables are initialized on the main editor thread.
    unsafe {
        let mut saved = helpers::TryState::default();
        helpers::try_enter(&mut saved);
        let name = if id == 0 {
            ptr::null_mut()
        } else {
            augroup_name(id as i32)
        };
        augroup_del(name, false);
        helpers::try_leave(&saved, e);
    }
}

fn group_create(channel: u64, name: String, o: &GroupOptions, e: &mut Error) -> i64 {
    // SAFETY: Main-thread augroup creation with valid `ApiString` `name` and live `Error` `e`.
    unsafe {
        let clear = o.present & GROUP_CLEAR == 0 || o.clear;
        let old = helpers::sctx(channel);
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
fn create(
    channel: u64,
    ev: Object,
    o: &mut CreateOptions,
    a: Option<&mut Arena>,
    e: &mut Error,
) -> i64 {
    let a: *mut Arena = a.map_or(ptr::null_mut(), core::ptr::from_mut);
    // SAFETY: `ev`/`o` are valid API objects, `a` is an optional live `Arena`, and `e` is a live `Error`.
    unsafe {
        let mut id = -1;
        let mut command = ptr::null_mut();
        let mut callback = Callback {
            data: CallbackPayload {
                pointer: ptr::null_mut(),
            },
            kind: 0,
        };
        'create: {
            let events = unpack(ev, c"event", true, a.as_mut(), e);
            if e.kind != -1 {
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
                        if !executor::reovim_lua_ref_is_function(reference) {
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
                        callback.data.pointer = helpers::string_cstr(o.callback.data.string).cast();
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
                command = helpers::string_cstr(o.command);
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
            let pats = patterns(o.pattern, has_buf, buf, Some(c"*"), a.as_mut(), e);
            if e.kind != -1 {
                break 'create;
            }
            let desc = if has(4) { o.desc.data } else { ptr::null_mut() };
            let event_items = array_slice(events);
            if event_items.is_empty() {
                required(e, c"event");
                break 'create;
            }
            let pat_items = array_slice(pats);
            id = NEXT_AUTOCMD_ID.fetch_add(1, core::sync::atomic::Ordering::Relaxed);
            for &ev_obj in event_items {
                let event = event(ev_obj, e);
                if e.kind != -1 {
                    break 'create;
                }
                for pat_obj in pat_items {
                    let pat = pat_obj.data.string;
                    let old = helpers::sctx(channel);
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
            crate::allocation::reovim_xfree(command.cast());
        } else {
            expression::reovim_callback_free(&mut callback);
        }
        id
    }
}

fn clear(o: &ClearOptions, a: Option<&mut Arena>, e: &mut Error) {
    let a: *mut Arena = a.map_or(ptr::null_mut(), core::ptr::from_mut);
    // SAFETY: `o` is a valid API struct, `a` is an optional live `Arena`, and `e` is a live `Error`.
    unsafe {
        let events = unpack(o.event, c"event", false, a.as_mut(), e);
        if e.kind != -1 {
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
        let pats = patterns(o.pattern, has_buf, buf, Some(c""), a.as_mut(), e);
        if e.kind != -1 {
            return;
        }
        let event_items = array_slice(events);
        let pat_items = array_slice(pats);
        if event_items.is_empty() {
            for event in 0..NUM_EVENTS {
                for pat_obj in pat_items {
                    if !clear_one(event, pat_obj.data.string.data, group, e) {
                        return;
                    }
                }
            }
        } else {
            for &ev_obj in event_items {
                let event = event(ev_obj, e);
                if e.kind != -1 {
                    return;
                }
                for pat_obj in pat_items {
                    if !clear_one(event, pat_obj.data.string.data, group, e) {
                        return;
                    }
                }
            }
        }
    }
}

fn execute(ev: Object, o: &mut ExecOptions, a: Option<&mut Arena>, e: &mut Error) {
    let a: *mut Arena = a.map_or(ptr::null_mut(), core::ptr::from_mut);
    // SAFETY: `ev`/`o` are valid API objects, `a` is an optional live `Arena`, and `e` is a live `Error`.
    unsafe {
        let events = unpack(ev, c"event", true, a.as_mut(), e);
        if e.kind != -1 {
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
            b = helpers::reovim_api_find_buffer_by_handle(buf, e);
            if e.kind != -1 {
                return;
            }
        }
        let pats = patterns(o.pattern, has_buf, buf, Some(c""), a.as_mut(), e);
        if e.kind != -1 {
            return;
        }
        let data = if has(5) {
            ptr::addr_of_mut!(o.data)
        } else {
            ptr::null_mut()
        };
        let modeline = !has(3) || o.modeline;
        let mut did = false;
        let pat_items = array_slice(pats);
        for &ev_obj in array_slice(events) {
            let event = event(ev_obj, e);
            if e.kind != -1 {
                return;
            }
            for pat_obj in pat_items {
                let fname = if has_buf {
                    ptr::null_mut()
                } else {
                    pat_obj.data.string.data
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
            crate::value::window::reovim_do_modelines(0);
        }
    }
}

fn get(o: &GetOptions, a: Option<&mut Arena>, e: &mut Error) -> Array {
    let a: *mut Arena = a.map_or(ptr::null_mut(), core::ptr::from_mut);
    // SAFETY: `o` is a valid API options struct, `a` is an optional live `Arena`, and `e` is a live `Error`.
    unsafe {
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
                        if e.kind != -1 {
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
                        for &value in array_slice(o.event.data.array) {
                            if value.kind != 4 {
                                expect(e, c"event item", c"String", value.kind);
                                break 'query;
                            }
                            let nr = event(value, e);
                            if e.kind != -1 {
                                break 'query;
                            }
                            event_set[nr as usize] = true;
                        }
                    }
                    _ => {
                        helpers::expected(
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
            let mut filters = [ptr::null::<u8>(); 256];
            let mut count = 0usize;
            if has(2) {
                match o.pattern.kind {
                    4 => {
                        filters[0] = o.pattern.data.string.data;
                        count = 1;
                    }
                    5 => {
                        let input = o.pattern.data.array;
                        if input.size > 256 {
                            helpers::set_error(e, 1, b"Too many patterns (maximum of 256)");
                            break 'query;
                        }
                        for &value in array_slice(input) {
                            if value.kind != 4 {
                                expect(e, c"pattern", c"String", value.kind);
                                break 'query;
                            }
                            filters[count] = value.data.string.data;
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
                let value = local_pattern(a.as_mut(), buf.data.integer as i32, e);
                if e.kind != -1 {
                    break 'query;
                }
                filters[count] = value.data.string.data;
                count += 1;
            } else if buf.kind == 5 {
                let input = buf.data.array;
                if input.size > 256 {
                    helpers::set_error(e, 1, b"Too many buffers (maximum of 256)");
                    break 'query;
                }
                for &value in array_slice(input) {
                    if !matches!(value.kind, 2 | 8) {
                        expect(e, c"buffer", c"Integer", value.kind);
                        break 'query;
                    }
                    let pat = local_pattern(a.as_mut(), value.data.integer as i32, e);
                    if e.kind != -1 {
                        break 'query;
                    }
                    filters[count] = pat.data.string.data;
                    count += 1;
                }
            } else if has_buf {
                expect(e, c"buffer", c"Integer or Array", buf.kind);
                break 'query;
            }
            let active_filters = &mut filters[..count];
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
                    *filter = helpers::arena_string(a, borrowed(local.as_ptr())).data;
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
                for ac in commands_slice(commands) {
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
                        let ap_pat = CStr::from_ptr(ap.pattern.cast()).to_bytes();
                        let matched = active_filters
                            .iter()
                            .any(|&pat| ap_pat == CStr::from_ptr(pat.cast()).to_bytes());
                        if !matched {
                            continue;
                        }
                    }
                    let mut info = helpers::arena_dict(a, 12);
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
                                if executor::reovim_lua_ref_is_function(ac.callback.data.lua_ref) {
                                    put(
                                        &mut info,
                                        c"callback",
                                        Object {
                                            kind: 7,
                                            data: ApiData {
                                                lua_ref: executor::reovim_lua_copy_ref(
                                                    ac.callback.data.lua_ref,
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
        array_from(a.as_mut(), &output)
    }
}
// `api/autocmd.c` is not compiled under REOVIM_RUST_CORE: its Host table, autocmd id counter
// and API entry points live here.
static NEXT_AUTOCMD_ID: core::sync::atomic::AtomicI64 = core::sync::atomic::AtomicI64::new(1);
use crate::autocmd::retired::{
    apply_autocmds_group, au_get_autocmds_for_event, aucmd_del_for_event_and_group,
    aucmd_span_pattern, augroup_add, augroup_del, augroup_exists, augroup_find, augroup_name,
    aupat_get_buflocal_nr, aupat_is_buflocal, aupat_normalize_buflocal_pat, autocmd_delete_id,
    autocmd_register, do_autocmd_event, event_name2nr_str, event_nr2name,
};
use apply_autocmds_group as apply_autocmds_group_direct;
macro_rules! entry{($symbol:literal,$name:ident,($($arg:ident:$ty:ty),*)->$result:ty,$body:expr)=>{
 /// # Safety
 /// Retains Neovim's `api/autocmd.c` C entry point contract.
 pub unsafe extern "C-unwind" fn $name($($arg:$ty),*)->$result{
  // SAFETY: C API caller satisfies Neovim's `api/autocmd.c` entry-point contract.
  unsafe{$body}
 }
};}
macro_rules! entry_export{($symbol:literal,$name:ident,($($arg:ident:$ty:ty),*)->$result:ty,$body:expr)=>{
 /// # Safety
 /// Retains Neovim's `api/autocmd.c` C entry point contract.
 #[unsafe(export_name=$symbol)]pub unsafe extern "C-unwind" fn $name($($arg:$ty),*)->$result{
  // SAFETY: C API caller satisfies Neovim's `api/autocmd.c` entry-point contract.
  unsafe{$body}
 }
};}
entry_export!("nvim_get_autocmds",entry_nvim_get_autocmds,(o:*const GetOptions,a:*mut Arena,e:*mut Error)->Array,get(&*o,a.as_mut(),&mut *e));
entry_export!("nvim_create_autocmd",entry_nvim_create_autocmd,(channel:u64,ev:Object,o:*mut CreateOptions,a:*mut Arena,e:*mut Error)->i64,create(channel,ev,&mut *o,a.as_mut(),&mut *e));
entry!("nvim_del_autocmd",entry_nvim_del_autocmd,(id:i64,e:*mut Error)->(),del(id,&mut *e));
entry!("nvim_clear_autocmds",entry_nvim_clear_autocmds,(o:*const ClearOptions,a:*mut Arena,e:*mut Error)->(),clear(&*o,a.as_mut(),&mut *e));
entry!("nvim_create_augroup",entry_nvim_create_augroup,(channel:u64,name:String,o:*const GroupOptions,e:*mut Error)->i64,group_create(channel,name,&*o,&mut *e));
entry!("nvim_del_augroup_by_id",entry_nvim_del_augroup_by_id,(id:i64,e:*mut Error)->(),group_del_id(id,&mut *e));
entry!("nvim_del_augroup_by_name",entry_nvim_del_augroup_by_name,(name:String,e:*mut Error)->(),group_del_name(name,&mut *e));
entry!("nvim_exec_autocmds",entry_nvim_exec_autocmds,(ev:Object,o:*mut ExecOptions,a:*mut Arena,e:*mut Error)->(),execute(ev,&mut *o,a.as_mut(),&mut *e));

/// Dispatches `DiagnosticChanged` for `buf` with `modeline = false` and `data = NULL` ONLY when
/// every registered `DiagnosticChanged` autocmd is a pure Lua callback (`command == NULL` and
/// `callback.kind == 3`).
///
/// Returns `false` if any non-Lua autocmd (Vimscript command/funcref or native callback) is
/// registered on `DiagnosticChanged`, or if `buf` is invalid, so the caller can fall back to
/// `nvim_exec_autocmds` with full C `Object` `data` marshaling.
///
/// Must be called on the main editor thread with live Neovim state.
pub fn exec_diagnostic_changed_lua_only(buf: i32) -> bool {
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
        for ac in commands_slice(commands) {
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
        let b = helpers::reovim_api_find_buffer_by_handle(buf, &mut err);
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
    // SAFETY: Every object lives in `arena` for the call; `create` takes over `o.callback` or we release any remaining ref here.
    unsafe {
        let id = create(
            LUA_INTERNAL_CALL,
            ev,
            &mut o,
            arena.as_mut_ptr().as_mut(),
            &mut e,
        );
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
    group_del_id(id, &mut e);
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

#[cfg(test)]
mod autocmd_safe_tests {
    use super::format_buflocal_pattern;

    #[test]
    fn format_buflocal_pattern_formats_zero_positive_and_negative_ids() {
        let mut buf = [0u8; 25];
        for (id, expected) in [
            (0, b"<buffer=0>".as_slice()),
            (1, b"<buffer=1>"),
            (42, b"<buffer=42>"),
            (i32::MAX, b"<buffer=2147483647>"),
            (-1, b"<buffer=-1>"),
            (i32::MIN, b"<buffer=-2147483648>"),
        ] {
            let n = format_buflocal_pattern(id, &mut buf);
            assert_eq!(&buf[..n], expected);
        }
    }
}
