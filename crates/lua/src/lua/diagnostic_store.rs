//! Native Rust diagnostic store and semantic tokens batch apply bindings (`vim.rvim.*`).
use super::converter::State;
use super::diag_async_parse::{
    ParsedJsonDoc, ParsedJsonVal, ParsedPublishDiag, poll_completed_job, poll_completed_json_job,
    submit_json_parse_job, submit_parse_job,
};
use super::stack::LuaStack;
use crate::ffi::luajit::{
    lua_checkstack, lua_createtable, lua_getfield, lua_getmetatable, lua_gettable, lua_gettop,
    lua_next, lua_objlen, lua_pcall, lua_pushboolean, lua_pushcclosure, lua_pushinteger,
    lua_pushlstring, lua_pushnil, lua_pushnumber, lua_pushvalue, lua_rawequal, lua_rawget,
    lua_rawgeti, lua_rawset, lua_rawseti, lua_setfield, lua_setmetatable, lua_settable, lua_settop,
    lua_toboolean, lua_tointeger, lua_tolstring, lua_tonumber, lua_type, luaL_error, luaL_ref,
    luaL_unref,
};
use reovim_ui::api::autocmd::exec_diagnostic_changed_lua_only;
use reovim_ui::api::extmark::{
    DiagShowItem, DiagSignSpec, DiagUnderlineSpec, LiveDiagPos, OffsetEncoding,
    apply_diag_show_batch, apply_semantic_tokens_batch, buf_loaded_line_count, clear_diag_ns_range,
    resolve_diag_location_extmarks, resolve_hl_group_by_name, resolve_lsp_ranges,
    set_diag_location_extmarks,
};
use std::cell::{Cell, RefCell};
use std::collections::{BTreeMap, HashMap, HashSet};
use std::slice;
use std::time::Instant;

const LUA_REGISTRYINDEX: i32 = -10000;
const LUA_NOREF: i32 = -2;

const LUA_TNIL: i32 = 0;
const LUA_TBOOLEAN: i32 = 1;
const LUA_TLIGHTUSERDATA: i32 = 2;
const LUA_TNUMBER: i32 = 3;
const LUA_TSTRING: i32 = 4;
const LUA_TTABLE: i32 = 5;
const LUA_TUSERDATA: i32 = 7;
const LUA_TTHREAD: i32 = 8;

pub(super) const TAG_DEPRECATED: u8 = 1;
pub(super) const TAG_UNNECESSARY: u8 = 2;

#[derive(Clone, Copy)]
pub(super) struct StrSpan {
    off: u32,
    len: u32,
}

impl StrSpan {
    pub(super) const NONE: Self = Self {
        off: u32::MAX,
        len: 0,
    };

    #[inline]
    pub(super) fn is_some(self) -> bool {
        self.off != u32::MAX
    }

    #[inline]
    pub(super) fn as_slice(self, arena: &[u8]) -> &[u8] {
        let start = self.off as usize;
        &arena[start..start + self.len as usize]
    }
}

#[inline]
pub(super) fn arena_push(arena: &mut Vec<u8>, bytes: &[u8]) -> StrSpan {
    let off = arena.len() as u32;
    arena.extend_from_slice(bytes);
    StrSpan {
        off,
        len: bytes.len() as u32,
    }
}

#[inline]
pub(super) fn arena_push_dedup(arena: &mut Vec<u8>, bytes: &[u8], last: &mut StrSpan) -> StrSpan {
    if last.is_some() && last.as_slice(arena) == bytes {
        return *last;
    }
    let span = arena_push(arena, bytes);
    *last = span;
    span
}

pub(super) enum DiagCode {
    None,
    Int(i64),
    Span(StrSpan),
    Ref(i32),
}

enum UserDataStore {
    None,
    /// Arbitrary Lua value held in `LUA_REGISTRYINDEX`.
    Ref(i32),
    /// Raw LSP diagnostic table held in `LUA_REGISTRYINDEX`; materialized lazily as `{ lsp = <val> }`.
    LspRef(i32),
    /// Parsed directly in Rust on a worker thread; `{ lsp = ... }` is synthesized lazily on `get()`.
    LspParsed {
        start_char: i32,
        end_char: i32,
        has_severity: bool,
        has_tags: bool,
        raw_tags: Option<Box<[i32]>>,
    },
}

struct StoredDiagnostic {
    bufnr: i32,
    namespace: i64,
    lnum: i32,
    col: i32,
    end_lnum: i32,
    end_col: i32,
    severity: i32,
    message: StrSpan,
    message_ref: i32,
    source: StrSpan,
    source_ref: i32,
    code: DiagCode,
    tags: u8,
    tags_ref: i32,
    extmark_id: u32,
    user_data: UserDataStore,
    extra_ref: i32,
    mt_ref: i32,
    /// Raw non-number, non-string truthy `severity` (upstream `to_severity` passes it through).
    severity_ref: i32,
}

impl StoredDiagnostic {
    fn new(bufnr: i32, namespace: i64) -> Self {
        Self {
            bufnr,
            namespace,
            lnum: 0,
            col: 0,
            end_lnum: 0,
            end_col: 0,
            severity: 1,
            message: StrSpan::NONE,
            message_ref: LUA_NOREF,
            source: StrSpan::NONE,
            source_ref: LUA_NOREF,
            code: DiagCode::None,
            tags: 0,
            tags_ref: LUA_NOREF,
            extmark_id: 0,
            user_data: UserDataStore::None,
            extra_ref: LUA_NOREF,
            mt_ref: LUA_NOREF,
            severity_ref: LUA_NOREF,
        }
    }
}

struct NamespaceStore {
    diags: Vec<StoredDiagnostic>,
    strings: Vec<u8>,
}

struct DiagnosticStore {
    owner_state: *mut State,
    bufs: BTreeMap<i32, BTreeMap<i64, NamespaceStore>>,
    live_refs: usize,
}

impl DiagnosticStore {
    fn new() -> Self {
        Self {
            owner_state: std::ptr::null_mut(),
            bufs: BTreeMap::new(),
            live_refs: 0,
        }
    }

    fn ensure_state(&mut self, state: *mut State) {
        if self.owner_state.is_null() {
            self.owner_state = state;
        } else if self.owner_state != state {
            self.bufs.clear();
            self.live_refs = 0;
            self.owner_state = state;
        }
    }

    fn unref_one(&mut self, lua: LuaStack, r: &mut i32) {
        if *r != LUA_NOREF {
            lua.unref_registry(LUA_REGISTRYINDEX, *r);
            *r = LUA_NOREF;
            self.live_refs = self.live_refs.saturating_sub(1);
        }
    }

    fn unref_diag(&mut self, lua: LuaStack, d: &mut StoredDiagnostic) {
        self.unref_one(lua, &mut d.message_ref);
        self.unref_one(lua, &mut d.source_ref);
        if let DiagCode::Ref(mut r) = d.code {
            self.unref_one(lua, &mut r);
            d.code = DiagCode::None;
        }
        self.unref_one(lua, &mut d.tags_ref);
        match &mut d.user_data {
            UserDataStore::None | UserDataStore::LspParsed { .. } => {}
            UserDataStore::Ref(r) | UserDataStore::LspRef(r) => {
                let mut tmp = *r;
                self.unref_one(lua, &mut tmp);
                d.user_data = UserDataStore::None;
            }
        }
        self.unref_one(lua, &mut d.extra_ref);
        self.unref_one(lua, &mut d.mt_ref);
        self.unref_one(lua, &mut d.severity_ref);
    }

    fn unref_vec(&mut self, lua: LuaStack, vec: &mut Vec<StoredDiagnostic>) {
        for d in vec.iter_mut() {
            self.unref_diag(lua, d);
        }
        vec.clear();
    }

    fn make_ref(&mut self, lua: LuaStack) -> i32 {
        let r = lua.ref_registry(LUA_REGISTRYINDEX);
        if r != LUA_NOREF {
            self.live_refs += 1;
        }
        r
    }
}

#[derive(Clone, Copy)]
struct DiagHookState {
    bufnr: i32,
    namespace: i64,
    skip_id: i64,
    mat_fn_ref: i32,
}

thread_local! {
    static STORE: RefCell<DiagnosticStore> = RefCell::new(DiagnosticStore::new());
    /// Active zero-C-marshal `DiagnosticChanged` dispatch state.
    static DIAG_CHANGED_HOOK: Cell<Option<DiagHookState>> = const { Cell::new(None) };
}

pub(super) struct DiagHookGuard {
    prev: Option<DiagHookState>,
    state: *mut State,
    owned_ref: i32,
}

impl Drop for DiagHookGuard {
    fn drop(&mut self) {
        DIAG_CHANGED_HOOK.with(|c| c.set(self.prev));
        if self.owned_ref != LUA_NOREF && !self.state.is_null() {
            // SAFETY: `self.state` is the live Lua state that created `self.owned_ref` in
            // `exec_diag_changed` on this same call frame.
            unsafe {
                luaL_unref(self.state, LUA_REGISTRYINDEX, self.owned_ref);
            }
            self.owned_ref = LUA_NOREF;
        }
    }
}

#[inline]
pub(super) fn has_diag_changed_hook() -> bool {
    DIAG_CHANGED_HOOK.with(|c| c.get().is_some())
}

/// Temporarily suspends any active `DiagnosticChanged` hook across a callback invocation
/// so nested autocmds or re-entrant `vim.diagnostic.set()` calls never collide with the outer
/// event dispatch. Restores the previous hook automatically on return or unwind.
pub(super) fn suspend_diag_changed_hook() -> DiagHookGuard {
    let prev = DIAG_CHANGED_HOOK.with(|c| c.replace(None));
    DiagHookGuard {
        prev,
        state: std::ptr::null_mut(),
        owned_ref: LUA_NOREF,
    }
}

/// If a zero-C-marshal `DiagnosticChanged` dispatch is active and `tbl_idx` is its event table
/// (`event == "DiagnosticChanged"`, `buf == hook_buf`, `data == nil`, `id != skip_id`), injects
/// `tbl.data = { diagnostics = <fresh Lua tables> }` directly onto the Lua stack.
///
/// # Safety
/// Caller supplies a live Lua state and valid absolute stack index `tbl_idx`.
pub(super) unsafe fn maybe_inject_diag_changed_data(state: *mut State, tbl_idx: i32) {
    let Some(hook) = DIAG_CHANGED_HOOK.with(Cell::get) else {
        return;
    };
    // SAFETY: Caller supplies a live Lua state and valid absolute stack index `tbl_idx`.
    unsafe {
        if lua_type(state, tbl_idx) != LUA_TTABLE {
            return;
        }
        let base = lua_gettop(state);
        if hook.skip_id > 0 {
            lua_getfield(state, tbl_idx, c"id".as_ptr().cast());
            let is_skip = lua_type(state, -1) == LUA_TNUMBER
                && (lua_tointeger(state, -1) as i64) == hook.skip_id;
            lua_settop(state, base);
            if is_skip {
                return;
            }
        }

        lua_getfield(state, tbl_idx, c"event".as_ptr().cast());
        let is_diag_ev =
            lua_type(state, -1) == LUA_TSTRING && lua_bytes(state, -1) == b"DiagnosticChanged";
        lua_settop(state, base);
        if !is_diag_ev {
            return;
        }

        lua_getfield(state, tbl_idx, c"buf".as_ptr().cast());
        let is_same_buf =
            lua_type(state, -1) == LUA_TNUMBER && (lua_tointeger(state, -1) as i32) == hook.bufnr;
        lua_settop(state, base);
        if !is_same_buf {
            return;
        }

        lua_getfield(state, tbl_idx, c"data".as_ptr().cast());
        let has_data = lua_type(state, -1) != LUA_TNIL;
        lua_settop(state, base);
        if has_data {
            return;
        }

        // Fast path: invoke LuaJIT-compiled template cloner when available.
        if hook.mat_fn_ref != LUA_NOREF {
            let _suspend = suspend_diag_changed_hook();
            lua_rawgeti(state, LUA_REGISTRYINDEX, hook.mat_fn_ref);
            if lua_pcall(state, 0, 1, 0) == 0 && lua_type(state, -1) == LUA_TTABLE {
                let diags_tbl = lua_gettop(state);
                lua_createtable(state, 0, 1);
                lua_pushvalue(state, diags_tbl);
                lua_setfield(state, -2, c"diagnostics".as_ptr().cast());
                lua_setfield(state, tbl_idx, c"data".as_ptr().cast());
                lua_settop(state, base);
                return;
            }
            lua_settop(state, base);
        }

        // Fallback: materialize fresh `{ diagnostics = [...] }` directly from the Rust store.
        let keys = push_key_slots(state);
        let cap: usize = STORE.with(|cell| {
            cell.borrow()
                .bufs
                .get(&hook.bufnr)
                .and_then(|m| m.get(&hook.namespace))
                .map_or(0, |ns_store| ns_store.diags.len())
        });
        lua_createtable(state, cap.min(i32::MAX as usize) as i32, 0);
        let diags_tbl = lua_gettop(state);

        let res: Result<(), String> = STORE.with(|cell| {
            let store = cell.borrow();
            if let Some(ns_map) = store.bufs.get(&hook.bufnr)
                && let Some(ns_store) = ns_map.get(&hook.namespace)
            {
                for (idx, d) in ns_store.diags.iter().enumerate() {
                    push_stored_diagnostic(state, d, &ns_store.strings, &keys, None, true)?;
                    lua_rawseti(state, diags_tbl, (idx + 1) as i32);
                }
            }
            Ok(())
        });

        if res.is_err() {
            lua_settop(state, base);
            return;
        }

        lua_createtable(state, 0, 1);
        lua_pushvalue(state, diags_tbl);
        lua_setfield(state, -2, c"diagnostics".as_ptr().cast());
        lua_setfield(state, tbl_idx, c"data".as_ptr().cast());
        lua_settop(state, base);
    }
}

/// Register diagnostic store and semantic-tokens batch functions on `vim.rvim`.
///
/// # Safety
/// Caller supplies a live Lua state with the `vim` table at the top of the stack.
pub(super) unsafe fn register(state: *mut State) {
    // SAFETY: Caller supplies a live Lua state with `vim` table on top.
    // All stack pushes are balanced before returning.
    unsafe {
        lua_getfield(state, -1, c"rvim".as_ptr().cast());
        if lua_type(state, -1) != LUA_TTABLE {
            lua_settop(state, -2);
            lua_createtable(state, 0, 16);
            lua_pushvalue(state, -1);
            lua_setfield(state, -3, c"rvim".as_ptr().cast());
        }

        let funcs: &[(
            &std::ffi::CStr,
            unsafe extern "C-unwind" fn(*mut State) -> i32,
        )] = &[
            (c"diag_set", diag_set),
            (c"lsp_diag_set", lsp_diag_set),
            (c"diag_set_extmark_ids", diag_set_extmark_ids),
            (c"diag_place_extmarks", diag_place_extmarks),
            (c"diag_show_bulk", diag_show_bulk),
            (c"diag_get", diag_get),
            (c"diag_count", diag_count),
            (c"diag_clear", diag_clear),
            (c"diag_has", diag_has),
            (c"diag_buffers", diag_buffers),
            (c"diag_namespaces", diag_namespaces),
            (c"diag_count_sources", diag_count_sources),
            (c"diag_ref_count", diag_ref_count),
            (c"exec_diag_changed", exec_diag_changed),
            (c"validate_semantic_tokens", validate_semantic_tokens),
            (c"apply_semantic_tokens", apply_semantic_tokens),
            (c"diag_parse_publish_async", diag_parse_publish_async),
            (c"diag_poll_parsed", diag_poll_parsed),
            (c"diag_commit_parsed", diag_commit_parsed),
            (c"diag_drop_parsed", diag_drop_parsed),
            (c"lsp_parse_json_async", lsp_parse_json_async),
            (c"lsp_poll_json", lsp_poll_json),
            (c"lsp_take_parsed_json", lsp_take_parsed_json),
            (c"lsp_drop_parsed_json", lsp_drop_parsed_json),
            (c"fuzzy_score_lsp_items", fuzzy_score_lsp_items),
        ];
        for &(name, func) in funcs {
            lua_pushcclosure(state, func, 0);
            lua_setfield(state, -2, name.as_ptr().cast());
        }
        lua_settop(state, -2);
    }
}

fn exact_i32_severity(num: f64) -> Option<i32> {
    if num.is_finite() && num.fract() == 0.0 && num >= i32::MIN as f64 && num <= i32::MAX as f64 {
        Some(num as i32)
    } else {
        None
    }
}

fn parse_severity_str(s: &[u8]) -> Option<i32> {
    if s.eq_ignore_ascii_case(b"ERROR") || s.eq_ignore_ascii_case(b"E") {
        Some(1)
    } else if s.eq_ignore_ascii_case(b"WARN") || s.eq_ignore_ascii_case(b"W") {
        Some(2)
    } else if s.eq_ignore_ascii_case(b"INFO") || s.eq_ignore_ascii_case(b"I") {
        Some(3)
    } else if s.eq_ignore_ascii_case(b"HINT") || s.eq_ignore_ascii_case(b"N") {
        Some(4)
    } else {
        None
    }
}

/// Lua type name for `lua_type()` codes, as produced by `type()` / `vim.validate`.
fn lua_type_name(t: i32) -> &'static str {
    match t {
        LUA_TNIL => "nil",
        LUA_TBOOLEAN => "boolean",
        LUA_TLIGHTUSERDATA | LUA_TUSERDATA => "userdata",
        LUA_TNUMBER => "number",
        LUA_TSTRING => "string",
        LUA_TTABLE => "table",
        6 => "function",
        LUA_TTHREAD => "thread",
        _ => "cdata",
    }
}

fn parse_encoding_bytes(s: &[u8]) -> Option<OffsetEncoding> {
    match s {
        b"utf-8" => Some(OffsetEncoding::Utf8),
        b"utf-16" => Some(OffsetEncoding::Utf16),
        b"utf-32" => Some(OffsetEncoding::Utf32),
        _ => None,
    }
}

unsafe fn lua_bytes<'a>(state: *mut State, idx: i32) -> &'a [u8] {
    // SAFETY: Caller guarantees `idx` holds a Lua string rooted on the stack for `'a`.
    unsafe {
        let mut len = 0usize;
        let ptr = lua_tolstring(state, idx, &mut len);
        if ptr.is_null() || len == 0 {
            &[]
        } else {
            slice::from_raw_parts(ptr, len)
        }
    }
}

