//! Native Rust diagnostic store and semantic tokens batch apply bindings (`vim.rvim.*`).
use super::diag_async_parse::{
    ParsedJsonDoc, ParsedJsonVal, ParsedPublishDiag, poll_completed_job, poll_completed_json_job,
    submit_json_parse_job, submit_parse_job,
};
use super::stack::{LuaStack, SafeLuaFn};
use reovim_state::upcalls_l4_display::reovim_upcall_l4d_hg_syn_name2id;
use reovim_ui::api::autocmd::exec_diagnostic_changed_lua_only;
use reovim_ui::api::extmark::{
    DiagShowItem, DiagSignSpec, DiagUnderlineSpec, OffsetEncoding, RawSemanticToken,
    SemanticLegend, SemanticTokenList, apply_diag_show_batch, buf_loaded_line_count,
    resolve_lsp_ranges, set_diag_location_extmarks,
};
use std::cell::{Cell, RefCell};
use std::collections::{BTreeMap, HashMap};
use std::rc::Rc;

const LUA_REGISTRYINDEX: i32 = -10000;
const LUA_NOREF: i32 = -2;

const LUA_TNIL: i32 = 0;
const LUA_TBOOLEAN: i32 = 1;
const LUA_TLIGHTUSERDATA: i32 = 2;
const LUA_TNUMBER: i32 = 3;
const LUA_TSTRING: i32 = 4;
const LUA_TTABLE: i32 = 5;
const LUA_TFUNCTION: i32 = 6;
const LUA_TUSERDATA: i32 = 7;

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
}

/// The table that the language server sent for a diagnostic, `user_data.lsp`.
enum LspTable {
    /// The list is one of `vim.diagnostic.set()`: Lua keeps its tables, and only what is drawn of
    /// them is here.
    InLua,
    /// An item of `NamespaceStore::lsp_items`.
    Item,
    /// Read by the worker thread. No table was made yet.
    Parsed {
        start_char: i32,
        end_char: i32,
        has_severity: bool,
        has_tags: bool,
        raw_tags: Option<Box<[i32]>>,
    },
}

/// The values are not ones the store holds exactly. It stores nothing, raises nothing and gives no
/// answer: `vim/diagnostic.lua` runs the Lua code of nvim on them instead, which has nvim's results
/// and nvim's errors, in nvim's order.
struct Declined;

struct StoredDiagnostic {
    lnum: i32,
    col: i32,
    end_lnum: i32,
    end_col: i32,
    severity: i32,
    message: StrSpan,
    source: StrSpan,
    code: DiagCode,
    tags: u8,
    /// 0: not placed.
    extmark_id: u32,
    lsp: LspTable,
}

#[derive(Default)]
struct NamespaceStore {
    diags: Vec<StoredDiagnostic>,
    strings: Vec<u8>,
    /// The reference to a list with the table of the server for each diagnostic (`LspTable::Item`).
    lsp_items: Option<i32>,
}

#[derive(Clone, Copy)]
struct DiagHookState {
    bufnr: i32,
    skip_id: i64,
    make_list: i32,
}

thread_local! {
    /// No borrow of it is held while Lua can run. Anything that Lua allocates can run a `__gc`, which can
    /// call `vim.diagnostic.set()`: whoever makes tables of a list holds the list, not the store.
    static STORE: RefCell<BTreeMap<(i32, i32), Rc<NamespaceStore>>> = const { RefCell::new(BTreeMap::new()) };
    /// Active zero-C-marshal `DiagnosticChanged` dispatch state.
    static DIAG_CHANGED_HOOK: Cell<Option<DiagHookState>> = const { Cell::new(None) };
}

/// Puts a list in the place of the one of `key`, which is the buffer and the namespace.
fn replace_list(lua: LuaStack, key: (i32, i32), list: Option<NamespaceStore>) {
    let old = STORE.with_borrow_mut(|store| match list {
        Some(list) => store.insert(key, Rc::new(list)),
        None => store.remove(&key),
    });
    if let Some(items) = old.and_then(|old| old.lsp_items) {
        lua.unref_registry(LUA_REGISTRYINDEX, items);
    }
}

/// The buffer and the namespace in arguments `at` and `at + 1`.
fn list_key(lua: LuaStack, at: i32) -> Option<(i32, i32)> {
    Some((lua.exact_i32(at)?, lua.exact_i32(at + 1)?))
}

/// The namespace of the extmarks at the positions: argument `at`, or what it returns if it is a function.
/// That makes the namespace, which nvim does not do for a list that it refuses.
fn location_namespace(lua: LuaStack, at: i32) -> Option<i32> {
    if lua.type_at(at) != LUA_TFUNCTION {
        return lua.exact_i32(at);
    }
    let base = lua.get_top();
    lua.push_value(at);
    let namespace = (lua.pcall(0, 1, 0) == 0)
        .then(|| lua.exact_i32(-1))
        .flatten();
    lua.set_top(base);
    namespace
}

/// Places the extmarks that follow the positions of `diags` and notes their ids. False: a position
/// needs the code in Lua, and no extmark was changed.
fn place_location_extmarks(bufnr: i32, loc_ns: i32, diags: &mut [StoredDiagnostic]) -> bool {
    let coords: Vec<_> = diags
        .iter()
        .map(|d| (d.lnum, d.col, Some(d.end_lnum), Some(d.end_col)))
        .collect();
    let mut ids = Vec::with_capacity(diags.len());
    if !set_diag_location_extmarks(bufnr, i64::from(loc_ns), &coords, &mut ids) {
        return false;
    }
    for (d, &id) in diags.iter_mut().zip(ids.iter()) {
        d.extmark_id = id;
    }
    true
}

/// `(start_line, start_char, end_line, end_char)`, with the characters as the server counts them.
type LspRange = (i32, i32, i32, i32);

/// Resolves UTF-8/UTF-16/UTF-32 LSP ranges into
/// byte columns for `bufnr`. Returns `None` if resolution fails (e.g. unloaded buffer).
fn resolve_lsp_cols(
    bufnr: i32,
    encoding: OffsetEncoding,
    raw_ranges: &[LspRange],
) -> Option<Vec<(i32, i32)>> {
    let mut cols = Vec::with_capacity(raw_ranges.len());
    if !raw_ranges.is_empty() && !resolve_lsp_ranges(bufnr, encoding, raw_ranges, &mut cols) {
        return None;
    }
    Some(cols)
}

