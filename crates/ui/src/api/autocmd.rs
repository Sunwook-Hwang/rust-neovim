//! Autocommand API controllers retain the separate editor autocmd service owner.
#![allow(clippy::too_many_arguments)]
use super::{
    helpers,
    keydict_masks::{clear_autocmds, create_augroup, create_autocmd, exec_autocmds, get_autocmds},
};
use crate::value::abi_types::{AutocmdAction, AutocmdFilter, AutocmdRequest, AutocmdRowAction};
use crate::{
    allocation::Arena,
    decoration::{
        ApiArray as Array, ApiData, ApiDict as Dict, ApiError as Error, ApiObject as Object,
        ApiPair as Pair, ApiString as String,
    },
    event_args::ApiValue,
    upcalls as executor,
    value::{Callback, FuncName, expression},
};
use core::{ffi::CStr, ptr};
pub use reovim_state::script::keyset::KeyDict_clear_autocmds as ClearOptions;
pub use reovim_state::script::keyset::KeyDict_create_augroup as GroupOptions;
pub use reovim_state::script::keyset::KeyDict_create_autocmd as CreateOptions;
pub use reovim_state::script::keyset::KeyDict_exec_autocmds as ExecOptions;
pub use reovim_state::script::keyset::KeyDict_get_autocmds as GetOptions;
use std::ffi::CString;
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