const SEEN_LNUM: u16 = 1 << 0;
const SEEN_COL: u16 = 1 << 1;
const SEEN_END_LNUM: u16 = 1 << 2;
const SEEN_END_COL: u16 = 1 << 3;
const SEEN_SEVERITY: u16 = 1 << 4;
const SEEN_MESSAGE: u16 = 1 << 5;
const SEEN_SOURCE: u16 = 1 << 6;
const SEEN_CODE: u16 = 1 << 7;
const SEEN_TAGS: u16 = 1 << 8;
const SEEN_USER_DATA: u16 = 1 << 9;

/// Applies a single known diagnostic field whose value is at the top of the Lua stack (`-1`).
/// Returns `Ok(true)` if handled as a known field, `Ok(false)` if it should be preserved as an
/// extra key, or `Err(msg)` on validation failure. Leaves stack height unchanged.
#[allow(clippy::too_many_arguments)]
unsafe fn apply_diag_known_field(
    state: *mut State,
    store: &mut DiagnosticStore,
    arena: &mut Vec<u8>,
    last_src: &mut StrSpan,
    d: &mut StoredDiagnostic,
    seen: &mut u16,
    kbytes: &[u8],
) -> Result<bool, String> {
    // SAFETY: Caller guarantees `state` is live, value is at `-1`, and `store` belongs to `state`.
    unsafe {
        let vtype = lua_type(state, -1);
        match kbytes {
            b"lnum" => {
                if vtype == LUA_TNIL {
                    return Ok(true);
                }
                if vtype != LUA_TNUMBER {
                    return Err(format!(
                        "diagnostic.lnum: expected number, got {}",
                        lua_type_name(vtype)
                    ));
                }
                d.lnum = lua_tonumber(state, -1) as i32;
                *seen |= SEEN_LNUM;
                Ok(true)
            }
            b"col" => {
                if vtype == LUA_TNUMBER {
                    d.col = lua_tonumber(state, -1) as i32;
                    *seen |= SEEN_COL;
                    Ok(true)
                } else {
                    Ok(vtype == LUA_TNIL)
                }
            }
            b"end_lnum" => {
                if vtype == LUA_TNUMBER {
                    d.end_lnum = lua_tonumber(state, -1) as i32;
                    *seen |= SEEN_END_LNUM;
                    Ok(true)
                } else {
                    Ok(vtype == LUA_TNIL)
                }
            }
            b"end_col" => {
                if vtype == LUA_TNUMBER {
                    d.end_col = lua_tonumber(state, -1) as i32;
                    *seen |= SEEN_END_COL;
                    Ok(true)
                } else {
                    Ok(vtype == LUA_TNIL)
                }
            }
            b"severity" => {
                *seen |= SEEN_SEVERITY;
                match vtype {
                    LUA_TNIL => d.severity = 1,
                    LUA_TNUMBER => {
                        let num = lua_tonumber(state, -1);
                        if let Some(sev) = exact_i32_severity(num) {
                            d.severity = sev;
                        } else {
                            lua_pushvalue(state, -1);
                            d.severity_ref = store.make_ref(LuaStack::from_raw(state));
                            d.severity = 0;
                        }
                    }
                    LUA_TSTRING => {
                        let sb = lua_bytes(state, -1);
                        if let Some(sev) = parse_severity_str(sb) {
                            d.severity = sev;
                        } else {
                            let bad = String::from_utf8_lossy(sb).into_owned();
                            return Err(format!("Invalid severity: {bad}"));
                        }
                    }
                    // Upstream: `d.severity and to_severity(d.severity) or ERROR`; `false` maps
                    // to ERROR and other values pass through unchanged.
                    LUA_TBOOLEAN if lua_toboolean(state, -1) == 0 => d.severity = 1,
                    _ => {
                        lua_pushvalue(state, -1);
                        d.severity_ref = store.make_ref(LuaStack::from_raw(state));
                        d.severity = 0;
                    }
                }
                Ok(true)
            }
            b"message" => {
                *seen |= SEEN_MESSAGE;
                if vtype == LUA_TSTRING {
                    d.message = arena_push(arena, lua_bytes(state, -1));
                } else if vtype != LUA_TNIL {
                    lua_pushvalue(state, -1);
                    d.message_ref = store.make_ref(LuaStack::from_raw(state));
                }
                Ok(true)
            }
            b"source" => {
                *seen |= SEEN_SOURCE;
                if vtype == LUA_TSTRING {
                    d.source = arena_push_dedup(arena, lua_bytes(state, -1), last_src);
                } else if vtype != LUA_TNIL {
                    lua_pushvalue(state, -1);
                    d.source_ref = store.make_ref(LuaStack::from_raw(state));
                }
                Ok(true)
            }
            b"code" => {
                *seen |= SEEN_CODE;
                match vtype {
                    LUA_TNUMBER => {
                        let n = lua_tonumber(state, -1);
                        let i = n as i64;
                        if (i as f64) == n {
                            d.code = DiagCode::Int(i);
                        } else {
                            lua_pushvalue(state, -1);
                            d.code = DiagCode::Ref(store.make_ref(LuaStack::from_raw(state)));
                        }
                    }
                    LUA_TSTRING => {
                        d.code = DiagCode::Span(arena_push(arena, lua_bytes(state, -1)));
                    }
                    LUA_TNIL => {}
                    _ => {
                        lua_pushvalue(state, -1);
                        d.code = DiagCode::Ref(store.make_ref(LuaStack::from_raw(state)));
                    }
                }
                Ok(true)
            }
            b"_tags" => {
                *seen |= SEEN_TAGS;
                if vtype == LUA_TTABLE {
                    let tags_tbl = lua_gettop(state);
                    let mut bits = 0u8;
                    let mut simple = is_plain_table(state, tags_tbl);
                    if simple {
                        lua_pushnil(state);
                        while lua_next(state, tags_tbl) != 0 {
                            if lua_type(state, -2) == LUA_TSTRING
                                && lua_type(state, -1) == LUA_TBOOLEAN
                            {
                                // Only `true` values are representable as bits; a `false`
                                // entry must round-trip through `get()`, so keep the table.
                                let tk = lua_bytes(state, -2);
                                let tv = lua_toboolean(state, -1) != 0;
                                if tv && tk == b"deprecated" {
                                    bits |= TAG_DEPRECATED;
                                } else if tv && tk == b"unnecessary" {
                                    bits |= TAG_UNNECESSARY;
                                } else {
                                    simple = false;
                                }
                            } else {
                                simple = false;
                            }
                            lua_settop(state, -2);
                            if !simple {
                                lua_settop(state, -2);
                                break;
                            }
                        }
                    }
                    if simple {
                        d.tags = bits;
                    } else {
                        lua_pushvalue(state, tags_tbl);
                        d.tags_ref = store.make_ref(LuaStack::from_raw(state));
                    }
                } else if vtype != LUA_TNIL {
                    lua_pushvalue(state, -1);
                    d.tags_ref = store.make_ref(LuaStack::from_raw(state));
                }
                Ok(true)
            }
            b"user_data" => {
                *seen |= SEEN_USER_DATA;
                if vtype != LUA_TNIL {
                    lua_pushvalue(state, -1);
                    d.user_data = UserDataStore::Ref(store.make_ref(LuaStack::from_raw(state)));
                }
                Ok(true)
            }
            b"bufnr" | b"namespace" | b"_extmark_id" => Ok(true),
            _ => Ok(false),
        }
    }
}

/// Parses a single Lua diagnostic table at `tbl_idx` into `StoredDiagnostic`, appending string
/// bytes into `arena`.
unsafe fn parse_diagnostic_table(
    state: *mut State,
    store: &mut DiagnosticStore,
    arena: &mut Vec<u8>,
    last_src: &mut StrSpan,
    bufnr: i32,
    namespace: i64,
    tbl_idx: i32,
) -> Result<StoredDiagnostic, String> {
    // SAFETY: Caller guarantees `tbl_idx` is an absolute stack index pointing to a Lua table
    // and `store` belongs to `state`. Stack height is restored before returning.
    unsafe {
        let base_top = lua_gettop(state);
        let mut d = StoredDiagnostic::new(bufnr, namespace);
        let mut seen: u16 = 0;
        let mut has_extra = false;

        if lua_getmetatable(state, tbl_idx) != 0 {
            d.mt_ref = store.make_ref(LuaStack::from_raw(state));
        }

        lua_pushnil(state);
        while lua_next(state, tbl_idx) != 0 {
            let ktype = lua_type(state, -2);
            let is_known = if ktype == LUA_TSTRING {
                let kbytes = lua_bytes(state, -2);
                match apply_diag_known_field(
                    state, store, arena, last_src, &mut d, &mut seen, kbytes,
                ) {
                    Ok(known) => known,
                    Err(e) => {
                        lua_settop(state, base_top);
                        store.unref_diag(LuaStack::from_raw(state), &mut d);
                        return Err(e);
                    }
                }
            } else {
                false
            };

            if !is_known {
                if !has_extra {
                    lua_createtable(state, 0, 2);
                    d.extra_ref = store.make_ref(LuaStack::from_raw(state));
                    has_extra = true;
                }
                lua_rawgeti(state, LUA_REGISTRYINDEX, d.extra_ref);
                lua_pushvalue(state, -3);
                lua_pushvalue(state, -3);
                lua_rawset(state, -3);
                lua_settop(state, -2);
            }

            lua_settop(state, -2);
        }

        // When the diagnostic table has a metatable, resolve any known fields not present as raw
        // keys through `lua_getfield` so `__index` tables/functions work identically to Neovim.
        if d.mt_ref != LUA_NOREF {
            const MT_FIELDS: &[(u16, &std::ffi::CStr, &[u8])] = &[
                (SEEN_LNUM, c"lnum", b"lnum"),
                (SEEN_COL, c"col", b"col"),
                (SEEN_END_LNUM, c"end_lnum", b"end_lnum"),
                (SEEN_END_COL, c"end_col", b"end_col"),
                (SEEN_SEVERITY, c"severity", b"severity"),
                (SEEN_MESSAGE, c"message", b"message"),
                (SEEN_SOURCE, c"source", b"source"),
                (SEEN_CODE, c"code", b"code"),
                (SEEN_TAGS, c"_tags", b"_tags"),
                (SEEN_USER_DATA, c"user_data", b"user_data"),
            ];
            for &(flag, cname, kbytes) in MT_FIELDS {
                if seen & flag != 0 {
                    continue;
                }
                lua_getfield(state, tbl_idx, cname.as_ptr().cast());
                if lua_type(state, -1) != LUA_TNIL
                    && let Err(e) = apply_diag_known_field(
                        state, store, arena, last_src, &mut d, &mut seen, kbytes,
                    )
                {
                    lua_settop(state, base_top);
                    store.unref_diag(LuaStack::from_raw(state), &mut d);
                    return Err(e);
                }
                lua_settop(state, base_top);
            }
        }

        lua_settop(state, base_top);

        if seen & SEEN_LNUM == 0 {
            store.unref_diag(LuaStack::from_raw(state), &mut d);
            return Err("diagnostic.lnum: expected number, got nil".to_owned());
        }
        if seen & SEEN_COL == 0 {
            d.col = 0;
        }
        if seen & SEEN_END_LNUM == 0 {
            d.end_lnum = d.lnum;
        }
        if seen & SEEN_END_COL == 0 {
            d.end_col = d.col;
        }
        Ok(d)
    }
}

#[inline]
fn is_plain_table_lua(lua: LuaStack, idx: i32) -> bool {
    if lua.type_at(idx) != LUA_TTABLE {
        return false;
    }
    if lua.get_metatable(idx) {
        lua.set_top(-2);
        return false;
    }
    true
}

#[inline]
fn table_geti_lua(lua: LuaStack, tbl_idx: i32, i: i32, plain: bool) {
    if plain {
        lua.raw_geti(tbl_idx, i);
    } else {
        lua.push_integer(i as isize);
        lua.get_table(tbl_idx);
    }
}

/// Returns `true` iff the value at `idx` is a Lua table with no metatable.
/// Leaves the Lua stack height unchanged.
#[inline]
unsafe fn is_plain_table(state: *mut State, idx: i32) -> bool {
    // SAFETY: Caller guarantees `state` is a live `lua_State*` and `idx` is a valid stack index.
    let lua = unsafe { LuaStack::from_raw(state) };
    is_plain_table_lua(lua, idx)
}

/// Pushes `tbl[i]` onto the stack, using `lua_rawgeti` for plain tables and `lua_gettable`
/// when `tbl` has a metatable.
#[inline]
unsafe fn table_geti(state: *mut State, tbl_idx: i32, i: i32, plain: bool) {
    // SAFETY: Caller guarantees `state` is live and `tbl_idx` is a valid absolute table index.
    unsafe {
        if plain {
            lua_rawgeti(state, tbl_idx, i);
        } else {
            lua_pushinteger(state, i as isize);
            lua_gettable(state, tbl_idx);
        }
    }
}

/// Sets `tbl[key] = val` (popping key and value), using `lua_rawset` for plain tables and
/// `lua_settable` when `tbl` has a metatable.
#[inline]
unsafe fn table_set(state: *mut State, tbl_idx: i32, plain: bool) {
    // SAFETY: Caller guarantees `state` is live and `tbl_idx` points to a table with key/value on top.
    unsafe {
        if plain {
            lua_rawset(state, tbl_idx);
        } else {
            lua_settable(state, tbl_idx);
        }
    }
}

/// `vim.rvim.diag_set(bufnr, namespace, location_ns_or_nil, diagnostics_tbl, mutate_input)`
/// Returns `(ok, extmarks_placed, err_msg_or_nil)`.
unsafe extern "C-unwind" fn diag_set(state: *mut State) -> i32 {
    // SAFETY: Lua supplies `(bufnr, namespace, location_ns, diagnostics, mutate_input)`.
    unsafe {
        if lua_type(state, 1) != LUA_TNUMBER
            || lua_type(state, 2) != LUA_TNUMBER
            || lua_type(state, 4) != LUA_TTABLE
        {
            lua_pushboolean(state, 0);
            lua_pushboolean(state, 0);
            lua_pushnil(state);
            return 3;
        }
        let bufnr = lua_tointeger(state, 1) as i32;
        let namespace = lua_tointeger(state, 2) as i64;
        let location_ns = if lua_type(state, 3) == LUA_TNUMBER {
            Some(lua_tointeger(state, 3) as i64)
        } else {
            None
        };
        let mutate_input = lua_toboolean(state, 5) != 0;
        let count = lua_objlen(state, 4);

        let mut parsed = Vec::with_capacity(count);
        let mut strings = Vec::with_capacity(count.saturating_mul(32));
        let mut last_src = StrSpan::NONE;
        let mut coords = if location_ns.is_some() {
            Vec::with_capacity(count)
        } else {
            Vec::new()
        };

        let parse_res: Result<(), String> = STORE.with(|cell| {
            let mut store = cell.borrow_mut();
            store.ensure_state(state);
            let plain_list = is_plain_table(state, 4);
            for i in 1..=count {
                table_geti(state, 4, i as i32, plain_list);
                let etype = lua_type(state, -1);
                if etype != LUA_TTABLE {
                    lua_settop(state, -2);
                    store.unref_vec(LuaStack::from_raw(state), &mut parsed);
                    // Upstream `norm_diag` indexes `d.lnum` directly: strings index the string
                    // library (nil), everything else raises LuaJIT's index error.
                    return Err(if etype == LUA_TSTRING {
                        "diagnostic.lnum: expected number, got nil".to_owned()
                    } else {
                        format!(
                            "attempt to index local 'd' (a {} value)",
                            lua_type_name(etype)
                        )
                    });
                }
                let tbl_idx = lua_gettop(state);
                match parse_diagnostic_table(
                    state,
                    &mut store,
                    &mut strings,
                    &mut last_src,
                    bufnr,
                    namespace,
                    tbl_idx,
                ) {
                    Ok(d) => {
                        if location_ns.is_some() {
                            coords.push((d.lnum, d.col, Some(d.end_lnum), Some(d.end_col)));
                        }
                        parsed.push(d);
                    }
                    Err(e) => {
                        lua_settop(state, -2);
                        store.unref_vec(LuaStack::from_raw(state), &mut parsed);
                        return Err(e);
                    }
                }
                lua_settop(state, -2);
            }
            Ok(())
        });

        if let Err(err_msg) = parse_res {
            lua_pushboolean(state, 0);
            lua_pushboolean(state, 0);
            lua_pushlstring(state, err_msg.as_ptr(), err_msg.len());
            return 3;
        }

        let mut extmarks_placed = false;
        if let Some(loc_ns) = location_ns {
            if parsed.is_empty() {
                extmarks_placed = true;
            } else {
                let mut ids = Vec::with_capacity(parsed.len());
                if set_diag_location_extmarks(bufnr, loc_ns, &coords, &mut ids) {
                    for (d, &id) in parsed.iter_mut().zip(ids.iter()) {
                        d.extmark_id = id;
                    }
                    extmarks_placed = true;
                }
            }
        }

        if mutate_input && !parsed.is_empty() {
            let k_base = lua_gettop(state);
            lua_pushlstring(state, b"bufnr".as_ptr(), 5);
            lua_pushlstring(state, b"namespace".as_ptr(), 9);
            lua_pushlstring(state, b"severity".as_ptr(), 8);
            lua_pushlstring(state, b"col".as_ptr(), 3);
            lua_pushlstring(state, b"end_lnum".as_ptr(), 8);
            lua_pushlstring(state, b"end_col".as_ptr(), 7);
            lua_pushlstring(state, b"_extmark_id".as_ptr(), 11);
            let k_bufnr = k_base + 1;
            let k_ns = k_base + 2;
            let k_sev = k_base + 3;
            let k_col = k_base + 4;
            let k_elnum = k_base + 5;
            let k_ecol = k_base + 6;
            let k_eid = k_base + 7;

            let plain_list = is_plain_table(state, 4);
            for (idx, d) in parsed.iter().enumerate() {
                table_geti(state, 4, (idx + 1) as i32, plain_list);
                let plain_elem = d.mt_ref == LUA_NOREF;
                lua_pushvalue(state, k_bufnr);
                lua_pushinteger(state, d.bufnr as isize);
                table_set(state, -3, plain_elem);
                lua_pushvalue(state, k_ns);
                lua_pushinteger(state, d.namespace as isize);
                table_set(state, -3, plain_elem);
                lua_pushvalue(state, k_sev);
                if d.severity_ref != LUA_NOREF {
                    lua_rawgeti(state, LUA_REGISTRYINDEX, d.severity_ref);
                } else {
                    lua_pushinteger(state, d.severity as isize);
                }
                table_set(state, -3, plain_elem);
                lua_pushvalue(state, k_col);
                lua_pushinteger(state, d.col as isize);
                table_set(state, -3, plain_elem);
                lua_pushvalue(state, k_elnum);
                lua_pushinteger(state, d.end_lnum as isize);
                table_set(state, -3, plain_elem);
                lua_pushvalue(state, k_ecol);
                lua_pushinteger(state, d.end_col as isize);
                table_set(state, -3, plain_elem);
                if extmarks_placed && d.extmark_id != 0 {
                    lua_pushvalue(state, k_eid);
                    lua_pushinteger(state, d.extmark_id as isize);
                    table_set(state, -3, plain_elem);
                }
                lua_settop(state, -2);
            }
            lua_settop(state, k_base);
        }

        let mut is_simple = true;
        for d in &parsed {
            if d.mt_ref != LUA_NOREF
                || d.extra_ref != LUA_NOREF
                || d.message_ref != LUA_NOREF
                || d.source_ref != LUA_NOREF
                || matches!(d.code, DiagCode::Ref(_))
                || d.tags_ref != LUA_NOREF
                || d.severity_ref != LUA_NOREF
            {
                is_simple = false;
                break;
            }
        }
        // Any Lua-owned value may be unconvertible to an API `Object` (mixed or cyclic tables),
        // so `DiagnosticChanged` must convert the input exactly like upstream to raise the same error.
        let needs_convert = !is_simple
            || parsed
                .iter()
                .any(|d| matches!(d.user_data, UserDataStore::Ref(_)));

        let push_ids = is_simple && extmarks_placed && !parsed.is_empty();
        let ids_snapshot: Vec<u32> = if push_ids {
            parsed.iter().map(|d| d.extmark_id).collect()
        } else {
            Vec::new()
        };

        STORE.with(|cell| {
            let mut store = cell.borrow_mut();
            store.ensure_state(state);
            if let Some(ns_map) = store.bufs.get_mut(&bufnr)
                && let Some(mut old) = ns_map.remove(&namespace)
            {
                store.unref_vec(LuaStack::from_raw(state), &mut old.diags);
            }
            if parsed.is_empty() {
                if let Some(ns_map) = store.bufs.get(&bufnr)
                    && ns_map.is_empty()
                {
                    store.bufs.remove(&bufnr);
                }
            } else {
                store.bufs.entry(bufnr).or_default().insert(
                    namespace,
                    NamespaceStore {
                        diags: parsed,
                        strings,
                    },
                );
            }
        });

        lua_pushboolean(state, 1);
        lua_pushboolean(state, i32::from(extmarks_placed));
        lua_pushnil(state);
        lua_pushboolean(state, i32::from(is_simple));
        if push_ids {
            lua_createtable(state, ids_snapshot.len() as i32, 0);
            for (idx, &id) in ids_snapshot.iter().enumerate() {
                lua_pushinteger(state, id as isize);
                lua_rawseti(state, -2, (idx + 1) as i32);
            }
        } else {
            lua_pushnil(state);
        }
        lua_pushboolean(state, i32::from(needs_convert));
        6
    }
}