/// Fuzzy-matches a NUL-terminated Lua string slice against `pattern`.
/// Returns `None` when `vslice` contains an interior NUL (caller falls back to Lua),
/// `Some(None)` on no match (`i32::MIN`), or `Some(Some(score))` on match.
fn fuzzy_score_lua_string(vslice: &[u8], pattern: &std::ffi::CStr) -> Option<Option<i32>> {
    if vslice.contains(&0) {
        return None;
    }
    Some(
        reovim_state::upcalls_l4_display::reovim_upcall_l4d_fuzzy_score(vslice, pattern.to_bytes()),
    )
}

pub(super) struct DiagHookGuard<'l> {
    prev: Option<DiagHookState>,
    lua: Option<LuaStack<'l>>,
    owned_ref: i32,
}

impl Drop for DiagHookGuard<'_> {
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
pub(super) fn suspend_diag_changed_hook() -> DiagHookGuard<'static> {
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
    let is_same_buf = lua.exact_i32(-1) == Some(hook.bufnr);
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

    let _suspend = suspend_diag_changed_hook();
    lua.create_table(0, 1);
    lua.raw_geti(LUA_REGISTRYINDEX, hook.make_list);
    if lua.pcall(0, 1, 0) == 0 {
        lua.set_field(-2, c"diagnostics");
        lua.set_field(tbl_idx, c"data");
    }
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
        (c"diag_show_bulk", diag_show_bulk),
        (c"diag_list", diag_list),
        (c"diag_count", diag_count),
        (c"diag_clear", diag_clear),
        (c"diag_ref_count", diag_ref_count),
        (c"is_plain_data", is_plain_data),
        (c"exec_diag_changed", exec_diag_changed),
        (c"semantic_tokens_set", semantic_tokens_set),
        (c"semantic_tokens_apply", semantic_tokens_apply),
        (c"semantic_tokens_take", semantic_tokens_take),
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

