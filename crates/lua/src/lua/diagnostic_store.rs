//! Native Rust diagnostic store and semantic tokens batch apply bindings (`vim.rvim.*`).
use super::converter::State;
use super::diag_async_parse::{
    ParsedJsonDoc, ParsedJsonVal, ParsedPublishDiag, poll_completed_job, poll_completed_json_job,
    submit_json_parse_job, submit_parse_job,
};
use super::stack::{LuaStack, SafeLuaFn};
use reovim_ui::api::autocmd::exec_diagnostic_changed_lua_only;
use reovim_ui::api::extmark::{
    DiagShowItem, DiagSignSpec, DiagUnderlineSpec, LiveDiagPos, OffsetEncoding,
    apply_diag_show_batch, apply_semantic_tokens_batch, buf_loaded_line_count, clear_diag_ns_range,
    resolve_diag_location_extmarks, resolve_hl_group_by_name, resolve_lsp_ranges,
    set_diag_location_extmarks,
};
use std::cell::{Cell, RefCell};
use std::collections::{BTreeMap, HashMap, HashSet};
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
    /// A position is not an `i32`: its number is in the table of `extra_ref`.
    inexact_position: bool,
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
            inexact_position: false,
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

/// Places location extmarks for `diags` in `bufnr`/`loc_ns` and records each extmark ID on the
/// corresponding `StoredDiagnostic`. Returns `true` when `diags` is empty or placement succeeds.
fn place_location_extmarks(
    bufnr: i32,
    loc_ns: i64,
    coords: &[(i32, i32, Option<i32>, Option<i32>)],
    diags: &mut [StoredDiagnostic],
) -> bool {
    if diags.is_empty() {
        return true;
    }
    // The caller places them in Lua, where a number that is no integer raises nvim's error.
    if diags.iter().any(|d| d.inexact_position) {
        return false;
    }
    let mut ids = Vec::with_capacity(diags.len());
    if !set_diag_location_extmarks(bufnr, loc_ns, coords, &mut ids) {
        return false;
    }
    for (d, &id) in diags.iter_mut().zip(ids.iter()) {
        d.extmark_id = id;
    }
    true
}

/// Resolves UTF-8/UTF-16/UTF-32 LSP `(start_line, start_char, end_line, end_char)` tuples into
/// byte columns for `bufnr`. Returns `None` if resolution fails (e.g. unloaded buffer).
fn resolve_lsp_cols(
    bufnr: i32,
    encoding: OffsetEncoding,
    raw_ranges: &[(i32, i32, i32, i32)],
) -> Option<Vec<(i32, i32)>> {
    let mut cols = Vec::with_capacity(raw_ranges.len());
    if !raw_ranges.is_empty() && !resolve_lsp_ranges(bufnr, encoding, raw_ranges, &mut cols) {
        return None;
    }
    Some(cols)
}

/// Fuzzy-matches a NUL-terminated Lua string slice against `pptr`.
/// Returns `None` when `vslice` contains an interior NUL (caller falls back to Lua),
/// `Some(None)` on no match (`i32::MIN`), or `Some(Some(score))` on match.
fn fuzzy_score_lua_string(vslice: &[u8], pptr: *const u8) -> Option<Option<i32>> {
    if vslice.contains(&0) {
        return None;
    }
    let vptr = if vslice.is_empty() {
        c"".as_ptr().cast::<u8>()
    } else {
        vslice.as_ptr()
    };
    // SAFETY: Lua strings are NUL-terminated (empty uses static NUL) and free of interior NULs.
    let score = unsafe {
        reovim_state::upcalls_l4_display::reovim_upcall_l4d_fuzzy_match_str(vptr.cast_mut(), pptr)
    };
    Some((score != i32::MIN).then_some(score))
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
    lua: Option<LuaStack>,
    owned_ref: i32,
}

impl Drop for DiagHookGuard {
    fn drop(&mut self) {
        DIAG_CHANGED_HOOK.with(|c| c.set(self.prev));
        if self.owned_ref != LUA_NOREF
            && let Some(lua) = self.lua
        {
            lua.unref_registry(LUA_REGISTRYINDEX, self.owned_ref);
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
        lua: None,
        owned_ref: LUA_NOREF,
    }
}

/// If a zero-C-marshal `DiagnosticChanged` dispatch is active and `tbl_idx` is its event table
/// (`event == "DiagnosticChanged"`, `buf == hook_buf`, `data == nil`, `id != skip_id`), injects
/// `tbl.data = { diagnostics = <fresh Lua tables> }` directly onto the Lua stack.
pub(super) fn maybe_inject_diag_changed_data(lua: LuaStack, tbl_idx: i32) {
    let Some(hook) = DIAG_CHANGED_HOOK.with(Cell::get) else {
        return;
    };
    if lua.type_at(tbl_idx) != LUA_TTABLE {
        return;
    }
    let base = lua.get_top();
    if hook.skip_id > 0 {
        lua.get_field(tbl_idx, c"id");
        let is_skip = lua.type_at(-1) == LUA_TNUMBER && (lua.to_integer(-1) as i64) == hook.skip_id;
        lua.set_top(base);
        if is_skip {
            return;
        }
    }

    lua.get_field(tbl_idx, c"event");
    let is_diag_ev = lua.type_at(-1) == LUA_TSTRING && lua.bytes_at(-1) == b"DiagnosticChanged";
    lua.set_top(base);
    if !is_diag_ev {
        return;
    }

    lua.get_field(tbl_idx, c"buf");
    let is_same_buf = lua.type_at(-1) == LUA_TNUMBER && (lua.to_integer(-1) as i32) == hook.bufnr;
    lua.set_top(base);
    if !is_same_buf {
        return;
    }

    lua.get_field(tbl_idx, c"data");
    let has_data = lua.type_at(-1) != LUA_TNIL;
    lua.set_top(base);
    if has_data {
        return;
    }

    // Fast path: invoke LuaJIT-compiled template cloner when available.
    if hook.mat_fn_ref != LUA_NOREF {
        let _suspend = suspend_diag_changed_hook();
        lua.raw_geti(LUA_REGISTRYINDEX, hook.mat_fn_ref);
        if lua.pcall(0, 1, 0) == 0 && lua.type_at(-1) == LUA_TTABLE {
            let diags_tbl = lua.get_top();
            lua.create_table(0, 1);
            lua.push_value(diags_tbl);
            lua.set_field(-2, c"diagnostics");
            lua.set_field(tbl_idx, c"data");
            lua.set_top(base);
            return;
        }
        lua.set_top(base);
    }

    // Fallback: materialize fresh `{ diagnostics = [...] }` directly from the Rust store.
    let keys = push_key_slots(lua);
    let cap: usize = STORE.with(|cell| {
        cell.borrow()
            .bufs
            .get(&hook.bufnr)
            .and_then(|m| m.get(&hook.namespace))
            .map_or(0, |ns_store| ns_store.diags.len())
    });
    lua.create_table(cap.min(i32::MAX as usize) as i32, 0);
    let diags_tbl = lua.get_top();

    let res: Result<(), String> = STORE.with(|cell| {
        let store = cell.borrow();
        if let Some(ns_map) = store.bufs.get(&hook.bufnr)
            && let Some(ns_store) = ns_map.get(&hook.namespace)
        {
            for (idx, d) in ns_store.diags.iter().enumerate() {
                push_stored_diagnostic(lua, d, &ns_store.strings, &keys, None, true)?;
                lua.raw_seti(diags_tbl, (idx + 1) as i32);
            }
        }
        Ok(())
    });

    if res.is_err() {
        lua.set_top(base);
        return;
    }

    lua.create_table(0, 1);
    lua.push_value(diags_tbl);
    lua.set_field(-2, c"diagnostics");
    lua.set_field(tbl_idx, c"data");
    lua.set_top(base);
}

/// Register diagnostic store and semantic-tokens batch functions on `vim.rvim`.
pub(super) fn register(lua: LuaStack) {
    lua.get_field(-1, c"rvim");
    if lua.type_at(-1) != LUA_TTABLE {
        lua.set_top(-2);
        lua.create_table(0, 16);
        lua.push_value(-1);
        lua.set_field(-3, c"rvim");
    }

    let funcs: &[(&std::ffi::CStr, SafeLuaFn)] = &[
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
        lua.push_cclosure(func, 0);
        lua.set_field(-2, name);
    }
    lua.set_top(-2);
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
fn apply_diag_known_field(
    lua: LuaStack,
    store: &mut DiagnosticStore,
    arena: &mut Vec<u8>,
    last_src: &mut StrSpan,
    d: &mut StoredDiagnostic,
    seen: &mut u16,
    kbytes: &[u8],
) -> Result<bool, String> {
    let vtype = lua.type_at(-1);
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
            *seen |= SEEN_LNUM;
            Ok(store_position(lua, &mut d.lnum, &mut d.inexact_position))
        }
        b"col" => {
            if vtype == LUA_TNUMBER {
                *seen |= SEEN_COL;
                Ok(store_position(lua, &mut d.col, &mut d.inexact_position))
            } else {
                // Upstream `norm_diag`: `d.col = d.col or 0`, so both `nil` and `false` normalize
                // to the default `0` rather than surviving as extra keys.
                Ok(vtype == LUA_TNIL || (vtype == LUA_TBOOLEAN && !lua.to_bool(-1)))
            }
        }
        b"end_lnum" => {
            if vtype == LUA_TNUMBER {
                *seen |= SEEN_END_LNUM;
                Ok(store_position(
                    lua,
                    &mut d.end_lnum,
                    &mut d.inexact_position,
                ))
            } else {
                // Upstream `norm_diag`: `d.end_lnum = d.end_lnum or d.lnum`.
                Ok(vtype == LUA_TNIL || (vtype == LUA_TBOOLEAN && !lua.to_bool(-1)))
            }
        }
        b"end_col" => {
            if vtype == LUA_TNUMBER {
                *seen |= SEEN_END_COL;
                Ok(store_position(lua, &mut d.end_col, &mut d.inexact_position))
            } else {
                // Upstream `norm_diag`: `d.end_col = d.end_col or d.col or 0`.
                Ok(vtype == LUA_TNIL || (vtype == LUA_TBOOLEAN && !lua.to_bool(-1)))
            }
        }
        b"severity" => {
            *seen |= SEEN_SEVERITY;
            match vtype {
                LUA_TNIL => d.severity = 1,
                LUA_TNUMBER => {
                    let num = lua.to_number(-1);
                    if let Some(sev) = exact_i32_severity(num) {
                        d.severity = sev;
                    } else {
                        lua.push_value(-1);
                        d.severity_ref = store.make_ref(lua);
                        d.severity = 0;
                    }
                }
                LUA_TSTRING => {
                    let sb = lua.bytes_at(-1);
                    if let Some(sev) = parse_severity_str(sb) {
                        d.severity = sev;
                    } else {
                        let bad = String::from_utf8_lossy(sb).into_owned();
                        return Err(format!("Invalid severity: {bad}"));
                    }
                }
                // Upstream: `d.severity and to_severity(d.severity) or ERROR`; `false` maps
                // to ERROR and other values pass through unchanged.
                LUA_TBOOLEAN if !lua.to_bool(-1) => d.severity = 1,
                _ => {
                    lua.push_value(-1);
                    d.severity_ref = store.make_ref(lua);
                    d.severity = 0;
                }
            }
            Ok(true)
        }
        b"message" => {
            *seen |= SEEN_MESSAGE;
            if vtype == LUA_TSTRING {
                d.message = arena_push(arena, lua.bytes_at(-1));
            } else if vtype != LUA_TNIL {
                lua.push_value(-1);
                d.message_ref = store.make_ref(lua);
            }
            Ok(true)
        }
        b"source" => {
            *seen |= SEEN_SOURCE;
            if vtype == LUA_TSTRING {
                d.source = arena_push_dedup(arena, lua.bytes_at(-1), last_src);
            } else if vtype != LUA_TNIL {
                lua.push_value(-1);
                d.source_ref = store.make_ref(lua);
            }
            Ok(true)
        }
        b"code" => {
            *seen |= SEEN_CODE;
            match vtype {
                LUA_TNUMBER => {
                    let n = lua.to_number(-1);
                    let i = n as i64;
                    if (i as f64) == n {
                        d.code = DiagCode::Int(i);
                    } else {
                        lua.push_value(-1);
                        d.code = DiagCode::Ref(store.make_ref(lua));
                    }
                }
                LUA_TSTRING => {
                    d.code = DiagCode::Span(arena_push(arena, lua.bytes_at(-1)));
                }
                LUA_TNIL => {}
                _ => {
                    lua.push_value(-1);
                    d.code = DiagCode::Ref(store.make_ref(lua));
                }
            }
            Ok(true)
        }
        b"_tags" => {
            *seen |= SEEN_TAGS;
            if vtype == LUA_TTABLE {
                let tags_tbl = lua.get_top();
                let mut bits = 0u8;
                let mut simple = is_plain_table_lua(lua, tags_tbl);
                if simple {
                    lua.push_nil();
                    while lua.next(tags_tbl) {
                        if lua.type_at(-2) == LUA_TSTRING && lua.type_at(-1) == LUA_TBOOLEAN {
                            // Only `true` values are representable as bits; a `false`
                            // entry must round-trip through `get()`, so keep the table.
                            let tk = lua.bytes_at(-2);
                            let tv = lua.to_bool(-1);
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
                        lua.set_top(-2);
                        if !simple {
                            lua.set_top(-2);
                            break;
                        }
                    }
                }
                if simple {
                    d.tags = bits;
                } else {
                    lua.push_value(tags_tbl);
                    d.tags_ref = store.make_ref(lua);
                }
            } else if vtype != LUA_TNIL {
                lua.push_value(-1);
                d.tags_ref = store.make_ref(lua);
            }
            Ok(true)
        }
        b"user_data" => {
            *seen |= SEEN_USER_DATA;
            if vtype != LUA_TNIL {
                lua.push_value(-1);
                d.user_data = UserDataStore::Ref(store.make_ref(lua));
            }
            Ok(true)
        }
        b"bufnr" | b"namespace" | b"_extmark_id" => Ok(true),
        _ => Ok(false),
    }
}

/// Parses a single Lua diagnostic table at `tbl_idx` into `StoredDiagnostic`, appending string
/// bytes into `arena`.
/// Stores the number on top of the stack as a position. One that is not an `i32` is stored as the
/// nearest `i32` for sorting and drawing, and `false` is returned: the caller keeps the number itself
/// as an extra key, which wins over the stored position whenever Lua gets the diagnostic.
fn store_position(lua: LuaStack, slot: &mut i32, inexact: &mut bool) -> bool {
    *slot = lua.to_number(-1) as i32;
    let exact = lua.exact_i32(-1).is_some();
    *inexact |= !exact;
    exact
}

/// Pushes the number `d` was given for `field`, or the stored position when that is exact.
fn push_position(lua: LuaStack, d: &StoredDiagnostic, field: &[u8], stored: i32) {
    let top = lua.get_top();
    if d.inexact_position {
        lua.raw_geti(LUA_REGISTRYINDEX, d.extra_ref);
        lua.push_bytes(field);
        lua.raw_get(top + 1);
        if lua.type_at(-1) == LUA_TNUMBER {
            lua.remove(top + 1);
            return;
        }
        lua.set_top(top);
    }
    lua.push_integer(stored as isize);
}

/// `norm_diag()` copies `lnum`/`col` to an absent end position: an exact number kept as an extra key
/// is copied too.
fn copy_extra_position(lua: LuaStack, extra_ref: i32, from: &[u8], to: &[u8]) {
    if extra_ref == LUA_NOREF {
        return;
    }
    let top = lua.get_top();
    lua.raw_geti(LUA_REGISTRYINDEX, extra_ref);
    lua.push_bytes(to);
    lua.push_bytes(from);
    lua.raw_get(top + 1);
    if lua.type_at(-1) == LUA_TNUMBER {
        lua.raw_set(top + 1);
    }
    lua.set_top(top);
}

fn parse_diagnostic_table(
    lua: LuaStack,
    store: &mut DiagnosticStore,
    arena: &mut Vec<u8>,
    last_src: &mut StrSpan,
    bufnr: i32,
    namespace: i64,
    tbl_idx: i32,
) -> Result<StoredDiagnostic, String> {
    let base_top = lua.get_top();
    let mut d = StoredDiagnostic::new(bufnr, namespace);
    let mut seen: u16 = 0;
    let mut has_extra = false;

    if lua.get_metatable(tbl_idx) {
        d.mt_ref = store.make_ref(lua);
    }

    lua.push_nil();
    while lua.next(tbl_idx) {
        let ktype = lua.type_at(-2);
        let is_known = if ktype == LUA_TSTRING {
            let kbytes = lua.bytes_at(-2);
            match apply_diag_known_field(lua, store, arena, last_src, &mut d, &mut seen, kbytes) {
                Ok(known) => known,
                Err(e) => {
                    lua.set_top(base_top);
                    store.unref_diag(lua, &mut d);
                    return Err(e);
                }
            }
        } else {
            false
        };

        if !is_known {
            if !has_extra {
                lua.create_table(0, 2);
                d.extra_ref = store.make_ref(lua);
                has_extra = true;
            }
            lua.raw_geti(LUA_REGISTRYINDEX, d.extra_ref);
            lua.push_value(-3);
            lua.push_value(-3);
            lua.raw_set(-3);
            lua.set_top(-2);
        }

        lua.set_top(-2);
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
            lua.get_field(tbl_idx, cname);
            if lua.type_at(-1) != LUA_TNIL
                && let Err(e) =
                    apply_diag_known_field(lua, store, arena, last_src, &mut d, &mut seen, kbytes)
            {
                lua.set_top(base_top);
                store.unref_diag(lua, &mut d);
                return Err(e);
            }
            lua.set_top(base_top);
        }
    }