/// Fast path for `vim.lsp.diagnostic.on_publish_diagnostics`: converts LSP `lsp.Diagnostic[]`
/// directly into the Rust diagnostic store + location extmarks in one pass without allocating
/// intermediate Lua tables or buffer line strings.
///
/// `vim.rvim.lsp_diag_set(bufnr, namespace, location_ns_or_nil, lsp_diags_tbl, encoding_str)`
/// Returns `(ok, extmarks_placed)`. Returns `(false, false)` to trigger the Lua fallback.
unsafe extern "C-unwind" fn lsp_diag_set(state: *mut State) -> i32 {
    // SAFETY: Lua supplies `(bufnr, namespace, location_ns, lsp_diags, encoding)`.
    unsafe {
        if lua_type(state, 1) != LUA_TNUMBER
            || lua_type(state, 2) != LUA_TNUMBER
            || lua_type(state, 4) != LUA_TTABLE
            || lua_type(state, 5) != LUA_TSTRING
        {
            lua_pushboolean(state, 0);
            lua_pushboolean(state, 0);
            return 2;
        }
        let bufnr = lua_tointeger(state, 1) as i32;
        let namespace = lua_tointeger(state, 2) as i64;
        let location_ns = if lua_type(state, 3) == LUA_TNUMBER {
            Some(lua_tointeger(state, 3) as i64)
        } else {
            None
        };
        let Some(encoding) = parse_encoding_bytes(lua_bytes(state, 5)) else {
            lua_pushboolean(state, 0);
            lua_pushboolean(state, 0);
            return 2;
        };

        let count = lua_objlen(state, 4);
        let mut parsed = Vec::with_capacity(count);
        let mut strings = Vec::with_capacity(count.saturating_mul(32));
        let mut last_src = StrSpan::NONE;
        let mut raw_ranges = Vec::with_capacity(count);
        let mut is_simple_lsp = true;

        // Cache interned LSP key strings once to avoid 100k+ C-string hashes on 10k bursts.
        lua_checkstack(state, 24);
        let k_base = lua_gettop(state);
        let push_k = |b: &[u8]| -> i32 {
            lua_pushlstring(state, b.as_ptr(), b.len());
            lua_gettop(state)
        };
        let k_range = push_k(b"range");
        let k_start = push_k(b"start");
        let k_end = push_k(b"end");
        let k_line = push_k(b"line");
        let k_char = push_k(b"character");
        let k_message = push_k(b"message");
        let k_severity = push_k(b"severity");
        let k_source = push_k(b"source");
        let k_code = push_k(b"code");
        let k_tags = push_k(b"tags");

        let ok = STORE.with(|cell| {
            let mut store = cell.borrow_mut();
            store.ensure_state(state);
            let base = lua_gettop(state);
            // Fall back to Lua if the diagnostics list or any nested table has a metatable.
            if !is_plain_table(state, 4) {
                lua_settop(state, base);
                return false;
            }
            for i in 1..=count {
                lua_rawgeti(state, 4, i as i32);
                if !is_plain_table(state, -1) {
                    lua_settop(state, base);
                    store.unref_vec(LuaStack::from_raw(state), &mut parsed);
                    return false;
                }
                let diag_idx = lua_gettop(state);

                // range.start.{line, character} and range.end.{line, character}
                lua_pushvalue(state, k_range);
                lua_rawget(state, diag_idx);
                if !is_plain_table(state, -1) {
                    lua_settop(state, base);
                    store.unref_vec(LuaStack::from_raw(state), &mut parsed);
                    return false;
                }
                let range_idx = lua_gettop(state);

                lua_pushvalue(state, k_start);
                lua_rawget(state, range_idx);
                if !is_plain_table(state, -1) {
                    lua_settop(state, base);
                    store.unref_vec(LuaStack::from_raw(state), &mut parsed);
                    return false;
                }
                let start_idx = lua_gettop(state);
                lua_pushvalue(state, k_line);
                lua_rawget(state, start_idx);
                if lua_type(state, -1) != LUA_TNUMBER {
                    lua_settop(state, base);
                    store.unref_vec(LuaStack::from_raw(state), &mut parsed);
                    return false;
                }
                let start_line = lua_tonumber(state, -1) as i32;
                lua_settop(state, start_idx);
                lua_pushvalue(state, k_char);
                lua_rawget(state, start_idx);
                if lua_type(state, -1) != LUA_TNUMBER {
                    lua_settop(state, base);
                    store.unref_vec(LuaStack::from_raw(state), &mut parsed);
                    return false;
                }
                let start_char = lua_tonumber(state, -1) as i32;
                lua_settop(state, range_idx);

                lua_pushvalue(state, k_end);
                lua_rawget(state, range_idx);
                if !is_plain_table(state, -1) {
                    lua_settop(state, base);
                    store.unref_vec(LuaStack::from_raw(state), &mut parsed);
                    return false;
                }
                let end_idx = lua_gettop(state);
                lua_pushvalue(state, k_line);
                lua_rawget(state, end_idx);
                if lua_type(state, -1) != LUA_TNUMBER {
                    lua_settop(state, base);
                    store.unref_vec(LuaStack::from_raw(state), &mut parsed);
                    return false;
                }
                let end_line = lua_tonumber(state, -1) as i32;
                lua_settop(state, end_idx);
                lua_pushvalue(state, k_char);
                lua_rawget(state, end_idx);
                if lua_type(state, -1) != LUA_TNUMBER {
                    lua_settop(state, base);
                    store.unref_vec(LuaStack::from_raw(state), &mut parsed);
                    return false;
                }
                let end_char = lua_tonumber(state, -1) as i32;
                lua_settop(state, diag_idx);

                // message must be string on fast path
                lua_pushvalue(state, k_message);
                lua_rawget(state, diag_idx);
                if lua_type(state, -1) != LUA_TSTRING {
                    lua_settop(state, base);
                    store.unref_vec(LuaStack::from_raw(state), &mut parsed);
                    return false;
                }
                let msg_span = arena_push(&mut strings, lua_bytes(state, -1));
                lua_settop(state, diag_idx);

                let mut d = StoredDiagnostic::new(bufnr, namespace);
                d.lnum = start_line;
                d.end_lnum = end_line;
                d.message = msg_span;

                // severity
                lua_pushvalue(state, k_severity);
                lua_rawget(state, diag_idx);
                match lua_type(state, -1) {
                    LUA_TNIL => d.severity = 1,
                    LUA_TNUMBER => {
                        let num = lua_tonumber(state, -1);
                        if let Some(sev) = exact_i32_severity(num) {
                            d.severity = sev;
                        } else {
                            lua_pushvalue(state, -1);
                            d.severity_ref = store.make_ref(LuaStack::from_raw(state));
                            d.severity = 0;
                        }
                    }
                    LUA_TSTRING => {
                        let sb = lua_bytes(state, -1);
                        let sev = if sb == b"Error" {
                            Some(1)
                        } else if sb == b"Warning" {
                            Some(2)
                        } else if sb == b"Information" {
                            Some(3)
                        } else if sb == b"Hint" {
                            Some(4)
                        } else {
                            None
                        };
                        let Some(sev) = sev else {
                            lua_settop(state, base);
                            store.unref_vec(LuaStack::from_raw(state), &mut parsed);
                            return false;
                        };
                        d.severity = sev;
                    }
                    _ => {
                        lua_settop(state, base);
                        store.unref_vec(LuaStack::from_raw(state), &mut parsed);
                        return false;
                    }
                }
                lua_settop(state, diag_idx);

                // source
                lua_pushvalue(state, k_source);
                lua_rawget(state, diag_idx);
                if lua_type(state, -1) == LUA_TSTRING {
                    d.source = arena_push_dedup(&mut strings, lua_bytes(state, -1), &mut last_src);
                } else if lua_type(state, -1) != LUA_TNIL {
                    lua_pushvalue(state, -1);
                    d.source_ref = store.make_ref(LuaStack::from_raw(state));
                }
                lua_settop(state, diag_idx);

                // code
                lua_pushvalue(state, k_code);
                lua_rawget(state, diag_idx);
                match lua_type(state, -1) {
                    LUA_TNIL => {}
                    LUA_TSTRING => {
                        d.code = DiagCode::Span(arena_push(&mut strings, lua_bytes(state, -1)));
                    }
                    LUA_TNUMBER => {
                        let n = lua_tonumber(state, -1);
                        let iv = n as i64;
                        if (iv as f64) == n {
                            d.code = DiagCode::Int(iv);
                        } else {
                            lua_pushvalue(state, -1);
                            d.code = DiagCode::Ref(store.make_ref(LuaStack::from_raw(state)));
                        }
                    }
                    _ => {
                        lua_pushvalue(state, -1);
                        d.code = DiagCode::Ref(store.make_ref(LuaStack::from_raw(state)));
                    }
                }
                lua_settop(state, diag_idx);

                // tags
                lua_pushvalue(state, k_tags);
                lua_rawget(state, diag_idx);
                if lua_type(state, -1) == LUA_TTABLE {
                    let tags_idx = lua_gettop(state);
                    if !is_plain_table(state, tags_idx) {
                        lua_settop(state, base);
                        store.unref_diag(LuaStack::from_raw(state), &mut d);
                        store.unref_vec(LuaStack::from_raw(state), &mut parsed);
                        return false;
                    }
                    let tlen = lua_objlen(state, tags_idx);
                    for ti in 1..=tlen {
                        lua_rawgeti(state, tags_idx, ti as i32);
                        if lua_type(state, -1) != LUA_TNUMBER {
                            lua_settop(state, base);
                            store.unref_diag(LuaStack::from_raw(state), &mut d);
                            store.unref_vec(LuaStack::from_raw(state), &mut parsed);
                            return false;
                        }
                        match lua_tointeger(state, -1) {
                            1 => d.tags |= TAG_UNNECESSARY,
                            2 => d.tags |= TAG_DEPRECATED,
                            _ => {
                                lua_settop(state, base);
                                store.unref_diag(LuaStack::from_raw(state), &mut d);
                                store.unref_vec(LuaStack::from_raw(state), &mut parsed);
                                return false;
                            }
                        }
                        lua_settop(state, -2);
                    }
                } else if lua_type(state, -1) != LUA_TNIL {
                    lua_settop(state, base);
                    store.unref_diag(LuaStack::from_raw(state), &mut d);
                    store.unref_vec(LuaStack::from_raw(state), &mut parsed);
                    return false;
                }
                lua_settop(state, diag_idx);

                lua_pushvalue(state, diag_idx);
                d.user_data = UserDataStore::LspRef(store.make_ref(LuaStack::from_raw(state)));

                if is_simple_lsp {
                    // `diag_idx` is already verified plain (`is_plain_table`); verify only standard LSP fields.
                    lua_pushnil(state);
                    while lua_next(state, diag_idx) != 0 {
                        if lua_type(state, -2) != LUA_TSTRING {
                            is_simple_lsp = false;
                            lua_settop(state, diag_idx);
                            break;
                        }
                        let kb = lua_bytes(state, -2);
                        if !matches!(
                            kb,
                            b"range" | b"severity" | b"code" | b"source" | b"message" | b"tags"
                        ) {
                            is_simple_lsp = false;
                            lua_settop(state, diag_idx);
                            break;
                        }
                        lua_settop(state, -2);
                    }
                }

                raw_ranges.push((start_line, start_char, end_line, end_char));
                parsed.push(d);
                lua_settop(state, base);
            }
            true
        });

        lua_settop(state, k_base);

        if !ok {
            lua_pushboolean(state, 0);
            lua_pushboolean(state, 0);
            return 2;
        }

        let mut cols = Vec::with_capacity(parsed.len());
        if !resolve_lsp_ranges(bufnr, encoding, &raw_ranges, &mut cols) {
            STORE.with(|cell| {
                let mut store = cell.borrow_mut();
                store.unref_vec(LuaStack::from_raw(state), &mut parsed);
            });
            lua_pushboolean(state, 0);
            lua_pushboolean(state, 0);
            return 2;
        }

        let mut coords = if location_ns.is_some() {
            Vec::with_capacity(parsed.len())
        } else {
            Vec::new()
        };
        for (d, &(scol, ecol)) in parsed.iter_mut().zip(cols.iter()) {
            d.col = scol;
            d.end_col = ecol;
            if location_ns.is_some() {
                coords.push((d.lnum, d.col, Some(d.end_lnum), Some(d.end_col)));
            }
        }

        let mut extmarks_placed = false;
        if let Some(loc_ns) = location_ns {
            if parsed.is_empty() {
                extmarks_placed = true;
            } else {
                let mut ids = Vec::with_capacity(parsed.len());
                if set_diag_location_extmarks(bufnr, loc_ns, &coords, &mut ids) {
                    for (d, &id) in parsed.iter_mut().zip(ids.iter()) {
                        d.extmark_id = id;
                    }
                    extmarks_placed = true;
                }
            }
        }

        let push_meta = is_simple_lsp && extmarks_placed && !parsed.is_empty();
        let meta_snapshot: Vec<(i32, i32, u32)> = if push_meta {
            parsed
                .iter()
                .map(|d| (d.col, d.end_col, d.extmark_id))
                .collect()
        } else {
            Vec::new()
        };

        STORE.with(|cell| {
            let mut store = cell.borrow_mut();
            store.ensure_state(state);
            if let Some(ns_map) = store.bufs.get_mut(&bufnr)
                && let Some(mut old) = ns_map.remove(&namespace)
            {
                store.unref_vec(LuaStack::from_raw(state), &mut old.diags);
            }
            if parsed.is_empty() {
                if let Some(ns_map) = store.bufs.get(&bufnr)
                    && ns_map.is_empty()
                {
                    store.bufs.remove(&bufnr);
                }
            } else {
                store.bufs.entry(bufnr).or_default().insert(
                    namespace,
                    NamespaceStore {
                        diags: parsed,
                        strings,
                    },
                );
            }
        });

        lua_pushboolean(state, 1);
        lua_pushboolean(state, i32::from(extmarks_placed));
        lua_pushboolean(state, i32::from(is_simple_lsp));
        if push_meta {
            lua_createtable(state, (meta_snapshot.len() * 3) as i32, 0);
            for (idx, &(scol, ecol, eid)) in meta_snapshot.iter().enumerate() {
                let base_i = (idx * 3) as i32;
                lua_pushinteger(state, scol as isize);
                lua_rawseti(state, -2, base_i + 1);
                lua_pushinteger(state, ecol as isize);
                lua_rawseti(state, -2, base_i + 2);
                lua_pushinteger(state, eid as isize);
                lua_rawseti(state, -2, base_i + 3);
            }
        } else {
            lua_pushnil(state);
        }
        4
    }
}