fn parse_encoding_bytes(s: &[u8]) -> Option<OffsetEncoding> {
    match s {
        b"utf-8" => Some(OffsetEncoding::Utf8),
        b"utf-16" => Some(OffsetEncoding::Utf16),
        b"utf-32" => Some(OffsetEncoding::Utf32),
        _ => None,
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

/// Whether the value on top of the stack counts as absent in Lua: `nil` or `false`.
fn is_absent(lua: LuaStack) -> bool {
    match lua.type_at(-1) {
        LUA_TNIL => true,
        LUA_TBOOLEAN => !lua.to_bool(-1),
        _ => false,
    }
}

/// The field `key` (a stack index) of the plain table at `table`: a number that is an `i32`, or
/// `None` for one that is absent. Everything else is declined.
fn position_field(lua: LuaStack, table: i32, key: i32) -> Result<Option<i32>, Declined> {
    lua.push_value(key);
    lua.raw_get(table);
    let position = match lua.exact_i32(-1) {
        Some(position) => Ok(Some(position)),
        None if is_absent(lua) => Ok(None),
        None => Err(Declined),
    };
    lua.set_top(-2);
    position
}

/// `vim.rvim.diag_set(bufnr, namespace, location_ns, diagnostics) -> ok, extmarks_placed`
///
/// `location_ns`: see `location_namespace()`.
/// Does what `norm_diag()` does to each table, and keeps what is drawn of it. Declined diagnostics
/// are left as they are.
extern "C-unwind" fn diag_set(lua: LuaStack) -> i32 {
    let Some(key) = list_key(lua, 1).filter(|_| is_plain_table_lua(lua, 4)) else {
        lua.push_bool(false);
        return 1;
    };
    lua.check_stack(20);
    let keys = [
        c"lnum",
        c"col",
        c"end_lnum",
        c"end_col",
        c"severity",
        c"_tags",
        c"bufnr",
        c"namespace",
        c"_extmark_id",
    ]
    .map(|name| {
        lua.push_cstr(name);
        lua.get_top()
    });
    let [
        k_lnum,
        k_col,
        k_end_lnum,
        k_end_col,
        k_severity,
        k_tags,
        k_bufnr,
        k_namespace,
        k_id,
    ] = keys;
    let base = lua.get_top();

    let count = lua.obj_len(4);
    let parse = |i: usize| -> Result<StoredDiagnostic, Declined> {
        lua.raw_geti(4, i as i32);
        if !is_plain_table_lua(lua, -1) {
            return Err(Declined);
        }
        let item = lua.get_top();
        let lnum = position_field(lua, item, k_lnum)?.ok_or(Declined)?;
        let col = position_field(lua, item, k_col)?.unwrap_or(0);
        let end_lnum = position_field(lua, item, k_end_lnum)?.unwrap_or(lnum);
        let end_col = position_field(lua, item, k_end_col)?.unwrap_or(col);
        lua.push_value(k_severity);
        lua.raw_get(item);
        let severity = match lua.type_at(-1) {
            LUA_TNUMBER => lua.exact_i32(-1).ok_or(Declined)?,
            LUA_TSTRING => parse_severity_str(lua.bytes_at(-1)).ok_or(Declined)?,
            _ if is_absent(lua) => 1,
            _ => return Err(Declined),
        };
        // Tags that are no table raise when they are drawn: Lua sees that, and does not ask the store.
        lua.push_value(k_tags);
        lua.raw_get(item);
        let mut tags = 0;
        if lua.type_at(-1) == LUA_TTABLE {
            if !is_plain_table_lua(lua, -1) {
                return Err(Declined);
            }
            let table = lua.get_top();
            for (name, bit) in [
                (c"deprecated", TAG_DEPRECATED),
                (c"unnecessary", TAG_UNNECESSARY),
            ] {
                lua.push_cstr(name);
                lua.raw_get(table);
                if lua.to_bool(-1) {
                    tags |= bit;
                }
            }
        }
        lua.set_top(base);
        Ok(StoredDiagnostic {
            lnum,
            col,
            end_lnum,
            end_col,
            severity,
            message: StrSpan::NONE,
            source: StrSpan::NONE,
            code: DiagCode::None,
            tags,
            extmark_id: 0,
            lsp: LspTable::InLua,
        })
    };
    let Ok(mut diags) = (1..=count)
        .map(parse)
        .collect::<Result<Vec<StoredDiagnostic>, Declined>>()
    else {
        lua.push_bool(false);
        return 1;
    };

    let extmarks_placed = location_namespace(lua, 3)
        .is_some_and(|loc_ns| place_location_extmarks(key.0, loc_ns, &mut diags));

    for (i, d) in diags.iter().enumerate() {
        lua.raw_geti(4, (i + 1) as i32);
        let item = lua.get_top();
        // A `__gc` can have changed the list since it was read.
        if lua.type_at(item) != LUA_TTABLE {
            lua.set_top(base);
            continue;
        }
        let set = |key: i32, value: i32| {
            lua.push_value(key);
            lua.push_integer(value as isize);
            lua.raw_set(item);
        };
        set(k_severity, d.severity);
        set(k_end_lnum, d.end_lnum);
        set(k_col, d.col);
        set(k_end_col, d.end_col);
        set(k_namespace, key.1);
        set(k_bufnr, key.0);
        if extmarks_placed {
            set(k_id, d.extmark_id as i32);
        }
        lua.set_top(base);
    }

    let list = (!diags.is_empty()).then(|| NamespaceStore {
        diags,
        ..NamespaceStore::default()
    });
    replace_list(lua, key, list);
    lua.push_bool(true);
    lua.push_bool(extmarks_placed);
    2
}

/// Goes through the fields of the plain table on top of the stack: `known` gets each name with its value
/// on top, and says if it is one that it takes. What it does not take has to be plain for `is_plain`,
/// see `is_plain_value()`. Declines a table with a metatable.
fn each_field(
    lua: LuaStack,
    is_plain: &mut bool,
    mut known: impl FnMut(&[u8], &mut bool) -> Result<bool, Declined>,
) -> Result<(), Declined> {
    if !is_plain_table_lua(lua, -1) {
        return Err(Declined);
    }
    let table = lua.get_top();
    lua.push_nil();
    while lua.next(table) {
        let is_name = lua.type_at(table + 1) == LUA_TSTRING;
        if !(is_name && known(lua.bytes_at(table + 1), is_plain)?) {
            *is_plain = *is_plain
                && is_name
                && !lua.bytes_at(table + 1).contains(&0)
                && is_plain_value(lua, table + 2, 0);
        }
        lua.set_top(table + 1);
    }
    Ok(())
}

/// The integer on top of the stack. A -0 is one that the API gives back as 0.
fn lsp_integer(lua: LuaStack, is_plain: &mut bool) -> Result<i32, Declined> {
    let number = lua.exact_i32(-1).ok_or(Declined)?;
    if number == 0 && lua.to_number(-1).is_sign_negative() {
        *is_plain = false;
    }
    Ok(number)
}

/// The line and the character of the table on top of the stack.
fn lsp_position(lua: LuaStack, is_plain: &mut bool) -> Result<(i32, i32), Declined> {
    let (mut line, mut character) = (None, None);
    each_field(lua, is_plain, |name, is_plain| {
        match name {
            b"line" => line = Some(lsp_integer(lua, is_plain)?),
            b"character" => character = Some(lsp_integer(lua, is_plain)?),
            _ => return Ok(false),
        }
        Ok(true)
    })?;
    let line = line.filter(|line| *line >= 0).ok_or(Declined)?;
    Ok((line, character.ok_or(Declined)?))
}

/// The tags of the plain list on top of the stack.
fn lsp_tags(lua: LuaStack) -> Result<u8, Declined> {
    if !is_plain_table_lua(lua, -1) {
        return Err(Declined);
    }
    let table = lua.get_top();
    let mut tags = 0;
    for i in 1..=lua.obj_len(table) {
        lua.raw_geti(table, i as i32);
        tags |= match lua.exact_i32(-1) {
            Some(1) => TAG_UNNECESSARY,
            Some(2) => TAG_DEPRECATED,
            _ => return Err(Declined),
        };
        lua.set_top(table);
    }
    Ok(tags)
}

/// Reads the `lsp.Diagnostic` on top of the stack as `diagnostic_lsp_to_vim()` does, and its range. The
/// columns are not known yet.
fn parse_lsp_diagnostic(
    lua: LuaStack,
    strings: &mut Vec<u8>,
    last_source: &mut StrSpan,
    is_plain: &mut bool,
) -> Result<(StoredDiagnostic, LspRange), Declined> {
    let (mut start, mut end, mut message) = (None, None, None);
    let (mut severity, mut source, mut code, mut tags) = (1, StrSpan::NONE, DiagCode::None, 0);
    each_field(lua, is_plain, |name, is_plain| {
        let kind = lua.type_at(-1);
        match name {
            b"range" => each_field(lua, is_plain, |name, is_plain| {
                let position = match name {
                    b"start" => &mut start,
                    b"end" => &mut end,
                    _ => return Ok(false),
                };
                *position = Some(lsp_position(lua, is_plain)?);
                Ok(true)
            })?,
            b"message" if kind == LUA_TSTRING => {
                message = Some(arena_push(strings, lua.bytes_at(-1)));
            }
            b"severity" if kind == LUA_TSTRING => {
                severity = match lua.bytes_at(-1) {
                    b"Error" => 1,
                    b"Warning" => 2,
                    b"Information" => 3,
                    b"Hint" => 4,
                    _ => return Err(Declined),
                };
            }
            b"severity" => severity = lsp_integer(lua, is_plain)?,
            b"source" if kind == LUA_TSTRING => {
                source = arena_push_dedup(strings, lua.bytes_at(-1), last_source);
            }
            b"code" if kind == LUA_TSTRING => {
                code = DiagCode::Span(arena_push(strings, lua.bytes_at(-1)));
            }
            b"code" => code = DiagCode::Int(i64::from(lsp_integer(lua, is_plain)?)),
            b"tags" => {
                tags = lsp_tags(lua)?;
                // It can have more than the list that was read.
                return Ok(false);
            }
            b"message" | b"source" => return Err(Declined),
            _ => return Ok(false),
        }
        Ok(true)
    })?;
    let (lnum, start_char) = start.ok_or(Declined)?;
    let (end_lnum, end_char) = end.ok_or(Declined)?;
    let d = StoredDiagnostic {
        lnum,
        col: 0,
        end_lnum,
        end_col: 0,
        severity,
        message: message.ok_or(Declined)?,
        source,
        code,
        tags,
        extmark_id: 0,
        lsp: LspTable::Item,
    };
    Ok((d, (lnum, start_char, end_lnum, end_char)))
}

/// Finds the columns of `diags`, places the extmarks at the positions (`location_namespace(location_at)`),
/// and keeps the list.
/// Returns whether the extmarks are placed.
fn keep_lsp_list(
    lua: LuaStack,
    key: (i32, i32),
    location_at: i32,
    encoding: OffsetEncoding,
    ranges: &[LspRange],
    mut list: NamespaceStore,
) -> Result<bool, Declined> {
    let cols = resolve_lsp_cols(key.0, encoding, ranges).ok_or(Declined)?;
    for (d, &(col, end_col)) in list.diags.iter_mut().zip(cols.iter()) {
        d.col = col;
        d.end_col = end_col;
    }
    let extmarks_placed = location_namespace(lua, location_at)
        .is_some_and(|loc_ns| place_location_extmarks(key.0, loc_ns, &mut list.diags));
    replace_list(lua, key, (!list.diags.is_empty()).then_some(list));
    Ok(extmarks_placed)
}

/// `vim.rvim.lsp_diag_set(bufnr, namespace, location_ns, lsp_diagnostics, encoding)`
/// `-> ok, extmarks_placed, is_plain`
///
/// `vim.lsp.diagnostic.on_publish_diagnostics` without the tables of `vim.Diagnostic`, which are made
/// when something asks for them. `is_plain`: see `is_plain_data()`.
extern "C-unwind" fn lsp_diag_set(lua: LuaStack) -> i32 {
    let set = || -> Result<(bool, bool), Declined> {
        let key = list_key(lua, 1).ok_or(Declined)?;
        if !is_plain_table_lua(lua, 4) || lua.type_at(5) != LUA_TSTRING {
            return Err(Declined);
        }
        let encoding = parse_encoding_bytes(lua.bytes_at(5)).ok_or(Declined)?;
        let count = lua.obj_len(4);
        let mut list = NamespaceStore {
            diags: Vec::with_capacity(count),
            strings: Vec::with_capacity(count.saturating_mul(32)),
            lsp_items: None,
        };
        let mut last_source = StrSpan::NONE;
        let mut ranges = Vec::with_capacity(count);
        let mut is_plain = true;
        // `next()` gives an item behind a hole, which `#` does not count.
        lua.push_nil();
        let mut entries = 0;
        while lua.next(4) {
            entries += 1;
            lua.set_top(-2);
        }
        if entries != count {
            return Err(Declined);
        }
        lua.check_stack(24);
        lua.create_table(count as i32, 0);
        let items = lua.get_top();
        for i in 1..=count {
            lua.raw_geti(4, i as i32);
            let (d, range) =
                parse_lsp_diagnostic(lua, &mut list.strings, &mut last_source, &mut is_plain)?;
            list.diags.push(d);
            ranges.push(range);
            lua.set_top(items + 1);
            lua.raw_seti(items, i as i32);
        }
        if count > 0 {
            list.lsp_items = Some(lua.ref_registry(LUA_REGISTRYINDEX));
        }
        let reference = list.lsp_items;
        let placed = keep_lsp_list(lua, key, 3, encoding, &ranges, list);
        if let (Err(Declined), Some(reference)) = (&placed, reference) {
            lua.unref_registry(LUA_REGISTRYINDEX, reference);
        }
        Ok((placed?, is_plain))
    };
    let base = lua.get_top();
    let result = set();
    lua.set_top(base);
    lua.push_bool(result.is_ok());
    let (extmarks_placed, is_plain) = result.unwrap_or_default();
    lua.push_bool(extmarks_placed);
    lua.push_bool(is_plain);
    3
}

/// Whether `vim.deepcopy(value, true)` of the value at `idx` is what a callback gets of it as `data`
/// of `nvim_exec_autocmds()`: tables without a metatable that are a list or have only names as
/// keys, and no function, thread or userdata.
fn is_plain_value(lua: LuaStack, idx: i32, depth: u32) -> bool {
    match lua.type_at(idx) {
        LUA_TSTRING | LUA_TBOOLEAN => return true,
        LUA_TNUMBER => {
            let number = lua.to_number(idx);
            return number != 0.0 || number.is_sign_positive();
        }
        LUA_TUSERDATA | LUA_TLIGHTUSERDATA => {
            lua.push_nil_ref();
            let is_nil = lua.raw_equal(idx, -1);
            lua.set_top(-2);
            return is_nil;
        }
        LUA_TTABLE => {}
        _ => return false,
    }
    // A table in itself ends here too: nvim has an error for it.
    if depth >= 60 || !lua.check_stack(8) {
        return false;
    }
    let top = lua.get_top();
    if lua.get_metatable(idx) {
        lua.push_empty_dict_ref();
        let is_empty_dict = lua.raw_equal(-1, -2);
        lua.set_top(top);
        lua.push_nil();
        let is_plain = is_empty_dict && !lua.next(idx);
        lua.set_top(top);
        return is_plain;
    }
    let len = lua.obj_len(idx);
    let (mut names, mut numbers) = (0, 0);
    lua.push_nil();
    while lua.next(idx) {
        match lua.type_at(-2) {
            // The API ends a name at its first NUL.
            LUA_TSTRING if !lua.bytes_at(-2).contains(&0) => names += 1,
            _ if lua
                .exact_i32(-2)
                .is_some_and(|n| n >= 1 && n as usize <= len) =>
            {
                numbers += 1
            }
            _ => {
                lua.set_top(top);
                return false;
            }
        }
        if !is_plain_value(lua, lua.get_top(), depth + 1) {
            lua.set_top(top);
            return false;
        }
        lua.set_top(-2);
    }
    (names == 0 || numbers == 0) && numbers == len
}

/// `vim.rvim.is_plain_data(value) -> bool`
extern "C-unwind" fn is_plain_data(lua: LuaStack) -> i32 {
    let is_plain = is_plain_value(lua, 1, 0);
    lua.push_bool(is_plain);
    1
}

/// The four entries, one for each severity, of the plain list `field` in the table at argument 3,
/// for the severities in `used`. `read` declines what `nvim_buf_set_extmark()` raises for.
fn severity_entries<T: Default>(
    lua: LuaStack,
    field: &std::ffi::CStr,
    used: u8,
    read: impl Fn() -> Option<T>,
) -> Result<[T; 5], Declined> {
    let mut values: [T; 5] = Default::default();
    let base = lua.get_top();
    lua.get_field(3, field);
    for (severity, value) in values.iter_mut().enumerate().skip(1) {
        if used & (1 << severity) != 0 {
            lua.raw_geti(base + 1, severity as i32);
            *value = read().ok_or(Declined)?;
            lua.set_top(base + 1);
        }
    }
    lua.set_top(base);
    Ok(values)
}

/// `vim.rvim.diag_show_bulk(bufnr, namespace, options) -> ok`
///
/// Draws the built-in `underline` or `signs` extmarks of the whole stored list, in the order of the
/// list, without materializing Lua diagnostic tables. The caller has cleared the namespaces.
/// `ok == false`: nothing was drawn, and the handler in Lua has to do it.
extern "C-unwind" fn diag_show_bulk(lua: LuaStack) -> i32 {
    let base = lua.get_top();
    let is_drawn = draw_stored(lua).unwrap_or(false);
    lua.set_top(base);
    lua.push_bool(is_drawn);
    1
}

fn draw_stored(lua: LuaStack) -> Result<bool, Declined> {
    let key = list_key(lua, 1).ok_or(Declined)?;
    let number = |field: &std::ffi::CStr| {
        lua.get_field(3, field);
        let number = lua.exact_i32(-1);
        lua.set_top(-2);
        number
    };
    let severity_sort = number(c"severity_sort").ok_or(Declined)?;
    let sev_mask = number(c"severities").ok_or(Declined)? as u8;
    let ns = i64::from(number(c"ns").ok_or(Declined)?);
    let is_signs = number(c"is_signs") == Some(1);
    let last_line = buf_loaded_line_count(key.0).ok_or(Declined)? - 1;

    let mut items: Vec<DiagShowItem> = STORE
        .with_borrow(|store| {
            let list = store.get(&key)?;
            Some(list.diags.iter().map(DiagShowItem::from).collect())
        })
        .ok_or(Declined)?;
    // nvim takes a position that is outside of the buffer into it before it sorts.
    for item in &mut items {
        item.lnum = item.lnum.min(last_line).max(0);
        item.end_lnum = item.end_lnum.min(last_line).max(0);
        item.col = item.col.max(0);
        item.end_col = item.end_col.max(0);
    }
    let order = |i: &DiagShowItem| (i.severity, i.lnum, i.col, i.end_lnum, i.end_col);
    match severity_sort {
        // `severity_sort = true` -> upstream `diagnostic_cmp(..., 'severity', true)` (descending)
        1 => items.sort_by_key(|i| std::cmp::Reverse(order(i))),
        // `severity_sort = { reverse = true }` -> upstream `diagnostic_cmp(..., 'severity', false)`
        2 => items.sort_by_key(order),
        _ => {}
    }
    // Which of two equal diagnostics comes first is up to `table.sort`; it shows if tags differ.
    if severity_sort != 0
        && items
            .windows(2)
            .any(|w| w[0].tags != w[1].tags && order(&w[0]) == order(&w[1]))
    {
        return Err(Declined);
    }

    // nvim reads an option when it draws a diagnostic of its severity.
    let used = items
        .iter()
        .filter(|i| (1..=4).contains(&i.severity))
        .fold(0, |used, i| used | 1u8 << i.severity)
        & sev_mask;
    let priorities = severity_entries(lua, c"priority", used, || lua.priority(-1))?;
    let group = || match lua.type_at(-1) {
        LUA_TNIL => Some(0),
        LUA_TSTRING => match lua.bytes_at(-1) {
            b"" => Some(0),
            name => existing_group(plain_group_name(name)?),
        },
        _ => None,
    };
    let (mut underline, mut signs) = (None, None);
    if is_signs {
        let texts = severity_entries(lua, c"text", used, || {
            (lua.type_at(-1) == LUA_TSTRING).then(|| lua.bytes_at(-1).to_vec())
        })?;
        signs = Some(DiagSignSpec {
            ns,
            sev_mask: used,
            priorities,
            texts,
            sign_hl_ids: severity_entries(lua, c"hl", used, group)?,
            num_hl_ids: severity_entries(lua, c"numhl", used, group)?,
            line_hl_ids: severity_entries(lua, c"linehl", used, group)?,
        });
    } else {
        let has_tag = |bit| {
            let severities = items.iter().filter(|i| i.tags & bit != 0);
            severities.fold(0, |all, i| all | 1u32.unbounded_shl(i.severity as u32))
                & u32::from(used)
                != 0
        };
        let tag_group = |bit, name| {
            (has_tag(bit).then(|| existing_group(name)))
                .flatten()
                .unwrap_or(0)
        };
        underline = Some(DiagUnderlineSpec {
            ns,
            sev_mask: used,
            hl_ids: severity_entries(lua, c"hl", used, group)?,
            deprecated_hl_id: tag_group(TAG_DEPRECATED, "DiagnosticDeprecated"),
            unnecessary_hl_id: tag_group(TAG_UNNECESSARY, "DiagnosticUnnecessary"),
            priorities,
        });
    }
    Ok(apply_diag_show_batch(
        key.0,
        &items,
        underline.as_ref(),
        signs.as_ref(),
    ))
}

/// The id of a highlight group. nvim makes a group that is missing when it draws the first diagnostic with
/// it, which decides about its id: so none is made here.
fn existing_group(name: &str) -> Option<i32> {
    let name = std::ffi::CString::new(name).ok()?;
    let id = reovim_upcall_l4d_hg_syn_name2id(&name);
    (id > 0).then_some(id)
}

/// `name` if a highlight group can have it. nvim has a message for each other name.
fn plain_group_name(name: &[u8]) -> Option<&str> {
    let is_plain = name.len() <= 200
        && name
            .iter()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'_' | b'.' | b'@' | b'-'));
    is_plain.then(|| core::str::from_utf8(name).ok())?
}

