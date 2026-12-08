//! Autocommand API controllers retain the separate editor autocmd service owner.
#![allow(clippy::too_many_arguments)]
use super::{
    helpers,
    keydict_masks::{clear_autocmds, create_augroup, create_autocmd, exec_autocmds, get_autocmds},
};
use crate::{
    allocation::Arena,
    decoration::{
        ApiArray as Array, ApiData, ApiDict as Dict, ApiError as Error, ApiObject as Object,
        ApiPair as Pair, ApiString as String,
    },
    upcalls as executor,
    value::{Callback, CallbackPayload, expression},
};
use core::{ffi::CStr, ptr};
#[repr(C)]
pub struct ClearOptions {
    pub present: u64,
    pub buffer: i32,
    pub buf: i32,
    pub event: Object,
    pub group: Object,
    pub pattern: Object,
}
impl ClearOptions {
    fn has(&self, mask: u64) -> bool {
        self.present & mask != 0
    }
    fn resolve_buffer(&self, e: &mut Error) -> Option<Option<i32>> {
        resolve_buf_or_pattern(
            self.has(clear_autocmds::BIT_BUF),
            self.buf,
            self.has(clear_autocmds::BIT_BUFFER),
            self.buffer,
            self.has(clear_autocmds::BIT_PATTERN),
            e,
        )
    }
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
impl CreateOptions {
    fn has(&self, mask: u64) -> bool {
        self.present & mask != 0
    }
    fn resolve_buffer(&self, e: &mut Error) -> Option<Option<i32>> {
        resolve_buf_or_pattern(
            self.has(create_autocmd::BIT_BUF),
            self.buf,
            self.has(create_autocmd::BIT_BUFFER),
            self.buffer,
            self.has(create_autocmd::BIT_PATTERN),
            e,
        )
    }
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
impl ExecOptions {
    fn has(&self, mask: u64) -> bool {
        self.present & mask != 0
    }
    fn resolve_buffer(&self, e: &mut Error) -> Option<Option<i32>> {
        resolve_buf_or_pattern(
            self.has(exec_autocmds::BIT_BUF),
            self.buf,
            self.has(exec_autocmds::BIT_BUFFER),
            self.buffer,
            self.has(exec_autocmds::BIT_PATTERN),
            e,
        )
    }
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
impl GetOptions {
    fn has(&self, mask: u64) -> bool {
        self.present & mask != 0
    }
    fn resolve_buffer(&self, e: &mut Error) -> Option<Option<Object>> {
        resolve_buf_or_pattern(
            self.has(get_autocmds::BIT_BUF),
            self.buf,
            self.has(get_autocmds::BIT_BUFFER),
            self.buffer,
            self.has(get_autocmds::BIT_PATTERN),
            e,
        )
    }
}
#[repr(C)]
pub struct GroupOptions {
    pub present: u64,
    pub clear: bool,
}
impl GroupOptions {
    fn should_clear(&self) -> bool {
        self.present & create_augroup::BIT_CLEAR == 0 || self.clear
    }
}
pub use crate::value::abi_types::{Command, Commands, Pattern};
const NUM_EVENTS: i32 = 145;
const NUM_EVENTS_USIZE: usize = NUM_EVENTS as usize;
const AUGROUP_DEFAULT: i32 = -1;
const AUGROUP_ERROR: i32 = -2;
const AUGROUP_ALL: i32 = -3;
const LUA_NOREF: i32 = -2;
fn has_error(e: &Error) -> bool {
    e.kind != -1
}
fn check_buf_or_pattern<T: Copy>(
    has_buf: bool,
    buf_val: T,
    has_buffer: bool,
    buffer_val: T,
    has_pattern: bool,
) -> Result<Option<T>, (&'static CStr, &'static CStr)> {
    if has_buffer && has_buf {
        return Err((c"buf", c"buffer"));
    }
    let selected = if has_buf {
        Some(buf_val)
    } else if has_buffer {
        Some(buffer_val)
    } else {
        None
    };
    if has_pattern && selected.is_some() {
        return Err((c"pattern", c"buf"));
    }
    Ok(selected)
}
fn resolve_buf_or_pattern<T: Copy>(
    has_buf: bool,
    buf_val: T,
    has_buffer: bool,
    buffer_val: T,
    has_pattern: bool,
    e: &mut Error,
) -> Option<Option<T>> {
    match check_buf_or_pattern(has_buf, buf_val, has_buffer, buffer_val, has_pattern) {
        Ok(selected) => Some(selected),
        Err((a, b)) => {
            conflict(e, a, b);
            None
        }
    }
}
fn expect(e: &mut Error, key: &CStr, want: &CStr, kind: i32) {
    let actual = helpers::ApiObjectKind::from_raw(kind)
        .unwrap_or_else(|| std::process::abort())
        .type_name()
        .to_bytes();
    helpers::expect_cstr_bytes(e, key, want.to_bytes(), Some(actual));
}

use super::helpers::set_exception as fail;

fn conflict(e: &mut Error, a: &CStr, b: &CStr) {
    helpers::set_conflict(e, a, b);
}

fn required(e: &mut Error, key: &CStr) {
    helpers::set_required(e, key);
}

fn obj_nil() -> Object {
    Object {
        kind: 0,
        data: ApiData { integer: 0 },
    }
}

fn empty_callback() -> Callback {
    Callback {
        data: CallbackPayload {
            pointer: ptr::null_mut(),
        },
        kind: 0,
    }
}

fn cstr_vec(bytes: &[u8]) -> Vec<u8> {
    let mut out = Vec::with_capacity(bytes.len() + 1);
    out.extend_from_slice(bytes);
    out.push(0);
    out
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

const fn cstr_to_api_string(s: &CStr) -> String {
    String {
        data: s.as_ptr().cast_mut().cast(),
        size: s.to_bytes().len(),
    }
}

/// Decoded Neovim API `Object` value extracted at the ABI boundary.
#[derive(Clone, Copy)]
enum ApiValue<'a> {
    Nil,
    Boolean(bool),
    Integer(i64),
    Float(f64),
    String(String, &'a [u8]),
    Array(Array, &'a [Object]),
    Dict(Dict),
    LuaRef(i32),
    Buffer(i64),
    Window(i64),
    Tabpage(i64),
    ScriptRef(Option<(crate::script::ScriptEngine, i32)>),
}

impl<'a> ApiValue<'a> {
    fn decode(o: Object) -> Option<Self> {
        // SAFETY: `o.kind` selects the active initialized field of `o.data`; string/array
        // payloads are valid for `size` elements whenever `size > 0` and the pointer is non-null.
        unsafe {
            Some(match o.kind {
                0 => Self::Nil,
                1 => Self::Boolean(o.data.boolean),
                2 => Self::Integer(o.data.integer),
                3 => Self::Float(o.data.floating),
                4 => {
                    let s = o.data.string;
                    let bytes = if s.size == 0 || s.data.is_null() {
                        &[]
                    } else {
                        core::slice::from_raw_parts(s.data, s.size)
                    };
                    Self::String(s, bytes)
                }
                5 => {
                    let arr = o.data.array;
                    let items = if arr.size == 0 || arr.items.is_null() {
                        &[]
                    } else {
                        core::slice::from_raw_parts(arr.items, arr.size)
                    };
                    Self::Array(arr, items)
                }
                6 => Self::Dict(o.data.dict),
                7 => Self::LuaRef(o.data.lua_ref),
                8 => Self::Buffer(o.data.integer),
                9 => Self::Window(o.data.integer),
                10 => Self::Tabpage(o.data.integer),
                crate::script::api_object::SCRIPT_REF => {
                    Self::ScriptRef(crate::script::api_object::script_ref_parts(&o))
                }
                _ => return None,
            })
        }
    }
}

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

/// Pure Safe Rust resolver for `<buffer>`, `<buffer=abuf>`, and `<buffer=N>` pattern targets.
fn resolve_buflocal_nr(pat: &[u8], curbuf_nr: i32, autocmd_nr: i32) -> i32 {
    debug_assert!(reovim_base::text::is_buflocal_pattern(pat));
    let raw = if pat.len() == 8 {
        curbuf_nr
    } else if pat.len() > 9 && pat[7] == b'=' {
        if pat.eq_ignore_ascii_case(b"<buffer=abuf>") {
            autocmd_nr
        } else {
            let digits = &pat[8..pat.len() - 1];
            if digits.iter().all(u8::is_ascii_digit) {
                core::str::from_utf8(digits)
                    .ok()
                    .and_then(|s| s.parse::<i32>().ok())
                    .unwrap_or(0)
            } else {
                0
            }
        }
    } else {
        0
    };
    if raw == 0 { curbuf_nr } else { raw }
}

/// Safe Rust autocmd pattern filter for `nvim_get_autocmds`, avoiding arena allocation.
#[derive(Clone, Copy)]
enum PatternFilter<'a> {
    Borrowed(&'a [u8]),
    Inline { buf: [u8; 25], len: usize },
}

impl<'a> PatternFilter<'a> {
    fn from_pattern_bytes(bytes: &'a [u8]) -> Self {
        let trimmed = helpers::truncate_at_nul(bytes);
        if reovim_base::text::is_buflocal_pattern(trimmed) {
            let nr = resolve_buflocal_nr(
                trimmed,
                crate::value::window::host::curbuf_live().map_or(0, |b| b.number()),
                reovim_base::editor_globals::autocmd_bufnr(),
            );
            Self::from_buf_nr(nr)
        } else {
            Self::Borrowed(trimmed)
        }
    }

    fn from_buf_nr(nr: i32) -> Self {
        let mut buf = [0u8; 25];
        let len = format_buflocal_pattern(nr, &mut buf);
        Self::Inline { buf, len }
    }

    fn as_bytes(&self) -> &[u8] {
        match self {
            Self::Borrowed(bytes) => bytes,
            Self::Inline { buf, len } => &buf[..*len],
        }
    }
}

/// Pure Safe Rust iterator over comma-separated autocmd patterns (respecting `{...}` and `\,`).
struct AutocmdPatternIter<'a>(&'a [u8]);

impl<'a> Iterator for AutocmdPatternIter<'a> {
    type Item = &'a [u8];

    fn next(&mut self) -> Option<Self::Item> {
        let (offset, len) = reovim_base::text::autocmd_pattern_span_bytes(self.0);
        if len == 0 {
            self.0 = &[];
            return None;
        }
        let pat = &self.0[offset..offset + len];
        self.0 = &self.0[offset + len..];
        Some(pat)
    }
}

fn split_autocmd_patterns(bytes: &[u8]) -> AutocmdPatternIter<'_> {
    AutocmdPatternIter(helpers::truncate_at_nul(bytes))
}

fn autocmds_for_event(ev: i32) -> &'static [Command] {
    // SAFETY: `au_get_autocmds_for_event` returns a valid `Commands` descriptor for `ev` on the main thread.
    unsafe {
        let cmds = au_get_autocmds_for_event(ev);
        let cmds = &*cmds;
        if cmds.items.is_null() || cmds.size == 0 {
            &[]
        } else {
            core::slice::from_raw_parts(cmds.items, cmds.size)
        }
    }
}

fn put(d: &mut Dict, k: &'static CStr, v: Object) {
    assert!(!d.items.is_null() && d.size < d.capacity);
    // SAFETY: `d.items` is non-null and `d.size < d.capacity` is checked above.
    unsafe {
        d.items.add(d.size).write(Pair {
            key: cstr_to_api_string(k),
            value: v,
        });
        d.size += 1
    }
}

fn array_from(a: *mut Arena, values: &[Object]) -> Array {
    // SAFETY: `a` is a valid arena pointer (or null for heap allocation) on the main thread.
    unsafe { helpers::arena_array_from_slice(a, values) }
}

fn arena_copy_bytes(a: *mut Arena, bytes: &[u8]) -> String {
    // SAFETY: `a` is a valid arena pointer (or null) and `bytes` is readable for `bytes.len()` bytes.
    unsafe {
        helpers::arena_string(
            a,
            String {
                data: bytes.as_ptr().cast_mut(),
                size: bytes.len(),
            },
        )
    }
}

fn unpack<'a>(
    v: Object,
    k: &CStr,
    required_value: bool,
    e: &mut Error,
) -> Vec<(String, &'a [u8])> {
    match ApiValue::decode(v) {
        Some(ApiValue::String(s, bytes)) => vec![(s, bytes)],
        Some(ApiValue::Array(arr, items)) => {
            if !helpers::check_strings(arr, k.to_bytes(), true, e) {
                return Vec::new();
            }
            items
                .iter()
                .filter_map(|&item| match ApiValue::decode(item) {
                    Some(ApiValue::String(s, bytes)) => Some((s, bytes)),
                    _ => None,
                })
                .collect()
        }
        _ => {
            if required_value || v.kind != 0 {
                expect(e, k, c"Array or String", v.kind);
            }
            Vec::new()
        }
    }
}

fn resolve_group(v: Object, nil_group: i32, reject_negative: bool, e: &mut Error) -> i32 {
    match ApiValue::decode(v) {
        Some(ApiValue::Nil) => nil_group,
        Some(ApiValue::String(s, bytes)) => {
            // SAFETY: Main-thread augroup lookup with valid `ApiString` `s`.
            let id = unsafe { augroup_find(s.data) };
            let invalid_id = if reject_negative {
                id < 0
            } else {
                id == AUGROUP_ERROR
            };
            if invalid_id {
                helpers::invalid_cstr(
                    e,
                    c"group",
                    Some(helpers::truncate_at_nul(bytes)),
                    0,
                    true,
                );
                AUGROUP_ERROR
            } else {
                id
            }
        }
        Some(ApiValue::Integer(n)) => {
            let id = n as i32;
            // SAFETY: Main-thread augroup name lookup and existence check.
            let exists = unsafe {
                let name = if id == 0 {
                    ptr::null_mut()
                } else {
                    augroup_name(id)
                };
                augroup_exists(name)
            };
            if !exists {
                let display_n = if reject_negative { n } else { id as i64 };
                helpers::invalid_cstr(e, c"group", None, display_n, true);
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

fn lookup_event_id(s: String) -> i32 {
    // SAFETY: Main-thread event lookup with valid `ApiString` `s`.
    unsafe { event_name2nr_str(s) }
}

fn event(s: String, bytes: &[u8], e: &mut Error) -> i32 {
    let id = lookup_event_id(s);
    if id >= NUM_EVENTS {
        helpers::invalid_cstr(
            e,
            c"event",
            Some(helpers::truncate_at_nul(bytes)),
            0,
            true,
        );
    }
    id
}

fn local_pattern(a: *mut Arena, buf: i32, e: &mut Error) -> Option<String> {
    let b = helpers::find_buffer_live(buf, e)?;
    let mut text = [0u8; 25];
    let size = format_buflocal_pattern(b.number(), &mut text);
    Some(arena_copy_bytes(a, &text[..size]))
}

fn patterns(
    pattern: Object,
    buf: Option<i32>,
    fallback: Option<&'static CStr>,
    a: *mut Arena,
    e: &mut Error,
) -> Vec<String> {
    let mut output = Vec::new();
    match ApiValue::decode(pattern) {
        Some(ApiValue::String(_, bytes)) => {
            for pat in split_autocmd_patterns(bytes) {
                output.push(arena_copy_bytes(a, pat));
            }
        }
        Some(ApiValue::Array(arr, items)) => {
            if !helpers::check_strings(arr, b"pattern", true, e) {
                return Vec::new();
            }
            for &item in items {
                if let Some(ApiValue::String(_, bytes)) = ApiValue::decode(item) {
                    for pat in split_autocmd_patterns(bytes) {
                        output.push(arena_copy_bytes(a, pat));
                    }
                }
            }
        }
        Some(ApiValue::Nil) => {
            if let Some(buf_nr) = buf {
                let Some(value) = local_pattern(a, buf_nr, e) else {
                    return Vec::new();
                };
                output.push(value);
            }
        }
        _ => {
            expect(e, c"pattern", c"String or Table", pattern.kind);
            return Vec::new();
        }
    }
    if output.is_empty()
        && let Some(fb) = fallback
    {
        output.push(cstr_to_api_string(fb));
    }
    output
}

fn clear_event_pattern(event: i32, pat: String, group: i32, e: &mut Error) -> bool {
    // SAFETY: `pat.data` is NUL-terminated (from `arena_copy_bytes` or static `c""`) and `e` is live.
    let ok = unsafe {
        do_autocmd_event(event, pat.data, false, 0, c"".as_ptr().cast(), true, group) != 0
    };
    if !ok {
        fail(e, b"Failed to clear autocmd");
    }
    ok
}

fn del(id: i64, e: &mut Error) {
    if id <= 0 {
        helpers::set_invalid_num(e, c"autocmd id", id);
        return;
    }
    // SAFETY: Main-thread autocmd deletion by id.
    if unsafe { !autocmd_delete_id(id) } {
        fail(e, b"Failed to delete autocmd");
    }
}

fn group_del_name(name: String, e: &mut Error) {
    let mut saved = helpers::TryState::default();
    helpers::try_enter(&mut saved);
    // SAFETY: Main-thread augroup deletion with valid NUL-terminated `ApiString` `name`.
    unsafe { augroup_del(name.data, false) };
    helpers::try_leave(&saved, e);
}

fn group_del_id(id: i64, e: &mut Error) {
    let mut saved = helpers::TryState::default();
    helpers::try_enter(&mut saved);
    // SAFETY: Main-thread augroup name lookup and deletion.
    unsafe {
        let name = if id == 0 {
            ptr::null_mut()
        } else {
            augroup_name(id as i32)
        };
        augroup_del(name, false);
    }
    helpers::try_leave(&saved, e);
}

fn group_create(channel: u64, name: String, o: &GroupOptions, e: &mut Error) -> i64 {
    let clear = o.should_clear();
    let old = helpers::sctx(channel);
    // SAFETY: Main-thread augroup creation with valid NUL-terminated `ApiString` `name`;
    // restores the prior script context when `augroup_add` succeeds.
    unsafe {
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

fn lua_ref_is_function(reference: i32) -> bool {
    // SAFETY: Main-thread Lua registry check for `reference`.
    unsafe { executor::reovim_lua_ref_is_function(reference) }
}

fn dup_api_cstr(s: String) -> *mut u8 {
    // SAFETY: `s` is a valid `ApiString` whose bytes are readable for `s.size`.
    unsafe { helpers::string_cstr(s) }
}

struct OwnedCreateResources {
    command: Option<Vec<u8>>,
    callback: Callback,
}

impl Drop for OwnedCreateResources {
    fn drop(&mut self) {
        if self.command.is_none() {
            // SAFETY: `self.callback` holds valid callback resources initialized in `create`.
            unsafe { expression::reovim_callback_free(&mut self.callback) };
        }
    }
}

fn create(channel: u64, ev: Object, o: &mut CreateOptions, a: *mut Arena, e: &mut Error) -> i64 {
    let events = unpack(ev, c"event", true, e);
    if has_error(e) {
        return -1;
    }
    let has_callback = o.has(create_autocmd::BIT_CALLBACK);
    let has_command = o.has(create_autocmd::BIT_COMMAND);
    if has_callback && has_command {
        conflict(e, c"callback", c"command");
        return -1;
    }
    let mut res = OwnedCreateResources {
        command: None,
        callback: empty_callback(),
    };
    if has_callback {
        match ApiValue::decode(o.callback) {
            Some(ApiValue::LuaRef(reference)) => {
                if reference == LUA_NOREF {
                    helpers::invalid_cstr(e, c"callback", Some(b"<no value>"), 0, true);
                    return -1;
                }
                if !lua_ref_is_function(reference) {
                    helpers::invalid_cstr(e, c"callback", Some(b"<not a function>"), 0, true);
                    return -1;
                }
                res.callback.kind = 3;
                res.callback.data.lua_ref = reference;
                o.callback = Object {
                    kind: 7,
                    data: ApiData { lua_ref: LUA_NOREF },
                };
            }
            Some(ApiValue::ScriptRef(parts)) => {
                // Native callable: the autocmd takes over the reference,
                // as with a Lua ref.
                let Some((engine, ref_id)) = parts else {
                    helpers::invalid_cstr(e, c"callback", Some(b"<not a function>"), 0, true);
                    return -1;
                };
                res.callback.kind = engine.callback_kind();
                res.callback.data.lua_ref = ref_id;
                o.callback = obj_nil();
            }
            Some(ApiValue::String(s, _)) => {
                res.callback.kind = 1;
                res.callback.data.pointer = dup_api_cstr(s).cast();
            }
            _ => {
                expect(
                    e,
                    c"callback",
                    c"Lua function or Vim function name",
                    o.callback.kind,
                );
                return -1;
            }
        }
    } else if has_command {
        let Some(ApiValue::String(_, bytes)) = ApiValue::decode(obj_string(o.command)) else {
            unreachable!("obj_string always decodes to ApiValue::String");
        };
        res.command = Some(cstr_vec(bytes));
    } else {
        required(e, c"'command' or 'callback'");
        return -1;
    }
    let group = resolve_group(o.group, AUGROUP_DEFAULT, false, e);
    if group == AUGROUP_ERROR {
        return -1;
    }
    let Some(buf_opt) = o.resolve_buffer(e) else {
        return -1;
    };
    let pats = patterns(o.pattern, buf_opt, Some(c"*"), a, e);
    if has_error(e) {
        return -1;
    }
    let desc = if o.has(create_autocmd::BIT_DESC) {
        o.desc.data
    } else {
        ptr::null_mut()
    };
    if events.is_empty() {
        required(e, c"event");
        return -1;
    }
    let command_ptr = res.command.as_ref().map_or(ptr::null(), Vec::as_ptr);
    let id = NEXT_AUTOCMD_ID.fetch_add(1, core::sync::atomic::Ordering::Relaxed);
    'register: for (ev_s, ev_bytes) in events {
        let ev_nr = event(ev_s, ev_bytes, e);
        if has_error(e) {
            break 'register;
        }
        for &pat in &pats {
            let old = helpers::sctx(channel);
            // SAFETY: Main-thread autocmd registration with valid NUL-terminated pattern/desc/command
            // and initialized `res.callback`; `old` restores the prior script context.
            let result = unsafe {
                let r = autocmd_register(
                    id,
                    ev_nr,
                    pat.data,
                    pat.size as i32,
                    group,
                    o.once,
                    o.nested,
                    desc,
                    command_ptr,
                    &mut res.callback,
                );
                *crate::api::helpers::helpers_hf::script() = old;
                r
            };
            if result == 0 {
                fail(e, b"Failed to set autocmd");
                break 'register;
            }
        }
    }
    id
}

fn clear(o: &ClearOptions, a: *mut Arena, e: &mut Error) {
    let events = unpack(o.event, c"event", false, e);
    if has_error(e) {
        return;
    }
    let Some(buf_opt) = o.resolve_buffer(e) else {
        return;
    };
    let group = resolve_group(o.group, AUGROUP_DEFAULT, false, e);
    if group == AUGROUP_ERROR {
        return;
    }
    let pats = patterns(o.pattern, buf_opt, Some(c""), a, e);
    if has_error(e) {
        return;
    }
    if events.is_empty() {
        for ev_nr in 0..NUM_EVENTS {
            for &pat in &pats {
                if !clear_event_pattern(ev_nr, pat, group, e) {
                    return;
                }
            }
        }
    } else {
        for (ev_s, ev_bytes) in events {
            let ev_nr = event(ev_s, ev_bytes, e);
            if has_error(e) {
                return;
            }
            for &pat in &pats {
                if !clear_event_pattern(ev_nr, pat, group, e) {
                    return;
                }
            }
        }
    }
}

fn apply_autocmds_group_safe(
    event: i32,
    fname: *mut u8,
    group: i32,
    buf: *mut core::ffi::c_void,
    data: *mut Object,
) -> bool {
    // SAFETY: Caller passes a valid event id, optional NUL-terminated `fname`, live `buf`,
    // and optional `Object` `data` on the main editor thread.
    unsafe {
        apply_autocmds_group_direct(
            event,
            fname,
            ptr::null_mut(),
            true,
            group,
            buf,
            ptr::null_mut(),
            data,
        )
    }
}

fn execute(ev: Object, o: &mut ExecOptions, a: *mut Arena, e: &mut Error) {
    let events = unpack(ev, c"event", true, e);
    if has_error(e) {
        return;
    }
    let group = if o.group.kind == 0 {
        AUGROUP_ALL
    } else {
        resolve_group(o.group, AUGROUP_DEFAULT, false, e)
    };
    if group == AUGROUP_ERROR {
        return;
    }
    let Some(buf_opt) = o.resolve_buffer(e) else {
        return;
    };
    let b = match buf_opt {
        Some(buf) => {
            let Some(live) = helpers::find_buffer_live(buf, e) else {
                return;
            };
            live.as_ptr()
        }
        None => {
            crate::value::window::host::curbuf_live().map_or(ptr::null_mut(), |live| live.as_ptr())
        }
    };
    let pats = patterns(o.pattern, buf_opt, Some(c""), a, e);
    if has_error(e) {
        return;
    }
    let data = if o.has(exec_autocmds::BIT_DATA) {
        ptr::addr_of_mut!(o.data)
    } else {
        ptr::null_mut()
    };
    let modeline = !o.has(exec_autocmds::BIT_MODELINE) || o.modeline;
    let mut did = false;
    for (ev_s, ev_bytes) in events {
        let ev_nr = event(ev_s, ev_bytes, e);
        if has_error(e) {
            return;
        }
        for &pat in &pats {
            let fname = if buf_opt.is_some() {
                ptr::null_mut()
            } else {
                pat.data
            };
            did |= apply_autocmds_group_safe(ev_nr, fname, group, b, data);
        }
    }
    if did && modeline {
        // SAFETY: Editor state is initialized on the main thread after autocmd execution.
        unsafe { crate::value::window::reovim_do_modelines(0) };
    }
}

enum EventFilter {
    All,
    Single(i32),
    Set([bool; NUM_EVENTS_USIZE]),
}

impl EventFilter {
    fn range(&self) -> core::ops::Range<i32> {
        match *self {
            Self::Single(ev) => ev..ev + 1,
            Self::All | Self::Set(_) => 0..NUM_EVENTS,
        }
    }

    fn matches(&self, ev: i32) -> bool {
        match self {
            Self::All | Self::Single(_) => true,
            Self::Set(set) => set.get(ev as usize).copied().unwrap_or(false),
        }
    }
}

fn decode_event_filter(o: &GetOptions, e: &mut Error) -> Option<EventFilter> {
    if !o.has(get_autocmds::BIT_EVENT) {
        return Some(EventFilter::All);
    }
    match ApiValue::decode(o.event) {
        Some(ApiValue::String(s, bytes)) => {
            let nr = event(s, bytes, e);
            if has_error(e) {
                return None;
            }
            Some(EventFilter::Single(nr))
        }
        Some(ApiValue::Array(_, items)) => {
            let mut set = [false; NUM_EVENTS_USIZE];
            for &value in items {
                let Some(ApiValue::String(s, bytes)) = ApiValue::decode(value) else {
                    expect(e, c"event item", c"String", value.kind);
                    return None;
                };
                let nr = event(s, bytes, e);
                if has_error(e) {
                    return None;
                }
                set[nr as usize] = true;
            }
            Some(EventFilter::Set(set))
        }
        _ => {
            helpers::expect_cstr_bytes(e, c"event", b"String or Array", None);
            None
        }
    }
}

fn decode_pattern_filters<'a>(
    o: &GetOptions,
    buf_opt: Option<Object>,
    e: &mut Error,
) -> Option<Vec<PatternFilter<'a>>> {
    let mut filters = Vec::new();
    if o.has(get_autocmds::BIT_PATTERN) {
        match ApiValue::decode(o.pattern) {
            Some(ApiValue::String(_, bytes)) => {
                filters.push(PatternFilter::from_pattern_bytes(bytes));
            }
            Some(ApiValue::Array(arr, items)) => {
                if arr.size > 256 {
                    helpers::set_error(e, 1, b"Too many patterns (maximum of 256)");
                    return None;
                }
                filters.reserve(items.len());
                for &value in items {
                    let Some(ApiValue::String(_, bytes)) = ApiValue::decode(value) else {
                        expect(e, c"pattern", c"String", value.kind);
                        return None;
                    };
                    filters.push(PatternFilter::from_pattern_bytes(bytes));
                }
            }
            _ => {
                expect(e, c"pattern", c"String or Array", o.pattern.kind);
                return None;
            }
        }
    }
    if let Some(buf) = buf_opt {
        match ApiValue::decode(buf) {
            Some(ApiValue::Integer(n) | ApiValue::Buffer(n)) => {
                let b = helpers::find_buffer_live(n as i32, e)?;
                filters.push(PatternFilter::from_buf_nr(b.number()));
            }
            Some(ApiValue::Array(arr, items)) => {
                if arr.size > 256 {
                    helpers::set_error(e, 1, b"Too many buffers (maximum of 256)");
                    return None;
                }
                filters.reserve(items.len());
                for &value in items {
                    let Some(ApiValue::Integer(n) | ApiValue::Buffer(n)) = ApiValue::decode(value)
                    else {
                        expect(e, c"buffer", c"Integer", value.kind);
                        return None;
                    };
                    let b = helpers::find_buffer_live(n as i32, e)?;
                    filters.push(PatternFilter::from_buf_nr(b.number()));
                }
            }
            _ => {
                expect(e, c"buffer", c"Integer or Array", buf.kind);
                return None;
            }
        }
    }
    Some(filters)
}

fn collect_autocmds(o: &GetOptions, a: *mut Arena, e: &mut Error) -> Option<Vec<Object>> {
    let group = resolve_group(o.group, 0, true, e);
    if group == AUGROUP_ERROR {
        return None;
    }
    let id = if o.has(get_autocmds::BIT_ID) {
        o.id as i32
    } else {
        -1
    };
    let event_filter = decode_event_filter(o, e)?;
    let buf_opt = o.resolve_buffer(e)?;
    let filters = decode_pattern_filters(o, buf_opt, e)?;
    let mut output = Vec::new();
    for ev in event_filter.range() {
        if !event_filter.matches(ev) {
            continue;
        }
        for ac in autocmds_for_event(ev) {
            if ac.pattern.is_null() {
                continue;
            }
            if id != -1 && ac.id != id as i64 {
                continue;
            }
            // SAFETY: `ac.pattern` is a valid non-null `Pattern`; `a` is null or a live `Arena`;
            // all C string and callback pointers on `ac`/`ap` are valid for the main thread.
            let info = unsafe {
                let ap = &*ac.pattern;
                if group != 0 && ap.group != group {
                    continue;
                }
                if !filters.is_empty() {
                    let ap_pat = CStr::from_ptr(ap.pattern.cast()).to_bytes();
                    if !filters.iter().any(|f| f.as_bytes() == ap_pat) {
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
                            if lua_ref_is_function(ac.callback.data.lua_ref) {
                                put(
                                    &mut info,
                                    c"callback",
                                    Object {
                                        kind: 7,
                                        data: ApiData {
                                            lua_ref: crate::script::copy_ref(
                                                crate::script::ScriptEngine::Lua,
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
                            let engine =
                                crate::script::ScriptEngine::from_callback_kind(ac.callback.kind)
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
                put(
                    &mut info,
                    c"event",
                    obj_string(borrowed(event_nr2name(ev))),
                );
                put(&mut info, c"once", boolean(ac.once));
                put(&mut info, c"buflocal", boolean(ap.buffer != 0));
                if ap.buffer != 0 {
                    put(&mut info, c"buf", integer(ap.buffer as i64));
                    put(&mut info, c"buffer", integer(ap.buffer as i64));
                }
                info
            };
            output.push(Object {
                kind: 6,
                data: ApiData { dict: info },
            });
        }
    }
    Some(output)
}

fn get(o: &GetOptions, a: *mut Arena, e: &mut Error) -> Array {
    let output = collect_autocmds(o, a, e).unwrap_or_default();
    array_from(a, &output)
}
// `api/autocmd.c` is not compiled under REOVIM_RUST_CORE: its Host table, autocmd id counter
// and API entry points live here.
static NEXT_AUTOCMD_ID: core::sync::atomic::AtomicI64 = core::sync::atomic::AtomicI64::new(1);
use crate::autocmd::retired::{
    apply_autocmds_group, au_get_autocmds_for_event, aucmd_del_for_event_and_group, augroup_add,
    augroup_del, augroup_exists, augroup_find, augroup_name, autocmd_delete_id, autocmd_register,
    do_autocmd_event, event_name2nr_str, event_nr2name,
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
entry_export!("nvim_get_autocmds",entry_nvim_get_autocmds,(o:*const GetOptions,a:*mut Arena,e:*mut Error)->Array,get(&*o,a,&mut *e));
entry_export!("nvim_create_autocmd",entry_nvim_create_autocmd,(channel:u64,ev:Object,o:*mut CreateOptions,a:*mut Arena,e:*mut Error)->i64,create(channel,ev,&mut *o,a,&mut *e));
entry!("nvim_del_autocmd",entry_nvim_del_autocmd,(id:i64,e:*mut Error)->(),del(id,&mut *e));
entry!("nvim_clear_autocmds",entry_nvim_clear_autocmds,(o:*const ClearOptions,a:*mut Arena,e:*mut Error)->(),clear(&*o,a,&mut *e));
entry!("nvim_create_augroup",entry_nvim_create_augroup,(channel:u64,name:String,o:*const GroupOptions,e:*mut Error)->i64,group_create(channel,name,&*o,&mut *e));
entry!("nvim_del_augroup_by_id",entry_nvim_del_augroup_by_id,(id:i64,e:*mut Error)->(),group_del_id(id,&mut *e));
entry!("nvim_del_augroup_by_name",entry_nvim_del_augroup_by_name,(name:String,e:*mut Error)->(),group_del_name(name,&mut *e));
entry!("nvim_exec_autocmds",entry_nvim_exec_autocmds,(ev:Object,o:*mut ExecOptions,a:*mut Arena,e:*mut Error)->(),execute(ev,&mut *o,a,&mut *e));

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
    let diag_ev = lookup_event_id(cstr_to_api_string(c"DiagnosticChanged"));
    if !(0..NUM_EVENTS).contains(&diag_ev) {
        return false;
    }
    for ac in autocmds_for_event(diag_ev) {
        if ac.pattern.is_null() {
            continue;
        }
        // Fall back to standard C-Object marshaling if ANY non-Lua autocmd is present.
        if !ac.command.is_null() || ac.callback.kind != 3 {
            return false;
        }
    }
    let mut err = no_error();
    let Some(b) = helpers::find_buffer_live(buf, &mut err) else {
        helpers::clear_error_ref(&mut err);
        return false;
    };
    let _ = apply_autocmds_group_safe(
        diag_ev,
        ptr::null_mut(),
        AUGROUP_ALL,
        b.as_ptr(),
        ptr::null_mut(),
    );
    true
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
    Err(helpers::take_error_message(e, "API call failed"))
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

fn arena_str(arena: &mut crate::script::api_object::ApiArena, value: &str) -> String {
    let obj = arena.object(&crate::script::Object::Str(value.to_owned()));
    let Some(ApiValue::String(s, _)) = ApiValue::decode(obj) else {
        unreachable!("ApiArena::object(Str) always returns a String object");
    };
    s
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
    let empty = helpers::empty_string();
    let mut o = CreateOptions {
        present: create_autocmd::BIT_CALLBACK,
        buffer: 0,
        buf: 0,
        callback: crate::script::api_object::script_ref_object(engine, id),
        command: empty,
        desc: empty,
        group: obj_nil(),
        nested: opts.nested,
        once: opts.once,
        pattern: obj_nil(),
    };
    if let Some(buffer) = opts.buffer {
        o.present |= create_autocmd::BIT_BUFFER;
        o.buffer = buffer;
    }
    if let Some(desc) = opts.desc {
        o.present |= create_autocmd::BIT_DESC;
        o.desc = arena_str(&mut arena, desc);
    }
    if let Some(group) = &opts.group {
        o.present |= create_autocmd::BIT_GROUP;
        o.group = arena.object(group);
    }
    if opts.nested {
        o.present |= create_autocmd::BIT_NESTED;
    }
    if opts.once {
        o.present |= create_autocmd::BIT_ONCE;
    }
    if !opts.pattern.is_empty() {
        o.present |= create_autocmd::BIT_PATTERN;
        o.pattern = arena.object(&ScriptObject::Array(
            opts.pattern
                .iter()
                .map(|p| ScriptObject::Str((*p).to_owned()))
                .collect(),
        ));
    }
    let mut e = no_error();
    let id = create(LUA_INTERNAL_CALL, ev, &mut o, arena.as_mut_ptr(), &mut e);
    if let Some((engine, id)) = crate::script::api_object::script_ref_parts(&o.callback)
        && !(engine == crate::script::ScriptEngine::Lua && id == LUA_NOREF)
    {
        crate::script::free_ref(engine, id);
    }
    take_error(&mut e).map(|()| id)
}

/// Safe `nvim_create_augroup(name, {clear = clear})`.
#[allow(dead_code)]
pub fn create_augroup(name: &str, clear: bool) -> Result<i64, std::string::String> {
    let mut arena = crate::script::api_object::ApiArena::new();
    let name_str = arena_str(&mut arena, name);
    let o = GroupOptions {
        present: create_augroup::BIT_CLEAR,
        clear,
    };
    let mut e = no_error();
    let id = group_create(LUA_INTERNAL_CALL, name_str, &o, &mut e);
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
    let name_str = arena_str(&mut arena, name);
    let mut e = no_error();
    group_del_name(name_str, &mut e);
    take_error(&mut e)
}

#[cfg(test)]
mod autocmd_safe_tests {
    use super::{
        EventFilter, NUM_EVENTS, PatternFilter, check_buf_or_pattern, cstr_to_api_string,
        cstr_vec, format_buflocal_pattern, resolve_buflocal_nr, split_autocmd_patterns,
    };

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

    #[test]
    fn split_autocmd_patterns_respects_commas_braces_escapes_and_nul() {
        let pats: Vec<&[u8]> = split_autocmd_patterns(b",*.rs,*.{c,h},a\\,b,,\0ignored").collect();
        assert_eq!(
            pats,
            vec![
                b"*.rs".as_slice(),
                b"*.{c,h}".as_slice(),
                b"a\\,b".as_slice(),
            ]
        );
        assert!(split_autocmd_patterns(b"").next().is_none());
        assert!(split_autocmd_patterns(b",,,").next().is_none());
    }

    #[test]
    fn resolve_buflocal_nr_and_pattern_filter_handle_all_forms() {
        assert_eq!(resolve_buflocal_nr(b"<buffer>", 7, 12), 7);
        assert_eq!(resolve_buflocal_nr(b"<buffer=abuf>", 7, 12), 12);
        assert_eq!(resolve_buflocal_nr(b"<buffer=ABUF>", 7, 0), 7);
        assert_eq!(resolve_buflocal_nr(b"<buffer=42>", 7, 12), 42);
        assert_eq!(resolve_buflocal_nr(b"<buffer=0>", 7, 12), 7);
        assert_eq!(resolve_buflocal_nr(b"<buffer=bad>", 7, 12), 7);

        let inline = PatternFilter::from_buf_nr(19);
        assert_eq!(inline.as_bytes(), b"<buffer=19>");

        let borrowed_pat = PatternFilter::from_pattern_bytes(b"*.rs\0tail");
        assert_eq!(borrowed_pat.as_bytes(), b"*.rs");
    }

    #[test]
    fn cstr_to_api_string_preserves_size() {
        let s = cstr_to_api_string(c"DiagnosticChanged");
        assert_eq!(s.size, "DiagnosticChanged".len());
        assert!(!s.data.is_null());
    }

    #[test]
    fn cstr_vec_appends_nul_terminator() {
        assert_eq!(cstr_vec(b""), vec![0]);
        assert_eq!(cstr_vec(b"echo 1"), b"echo 1\0");
    }

    #[test]
    fn check_buf_or_pattern_enforces_conflicts() {
        assert_eq!(check_buf_or_pattern(false, 1, false, 2, false), Ok(None));
        assert_eq!(check_buf_or_pattern(true, 1, false, 2, false), Ok(Some(1)));
        assert_eq!(check_buf_or_pattern(false, 1, true, 2, false), Ok(Some(2)));
        assert_eq!(check_buf_or_pattern(false, 1, false, 2, true), Ok(None));
        assert_eq!(
            check_buf_or_pattern(true, 1, true, 2, false),
            Err((c"buf", c"buffer"))
        );
        assert_eq!(
            check_buf_or_pattern(true, 1, false, 2, true),
            Err((c"pattern", c"buf"))
        );
        assert_eq!(
            check_buf_or_pattern(false, 1, true, 2, true),
            Err((c"pattern", c"buf"))
        );
    }

    #[test]
    fn event_filter_ranges_and_matches() {
        let all = EventFilter::All;
        assert_eq!(all.range(), 0..NUM_EVENTS);
        assert!(all.matches(0));

        let single = EventFilter::Single(5);
        assert_eq!(single.range(), 5..6);
        assert!(single.matches(5));

        let mut set = [false; super::NUM_EVENTS_USIZE];
        set[3] = true;
        let filter = EventFilter::Set(set);
        assert_eq!(filter.range(), 0..NUM_EVENTS);
        assert!(filter.matches(3));
        assert!(!filter.matches(4));
        assert!(!filter.matches(-1));
    }
}