/// `vim.rvim.diag_set_extmark_ids(bufnr, namespace, ids_tbl)`
unsafe extern "C-unwind" fn diag_set_extmark_ids(state: *mut State) -> i32 {
    // SAFETY: Lua supplies `(bufnr, namespace, ids_tbl)`.
    unsafe {
        if lua_type(state, 1) != LUA_TNUMBER
            || lua_type(state, 2) != LUA_TNUMBER
            || lua_type(state, 3) != LUA_TTABLE
        {
            return 0;
        }
        let bufnr = lua_tointeger(state, 1) as i32;
        let namespace = lua_tointeger(state, 2) as i64;
        STORE.with(|cell| {
            let mut store = cell.borrow_mut();
            let plain_ids = is_plain_table(state, 3);
            if let Some(ns_map) = store.bufs.get_mut(&bufnr)
                && let Some(ns_store) = ns_map.get_mut(&namespace)
            {
                for (idx, d) in ns_store.diags.iter_mut().enumerate() {
                    table_geti(state, 3, (idx + 1) as i32, plain_ids);
                    if lua_type(state, -1) == LUA_TNUMBER {
                        d.extmark_id = lua_tointeger(state, -1) as u32;
                    }
                    lua_settop(state, -2);
                }
            }
        });
        0
    }
}

/// `vim.rvim.diag_place_extmarks(bufnr, namespace, location_ns) -> bool`
unsafe extern "C-unwind" fn diag_place_extmarks(state: *mut State) -> i32 {
    // SAFETY: Lua supplies `(bufnr, namespace, location_ns)`.
    unsafe {
        if lua_type(state, 1) != LUA_TNUMBER
            || lua_type(state, 2) != LUA_TNUMBER
            || lua_type(state, 3) != LUA_TNUMBER
        {
            lua_pushboolean(state, 0);
            return 1;
        }
        let bufnr = lua_tointeger(state, 1) as i32;
        let namespace = lua_tointeger(state, 2) as i64;
        let location_ns = lua_tointeger(state, 3) as i64;
        let ok = STORE.with(|cell| {
            let mut store = cell.borrow_mut();
            let Some(ns_map) = store.bufs.get_mut(&bufnr) else {
                return true;
            };
            let Some(ns_store) = ns_map.get_mut(&namespace) else {
                return true;
            };
            if ns_store.diags.is_empty() {
                return true;
            }
            let coords: Vec<(i32, i32, Option<i32>, Option<i32>)> = ns_store
                .diags
                .iter()
                .map(|d| (d.lnum, d.col, Some(d.end_lnum), Some(d.end_col)))
                .collect();
            let mut ids = Vec::with_capacity(ns_store.diags.len());
            if !set_diag_location_extmarks(bufnr, location_ns, &coords, &mut ids) {
                return false;
            }
            for (d, &id) in ns_store.diags.iter_mut().zip(ids.iter()) {
                d.extmark_id = id;
            }
            true
        });
        lua_pushboolean(state, i32::from(ok));
        1
    }
}

fn parse_hl_name_array(lua: LuaStack, tbl_idx: i32, field: &std::ffi::CStr) -> Option<[i32; 5]> {
    let mut ids = [0i32; 5];
    lua.get_field(tbl_idx, field);
    if lua.type_at(-1) != LUA_TTABLE {
        lua.set_top(-2);
        return Some(ids);
    }
    let arr = lua.get_top();
    let plain = is_plain_table_lua(lua, arr);
    for (sev, slot) in ids.iter_mut().enumerate().skip(1) {
        table_geti_lua(lua, arr, sev as i32, plain);
        if lua.type_at(-1) == LUA_TSTRING {
            let s = String::from_utf8_lossy(lua.bytes_at(-1));
            if !s.is_empty() {
                // SAFETY: `s` is a valid UTF-8 highlight group name string.
                let Some(id) = (unsafe { resolve_hl_group_by_name(&s) }) else {
                    lua.set_top(arr - 1);
                    return None;
                };
                *slot = id;
            }
        }
        lua.set_top(arr);
    }
    lua.set_top(arr - 1);
    Some(ids)
}

fn parse_u16_array(lua: LuaStack, tbl_idx: i32, field: &std::ffi::CStr, default: u16) -> [u16; 5] {
    let mut vals = [default; 5];
    lua.get_field(tbl_idx, field);
    if lua.type_at(-1) != LUA_TTABLE {
        lua.set_top(-2);
        return vals;
    }
    let arr = lua.get_top();
    let plain = is_plain_table_lua(lua, arr);
    for (sev, slot) in vals.iter_mut().enumerate().skip(1) {
        table_geti_lua(lua, arr, sev as i32, plain);
        if lua.type_at(-1) == LUA_TNUMBER {
            *slot = (lua.to_integer(-1).clamp(0, u16::MAX as isize)) as u16;
        }
        lua.set_top(arr);
    }
    lua.set_top(arr - 1);
    vals
}

fn parse_cstr_array(lua: LuaStack, tbl_idx: i32, field: &std::ffi::CStr) -> [Vec<u8>; 5] {
    let mut vals: [Vec<u8>; 5] = Default::default();
    lua.get_field(tbl_idx, field);
    if lua.type_at(-1) != LUA_TTABLE {
        lua.set_top(-2);
        return vals;
    }
    let arr = lua.get_top();
    let plain = is_plain_table_lua(lua, arr);
    for (sev, slot) in vals.iter_mut().enumerate().skip(1) {
        table_geti_lua(lua, arr, sev as i32, plain);
        if lua.type_at(-1) == LUA_TSTRING {
            let b = lua.bytes_at(-1);
            if !b.is_empty() {
                let mut v = Vec::with_capacity(b.len() + 1);
                v.extend_from_slice(b);
                v.push(0);
                *slot = v;
            }
        }
        lua.set_top(arr);
    }
    lua.set_top(arr - 1);
    vals
}

fn parse_vp_ranges(lua: LuaStack, idx: i32) -> Vec<(i32, i32)> {
    let mut ranges = Vec::new();
    if lua.type_at(idx) != LUA_TTABLE {
        return ranges;
    }
    let n = lua.obj_len(idx);
    let plain_outer = is_plain_table_lua(lua, idx);
    ranges.reserve(n);
    for i in 1..=n {
        table_geti_lua(lua, idx, i as i32, plain_outer);
        if lua.type_at(-1) == LUA_TTABLE {
            let r_tbl = lua.get_top();
            let plain_inner = is_plain_table_lua(lua, r_tbl);
            table_geti_lua(lua, r_tbl, 1, plain_inner);
            let lo = lua.to_integer(-1) as i32;
            table_geti_lua(lua, r_tbl, 2, plain_inner);
            let hi = lua.to_integer(-1) as i32;
            ranges.push((lo, hi));
        }
        lua.set_top(idx.max(lua.get_top() - 3));
    }
    ranges
}

#[inline]
fn lnum_in_vp_ranges(lnum: i32, ranges: &[(i32, i32)]) -> bool {
    ranges.iter().any(|&(lo, hi)| lnum >= lo && lnum <= hi)
}

/// Subtract `exclude` inclusive intervals from `[lo, hi]`, returning remaining uncovered spans.
fn subtract_ranges(lo: i32, hi: i32, exclude: &[(i32, i32)]) -> Vec<(i32, i32)> {
    let mut spans = vec![(lo, hi)];
    for &(elo, ehi) in exclude {
        if ehi < lo || elo > hi {
            continue;
        }
        let mut next = Vec::with_capacity(spans.len() + 1);
        for (slo, shi) in spans {
            if ehi < slo || elo > shi {
                next.push((slo, shi));
            } else {
                if elo > slo {
                    next.push((slo, elo - 1));
                }
                if ehi < shi {
                    next.push((ehi + 1, shi));
                }
            }
        }
        spans = next;
        if spans.is_empty() {
            break;
        }
    }
    spans
}

/// `vim.rvim.diag_show_bulk(bufnr, namespace, cfg_tbl, mode, cursor_idx, budget_ns, vp_ranges)`
///   `-> (ok, done, next_idx, has_offscreen)`
///
/// Applies built-in `underline` and/or `signs` extmarks directly from `DIAG_STORE` without
/// materializing Lua diagnostic tables:
/// - `mode == 0`: synchronous full apply
/// - `mode == 1`: viewport immediate apply (only items in `vp_ranges`); sets `has_offscreen`
/// - `mode == 2`: off-screen time-sliced apply starting at 0-based `cursor_idx` (skips `vp_ranges`)
/// - `mode == 3`: scroll viewport flush for items at index `>= cursor_idx` inside `vp_ranges`
unsafe extern "C-unwind" fn diag_show_bulk(state: *mut State) -> i32 {
    unsafe {
        if lua_type(state, 1) != LUA_TNUMBER
            || lua_type(state, 2) != LUA_TNUMBER
            || lua_type(state, 3) != LUA_TTABLE
            || lua_type(state, 4) != LUA_TNUMBER
        {
            lua_pushboolean(state, 0);
            lua_pushboolean(state, 1);
            lua_pushinteger(state, 0);
            lua_pushboolean(state, 0);
            return 4;
        }
        let bufnr = lua_tointeger(state, 1) as i32;
        let namespace = lua_tointeger(state, 2) as i64;
        let mode = lua_tointeger(state, 4) as i32;
        let cursor_idx = if lua_type(state, 5) == LUA_TNUMBER {
            (lua_tointeger(state, 5).max(0)) as usize
        } else {
            0
        };
        let budget_ns = if lua_type(state, 6) == LUA_TNUMBER {
            (lua_tointeger(state, 6).max(0)) as u64
        } else {
            3_000_000
        };
        let base = lua_gettop(state);
        let lua = LuaStack::from_raw(state);
        let vp_ranges = parse_vp_ranges(lua, 7);
        lua_settop(state, base);
        let skip_ranges = parse_vp_ranges(lua, 8);
        lua_settop(state, base);

        let severity_sort = {
            lua_getfield(state, 3, c"severity_sort".as_ptr().cast());
            let v = if lua_type(state, -1) == LUA_TNUMBER {
                lua_tointeger(state, -1) as i32
            } else {
                0
            };
            lua_settop(state, base);
            v
        };
        let location_ns = {
            lua_getfield(state, 3, c"location_ns".as_ptr().cast());
            let v = if lua_type(state, -1) == LUA_TNUMBER {
                Some(lua_tointeger(state, -1) as i64)
            } else {
                None
            };
            lua_settop(state, base);
            v
        };
        let sync_extmarks = {
            lua_getfield(state, 3, c"sync_extmarks".as_ptr().cast());
            let v = lua_type(state, -1) == LUA_TBOOLEAN && lua_toboolean(state, -1) != 0;
            lua_settop(state, base);
            v
        };

        let ul_spec = {
            lua_getfield(state, 3, c"ul_ns".as_ptr().cast());
            let ul_ns_opt = if lua_type(state, -1) == LUA_TNUMBER {
                Some(lua_tointeger(state, -1) as i64)
            } else {
                None
            };
            lua_settop(state, base);
            if let Some(ul_ns) = ul_ns_opt {
                lua_getfield(state, 3, c"ul_sev_mask".as_ptr().cast());
                let sev_mask = if lua_type(state, -1) == LUA_TNUMBER {
                    lua_tointeger(state, -1) as u8
                } else {
                    0b11110
                };
                lua_settop(state, base);
                let Some(hl_ids) = parse_hl_name_array(lua, 3, c"ul_hl") else {
                    lua_settop(state, base);
                    lua_pushboolean(state, 0);
                    lua_pushboolean(state, 1);
                    lua_pushinteger(state, 0);
                    lua_pushboolean(state, 0);
                    return 4;
                };
                let priorities = parse_u16_array(lua, 3, c"ul_prio", 200);
                let deprecated_hl_id =
                    resolve_hl_group_by_name("DiagnosticDeprecated").unwrap_or(0);
                let unnecessary_hl_id =
                    resolve_hl_group_by_name("DiagnosticUnnecessary").unwrap_or(0);
                Some(DiagUnderlineSpec {
                    ns: ul_ns,
                    sev_mask,
                    hl_ids,
                    deprecated_hl_id,
                    unnecessary_hl_id,
                    priorities,
                })
            } else {
                None
            }
        };

        let sign_spec = {
            lua_getfield(state, 3, c"sign_ns".as_ptr().cast());
            let sign_ns_opt = if lua_type(state, -1) == LUA_TNUMBER {
                Some(lua_tointeger(state, -1) as i64)
            } else {
                None
            };
            lua_settop(state, base);
            if let Some(sign_ns) = sign_ns_opt {
                lua_getfield(state, 3, c"sign_sev_mask".as_ptr().cast());
                let sev_mask = if lua_type(state, -1) == LUA_TNUMBER {
                    lua_tointeger(state, -1) as u8
                } else {
                    0b11110
                };
                lua_settop(state, base);
                let texts = parse_cstr_array(lua, 3, c"sign_text");
                let Some(sign_hl_ids) = parse_hl_name_array(lua, 3, c"sign_hl") else {
                    lua_settop(state, base);
                    lua_pushboolean(state, 0);
                    lua_pushboolean(state, 1);
                    lua_pushinteger(state, 0);
                    lua_pushboolean(state, 0);
                    return 4;
                };
                let Some(num_hl_ids) = parse_hl_name_array(lua, 3, c"sign_numhl") else {
                    lua_settop(state, base);
                    lua_pushboolean(state, 0);
                    lua_pushboolean(state, 1);
                    lua_pushinteger(state, 0);
                    lua_pushboolean(state, 0);
                    return 4;
                };
                let Some(line_hl_ids) = parse_hl_name_array(lua, 3, c"sign_linehl") else {
                    lua_settop(state, base);
                    lua_pushboolean(state, 0);
                    lua_pushboolean(state, 1);
                    lua_pushinteger(state, 0);
                    lua_pushboolean(state, 0);
                    return 4;
                };
                let priorities = parse_u16_array(lua, 3, c"sign_prio", 10);
                Some(DiagSignSpec {
                    ns: sign_ns,
                    sev_mask,
                    priorities,
                    texts,
                    sign_hl_ids,
                    num_hl_ids,
                    line_hl_ids,
                })
            } else {
                None
            }
        };

        if ul_spec.is_none() && sign_spec.is_none() {
            lua_pushboolean(state, 1);
            lua_pushboolean(state, 1);
            lua_pushinteger(state, 0);
            lua_pushboolean(state, 0);
            return 4;
        }

        let Some(line_count) = buf_loaded_line_count(bufnr) else {
            lua_pushboolean(state, 0);
            lua_pushboolean(state, 1);
            lua_pushinteger(state, 0);
            lua_pushboolean(state, 0);
            return 4;
        };
        let last_row = (line_count - 1).max(0);

        let mut ok = true;
        let mut done = true;
        let mut next_idx = 0usize;
        let mut has_offscreen = false;

        STORE.with(|cell| {
            let store = cell.borrow();
            let Some(ns_store) = store.bufs.get(&bufnr).and_then(|m| m.get(&namespace)) else {
                return;
            };
            let diags = &ns_store.diags;
            let total = diags.len();
            if total == 0 {
                return;
            }
            // Any diagnostic with custom Lua `tags_ref` falls back to Lua.
            if ul_spec.is_some() && diags.iter().any(|d| d.tags_ref != LUA_NOREF) {
                ok = false;
                return;
            }

            let mut live_pos: Vec<Option<LiveDiagPos>> = Vec::new();
            let has_live = if sync_extmarks && let Some(loc_ns) = location_ns {
                let ids: Vec<u32> = diags.iter().map(|d| d.extmark_id).collect();
                resolve_diag_location_extmarks(bufnr, loc_ns, &ids, &mut live_pos)
            } else {
                false
            };

            let resolve_item = |idx: usize, d: &StoredDiagnostic| -> Option<DiagShowItem> {
                // Deferred work resumed after an edit: upstream already rendered this item at
                // show time and the edit moved it exactly like the location extmark, including
                // collapsing (not removing) marks in deleted ranges.
                if has_live && let Some(Some(pos)) = live_pos.get(idx).copied() {
                    return Some(DiagShowItem {
                        lnum: pos.lnum,
                        col: pos.col,
                        end_lnum: pos.end_lnum,
                        end_col: pos.end_col,
                        severity: d.severity,
                        tags: d.tags,
                        allow_empty_ul: pos.collapsed && pos.col == pos.end_col,
                    });
                }
                Some(DiagShowItem {
                    lnum: d.lnum,
                    col: d.col,
                    end_lnum: d.end_lnum,
                    end_col: d.end_col,
                    severity: d.severity,
                    tags: d.tags,
                    allow_empty_ul: false,
                })
            };

            let clear_span = |slo: i32, shi: i32| {
                if let Some(uc) = ul_spec.as_ref() {
                    clear_diag_ns_range(bufnr, uc.ns, slo, shi);
                }
                if let Some(sc) = sign_spec.as_ref() {
                    clear_diag_ns_range(bufnr, sc.ns, slo, shi);
                }
            };

            let sort_items = |items: &mut [DiagShowItem]| match severity_sort {
                // `severity_sort = true` -> upstream `diagnostic_cmp(..., 'severity', true)` (descending)
                1 => items.sort_by(|a, b| {
                    (b.severity, b.lnum, b.col, b.end_lnum, b.end_col)
                        .cmp(&(a.severity, a.lnum, a.col, a.end_lnum, a.end_col))
                }),
                // `severity_sort = { reverse = true }` -> upstream `diagnostic_cmp(..., 'severity', false)` (ascending)
                2 => items.sort_by(|a, b| {
                    (a.severity, a.lnum, a.col, a.end_lnum, a.end_col)
                        .cmp(&(b.severity, b.lnum, b.col, b.end_lnum, b.end_col))
                }),
                _ => {}
            };

            match mode {
                0 => {
                    // Synchronous full apply (clear full namespace first)
                    clear_span(0, -1);
                    let mut items: Vec<DiagShowItem> = diags
                        .iter()
                        .enumerate()
                        .filter_map(|(idx, d)| resolve_item(idx, d))
                        .collect();
                    sort_items(&mut items);
                    ok = apply_diag_show_batch(bufnr, &items, ul_spec.as_ref(), sign_spec.as_ref());
                    done = true;
                    next_idx = line_count.max(0) as usize;
                }
                1 => {
                    if total <= 500 {
                        clear_span(0, -1);
                        let mut items: Vec<DiagShowItem> = diags
                            .iter()
                            .enumerate()
                            .filter_map(|(idx, d)| resolve_item(idx, d))
                            .collect();
                        sort_items(&mut items);
                        ok = apply_diag_show_batch(
                            bufnr,
                            &items,
                            ul_spec.as_ref(),
                            sign_spec.as_ref(),
                        );
                        done = true;
                        next_idx = line_count.max(0) as usize;
                        return;
                    }
                    // Viewport immediate apply: clear ONLY viewport ranges, then apply viewport items
                    for &(vlo, vhi) in &vp_ranges {
                        clear_span(vlo.max(0), vhi.min(last_row));
                    }
                    let mut vis = Vec::with_capacity(128);
                    for (idx, d) in diags.iter().enumerate() {
                        let Some(item) = resolve_item(idx, d) else {
                            continue;
                        };
                        let clamped = item.lnum.clamp(0, last_row);
                        if lnum_in_vp_ranges(clamped, &vp_ranges) {
                            vis.push(item);
                        } else {
                            has_offscreen = true;
                        }
                    }
                    if !vis.is_empty() {
                        sort_items(&mut vis);
                        ok = apply_diag_show_batch(
                            bufnr,
                            &vis,
                            ul_spec.as_ref(),
                            sign_spec.as_ref(),
                        );
                    }
                    // Ensure off-screen regions outside `vp_ranges` are cleared by mode=2 even
                    // when all new diagnostics fall inside the viewport (prevents ghost extmarks).
                    if !has_offscreen && !subtract_ranges(0, last_row, &vp_ranges).is_empty() {
                        has_offscreen = true;
                    }
                    done = !has_offscreen;
                    // `next_idx` is the 0-based line cursor for mode 2
                    next_idx = 0;
                }
                2 => {
                    // Time-sliced off-screen apply by line-range chunks (512 lines/chunk)
                    let t0 = Instant::now();
                    let mut row = cursor_idx as i32;
                    let mut chunk = Vec::with_capacity(256);
                    while row <= last_row {
                        let row_end = (row + 511).min(last_row);
                        let uncovered = subtract_ranges(row, row_end, &vp_ranges);
                        if !uncovered.is_empty() {
                            for &(slo, shi) in &uncovered {
                                clear_span(slo, shi);
                            }
                            chunk.clear();
                            for (idx, d) in diags.iter().enumerate() {
                                let Some(item) = resolve_item(idx, d) else {
                                    continue;
                                };
                                let clamped = item.lnum.clamp(0, last_row);
                                if lnum_in_vp_ranges(clamped, &uncovered) {
                                    chunk.push(item);
                                }
                            }
                            if !chunk.is_empty() {
                                sort_items(&mut chunk);
                                if !apply_diag_show_batch(
                                    bufnr,
                                    &chunk,
                                    ul_spec.as_ref(),
                                    sign_spec.as_ref(),
                                ) {
                                    ok = false;
                                    return;
                                }
                            }
                        }
                        row = row_end + 1;
                        if budget_ns > 0 && (t0.elapsed().as_nanos() as u64) >= budget_ns {
                            break;
                        }
                    }
                    if row > last_row {
                        // Clear any stale extmarks past EOF
                        clear_span(line_count, -1);
                    }
                    next_idx = row.max(0) as usize;
                    done = row > last_row;
                    has_offscreen = !done;
                }
                3 => {
                    // Scroll viewport flush: only lines >= cursor_idx and not in skip_ranges
                    let row_min = cursor_idx as i32;
                    let mut spans = Vec::new();
                    for &(vlo, vhi) in &vp_ranges {
                        let lo = vlo.max(row_min);
                        let hi = vhi.min(last_row);
                        if lo <= hi {
                            spans.extend(subtract_ranges(lo, hi, &skip_ranges));
                        }
                    }
                    if !spans.is_empty() {
                        for &(slo, shi) in &spans {
                            clear_span(slo, shi);
                        }
                        let mut vis = Vec::with_capacity(128);
                        for (idx, d) in diags.iter().enumerate() {
                            let Some(item) = resolve_item(idx, d) else {
                                continue;
                            };
                            let clamped = item.lnum.clamp(0, last_row);
                            if lnum_in_vp_ranges(clamped, &spans) {
                                vis.push(item);
                            }
                        }
                        if !vis.is_empty() {
                            sort_items(&mut vis);
                            ok = apply_diag_show_batch(
                                bufnr,
                                &vis,
                                ul_spec.as_ref(),
                                sign_spec.as_ref(),
                            );
                        }
                    }
                    done = false;
                    next_idx = cursor_idx;
                }
                _ => {
                    ok = false;
                }
            }
        });

        lua_pushboolean(state, i32::from(ok));
        lua_pushboolean(state, i32::from(done));
        lua_pushinteger(state, next_idx as isize);
        lua_pushboolean(state, i32::from(has_offscreen));
        4
    }
}