impl From<&StoredDiagnostic> for DiagShowItem {
    fn from(d: &StoredDiagnostic) -> Self {
        Self {
            lnum: d.lnum,
            col: d.col,
            end_lnum: d.end_lnum,
            end_col: d.end_col,
            severity: d.severity,
            tags: d.tags,
        }
    }
}

/// Names for the fields of tables, in stack slots: a name is looked up once for a whole list.
struct FieldNames<'l> {
    lua: LuaStack<'l>,
    first: i32,
}

/// The fields of a `vim.Diagnostic`, then those of a `lsp.Diagnostic`.
const FIELD_NAMES: [&[u8]; 22] = [
    b"bufnr",
    b"namespace",
    b"lnum",
    b"col",
    b"end_lnum",
    b"end_col",
    b"severity",
    b"message",
    b"source",
    b"code",
    b"_tags",
    b"deprecated",
    b"unnecessary",
    b"_extmark_id",
    b"user_data",
    b"lsp",
    b"line",
    b"character",
    b"start",
    b"end",
    b"range",
    b"tags",
];

impl<'l> FieldNames<'l> {
    fn push(lua: LuaStack<'l>) -> Self {
        let first = lua.get_top() + 1;
        for name in FIELD_NAMES {
            lua.push_bytes(name);
        }
        Self { lua, first }
    }