    lua.set_top(base_top);

    if seen & SEEN_LNUM == 0 {
        store.unref_diag(lua, &mut d);
        return Err("diagnostic.lnum: expected number, got nil".to_owned());
    }
    if seen & SEEN_COL == 0 {
        d.col = 0;
    }
    if seen & SEEN_END_LNUM == 0 {
        d.end_lnum = d.lnum;
        copy_extra_position(lua, d.extra_ref, b"lnum", b"end_lnum");
    }
    if seen & SEEN_END_COL == 0 {
        d.end_col = d.col;
        copy_extra_position(lua, d.extra_ref, b"col", b"end_col");
    }
    Ok(d)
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

/// Sets `tbl[key] = val` (popping key and value), using `lua_rawset` for plain tables and
/// `lua_settable` when `tbl` has a metatable.
#[inline]
fn table_set(lua: LuaStack, tbl_idx: i32, plain: bool) {
    if plain {
        lua.raw_set(tbl_idx);
    } else {
        lua.set_table(tbl_idx);
    }
}

/// `vim.rvim.diag_set(bufnr, namespace, location_ns_or_nil, diagnostics_tbl, mutate_input)`
/// Returns `(ok, extmarks_placed, err_msg_or_nil)`.
extern "C-unwind" fn diag_set(lua: LuaStack) -> i32 {
    if lua.type_at(1) != LUA_TNUMBER
        || lua.type_at(2) != LUA_TNUMBER
        || lua.type_at(4) != LUA_TTABLE
    {
        lua.push_bool(false);
        lua.push_bool(false);
        lua.push_nil();
        return 3;
    }
    let bufnr = lua.to_integer(1) as i32;
    let namespace = lua.to_integer(2) as i64;
    let location_ns = if lua.type_at(3) == LUA_TNUMBER {
        Some(lua.to_integer(3) as i64)
    } else {
        None
    };
    let mutate_input = lua.to_bool(5);
    let count = lua.obj_len(4);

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
        store.ensure_state(lua.as_ptr());
        let plain_list = is_plain_table_lua(lua, 4);
        for i in 1..=count {
            table_geti_lua(lua, 4, i as i32, plain_list);
            let etype = lua.type_at(-1);
            if etype != LUA_TTABLE {
                lua.set_top(-2);
                store.unref_vec(lua, &mut parsed);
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
            let tbl_idx = lua.get_top();
            match parse_diagnostic_table(
                lua,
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
                    lua.set_top(-2);
                    store.unref_vec(lua, &mut parsed);
                    return Err(e);
                }
            }
            lua.set_top(-2);
        }
        Ok(())
    });

    if let Err(err_msg) = parse_res {
        lua.push_bool(false);
        lua.push_bool(false);
        lua.push_bytes(err_msg.as_bytes());
        return 3;
    }

    let extmarks_placed = location_ns
        .is_some_and(|loc_ns| place_location_extmarks(bufnr, loc_ns, &coords, &mut parsed));

    if mutate_input && !parsed.is_empty() {
        let k_base = lua.get_top();
        lua.push_bytes(b"bufnr");
        lua.push_bytes(b"namespace");
        lua.push_bytes(b"severity");
        lua.push_bytes(b"col");
        lua.push_bytes(b"end_lnum");
        lua.push_bytes(b"end_col");
        lua.push_bytes(b"_extmark_id");
        let k_bufnr = k_base + 1;
        let k_ns = k_base + 2;
        let k_sev = k_base + 3;
        let k_col = k_base + 4;
        let k_elnum = k_base + 5;
        let k_ecol = k_base + 6;
        let k_eid = k_base + 7;

        let plain_list = is_plain_table_lua(lua, 4);
        for (idx, d) in parsed.iter().enumerate() {
            table_geti_lua(lua, 4, (idx + 1) as i32, plain_list);
            let plain_elem = d.mt_ref == LUA_NOREF;
            lua.push_value(k_bufnr);
            lua.push_integer(d.bufnr as isize);
            table_set(lua, -3, plain_elem);
            lua.push_value(k_ns);
            lua.push_integer(d.namespace as isize);
            table_set(lua, -3, plain_elem);
            lua.push_value(k_sev);
            if d.severity_ref != LUA_NOREF {
                lua.raw_geti(LUA_REGISTRYINDEX, d.severity_ref);
            } else {
                lua.push_integer(d.severity as isize);
            }
            table_set(lua, -3, plain_elem);
            lua.push_value(k_col);
            push_position(lua, d, b"col", d.col);
            table_set(lua, -3, plain_elem);
            lua.push_value(k_elnum);
            push_position(lua, d, b"end_lnum", d.end_lnum);
            table_set(lua, -3, plain_elem);
            lua.push_value(k_ecol);
            push_position(lua, d, b"end_col", d.end_col);
            table_set(lua, -3, plain_elem);
            if extmarks_placed && d.extmark_id != 0 {
                lua.push_value(k_eid);
                lua.push_integer(d.extmark_id as isize);
                table_set(lua, -3, plain_elem);
            }
            lua.set_top(-2);
        }
        lua.set_top(k_base);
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
        store.ensure_state(lua.as_ptr());
        if let Some(ns_map) = store.bufs.get_mut(&bufnr)
            && let Some(mut old) = ns_map.remove(&namespace)
        {
            store.unref_vec(lua, &mut old.diags);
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

    lua.push_bool(true);
    lua.push_bool(extmarks_placed);
    lua.push_nil();
    lua.push_bool(is_simple);
    if push_ids {
        lua.create_table(ids_snapshot.len() as i32, 0);
        for (idx, &id) in ids_snapshot.iter().enumerate() {
            lua.push_integer(id as isize);
            lua.raw_seti(-2, (idx + 1) as i32);
        }
    } else {
        lua.push_nil();
    }
    lua.push_bool(needs_convert);
    6
}

/// Fast path for `vim.lsp.diagnostic.on_publish_diagnostics`: converts LSP `lsp.Diagnostic[]`
/// directly into the Rust diagnostic store + location extmarks in one pass without allocating
/// intermediate Lua tables or buffer line strings.
///
/// `vim.rvim.lsp_diag_set(bufnr, namespace, location_ns_or_nil, lsp_diags_tbl, encoding_str)`
/// Returns `(ok, extmarks_placed)`. Returns `(false, false)` to trigger the Lua fallback.
extern "C-unwind" fn lsp_diag_set(lua: LuaStack) -> i32 {
    if lua.type_at(1) != LUA_TNUMBER
        || lua.type_at(2) != LUA_TNUMBER
        || lua.type_at(4) != LUA_TTABLE
        || lua.type_at(5) != LUA_TSTRING
    {
        lua.push_bool(false);
        lua.push_bool(false);
        return 2;
    }
    let bufnr = lua.to_integer(1) as i32;
    let namespace = lua.to_integer(2) as i64;
    let location_ns = if lua.type_at(3) == LUA_TNUMBER {
        Some(lua.to_integer(3) as i64)
    } else {
        None
    };
    let Some(encoding) = parse_encoding_bytes(lua.bytes_at(5)) else {
        lua.push_bool(false);
        lua.push_bool(false);
        return 2;
    };

    let count = lua.obj_len(4);
    let mut parsed = Vec::with_capacity(count);
    let mut strings = Vec::with_capacity(count.saturating_mul(32));
    let mut last_src = StrSpan::NONE;
    let mut raw_ranges = Vec::with_capacity(count);
    let mut is_simple_lsp = true;

    // Cache interned LSP key strings once to avoid 100k+ C-string hashes on 10k bursts.
    lua.check_stack(24);
    let k_base = lua.get_top();
    let push_k = |b: &[u8]| -> i32 {
        lua.push_bytes(b);
        lua.get_top()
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
        store.ensure_state(lua.as_ptr());
        let base = lua.get_top();
        // Fall back to Lua if the diagnostics list or any nested table has a metatable.
        if !is_plain_table_lua(lua, 4) {
            lua.set_top(base);
            return false;
        }
        for i in 1..=count {
            lua.raw_geti(4, i as i32);
            if !is_plain_table_lua(lua, -1) {
                lua.set_top(base);
                store.unref_vec(lua, &mut parsed);
                return false;
            }
            let diag_idx = lua.get_top();

            // range.start.{line, character} and range.end.{line, character}
            lua.push_value(k_range);
            lua.raw_get(diag_idx);
            if !is_plain_table_lua(lua, -1) {
                lua.set_top(base);
                store.unref_vec(lua, &mut parsed);
                return false;
            }
            let range_idx = lua.get_top();

            lua.push_value(k_start);
            lua.raw_get(range_idx);
            if !is_plain_table_lua(lua, -1) {
                lua.set_top(base);
                store.unref_vec(lua, &mut parsed);
                return false;
            }
            let start_idx = lua.get_top();
            lua.push_value(k_line);
            lua.raw_get(start_idx);
            let Some(start_line) = lua.exact_i32(-1).filter(|line| *line >= 0) else {
                lua.set_top(base);
                store.unref_vec(lua, &mut parsed);
                return false;
            };
            lua.set_top(start_idx);
            lua.push_value(k_char);
            lua.raw_get(start_idx);
            let Some(start_char) = lua.exact_i32(-1) else {
                lua.set_top(base);
                store.unref_vec(lua, &mut parsed);
                return false;
            };
            lua.set_top(range_idx);

            lua.push_value(k_end);
            lua.raw_get(range_idx);
            if !is_plain_table_lua(lua, -1) {
                lua.set_top(base);
                store.unref_vec(lua, &mut parsed);
                return false;
            }
            let end_idx = lua.get_top();
            lua.push_value(k_line);
            lua.raw_get(end_idx);
            let Some(end_line) = lua.exact_i32(-1).filter(|line| *line >= 0) else {
                lua.set_top(base);
                store.unref_vec(lua, &mut parsed);
                return false;
            };
            lua.set_top(end_idx);
            lua.push_value(k_char);
            lua.raw_get(end_idx);
            let Some(end_char) = lua.exact_i32(-1) else {
                lua.set_top(base);
                store.unref_vec(lua, &mut parsed);
                return false;
            };
            lua.set_top(diag_idx);

            // message must be string on fast path
            lua.push_value(k_message);
            lua.raw_get(diag_idx);
            if lua.type_at(-1) != LUA_TSTRING {
                lua.set_top(base);
                store.unref_vec(lua, &mut parsed);
                return false;
            }
            let msg_span = arena_push(&mut strings, lua.bytes_at(-1));
            lua.set_top(diag_idx);

            let mut d = StoredDiagnostic::new(bufnr, namespace);
            d.lnum = start_line;
            d.end_lnum = end_line;
            d.message = msg_span;

            // severity
            lua.push_value(k_severity);
            lua.raw_get(diag_idx);
            match lua.type_at(-1) {
                LUA_TNIL => d.severity = 1,
                LUA_TNUMBER => {
                    let num = lua.to_number(-1);
                    if let Some(sev) = exact_i32_severity(num) {
                        d.severity = sev;
                    } else {
                        lua.push_value(-1);
                        d.severity_ref = store.make_ref(lua);
                        d.severity = 0;
                    }
                }
                LUA_TSTRING => {
                    let sb = lua.bytes_at(-1);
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
                        lua.set_top(base);
                        store.unref_vec(lua, &mut parsed);
                        return false;
                    };
                    d.severity = sev;
                }
                _ => {
                    lua.set_top(base);
                    store.unref_vec(lua, &mut parsed);
                    return false;
                }
            }
            lua.set_top(diag_idx);

            // source
            lua.push_value(k_source);
            lua.raw_get(diag_idx);
            if lua.type_at(-1) == LUA_TSTRING {
                d.source = arena_push_dedup(&mut strings, lua.bytes_at(-1), &mut last_src);
            } else if lua.type_at(-1) != LUA_TNIL {
                lua.push_value(-1);
                d.source_ref = store.make_ref(lua);
            }
            lua.set_top(diag_idx);

            // code
            lua.push_value(k_code);
            lua.raw_get(diag_idx);
            match lua.type_at(-1) {
                LUA_TNIL => {}
                LUA_TSTRING => {
                    d.code = DiagCode::Span(arena_push(&mut strings, lua.bytes_at(-1)));
                }
                LUA_TNUMBER => {
                    let n = lua.to_number(-1);
                    let iv = n as i64;
                    if (iv as f64) == n {
                        d.code = DiagCode::Int(iv);
                    } else {
                        lua.push_value(-1);
                        d.code = DiagCode::Ref(store.make_ref(lua));
                    }
                }
                _ => {
                    lua.push_value(-1);
                    d.code = DiagCode::Ref(store.make_ref(lua));
                }
            }
            lua.set_top(diag_idx);

            // tags
            lua.push_value(k_tags);
            lua.raw_get(diag_idx);
            if lua.type_at(-1) == LUA_TTABLE {
                let tags_idx = lua.get_top();
                if !is_plain_table_lua(lua, tags_idx) {
                    lua.set_top(base);
                    store.unref_diag(lua, &mut d);
                    store.unref_vec(lua, &mut parsed);
                    return false;
                }
                let tlen = lua.obj_len(tags_idx);
                for ti in 1..=tlen {
                    lua.raw_geti(tags_idx, ti as i32);
                    if lua.type_at(-1) != LUA_TNUMBER {
                        lua.set_top(base);
                        store.unref_diag(lua, &mut d);
                        store.unref_vec(lua, &mut parsed);
                        return false;
                    }
                    match lua.to_integer(-1) {
                        1 => d.tags |= TAG_UNNECESSARY,
                        2 => d.tags |= TAG_DEPRECATED,
                        _ => {
                            lua.set_top(base);
                            store.unref_diag(lua, &mut d);
                            store.unref_vec(lua, &mut parsed);
                            return false;
                        }
                    }
                    lua.set_top(-2);
                }
            } else if lua.type_at(-1) != LUA_TNIL {
                lua.set_top(base);
                store.unref_diag(lua, &mut d);
                store.unref_vec(lua, &mut parsed);
                return false;
            }
            lua.set_top(diag_idx);

            lua.push_value(diag_idx);
            d.user_data = UserDataStore::LspRef(store.make_ref(lua));

            if is_simple_lsp {
                // `diag_idx` is already verified plain (`is_plain_table`); verify only standard LSP fields.
                lua.push_nil();
                while lua.next(diag_idx) {
                    if lua.type_at(-2) != LUA_TSTRING {
                        is_simple_lsp = false;
                        lua.set_top(diag_idx);
                        break;
                    }
                    let kb = lua.bytes_at(-2);
                    if !matches!(
                        kb,
                        b"range" | b"severity" | b"code" | b"source" | b"message" | b"tags"
                    ) {
                        is_simple_lsp = false;
                        lua.set_top(diag_idx);
                        break;
                    }
                    lua.set_top(-2);
                }
            }

            raw_ranges.push((start_line, start_char, end_line, end_char));
            parsed.push(d);
            lua.set_top(base);
        }
        true
    });

    lua.set_top(k_base);

    if !ok {
        lua.push_bool(false);
        lua.push_bool(false);
        return 2;
    }

    let Some(cols) = resolve_lsp_cols(bufnr, encoding, &raw_ranges) else {
        STORE.with(|cell| {
            let mut store = cell.borrow_mut();
            store.unref_vec(lua, &mut parsed);
        });
        lua.push_bool(false);
        lua.push_bool(false);
        return 2;
    };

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

    let extmarks_placed = location_ns
        .is_some_and(|loc_ns| place_location_extmarks(bufnr, loc_ns, &coords, &mut parsed));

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
        store.ensure_state(lua.as_ptr());
        if let Some(ns_map) = store.bufs.get_mut(&bufnr)
            && let Some(mut old) = ns_map.remove(&namespace)
        {
            store.unref_vec(lua, &mut old.diags);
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

    lua.push_bool(true);
    lua.push_bool(extmarks_placed);
    lua.push_bool(is_simple_lsp);
    if push_meta {
        lua.create_table((meta_snapshot.len() * 3) as i32, 0);
        for (idx, &(scol, ecol, eid)) in meta_snapshot.iter().enumerate() {
            let base_i = (idx * 3) as i32;
            lua.push_integer(scol as isize);
            lua.raw_seti(-2, base_i + 1);
            lua.push_integer(ecol as isize);
            lua.raw_seti(-2, base_i + 2);
            lua.push_integer(eid as isize);
            lua.raw_seti(-2, base_i + 3);
        }
    } else {
        lua.push_nil();
    }
    4
}