enum SeverityFilter {
    Any,
    Exact(i32),
    Range { min: i32, max: i32 },
    Set(Vec<i32>),
}

impl SeverityFilter {
    fn matches(&self, sev: i32) -> bool {
        match self {
            SeverityFilter::Any => true,
            SeverityFilter::Exact(v) => sev == *v,
            SeverityFilter::Range { min, max } => sev <= *min && sev >= *max,
            SeverityFilter::Set(list) => list.contains(&sev),
        }
    }

    fn matches_entry(&self, d: &StoredDiagnostic) -> bool {
        if d.severity_ref != LUA_NOREF {
            return matches!(self, SeverityFilter::Any);
        }
        self.matches(d.severity)
    }
}

struct QueryOpts {
    namespaces: Option<Vec<i64>>,
    lnum: Option<i32>,
    severity: SeverityFilter,
    enabled: Option<bool>,
}

fn parse_severity_val(lua: LuaStack, idx: i32) -> Result<Option<i32>, String> {
    match lua.type_at(idx) {
        LUA_TNIL => Ok(None),
        LUA_TNUMBER => Ok(Some(lua.to_number(idx) as i32)),
        LUA_TSTRING => {
            let sb = lua.bytes_at(idx);
            parse_severity_str(sb)
                .map(Some)
                .ok_or_else(|| format!("Invalid severity: {}", String::from_utf8_lossy(sb)))
        }
        _ => Err("Invalid severity".to_owned()),
    }
}

unsafe fn parse_query_opts(state: *mut State, opts_idx: i32) -> Result<QueryOpts, String> {
    // SAFETY: Caller supplies a live Lua state; `opts_idx` is nil or a table.
    unsafe {
        let mut q = QueryOpts {
            namespaces: None,
            lnum: None,
            severity: SeverityFilter::Any,
            enabled: None,
        };
        if lua_type(state, opts_idx) != LUA_TTABLE {
            return Ok(q);
        }
        let base = lua_gettop(state);

        lua_getfield(state, opts_idx, c"namespace".as_ptr().cast());
        match lua_type(state, -1) {
            LUA_TNUMBER => {
                q.namespaces = Some(vec![lua_tointeger(state, -1) as i64]);
            }
            LUA_TTABLE => {
                let ns_tbl = lua_gettop(state);
                let plain = is_plain_table(state, ns_tbl);
                let n = lua_objlen(state, ns_tbl);
                let mut v = Vec::with_capacity(n);
                for i in 1..=n {
                    if plain {
                        lua_rawgeti(state, ns_tbl, i as i32);
                    } else {
                        lua_pushinteger(state, i as isize);
                        crate::ffi::luajit::lua_gettable(state, ns_tbl);
                    }
                    if lua_type(state, -1) == LUA_TNUMBER {
                        v.push(lua_tointeger(state, -1) as i64);
                    }
                    lua_settop(state, -2);
                }
                q.namespaces = Some(v);
            }
            _ => {}
        }
        lua_settop(state, base);

        lua_getfield(state, opts_idx, c"lnum".as_ptr().cast());
        if lua_type(state, -1) == LUA_TNUMBER {
            q.lnum = Some(lua_tonumber(state, -1) as i32);
        }
        lua_settop(state, base);

        lua_getfield(state, opts_idx, c"enabled".as_ptr().cast());
        if lua_type(state, -1) != LUA_TNIL {
            q.enabled = Some(lua_toboolean(state, -1) != 0);
        }
        lua_settop(state, base);

        lua_getfield(state, opts_idx, c"severity".as_ptr().cast());
        let stype = lua_type(state, -1);
        if stype == LUA_TNUMBER || stype == LUA_TSTRING {
            if let Some(v) = parse_severity_val(LuaStack::from_raw(state), -1)? {
                q.severity = SeverityFilter::Exact(v);
            }
        } else if stype == LUA_TTABLE {
            let sev_tbl = lua_gettop(state);
            lua_getfield(state, sev_tbl, c"min".as_ptr().cast());
            let min_v = parse_severity_val(LuaStack::from_raw(state), -1)?;
            lua_settop(state, sev_tbl);
            lua_getfield(state, sev_tbl, c"max".as_ptr().cast());
            let max_v = parse_severity_val(LuaStack::from_raw(state), -1)?;
            lua_settop(state, sev_tbl);
            if min_v.is_some() || max_v.is_some() {
                q.severity = SeverityFilter::Range {
                    min: min_v.unwrap_or(4),
                    max: max_v.unwrap_or(1),
                };
            } else {
                let plain = is_plain_table(state, sev_tbl);
                let n = lua_objlen(state, sev_tbl);
                let mut set = Vec::with_capacity(n);
                for i in 1..=n {
                    if plain {
                        lua_rawgeti(state, sev_tbl, i as i32);
                    } else {
                        lua_pushinteger(state, i as isize);
                        crate::ffi::luajit::lua_gettable(state, sev_tbl);
                    }
                    if let Some(v) = parse_severity_val(LuaStack::from_raw(state), -1)? {
                        set.push(v);
                    }
                    lua_settop(state, -2);
                }
                q.severity = SeverityFilter::Set(set);
            }
        }
        lua_settop(state, base);
        Ok(q)
    }
}

unsafe fn push_deepcopy_value(
    state: *mut State,
    val_idx: i32,
    vim_nil_idx: i32,
    seen_idx: i32,
    depth: u32,
) -> Result<(), String> {
    // SAFETY: Caller supplies valid absolute stack indices on a live Lua state.
    unsafe {
        if lua_checkstack(state, 16) == 0 {
            return Err("Lua stack overflow during deepcopy".to_owned());
        }
        let vt = lua_type(state, val_idx);
        match vt {
            LUA_TTABLE => {
                // Lazily allocate a cycle-tracking `seen` table only once depth >= 4 so shallow
                // JSON/LSP tables avoid allocating and probing a per-diagnostic `seen` table.
                let mut local_seen = seen_idx;
                let mut created_seen = false;
                if local_seen == 0 && depth >= 4 {
                    lua_createtable(state, 0, 4);
                    local_seen = lua_gettop(state);
                    created_seen = true;
                }
                if local_seen != 0 {
                    lua_pushvalue(state, val_idx);
                    lua_rawget(state, local_seen);
                    if lua_type(state, -1) != LUA_TNIL {
                        if created_seen {
                            crate::ffi::luajit::lua_remove(state, local_seen);
                        }
                        return Ok(());
                    }
                    lua_settop(state, -2);
                }

                lua_createtable(state, 0, 4);
                let copy_idx = lua_gettop(state);

                if local_seen != 0 {
                    lua_pushvalue(state, val_idx);
                    lua_pushvalue(state, copy_idx);
                    lua_rawset(state, local_seen);
                }

                lua_pushnil(state);
                while lua_next(state, val_idx) != 0 {
                    let k_abs = lua_gettop(state) - 1;
                    let v_abs = lua_gettop(state);
                    // Fast path: scalar keys (strings/numbers/booleans) don't need recursive deepcopy.
                    let kt = lua_type(state, k_abs);
                    if kt == LUA_TSTRING || kt == LUA_TNUMBER || kt == LUA_TBOOLEAN {
                        lua_pushvalue(state, k_abs);
                    } else {
                        push_deepcopy_value(state, k_abs, vim_nil_idx, local_seen, depth + 1)?;
                    }
                    let vkt = lua_type(state, v_abs);
                    if vkt == LUA_TSTRING || vkt == LUA_TNUMBER || vkt == LUA_TBOOLEAN {
                        lua_pushvalue(state, v_abs);
                    } else {
                        push_deepcopy_value(state, v_abs, vim_nil_idx, local_seen, depth + 1)?;
                    }
                    lua_rawset(state, copy_idx);
                    lua_settop(state, k_abs);
                }

                if lua_getmetatable(state, val_idx) != 0 {
                    lua_setmetatable(state, copy_idx);
                }
                if created_seen {
                    crate::ffi::luajit::lua_remove(state, local_seen);
                }
                Ok(())
            }
            LUA_TUSERDATA | LUA_TLIGHTUSERDATA => {
                if vim_nil_idx != 0 && lua_rawequal(state, val_idx, vim_nil_idx) != 0 {
                    lua_pushvalue(state, vim_nil_idx);
                    Ok(())
                } else {
                    Err("Cannot deepcopy object of type userdata".to_owned())
                }
            }
            LUA_TTHREAD => Err("Cannot deepcopy object of type thread".to_owned()),
            _ => {
                lua_pushvalue(state, val_idx);
                Ok(())
            }
        }
    }
}

struct KeySlots {
    bufnr: i32,
    namespace: i32,
    lnum: i32,
    col: i32,
    end_lnum: i32,
    end_col: i32,
    severity: i32,
    message: i32,
    source: i32,
    code: i32,
    tags: i32,
    deprecated: i32,
    unnecessary: i32,
    extmark_id: i32,
    user_data: i32,
    lsp: i32,
    line: i32,
    character: i32,
    start: i32,
    end: i32,
    range: i32,
    lsp_tags: i32,
    vim_nil: i32,
}

unsafe fn push_key_slots(state: *mut State) -> KeySlots {
    // SAFETY: Caller supplies a live Lua state; caller restores stack top after use.
    unsafe {
        lua_checkstack(state, 44);
        let push_s = |b: &[u8]| -> i32 {
            lua_pushlstring(state, b.as_ptr(), b.len());
            lua_gettop(state)
        };
        let bufnr = push_s(b"bufnr");
        let namespace = push_s(b"namespace");
        let lnum = push_s(b"lnum");
        let col = push_s(b"col");
        let end_lnum = push_s(b"end_lnum");
        let end_col = push_s(b"end_col");
        let severity = push_s(b"severity");
        let message = push_s(b"message");
        let source = push_s(b"source");
        let code = push_s(b"code");
        let tags = push_s(b"_tags");
        let deprecated = push_s(b"deprecated");
        let unnecessary = push_s(b"unnecessary");
        let extmark_id = push_s(b"_extmark_id");
        let user_data = push_s(b"user_data");
        let lsp = push_s(b"lsp");
        let line = push_s(b"line");
        let character = push_s(b"character");
        let start = push_s(b"start");
        let end = push_s(b"end");
        let range = push_s(b"range");
        let lsp_tags = push_s(b"tags");

        lua_getfield(state, -10002, c"vim".as_ptr().cast());
        if lua_type(state, -1) == LUA_TTABLE {
            lua_getfield(state, -1, c"NIL".as_ptr().cast());
            crate::ffi::luajit::lua_remove(state, -2);
        } else {
            lua_settop(state, -2);
            lua_pushnil(state);
        }
        let vim_nil = lua_gettop(state);

        KeySlots {
            bufnr,
            namespace,
            lnum,
            col,
            end_lnum,
            end_col,
            severity,
            message,
            source,
            code,
            tags,
            deprecated,
            unnecessary,
            extmark_id,
            user_data,
            lsp,
            line,
            character,
            start,
            end,
            range,
            lsp_tags,
            vim_nil,
        }
    }
}