fn unpack<'a>(v: &'a Object, k: &CStr, required_value: bool, e: &mut Error) -> Vec<&'a String> {
    match ApiValue::decode(v) {
        Some(ApiValue::String(s)) => vec![s],
        Some(ApiValue::Array(arr)) => {
            let items = helpers::array_items(arr);
            if !helpers::check_strings(*arr, k.to_bytes(), true, e) {
                return Vec::new();
            }
            items
                .iter()
                .filter_map(|item| match ApiValue::decode(item) {
                    Some(ApiValue::String(s)) => Some(s),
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

fn resolve_group(v: &Object, nil_group: i32, reject_negative: bool, e: &mut Error) -> i32 {
    match ApiValue::decode(v) {
        Some(ApiValue::Nil) => nil_group,
        Some(ApiValue::String(s)) => {
            let id = augroup_find(helpers::text_bytes(s));
            let invalid_id = if reject_negative {
                id < 0
            } else {
                id == AUGROUP_ERROR
            };
            if invalid_id {
                helpers::invalid_cstr(e, c"group", Some(helpers::text_bytes(s)), 0, true);
                AUGROUP_ERROR
            } else {
                id
            }
        }
        Some(ApiValue::Integer(n)) => {
            let id = n as i32;
            let exists = id != 0 && augroup_name(id).is_some_and(|name| augroup_exists(&name));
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

fn event(s: &String, e: &mut Error) -> i32 {
    let id = event_name2nr_str(helpers::string_bytes(s));
    if id >= NUM_EVENTS {
        helpers::invalid_cstr(e, c"event", Some(helpers::text_bytes(s)), 0, true);
    }
    id
}

fn local_pattern(a: Option<&mut Arena>, buf: i32, e: &mut Error) -> Option<String> {
    let b = helpers::find_buffer_live(buf, e)?;
    let mut text = [0u8; 25];
    let size = format_buflocal_pattern(b.number(), &mut text);
    Some(helpers::arena_bytes(a, &text[..size]))
}

fn patterns(
    pattern: &Object,
    buf: Option<i32>,
    fallback: Option<&'static CStr>,
    mut a: Option<&mut Arena>,
    e: &mut Error,
) -> Vec<String> {
    let mut output = Vec::new();
    match ApiValue::decode(pattern) {
        Some(ApiValue::String(s)) => {
            for pat in split_autocmd_patterns(helpers::string_bytes(s)) {
                output.push(helpers::arena_bytes(a.as_deref_mut(), pat));
            }
        }
        Some(ApiValue::Array(arr)) => {
            let items = helpers::array_items(arr);
            if !helpers::check_strings(*arr, b"pattern", true, e) {
                return Vec::new();
            }
            for item in items {
                if let Some(ApiValue::String(s)) = ApiValue::decode(item) {
                    for pat in split_autocmd_patterns(helpers::string_bytes(s)) {
                        output.push(helpers::arena_bytes(a.as_deref_mut(), pat));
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
    let ok = autocmd_delete_event(group, event, helpers::text_bytes(&pat));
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
    if !autocmd_delete_id(id) {
        fail(e, b"Failed to delete autocmd");
    }
}

fn group_del_name(name: String, e: &mut Error) {
    let saved = helpers::try_enter();
    let name = helpers::text_or_null(&name)
        .map(|name| CString::new(super::variables::until_nul(name)).unwrap_or_default());
    augroup_del(name.as_deref(), false);
    helpers::try_leave(saved, e);
}

fn group_del_id(id: i64, e: &mut Error) {
    let saved = helpers::try_enter();
    let id = id as i32;
    let name = if id == 0 { None } else { augroup_name(id) };
    augroup_del(name.as_deref(), false);
    helpers::try_leave(saved, e);
}

fn group_create(channel: u64, name: String, o: &GroupOptions, e: &mut Error) -> i64 {
    let clear = !o.has(create_augroup::BIT_CLEAR) || o.clear;
    let old = helpers::sctx(channel);
    let id = augroup_add(helpers::text_bytes(&name));
    if id == AUGROUP_ERROR {
        fail(e, b"Failed to set augroup");
        return -1;
    } // Original early return bypasses WITH_SCRIPT_CONTEXT restoration.
    if clear {
        aucmd_del_for_event_and_group(-1, id);
    }
    reovim_base::editor_globals::CURRENT_SCRIPT.set(old);
    id as i64
}

fn lua_ref_is_function(reference: i32) -> bool {
    executor::reovim_lua_ref_is_function(reference)
}

struct OwnedCreateResources {
    callback: Callback,
}

impl Drop for OwnedCreateResources {
    fn drop(&mut self) {
        expression::callback_release(&mut self.callback);
    }
}

fn create(
    channel: u64,
    ev: Object,
    o: &mut CreateOptions,
    a: Option<&mut Arena>,
    e: &mut Error,
) -> i64 {
    let events = unpack(&ev, c"event", true, e);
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
        callback: Callback::None,
    };
    if has_callback {
        match ApiValue::decode(&o.callback) {
            Some(ApiValue::LuaRef(reference)) => {
                if reference == LUA_NOREF {
                    helpers::invalid_cstr(e, c"callback", Some(b"<no value>"), 0, true);
                    return -1;
                }
                if !lua_ref_is_function(reference) {
                    helpers::invalid_cstr(e, c"callback", Some(b"<not a function>"), 0, true);
                    return -1;
                }
                res.callback = Callback::Lua(reference);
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
                res.callback = Callback::from_script(engine, ref_id);
                o.callback = obj_nil();
            }
            Some(ApiValue::String(s)) => {
                let name = helpers::string_bytes(s).split(|byte| *byte == 0).next();
                let name = std::ffi::CString::new(name.unwrap_or_default()).unwrap_or_default();
                res.callback = Callback::Func(FuncName::new(&name));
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
    } else if !has_command {
        required(e, c"'command' or 'callback'");
        return -1;
    }
    let group = resolve_group(&o.group, AUGROUP_DEFAULT, false, e);
    if group == AUGROUP_ERROR {
        return -1;
    }
    let Some(buf_opt) = resolve_buf_or_pattern(
        o.has(create_autocmd::BIT_BUF),
        o.buf,
        o.has(create_autocmd::BIT_BUFFER),
        o.buffer,
        o.has(create_autocmd::BIT_PATTERN),
        e,
    ) else {
        return -1;
    };
    let pats = patterns(&o.pattern, buf_opt, Some(c"*"), a, e);
    if has_error(e) {
        return -1;
    }
    let desc = o
        .has(create_autocmd::BIT_DESC)
        .then(|| helpers::text_or_null(&o.desc))
        .flatten();
    let action = if has_callback {
        AutocmdAction::Callback(&res.callback)
    } else {
        AutocmdAction::Command(helpers::text_bytes(&o.command))
    };
    if events.is_empty() {
        required(e, c"event");
        return -1;
    }
    let id = NEXT_AUTOCMD_ID.fetch_add(1, core::sync::atomic::Ordering::Relaxed);
    'register: for ev_s in events {
        let ev_nr = event(ev_s, e);
        if has_error(e) {
            break 'register;
        }
        for pat in &pats {
            let old = helpers::sctx(channel);
            let done = autocmd_register(AutocmdRequest {
                id,
                event: ev_nr,
                pattern: helpers::text_bytes(pat),
                group,
                once: o.once,
                nested: o.nested,
                desc,
                action,
            });
            reovim_base::editor_globals::CURRENT_SCRIPT.set(old);
            if !done {
                fail(e, b"Failed to set autocmd");
                break 'register;
            }
        }
    }
    id
}

fn clear(o: &ClearOptions, a: Option<&mut Arena>, e: &mut Error) {
    let events = unpack(&o.event, c"event", false, e);
    if has_error(e) {
        return;
    }
    let Some(buf_opt) = resolve_buf_or_pattern(
        o.has(clear_autocmds::BIT_BUF),
        o.buf,
        o.has(clear_autocmds::BIT_BUFFER),
        o.buffer,
        o.has(clear_autocmds::BIT_PATTERN),
        e,
    ) else {
        return;
    };
    let group = resolve_group(&o.group, AUGROUP_DEFAULT, false, e);
    if group == AUGROUP_ERROR {
        return;
    }
    let pats = patterns(&o.pattern, buf_opt, Some(c""), a, e);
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
        for ev_s in events {
            let ev_nr = event(ev_s, e);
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
    name: Option<&CStr>,
    group: i32,
    buf: Option<reovim_state::typed_refs::LiveBuffer<'_>>,
    data: Option<&Object>,
) -> bool {
    let event =
        crate::autocmd::AutoEvent::new(event, reovim_base::buffer_store::BufferNumber::of_opt(buf));
    crate::autocmd::fire_group(event.named(name).forced(), group, data)
}

fn execute(ev: Object, o: &mut ExecOptions, a: Option<&mut Arena>, e: &mut Error) {
    let events = unpack(&ev, c"event", true, e);
    if has_error(e) {
        return;
    }
    let group = if o.group.kind == 0 {
        AUGROUP_ALL
    } else {
        resolve_group(&o.group, AUGROUP_DEFAULT, false, e)
    };
    if group == AUGROUP_ERROR {
        return;
    }
    let Some(buf_opt) = resolve_buf_or_pattern(
        o.has(exec_autocmds::BIT_BUF),
        o.buf,
        o.has(exec_autocmds::BIT_BUFFER),
        o.buffer,
        o.has(exec_autocmds::BIT_PATTERN),
        e,
    ) else {
        return;
    };
    let b = match buf_opt {
        Some(buf) => {
            let Some(live) = helpers::find_buffer_live(buf, e) else {
                return;
            };
            Some(live)
        }
        None => crate::value::window::host::curbuf_live(),
    };
    let pats = patterns(&o.pattern, buf_opt, Some(c""), a, e);
    if has_error(e) {
        return;
    }
    let has_data = o.has(exec_autocmds::BIT_DATA);
    let modeline = !o.has(exec_autocmds::BIT_MODELINE) || o.modeline;
    let data = has_data.then_some(&o.data);
    let mut did = false;
    for ev_s in events {
        let ev_nr = event(ev_s, e);
        if has_error(e) {
            return;
        }
        for &pat in &pats {
            // A pattern ends at its first NUL, as everywhere in autocommands.
            let name = buf_opt.is_none().then(|| {
                let bytes = helpers::string_bytes(&pat).split(|&c| c == 0).next();
                std::ffi::CString::new(bytes.unwrap_or_default()).expect("cut at the first NUL")
            });
            did |= apply_autocmds_group_safe(ev_nr, name.as_deref(), group, b, data);
        }
    }
    if did && modeline {
        crate::value::window::reovim_do_modelines(0);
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
    match ApiValue::decode(&o.event) {
        Some(ApiValue::String(s)) => {
            let nr = event(s, e);
            if has_error(e) {
                return None;
            }
            Some(EventFilter::Single(nr))
        }
        Some(ApiValue::Array(arr)) => {
            let mut set = [false; NUM_EVENTS_USIZE];
            for value in helpers::array_items(arr) {
                let s = helpers::expect_string(value, c"event item", e)?;
                let nr = event(s, e);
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
    o: &'a GetOptions,
    buf_opt: Option<Object>,
    e: &mut Error,
) -> Option<Vec<PatternFilter<'a>>> {
    let mut filters = Vec::new();
    if o.has(get_autocmds::BIT_PATTERN) {
        match ApiValue::decode(&o.pattern) {
            Some(ApiValue::String(s)) => {
                filters.push(PatternFilter::from_pattern_bytes(helpers::string_bytes(s)));
            }
            Some(ApiValue::Array(arr)) => {
                let items = helpers::array_items(arr);
                if arr.size > 256 {
                    helpers::set_error(e, 1, b"Too many patterns (maximum of 256)");
                    return None;
                }
                filters.reserve(items.len());
                for value in items {
                    let s = helpers::expect_string(value, c"pattern", e)?;
                    filters.push(PatternFilter::from_pattern_bytes(helpers::string_bytes(s)));
                }
            }
            _ => {
                expect(e, c"pattern", c"String or Array", o.pattern.kind);
                return None;
            }
        }
    }
    if let Some(buf) = buf_opt {
        match ApiValue::decode(&buf) {
            Some(ApiValue::Integer(n) | ApiValue::Buffer(n)) => {
                let b = helpers::find_buffer_live(n as i32, e)?;
                filters.push(PatternFilter::from_buf_nr(b.number()));
            }
            Some(ApiValue::Array(arr)) => {
                let items = helpers::array_items(arr);
                if arr.size > 256 {
                    helpers::set_error(e, 1, b"Too many buffers (maximum of 256)");
                    return None;
                }
                filters.reserve(items.len());
                for value in items {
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

fn collect_autocmds(
    o: &GetOptions,
    mut a: Option<&mut Arena>,
    e: &mut Error,
) -> Option<Vec<Object>> {
    let group = resolve_group(&o.group, 0, true, e);
    if group == AUGROUP_ERROR {
        return None;
    }
    let id = if o.has(get_autocmds::BIT_ID) {
        o.id as i32
    } else {
        -1
    };
    let event_filter = decode_event_filter(o, e)?;
    let buf_opt = resolve_buf_or_pattern(
        o.has(get_autocmds::BIT_BUF),
        o.buf,
        o.has(get_autocmds::BIT_BUFFER),
        o.buffer,
        o.has(get_autocmds::BIT_PATTERN),
        e,
    )?;
    let filters = decode_pattern_filters(o, buf_opt, e)?;
    let texts: Vec<&[u8]> = filters.iter().map(PatternFilter::as_bytes).collect();
    let filter = AutocmdFilter {
        group: (group != 0).then_some(group),
        id: (id != -1).then_some(i64::from(id)),
        patterns: &texts,
    };
    let mut output = Vec::new();
    for ev in event_filter.range() {
        if !event_filter.matches(ev) {
            continue;
        }
        for row in autocmd_rows(ev, filter, a.as_deref_mut()) {
            let mut info = Vec::with_capacity(12);
            let mut put = |key: &'static CStr, value: Object| {
                info.push(helpers::pair(key, value));
            };
            if row.group != AUGROUP_DEFAULT {
                put(c"group", integer(row.group as i64));
                put(
                    c"group_name",
                    obj_string(row.group_name.unwrap_or_else(helpers::empty_string)),
                );
            }
            if row.id > 0 {
                put(c"id", integer(row.id));
            }
            if let Some(desc) = row.desc {
                put(c"desc", obj_string(desc));
            }
            match row.action {
                AutocmdRowAction::Command(command) => put(c"command", obj_string(command)),
                action => {
                    put(c"command", obj_string(helpers::empty_string()));
                    match action {
                        AutocmdRowAction::Script(crate::script::ScriptEngine::Lua, id) => {
                            if lua_ref_is_function(id) {
                                let lua_ref =
                                    crate::script::copy_ref(crate::script::ScriptEngine::Lua, id);
                                put(
                                    c"callback",
                                    Object {
                                        kind: 7,
                                        data: ApiData { lua_ref },
                                    },
                                );
                            }
                        }
                        AutocmdRowAction::Script(engine, id) => put(
                            c"callback",
                            crate::script::api_object::script_ref_object(
                                engine,
                                crate::script::copy_ref(engine, id),
                            ),
                        ),
                        AutocmdRowAction::Function(name) | AutocmdRowAction::Command(name) => {
                            put(c"callback", obj_string(name));
                        }
                    }
                }
            }
            put(c"pattern", obj_string(row.pattern));
            put(c"event", obj_string(cstr_to_api_string(event_nr2name(ev))));
            put(c"once", boolean(row.once));
            put(c"buflocal", boolean(row.buffer.is_some()));
            if let Some(number) = row.buffer {
                put(c"buf", integer(i64::from(number)));
                put(c"buffer", integer(i64::from(number)));
            }
            let info = helpers::arena_dict_of(a.as_deref_mut(), 12, &info);
            output.push(Object {
                kind: 6,
                data: ApiData { dict: info },
            });
        }
    }
    Some(output)
}

fn get(o: &GetOptions, mut a: Option<&mut Arena>, e: &mut Error) -> Array {
    let output = collect_autocmds(o, a.as_deref_mut(), e).unwrap_or_default();
    helpers::arena_array_of(a, &output)
}
// `api/autocmd.c` is not compiled under REOVIM_RUST_CORE: its Host table, autocmd id counter
// and API entry points live here.
static NEXT_AUTOCMD_ID: core::sync::atomic::AtomicI64 = core::sync::atomic::AtomicI64::new(1);
use crate::autocmd::retired::{
    all_autocmds_call_lua, aucmd_del_for_event_and_group, augroup_add, augroup_del, augroup_exists,
    augroup_find, augroup_name, autocmd_delete_event, autocmd_delete_id, autocmd_register,
    autocmd_rows, event_name2nr_str, event_nr2name,
};
macro_rules! entry {
    ($symbol:literal,$name:ident,safe,($($arg:ident:$ty:ty),*)->$result:ty,$body:expr) => {
        /// Entry point of the retired `api/autocmd.c`.
        pub extern "C-unwind" fn $name($($arg:$ty),*) -> $result {
            $body
        }
    };
}
macro_rules! entry_export {
    ($symbol:literal,$name:ident,safe,($($arg:ident:$ty:ty),*)->$result:ty,$body:expr) => {
        /// Entry point of the retired `api/autocmd.c`.
        #[unsafe(export_name = $symbol)]
        pub extern "C-unwind" fn $name($($arg:$ty),*) -> $result {
            $body
        }
    };
}
entry_export!("nvim_get_autocmds",entry_nvim_get_autocmds,safe,(o:&GetOptions,a:Option<&mut Arena>,e:&mut Error)->Array,get(o,a,e));
entry_export!("nvim_create_autocmd",entry_nvim_create_autocmd,safe,(channel:u64,ev:Object,o:&mut CreateOptions,a:Option<&mut Arena>,e:&mut Error)->i64,create(channel,ev,o,a,e));
entry!("nvim_del_autocmd",entry_nvim_del_autocmd,safe,(id:i64,e:&mut Error)->(),del(id,e));
entry!("nvim_clear_autocmds",entry_nvim_clear_autocmds,safe,(o:&ClearOptions,a:Option<&mut Arena>,e:&mut Error)->(),clear(o,a,e));
entry!("nvim_create_augroup",entry_nvim_create_augroup,safe,(channel:u64,name:String,o:&GroupOptions,e:&mut Error)->i64,group_create(channel,name,o,e));
entry!("nvim_del_augroup_by_id",entry_nvim_del_augroup_by_id,safe,(id:i64,e:&mut Error)->(),group_del_id(id,e));
entry!("nvim_del_augroup_by_name",entry_nvim_del_augroup_by_name,safe,(name:String,e:&mut Error)->(),group_del_name(name,e));
entry!("nvim_exec_autocmds",entry_nvim_exec_autocmds,safe,(ev:Object,o:&mut ExecOptions,a:Option<&mut Arena>,e:&mut Error)->(),execute(ev,o,a,e));

/// Dispatches `DiagnosticChanged` for `buf` with `modeline = false` and `data = NULL` ONLY when
/// every registered `DiagnosticChanged` autocmd is a pure Lua callback (`command == NULL` and
/// `Callback::Lua`).
///
/// Returns `false` if any non-Lua autocmd (Vimscript command/funcref or native callback) is
/// registered on `DiagnosticChanged`, or if `buf` is invalid, so the caller can fall back to
/// `nvim_exec_autocmds` with full C `Object` `data` marshaling.
///
/// Must be called on the main editor thread with live Neovim state.
pub fn exec_diagnostic_changed_lua_only(buf: i32) -> bool {
    let diag_ev = event_name2nr_str(b"DiagnosticChanged");
    if !(0..NUM_EVENTS).contains(&diag_ev) {
        return false;
    }
    // Fall back to standard C-Object marshaling if ANY non-Lua autocmd is present.
    if !all_autocmds_call_lua(diag_ev) {
        return false;
    }
    let mut err = no_error();
    let Some(b) = helpers::find_buffer_live(buf, &mut err) else {
        helpers::clear_error(&mut err);
        return false;
    };
    let _ = apply_autocmds_group_safe(diag_ev, None, AUGROUP_ALL, Some(b), None);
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
    let Some(ApiValue::String(s)) = ApiValue::decode(&obj) else {
        unreachable!("ApiArena::object(Str) always returns a String object");
    };
    *s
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
    let id = create(
        LUA_INTERNAL_CALL,
        ev,
        &mut o,
        Some(arena.arena_mut()),
        &mut e,
    );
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
        format_buflocal_pattern, resolve_buflocal_nr, split_autocmd_patterns,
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