    /// Sets the field `name` of the table below the value on top of the stack to that value.
    fn set(&self, name: &[u8]) {
        let slot = FIELD_NAMES.iter().position(|field| *field == name);
        let slot = slot.expect("a name of FIELD_NAMES") as i32;
        self.lua.push_value(self.first + slot);
        self.lua.insert(-2);
        self.lua.raw_set(-3);
    }

    fn set_integer(&self, name: &[u8], value: i32) {
        self.lua.push_integer(value as isize);
        self.set(name);
    }

    fn set_true(&self, name: &[u8]) {
        self.lua.push_bool(true);
        self.set(name);
    }

    /// Sets the message, the source and the code of the table on top of the stack.
    fn set_texts(&self, d: &StoredDiagnostic, strings: &[u8]) {
        for (name, text) in [(&b"message"[..], d.message), (b"source", d.source)] {
            if text.is_some() {
                self.lua.push_bytes(text.as_slice(strings));
                self.set(name);
            }
        }
        match d.code {
            DiagCode::None => return,
            DiagCode::Int(number) => self.lua.push_integer(number as isize),
            DiagCode::Span(text) => self.lua.push_bytes(text.as_slice(strings)),
        }
        self.set(b"code");
    }
}

/// Pushes the `vim.Diagnostic` that `diagnostic_lsp_to_vim()` and `vim.diagnostic.set()` make of what
/// the server sent.
fn push_stored_diagnostic(
    names: &FieldNames,
    key: (i32, i32),
    list: &NamespaceStore,
    index: usize,
    lsp_items: i32,
) {
    let lua = names.lua;
    let d = &list.diags[index];
    lua.create_table(0, 12);
    names.set_integer(b"bufnr", key.0);
    names.set_integer(b"namespace", key.1);
    names.set_integer(b"lnum", d.lnum);
    names.set_integer(b"col", d.col);
    names.set_integer(b"end_lnum", d.end_lnum);
    names.set_integer(b"end_col", d.end_col);
    names.set_integer(b"severity", d.severity);
    names.set_texts(d, &list.strings);
    if d.tags != 0 {
        lua.create_table(0, 2);
        if d.tags & TAG_DEPRECATED != 0 {
            names.set_true(b"deprecated");
        }
        if d.tags & TAG_UNNECESSARY != 0 {
            names.set_true(b"unnecessary");
        }
        names.set(b"_tags");
    }
    if d.extmark_id != 0 {
        names.set_integer(b"_extmark_id", d.extmark_id as i32);
    }
    lua.create_table(0, 1);
    match &d.lsp {
        LspTable::InLua => lua.push_nil(),
        LspTable::Item => lua.raw_geti(lsp_items, (index + 1) as i32),
        LspTable::Parsed {
            start_char,
            end_char,
            has_severity,
            has_tags,
            raw_tags,
        } => {
            lua.create_table(0, 6);
            lua.create_table(0, 2);
            for (name, line, character) in [
                (&b"start"[..], d.lnum, *start_char),
                (b"end", d.end_lnum, *end_char),
            ] {
                lua.create_table(0, 2);
                names.set_integer(b"line", line);
                names.set_integer(b"character", character);
                names.set(name);
            }
            names.set(b"range");
            if *has_severity {
                names.set_integer(b"severity", d.severity);
            }
            names.set_texts(d, &list.strings);
            if *has_tags {
                let unnecessary = (d.tags & TAG_UNNECESSARY != 0).then_some(1);
                let deprecated = (d.tags & TAG_DEPRECATED != 0).then_some(2);
                let known: Vec<i32> = unnecessary.into_iter().chain(deprecated).collect();
                let tags = raw_tags.as_deref().unwrap_or(&known);
                lua.create_table(tags.len() as i32, 0);
                for (i, &tag) in tags.iter().enumerate() {
                    lua.push_integer(tag as isize);
                    lua.raw_seti(-2, (i + 1) as i32);
                }
                names.set(b"tags");
            }
        }
    }
    names.set(b"lsp");
    names.set(b"user_data");
}