unsafe fn push_stored_diagnostic(
    state: *mut State,
    d: &StoredDiagnostic,
    arena: &[u8],
    keys: &KeySlots,
    clamp_max_line: Option<i32>,
    deepcopy_ud: bool,
) -> Result<(), String> {
    // SAFETY: Caller supplies a live Lua state and valid `keys` stack slots.
    unsafe {
        let mut lnum = d.lnum;
        let mut end_lnum = d.end_lnum;
        let mut col = d.col;
        let mut end_col = d.end_col;
        if let Some(max_line) = clamp_max_line
            && (lnum > max_line
                || end_lnum > max_line
                || lnum < 0
                || end_lnum < 0
                || col < 0
                || end_col < 0)
        {
            lnum = lnum.min(max_line).max(0);
            end_lnum = end_lnum.min(max_line).max(0);
            col = col.max(0);
            end_col = end_col.max(0);
        }

        lua_createtable(state, 0, 12);
        let tbl = lua_gettop(state);

        lua_pushvalue(state, keys.bufnr);
        lua_pushinteger(state, d.bufnr as isize);
        lua_rawset(state, tbl);

        lua_pushvalue(state, keys.namespace);
        lua_pushinteger(state, d.namespace as isize);
        lua_rawset(state, tbl);

        lua_pushvalue(state, keys.lnum);
        lua_pushinteger(state, lnum as isize);
        lua_rawset(state, tbl);

        lua_pushvalue(state, keys.col);
        lua_pushinteger(state, col as isize);
        lua_rawset(state, tbl);

        lua_pushvalue(state, keys.end_lnum);
        lua_pushinteger(state, end_lnum as isize);
        lua_rawset(state, tbl);

        lua_pushvalue(state, keys.end_col);
        lua_pushinteger(state, end_col as isize);
        lua_rawset(state, tbl);

        lua_pushvalue(state, keys.severity);
        if d.severity_ref != LUA_NOREF {
            lua_rawgeti(state, LUA_REGISTRYINDEX, d.severity_ref);
        } else {
            lua_pushinteger(state, d.severity as isize);
        }
        lua_rawset(state, tbl);

        if d.message.is_some() {
            let s = d.message.as_slice(arena);
            lua_pushvalue(state, keys.message);
            lua_pushlstring(state, s.as_ptr(), s.len());
            lua_rawset(state, tbl);
        } else if d.message_ref != LUA_NOREF {
            lua_pushvalue(state, keys.message);
            lua_rawgeti(state, LUA_REGISTRYINDEX, d.message_ref);
            if deepcopy_ud {
                let v_abs = lua_gettop(state);
                push_deepcopy_value(state, v_abs, keys.vim_nil, 0, 0)?;
                crate::ffi::luajit::lua_remove(state, v_abs);
            }
            lua_rawset(state, tbl);
        }

        if d.source.is_some() {
            let s = d.source.as_slice(arena);
            lua_pushvalue(state, keys.source);
            lua_pushlstring(state, s.as_ptr(), s.len());
            lua_rawset(state, tbl);
        } else if d.source_ref != LUA_NOREF {
            lua_pushvalue(state, keys.source);
            lua_rawgeti(state, LUA_REGISTRYINDEX, d.source_ref);
            if deepcopy_ud {
                let v_abs = lua_gettop(state);
                push_deepcopy_value(state, v_abs, keys.vim_nil, 0, 0)?;
                crate::ffi::luajit::lua_remove(state, v_abs);
            }
            lua_rawset(state, tbl);
        }

        match d.code {
            DiagCode::None => {}
            DiagCode::Int(iv) => {
                lua_pushvalue(state, keys.code);
                lua_pushinteger(state, iv as isize);
                lua_rawset(state, tbl);
            }
            DiagCode::Span(sp) => {
                let s = sp.as_slice(arena);
                lua_pushvalue(state, keys.code);
                lua_pushlstring(state, s.as_ptr(), s.len());
                lua_rawset(state, tbl);
            }
            DiagCode::Ref(r) => {
                lua_pushvalue(state, keys.code);
                lua_rawgeti(state, LUA_REGISTRYINDEX, r);
                if deepcopy_ud {
                    let v_abs = lua_gettop(state);
                    push_deepcopy_value(state, v_abs, keys.vim_nil, 0, 0)?;
                    crate::ffi::luajit::lua_remove(state, v_abs);
                }
                lua_rawset(state, tbl);
            }
        }

        if d.tags_ref != LUA_NOREF {
            lua_pushvalue(state, keys.tags);
            lua_rawgeti(state, LUA_REGISTRYINDEX, d.tags_ref);
            if deepcopy_ud {
                let v_abs = lua_gettop(state);
                push_deepcopy_value(state, v_abs, keys.vim_nil, 0, 0)?;
                crate::ffi::luajit::lua_remove(state, v_abs);
            }
            lua_rawset(state, tbl);
        } else if d.tags != 0 {
            lua_pushvalue(state, keys.tags);
            lua_createtable(state, 0, 2);
            if d.tags & TAG_DEPRECATED != 0 {
                lua_pushvalue(state, keys.deprecated);
                lua_pushboolean(state, 1);
                lua_rawset(state, -3);
            }
            if d.tags & TAG_UNNECESSARY != 0 {
                lua_pushvalue(state, keys.unnecessary);
                lua_pushboolean(state, 1);
                lua_rawset(state, -3);
            }
            lua_rawset(state, tbl);
        }

        if d.extmark_id != 0 {
            lua_pushvalue(state, keys.extmark_id);
            lua_pushinteger(state, d.extmark_id as isize);
            lua_rawset(state, tbl);
        }

        match d.user_data {
            UserDataStore::None => {}
            UserDataStore::Ref(r) => {
                lua_pushvalue(state, keys.user_data);
                lua_rawgeti(state, LUA_REGISTRYINDEX, r);
                if deepcopy_ud {
                    let v_abs = lua_gettop(state);
                    let vt = lua_type(state, v_abs);
                    if vt == LUA_TTABLE
                        || vt == LUA_TUSERDATA
                        || vt == LUA_TLIGHTUSERDATA
                        || vt == LUA_TTHREAD
                    {
                        push_deepcopy_value(state, v_abs, keys.vim_nil, 0, 0)?;
                        crate::ffi::luajit::lua_remove(state, v_abs);
                    }
                }
                lua_rawset(state, tbl);
            }
            UserDataStore::LspRef(r) => {
                lua_pushvalue(state, keys.user_data);
                lua_createtable(state, 0, 1);
                lua_pushvalue(state, keys.lsp);
                lua_rawgeti(state, LUA_REGISTRYINDEX, r);
                if deepcopy_ud {
                    let v_abs = lua_gettop(state);
                    if lua_type(state, v_abs) == LUA_TTABLE {
                        push_deepcopy_value(state, v_abs, keys.vim_nil, 0, 0)?;
                        crate::ffi::luajit::lua_remove(state, v_abs);
                    }
                }
                lua_rawset(state, -3);
                lua_rawset(state, tbl);
            }
            UserDataStore::LspParsed {
                start_char,
                end_char,
                has_severity,
                has_tags,
                ref raw_tags,
            } => {
                lua_pushvalue(state, keys.user_data);
                lua_createtable(state, 0, 1);
                lua_pushvalue(state, keys.lsp);
                lua_createtable(state, 0, 6);
                let lsp_tbl = lua_gettop(state);

                // range = { start = { line, character }, ['end'] = { line, character } }
                lua_pushvalue(state, keys.range);
                lua_createtable(state, 0, 2);

                lua_pushvalue(state, keys.start);
                lua_createtable(state, 0, 2);
                lua_pushvalue(state, keys.line);
                lua_pushinteger(state, d.lnum as isize);
                lua_rawset(state, -3);
                lua_pushvalue(state, keys.character);
                lua_pushinteger(state, start_char as isize);
                lua_rawset(state, -3);
                lua_rawset(state, -3);

                lua_pushvalue(state, keys.end);
                lua_createtable(state, 0, 2);
                lua_pushvalue(state, keys.line);
                lua_pushinteger(state, d.end_lnum as isize);
                lua_rawset(state, -3);
                lua_pushvalue(state, keys.character);
                lua_pushinteger(state, end_char as isize);
                lua_rawset(state, -3);
                lua_rawset(state, -3);
                lua_rawset(state, lsp_tbl);

                if has_severity {
                    lua_pushvalue(state, keys.severity);
                    lua_pushinteger(state, d.severity as isize);
                    lua_rawset(state, lsp_tbl);
                }
                if d.message.is_some() {
                    lua_pushvalue(state, keys.message);
                    lua_pushvalue(state, keys.message);
                    lua_rawget(state, tbl);
                    lua_rawset(state, lsp_tbl);
                }
                if d.source.is_some() {
                    lua_pushvalue(state, keys.source);
                    lua_pushvalue(state, keys.source);
                    lua_rawget(state, tbl);
                    lua_rawset(state, lsp_tbl);
                }
                match d.code {
                    DiagCode::Int(iv) => {
                        lua_pushvalue(state, keys.code);
                        lua_pushinteger(state, iv as isize);
                        lua_rawset(state, lsp_tbl);
                    }
                    DiagCode::Span(_) => {
                        lua_pushvalue(state, keys.code);
                        lua_pushvalue(state, keys.code);
                        lua_rawget(state, tbl);
                        lua_rawset(state, lsp_tbl);
                    }
                    DiagCode::None | DiagCode::Ref(_) => {}
                }
                if has_tags {
                    lua_pushvalue(state, keys.lsp_tags);
                    if let Some(rt) = raw_tags.as_deref() {
                        lua_createtable(state, rt.len().min(i32::MAX as usize) as i32, 0);
                        for (i, &tv) in rt.iter().enumerate() {
                            lua_pushinteger(state, tv as isize);
                            lua_rawseti(state, -2, (i + 1) as i32);
                        }
                    } else {
                        lua_createtable(state, 2, 0);
                        let mut ti = 1i32;
                        if d.tags & TAG_UNNECESSARY != 0 {
                            lua_pushinteger(state, 1);
                            lua_rawseti(state, -2, ti);
                            ti += 1;
                        }
                        if d.tags & TAG_DEPRECATED != 0 {
                            lua_pushinteger(state, 2);
                            lua_rawseti(state, -2, ti);
                        }
                    }
                    lua_rawset(state, lsp_tbl);
                }

                lua_rawset(state, -3);
                lua_rawset(state, tbl);
            }
        }

        if d.extra_ref != LUA_NOREF {
            lua_rawgeti(state, LUA_REGISTRYINDEX, d.extra_ref);
            let extra_abs = lua_gettop(state);
            lua_pushnil(state);
            while lua_next(state, extra_abs) != 0 {
                let k_abs = lua_gettop(state) - 1;
                let v_abs = lua_gettop(state);
                if deepcopy_ud {
                    push_deepcopy_value(state, k_abs, keys.vim_nil, 0, 0)?;
                    push_deepcopy_value(state, v_abs, keys.vim_nil, 0, 0)?;
                    lua_rawset(state, tbl);
                    lua_settop(state, k_abs);
                } else {
                    lua_pushvalue(state, k_abs);
                    lua_pushvalue(state, v_abs);
                    lua_rawset(state, tbl);
                    lua_settop(state, k_abs);
                }
            }
            lua_settop(state, extra_abs - 1);
        }

        if d.mt_ref != LUA_NOREF {
            lua_rawgeti(state, LUA_REGISTRYINDEX, d.mt_ref);
            lua_setmetatable(state, tbl);
        }

        Ok(())
    }
}

unsafe fn check_enabled(
    state: *mut State,
    fn_idx: i32,
    bufnr: i32,
    ns: i64,
    want: bool,
) -> Result<bool, String> {
    // SAFETY: Caller supplies a valid Lua function at `fn_idx`.
    unsafe {
        lua_pushvalue(state, fn_idx);
        lua_pushinteger(state, bufnr as isize);
        lua_pushinteger(state, ns as isize);
        if lua_pcall(state, 2, 1, 0) != 0 {
            let msg = String::from_utf8_lossy(lua_bytes(state, -1)).into_owned();
            lua_settop(state, -2);
            return Err(msg);
        }
        let is_en = lua_toboolean(state, -1) != 0;
        lua_settop(state, -2);
        Ok(is_en == want)
    }
}

/// `vim.rvim.diag_get(bufnr_or_nil, opts_or_nil, clamp, deepcopy_ud, is_enabled_fn_or_nil)`
unsafe extern "C-unwind" fn diag_get(state: *mut State) -> i32 {
    // SAFETY: Lua supplies `(bufnr, opts, clamp, deepcopy_ud, is_enabled_fn)`.
    unsafe {
        let filter_buf = if lua_type(state, 1) == LUA_TNUMBER {
            Some(lua_tointeger(state, 1) as i32)
        } else {
            None
        };
        let q = match parse_query_opts(state, 2) {
            Ok(q) => q,
            Err(e) => {
                let cstr = std::ffi::CString::new(e).unwrap_or_default();
                return luaL_error(state, c"%s".as_ptr().cast(), cstr.as_ptr());
            }
        };
        let clamp = lua_toboolean(state, 3) != 0;
        let deepcopy_ud = lua_toboolean(state, 4) != 0;
        let has_enabled_fn = lua_type(state, 5) == 6;

        let keys = push_key_slots(state);

        let est_cap: usize = STORE.with(|cell| {
            let store = cell.borrow();
            match (filter_buf, &q.namespaces) {
                (Some(b), Some(nss)) => store.bufs.get(&b).map_or(0, |m| {
                    nss.iter()
                        .filter_map(|n| m.get(n))
                        .map(|ns| ns.diags.len())
                        .sum()
                }),
                (Some(b), None) => store
                    .bufs
                    .get(&b)
                    .map_or(0, |m| m.values().map(|ns| ns.diags.len()).sum()),
                (None, _) => 16,
            }
        });
        lua_createtable(state, est_cap.min(i32::MAX as usize) as i32, 0);
        let out_tbl = lua_gettop(state);
        let mut out_idx = 0i32;

        let candidate_pairs: Vec<(i32, i64)> = STORE.with(|cell| {
            let store = cell.borrow();
            let mut pairs = Vec::new();
            let push_buf =
                |b: i32, ns_map: &BTreeMap<i64, NamespaceStore>, out: &mut Vec<(i32, i64)>| {
                    if let Some(ref nss) = q.namespaces {
                        for &ns in nss {
                            if ns_map.contains_key(&ns) {
                                out.push((b, ns));
                            }
                        }
                    } else {
                        for &ns in ns_map.keys() {
                            out.push((b, ns));
                        }
                    }
                };
            if let Some(b) = filter_buf {
                if let Some(ns_map) = store.bufs.get(&b) {
                    push_buf(b, ns_map, &mut pairs);
                }
            } else {
                for (&b, ns_map) in &store.bufs {
                    push_buf(b, ns_map, &mut pairs);
                }
            }
            pairs
        });

        let mut active_pairs = Vec::with_capacity(candidate_pairs.len());
        if let Some(want_enabled) = q.enabled
            && has_enabled_fn
        {
            for (b, ns) in candidate_pairs {
                match check_enabled(state, 5, b, ns, want_enabled) {
                    Ok(true) => active_pairs.push((b, ns)),
                    Ok(false) => {}
                    Err(e) => {
                        let cstr = std::ffi::CString::new(e).unwrap_or_default();
                        return luaL_error(state, c"%s".as_ptr().cast(), cstr.as_ptr());
                    }
                }
            }
        } else {
            active_pairs = candidate_pairs;
        }

        let res: Result<(), String> = STORE.with(|cell| {
            let store = cell.borrow();
            let mut clamp_cache: BTreeMap<i32, Option<i32>> = BTreeMap::new();
            for (b, ns) in active_pairs {
                let Some(ns_map) = store.bufs.get(&b) else {
                    continue;
                };
                let Some(ns_store) = ns_map.get(&ns) else {
                    continue;
                };
                let clamp_max_line = if clamp {
                    *clamp_cache
                        .entry(b)
                        .or_insert_with(|| buf_loaded_line_count(b).map(|n| n - 1))
                } else {
                    None
                };
                for d in &ns_store.diags {
                    if !q.severity.matches_entry(d) {
                        continue;
                    }
                    if let Some(want_lnum) = q.lnum
                        && (want_lnum < d.lnum || want_lnum > d.end_lnum)
                    {
                        continue;
                    }
                    push_stored_diagnostic(
                        state,
                        d,
                        &ns_store.strings,
                        &keys,
                        clamp_max_line,
                        deepcopy_ud,
                    )?;
                    out_idx += 1;
                    lua_rawseti(state, out_tbl, out_idx);
                }
            }
            Ok(())
        });

        if let Err(e) = res {
            let cstr = std::ffi::CString::new(e).unwrap_or_default();
            return luaL_error(state, c"%s".as_ptr().cast(), cstr.as_ptr());
        }

        1
    }
}

/// `vim.rvim.diag_count(bufnr_or_nil, opts_or_nil, is_enabled_fn_or_nil) -> { [sev] = count }`
unsafe extern "C-unwind" fn diag_count(state: *mut State) -> i32 {
    // SAFETY: Lua supplies `(bufnr, opts, is_enabled_fn)`.
    unsafe {
        let filter_buf = if lua_type(state, 1) == LUA_TNUMBER {
            Some(lua_tointeger(state, 1) as i32)
        } else {
            None
        };
        let q = match parse_query_opts(state, 2) {
            Ok(q) => q,
            Err(e) => {
                let cstr = std::ffi::CString::new(e).unwrap_or_default();
                return luaL_error(state, c"%s".as_ptr().cast(), cstr.as_ptr());
            }
        };
        let has_enabled_fn = lua_type(state, 3) == 6;

        let candidate_pairs: Vec<(i32, i64)> = STORE.with(|cell| {
            let store = cell.borrow();
            let mut pairs = Vec::new();
            let push_buf =
                |b: i32, ns_map: &BTreeMap<i64, NamespaceStore>, out: &mut Vec<(i32, i64)>| {
                    if let Some(ref nss) = q.namespaces {
                        for &ns in nss {
                            if ns_map.contains_key(&ns) {
                                out.push((b, ns));
                            }
                        }
                    } else {
                        for &ns in ns_map.keys() {
                            out.push((b, ns));
                        }
                    }
                };
            if let Some(b) = filter_buf {
                if let Some(ns_map) = store.bufs.get(&b) {
                    push_buf(b, ns_map, &mut pairs);
                }
            } else {
                for (&b, ns_map) in &store.bufs {
                    push_buf(b, ns_map, &mut pairs);
                }
            }
            pairs
        });

        let mut active_pairs = Vec::with_capacity(candidate_pairs.len());
        if let Some(want_enabled) = q.enabled
            && has_enabled_fn
        {
            for (b, ns) in candidate_pairs {
                match check_enabled(state, 3, b, ns, want_enabled) {
                    Ok(true) => active_pairs.push((b, ns)),
                    Ok(false) => {}
                    Err(e) => {
                        let cstr = std::ffi::CString::new(e).unwrap_or_default();
                        return luaL_error(state, c"%s".as_ptr().cast(), cstr.as_ptr());
                    }
                }
            }
        } else {
            active_pairs = candidate_pairs;
        }

        let mut counts: BTreeMap<i32, i64> = BTreeMap::new();
        let mut ref_counts: Vec<i32> = Vec::new();
        STORE.with(|cell| {
            let store = cell.borrow();
            for (b, ns) in active_pairs {
                let Some(ns_map) = store.bufs.get(&b) else {
                    continue;
                };
                let Some(ns_store) = ns_map.get(&ns) else {
                    continue;
                };
                for d in &ns_store.diags {
                    if !q.severity.matches_entry(d) {
                        continue;
                    }
                    if let Some(want_lnum) = q.lnum
                        && (want_lnum < d.lnum || want_lnum > d.end_lnum)
                    {
                        continue;
                    }
                    if d.severity_ref != LUA_NOREF {
                        ref_counts.push(d.severity_ref);
                    } else {
                        *counts.entry(d.severity).or_insert(0) += 1;
                    }
                }
            }
        });

        // Allocate array part for standard severities 1..=4 so `pairs(counts)`
        // iterates in E->W->I->H order (matching upstream `vim.diagnostic.status()`).
        let mut max_arr: i32 = 0;
        let mut extra_hash: i32 = ref_counts.len() as i32;
        for &sev in counts.keys() {
            if (1..=4).contains(&sev) {
                if sev > max_arr {
                    max_arr = sev;
                }
            } else {
                extra_hash += 1;
            }
        }
        lua_createtable(state, max_arr, extra_hash);
        for (sev, cnt) in counts {
            lua_pushinteger(state, cnt as isize);
            lua_rawseti(state, -2, sev);
        }
        for sref in ref_counts {
            lua_rawgeti(state, LUA_REGISTRYINDEX, sref);
            lua_pushvalue(state, -1);
            lua_rawget(state, -3);
            let prev = if lua_type(state, -1) == LUA_TNUMBER {
                lua_tointeger(state, -1)
            } else {
                0
            };
            lua_settop(state, -2);
            lua_pushinteger(state, prev + 1);
            lua_rawset(state, -3);
        }
        1
    }
}