/// `vim.rvim.diag_set_extmark_ids(bufnr, namespace, ids_tbl)`
extern "C-unwind" fn diag_set_extmark_ids(lua: LuaStack) -> i32 {
    if lua.type_at(1) != LUA_TNUMBER
        || lua.type_at(2) != LUA_TNUMBER
        || lua.type_at(3) != LUA_TTABLE
    {
        return 0;
    }
    let bufnr = lua.to_integer(1) as i32;
    let namespace = lua.to_integer(2) as i64;
    STORE.with(|cell| {
        let mut store = cell.borrow_mut();
        let plain_ids = is_plain_table_lua(lua, 3);
        if let Some(ns_map) = store.bufs.get_mut(&bufnr)
            && let Some(ns_store) = ns_map.get_mut(&namespace)
        {
            for (idx, d) in ns_store.diags.iter_mut().enumerate() {
                table_geti_lua(lua, 3, (idx + 1) as i32, plain_ids);
                if lua.type_at(-1) == LUA_TNUMBER {
                    d.extmark_id = lua.to_integer(-1) as u32;
                }
                lua.set_top(-2);
            }
        }
    });
    0
}

/// `vim.rvim.diag_place_extmarks(bufnr, namespace, location_ns) -> bool`
extern "C-unwind" fn diag_place_extmarks(lua: LuaStack) -> i32 {
    if lua.type_at(1) != LUA_TNUMBER
        || lua.type_at(2) != LUA_TNUMBER
        || lua.type_at(3) != LUA_TNUMBER
    {
        lua.push_bool(false);
        return 1;
    }
    let bufnr = lua.to_integer(1) as i32;
    let namespace = lua.to_integer(2) as i64;
    let location_ns = lua.to_integer(3) as i64;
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
        place_location_extmarks(bufnr, location_ns, &coords, &mut ns_store.diags)
    });
    lua.push_bool(ok);
    1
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
                let Some(id) = resolve_hl_group_by_name(&s) else {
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
extern "C-unwind" fn diag_show_bulk(lua: LuaStack) -> i32 {
    if lua.type_at(1) != LUA_TNUMBER
        || lua.type_at(2) != LUA_TNUMBER
        || lua.type_at(3) != LUA_TTABLE
        || lua.type_at(4) != LUA_TNUMBER
    {
        lua.push_bool(false);
        lua.push_bool(true);
        lua.push_integer(0);
        lua.push_bool(false);
        return 4;
    }
    let bufnr = lua.to_integer(1) as i32;
    let namespace = lua.to_integer(2) as i64;
    let mode = lua.to_integer(4) as i32;
    let cursor_idx = if lua.type_at(5) == LUA_TNUMBER {
        (lua.to_integer(5).max(0)) as usize
    } else {
        0
    };
    let budget_ns = if lua.type_at(6) == LUA_TNUMBER {
        (lua.to_integer(6).max(0)) as u64
    } else {
        3_000_000
    };
    let base = lua.get_top();
    let vp_ranges = parse_vp_ranges(lua, 7);
    lua.set_top(base);
    let skip_ranges = parse_vp_ranges(lua, 8);
    lua.set_top(base);

    let severity_sort = {
        lua.get_field(3, c"severity_sort");
        let v = if lua.type_at(-1) == LUA_TNUMBER {
            lua.to_integer(-1) as i32
        } else {
            0
        };
        lua.set_top(base);
        v
    };
    let location_ns = {
        lua.get_field(3, c"location_ns");
        let v = if lua.type_at(-1) == LUA_TNUMBER {
            Some(lua.to_integer(-1) as i64)
        } else {
            None
        };
        lua.set_top(base);
        v
    };
    let sync_extmarks = {
        lua.get_field(3, c"sync_extmarks");
        let v = lua.type_at(-1) == LUA_TBOOLEAN && lua.to_bool(-1);
        lua.set_top(base);
        v
    };

    let ul_spec = {
        lua.get_field(3, c"ul_ns");
        let ul_ns_opt = if lua.type_at(-1) == LUA_TNUMBER {
            Some(lua.to_integer(-1) as i64)
        } else {
            None
        };
        lua.set_top(base);
        if let Some(ul_ns) = ul_ns_opt {
            lua.get_field(3, c"ul_sev_mask");
            let sev_mask = if lua.type_at(-1) == LUA_TNUMBER {
                lua.to_integer(-1) as u8
            } else {
                0b11110
            };
            lua.set_top(base);
            let Some(hl_ids) = parse_hl_name_array(lua, 3, c"ul_hl") else {
                lua.set_top(base);
                lua.push_bool(false);
                lua.push_bool(true);
                lua.push_integer(0);
                lua.push_bool(false);
                return 4;
            };
            let priorities = parse_u16_array(lua, 3, c"ul_prio", 200);
            let [deprecated_hl_id, unnecessary_hl_id] =
                ["DiagnosticDeprecated", "DiagnosticUnnecessary"]
                    .map(|name| resolve_hl_group_by_name(name).unwrap_or(0));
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
        lua.get_field(3, c"sign_ns");
        let sign_ns_opt = if lua.type_at(-1) == LUA_TNUMBER {
            Some(lua.to_integer(-1) as i64)
        } else {
            None
        };
        lua.set_top(base);
        if let Some(sign_ns) = sign_ns_opt {
            lua.get_field(3, c"sign_sev_mask");
            let sev_mask = if lua.type_at(-1) == LUA_TNUMBER {
                lua.to_integer(-1) as u8
            } else {
                0b11110
            };
            lua.set_top(base);
            let texts = parse_cstr_array(lua, 3, c"sign_text");
            let Some(sign_hl_ids) = parse_hl_name_array(lua, 3, c"sign_hl") else {
                lua.set_top(base);
                lua.push_bool(false);
                lua.push_bool(true);
                lua.push_integer(0);
                lua.push_bool(false);
                return 4;
            };
            let Some(num_hl_ids) = parse_hl_name_array(lua, 3, c"sign_numhl") else {
                lua.set_top(base);
                lua.push_bool(false);
                lua.push_bool(true);
                lua.push_integer(0);
                lua.push_bool(false);
                return 4;
            };
            let Some(line_hl_ids) = parse_hl_name_array(lua, 3, c"sign_linehl") else {
                lua.set_top(base);
                lua.push_bool(false);
                lua.push_bool(true);
                lua.push_integer(0);
                lua.push_bool(false);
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
        lua.push_bool(true);
        lua.push_bool(true);
        lua.push_integer(0);
        lua.push_bool(false);
        return 4;
    }

    let Some(line_count) = buf_loaded_line_count(bufnr) else {
        lua.push_bool(false);
        lua.push_bool(true);
        lua.push_integer(0);
        lua.push_bool(false);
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
            for ns in [
                ul_spec.as_ref().map(|u| u.ns),
                sign_spec.as_ref().map(|s| s.ns),
            ]
            .into_iter()
            .flatten()
            {
                clear_diag_ns_range(bufnr, ns, slo, shi);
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

        let apply_items = |items: &mut [DiagShowItem]| -> bool {
            sort_items(items);
            apply_diag_show_batch(bufnr, items, ul_spec.as_ref(), sign_spec.as_ref())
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
                ok = apply_items(&mut items);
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
                    ok = apply_items(&mut items);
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
                    ok = apply_items(&mut vis);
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
                        if !chunk.is_empty() && !apply_items(&mut chunk) {
                            ok = false;
                            return;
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
                        ok = apply_items(&mut vis);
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

    lua.push_bool(ok);
    lua.push_bool(done);
    lua.push_integer(next_idx as isize);
    lua.push_bool(has_offscreen);
    4
}

enum RangeBound {
    Num(f64),
    NonNum(i32),
}

enum SeverityFilter {
    Any,
    ExactNum(f64),
    /// Stack index holding a truthy non-number, non-string, non-table severity filter.
    ExactRef(i32),
    Range {
        min: RangeBound,
        max: RangeBound,
    },
    Set {
        nums: Vec<f64>,
        /// Optional stack index of a Lua table mapping non-number truthy severities -> true.
        ref_tbl: Option<i32>,
    },
}

impl SeverityFilter {
    fn matches_entry(&self, lua: LuaStack, d: &StoredDiagnostic) -> Result<bool, String> {
        match self {
            SeverityFilter::Any => Ok(true),
            SeverityFilter::ExactNum(want) => {
                if d.severity_ref == LUA_NOREF {
                    Ok((d.severity as f64) == *want)
                } else {
                    lua.raw_geti(LUA_REGISTRYINDEX, d.severity_ref);
                    let matched = lua.type_at(-1) == LUA_TNUMBER && lua.to_number(-1) == *want;
                    lua.set_top(-2);
                    Ok(matched)
                }
            }
            SeverityFilter::ExactRef(slot) => {
                if d.severity_ref == LUA_NOREF {
                    Ok(false)
                } else {
                    lua.raw_geti(LUA_REGISTRYINDEX, d.severity_ref);
                    let matched = lua.raw_equal(-1, *slot);
                    lua.set_top(-2);
                    Ok(matched)
                }
            }
            SeverityFilter::Range { min, max } => {
                let d_num = if d.severity_ref == LUA_NOREF {
                    Ok(d.severity as f64)
                } else {
                    lua.raw_geti(LUA_REGISTRYINDEX, d.severity_ref);
                    let dt = lua.type_at(-1);
                    let res = if dt == LUA_TNUMBER {
                        Ok(lua.to_number(-1))
                    } else {
                        Err(dt)
                    };
                    lua.set_top(-2);
                    res
                };
                let d_val = match d_num {
                    Ok(v) => v,
                    Err(dt) => {
                        let mt = match min {
                            RangeBound::Num(_) => LUA_TNUMBER,
                            RangeBound::NonNum(t) => *t,
                        };
                        return Err(format!(
                            "attempt to compare {} with {}",
                            lua_type_name(dt),
                            lua_type_name(mt)
                        ));
                    }
                };
                let min_val = match min {
                    RangeBound::Num(v) => *v,
                    RangeBound::NonNum(t) => {
                        return Err(format!(
                            "attempt to compare number with {}",
                            lua_type_name(*t)
                        ));
                    }
                };
                if d_val.partial_cmp(&min_val).is_none_or(|ord| ord.is_gt()) {
                    return Ok(false);
                }
                let max_val = match max {
                    RangeBound::Num(v) => *v,
                    RangeBound::NonNum(t) => {
                        return Err(format!(
                            "attempt to compare number with {}",
                            lua_type_name(*t)
                        ));
                    }
                };
                Ok(d_val >= max_val)
            }
            SeverityFilter::Set { nums, ref_tbl } => {
                if d.severity_ref == LUA_NOREF {
                    let s = d.severity as f64;
                    Ok(nums.contains(&s))
                } else {
                    lua.raw_geti(LUA_REGISTRYINDEX, d.severity_ref);
                    let dt = lua.type_at(-1);
                    let matched = if dt == LUA_TNUMBER {
                        let s = lua.to_number(-1);
                        lua.set_top(-2);
                        nums.contains(&s)
                    } else if let Some(tbl_slot) = ref_tbl {
                        lua.raw_get(*tbl_slot);
                        let found = lua.to_bool(-1);
                        lua.set_top(-2);
                        found
                    } else {
                        lua.set_top(-2);
                        false
                    };
                    Ok(matched)
                }
            }
        }
    }
}

enum LnumFilter {
    Any,
    Num(f64),
    InvalidType(i32),
}

struct QueryOpts {
    namespaces: Option<Vec<i64>>,
    lnum: LnumFilter,
    severity: SeverityFilter,
    enabled: Option<bool>,
}

fn exact_i64(num: f64) -> Option<i64> {
    if num.is_finite() && num.fract() == 0.0 && num >= i64::MIN as f64 && num <= i64::MAX as f64 {
        Some(num as i64)
    } else {
        None
    }
}

fn parse_severity_bound(lua: LuaStack, idx: i32) -> Result<Option<RangeBound>, String> {
    match lua.type_at(idx) {
        LUA_TNIL => Ok(None),
        LUA_TBOOLEAN if !lua.to_bool(idx) => Ok(None),
        LUA_TNUMBER => Ok(Some(RangeBound::Num(lua.to_number(idx)))),
        LUA_TSTRING => {
            let sb = lua.bytes_at(idx);
            parse_severity_str(sb)
                .map(|v| Some(RangeBound::Num(v as f64)))
                .ok_or_else(|| format!("Invalid severity: {}", String::from_utf8_lossy(sb)))
        }
        other => Ok(Some(RangeBound::NonNum(other))),
    }
}

fn parse_query_opts(lua: LuaStack, opts_idx: i32) -> Result<QueryOpts, String> {
    let mut q = QueryOpts {
        namespaces: None,
        lnum: LnumFilter::Any,
        severity: SeverityFilter::Any,
        enabled: None,
    };
    if lua.type_at(opts_idx) != LUA_TTABLE {
        return Ok(q);
    }
    let base = lua.get_top();

    lua.get_field(opts_idx, c"namespace");
    match lua.type_at(-1) {
        LUA_TNIL => {}
        LUA_TBOOLEAN if !lua.to_bool(-1) => {}
        LUA_TNUMBER => {
            q.namespaces = Some(match exact_i64(lua.to_number(-1)) {
                Some(ns) => vec![ns],
                None => Vec::new(),
            });
        }
        LUA_TTABLE => {
            let ns_tbl = lua.get_top();
            let plain = is_plain_table_lua(lua, ns_tbl);
            let mut v = Vec::new();
            let mut i = 1i32;
            loop {
                table_geti_lua(lua, ns_tbl, i, plain);
                let et = lua.type_at(-1);
                if et == LUA_TNIL {
                    lua.set_top(-2);
                    break;
                }
                if et == LUA_TNUMBER
                    && let Some(ns) = exact_i64(lua.to_number(-1))
                {
                    v.push(ns);
                }
                lua.set_top(-2);
                i += 1;
            }
            q.namespaces = Some(v);
        }
        other => {
            lua.set_top(base);
            return Err(format!(
                "bad argument #1 to 'ipairs' (table expected, got {})",
                lua_type_name(other)
            ));
        }
    }
    lua.set_top(base);

    lua.get_field(opts_idx, c"lnum");
    match lua.type_at(-1) {
        LUA_TNIL => {}
        LUA_TBOOLEAN if !lua.to_bool(-1) => {}
        LUA_TNUMBER => {
            q.lnum = LnumFilter::Num(lua.to_number(-1));
        }
        other => {
            q.lnum = LnumFilter::InvalidType(other);
        }
    }
    lua.set_top(base);

    lua.get_field(opts_idx, c"enabled");
    if lua.type_at(-1) != LUA_TNIL {
        q.enabled = Some(lua.to_bool(-1));
    }
    lua.set_top(base);

    lua.get_field(opts_idx, c"severity");
    let stype = lua.type_at(-1);
    match stype {
        LUA_TNIL => {
            lua.set_top(base);
        }
        LUA_TBOOLEAN if !lua.to_bool(-1) => {
            lua.set_top(base);
        }
        LUA_TNUMBER => {
            q.severity = SeverityFilter::ExactNum(lua.to_number(-1));
            lua.set_top(base);
        }
        LUA_TSTRING => {
            let sb = lua.bytes_at(-1);
            match parse_severity_str(sb) {
                Some(v) => {
                    q.severity = SeverityFilter::ExactNum(v as f64);
                    lua.set_top(base);
                }
                None => {
                    let bad = String::from_utf8_lossy(sb).into_owned();
                    lua.set_top(base);
                    return Err(format!("Invalid severity: {bad}"));
                }
            }
        }
        LUA_TTABLE => {
            let sev_tbl = lua.get_top();
            lua.get_field(sev_tbl, c"min");
            let min_v = parse_severity_bound(lua, -1)?;
            lua.set_top(sev_tbl);
            lua.get_field(sev_tbl, c"max");
            let max_v = parse_severity_bound(lua, -1)?;
            lua.set_top(sev_tbl);
            if min_v.is_some() || max_v.is_some() {
                q.severity = SeverityFilter::Range {
                    min: min_v.unwrap_or(RangeBound::Num(4.0)),
                    max: max_v.unwrap_or(RangeBound::Num(1.0)),
                };
                lua.set_top(base);
            } else {
                let plain = is_plain_table_lua(lua, sev_tbl);
                let mut nums = Vec::new();
                let mut ref_tbl: Option<i32> = None;
                let mut i = 1i32;
                loop {
                    table_geti_lua(lua, sev_tbl, i, plain);
                    let et = lua.type_at(-1);
                    if et == LUA_TNIL {
                        lua.set_top(-2);
                        break;
                    }
                    match et {
                        LUA_TNUMBER => {
                            let n = lua.to_number(-1);
                            if n.is_nan() {
                                lua.set_top(base);
                                return Err("table index is NaN".to_owned());
                            }
                            nums.push(n);
                            lua.set_top(-2);
                        }
                        LUA_TSTRING => {
                            let sb = lua.bytes_at(-1);
                            match parse_severity_str(sb) {
                                Some(v) => {
                                    nums.push(v as f64);
                                    lua.set_top(-2);
                                }
                                None => {
                                    let bad = String::from_utf8_lossy(sb).into_owned();
                                    lua.set_top(base);
                                    return Err(format!("Invalid severity: {bad}"));
                                }
                            }
                        }
                        LUA_TBOOLEAN if !lua.to_bool(-1) => {
                            lua.set_top(base);
                            return Err("assertion failed!".to_owned());
                        }
                        _ => {
                            let tbl_slot = match ref_tbl {
                                Some(s) => s,
                                None => {
                                    lua.create_table(0, 4);
                                    lua.insert(-2);
                                    let s = lua.get_top() - 1;
                                    ref_tbl = Some(s);
                                    s
                                }
                            };
                            lua.push_bool(true);
                            lua.raw_set(tbl_slot);
                        }
                    }
                    i += 1;
                }
                if ref_tbl.is_some() {
                    lua.replace(sev_tbl);
                    lua.set_top(sev_tbl);
                    q.severity = SeverityFilter::Set {
                        nums,
                        ref_tbl: Some(sev_tbl),
                    };
                } else {
                    lua.set_top(base);
                    q.severity = SeverityFilter::Set {
                        nums,
                        ref_tbl: None,
                    };
                }
            }
        }
        _ => {
            // Keep the truthy non-number/non-string/non-table filter value on stack at `base + 1`.
            let slot = lua.get_top();
            q.severity = SeverityFilter::ExactRef(slot);
        }
    }
    Ok(q)
}

fn push_deepcopy_value(
    lua: LuaStack,
    val_idx: i32,
    vim_nil_idx: i32,
    seen_idx: i32,
    depth: u32,
) -> Result<(), String> {
    if !lua.check_stack(16) {
        return Err("Lua stack overflow during deepcopy".to_owned());
    }
    let vt = lua.type_at(val_idx);
    match vt {
        LUA_TTABLE => {
            // Lazily allocate a cycle-tracking `seen` table only once depth >= 4 so shallow
            // JSON/LSP tables avoid allocating and probing a per-diagnostic `seen` table.
            let mut local_seen = seen_idx;
            let mut created_seen = false;
            if local_seen == 0 && depth >= 4 {
                lua.create_table(0, 4);
                local_seen = lua.get_top();
                created_seen = true;
            }
            if local_seen != 0 {
                lua.push_value(val_idx);
                lua.raw_get(local_seen);
                if lua.type_at(-1) != LUA_TNIL {
                    if created_seen {
                        lua.remove(local_seen);
                    }
                    return Ok(());
                }
                lua.set_top(-2);
            }

            lua.create_table(0, 4);
            let copy_idx = lua.get_top();

            if local_seen != 0 {
                lua.push_value(val_idx);
                lua.push_value(copy_idx);
                lua.raw_set(local_seen);
            }

            lua.push_nil();
            while lua.next(val_idx) {
                let k_abs = lua.get_top() - 1;
                let v_abs = lua.get_top();
                // Fast path: scalar keys (strings/numbers/booleans) don't need recursive deepcopy.
                let kt = lua.type_at(k_abs);
                if kt == LUA_TSTRING || kt == LUA_TNUMBER || kt == LUA_TBOOLEAN {
                    lua.push_value(k_abs);
                } else {
                    push_deepcopy_value(lua, k_abs, vim_nil_idx, local_seen, depth + 1)?;
                }
                let vkt = lua.type_at(v_abs);
                if vkt == LUA_TSTRING || vkt == LUA_TNUMBER || vkt == LUA_TBOOLEAN {
                    lua.push_value(v_abs);
                } else {
                    push_deepcopy_value(lua, v_abs, vim_nil_idx, local_seen, depth + 1)?;
                }
                lua.raw_set(copy_idx);
                lua.set_top(k_abs);
            }

            if lua.get_metatable(val_idx) {
                lua.set_metatable(copy_idx);
            }
            if created_seen {
                lua.remove(local_seen);
            }
            Ok(())
        }
        LUA_TUSERDATA | LUA_TLIGHTUSERDATA => {
            if vim_nil_idx != 0 && lua.raw_equal(val_idx, vim_nil_idx) {
                lua.push_value(vim_nil_idx);
                Ok(())
            } else {
                Err("Cannot deepcopy object of type userdata".to_owned())
            }
        }
        LUA_TTHREAD => Err("Cannot deepcopy object of type thread".to_owned()),
        _ => {
            lua.push_value(val_idx);
            Ok(())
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

fn push_key_slots(lua: LuaStack) -> KeySlots {
    lua.check_stack(44);
    let push_s = |b: &[u8]| -> i32 {
        lua.push_bytes(b);
        lua.get_top()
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

    lua.get_field(-10002, c"vim");
    if lua.type_at(-1) == LUA_TTABLE {
        lua.get_field(-1, c"NIL");
        lua.remove(-2);
    } else {
        lua.set_top(-2);
        lua.push_nil();
    }
    let vim_nil = lua.get_top();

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

fn push_stored_diagnostic(
    lua: LuaStack,
    d: &StoredDiagnostic,
    arena: &[u8],
    keys: &KeySlots,
    clamp_max_line: Option<i32>,
    deepcopy_ud: bool,
) -> Result<(), String> {
    let mut lnum = d.lnum;
    let mut end_lnum = d.end_lnum;
    let mut col = d.col;
    let mut end_col = d.end_col;
    let clamped = clamp_max_line.filter(|&max_line| {
        lnum > max_line || end_lnum > max_line || lnum < 0 || end_lnum < 0 || col < 0 || end_col < 0
    });
    if let Some(max_line) = clamped {
        lnum = lnum.min(max_line).max(0);
        end_lnum = end_lnum.min(max_line).max(0);
        col = col.max(0);
        end_col = end_col.max(0);
    }

    lua.create_table(0, 12);
    let tbl = lua.get_top();

    lua.push_value(keys.bufnr);
    lua.push_integer(d.bufnr as isize);
    lua.raw_set(tbl);

    lua.push_value(keys.namespace);
    lua.push_integer(d.namespace as isize);
    lua.raw_set(tbl);

    lua.push_value(keys.lnum);
    lua.push_integer(lnum as isize);
    lua.raw_set(tbl);

    lua.push_value(keys.col);
    lua.push_integer(col as isize);
    lua.raw_set(tbl);

    lua.push_value(keys.end_lnum);
    lua.push_integer(end_lnum as isize);
    lua.raw_set(tbl);

    lua.push_value(keys.end_col);
    lua.push_integer(end_col as isize);
    lua.raw_set(tbl);

    lua.push_value(keys.severity);
    if d.severity_ref != LUA_NOREF {
        lua.raw_geti(LUA_REGISTRYINDEX, d.severity_ref);
    } else {
        lua.push_integer(d.severity as isize);
    }
    lua.raw_set(tbl);

    if d.message.is_some() {
        let s = d.message.as_slice(arena);
        lua.push_value(keys.message);
        lua.push_bytes(s);
        lua.raw_set(tbl);
    } else if d.message_ref != LUA_NOREF {
        lua.push_value(keys.message);
        lua.raw_geti(LUA_REGISTRYINDEX, d.message_ref);
        if deepcopy_ud {
            let v_abs = lua.get_top();
            push_deepcopy_value(lua, v_abs, keys.vim_nil, 0, 0)?;
            lua.remove(v_abs);
        }
        lua.raw_set(tbl);
    }

    if d.source.is_some() {
        let s = d.source.as_slice(arena);
        lua.push_value(keys.source);
        lua.push_bytes(s);
        lua.raw_set(tbl);
    } else if d.source_ref != LUA_NOREF {
        lua.push_value(keys.source);
        lua.raw_geti(LUA_REGISTRYINDEX, d.source_ref);
        if deepcopy_ud {
            let v_abs = lua.get_top();
            push_deepcopy_value(lua, v_abs, keys.vim_nil, 0, 0)?;
            lua.remove(v_abs);
        }
        lua.raw_set(tbl);
    }

    match d.code {
        DiagCode::None => {}
        DiagCode::Int(iv) => {
            lua.push_value(keys.code);
            lua.push_integer(iv as isize);
            lua.raw_set(tbl);
        }
        DiagCode::Span(sp) => {
            let s = sp.as_slice(arena);
            lua.push_value(keys.code);
            lua.push_bytes(s);
            lua.raw_set(tbl);
        }
        DiagCode::Ref(r) => {
            lua.push_value(keys.code);
            lua.raw_geti(LUA_REGISTRYINDEX, r);
            if deepcopy_ud {
                let v_abs = lua.get_top();
                push_deepcopy_value(lua, v_abs, keys.vim_nil, 0, 0)?;
                lua.remove(v_abs);
            }
            lua.raw_set(tbl);
        }
    }

    if d.tags_ref != LUA_NOREF {
        lua.push_value(keys.tags);
        lua.raw_geti(LUA_REGISTRYINDEX, d.tags_ref);
        if deepcopy_ud {
            let v_abs = lua.get_top();
            push_deepcopy_value(lua, v_abs, keys.vim_nil, 0, 0)?;
            lua.remove(v_abs);
        }
        lua.raw_set(tbl);
    } else if d.tags != 0 {
        lua.push_value(keys.tags);
        lua.create_table(0, 2);
        if d.tags & TAG_DEPRECATED != 0 {
            lua.push_value(keys.deprecated);
            lua.push_bool(true);
            lua.raw_set(-3);
        }
        if d.tags & TAG_UNNECESSARY != 0 {
            lua.push_value(keys.unnecessary);
            lua.push_bool(true);
            lua.raw_set(-3);
        }
        lua.raw_set(tbl);
    }

    if d.extmark_id != 0 {
        lua.push_value(keys.extmark_id);
        lua.push_integer(d.extmark_id as isize);
        lua.raw_set(tbl);
    }

    match d.user_data {
        UserDataStore::None => {}
        UserDataStore::Ref(r) => {
            lua.push_value(keys.user_data);
            lua.raw_geti(LUA_REGISTRYINDEX, r);
            if deepcopy_ud {
                let v_abs = lua.get_top();
                let vt = lua.type_at(v_abs);
                if vt == LUA_TTABLE
                    || vt == LUA_TUSERDATA
                    || vt == LUA_TLIGHTUSERDATA
                    || vt == LUA_TTHREAD
                {
                    push_deepcopy_value(lua, v_abs, keys.vim_nil, 0, 0)?;
                    lua.remove(v_abs);
                }
            }
            lua.raw_set(tbl);
        }
        UserDataStore::LspRef(r) => {
            lua.push_value(keys.user_data);
            lua.create_table(0, 1);
            lua.push_value(keys.lsp);
            lua.raw_geti(LUA_REGISTRYINDEX, r);
            if deepcopy_ud {
                let v_abs = lua.get_top();
                if lua.type_at(v_abs) == LUA_TTABLE {
                    push_deepcopy_value(lua, v_abs, keys.vim_nil, 0, 0)?;
                    lua.remove(v_abs);
                }
            }
            lua.raw_set(-3);
            lua.raw_set(tbl);
        }
        UserDataStore::LspParsed {
            start_char,
            end_char,
            has_severity,
            has_tags,
            ref raw_tags,
        } => {
            lua.push_value(keys.user_data);
            lua.create_table(0, 1);
            lua.push_value(keys.lsp);
            lua.create_table(0, 6);
            let lsp_tbl = lua.get_top();

            // range = { start = { line, character }, ['end'] = { line, character } }
            lua.push_value(keys.range);
            lua.create_table(0, 2);

            lua.push_value(keys.start);
            lua.create_table(0, 2);
            lua.push_value(keys.line);
            lua.push_integer(d.lnum as isize);
            lua.raw_set(-3);
            lua.push_value(keys.character);
            lua.push_integer(start_char as isize);
            lua.raw_set(-3);
            lua.raw_set(-3);

            lua.push_value(keys.end);
            lua.create_table(0, 2);
            lua.push_value(keys.line);
            lua.push_integer(d.end_lnum as isize);
            lua.raw_set(-3);
            lua.push_value(keys.character);
            lua.push_integer(end_char as isize);
            lua.raw_set(-3);
            lua.raw_set(-3);
            lua.raw_set(lsp_tbl);

            if has_severity {
                lua.push_value(keys.severity);
                lua.push_integer(d.severity as isize);
                lua.raw_set(lsp_tbl);
            }
            if d.message.is_some() {
                lua.push_value(keys.message);
                lua.push_value(keys.message);
                lua.raw_get(tbl);
                lua.raw_set(lsp_tbl);
            }
            if d.source.is_some() {
                lua.push_value(keys.source);
                lua.push_value(keys.source);
                lua.raw_get(tbl);
                lua.raw_set(lsp_tbl);
            }
            match d.code {
                DiagCode::Int(iv) => {
                    lua.push_value(keys.code);
                    lua.push_integer(iv as isize);
                    lua.raw_set(lsp_tbl);
                }
                DiagCode::Span(_) => {
                    lua.push_value(keys.code);
                    lua.push_value(keys.code);
                    lua.raw_get(tbl);
                    lua.raw_set(lsp_tbl);
                }
                DiagCode::None | DiagCode::Ref(_) => {}
            }
            if has_tags {
                lua.push_value(keys.lsp_tags);
                if let Some(rt) = raw_tags.as_deref() {
                    lua.create_table(rt.len().min(i32::MAX as usize) as i32, 0);
                    for (i, &tv) in rt.iter().enumerate() {
                        lua.push_integer(tv as isize);
                        lua.raw_seti(-2, (i + 1) as i32);
                    }
                } else {
                    lua.create_table(2, 0);
                    let mut ti = 1i32;
                    if d.tags & TAG_UNNECESSARY != 0 {
                        lua.push_integer(1);
                        lua.raw_seti(-2, ti);
                        ti += 1;
                    }
                    if d.tags & TAG_DEPRECATED != 0 {
                        lua.push_integer(2);
                        lua.raw_seti(-2, ti);
                    }
                }
                lua.raw_set(lsp_tbl);
            }

            lua.raw_set(-3);
            lua.raw_set(tbl);
        }
    }

    if d.extra_ref != LUA_NOREF {
        lua.raw_geti(LUA_REGISTRYINDEX, d.extra_ref);
        let extra_abs = lua.get_top();
        lua.push_nil();
        while lua.next(extra_abs) {
            let k_abs = lua.get_top() - 1;
            let v_abs = lua.get_top();
            if deepcopy_ud {
                push_deepcopy_value(lua, k_abs, keys.vim_nil, 0, 0)?;
                push_deepcopy_value(lua, v_abs, keys.vim_nil, 0, 0)?;
                lua.raw_set(tbl);
                lua.set_top(k_abs);
            } else {
                lua.push_value(k_abs);
                lua.push_value(v_abs);
                lua.raw_set(tbl);
                lua.set_top(k_abs);
            }
        }
        lua.set_top(extra_abs - 1);
        if clamped.is_some() {
            let positions = [
                (keys.lnum, lnum, true),
                (keys.end_lnum, end_lnum, true),
                (keys.col, col, d.col < 0),
                (keys.end_col, end_col, d.end_col < 0),
            ];
            for (key, value, _) in positions.into_iter().filter(|&(_, _, moved)| moved) {
                lua.push_value(key);
                lua.push_integer(value as isize);
                lua.raw_set(tbl);
            }
        }
    }

    if d.mt_ref != LUA_NOREF {
        lua.raw_geti(LUA_REGISTRYINDEX, d.mt_ref);
        lua.set_metatable(tbl);
    }

    Ok(())
}

fn check_enabled(
    lua: LuaStack,
    fn_idx: i32,
    bufnr: i32,
    ns: i64,
    want: bool,
) -> Result<bool, String> {
    lua.push_value(fn_idx);
    lua.push_integer(bufnr as isize);
    lua.push_integer(ns as isize);
    if lua.pcall(2, 1, 0) != 0 {
        let msg = String::from_utf8_lossy(lua.bytes_at(-1)).into_owned();
        lua.set_top(-2);
        return Err(msg);
    }
    let is_en = lua.to_bool(-1);
    lua.set_top(-2);
    Ok(is_en == want)
}

/// `vim.rvim.diag_get(bufnr_or_nil, opts_or_nil, clamp, deepcopy_ud, is_enabled_fn_or_nil)`
extern "C-unwind" fn diag_get(lua: LuaStack) -> i32 {
    let filter_buf = if lua.type_at(1) == LUA_TNUMBER {
        Some(lua.to_integer(1) as i32)
    } else {
        None
    };
    let q = match parse_query_opts(lua, 2) {
        Ok(q) => q,
        Err(e) => {
            lua.raise_error(&e);
        }
    };
    let clamp = lua.to_bool(3);
    let deepcopy_ud = lua.to_bool(4);
    let has_enabled_fn = lua.type_at(5) == 6;

    let keys = push_key_slots(lua);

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
    lua.create_table(est_cap.min(i32::MAX as usize) as i32, 0);
    let out_tbl = lua.get_top();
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
            match check_enabled(lua, 5, b, ns, want_enabled) {
                Ok(true) => active_pairs.push((b, ns)),
                Ok(false) => {}
                Err(e) => {
                    lua.raise_error(&e);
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
                if !q.severity.matches_entry(lua, d)? {
                    continue;
                }
                match q.lnum {
                    LnumFilter::Any => {}
                    LnumFilter::Num(want_lnum) => {
                        if !(want_lnum >= d.lnum as f64 && want_lnum <= d.end_lnum as f64) {
                            continue;
                        }
                    }
                    LnumFilter::InvalidType(t) => {
                        return Err(format!(
                            "attempt to compare {} with number",
                            lua_type_name(t)
                        ));
                    }
                }
                push_stored_diagnostic(
                    lua,
                    d,
                    &ns_store.strings,
                    &keys,
                    clamp_max_line,
                    deepcopy_ud,
                )?;
                out_idx += 1;
                lua.raw_seti(out_tbl, out_idx);
            }
        }
        Ok(())
    });

    if let Err(e) = res {
        lua.raise_error(&e);
    }

    1
}

/// `vim.rvim.diag_count(bufnr_or_nil, opts_or_nil, is_enabled_fn_or_nil) -> { [sev] = count }`
extern "C-unwind" fn diag_count(lua: LuaStack) -> i32 {
    let filter_buf = if lua.type_at(1) == LUA_TNUMBER {
        Some(lua.to_integer(1) as i32)
    } else {
        None
    };
    let q = match parse_query_opts(lua, 2) {
        Ok(q) => q,
        Err(e) => {
            lua.raise_error(&e);
        }
    };
    let has_enabled_fn = lua.type_at(3) == 6;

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
            match check_enabled(lua, 3, b, ns, want_enabled) {
                Ok(true) => active_pairs.push((b, ns)),
                Ok(false) => {}
                Err(e) => {
                    lua.raise_error(&e);
                }
            }
        }
    } else {
        active_pairs = candidate_pairs;
    }

    let mut counts: BTreeMap<i32, i64> = BTreeMap::new();
    let mut ref_counts: Vec<i32> = Vec::new();
    let res: Result<(), String> = STORE.with(|cell| {
        let store = cell.borrow();
        for (b, ns) in active_pairs {
            let Some(ns_map) = store.bufs.get(&b) else {
                continue;
            };
            let Some(ns_store) = ns_map.get(&ns) else {
                continue;
            };
            for d in &ns_store.diags {
                if !q.severity.matches_entry(lua, d)? {
                    continue;
                }
                match q.lnum {
                    LnumFilter::Any => {}
                    LnumFilter::Num(want_lnum) => {
                        if !(want_lnum >= d.lnum as f64 && want_lnum <= d.end_lnum as f64) {
                            continue;
                        }
                    }
                    LnumFilter::InvalidType(t) => {
                        return Err(format!(
                            "attempt to compare {} with number",
                            lua_type_name(t)
                        ));
                    }
                }
                if d.severity_ref != LUA_NOREF {
                    ref_counts.push(d.severity_ref);
                } else {
                    *counts.entry(d.severity).or_insert(0) += 1;
                }
            }
        }
        Ok(())
    });

    if let Err(e) = res {
        lua.raise_error(&e);
    }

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
    lua.create_table(max_arr, extra_hash);
    for (sev, cnt) in counts {
        lua.push_integer(cnt as isize);
        lua.raw_seti(-2, sev);
    }
    for sref in ref_counts {
        lua.raw_geti(LUA_REGISTRYINDEX, sref);
        lua.push_value(-1);
        lua.raw_get(-3);
        let prev = if lua.type_at(-1) == LUA_TNUMBER {
            lua.to_integer(-1)
        } else {
            0
        };
        lua.set_top(-2);
        lua.push_integer(prev + 1);
        lua.raw_set(-3);
    }
    1
}

/// `vim.rvim.diag_clear(bufnr_or_nil, namespace_or_nil)`
extern "C-unwind" fn diag_clear(lua: LuaStack) -> i32 {
    let filter_buf = if lua.type_at(1) == LUA_TNUMBER {
        Some(lua.to_integer(1) as i32)
    } else {
        None
    };
    let filter_ns = if lua.type_at(2) == LUA_TNUMBER {
        Some(lua.to_integer(2) as i64)
    } else {
        None
    };

    STORE.with(|cell| {
        let mut store = cell.borrow_mut();
        store.ensure_state(lua.as_ptr());
        match (filter_buf, filter_ns) {
            (Some(b), Some(ns)) => {
                let mut removed = None;
                let mut empty_buf = false;
                if let Some(ns_map) = store.bufs.get_mut(&b) {
                    removed = ns_map.remove(&ns);
                    empty_buf = ns_map.is_empty();
                }
                if let Some(mut v) = removed {
                    store.unref_vec(lua, &mut v.diags);
                }
                if empty_buf {
                    store.bufs.remove(&b);
                }
            }
            (Some(b), None) => {
                if let Some(ns_map) = store.bufs.remove(&b) {
                    for mut v in ns_map.into_values() {
                        store.unref_vec(lua, &mut v.diags);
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
                        store.unref_vec(lua, &mut v.diags);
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
                        store.unref_vec(lua, &mut v.diags);
                    }
                }
            }
        }
    });
    0
}

/// `vim.rvim.diag_has(bufnr, namespace) -> bool`
extern "C-unwind" fn diag_has(lua: LuaStack) -> i32 {
    let has = if lua.type_at(1) == LUA_TNUMBER && lua.type_at(2) == LUA_TNUMBER {
        let b = lua.to_integer(1) as i32;
        let ns = lua.to_integer(2) as i64;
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
    lua.push_bool(has);
    1
}

/// `vim.rvim.diag_buffers() -> integer[]`
extern "C-unwind" fn diag_buffers(lua: LuaStack) -> i32 {
    STORE.with(|cell| {
        let store = cell.borrow();
        lua.create_table(store.bufs.len() as i32, 0);
        for (i, &b) in store.bufs.keys().enumerate() {
            lua.push_integer(b as isize);
            lua.raw_seti(-2, (i + 1) as i32);
        }
    });
    1
}

/// `vim.rvim.diag_namespaces(bufnr) -> integer[]`
extern "C-unwind" fn diag_namespaces(lua: LuaStack) -> i32 {
    if lua.type_at(1) != LUA_TNUMBER {
        lua.create_table(0, 0);
        return 1;
    }
    let b = lua.to_integer(1) as i32;
    STORE.with(|cell| {
        let store = cell.borrow();
        if let Some(ns_map) = store.bufs.get(&b) {
            lua.create_table(ns_map.len() as i32, 0);
            for (i, &ns) in ns_map.keys().enumerate() {
                lua.push_integer(ns as isize);
                lua.raw_seti(-2, (i + 1) as i32);
            }
        } else {
            lua.create_table(0, 0);
        }
    });
    1
}

/// `vim.rvim.diag_count_sources(bufnr) -> integer`
extern "C-unwind" fn diag_count_sources(lua: LuaStack) -> i32 {
    if lua.type_at(1) != LUA_TNUMBER {
        lua.push_integer(0);
        return 1;
    }
    let b = lua.to_integer(1) as i32;
    let (str_count, ref_sources): (usize, Vec<i32>) = STORE.with(|cell| {
        let store = cell.borrow();
        let mut seen: HashSet<&[u8]> = HashSet::new();
        let mut refs: Vec<i32> = Vec::new();
        if let Some(ns_map) = store.bufs.get(&b) {
            for ns_store in ns_map.values() {
                for d in &ns_store.diags {
                    if d.source.is_some() {
                        seen.insert(d.source.as_slice(&ns_store.strings));
                    } else if d.source_ref != LUA_NOREF {
                        refs.push(d.source_ref);
                    }
                }
            }
        }
        (seen.len(), refs)
    });

    let mut total = str_count;
    if !ref_sources.is_empty() {
        let base = lua.get_top();
        lua.create_table(0, ref_sources.len().min(i32::MAX as usize) as i32);
        let seen_tbl = lua.get_top();
        for sref in ref_sources {
            lua.raw_geti(LUA_REGISTRYINDEX, sref);
            // Upstream: `if source and not seen[source] then seen[source] = true; count = count + 1 end`
            if lua.to_bool(-1) {
                lua.push_value(-1);
                lua.raw_get(seen_tbl);
                let is_new = lua.type_at(-1) == LUA_TNIL;
                lua.set_top(-2);
                if is_new {
                    lua.push_bool(true);
                    lua.raw_set(seen_tbl);
                    total += 1;
                } else {
                    lua.set_top(-2);
                }
            } else {
                lua.set_top(-2);
            }
        }
        lua.set_top(base);
    }

    lua.push_integer(total as isize);
    1
}

/// `vim.rvim.diag_ref_count() -> integer`
extern "C-unwind" fn diag_ref_count(lua: LuaStack) -> i32 {
    let n = STORE.with(|cell| cell.borrow().live_refs);
    lua.push_integer(n as isize);
    1
}

/// `vim.rvim.exec_diag_changed(bufnr, namespace, skip_autocmd_id_or_nil, mat_fn_or_nil) -> bool`
/// Dispatches `DiagnosticChanged` directly via `apply_autocmds_group` with zero C `Object`
/// marshaling when all registered `DiagnosticChanged` autocmds are pure Lua callbacks.
/// Returns `false` if any non-Lua autocmd exists (or buffer is invalid) so Lua can fall back.
extern "C-unwind" fn exec_diag_changed(lua: LuaStack) -> i32 {
    // The RAII `DiagHookGuard` guarantees both the thread-local hook and any registry ref
    // are restored/released even if a Lua callback unwinds.
    if lua.type_at(1) != LUA_TNUMBER || lua.type_at(2) != LUA_TNUMBER {
        lua.push_bool(false);
        return 1;
    }
    let bufnr = lua.to_integer(1) as i32;
    let namespace = lua.to_integer(2) as i64;
    let skip_id = if lua.type_at(3) == LUA_TNUMBER {
        lua.to_integer(3) as i64
    } else {
        0
    };
    let mat_fn_ref = if lua.type_at(4) == 6 {
        lua.push_value(4);
        lua.ref_registry(LUA_REGISTRYINDEX)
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
        lua: Some(lua),
        owned_ref: mat_fn_ref,
    };
    let ok = exec_diagnostic_changed_lua_only(bufnr);
    lua.push_bool(ok);
    1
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
extern "C-unwind" fn validate_semantic_tokens(lua: LuaStack) -> i32 {
    if !is_plain_table_lua(lua, 1)
        || !is_plain_table_lua(lua, 2)
        || !is_plain_table_lua(lua, 3)
        || lua.type_at(4) != LUA_TSTRING
    {
        lua.push_bool(false);
        return 1;
    }
    if parse_encoding_bytes(lua.bytes_at(4)).is_none() {
        lua.push_bool(false);
        return 1;
    }
    let data_len = lua.obj_len(1);
    if !data_len.is_multiple_of(5) {
        lua.push_bool(false);
        return 1;
    }
    let types_len = lua.obj_len(2);
    for i in 1..=types_len {
        lua.raw_geti(2, i as i32);
        let ok = lua.type_at(-1) == LUA_TSTRING;
        lua.set_top(-2);
        if !ok {
            lua.push_bool(false);
            return 1;
        }
    }
    let mods_len = lua.obj_len(3);
    for i in 1..=mods_len {
        lua.raw_geti(3, i as i32);
        let ok = lua.type_at(-1) == LUA_TSTRING;
        lua.set_top(-2);
        if !ok {
            lua.push_bool(false);
            return 1;
        }
    }
    let mut i = 1usize;
    while i <= data_len {
        let mut vals = [0.0f64; 5];
        for (k, slot) in vals.iter_mut().enumerate() {
            lua.raw_geti(1, (i + k) as i32);
            if lua.type_at(-1) != LUA_TNUMBER {
                lua.set_top(-2);
                lua.push_bool(false);
                return 1;
            }
            *slot = lua.to_number(-1);
            lua.set_top(-2);
            if !slot.is_finite() {
                lua.push_bool(false);
                return 1;
            }
        }
        if vals[0] < 0.0 || vals[1] < 0.0 || vals[2] < 0.0 {
            lua.push_bool(false);
            return 1;
        }
        let type_idx = vals[3];
        let has_type = type_idx >= 0.0
            && (type_idx as usize) < types_len
            && ((type_idx as usize) as f64) == type_idx;
        if has_type && !semantic_mod_mask_valid(vals[4], mods_len) {
            lua.push_bool(false);
            return 1;
        }
        i += 5;
    }
    lua.push_bool(true);
    1
}

/// `vim.rvim.apply_semantic_tokens(bufnr, ns, data, token_types, token_modifiers, encoding, ft, base_priority, eol_offset) -> bool`
extern "C-unwind" fn apply_semantic_tokens(lua: LuaStack) -> i32 {
    if lua.type_at(1) != LUA_TNUMBER
        || lua.type_at(2) != LUA_TNUMBER
        || !is_plain_table_lua(lua, 3)
        || !is_plain_table_lua(lua, 4)
        || !is_plain_table_lua(lua, 5)
        || lua.type_at(6) != LUA_TSTRING
        || lua.type_at(7) != LUA_TSTRING
        || lua.type_at(8) != LUA_TNUMBER
        || lua.type_at(9) != LUA_TNUMBER
        || (lua.type_at(12) == LUA_TTABLE && !is_plain_table_lua(lua, 12))
    {
        lua.push_bool(false);
        return 1;
    }
    let bufnr = lua.to_integer(1) as i32;
    let ns = lua.to_integer(2) as i64;
    let Some(encoding) = parse_encoding_bytes(lua.bytes_at(6)) else {
        lua.push_bool(false);
        return 1;
    };
    let ft = String::from_utf8_lossy(lua.bytes_at(7)).into_owned();
    let base_priority = lua.to_integer(8) as u16;
    let eol_offset = lua.to_integer(9) as i32;
    let topline = if lua.type_at(10) == LUA_TNUMBER {
        (lua.to_integer(10) as i32).max(0)
    } else {
        0
    };
    let botline = if lua.type_at(11) == LUA_TNUMBER {
        (lua.to_integer(11) as i32).max(0)
    } else {
        i32::MAX
    };

    let data_len = lua.obj_len(3);
    if !data_len.is_multiple_of(5) {
        lua.push_bool(false);
        return 1;
    }
    let types_len = lua.obj_len(4);
    let mods_len = lua.obj_len(5);
    let mut data = Vec::with_capacity(data_len);
    for i in 1..=data_len {
        lua.raw_geti(3, i as i32);
        if lua.type_at(-1) != LUA_TNUMBER {
            lua.set_top(-2);
            lua.push_bool(false);
            return 1;
        }
        let n = lua.to_number(-1);
        lua.set_top(-2);
        if !n.is_finite() {
            lua.push_bool(false);
            return 1;
        }
        if i % 5 == 0 {
            let type_idx = data[data.len() - 1];
            if type_idx >= 0
                && (type_idx as usize) < types_len
                && !semantic_mod_mask_valid(n, mods_len)
            {
                lua.push_bool(false);
                return 1;
            }
        }
        data.push(n as i32);
    }

    let mut token_types_owned = Vec::with_capacity(types_len);
    for i in 1..=types_len {
        lua.raw_geti(4, i as i32);
        if lua.type_at(-1) != LUA_TSTRING {
            lua.set_top(-2);
            lua.push_bool(false);
            return 1;
        }
        token_types_owned.push(String::from_utf8_lossy(lua.bytes_at(-1)).into_owned());
        lua.set_top(-2);
    }

    let mut token_mods_owned = Vec::with_capacity(mods_len);
    for i in 1..=mods_len {
        lua.raw_geti(5, i as i32);
        if lua.type_at(-1) != LUA_TSTRING {
            lua.set_top(-2);
            lua.push_bool(false);
            return 1;
        }
        token_mods_owned.push(String::from_utf8_lossy(lua.bytes_at(-1)).into_owned());
        lua.set_top(-2);
    }

    let token_types: Vec<&str> = token_types_owned.iter().map(String::as_str).collect();
    let token_mods: Vec<&str> = token_mods_owned.iter().map(String::as_str).collect();

    let has_marked_tbl = lua.type_at(12) == LUA_TTABLE;
    let check_marked = |lnum: i32| -> bool {
        lua.raw_geti(12, lnum);
        let hit = lua.type_at(-1) != LUA_TNIL && lua.to_bool(-1);
        lua.set_top(-2);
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
    lua.push_bool(ok);
    1
}

thread_local! {
    static READY_PARSED: RefCell<HashMap<u64, ParsedPublishDiag>> = RefCell::new(HashMap::new());
}

/// `vim.rvim.diag_parse_publish_async(body: string, async_handle: uv_async) -> job_id: integer`
extern "C-unwind" fn diag_parse_publish_async(lua: LuaStack) -> i32 {
    if lua.type_at(1) != LUA_TSTRING {
        lua.push_nil();
        return 1;
    }
    let body = lua.bytes_at(1).to_vec();
    let async_raw = if lua.type_at(2) == LUA_TUSERDATA {
        // SAFETY: argument 2 was checked to be a userdata on the live `lua_State*`.
        super::luv::raw_async_handle(lua, 2)
    } else {
        std::ptr::null_mut()
    };
    let job_id = submit_parse_job(body, async_raw);
    lua.push_integer(job_id as isize);
    1
}

/// `vim.rvim.diag_poll_parsed() -> (job_id, ok, uri, count)` or `nil` when empty.
extern "C-unwind" fn diag_poll_parsed(lua: LuaStack) -> i32 {
    let Some(done) = poll_completed_job() else {
        lua.push_nil();
        return 1;
    };
    lua.push_integer(done.job_id as isize);
    if let Some(parsed) = done.parsed {
        let count = parsed.items.len();
        lua.push_bool(true);
        lua.push_bytes(parsed.uri.as_bytes());
        lua.push_integer(count as isize);
        READY_PARSED.with(|cell| {
            cell.borrow_mut().insert(done.job_id, parsed);
        });
        4
    } else {
        lua.push_bool(false);
        lua.push_nil();
        lua.push_integer(0);
        4
    }
}

/// `vim.rvim.diag_drop_parsed(job_id: integer)`
extern "C-unwind" fn diag_drop_parsed(lua: LuaStack) -> i32 {
    if lua.type_at(1) == LUA_TNUMBER {
        let job_id = lua.to_integer(1) as u64;
        READY_PARSED.with(|cell| {
            cell.borrow_mut().remove(&job_id);
        });
    }
    0
}

/// `vim.rvim.diag_commit_parsed(job_id, bufnr, namespace, location_ns_or_nil, encoding) -> (ok, extmarks_placed)`
extern "C-unwind" fn diag_commit_parsed(lua: LuaStack) -> i32 {
    if lua.type_at(1) != LUA_TNUMBER
        || lua.type_at(2) != LUA_TNUMBER
        || lua.type_at(3) != LUA_TNUMBER
        || lua.type_at(5) != LUA_TSTRING
    {
        lua.push_bool(false);
        lua.push_bool(false);
        return 2;
    }
    let job_id = lua.to_integer(1) as u64;
    let bufnr = lua.to_integer(2) as i32;
    let namespace = lua.to_integer(3) as i64;
    let location_ns = if lua.type_at(4) == LUA_TNUMBER {
        Some(lua.to_integer(4) as i64)
    } else {
        None
    };
    let Some(encoding) = parse_encoding_bytes(lua.bytes_at(5)) else {
        lua.push_bool(false);
        lua.push_bool(false);
        return 2;
    };

    let Some(parsed_job) = READY_PARSED.with(|cell| cell.borrow_mut().remove(&job_id)) else {
        lua.push_bool(false);
        lua.push_bool(false);
        return 2;
    };

    // Ensure buffer is loaded so `resolve_lsp_ranges` can read memline directly;
    // unloaded buffers fall back cleanly to Lua file-read path.
    if !parsed_job.items.is_empty() && buf_loaded_line_count(bufnr).is_none() {
        lua.push_bool(false);
        lua.push_bool(false);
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

    let Some(cols) = resolve_lsp_cols(bufnr, encoding, &raw_ranges) else {
        lua.push_bool(false);
        lua.push_bool(false);
        return 2;
    };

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

    let extmarks_placed = location_ns
        .is_some_and(|loc_ns| place_location_extmarks(bufnr, loc_ns, &coords, &mut stored));

    STORE.with(|cell| {
        let mut store = cell.borrow_mut();
        store.ensure_state(lua.as_ptr());
        let mut old_diags = store
            .bufs
            .get_mut(&bufnr)
            .and_then(|ns_map| ns_map.get_mut(&namespace))
            .map(|old| std::mem::take(&mut old.diags));
        if let Some(ref mut prev) = old_diags {
            store.unref_vec(lua, prev);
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

    lua.push_bool(true);
    lua.push_bool(extmarks_placed);
    2
}

thread_local! {
    static READY_JSON: RefCell<HashMap<u64, ParsedJsonDoc>> = RefCell::new(HashMap::new());
}

/// `vim.rvim.lsp_parse_json_async(body: string, async_handle: uv_async) -> job_id: integer`
extern "C-unwind" fn lsp_parse_json_async(lua: LuaStack) -> i32 {
    if lua.type_at(1) != LUA_TSTRING {
        lua.push_nil();
        return 1;
    }
    let body = lua.bytes_at(1).to_vec();
    let async_raw = if lua.type_at(2) == LUA_TUSERDATA {
        // SAFETY: argument 2 was checked to be a userdata on the live `lua_State*`.
        super::luv::raw_async_handle(lua, 2)
    } else {
        std::ptr::null_mut()
    };
    let job_id = submit_json_parse_job(body, async_raw);
    lua.push_integer(job_id as isize);
    1
}

/// `vim.rvim.lsp_poll_json() -> (job_id, ok)` or `nil` when empty.
extern "C-unwind" fn lsp_poll_json(lua: LuaStack) -> i32 {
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
    lua.push_integer(job_id as isize);
    lua.push_bool(ok);
    2
}

/// `vim.rvim.lsp_drop_parsed_json(job_id)`
extern "C-unwind" fn lsp_drop_parsed_json(lua: LuaStack) -> i32 {
    if lua.type_at(1) == LUA_TNUMBER {
        let job_id = lua.to_integer(1) as u64;
        READY_JSON.with(|cell| {
            cell.borrow_mut().remove(&job_id);
        });
    }
    0
}

fn push_parsed_json_val<'a>(
    lua: LuaStack,
    val: &ParsedJsonVal,
    arena: &'a [u8],
    vim_nil_slot: i32,
    empty_dict_mt_slot: i32,
    key_cache: &mut HashMap<&'a [u8], i32>,
    key_cache_tbl: i32,
) {
    match val {
        ParsedJsonVal::Null => {
            lua.push_value(vim_nil_slot);
        }
        ParsedJsonVal::Bool(b) => {
            lua.push_bool(*b);
        }
        ParsedJsonVal::Int(iv) => {
            lua.push_number(*iv as f64);
        }
        ParsedJsonVal::Float(fv) => {
            lua.push_number(*fv);
        }
        ParsedJsonVal::Str(sp) => {
            let s = sp.as_slice(arena);
            lua.push_bytes(s);
        }
        ParsedJsonVal::Array(arr) => {
            lua.check_stack(6);
            lua.create_table(arr.len().min(i32::MAX as usize) as i32, 0);
            let tbl = lua.get_top();
            for (i, item) in arr.iter().enumerate() {
                push_parsed_json_val(
                    lua,
                    item,
                    arena,
                    vim_nil_slot,
                    empty_dict_mt_slot,
                    key_cache,
                    key_cache_tbl,
                );
                lua.raw_seti(tbl, (i + 1) as i32);
            }
        }
        ParsedJsonVal::Object(pairs) => {
            lua.check_stack(6);
            lua.create_table(0, pairs.len().min(i32::MAX as usize) as i32);
            let tbl = lua.get_top();
            if pairs.is_empty() && empty_dict_mt_slot != 0 {
                lua.push_value(empty_dict_mt_slot);
                lua.set_metatable(tbl);
            }
            for (ksp, v) in pairs {
                let kb = ksp.as_slice(arena);
                if let Some(&slot_id) = key_cache.get(kb) {
                    lua.raw_geti(key_cache_tbl, slot_id);
                } else if key_cache.len() < 128 {
                    let slot_id = (key_cache.len() + 1) as i32;
                    lua.push_bytes(kb);
                    lua.push_value(-1);
                    lua.raw_seti(key_cache_tbl, slot_id);
                    key_cache.insert(kb, slot_id);
                } else {
                    lua.push_bytes(kb);
                }
                push_parsed_json_val(
                    lua,
                    v,
                    arena,
                    vim_nil_slot,
                    empty_dict_mt_slot,
                    key_cache,
                    key_cache_tbl,
                );
                lua.raw_set(tbl);
            }
        }
    }
}

/// `vim.rvim.lsp_take_parsed_json(job_id) -> value | nil`
extern "C-unwind" fn lsp_take_parsed_json(lua: LuaStack) -> i32 {
    if lua.type_at(1) != LUA_TNUMBER {
        lua.push_nil();
        return 1;
    }
    let job_id = lua.to_integer(1) as u64;
    let Some(doc) = READY_JSON.with(|cell| cell.borrow_mut().remove(&job_id)) else {
        lua.push_nil();
        return 1;
    };
    lua.check_stack(14);
    lua.get_field(-10002, c"vim");
    let mut empty_dict_mt_slot = 0i32;
    if lua.type_at(-1) == LUA_TTABLE {
        lua.get_field(-1, c"NIL");
        lua.get_field(-2, c"_empty_dict_mt");
        if lua.type_at(-1) == LUA_TTABLE {
            lua.remove(-3);
            empty_dict_mt_slot = lua.get_top();
        } else {
            lua.set_top(-2);
            lua.remove(-2);
        }
    } else {
        lua.set_top(-2);
        lua.push_nil();
    }
    let vim_nil_slot = if empty_dict_mt_slot != 0 {
        empty_dict_mt_slot - 1
    } else {
        lua.get_top()
    };
    lua.create_table(64, 0);
    let key_cache_tbl = lua.get_top();
    let mut key_cache: HashMap<&[u8], i32> = HashMap::with_capacity(64);
    push_parsed_json_val(
        lua,
        &doc.root,
        &doc.arena,
        vim_nil_slot,
        empty_dict_mt_slot,
        &mut key_cache,
        key_cache_tbl,
    );
    // Remove helper slots beneath the returned value in descending stack index order.
    lua.remove(key_cache_tbl);
    if empty_dict_mt_slot != 0 {
        lua.remove(empty_dict_mt_slot);
    }
    lua.remove(vim_nil_slot);
    1
}

/// `vim.rvim.fuzzy_score_lsp_items(items: table, prefix: string) -> (indices, scores)?`
///
/// Batch fuzzy-scores LSP `CompletionItem` tables in Rust using `reovim_upcall_l4d_fuzzy_match_str`
/// (exact same scorer as `vim.fn.matchfuzzypos({ value }, prefix)[3][1]` when `prefix` has no
/// ASCII whitespace). Returns `nil` to fall back to Lua when `prefix` contains whitespace or NUL.
extern "C-unwind" fn fuzzy_score_lsp_items(lua: LuaStack) -> i32 {
    if !is_plain_table_lua(lua, 1) || lua.type_at(2) != LUA_TSTRING {
        lua.push_nil();
        return 1;
    }
    let base = lua.get_top();
    let pslice = lua.bytes_at(2);
    if pslice.is_empty() || pslice.iter().any(|&b| b == 0 || b.is_ascii_whitespace()) {
        lua.push_nil();
        return 1;
    }
    let pptr = pslice.as_ptr();

    let n = lua.obj_len(1);
    lua.check_stack(16);
    lua.push_bytes(b"filterText");
    let k_filter = lua.get_top();
    lua.push_bytes(b"textEdit");
    let k_textedit = lua.get_top();
    lua.push_bytes(b"newText");
    let k_newtext = lua.get_top();
    lua.push_bytes(b"label");
    let k_label = lua.get_top();

    let mut matched_idx: Vec<i32> = Vec::with_capacity(n.min(256));
    let mut matched_score: Vec<Option<i32>> = Vec::with_capacity(n.min(256));

    for i in 1..=n {
        lua.raw_geti(1, i as i32);
        if lua.type_at(-1) != LUA_TTABLE {
            lua.set_top(k_label);
            continue;
        }
        let item_slot = lua.get_top();
        if !is_plain_table_lua(lua, item_slot) {
            lua.set_top(base);
            lua.push_nil();
            return 1;
        }

        // 1) filterText (fall back to Lua on truthy non-string or embedded NUL)
        lua.push_value(k_filter);
        lua.raw_get(item_slot);
        let ft_type = lua.type_at(-1);
        let ft_truthy = ft_type != LUA_TNIL && !(ft_type == LUA_TBOOLEAN && !lua.to_bool(-1));
        if ft_truthy {
            if ft_type != LUA_TSTRING {
                lua.set_top(base);
                lua.push_nil();
                return 1;
            }
            let Some(maybe_score) = fuzzy_score_lua_string(lua.bytes_at(-1), pptr) else {
                lua.set_top(base);
                lua.push_nil();
                return 1;
            };
            if let Some(score) = maybe_score {
                matched_idx.push(i as i32);
                matched_score.push(Some(score));
            }
            lua.set_top(k_label);
            continue;
        }
        lua.set_top(item_slot);

        // 2) textEdit without newText -> server took care of filtering
        // Fall back to Lua on truthy non-table or metatable textEdit.
        lua.push_value(k_textedit);
        lua.raw_get(item_slot);
        let te_type = lua.type_at(-1);
        let te_truthy = te_type != LUA_TNIL && !(te_type == LUA_TBOOLEAN && !lua.to_bool(-1));
        if te_truthy {
            if !is_plain_table_lua(lua, -1) {
                lua.set_top(base);
                lua.push_nil();
                return 1;
            }
            lua.push_value(k_newtext);
            lua.raw_get(-2);
            let no_new_text = lua.type_at(-1) == LUA_TNIL
                || (lua.type_at(-1) == LUA_TBOOLEAN && !lua.to_bool(-1));
            if no_new_text {
                matched_idx.push(i as i32);
                matched_score.push(None);
                lua.set_top(k_label);
                continue;
            }
        }
        lua.set_top(item_slot);

        // 3) label (fall back to Lua on embedded NUL)
        lua.push_value(k_label);
        lua.raw_get(item_slot);
        if lua.type_at(-1) == LUA_TSTRING {
            let Some(maybe_score) = fuzzy_score_lua_string(lua.bytes_at(-1), pptr) else {
                lua.set_top(base);
                lua.push_nil();
                return 1;
            };
            if let Some(score) = maybe_score {
                matched_idx.push(i as i32);
                matched_score.push(Some(score));
            }
        }
        lua.set_top(k_label);
    }

    let m = matched_idx.len();
    lua.create_table(m.min(i32::MAX as usize) as i32, 0);
    let idx_tbl = lua.get_top();
    lua.create_table(m.min(i32::MAX as usize) as i32, 0);
    let score_tbl = lua.get_top();
    for (k, (&idx_val, &sc_opt)) in matched_idx.iter().zip(matched_score.iter()).enumerate() {
        let pos = (k + 1) as i32;
        lua.push_integer(idx_val as isize);
        lua.raw_seti(idx_tbl, pos);
        if let Some(sc) = sc_opt {
            lua.push_integer(sc as isize);
        } else {
            lua.push_bool(false);
        }
        lua.raw_seti(score_tbl, pos);
    }
    2
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn subtract_ranges_handles_disjoint_overlap_and_full_cover() {
        assert_eq!(subtract_ranges(0, 10, &[]), vec![(0, 10)]);
        assert_eq!(subtract_ranges(0, 10, &[(3, 5)]), vec![(0, 2), (6, 10)]);
        assert_eq!(subtract_ranges(0, 10, &[(0, 10)]), Vec::<(i32, i32)>::new());
        assert_eq!(
            subtract_ranges(0, 10, &[(0, 2), (5, 7), (9, 12)]),
            vec![(3, 4), (8, 8)]
        );
    }

    #[test]
    fn lnum_in_vp_ranges_checks_inclusive_bounds() {
        let ranges = [(10, 20), (30, 30)];
        assert!(!lnum_in_vp_ranges(9, &ranges));
        assert!(lnum_in_vp_ranges(10, &ranges));
        assert!(lnum_in_vp_ranges(20, &ranges));
        assert!(!lnum_in_vp_ranges(21, &ranges));
        assert!(lnum_in_vp_ranges(30, &ranges));
    }

    #[test]
    fn lua_type_name_maps_standard_tags() {
        assert_eq!(lua_type_name(LUA_TNIL), "nil");
        assert_eq!(lua_type_name(LUA_TBOOLEAN), "boolean");
        assert_eq!(lua_type_name(LUA_TNUMBER), "number");
        assert_eq!(lua_type_name(LUA_TSTRING), "string");
        assert_eq!(lua_type_name(LUA_TTABLE), "table");
    }
}