/// `vim.rvim.diag_list(bufnr, namespace, only_fresh) -> vim.Diagnostic[]?`
///
/// Makes the tables of a list from a language server. `only_fresh`: nil if a table in them is one that
/// something else has too.
extern "C-unwind" fn diag_list(lua: LuaStack) -> i32 {
    let Some(key) = list_key(lua, 1) else {
        return 0;
    };
    let stored = || STORE.with_borrow(|store| store.get(&key).cloned());
    // Before anything is pushed: the slot of an argument that is left out gets the next value.
    let only_fresh = lua.to_bool(3);
    let base = lua.get_top();
    lua.check_stack(40);
    let names = FieldNames::push(lua);
    let first = lua.get_top();
    while let Some(list) = stored() {
        if only_fresh && list.lsp_items.is_some() {
            break;
        }
        match list.lsp_items {
            Some(items) => lua.raw_geti(LUA_REGISTRYINDEX, items),
            None => lua.push_nil(),
        }
        let lsp_items = lua.get_top();
        lua.create_table(list.diags.len() as i32, 0);
        for index in 0..list.diags.len() {
            push_stored_diagnostic(&names, key, &list, index, lsp_items);
            lua.raw_seti(-2, (index + 1) as i32);
        }
        // A `__gc` can have stored another list meanwhile.
        if stored().is_some_and(|now| Rc::ptr_eq(&now, &list)) {
            return 1;
        }
        lua.set_top(first);
    }
    lua.set_top(base);
    0
}

/// `vim.rvim.diag_count(bufnr, namespace) -> integer[]`
///
/// Each severity in the list with the number of its diagnostics behind it, in the order of the
/// diagnostics: nvim fills its table in it, which decides the order of `pairs()` over the counts, so of
/// the default 'statusline'.
extern "C-unwind" fn diag_count(lua: LuaStack) -> i32 {
    let mut counts: Vec<(i32, isize)> = Vec::new();
    if let Some(key) = list_key(lua, 1) {
        STORE.with_borrow(|store| {
            for d in store.get(&key).map_or(&[][..], |list| &list.diags) {
                match counts.iter_mut().find(|(seen, _)| *seen == d.severity) {
                    Some((_, count)) => *count += 1,
                    None => counts.push((d.severity, 1)),
                }
            }
        });
    }
    lua.create_table(2 * counts.len() as i32, 0);
    let numbers = counts.iter().flat_map(|&(d, n)| [d as isize, n]);
    for (i, number) in numbers.enumerate() {
        lua.push_integer(number);
        lua.raw_seti(-2, i as i32 + 1);
    }
    1
}