/// `vim.rvim.diag_clear(bufnr_or_nil, namespace_or_nil)`
unsafe extern "C-unwind" fn diag_clear(state: *mut State) -> i32 {
    // SAFETY: Lua supplies `(bufnr_or_nil, namespace_or_nil)`.
    unsafe {
        let filter_buf = if lua_type(state, 1) == LUA_TNUMBER {
            Some(lua_tointeger(state, 1) as i32)
        } else {
            None
        };
        let filter_ns = if lua_type(state, 2) == LUA_TNUMBER {
            Some(lua_tointeger(state, 2) as i64)
        } else {
            None
        };

        STORE.with(|cell| {
            let mut store = cell.borrow_mut();
            store.ensure_state(state);
            match (filter_buf, filter_ns) {
                (Some(b), Some(ns)) => {
                    let mut removed = None;
                    let mut empty_buf = false;
                    if let Some(ns_map) = store.bufs.get_mut(&b) {
                        removed = ns_map.remove(&ns);
                        empty_buf = ns_map.is_empty();
                    }
                    if let Some(mut v) = removed {
                        store.unref_vec(LuaStack::from_raw(state), &mut v.diags);
                    }
                    if empty_buf {
                        store.bufs.remove(&b);
                    }
                }
                (Some(b), None) => {
                    if let Some(ns_map) = store.bufs.remove(&b) {
                        for mut v in ns_map.into_values() {
                            store.unref_vec(LuaStack::from_raw(state), &mut v.diags);
                        }
                    }
                }
                (None, Some(ns)) => {
                    let bufs: Vec<i32> = store.bufs.keys().copied().collect();
                    for b in bufs {
                        let mut removed = None;
                        let mut empty_buf = false;
                        if let Some(ns_map) = store.bufs.get_mut(&b) {
                            removed = ns_map.remove(&ns);
                            empty_buf = ns_map.is_empty();
                        }
                        if let Some(mut v) = removed {
                            store.unref_vec(LuaStack::from_raw(state), &mut v.diags);
                        }
                        if empty_buf {
                            store.bufs.remove(&b);
                        }
                    }
                }
                (None, None) => {
                    let all = std::mem::take(&mut store.bufs);
                    for ns_map in all.into_values() {
                        for mut v in ns_map.into_values() {
                            store.unref_vec(LuaStack::from_raw(state), &mut v.diags);
                        }
                    }
                }
            }
        });
        0
    }
}

/// `vim.rvim.diag_has(bufnr, namespace) -> bool`
unsafe extern "C-unwind" fn diag_has(state: *mut State) -> i32 {
    // SAFETY: Lua supplies `(bufnr, namespace)`.
    unsafe {
        let has = if lua_type(state, 1) == LUA_TNUMBER && lua_type(state, 2) == LUA_TNUMBER {
            let b = lua_tointeger(state, 1) as i32;
            let ns = lua_tointeger(state, 2) as i64;
            STORE.with(|cell| {
                cell.borrow()
                    .bufs
                    .get(&b)
                    .and_then(|m| m.get(&ns))
                    .is_some_and(|v| !v.diags.is_empty())
            })
        } else {
            false
        };
        lua_pushboolean(state, i32::from(has));
        1
    }
}

/// `vim.rvim.diag_buffers() -> integer[]`
unsafe extern "C-unwind" fn diag_buffers(state: *mut State) -> i32 {
    // SAFETY: Lua supplies a live call frame.
    unsafe {
        STORE.with(|cell| {
            let store = cell.borrow();
            lua_createtable(state, store.bufs.len() as i32, 0);
            for (i, &b) in store.bufs.keys().enumerate() {
                lua_pushinteger(state, b as isize);
                lua_rawseti(state, -2, (i + 1) as i32);
            }
        });
        1
    }
}

/// `vim.rvim.diag_namespaces(bufnr) -> integer[]`
unsafe extern "C-unwind" fn diag_namespaces(state: *mut State) -> i32 {
    // SAFETY: Lua supplies `(bufnr)`.
    unsafe {
        if lua_type(state, 1) != LUA_TNUMBER {
            lua_createtable(state, 0, 0);
            return 1;
        }
        let b = lua_tointeger(state, 1) as i32;
        STORE.with(|cell| {
            let store = cell.borrow();
            if let Some(ns_map) = store.bufs.get(&b) {
                lua_createtable(state, ns_map.len() as i32, 0);
                for (i, &ns) in ns_map.keys().enumerate() {
                    lua_pushinteger(state, ns as isize);
                    lua_rawseti(state, -2, (i + 1) as i32);
                }
            } else {
                lua_createtable(state, 0, 0);
            }
        });
        1
    }
}

/// `vim.rvim.diag_count_sources(bufnr) -> integer`
unsafe extern "C-unwind" fn diag_count_sources(state: *mut State) -> i32 {
    // SAFETY: Lua supplies `(bufnr)`.
    unsafe {
        let count = if lua_type(state, 1) == LUA_TNUMBER {
            let b = lua_tointeger(state, 1) as i32;
            STORE.with(|cell| {
                let store = cell.borrow();
                let mut seen: HashSet<&[u8]> = HashSet::new();
                if let Some(ns_map) = store.bufs.get(&b) {
                    for ns_store in ns_map.values() {
                        for d in &ns_store.diags {
                            if d.source.is_some() {
                                seen.insert(d.source.as_slice(&ns_store.strings));
                            }
                        }
                    }
                }
                seen.len() as isize
            })
        } else {
            0
        };
        lua_pushinteger(state, count);
        1
    }
}

/// `vim.rvim.diag_ref_count() -> integer`
unsafe extern "C-unwind" fn diag_ref_count(state: *mut State) -> i32 {
    // SAFETY: Lua supplies a live call frame.
    unsafe {
        let n = STORE.with(|cell| cell.borrow().live_refs);
        lua_pushinteger(state, n as isize);
        1
    }
}

/// `vim.rvim.exec_diag_changed(bufnr, namespace, skip_autocmd_id_or_nil, mat_fn_or_nil) -> bool`
/// Dispatches `DiagnosticChanged` directly via `apply_autocmds_group` with zero C `Object`
/// marshaling when all registered `DiagnosticChanged` autocmds are pure Lua callbacks.
/// Returns `false` if any non-Lua autocmd exists (or buffer is invalid) so Lua can fall back.
unsafe extern "C-unwind" fn exec_diag_changed(state: *mut State) -> i32 {
    // SAFETY: Lua supplies `(bufnr, namespace, skip_autocmd_id_or_nil, mat_fn_or_nil)`.
    // The RAII `DiagHookGuard` guarantees both the thread-local hook and any registry ref
    // are restored/released even if a Lua callback unwinds.
    unsafe {
        if lua_type(state, 1) != LUA_TNUMBER || lua_type(state, 2) != LUA_TNUMBER {
            lua_pushboolean(state, 0);
            return 1;
        }
        let bufnr = lua_tointeger(state, 1) as i32;
        let namespace = lua_tointeger(state, 2) as i64;
        let skip_id = if lua_type(state, 3) == LUA_TNUMBER {
            lua_tointeger(state, 3) as i64
        } else {
            0
        };
        let mat_fn_ref = if lua_type(state, 4) == 6 {
            lua_pushvalue(state, 4);
            luaL_ref(state, LUA_REGISTRYINDEX)
        } else {
            LUA_NOREF
        };
        let prev = DIAG_CHANGED_HOOK.with(|c| {
            c.replace(Some(DiagHookState {
                bufnr,
                namespace,
                skip_id,
                mat_fn_ref,
            }))
        });
        let _guard = DiagHookGuard {
            prev,
            state,
            owned_ref: mat_fn_ref,
        };
        let ok = exec_diagnostic_changed_lua_only(bufnr);
        lua_pushboolean(state, i32::from(ok));
        1
    }
}

/// Returns `true` iff `mod_mask` has no bits set beyond `mods_len` (matching LuaJIT
/// `modifiers_from_number` bit-shift bounds so out-of-range bits fall back to Lua erroring
/// in the response handler instead of polluting `current_result`).
#[inline]
fn semantic_mod_mask_valid(mod_mask_f: f64, mods_len: usize) -> bool {
    if !mod_mask_f.is_finite() {
        return false;
    }
    if mod_mask_f <= 0.0 {
        return mod_mask_f == 0.0;
    }
    if mod_mask_f > u32::MAX as f64 {
        return false;
    }
    let m = mod_mask_f as u32;
    if (m as f64) != mod_mask_f {
        return false;
    }
    if mods_len == 0 {
        m == 0
    } else if mods_len < 32 {
        let allowed = (1u32 << mods_len) - 1;
        (m & !allowed) == 0
    } else {
        true
    }
}

/// `vim.rvim.validate_semantic_tokens(data, token_types, token_modifiers, encoding) -> bool`
/// Validates a semanticTokens payload in the LSP response handler before deferring extmarks to
/// `on_win`. Returns `false` on any malformed/out-of-range input so upstream Lua
/// `tokens_to_ranges` rejects it once in the response handler without polluting `current_result`.
unsafe extern "C-unwind" fn validate_semantic_tokens(state: *mut State) -> i32 {
    // SAFETY: Lua supplies `(data, token_types, token_modifiers, encoding)`.
    unsafe {
        if !is_plain_table(state, 1)
            || !is_plain_table(state, 2)
            || !is_plain_table(state, 3)
            || lua_type(state, 4) != LUA_TSTRING
        {
            lua_pushboolean(state, 0);
            return 1;
        }
        if parse_encoding_bytes(lua_bytes(state, 4)).is_none() {
            lua_pushboolean(state, 0);
            return 1;
        }
        let data_len = lua_objlen(state, 1);
        if !data_len.is_multiple_of(5) {
            lua_pushboolean(state, 0);
            return 1;
        }
        let types_len = lua_objlen(state, 2);
        for i in 1..=types_len {
            lua_rawgeti(state, 2, i as i32);
            let ok = lua_type(state, -1) == LUA_TSTRING;
            lua_settop(state, -2);
            if !ok {
                lua_pushboolean(state, 0);
                return 1;
            }
        }
        let mods_len = lua_objlen(state, 3);
        for i in 1..=mods_len {
            lua_rawgeti(state, 3, i as i32);
            let ok = lua_type(state, -1) == LUA_TSTRING;
            lua_settop(state, -2);
            if !ok {
                lua_pushboolean(state, 0);
                return 1;
            }
        }
        let mut i = 1usize;
        while i <= data_len {
            let mut vals = [0.0f64; 5];
            for (k, slot) in vals.iter_mut().enumerate() {
                lua_rawgeti(state, 1, (i + k) as i32);
                if lua_type(state, -1) != LUA_TNUMBER {
                    lua_settop(state, -2);
                    lua_pushboolean(state, 0);
                    return 1;
                }
                *slot = lua_tonumber(state, -1);
                lua_settop(state, -2);
                if !slot.is_finite() {
                    lua_pushboolean(state, 0);
                    return 1;
                }
            }
            if vals[0] < 0.0 || vals[1] < 0.0 || vals[2] < 0.0 {
                lua_pushboolean(state, 0);
                return 1;
            }
            let type_idx = vals[3];
            let has_type = type_idx >= 0.0
                && (type_idx as usize) < types_len
                && ((type_idx as usize) as f64) == type_idx;
            if has_type && !semantic_mod_mask_valid(vals[4], mods_len) {
                lua_pushboolean(state, 0);
                return 1;
            }
            i += 5;
        }
        lua_pushboolean(state, 1);
        1
    }
}

/// `vim.rvim.apply_semantic_tokens(bufnr, ns, data, token_types, token_modifiers, encoding, ft, base_priority, eol_offset) -> bool`
unsafe extern "C-unwind" fn apply_semantic_tokens(state: *mut State) -> i32 {
    // SAFETY: Lua supplies `(bufnr, ns, data, token_types, token_modifiers, encoding, ft, base_priority, eol_offset)`.
    unsafe {
        if lua_type(state, 1) != LUA_TNUMBER
            || lua_type(state, 2) != LUA_TNUMBER
            || !is_plain_table(state, 3)
            || !is_plain_table(state, 4)
            || !is_plain_table(state, 5)
            || lua_type(state, 6) != LUA_TSTRING
            || lua_type(state, 7) != LUA_TSTRING
            || lua_type(state, 8) != LUA_TNUMBER
            || lua_type(state, 9) != LUA_TNUMBER
            || (lua_type(state, 12) == LUA_TTABLE && !is_plain_table(state, 12))
        {
            lua_pushboolean(state, 0);
            return 1;
        }
        let bufnr = lua_tointeger(state, 1) as i32;
        let ns = lua_tointeger(state, 2) as i64;
        let Some(encoding) = parse_encoding_bytes(lua_bytes(state, 6)) else {
            lua_pushboolean(state, 0);
            return 1;
        };
        let ft = String::from_utf8_lossy(lua_bytes(state, 7)).into_owned();
        let base_priority = lua_tointeger(state, 8) as u16;
        let eol_offset = lua_tointeger(state, 9) as i32;
        let topline = if lua_type(state, 10) == LUA_TNUMBER {
            (lua_tointeger(state, 10) as i32).max(0)
        } else {
            0
        };
        let botline = if lua_type(state, 11) == LUA_TNUMBER {
            (lua_tointeger(state, 11) as i32).max(0)
        } else {
            i32::MAX
        };

        let data_len = lua_objlen(state, 3);
        if !data_len.is_multiple_of(5) {
            lua_pushboolean(state, 0);
            return 1;
        }
        let types_len = lua_objlen(state, 4);
        let mods_len = lua_objlen(state, 5);
        let mut data = Vec::with_capacity(data_len);
        for i in 1..=data_len {
            lua_rawgeti(state, 3, i as i32);
            if lua_type(state, -1) != LUA_TNUMBER {
                lua_settop(state, -2);
                lua_pushboolean(state, 0);
                return 1;
            }
            let n = lua_tonumber(state, -1);
            lua_settop(state, -2);
            if !n.is_finite() {
                lua_pushboolean(state, 0);
                return 1;
            }
            if i % 5 == 0 {
                let type_idx = data[data.len() - 1];
                if type_idx >= 0
                    && (type_idx as usize) < types_len
                    && !semantic_mod_mask_valid(n, mods_len)
                {
                    lua_pushboolean(state, 0);
                    return 1;
                }
            }
            data.push(n as i32);
        }

        let mut token_types_owned = Vec::with_capacity(types_len);
        for i in 1..=types_len {
            lua_rawgeti(state, 4, i as i32);
            if lua_type(state, -1) != LUA_TSTRING {
                lua_settop(state, -2);
                lua_pushboolean(state, 0);
                return 1;
            }
            token_types_owned.push(String::from_utf8_lossy(lua_bytes(state, -1)).into_owned());
            lua_settop(state, -2);
        }

        let mut token_mods_owned = Vec::with_capacity(mods_len);
        for i in 1..=mods_len {
            lua_rawgeti(state, 5, i as i32);
            if lua_type(state, -1) != LUA_TSTRING {
                lua_settop(state, -2);
                lua_pushboolean(state, 0);
                return 1;
            }
            token_mods_owned.push(String::from_utf8_lossy(lua_bytes(state, -1)).into_owned());
            lua_settop(state, -2);
        }

        let token_types: Vec<&str> = token_types_owned.iter().map(String::as_str).collect();
        let token_mods: Vec<&str> = token_mods_owned.iter().map(String::as_str).collect();

        let has_marked_tbl = lua_type(state, 12) == LUA_TTABLE;
        let check_marked = |lnum: i32| -> bool {
            lua_rawgeti(state, 12, lnum);
            let hit = lua_type(state, -1) != LUA_TNIL && lua_toboolean(state, -1) != 0;
            lua_settop(state, -2);
            hit
        };
        let is_line_marked: Option<&dyn Fn(i32) -> bool> = if has_marked_tbl {
            Some(&check_marked)
        } else {
            None
        };

        let ok = apply_semantic_tokens_batch(
            bufnr,
            ns,
            &data,
            &token_types,
            &token_mods,
            encoding,
            &ft,
            base_priority,
            eol_offset,
            topline,
            botline,
            is_line_marked,
        );
        lua_pushboolean(state, i32::from(ok));
        1
    }
}

thread_local! {
    static READY_PARSED: RefCell<HashMap<u64, ParsedPublishDiag>> = RefCell::new(HashMap::new());
}

/// `vim.rvim.diag_parse_publish_async(body: string, async_handle: uv_async) -> job_id: integer`
unsafe extern "C-unwind" fn diag_parse_publish_async(state: *mut State) -> i32 {
    // SAFETY: Lua supplies `(body_string, uv_async_handle)`.
    unsafe {
        if lua_type(state, 1) != LUA_TSTRING {
            lua_pushnil(state);
            return 1;
        }
        let body = lua_bytes(state, 1).to_vec();
        let async_raw = if lua_type(state, 2) == LUA_TUSERDATA {
            super::luv::raw_async_handle(state, 2)
        } else {
            std::ptr::null_mut()
        };
        let job_id = submit_parse_job(body, async_raw);
        lua_pushinteger(state, job_id as isize);
        1
    }
}

/// `vim.rvim.diag_poll_parsed() -> (job_id, ok, uri, count)` or `nil` when empty.
unsafe extern "C-unwind" fn diag_poll_parsed(state: *mut State) -> i32 {
    // SAFETY: Caller supplies a live Lua state on the main thread.
    unsafe {
        let Some(done) = poll_completed_job() else {
            lua_pushnil(state);
            return 1;
        };
        lua_pushinteger(state, done.job_id as isize);
        if let Some(parsed) = done.parsed {
            let count = parsed.items.len();
            lua_pushboolean(state, 1);
            lua_pushlstring(state, parsed.uri.as_ptr(), parsed.uri.len());
            lua_pushinteger(state, count as isize);
            READY_PARSED.with(|cell| {
                cell.borrow_mut().insert(done.job_id, parsed);
            });
            4
        } else {
            lua_pushboolean(state, 0);
            lua_pushnil(state);
            lua_pushinteger(state, 0);
            4
        }
    }
}