/// `vim.rvim.diag_clear(bufnr, namespace_or_nil)`
extern "C-unwind" fn diag_clear(lua: LuaStack) -> i32 {
    let Some(bufnr) = lua.exact_i32(1) else {
        return 0;
    };
    let keys: Vec<(i32, i32)> = match lua.exact_i32(2) {
        Some(namespace) => vec![(bufnr, namespace)],
        None if lua.type_at(2) == LUA_TNIL => STORE.with_borrow(|store| {
            let lists = store.range((bufnr, i32::MIN)..=(bufnr, i32::MAX));
            lists.map(|(key, _)| *key).collect()
        }),
        None => Vec::new(),
    };
    for key in keys {
        replace_list(lua, key, None);
    }
    0
}

/// `vim.rvim.diag_ref_count() -> integer`: how many Lua values the store holds, for the tests.
extern "C-unwind" fn diag_ref_count(lua: LuaStack) -> i32 {
    let count = STORE.with_borrow(|store| {
        let lists = store.values().filter(|list| list.lsp_items.is_some());
        lists.count()
    });
    lua.push_integer(count as isize);
    1
}

/// `vim.rvim.exec_diag_changed(bufnr, skip_autocmd_id_or_nil, make_list) -> bool`
///
/// Dispatches `DiagnosticChanged` directly via `apply_autocmds_group` with zero C `Object`
/// marshaling when all registered `DiagnosticChanged` autocmds are pure Lua callbacks: each gets a
/// list of its own from `make_list`. The status autocommand `skip_autocmd_id` reads none.
/// Returns `false` if any non-Lua autocmd exists (or buffer is invalid) so Lua can fall back.
extern "C-unwind" fn exec_diag_changed(lua: LuaStack) -> i32 {
    let Some(bufnr) = lua.exact_i32(1) else {
        lua.push_bool(false);
        return 1;
    };
    let skip_id = lua.exact_i32(2).map_or(0, i64::from);
    lua.push_value(3);
    let make_list = lua.ref_registry(LUA_REGISTRYINDEX);
    // The RAII `DiagHookGuard` guarantees both the thread-local hook and the registry ref
    // are restored/released even if a Lua callback unwinds.
    let prev = DIAG_CHANGED_HOOK.with(|c| {
        c.replace(Some(DiagHookState {
            bufnr,
            skip_id,
            make_list,
        }))
    });
    let _guard = DiagHookGuard {
        prev,
        lua: Some(lua),
        owned_ref: make_list,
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

thread_local! {
    /// The semantic tokens of each buffer and namespace (one per client).
    static SEMANTIC_TOKENS: RefCell<HashMap<(i32, i64), SemanticTokenList>> =
        RefCell::new(HashMap::new());
}

/// The buffer and the namespace in arguments 1 and 2.
fn semantic_tokens_key(lua: LuaStack) -> Option<(i32, i64)> {
    (lua.type_at(1) == LUA_TNUMBER && lua.type_at(2) == LUA_TNUMBER)
        .then(|| (lua.to_integer(1) as i32, lua.to_integer(2) as i64))
}

/// The strings in the plain list at `idx`. `None` for one that no highlight group can have in its name.
fn plain_string_list(lua: LuaStack, idx: i32) -> Option<Vec<String>> {
    if !is_plain_table_lua(lua, idx) {
        return None;
    }
    (1..=lua.obj_len(idx))
        .map(|i| {
            lua.raw_geti(idx, i as i32);
            let name = (lua.type_at(-1) == LUA_TSTRING)
                .then(|| plain_group_name(lua.bytes_at(-1)).map(str::to_owned))
                .flatten();
            lua.set_top(-2);
            name
        })
        .collect()
}

/// The tokens in the plain list of numbers at `idx`. `None` for what `tokens_to_ranges()` raises an
/// error for, and for numbers that are not whole or negative.
fn raw_semantic_tokens(
    lua: LuaStack,
    idx: i32,
    legend: &SemanticLegend,
) -> Option<Vec<RawSemanticToken>> {
    if !is_plain_table_lua(lua, idx) || !lua.obj_len(idx).is_multiple_of(5) {
        return None;
    }
    let count = lua.obj_len(idx) / 5;
    let mut tokens = Vec::with_capacity(count);
    for i in 0..count {
        let field = |k: usize| {
            lua.raw_geti(idx, (i * 5 + k) as i32);
            let number = (lua.type_at(-1) == LUA_TNUMBER).then(|| lua.to_number(-1));
            let whole = lua.exact_i32(-1).filter(|n| *n >= 0);
            lua.set_top(-2);
            number.map(|number| (number, whole))
        };
        let (delta_line, delta_start, length) = (field(1)?.1?, field(2)?.1?, field(3)?.1?);
        let kind = field(4)?
            .1
            .map(|n| n as usize)
            .filter(|n| *n < legend.types.len());
        let modifiers = field(5)?.0;
        if kind.is_some() && !semantic_mod_mask_valid(modifiers, legend.modifiers.len()) {
            return None;
        }
        tokens.push(RawSemanticToken {
            delta_line,
            delta_start,
            length,
            kind,
            modifiers: modifiers as u32,
        });
    }
    Some(tokens)
}

/// `vim.rvim.semantic_tokens_set(bufnr, ns, data, token_types, token_modifiers, encoding, eol_offset) -> bool`
/// Replaces the tokens of the buffer and namespace. Returns `false`, with those before still there, for a
/// payload that `tokens_to_ranges()` has to handle, which may raise.
extern "C-unwind" fn semantic_tokens_set(lua: LuaStack) -> i32 {
    let list = semantic_tokens_key(lua).and_then(|key| {
        if lua.type_at(6) != LUA_TSTRING {
            return None;
        }
        let encoding = parse_encoding_bytes(lua.bytes_at(6))?;
        let legend = SemanticLegend {
            types: plain_string_list(lua, 4)?,
            modifiers: plain_string_list(lua, 5)?,
        };
        let raw = raw_semantic_tokens(lua, 3, &legend)?;
        let eol_offset = lua.exact_i32(7)?;
        SemanticTokenList::new(key.0, encoding, eol_offset, legend, &raw).map(|list| (key, list))
    });
    lua.push_bool(list.is_some());
    if let Some((key, list)) = list {
        SEMANTIC_TOKENS.with_borrow_mut(|lists| lists.insert(key, list));
    }
    1
}

/// `vim.rvim.semantic_tokens_apply(bufnr, ns, filetype, priority, topline, botline) -> bool`
/// Places the extmarks of the tokens in the drawn lines.
extern "C-unwind" fn semantic_tokens_apply(lua: LuaStack) -> i32 {
    let applied = semantic_tokens_key(lua).is_some_and(|key| {
        if lua.type_at(3) != LUA_TSTRING {
            return false;
        }
        let Some(filetype) = plain_group_name(lua.bytes_at(3)).map(str::to_owned) else {
            return false;
        };
        // The marks of a modifier get 1 more, those of a type with a modifier 2.
        let Some(priority) = lua.priority(4).filter(|p| *p <= u16::MAX - 2) else {
            return false;
        };
        let (Some(topline), Some(botline)) = (lua.exact_i32(5), lua.exact_i32(6)) else {
            return false;
        };
        // A fold may evaluate 'foldexpr', which can come back here: the list is not borrowed then.
        let Some(mut list) = SEMANTIC_TOKENS.with_borrow_mut(|lists| lists.remove(&key)) else {
            return false;
        };
        let applied = list.apply(key.0, key.1, &filetype, priority, topline, botline);
        SEMANTIC_TOKENS.with_borrow_mut(|lists| {
            lists.entry(key).or_insert(list);
        });
        applied
    });
    lua.push_bool(applied);
    1
}

/// `vim.rvim.semantic_tokens_take(bufnr, ns) -> STTokenRange[]`
/// Removes the tokens of the buffer and namespace and returns them as `tokens_to_ranges()` does.
extern "C-unwind" fn semantic_tokens_take(lua: LuaStack) -> i32 {
    let list = semantic_tokens_key(lua)
        .and_then(|key| SEMANTIC_TOKENS.with_borrow_mut(|lists| lists.remove(&key)));
    lua.check_stack(8);
    lua.create_table(
        list.as_ref().map_or(0, |list| list.tokens().len()) as i32,
        0,
    );
    let Some(list) = list else {
        return 1;
    };
    let set_integer = |name: &[u8], value: i32| {
        lua.push_bytes(name);
        lua.push_integer(value as isize);
        lua.raw_set(-3);
    };
    for (i, token) in list.tokens().iter().enumerate() {
        let (kind, modifiers) = list.names(token);
        lua.create_table(0, 7);
        set_integer(b"line", token.line);
        set_integer(b"end_line", token.end_line);
        set_integer(b"start_col", token.start_col);
        set_integer(b"end_col", token.end_col);
        lua.push_bytes(b"type");
        lua.push_bytes(kind.as_bytes());
        lua.raw_set(-3);
        lua.push_bytes(b"modifiers");
        lua.create_table(0, 0);
        for modifier in modifiers {
            lua.push_bytes(modifier.as_bytes());
            lua.push_bool(true);
            lua.raw_set(-3);
        }
        lua.raw_set(-3);
        lua.push_bytes(b"marked");
        lua.push_bool(token.marked);
        lua.raw_set(-3);
        lua.raw_seti(-2, (i + 1) as i32);
    }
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
    let waker = (lua.type_at(2) == LUA_TUSERDATA).then(|| super::luv::async_waker(lua, 2));
    let job_id = submit_parse_job(body, waker);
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

/// `vim.rvim.diag_commit_parsed(job_id, bufnr, namespace, location_ns, encoding)`
/// `-> ok, extmarks_placed, count`
extern "C-unwind" fn diag_commit_parsed(lua: LuaStack) -> i32 {
    let commit = || -> Result<(bool, usize), Declined> {
        let key = list_key(lua, 2).ok_or(Declined)?;
        if lua.type_at(1) != LUA_TNUMBER || lua.type_at(5) != LUA_TSTRING {
            return Err(Declined);
        }
        let job_id = lua.to_integer(1) as u64;
        let encoding = parse_encoding_bytes(lua.bytes_at(5)).ok_or(Declined)?;
        let parsed = READY_PARSED
            .with_borrow_mut(|jobs| jobs.remove(&job_id))
            .ok_or(Declined)?;
        let count = parsed.items.len();
        let mut ranges = Vec::with_capacity(count);
        let mut diags = Vec::with_capacity(count);
        for item in parsed.items {
            ranges.push((item.lnum, item.start_char, item.end_lnum, item.end_char));
            diags.push(StoredDiagnostic {
                lnum: item.lnum,
                col: 0,
                end_lnum: item.end_lnum,
                end_col: 0,
                severity: item.severity,
                message: item.message,
                source: item.source,
                code: item.code,
                tags: item.tags,
                extmark_id: 0,
                lsp: LspTable::Parsed {
                    start_char: item.start_char,
                    end_char: item.end_char,
                    has_severity: item.has_severity,
                    has_tags: item.has_tags,
                    raw_tags: item.raw_tags,
                },
            });
        }
        let list = NamespaceStore {
            diags,
            strings: parsed.arena,
            lsp_items: None,
        };
        let placed = keep_lsp_list(lua, key, 4, encoding, &ranges, list)?;
        Ok((placed, count))
    };
    let result = commit();
    lua.push_bool(result.is_ok());
    let (extmarks_placed, count) = result.unwrap_or_default();
    lua.push_bool(extmarks_placed);
    lua.push_integer(count as isize);
    3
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
    let waker = (lua.type_at(2) == LUA_TUSERDATA).then(|| super::luv::async_waker(lua, 2));
    let job_id = submit_json_parse_job(body, waker);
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
/// Batch fuzzy-scores LSP `CompletionItem` tables in Rust using `reovim_upcall_l4d_fuzzy_score`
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
    let Ok(pattern) = std::ffi::CString::new(pslice) else {
        lua.push_nil();
        return 1;
    };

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
            let Some(maybe_score) = fuzzy_score_lua_string(lua.bytes_at(-1), &pattern) else {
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

        // 3) label (fall back to Lua on non-string or embedded NUL)
        lua.push_value(k_label);
        lua.raw_get(item_slot);
        let scored = (lua.type_at(-1) == LUA_TSTRING)
            .then(|| fuzzy_score_lua_string(lua.bytes_at(-1), &pattern))
            .flatten();
        let Some(maybe_score) = scored else {
            lua.set_top(base);
            lua.push_nil();
            return 1;
        };
        if let Some(score) = maybe_score {
            matched_idx.push(i as i32);
            matched_score.push(Some(score));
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