/// `vim.rvim.diag_drop_parsed(job_id: integer)`
unsafe extern "C-unwind" fn diag_drop_parsed(state: *mut State) -> i32 {
    // SAFETY: Lua supplies `(job_id)`.
    unsafe {
        if lua_type(state, 1) == LUA_TNUMBER {
            let job_id = lua_tointeger(state, 1) as u64;
            READY_PARSED.with(|cell| {
                cell.borrow_mut().remove(&job_id);
            });
        }
        0
    }
}

/// `vim.rvim.diag_commit_parsed(job_id, bufnr, namespace, location_ns_or_nil, encoding) -> (ok, extmarks_placed)`
unsafe extern "C-unwind" fn diag_commit_parsed(state: *mut State) -> i32 {
    // SAFETY: Lua supplies `(job_id, bufnr, namespace, location_ns_or_nil, encoding)`.
    unsafe {
        if lua_type(state, 1) != LUA_TNUMBER
            || lua_type(state, 2) != LUA_TNUMBER
            || lua_type(state, 3) != LUA_TNUMBER
            || lua_type(state, 5) != LUA_TSTRING
        {
            lua_pushboolean(state, 0);
            lua_pushboolean(state, 0);
            return 2;
        }
        let job_id = lua_tointeger(state, 1) as u64;
        let bufnr = lua_tointeger(state, 2) as i32;
        let namespace = lua_tointeger(state, 3) as i64;
        let location_ns = if lua_type(state, 4) == LUA_TNUMBER {
            Some(lua_tointeger(state, 4) as i64)
        } else {
            None
        };
        let Some(encoding) = parse_encoding_bytes(lua_bytes(state, 5)) else {
            lua_pushboolean(state, 0);
            lua_pushboolean(state, 0);
            return 2;
        };

        let Some(parsed_job) = READY_PARSED.with(|cell| cell.borrow_mut().remove(&job_id)) else {
            lua_pushboolean(state, 0);
            lua_pushboolean(state, 0);
            return 2;
        };

        // Ensure buffer is loaded so `resolve_lsp_ranges` can read memline directly;
        // unloaded buffers fall back cleanly to Lua file-read path.
        if !parsed_job.items.is_empty() && buf_loaded_line_count(bufnr).is_none() {
            lua_pushboolean(state, 0);
            lua_pushboolean(state, 0);
            return 2;
        }

        let count = parsed_job.items.len();
        let mut raw_ranges = Vec::with_capacity(count);
        let mut stored = Vec::with_capacity(count);
        for item in parsed_job.items {
            raw_ranges.push((item.lnum, item.start_char, item.end_lnum, item.end_char));
            let mut d = StoredDiagnostic::new(bufnr, namespace);
            d.lnum = item.lnum;
            d.end_lnum = item.end_lnum;
            d.severity = item.severity;
            d.message = item.message;
            d.source = item.source;
            d.code = item.code;
            d.tags = item.tags;
            d.user_data = UserDataStore::LspParsed {
                start_char: item.start_char,
                end_char: item.end_char,
                has_severity: item.has_severity,
                has_tags: item.has_tags,
                raw_tags: item.raw_tags,
            };
            stored.push(d);
        }

        let mut cols = Vec::with_capacity(count);
        if !raw_ranges.is_empty() && !resolve_lsp_ranges(bufnr, encoding, &raw_ranges, &mut cols) {
            lua_pushboolean(state, 0);
            lua_pushboolean(state, 0);
            return 2;
        }

        let mut coords = if location_ns.is_some() {
            Vec::with_capacity(count)
        } else {
            Vec::new()
        };
        for (d, &(scol, ecol)) in stored.iter_mut().zip(cols.iter()) {
            d.col = scol;
            d.end_col = ecol;
            if location_ns.is_some() {
                coords.push((d.lnum, d.col, Some(d.end_lnum), Some(d.end_col)));
            }
        }

        let mut extmarks_placed = false;
        if let Some(loc_ns) = location_ns {
            if stored.is_empty() {
                extmarks_placed = true;
            } else {
                let mut ids = Vec::with_capacity(stored.len());
                if set_diag_location_extmarks(bufnr, loc_ns, &coords, &mut ids) {
                    for (d, &id) in stored.iter_mut().zip(ids.iter()) {
                        d.extmark_id = id;
                    }
                    extmarks_placed = true;
                }
            }
        }

        STORE.with(|cell| {
            let mut store = cell.borrow_mut();
            store.ensure_state(state);
            let mut old_diags = store
                .bufs
                .get_mut(&bufnr)
                .and_then(|ns_map| ns_map.get_mut(&namespace))
                .map(|old| std::mem::take(&mut old.diags));
            if let Some(ref mut prev) = old_diags {
                store.unref_vec(LuaStack::from_raw(state), prev);
            }
            if stored.is_empty() {
                if let Some(ns_map) = store.bufs.get_mut(&bufnr) {
                    ns_map.remove(&namespace);
                    if ns_map.is_empty() {
                        store.bufs.remove(&bufnr);
                    }
                }
            } else {
                store.bufs.entry(bufnr).or_default().insert(
                    namespace,
                    NamespaceStore {
                        diags: stored,
                        strings: parsed_job.arena,
                    },
                );
            }
        });

        lua_pushboolean(state, 1);
        lua_pushboolean(state, i32::from(extmarks_placed));
        2
    }
}

thread_local! {
    static READY_JSON: RefCell<HashMap<u64, ParsedJsonDoc>> = RefCell::new(HashMap::new());
}

/// `vim.rvim.lsp_parse_json_async(body: string, async_handle: uv_async) -> job_id: integer`
unsafe extern "C-unwind" fn lsp_parse_json_async(state: *mut State) -> i32 {
    unsafe {
        if lua_type(state, 1) != LUA_TSTRING {
            lua_pushnil(state);
            return 1;
        }
        let body = lua_bytes(state, 1).to_vec();
        let async_raw = if lua_type(state, 2) == LUA_TUSERDATA {
            super::luv::raw_async_handle(state, 2)
        } else {
            std::ptr::null_mut()
        };
        let job_id = submit_json_parse_job(body, async_raw);
        lua_pushinteger(state, job_id as isize);
        1
    }
}

/// `vim.rvim.lsp_poll_json() -> (job_id, ok)` or `nil` when empty.
unsafe extern "C-unwind" fn lsp_poll_json(state: *mut State) -> i32 {
    unsafe {
        let Some(done) = poll_completed_json_job() else {
            return 0;
        };
        let job_id = done.job_id;
        let ok = if let Some(parsed) = done.parsed {
            READY_JSON.with(|cell| {
                cell.borrow_mut().insert(job_id, parsed);
            });
            true
        } else {
            false
        };
        lua_pushinteger(state, job_id as isize);
        lua_pushboolean(state, i32::from(ok));
        2
    }
}

/// `vim.rvim.lsp_drop_parsed_json(job_id)`
unsafe extern "C-unwind" fn lsp_drop_parsed_json(state: *mut State) -> i32 {
    unsafe {
        if lua_type(state, 1) == LUA_TNUMBER {
            let job_id = lua_tointeger(state, 1) as u64;
            READY_JSON.with(|cell| {
                cell.borrow_mut().remove(&job_id);
            });
        }
        0
    }
}

unsafe fn push_parsed_json_val<'a>(
    state: *mut State,
    val: &ParsedJsonVal,
    arena: &'a [u8],
    vim_nil_slot: i32,
    empty_dict_mt_slot: i32,
    key_cache: &mut HashMap<&'a [u8], i32>,
    key_cache_tbl: i32,
) {
    unsafe {
        match val {
            ParsedJsonVal::Null => {
                lua_pushvalue(state, vim_nil_slot);
            }
            ParsedJsonVal::Bool(b) => {
                lua_pushboolean(state, i32::from(*b));
            }
            ParsedJsonVal::Int(iv) => {
                lua_pushnumber(state, *iv as f64);
            }
            ParsedJsonVal::Float(fv) => {
                lua_pushnumber(state, *fv);
            }
            ParsedJsonVal::Str(sp) => {
                let s = sp.as_slice(arena);
                lua_pushlstring(state, s.as_ptr(), s.len());
            }
            ParsedJsonVal::Array(arr) => {
                lua_checkstack(state, 6);
                lua_createtable(state, arr.len().min(i32::MAX as usize) as i32, 0);
                let tbl = lua_gettop(state);
                for (i, item) in arr.iter().enumerate() {
                    push_parsed_json_val(
                        state,
                        item,
                        arena,
                        vim_nil_slot,
                        empty_dict_mt_slot,
                        key_cache,
                        key_cache_tbl,
                    );
                    lua_rawseti(state, tbl, (i + 1) as i32);
                }
            }
            ParsedJsonVal::Object(pairs) => {
                lua_checkstack(state, 6);
                lua_createtable(state, 0, pairs.len().min(i32::MAX as usize) as i32);
                let tbl = lua_gettop(state);
                if pairs.is_empty() && empty_dict_mt_slot != 0 {
                    lua_pushvalue(state, empty_dict_mt_slot);
                    crate::ffi::luajit::lua_setmetatable(state, tbl);
                }
                for (ksp, v) in pairs {
                    let kb = ksp.as_slice(arena);
                    if let Some(&slot_id) = key_cache.get(kb) {
                        lua_rawgeti(state, key_cache_tbl, slot_id);
                    } else if key_cache.len() < 128 {
                        let slot_id = (key_cache.len() + 1) as i32;
                        lua_pushlstring(state, kb.as_ptr(), kb.len());
                        lua_pushvalue(state, -1);
                        lua_rawseti(state, key_cache_tbl, slot_id);
                        key_cache.insert(kb, slot_id);
                    } else {
                        lua_pushlstring(state, kb.as_ptr(), kb.len());
                    }
                    push_parsed_json_val(
                        state,
                        v,
                        arena,
                        vim_nil_slot,
                        empty_dict_mt_slot,
                        key_cache,
                        key_cache_tbl,
                    );
                    lua_rawset(state, tbl);
                }
            }
        }
    }
}

/// `vim.rvim.lsp_take_parsed_json(job_id) -> value | nil`
unsafe extern "C-unwind" fn lsp_take_parsed_json(state: *mut State) -> i32 {
    unsafe {
        if lua_type(state, 1) != LUA_TNUMBER {
            lua_pushnil(state);
            return 1;
        }
        let job_id = lua_tointeger(state, 1) as u64;
        let Some(doc) = READY_JSON.with(|cell| cell.borrow_mut().remove(&job_id)) else {
            lua_pushnil(state);
            return 1;
        };
        lua_checkstack(state, 14);
        lua_getfield(state, -10002, c"vim".as_ptr().cast());
        let mut empty_dict_mt_slot = 0i32;
        if lua_type(state, -1) == LUA_TTABLE {
            lua_getfield(state, -1, c"NIL".as_ptr().cast());
            lua_getfield(state, -2, c"_empty_dict_mt".as_ptr().cast());
            if lua_type(state, -1) == LUA_TTABLE {
                crate::ffi::luajit::lua_remove(state, -3);
                empty_dict_mt_slot = lua_gettop(state);
            } else {
                lua_settop(state, -2);
                crate::ffi::luajit::lua_remove(state, -2);
            }
        } else {
            lua_settop(state, -2);
            lua_pushnil(state);
        }
        let vim_nil_slot = if empty_dict_mt_slot != 0 {
            empty_dict_mt_slot - 1
        } else {
            lua_gettop(state)
        };
        lua_createtable(state, 64, 0);
        let key_cache_tbl = lua_gettop(state);
        let mut key_cache: HashMap<&[u8], i32> = HashMap::with_capacity(64);
        push_parsed_json_val(
            state,
            &doc.root,
            &doc.arena,
            vim_nil_slot,
            empty_dict_mt_slot,
            &mut key_cache,
            key_cache_tbl,
        );
        // Remove helper slots beneath the returned value in descending stack index order.
        crate::ffi::luajit::lua_remove(state, key_cache_tbl);
        if empty_dict_mt_slot != 0 {
            crate::ffi::luajit::lua_remove(state, empty_dict_mt_slot);
        }
        crate::ffi::luajit::lua_remove(state, vim_nil_slot);
        1
    }
}

/// `vim.rvim.fuzzy_score_lsp_items(items: table, prefix: string) -> (indices, scores)?`
///
/// Batch fuzzy-scores LSP `CompletionItem` tables in Rust using `reovim_upcall_l4d_fuzzy_match_str`
/// (exact same scorer as `vim.fn.matchfuzzypos({ value }, prefix)[3][1]` when `prefix` has no
/// ASCII whitespace). Returns `nil` to fall back to Lua when `prefix` contains whitespace or NUL.
unsafe extern "C-unwind" fn fuzzy_score_lsp_items(state: *mut State) -> i32 {
    unsafe {
        if !is_plain_table(state, 1) || lua_type(state, 2) != LUA_TSTRING {
            lua_pushnil(state);
            return 1;
        }
        let base = lua_gettop(state);
        let mut plen: usize = 0;
        let pptr = lua_tolstring(state, 2, &mut plen);
        if pptr.is_null() || plen == 0 {
            lua_pushnil(state);
            return 1;
        }
        let pslice = slice::from_raw_parts(pptr, plen);
        if pslice.iter().any(|&b| b == 0 || b.is_ascii_whitespace()) {
            lua_pushnil(state);
            return 1;
        }

        let n = lua_objlen(state, 1);
        lua_checkstack(state, 16);
        lua_pushlstring(state, b"filterText".as_ptr(), 10);
        let k_filter = lua_gettop(state);
        lua_pushlstring(state, b"textEdit".as_ptr(), 8);
        let k_textedit = lua_gettop(state);
        lua_pushlstring(state, b"newText".as_ptr(), 7);
        let k_newtext = lua_gettop(state);
        lua_pushlstring(state, b"label".as_ptr(), 5);
        let k_label = lua_gettop(state);

        let mut matched_idx: Vec<i32> = Vec::with_capacity(n.min(256));
        let mut matched_score: Vec<Option<i32>> = Vec::with_capacity(n.min(256));

        for i in 1..=n {
            lua_rawgeti(state, 1, i as i32);
            if lua_type(state, -1) != LUA_TTABLE {
                lua_settop(state, k_label);
                continue;
            }
            let item_slot = lua_gettop(state);
            if !is_plain_table(state, item_slot) {
                lua_settop(state, base);
                lua_pushnil(state);
                return 1;
            }

            // 1) filterText (fall back to Lua on truthy non-string or embedded NUL)
            lua_pushvalue(state, k_filter);
            lua_rawget(state, item_slot);
            let ft_type = lua_type(state, -1);
            let ft_truthy =
                ft_type != LUA_TNIL && !(ft_type == LUA_TBOOLEAN && lua_toboolean(state, -1) == 0);
            if ft_truthy {
                if ft_type != LUA_TSTRING {
                    lua_settop(state, base);
                    lua_pushnil(state);
                    return 1;
                }
                let mut vlen: usize = 0;
                let vptr = lua_tolstring(state, -1, &mut vlen);
                if vptr.is_null() || slice::from_raw_parts(vptr, vlen).contains(&0) {
                    lua_settop(state, base);
                    lua_pushnil(state);
                    return 1;
                }
                let score = reovim_state::upcalls_l4_display::reovim_upcall_l4d_fuzzy_match_str(
                    vptr.cast_mut(),
                    pptr,
                );
                if score != i32::MIN {
                    matched_idx.push(i as i32);
                    matched_score.push(Some(score));
                }
                lua_settop(state, k_label);
                continue;
            }
            lua_settop(state, item_slot);

            // 2) textEdit without newText -> server took care of filtering
            // Fall back to Lua on truthy non-table or metatable textEdit.
            lua_pushvalue(state, k_textedit);
            lua_rawget(state, item_slot);
            let te_type = lua_type(state, -1);
            let te_truthy =
                te_type != LUA_TNIL && !(te_type == LUA_TBOOLEAN && lua_toboolean(state, -1) == 0);
            if te_truthy {
                if !is_plain_table(state, -1) {
                    lua_settop(state, base);
                    lua_pushnil(state);
                    return 1;
                }
                lua_pushvalue(state, k_newtext);
                lua_rawget(state, -2);
                let no_new_text = lua_type(state, -1) == LUA_TNIL
                    || (lua_type(state, -1) == LUA_TBOOLEAN && lua_toboolean(state, -1) == 0);
                if no_new_text {
                    matched_idx.push(i as i32);
                    matched_score.push(None);
                    lua_settop(state, k_label);
                    continue;
                }
            }
            lua_settop(state, item_slot);

            // 3) label (fall back to Lua on embedded NUL)
            lua_pushvalue(state, k_label);
            lua_rawget(state, item_slot);
            if lua_type(state, -1) == LUA_TSTRING {
                let mut vlen: usize = 0;
                let vptr = lua_tolstring(state, -1, &mut vlen);
                if vptr.is_null() || slice::from_raw_parts(vptr, vlen).contains(&0) {
                    lua_settop(state, base);
                    lua_pushnil(state);
                    return 1;
                }
                let score = reovim_state::upcalls_l4_display::reovim_upcall_l4d_fuzzy_match_str(
                    vptr.cast_mut(),
                    pptr,
                );
                if score != i32::MIN {
                    matched_idx.push(i as i32);
                    matched_score.push(Some(score));
                }
            }
            lua_settop(state, k_label);
        }

        let m = matched_idx.len();
        lua_createtable(state, m.min(i32::MAX as usize) as i32, 0);
        let idx_tbl = lua_gettop(state);
        lua_createtable(state, m.min(i32::MAX as usize) as i32, 0);
        let score_tbl = lua_gettop(state);
        for (k, (&idx_val, &sc_opt)) in matched_idx.iter().zip(matched_score.iter()).enumerate() {
            let pos = (k + 1) as i32;
            lua_pushinteger(state, idx_val as isize);
            lua_rawseti(state, idx_tbl, pos);
            if let Some(sc) = sc_opt {
                lua_pushinteger(state, sc as isize);
            } else {
                lua_pushboolean(state, 0);
            }
            lua_rawseti(state, score_tbl, pos);
        }
        2
    }
}
