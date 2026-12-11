//! API ownership, keysets, error state and borrowed editor handles.
pub const BUFFER_LINES: usize = reovim_base::typed_refs::buf::LINES.offset();
pub(crate) const BUFFER_HANDLE: usize = reovim_base::typed_refs::buf::NUMBER.offset();
use crate::runtime::retired::c_script_is_lua as script_is_lua;
use crate::{
    allocation::{self, Arena},
    decoration::{
        ApiArray as Array, ApiData, ApiDict as Dict, ApiError as Error, ApiObject as Object,
        ApiPair as Pair, ApiString as String,
    },
    event::unpacker,
    maps::{self, Map},
    value::{
        self, Dict as VimDict, DictItem, Value,
        expression::evaluator::{self, parser::ScriptContext},
    },
};
use core::{
    cell::Cell,
    ffi::{CStr, VaList, c_void},
    mem, ptr,
};
use reovim_state::typed_refs::{
    BufferRef, LiveBuffer, LiveRef, LiveTabpage, LiveWindow, WindowRef,
};
#[repr(C)]
pub struct TryState {
    pub exception: *mut c_void,
    pub private_messages: *mut c_void,
    pub messages: *mut *mut c_void,
    pub interrupted: i32,
    pub throwing: bool,
    pub rethrow: i32,
    pub emsg: i32,
}

impl Default for TryState {
    #[inline]
    fn default() -> Self {
        Self {
            exception: ptr::null_mut(),
            private_messages: ptr::null_mut(),
            messages: ptr::null_mut(),
            interrupted: 0,
            throwing: false,
            rethrow: 0,
            emsg: 0,
        }
    }
}
#[repr(C)]
pub struct Key {
    pub name: *const u8,
    pub offset: usize,
    pub kind: i32,
    pub optional: i32,
    pub highlight: bool,
}
pub type Hash = unsafe extern "C" fn(*const u8, usize) -> *mut Key;
#[repr(C)]
#[derive(Clone, Copy)]
pub struct Chunk {
    pub text: String,
    pub highlight: i32,
}
#[repr(C)]
pub struct Message {
    pub size: usize,
    pub capacity: usize,
    pub items: *mut Chunk,
}
#[repr(C)]
pub struct Builder {
    pub array: Array,
    pub initial: [Object; 16],
}
// `HLF_E` and script ID constants.
/// `HLF_E` (highlight_defs.h).
const HLF_E: i32 = 6;
/// `SID_LUA` and `SID_API_CLIENT`.
const SID_LUA: i32 = -8;
const SID_API_CLIENT: i32 = -9;

#[allow(unused)]
pub mod helpers_hf {
    use super::*;
    #[inline(always)]
    pub(crate) fn current_buffer() -> *mut *mut c_void {
        crate::startup::globals_retired::curbuf
            .get()
            .cast::<*mut c_void>()
    }
    #[inline(always)]
    pub(crate) fn current_window() -> *mut *mut c_void {
        crate::startup::globals_retired::curwin
            .get()
            .cast::<*mut c_void>()
    }
    #[inline(always)]
    pub(crate) fn current_tab() -> *mut *mut c_void {
        crate::startup::globals_retired::curtab
            .get()
            .cast::<*mut c_void>()
    }
    #[inline(always)]
    pub(crate) fn max_line() -> i64 {
        i32::MAX as i64
    }
    #[inline(always)]
    pub(crate) fn max_column() -> i64 {
        i32::MAX as i64
    }
    #[inline(always)]
    pub(crate) fn buffer_handles() -> *mut Map {
        crate::startup::globals_retired::buffer_handles
            .get()
            .cast::<Map>()
    }
    #[inline(always)]
    pub(crate) fn window_handles() -> *mut Map {
        crate::startup::globals_retired::window_handles
            .get()
            .cast::<Map>()
    }
    #[inline(always)]
    pub(crate) fn tabpage_handles() -> *mut Map {
        crate::startup::globals_retired::tabpage_handles
            .get()
            .cast::<Map>()
    }
    #[inline(always)]
    pub(crate) fn exception() -> *mut *mut c_void {
        crate::startup::globals_retired::current_exception
            .get()
            .cast::<*mut c_void>()
    }
    #[inline(always)]
    pub(crate) fn messages() -> *mut *mut *mut c_void {
        crate::startup::globals_retired::msg_list
            .get()
            .cast::<*mut *mut c_void>()
    }
    #[inline(always)]
    pub fn script() -> *mut ScriptContext {
        crate::startup::globals_retired::current_sctx
            .get()
            .cast::<ScriptContext>()
    }
    #[inline(always)]
    pub(crate) fn internal_vim() -> u64 {
        1 << 63
    }
    #[inline(always)]
    pub(crate) fn internal_lua() -> u64 {
        (1 << 63) + 1
    }
    #[inline(always)]
    pub(crate) fn packed() -> *const u8 {
        PACKED_API_METADATA.as_ptr()
    }
    #[inline(always)]
    pub(crate) fn scratch() -> *mut u8 {
        crate::startup::globals_retired::IObuff.get().cast::<u8>()
    }
}

pub(crate) const fn nil() -> Object {
    Object {
        kind: 0,
        data: ApiData { integer: 0 },
    }
}
pub(crate) use crate::script::api_object::{
    boolean, borrowed, dictionary, empty_dict, empty_string, integer, string,
};
pub(crate) fn empty_array() -> Array {
    Array {
        size: 0,
        capacity: 0,
        items: ptr::null_mut(),
    }
}
pub(crate) unsafe fn bytes<'a>(p: *const u8) -> &'a [u8] {
    // SAFETY: Caller passes a valid NUL-terminated string pointer.
    unsafe { CStr::from_ptr(p.cast()).to_bytes() }
}
/// Pure Safe Rust slice truncation at the first NUL byte.
pub(crate) fn truncate_at_nul(bytes: &[u8]) -> &[u8] {
    match bytes.iter().position(|&b| b == 0) {
        Some(idx) => &bytes[..idx],
        None => bytes,
    }
}
pub(crate) fn take_error_message(err: &mut Error, fallback: &str) -> std::string::String {
    let msg = if !err.message.is_null() {
        // SAFETY: `err.message` is NUL-terminated when non-null per Neovim `Error` contract.
        unsafe { CStr::from_ptr(err.message.cast()) }
            .to_string_lossy()
            .into_owned()
    } else {
        fallback.to_owned()
    };
    clear_error_ref(err);
    msg
}

/// Allocates a NUL-terminated heap copy of `bytes` using the editor's canonical allocator.
pub(crate) fn alloc_nul_bytes(bytes: &[u8]) -> *mut u8 {
    // SAFETY: `bytes.as_ptr()` is valid for reading `bytes.len()` bytes; `reovim_xmemdupz`
    // allocates a fresh NUL-terminated copy.
    unsafe { allocation::reovim_xmemdupz(bytes.as_ptr().cast(), bytes.len()).cast() }
}

pub(crate) fn set_error(err: &mut Error, kind: i32, message: &[u8]) {
    assert_ne!(kind, -1);
    let n = message.len().min(1024 * 1024 - 1);
    err.message = alloc_nul_bytes(&message[..n]);
    err.kind = kind;
}
pub(crate) fn set_exception(err: &mut Error, message: &[u8]) {
    set_error(err, 0, message);
}
pub(crate) fn set_validation(err: &mut Error, message: &[u8]) {
    set_error(err, 1, message);
}
pub(crate) fn set_out_of_range(err: &mut Error, name: &CStr) {
    set_invalid_bytes(err, name.to_bytes(), Some(b"out of range"), 0, false);
}
pub(crate) fn set_invalid_bytes(
    err: &mut Error,
    name: &[u8],
    text: Option<&[u8]>,
    n: i64,
    quote: bool,
) {
    let out = format_invalid_error(name, text, n, quote);
    set_error(err, 1, &out);
}
pub(crate) fn set_invalid_num(err: &mut Error, name: &CStr, n: i64) {
    set_invalid_bytes(err, name.to_bytes(), None, n, false);
}
pub(crate) fn set_expected_bytes(err: &mut Error, name: &[u8], want: &[u8], actual: Option<&[u8]>) {
    let out = format_expected_error(name, want, actual);
    set_error(err, 1, &out);
}
pub(crate) fn set_required(err: &mut Error, name: &CStr) {
    let out = format_required_error(name.to_bytes());
    set_error(err, 1, &out);
}
pub(crate) fn set_conflict(err: &mut Error, name: &CStr, other: &CStr) {
    let out = format_conflict_error(name.to_bytes(), other.to_bytes());
    set_error(err, 1, &out);
}
pub(crate) fn invalid_cstr(err: &mut Error, key: &CStr, text: Option<&[u8]>, n: i64, quote: bool) {
    set_invalid_bytes(err, key.to_bytes(), text, n, quote);
}
pub(crate) fn expect_kind(err: &mut Error, name: &[u8], want: ApiObjectKind, actual_kind: i32) {
    let actual = ApiObjectKind::from_raw(actual_kind)
        .unwrap_or_else(|| std::process::abort())
        .type_name()
        .to_bytes();
    set_expected_bytes(err, name, want.type_name().to_bytes(), Some(actual));
}
pub(crate) fn expect_cstr_kind(
    err: &mut Error,
    name: &CStr,
    want: ApiObjectKind,
    actual_kind: i32,
) {
    expect_kind(err, name.to_bytes(), want, actual_kind);
}
pub(crate) fn expect_cstr_bytes(err: &mut Error, name: &CStr, want: &[u8], actual: Option<&[u8]>) {
    set_expected_bytes(err, name.to_bytes(), want, actual);
}
fn quoted_len(name: &[u8]) -> usize {
    name.len() + if name.contains(&b' ') { 0 } else { 2 }
}
fn append_quoted(out: &mut Vec<u8>, name: &[u8]) {
    let quote = !name.contains(&b' ');
    if quote {
        out.push(b'\'');
    }
    out.extend_from_slice(name);
    if quote {
        out.push(b'\'');
    }
}
fn format_invalid_error(name: &[u8], text: Option<&[u8]>, n: i64, quote: bool) -> Vec<u8> {
    let number = if text.is_none() {
        Some(n.to_string())
    } else {
        None
    };
    let value = match (text, &number) {
        (Some(t), _) => t,
        (None, Some(num)) => num.as_bytes(),
        (None, None) => unreachable!(),
    };
    let suffix = if text.is_none() || !value.is_empty() {
        2 + value.len() + if quote && text.is_some() { 2 } else { 0 }
    } else {
        0
    };
    let mut out = Vec::with_capacity(8 + quoted_len(name) + suffix);
    out.extend_from_slice(b"Invalid ");
    append_quoted(&mut out, name);
    if suffix != 0 {
        out.extend_from_slice(b": ");
        if quote && text.is_some() {
            out.push(b'\'');
        }
        out.extend_from_slice(value);
        if quote && text.is_some() {
            out.push(b'\'');
        }
    }
    out
}

fn format_expected_error(name: &[u8], want: &[u8], got: Option<&[u8]>) -> Vec<u8> {
    let mut out =
        Vec::with_capacity(8 + quoted_len(name) + 11 + want.len() + got.map_or(0, |g| 6 + g.len()));
    out.extend_from_slice(b"Invalid ");
    append_quoted(&mut out, name);
    out.extend_from_slice(b": expected ");
    out.extend_from_slice(want);
    if let Some(got) = got {
        out.extend_from_slice(b", got ");
        out.extend_from_slice(got);
    }
    out
}

fn format_required_error(name: &[u8]) -> Vec<u8> {
    let mut out = Vec::with_capacity(10 + quoted_len(name));
    out.extend_from_slice(b"Required: ");
    append_quoted(&mut out, name);
    out
}

fn format_conflict_error(name: &[u8], other: &[u8]) -> Vec<u8> {
    let mut out = Vec::with_capacity(11 + name.len() + 19 + quoted_len(other));
    out.extend_from_slice(b"Conflict: '");
    out.extend_from_slice(name);
    out.extend_from_slice(b"' not allowed with ");
    append_quoted(&mut out, other);
    out
}

fn format_exception_error(name: &[u8], line: i32, value: &[u8]) -> Vec<u8> {
    let mut out = Vec::new();
    if !name.is_empty() {
        out.extend_from_slice(name);
        if line != 0 {
            out.extend_from_slice(b", line ");
            out.extend_from_slice(line.to_string().as_bytes());
        }
        out.extend_from_slice(b": ");
    }
    out.extend_from_slice(value);
    out
}

pub(crate) unsafe fn invalid(
    err: &mut Error,
    name: *const u8,
    text: *const u8,
    n: i64,
    quote: bool,
) {
    // SAFETY: Caller passes NUL-terminated `name` and optional NUL-terminated `text`.
    let (name_bytes, text_bytes) = unsafe { (bytes(name), (!text.is_null()).then(|| bytes(text))) };
    set_invalid_bytes(err, name_bytes, text_bytes, n, quote);
}
pub(crate) unsafe fn expected(
    err: &mut Error,
    name: *const u8,
    want: *const u8,
    actual: *const u8,
) {
    // SAFETY: Caller passes NUL-terminated `name`/`want` and optional NUL-terminated `actual`.
    let (name_bytes, want_bytes, actual_bytes) = unsafe {
        (
            bytes(name),
            bytes(want),
            (!actual.is_null()).then(|| bytes(actual)),
        )
    };
    set_expected_bytes(err, name_bytes, want_bytes, actual_bytes);
}
/// Strongly-typed Neovim API `ObjectType` discriminant.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum ApiObjectKind {
    Nil,
    Boolean,
    Integer,
    Float,
    String,
    Array,
    Dict,
    LuaRef,
    Buffer,
    Window,
    Tabpage,
    ScriptRef,
}

impl ApiObjectKind {
    #[inline]
    pub(crate) const fn from_raw(kind: i32) -> Option<Self> {
        match kind {
            0 => Some(Self::Nil),
            1 => Some(Self::Boolean),
            2 => Some(Self::Integer),
            3 => Some(Self::Float),
            4 => Some(Self::String),
            5 => Some(Self::Array),
            6 => Some(Self::Dict),
            7 => Some(Self::LuaRef),
            8 => Some(Self::Buffer),
            9 => Some(Self::Window),
            10 => Some(Self::Tabpage),
            crate::script::api_object::SCRIPT_REF => Some(Self::ScriptRef),
            _ => None,
        }
    }

    #[inline]
    pub(crate) const fn type_name(self) -> &'static CStr {
        match self {
            Self::Nil => c"nil",
            Self::Boolean => c"Boolean",
            Self::Integer => c"Integer",
            Self::Float => c"Float",
            Self::String => c"String",
            Self::Array => c"Array",
            Self::Dict => c"Dict",
            Self::LuaRef | Self::ScriptRef => c"Function",
            Self::Buffer => c"Buffer",
            Self::Window => c"Window",
            Self::Tabpage => c"Tabpage",
        }
    }
}

/// Strongly-typed Neovim API handle domain.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum HandleKind {
    Buffer,
    Window,
    Tabpage,
}

impl HandleKind {
    #[inline]
    const fn error_label(self) -> &'static CStr {
        match self {
            Self::Buffer => c"buffer id",
            Self::Window => c"window id",
            Self::Tabpage => c"tabpage id",
        }
    }
}

/// Safe Rust representation of an [`Object`] (`ApiObject`) decoded from its C tagged union.
#[derive(Clone, Copy)]
enum ApiValue {
    Nil,
    Boolean(bool),
    Integer(i64),
    Float(f64),
    String(String),
    Array(Array),
    Dict(Dict),
    LuaRef(i32),
    ScriptRef(Option<(crate::script::ScriptEngine, i32)>),
    Handle(ApiObjectKind, i64),
}

impl ApiValue {
    /// Decodes a tagged C union [`Object`] into its active Rust variant.
    ///
    /// # Safety
    /// `o.kind` must match the active initialized variant of `o.data`.
    #[inline]
    unsafe fn decode(o: Object) -> Option<Self> {
        let kind = ApiObjectKind::from_raw(o.kind)?;
        // SAFETY: `ApiObjectKind::from_raw` verified `o.kind` matches the active `o.data` field.
        unsafe {
            Some(match kind {
                ApiObjectKind::Nil => Self::Nil,
                ApiObjectKind::Boolean => Self::Boolean(o.data.boolean),
                ApiObjectKind::Integer => Self::Integer(o.data.integer),
                ApiObjectKind::Float => Self::Float(o.data.floating),
                ApiObjectKind::String => Self::String(o.data.string),
                ApiObjectKind::Array => Self::Array(o.data.array),
                ApiObjectKind::Dict => Self::Dict(o.data.dict),
                ApiObjectKind::LuaRef => Self::LuaRef(o.data.lua_ref),
                ApiObjectKind::ScriptRef => {
                    Self::ScriptRef(crate::script::api_object::script_ref_parts(&o))
                }
                ApiObjectKind::Buffer | ApiObjectKind::Window | ApiObjectKind::Tabpage => {
                    Self::Handle(kind, o.data.integer)
                }
            })
        }
    }
}

#[inline]
fn decode_bool_value(decoded: Option<ApiValue>, nil_value: bool) -> Option<bool> {
    match decoded {
        Some(ApiValue::Boolean(b)) => Some(b),
        Some(ApiValue::Integer(n)) => Some(n != 0),
        Some(ApiValue::Nil) => Some(nil_value),
        _ => None,
    }
}

pub(crate) fn typename(kind: i32) -> *const u8 {
    ApiObjectKind::from_raw(kind)
        .unwrap_or_else(|| std::process::abort())
        .type_name()
        .as_ptr()
        .cast()
}
fn format_item_label(name: &[u8]) -> Vec<u8> {
    let mut label = Vec::with_capacity(name.len() + 7);
    label.push(b'\'');
    label.extend_from_slice(name);
    label.extend_from_slice(b"' item");
    label
}

fn format_newline_error(name: &[u8]) -> Vec<u8> {
    let mut out = Vec::with_capacity(1 + name.len() + b"' item contains newlines".len());
    out.push(b'\'');
    out.extend_from_slice(name);
    out.extend_from_slice(b"' item contains newlines");
    out
}

fn check_string_item_kind(kind: i32, name: &[u8]) -> Result<(), Vec<u8>> {
    if ApiObjectKind::from_raw(kind) != Some(ApiObjectKind::String) {
        let label = format_item_label(name);
        let actual = ApiObjectKind::from_raw(kind)
            .unwrap_or_else(|| std::process::abort())
            .type_name()
            .to_bytes();
        return Err(format_expected_error(
            &label,
            ApiObjectKind::String.type_name().to_bytes(),
            Some(actual),
        ));
    }
    Ok(())
}

fn check_string_item_bytes(bytes: &[u8], name: &[u8], no_newline: bool) -> Result<(), Vec<u8>> {
    if no_newline && bytes.contains(&b'\n') {
        return Err(format_newline_error(name));
    }
    Ok(())
}

fn format_key_error(key: &[u8], lua_only: bool) -> Vec<u8> {
    let suffix: &[u8] = if lua_only {
        b"' is only allowed from Lua"
    } else {
        b"'"
    };
    let mut out = Vec::with_capacity(14 + key.len() + suffix.len());
    out.extend_from_slice(b"Invalid key: '");
    out.extend_from_slice(key);
    out.extend_from_slice(suffix);
    out
}

fn format_key_not_found(key: &[u8]) -> Vec<u8> {
    let mut out = Vec::with_capacity(15 + key.len());
    out.extend_from_slice(b"Key not found: ");
    out.extend_from_slice(key);
    out
}

fn format_vvar_type_error(key: &[u8]) -> Vec<u8> {
    let mut out = Vec::with_capacity(10 + key.len() + 25);
    out.extend_from_slice(b"Setting v:");
    out.extend_from_slice(key);
    out.extend_from_slice(b" to value with wrong type");
    out
}

fn check_dict_item_writable(flags: u8, del: bool, key: &[u8]) -> Result<(), Vec<u8>> {
    let prefix: Option<&[u8]> = if flags & 1 != 0 {
        Some(b"Key is read-only: ")
    } else if flags & 8 != 0 {
        Some(b"Key is locked: ")
    } else if del && flags & 4 != 0 {
        Some(b"Key is fixed: ")
    } else {
        None
    };
    if let Some(prefix) = prefix {
        let mut out = Vec::with_capacity(prefix.len() + key.len());
        out.extend_from_slice(prefix);
        out.extend_from_slice(key);
        return Err(out);
    }
    Ok(())
}

fn check_new_dict_key_writable(
    dict_locked: bool,
    key_len: usize,
) -> Result<(), (i32, &'static [u8])> {
    if dict_locked {
        return Err((0, b"Dict is locked"));
    }
    if key_len == 0 {
        return Err((1, b"Key name is empty"));
    }
    if key_len > i32::MAX as usize {
        return Err((1, b"Key name is too long"));
    }
    Ok(())
}

fn validate_mark_coords(
    line: i64,
    col: i64,
    max_col: i64,
    buf_lines: i64,
) -> Result<(bool, i32, i32), &'static CStr> {
    let deleting = line == 0;
    if deleting {
        return Ok((true, 0, 0));
    }
    if col > max_col {
        return Err(c"column");
    }
    if line < 1 || line > buf_lines {
        return Err(c"line");
    }
    assert!((i32::MIN as i64..=i32::MAX as i64).contains(&line));
    Ok((false, line as i32, col as i32))
}

fn format_mark_error(deleting: bool, mark_char: u8) -> Vec<u8> {
    let prefix: &[u8] = if deleting {
        b"Failed to delete named mark: "
    } else {
        b"Failed to set named mark: "
    };
    let mut out = Vec::with_capacity(prefix.len() + 1);
    out.extend_from_slice(prefix);
    out.push(mark_char);
    out
}

pub(crate) fn check_strings(arr: Array, name: &[u8], no_newline: bool, err: &mut Error) -> bool {
    let items = if arr.size == 0 || arr.items.is_null() {
        &[]
    } else {
        // SAFETY: `arr.items` has `arr.size` initialized `Object`s.
        unsafe { core::slice::from_raw_parts(arr.items, arr.size) }
    };
    for &item in items {
        if let Err(out) = check_string_item_kind(item.kind, name) {
            set_error(err, 1, &out);
            return false;
        }
        // SAFETY: `check_string_item_kind` verified `item.kind == ApiObjectKind::String`.
        let Some(ApiValue::String(s)) = (unsafe { ApiValue::decode(item) }) else {
            unreachable!();
        };
        let s_bytes = if s.size == 0 || s.data.is_null() {
            &[]
        } else {
            // SAFETY: `s.data` is valid for `s.size` bytes when `s.size > 0`.
            unsafe { core::slice::from_raw_parts(s.data, s.size) }
        };
        if let Err(out) = check_string_item_bytes(s_bytes, name, no_newline) {
            set_error(err, 1, &out);
            return false;
        }
    }
    true
}
/// # Safety
/// Retains Neovim's `arena_array` C entry point contract (`arena` is null or a valid writable `Arena`).
pub unsafe extern "C" fn arena_array(arena: *mut Arena, n: usize) -> Array {
    // SAFETY: Caller supplies null or a valid writable `Arena`.
    unsafe {
        let items = allocation::reovim_arena_alloc(arena, n * mem::size_of::<Object>(), true)
            .cast::<Object>();
        if n > 0 && !items.is_null() {
            ptr::write_bytes(items, 0, n);
        }
        Array {
            size: 0,
            capacity: n,
            items,
        }
    }
}
/// The C ABI form of an optional arena borrow: null selects the editor heap.
pub(crate) fn arena_ptr(arena: Option<&mut Arena>) -> *mut Arena {
    arena.map_or(ptr::null_mut(), ptr::from_mut)
}
/// Allocates an `Array` in `arena` (the editor heap when `None`) holding a copy of `items`.
pub(crate) fn arena_array_of(arena: Option<&mut Arena>, items: &[Object]) -> Array {
    let arena = arena_ptr(arena);
    // SAFETY: `arena` is null or an exclusively borrowed live `Arena`; the allocation is aligned
    // and holds `items.len()` `Object`s, and `items` cannot overlap fresh arena memory.
    let dst = unsafe {
        let dst =
            allocation::reovim_arena_alloc(arena, mem::size_of_val(items), true).cast::<Object>();
        if !items.is_empty() && !dst.is_null() {
            ptr::copy_nonoverlapping(items.as_ptr(), dst, items.len());
        }
        dst
    };
    Array {
        size: items.len(),
        capacity: items.len(),
        items: dst,
    }
}
/// Runs `f` with a fresh arena, then frees everything allocated in it: objects built in the
/// arena must be consumed (e.g. sent as a UI event) before `f` returns.
pub(crate) fn with_scratch_arena(f: impl FnOnce(&mut Arena)) {
    let mut arena = Arena {
        block: ptr::null_mut(),
        position: 0,
        size: 0,
    };
    f(&mut arena);
    // SAFETY: `arena` only holds blocks from the arena allocator and is finished exactly once.
    unsafe { allocation::reovim_arena_mem_free(allocation::reovim_arena_finish(&mut arena)) };
}
/// A dictionary pair whose key borrows `key`'s bytes: the key must outlive the `Dict` holding it
/// (a literal or an editor-owned name), and the `Dict` must not be freed with `api_free_dict`.
pub(crate) const fn pair(key: &CStr, value: Object) -> Pair {
    Pair {
        key: String {
            data: key.as_ptr().cast_mut().cast(),
            size: key.count_bytes(),
        },
        value,
    }
}
/// Allocates a `Dict` in `arena` (the editor heap when `None`) with room for `capacity` pairs,
/// holding a copy of `pairs`.
pub(crate) fn arena_dict_of(arena: Option<&mut Arena>, capacity: usize, pairs: &[Pair]) -> Dict {
    assert!(pairs.len() <= capacity);
    let arena = arena_ptr(arena);
    // SAFETY: `arena` is null or an exclusively borrowed live `Arena`; `arena_dict` returns room
    // for `capacity >= pairs.len()` non-null pairs, and `pairs` cannot overlap fresh arena memory.
    let mut dict = unsafe {
        let dict = arena_dict(arena, capacity);
        if !pairs.is_empty() {
            assert!(!dict.items.is_null());
            ptr::copy_nonoverlapping(pairs.as_ptr(), dict.items, pairs.len());
        }
        dict
    };
    dict.size = pairs.len();
    dict
}
/// Copies `bytes` into `arena` (the editor heap when `None`) as a NUL-terminated `String`.
pub(crate) fn arena_bytes(arena: Option<&mut Arena>, bytes: &[u8]) -> String {
    let borrowed = String {
        data: bytes.as_ptr().cast_mut(),
        size: bytes.len(),
    };
    // SAFETY: `arena` is null or an exclusively borrowed live `Arena`, and `borrowed` points to
    // `bytes.len()` readable bytes for the duration of the copy.
    unsafe { arena_string(arena_ptr(arena), borrowed) }
}
/// # Safety
/// Retains Neovim's `arena_dict` C entry point contract (`arena` is null or a valid writable `Arena`).
pub unsafe extern "C" fn arena_dict(arena: *mut Arena, n: usize) -> Dict {
    // SAFETY: Caller supplies null or a valid writable `Arena`.
    unsafe {
        let items =
            allocation::reovim_arena_alloc(arena, n * mem::size_of::<Pair>(), true).cast::<Pair>();
        if n > 0 && !items.is_null() {
            ptr::write_bytes(items, 0, n);
        }
        Dict {
            size: 0,
            capacity: n,
            items,
        }
    }
}
/// # Safety
/// Retains Neovim's `arena_string` C entry point contract (`arena` is null or valid writable `Arena`, `s` is a valid `ApiString`).
pub unsafe extern "C" fn arena_string(arena: *mut Arena, s: String) -> String {
    // SAFETY: Caller supplies null or valid writable `Arena` and valid `ApiString`.
    unsafe {
        if s.size == 0 {
            String {
                data: if arena.is_null() {
                    allocation::reovim_xstrdup(c"".as_ptr().cast())
                } else {
                    c"".as_ptr().cast_mut().cast()
                },
                size: 0,
            }
        } else {
            String {
                data: allocation::reovim_arena_memdupz(arena, s.data.cast(), s.size).cast(),
                size: s.size,
            }
        }
    }
}
/// # Safety
/// Retains Neovim's `copy_string` C entry point contract (`s` is a valid `ApiString`, `arena` is null or valid writable `Arena`).
pub unsafe extern "C" fn copy_string(s: String, arena: *mut Arena) -> String {
    // SAFETY: Caller supplies valid `ApiString` and null or valid writable `Arena`.
    unsafe {
        if s.data.is_null() {
            empty_string()
        } else {
            String {
                data: allocation::reovim_arena_memdupz(arena, s.data.cast(), s.size).cast(),
                size: s.size,
            }
        }
    }
}
fn cbuf_slice(bytes: &[u8]) -> String {
    String {
        data: alloc_nul_bytes(bytes),
        size: bytes.len(),
    }
}
/// # Safety
/// Retains Neovim's `cstr_to_string` C entry point contract (`p` is null or a valid NUL-terminated string pointer).
pub unsafe extern "C" fn cstr(p: *const u8) -> String {
    if p.is_null() {
        empty_string()
    } else {
        // SAFETY: Caller passes a valid NUL-terminated string pointer.
        cbuf_slice(unsafe { bytes(p) })
    }
}
pub(crate) unsafe fn string_cstr(s: String) -> *mut u8 {
    // SAFETY: Caller supplies a valid `ApiString` (`s.data` readable for `s.size` bytes).
    unsafe { allocation::reovim_xstrndup(s.data, s.size) }
}
pub unsafe fn borrowed_n(p: *mut u8, n: usize) -> String {
    if n == 0 || p.is_null() {
        return empty_string();
    }
    // SAFETY: Caller guarantees `p` is valid for reading `n` bytes.
    let size = truncate_at_nul(unsafe { core::slice::from_raw_parts(p, n) }).len();
    String { data: p, size }
}
fn take_builder(arena: Option<&mut Arena>, b: &mut Builder) -> Array {
    // SAFETY: `b.array.items` holds `b.array.size` initialized `Object`s.
    unsafe {
        let src = if b.array.size == 0 || b.array.items.is_null() {
            &[]
        } else {
            core::slice::from_raw_parts(b.array.items, b.array.size)
        };
        let result = arena_array_of(arena, src);
        if b.array.items != ptr::addr_of_mut!(b.initial).cast() {
            allocation::reovim_xfree(b.array.items.cast());
        }
        result
    }
}
fn split_line_spans(bytes: &[u8], crlf: bool, mut push_span: impl FnMut((usize, usize))) {
    let mut i = 0;
    while i < bytes.len() {
        let start = i;
        let rel = if crlf {
            bytes[i..].iter().position(|&b| matches!(b, b'\n' | b'\r'))
        } else {
            bytes[i..].iter().position(|&b| b == b'\n')
        };
        i = match rel {
            Some(off) => i + off,
            None => bytes.len(),
        };
        push_span((start, i - start));
        if i < bytes.len() {
            if crlf && bytes[i] == b'\r' && bytes.get(i + 1) == Some(&b'\n') {
                i += 1;
            }
            i += 1;
            if i == bytes.len() {
                push_span((i, 0));
            }
        }
    }
}

fn normalize_line_index(line_count: i64, mut index: i64, end: bool) -> (i64, bool) {
    assert!(line_count > 0);
    let max = line_count + i64::from(end) - 1;
    let mut oob = false;
    if index < 0 {
        index = max + index + 1;
    }
    if index > max {
        oob = true;
        index = max;
    } else if index < 0 {
        oob = true;
        index = 0;
    }
    (index + 1, oob)
}

fn normalize_col_range(line_len: i64, mut start: i64, mut end: i64) -> Option<(usize, usize)> {
    if start < 0 {
        start = line_len + start + 1;
    }
    if end < 0 {
        end = line_len + end + 1;
    }
    start = start.clamp(0, line_len);
    end = end.clamp(0, line_len);
    if start > end {
        return None;
    }
    Some((start as usize, (end - start) as usize))
}

/// Inline-first collector for byte `(start, len)` line spans, spilling to `Vec` above 16 lines.
struct LineSpans {
    inline: [(usize, usize); 16],
    len: usize,
    heap: Option<Vec<(usize, usize)>>,
}

impl LineSpans {
    fn collect(input: &[u8], crlf: bool) -> Self {
        let mut spans = Self {
            inline: [(0, 0); 16],
            len: 0,
            heap: None,
        };
        split_line_spans(input, crlf, |span| spans.push(span));
        spans
    }

    fn push(&mut self, span: (usize, usize)) {
        if let Some(vec) = &mut self.heap {
            vec.push(span);
        } else if self.len < self.inline.len() {
            self.inline[self.len] = span;
            self.len += 1;
        } else {
            let mut vec = Vec::with_capacity(self.inline.len() * 2);
            vec.extend_from_slice(&self.inline);
            vec.push(span);
            self.heap = Some(vec);
        }
    }

    fn as_slice(&self) -> &[(usize, usize)] {
        match &self.heap {
            Some(vec) => vec.as_slice(),
            None => &self.inline[..self.len],
        }
    }
}

/// Replaces embedded NUL bytes with `\n` in-place when converting raw buffer bytes to API lines.
fn replace_nul_with_newline(bytes: &mut [u8]) {
    for b in bytes {
        if *b == 0 {
            *b = b'\n';
        }
    }
}

/// # Safety
/// Retains Neovim's `string_to_array` C entry point contract (`s` is valid for `s.size` bytes, `arena` is null or valid writable `Arena`).
pub unsafe extern "C" fn lines(s: String, crlf: bool, arena: *mut Arena) -> Array {
    // SAFETY: `s.data` is valid for `s.size` bytes when non-empty, and `arena` is null or an
    // exclusively owned live `Arena`.
    let (input, arena) = unsafe {
        let input = if s.size == 0 || s.data.is_null() {
            &[][..]
        } else {
            core::slice::from_raw_parts(s.data, s.size)
        };
        (input, arena.as_mut())
    };
    lines_of(input, crlf, arena)
}
/// Splits `input` into lines (embedded NULs become `'\n'`) as an `Array` of strings in `arena`
/// (the editor heap when `None`).
pub(crate) fn lines_of(input: &[u8], crlf: bool, mut arena: Option<&mut Arena>) -> Array {
    let collected = LineSpans::collect(input, crlf);
    let items: Vec<Object> = collected
        .as_slice()
        .iter()
        .map(|&(start, n)| {
            if start == input.len() {
                return string(empty_string());
            }
            let line = &input[start..start + n];
            if line.contains(&0) {
                let mut owned = line.to_vec();
                replace_nul_with_newline(&mut owned);
                string(arena_bytes(arena.as_deref_mut(), &owned))
            } else {
                string(arena_bytes(arena.as_deref_mut(), line))
            }
        })
        .collect();
    arena_array_of(arena, &items)
}
pub(crate) fn normalize(buf: BufferRef, index: i64, end: bool, oob: &mut bool) -> i64 {
    // SAFETY: `buf` is a live `buf_T` pointer.
    let count = unsafe { buf.line_count() } as i64;
    let (lnum, is_oob) = normalize_line_index(count, index, end);
    if is_oob {
        *oob = true;
    }
    lnum
}
pub(crate) fn text(buf: BufferRef, lnum: i64, start: i64, end: i64, err: &mut Error) -> String {
    if lnum >= helpers_hf::max_line() {
        set_error(err, 1, b"Invalid 'line index': out of range");
        return empty_string();
    }
    // SAFETY: `buf` is a live `buf_T` pointer and memline returns valid line data.
    unsafe {
        let p = crate::storage::memline::reovim_ml_get_buf(buf.as_ptr(), lnum as i32);
        let n = crate::storage::memline::reovim_ml_get_length(buf.as_ptr(), lnum as i32) as i64;
        let Some((offset, size)) = normalize_col_range(n, start, end) else {
            set_error(err, 1, b"start_col must be less than or equal to end_col");
            return empty_string();
        };
        String {
            data: p.add(offset),
            size,
        }
    }
}
/// # Safety
/// Retains Neovim's `api_free_object` C entry point contract (`o` and its nested heap allocations are caller-owned).
pub unsafe extern "C" fn free_object(o: Object) {
    // SAFETY: Caller transfers ownership of `o` and its nested heap allocations.
    unsafe {
        match ApiValue::decode(o) {
            Some(ApiValue::String(s)) => allocation::reovim_xfree(s.data.cast()),
            Some(ApiValue::Array(a)) => free_array(a),
            Some(ApiValue::Dict(d)) => free_dict(d),
            Some(ApiValue::LuaRef(r)) => crate::upcalls::reovim_lua_free_ref(r),
            Some(ApiValue::ScriptRef(Some((engine, id)))) => crate::script::free_ref(engine, id),
            Some(
                ApiValue::Nil
                | ApiValue::Boolean(_)
                | ApiValue::Integer(_)
                | ApiValue::Float(_)
                | ApiValue::Handle(_, _)
                | ApiValue::ScriptRef(None),
            ) => {}
            None => std::process::abort(),
        }
    }
}
/// # Safety
/// Retains Neovim's `api_free_array` C entry point contract (`a.items` owns `a.size` initialized `Object`s).
pub unsafe extern "C" fn free_array(a: Array) {
    // SAFETY: `a.items` owns `a.size` initialized `Object`s allocated on the canonical heap.
    unsafe {
        if a.size > 0 {
            for &item in core::slice::from_raw_parts(a.items, a.size) {
                free_object(item);
            }
        }
        allocation::reovim_xfree(a.items.cast());
    }
}
/// # Safety
/// Retains Neovim's `api_free_dict` C entry point contract (`d.items` owns `d.size` initialized `Pair`s).
pub unsafe extern "C" fn free_dict(d: Dict) {
    // SAFETY: `d.items` owns `d.size` initialized `Pair`s allocated on the canonical heap.
    unsafe {
        if d.size > 0 {
            for &pair in core::slice::from_raw_parts(d.items, d.size) {
                allocation::reovim_xfree(pair.key.data.cast());
                free_object(pair.value);
            }
        }
        allocation::reovim_xfree(d.items.cast());
    }
}
pub(crate) fn clear_error_ref(e: &mut Error) {
    if e.kind != -1 {
        // SAFETY: `e.message` is heap-allocated or null when `e.kind != -1`.
        unsafe { allocation::reovim_xfree(e.message.cast()) };
        e.message = ptr::null_mut();
        e.kind = -1;
    }
}
/// # Safety
/// Retains Neovim's `api_clear_error` C entry point contract (`e` is a valid writable `Error` pointer).
pub unsafe extern "C" fn clear_error(e: *mut Error) {
    // SAFETY: Caller supplies a valid writable `Error` pointer.
    clear_error_ref(unsafe { &mut *e });
}
/// # Safety
/// Retains Neovim's `copy_object` C entry point contract (`o` is a live `ApiObject` and `arena` is null or valid writable).
pub unsafe extern "C" fn copy_object(o: Object, arena: *mut Arena) -> Object {
    // SAFETY: `o` is a live `ApiObject` and `arena` is valid or null (heap allocation).
    unsafe {
        match ApiValue::decode(o) {
            Some(ApiValue::String(s)) => string(copy_string(s, arena)),
            Some(ApiValue::Array(a)) => Object {
                kind: 5,
                data: ApiData {
                    array: copy_array(a, arena),
                },
            },
            Some(ApiValue::Dict(d)) => dictionary(copy_dict(d, arena)),
            Some(ApiValue::LuaRef(r)) => Object {
                kind: 7,
                data: ApiData {
                    lua_ref: crate::upcalls::reovim_lua_copy_ref(r),
                },
            },
            Some(ApiValue::ScriptRef(Some((engine, id)))) => {
                crate::script::api_object::script_ref_object(
                    engine,
                    crate::script::copy_ref(engine, id),
                )
            }
            Some(
                ApiValue::Nil
                | ApiValue::Boolean(_)
                | ApiValue::Integer(_)
                | ApiValue::Float(_)
                | ApiValue::Handle(_, _)
                | ApiValue::ScriptRef(None),
            ) => o,
            None => std::process::abort(),
        }
    }
}
/// # Safety
/// Retains Neovim's `copy_array` C entry point contract (`a.items` has `a.size` initialized `Object`s and `arena` is null or valid writable).
pub unsafe extern "C" fn copy_array(a: Array, arena: *mut Arena) -> Array {
    // SAFETY: `a.items` has `a.size` initialized `Object`s; `arena_array` zero-initializes `a.size` slots.
    unsafe {
        let mut result = arena_array(arena, a.size);
        if a.size > 0 {
            let src = core::slice::from_raw_parts(a.items, a.size);
            let dst = core::slice::from_raw_parts_mut(result.items, a.size);
            for (slot, &item) in dst.iter_mut().zip(src.iter()) {
                *slot = copy_object(item, arena);
            }
            result.size = a.size;
        }
        result
    }
}
/// # Safety
/// Retains Neovim's `copy_dict` C entry point contract (`d.items` has `d.size` initialized `Pair`s and `arena` is null or valid writable).
pub unsafe extern "C" fn copy_dict(d: Dict, arena: *mut Arena) -> Dict {
    // SAFETY: `d.items` has `d.size` initialized `Pair`s; `arena_dict` zero-initializes `d.size` slots.
    unsafe {
        let mut result = arena_dict(arena, d.size);
        if d.size > 0 {
            let src = core::slice::from_raw_parts(d.items, d.size);
            let dst = core::slice::from_raw_parts_mut(result.items, d.size);
            for (slot, &pair) in dst.iter_mut().zip(src.iter()) {
                let key = copy_string(pair.key, arena);
                *slot = Pair {
                    key: borrowed(key.data),
                    value: copy_object(pair.value, arena),
                };
            }
            result.size = d.size;
        }
        result
    }
}
/// # Safety
/// `o` is a live `ApiObject` whose Lua/script refs are caller-owned.
pub unsafe extern "C" fn luarefs_object(o: Object) {
    // SAFETY: `o` is a live `ApiObject` whose Lua/script refs are caller-owned.
    unsafe {
        match ApiValue::decode(o) {
            Some(ApiValue::LuaRef(r)) => crate::upcalls::reovim_lua_free_ref(r),
            Some(ApiValue::ScriptRef(Some((engine, id)))) => crate::script::free_ref(engine, id),
            Some(ApiValue::Array(a)) => luarefs_array(a),
            Some(ApiValue::Dict(d)) => luarefs_dict(d),
            _ => {}
        }
    }
}
unsafe fn luarefs_array(a: Array) {
    // SAFETY: `a.items` has `a.size` initialized `Object`s.
    unsafe {
        if a.size > 0 {
            for &item in core::slice::from_raw_parts(a.items, a.size) {
                luarefs_object(item);
            }
        }
    }
}
/// # Safety
/// `d.items` has `d.size` initialized `Pair`s whose Lua/script refs are caller-owned.
pub unsafe extern "C" fn luarefs_dict(d: Dict) {
    // SAFETY: `d.items` has `d.size` initialized `Pair`s.
    unsafe {
        if d.size > 0 {
            for &pair in core::slice::from_raw_parts(d.items, d.size) {
                luarefs_object(pair.value);
            }
        }
    }
}
pub(crate) fn bool_object(o: Object, what: &[u8], nil_value: bool, err: &mut Error) -> bool {
    // SAFETY: `o` is a valid initialized `Object` whose `kind` matches its `data` union.
    let decoded = unsafe { ApiValue::decode(o) };
    if let Some(value) = decode_bool_value(decoded, nil_value) {
        value
    } else {
        set_expected_bytes(err, what, b"boolean", None);
        false
    }
}
pub(crate) fn hl_id(o: Object, what: &[u8], err: &mut Error) -> i32 {
    // SAFETY: `o` is a valid initialized `Object` whose `kind` matches its `data` union.
    match unsafe { ApiValue::decode(o) } {
        Some(ApiValue::String(s)) => {
            if s.size == 0 {
                0
            } else {
                // SAFETY: `s.data` is valid for `s.size` bytes.
                unsafe { crate::highlight_group::reovim_syn_check_group(s.data, s.size) }
            }
        }
        Some(ApiValue::Integer(n)) => {
            let id = n as i32;
            // SAFETY: Highlight group count query runs on the main thread.
            let max_groups =
                unsafe { crate::highlight_group::boundary::reovim_group_highlight_num_groups() };
            if id >= 1 && id <= max_groups { id } else { 0 }
        }
        _ => {
            set_invalid_bytes(err, b"hl_group", Some(what), 0, true);
            0
        }
    }
}
fn key_error(err: &mut Error, key: &[u8], lua_only: bool) {
    let out = format_key_error(key, lua_only);
    set_error(err, 1, &out);
}

/// Validated Rust value ready to be written into a keydict field slot.
#[derive(Clone, Copy)]
enum KeyFieldValue {
    Object(Object),
    Integer(i64),
    Float(f64),
    Boolean(bool),
    String(String),
    Array(Array),
    Dict(Dict),
    Handle(i32),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum KeyFieldError {
    ExpectedKind(ApiObjectKind),
    ExpectedBoolean,
    LuaOnly,
}

/// Pure Safe Rust validation and coercion for non-highlight keydict fields.
fn resolve_key_field_pure(
    target_kind: ApiObjectKind,
    raw_value: Object,
    decoded: Option<ApiValue>,
) -> Result<KeyFieldValue, KeyFieldError> {
    match target_kind {
        ApiObjectKind::Nil => Ok(KeyFieldValue::Object(raw_value)),
        ApiObjectKind::Integer => match decoded {
            Some(ApiValue::Integer(n)) => Ok(KeyFieldValue::Integer(n)),
            _ => Err(KeyFieldError::ExpectedKind(ApiObjectKind::Integer)),
        },
        ApiObjectKind::Float => match decoded {
            Some(ApiValue::Integer(n)) => Ok(KeyFieldValue::Float(n as f64)),
            Some(ApiValue::Float(f)) => Ok(KeyFieldValue::Float(f)),
            _ => Err(KeyFieldError::ExpectedKind(ApiObjectKind::Float)),
        },
        ApiObjectKind::Boolean => decode_bool_value(decoded, false)
            .map(KeyFieldValue::Boolean)
            .ok_or(KeyFieldError::ExpectedBoolean),
        ApiObjectKind::String => match decoded {
            Some(ApiValue::String(s)) => Ok(KeyFieldValue::String(s)),
            _ => Err(KeyFieldError::ExpectedKind(ApiObjectKind::String)),
        },
        ApiObjectKind::Array => match decoded {
            Some(ApiValue::Array(a)) => Ok(KeyFieldValue::Array(a)),
            _ => Err(KeyFieldError::ExpectedKind(ApiObjectKind::Array)),
        },
        ApiObjectKind::Dict => match decoded {
            Some(ApiValue::Array(a)) if a.size == 0 => Ok(KeyFieldValue::Dict(empty_dict())),
            Some(ApiValue::Dict(d)) => Ok(KeyFieldValue::Dict(d)),
            _ => Err(KeyFieldError::ExpectedKind(ApiObjectKind::Dict)),
        },
        expected_kind
        @ (ApiObjectKind::Buffer | ApiObjectKind::Window | ApiObjectKind::Tabpage) => match decoded
        {
            Some(ApiValue::Integer(n)) => Ok(KeyFieldValue::Handle(n as i32)),
            Some(ApiValue::Handle(hk, n)) if hk == expected_kind => {
                Ok(KeyFieldValue::Handle(n as i32))
            }
            _ => Err(KeyFieldError::ExpectedKind(expected_kind)),
        },
        ApiObjectKind::LuaRef => Err(KeyFieldError::LuaOnly),
        ApiObjectKind::ScriptRef => std::process::abort(),
    }
}

fn resolve_key_field(
    raw_field_kind: i32,
    highlight: bool,
    field_name: &[u8],
    key_bytes: &[u8],
    raw_value: Object,
    decoded: Option<ApiValue>,
    err: &mut Error,
) -> Option<KeyFieldValue> {
    let Some(target_kind) = ApiObjectKind::from_raw(raw_field_kind) else {
        std::process::abort();
    };
    if target_kind == ApiObjectKind::Integer && highlight {
        let id = if matches!(decoded, Some(ApiValue::Nil)) {
            0
        } else {
            hl_id(raw_value, key_bytes, err)
        };
        if err.kind != -1 {
            return None;
        }
        return Some(KeyFieldValue::Integer(id as i64));
    }
    match resolve_key_field_pure(target_kind, raw_value, decoded) {
        Ok(value) => Some(value),
        Err(KeyFieldError::ExpectedKind(want)) => {
            expect_kind(err, field_name, want, raw_value.kind);
            None
        }
        Err(KeyFieldError::ExpectedBoolean) => {
            set_expected_bytes(err, field_name, b"boolean", None);
            None
        }
        Err(KeyFieldError::LuaOnly) => {
            key_error(err, key_bytes, true);
            None
        }
    }
}

/// Borrows a NUL-sentinel-terminated [`Key`] descriptor table as a slice.
///
/// # Safety
/// `table` must be null or point to a valid array of [`Key`] entries terminated by an entry
/// whose `name` pointer is null.
unsafe fn key_table_slice<'a>(table: *const Key) -> &'a [Key] {
    if table.is_null() {
        return &[];
    }
    // SAFETY: Caller guarantees `table` is terminated by an entry with `name.is_null()`.
    unsafe {
        let mut len = 0;
        while !(*table.add(len)).name.is_null() {
            len += 1;
        }
        core::slice::from_raw_parts(table, len)
    }
}

pub(crate) unsafe fn dict_to_key(ret: *mut c_void, hash: Hash, d: Dict, err: &mut Error) -> bool {
    // SAFETY: `ret` points to a keydict struct matching `hash`'s `Key` descriptors, and `d` has `d.size` initialized pairs.
    unsafe {
        let pairs = if d.size == 0 || d.items.is_null() {
            &[]
        } else {
            core::slice::from_raw_parts(d.items, d.size)
        };
        for pair in pairs {
            let key = pair.key;
            let key_bytes = truncate_at_nul(if key.size == 0 || key.data.is_null() {
                &[]
            } else {
                core::slice::from_raw_parts(key.data, key.size)
            });
            let field = hash(key.data, key.size);
            if field.is_null() {
                key_error(err, key_bytes, false);
                return false;
            }
            let f = &*field;
            let field_name = bytes(f.name);
            if f.optional >= 0 {
                *ret.cast::<u64>() |= 1u64 << f.optional;
            }
            let mem = ret.byte_add(f.offset);
            let decoded = ApiValue::decode(pair.value);
            let Some(value) = resolve_key_field(
                f.kind,
                f.highlight,
                field_name,
                key_bytes,
                pair.value,
                decoded,
                err,
            ) else {
                return false;
            };
            match value {
                KeyFieldValue::Object(obj) => mem.cast::<Object>().write(obj),
                KeyFieldValue::Integer(n) => mem.cast::<i64>().write(n),
                KeyFieldValue::Float(fl) => mem.cast::<f64>().write(fl),
                KeyFieldValue::Boolean(b) => mem.cast::<bool>().write(b),
                KeyFieldValue::String(s) => mem.cast::<String>().write(s),
                KeyFieldValue::Array(a) => mem.cast::<Array>().write(a),
                KeyFieldValue::Dict(dict) => mem.cast::<Dict>().write(dict),
                KeyFieldValue::Handle(h) => mem.cast::<i32>().write(h),
            }
        }
        true
    }
}
/// # Safety
/// `v` points to a keydict struct matching the null-terminated `table`; `arena` is null or valid writable.
pub unsafe extern "C" fn key_to_dict(
    v: *mut c_void,
    table: *const Key,
    max: usize,
    arena: *mut Arena,
) -> Dict {
    // SAFETY: `v` points to a keydict struct matching the null-terminated `table`; `arena_dict` zero-initializes `max` slots.
    unsafe {
        let mut out = arena_dict(arena, max);
        let dst = if max == 0 {
            &mut []
        } else {
            core::slice::from_raw_parts_mut(out.items, max)
        };
        for f in key_table_slice(table) {
            if f.optional >= 0 && *v.cast::<u64>() & (1u64 << f.optional) == 0 {
                continue;
            }
            let p = v.byte_add(f.offset);
            let o = match ApiObjectKind::from_raw(f.kind) {
                Some(ApiObjectKind::Nil) => p.cast::<Object>().read(),
                Some(ApiObjectKind::Boolean) => boolean(p.cast::<bool>().read()),
                Some(ApiObjectKind::Integer) => integer(p.cast::<i64>().read()),
                Some(ApiObjectKind::Float) => Object {
                    kind: 3,
                    data: ApiData {
                        floating: p.cast::<f64>().read(),
                    },
                },
                Some(ApiObjectKind::String) => string(p.cast::<String>().read()),
                Some(ApiObjectKind::Array) => Object {
                    kind: 5,
                    data: ApiData {
                        array: p.cast::<Array>().read(),
                    },
                },
                Some(ApiObjectKind::Dict) => dictionary(p.cast::<Dict>().read()),
                Some(ApiObjectKind::Buffer | ApiObjectKind::Window | ApiObjectKind::Tabpage) => {
                    Object {
                        kind: f.kind,
                        data: ApiData {
                            integer: p.cast::<i32>().read() as i64,
                        },
                    }
                }
                Some(ApiObjectKind::LuaRef) => nil(),
                _ => std::process::abort(),
            };
            dst[out.size] = Pair {
                key: borrowed(f.name),
                value: o,
            };
            out.size += 1;
        }
        out
    }
}
/// # Safety
/// `v` points to a keydict struct matching the null-terminated `table`.
pub unsafe extern "C" fn luarefs_key(v: *mut c_void, table: *const Key) {
    // SAFETY: `v` points to a keydict struct matching the null-terminated `table`.
    unsafe {
        for f in key_table_slice(table) {
            let p = v.byte_add(f.offset);
            match ApiObjectKind::from_raw(f.kind) {
                Some(ApiObjectKind::Nil) => luarefs_object(p.cast::<Object>().read()),
                Some(ApiObjectKind::LuaRef) => {
                    crate::upcalls::reovim_lua_free_ref(p.cast::<i32>().read())
                }
                Some(ApiObjectKind::Dict) => luarefs_dict(p.cast::<Dict>().read()),
                _ => {}
            }
        }
    }
}
pub(crate) fn try_enter(s: &mut TryState) {
    // SAFETY: Exception/message editor globals are live on the main thread; `s` outlives the try block.
    unsafe {
        *s = TryState {
            exception: *helpers_hf::exception(),
            private_messages: ptr::null_mut(),
            messages: *helpers_hf::messages(),
            interrupted: i32::from(reovim_base::editor_globals::got_int()),
            throwing: reovim_base::editor_globals::did_throw(),
            rethrow: i32::from(reovim_base::editor_globals::need_rethrow()),
            emsg: reovim_base::editor_globals::did_emsg(),
        };
        *helpers_hf::messages() = ptr::addr_of_mut!(s.private_messages);
        *helpers_hf::exception() = ptr::null_mut();
        reovim_base::editor_globals::set_got_int(false);
        reovim_base::editor_globals::set_did_throw(false);
        reovim_base::editor_globals::set_need_rethrow(false);
        reovim_base::editor_globals::set_did_emsg(0);
        reovim_base::editor_globals::set_trylevel(reovim_base::editor_globals::trylevel() + 1);
    }
}
pub(crate) fn try_leave(s: &TryState, err: &mut Error) {
    // SAFETY: Exception/message editor globals are live on the main thread and `s` was populated by `try_enter`.
    unsafe {
        assert!(reovim_base::editor_globals::trylevel() > 0);
        reovim_base::editor_globals::set_trylevel(reovim_base::editor_globals::trylevel() - 1);
        reovim_base::editor_globals::set_did_emsg(0);
        reovim_base::editor_globals::set_force_abort(false);
        if reovim_base::editor_globals::got_int() {
            if reovim_base::editor_globals::did_throw() {
                crate::ex_eval::lifecycle::reovim_discard_current_exception();
            }
            set_error(err, 0, b"Keyboard interrupt");
            reovim_base::editor_globals::set_got_int(false);
        } else if !(*helpers_hf::messages()).is_null() && !(*(*helpers_hf::messages())).is_null() {
            let mut release = false;
            let p = crate::ex_eval::lifecycle::reovim_get_exception_string(
                *(*helpers_hf::messages()),
                1,
                ptr::null(),
                &mut release,
            );
            set_error(err, 0, bytes(p));
            crate::ex_eval::reovim_free_global_msglist();
            if release {
                allocation::reovim_xfree(p.cast());
            }
        } else if reovim_base::editor_globals::did_throw()
            || reovim_base::editor_globals::need_rethrow()
        {
            let ex = &*(*helpers_hf::exception()).cast::<crate::ex_eval::lifecycle::Exception>();
            let name = if ex.throw_name.is_null() {
                b"".as_slice()
            } else {
                bytes(ex.throw_name)
            };
            let value = if ex.value.is_null() {
                b"".as_slice()
            } else {
                bytes(ex.value)
            };
            let out = format_exception_error(name, ex.throw_line, value);
            set_error(err, 0, &out);
            crate::ex_eval::lifecycle::reovim_discard_current_exception();
        }
        *helpers_hf::messages() = s.messages;
        *helpers_hf::exception() = s.exception;
        reovim_base::editor_globals::set_got_int(s.interrupted != 0);
        reovim_base::editor_globals::set_did_throw(s.throwing);
        reovim_base::editor_globals::set_need_rethrow(s.rethrow != 0);
        reovim_base::editor_globals::set_did_emsg(s.emsg);
    }
}
pub unsafe fn find_buffer(handle: i32) -> *mut c_void {
    // SAFETY: Global buffer handle map is live on the main thread.
    unsafe { maps::pmap_get_int(helpers_hf::buffer_handles(), handle) }
}

fn handle(id: i32, kind: HandleKind, err: &mut Error) -> *mut c_void {
    if id == 0 {
        return match kind {
            HandleKind::Buffer => crate::value::window::host::curbuf_live()
                .map_or(ptr::null_mut(), LiveBuffer::as_ptr),
            HandleKind::Window => crate::value::window::host::curwin_live()
                .map_or(ptr::null_mut(), LiveWindow::as_ptr),
            HandleKind::Tabpage => crate::value::window::host::curtab_live()
                .map_or(ptr::null_mut(), LiveTabpage::as_ptr),
        };
    }
    let handles = match kind {
        HandleKind::Buffer => helpers_hf::buffer_handles(),
        HandleKind::Window => helpers_hf::window_handles(),
        HandleKind::Tabpage => helpers_hf::tabpage_handles(),
    };
    // SAFETY: Global handle map is live on the main thread.
    let p = unsafe { maps::pmap_get_int(handles, id) };
    if p.is_null() {
        set_invalid_num(err, kind.error_label(), id as i64);
    }
    p
}
fn find_live<'a, Tag>(id: i32, kind: HandleKind, err: &mut Error) -> Option<LiveRef<'a, Tag>> {
    let p = handle(id, kind, err);
    // SAFETY: `handle` returns null or a live native struct pointer matching `kind` on the main thread.
    unsafe { LiveRef::from_raw(p) }
}
pub(crate) fn find_buffer_live<'a>(id: i32, err: &mut Error) -> Option<LiveBuffer<'a>> {
    find_live(id, HandleKind::Buffer, err)
}
pub(crate) fn find_window_live<'a>(id: i32, err: &mut Error) -> Option<LiveWindow<'a>> {
    find_live(id, HandleKind::Window, err)
}
pub(crate) fn find_tab_live<'a>(id: i32, err: &mut Error) -> Option<LiveTabpage<'a>> {
    find_live(id, HandleKind::Tabpage, err)
}
/// Non-erroring dictionary variable lookup (zero allocations on miss).
///
/// # Safety
/// `d` is a live `VimDict`, `key` is a live `ApiString`, and `arena` is caller-owned.
pub unsafe fn try_dict_get_value(
    d: *mut VimDict,
    key: String,
    arena: *mut Arena,
) -> Option<Object> {
    // SAFETY: `d` is a live `VimDict`, `key` is a live `ApiString`, and `arena` is caller-owned.
    unsafe {
        let item = value::reovim_tv_dict_find(d, key.data, key.size as isize);
        if item.is_null() {
            return None;
        }
        Some(super::converter::vim_to_object(
            &mut (*item).value,
            arena,
            true,
        ))
    }
}

pub(crate) unsafe fn dict_get(
    d: *mut VimDict,
    key: String,
    arena: *mut Arena,
    err: &mut Error,
) -> Object {
    // SAFETY: `d` is a live `VimDict`, `key.data` is NUL-terminated, and `arena` is caller-owned.
    unsafe {
        let item = value::reovim_tv_dict_find(d, key.data, key.size as isize);
        if item.is_null() {
            let out = format_key_not_found(bytes(key.data));
            set_error(err, 1, &out);
            return nil();
        }
        super::converter::vim_to_object(&mut (*item).value, arena, true)
    }
}
pub(crate) unsafe fn writable(
    d: *mut VimDict,
    key: String,
    del: bool,
    err: &mut Error,
) -> *mut DictItem {
    // SAFETY: `d` is a live `VimDict` and `key.data` is NUL-terminated.
    unsafe {
        let item = value::reovim_tv_dict_find(d, key.data, key.size as isize);
        if !item.is_null() {
            if let Err(out) = check_dict_item_writable((*item).flags, del, bytes(key.data)) {
                set_error(err, 0, &out);
            }
        } else if let Err((kind, msg)) = check_new_dict_key_writable((*d).lock != 0, key.size) {
            set_error(err, kind, msg);
        }
        item
    }
}
#[allow(clippy::too_many_arguments)] // Original dictionary mutation ABI.
pub(crate) unsafe fn dict_set(
    d: *mut VimDict,
    key: String,
    o: Object,
    del: bool,
    retval: bool,
    arena: *mut Arena,
    err: &mut Error,
) -> Object {
    // SAFETY: `d` is a live `VimDict`, `key` is a valid `ApiString`, and `arena` is caller-owned.
    unsafe {
        let mut ret = nil();
        let mut item = writable(d, key, del, err);
        if err.kind != -1 {
            return ret;
        }
        let watched = (*d).watchers.next != ptr::addr_of_mut!((*d).watchers);
        if del {
            if item.is_null() {
                let out = format_key_not_found(bytes(key.data));
                set_error(err, 1, &out);
            } else {
                if watched {
                    crate::value::expression::entry_tv_dict_watcher_notify(
                        d,
                        key.data,
                        ptr::null_mut(),
                        ptr::addr_of_mut!((*item).value),
                    );
                }
                if retval {
                    ret = super::converter::vim_to_object(&mut (*item).value, arena, false);
                }
                value::reovim_tv_dict_item_remove(d, item);
            }
        } else {
            let mut o = o;
            let mut tv = Value::unknown();
            super::converter::object_to_vim(&mut o, &mut tv, false);
            let mut old = Value::unknown();
            if item.is_null() {
                item = value::reovim_tv_dict_item_alloc_len(key.data, key.size);
                value::reovim_tv_dict_add(d, item);
            } else {
                if retval {
                    ret = super::converter::vim_to_object(&mut (*item).value, arena, false);
                }
                let mut type_error = false;
                if d == crate::value::expression::evaluator::eval_host::vim_dict()
                    && !evaluator::reovim_before_set_vvar(
                        key.data,
                        item,
                        &mut tv,
                        true,
                        watched,
                        &mut type_error,
                    )
                {
                    crate::value::typval_retired::entry_tv_clear(&mut tv);
                    if type_error {
                        let out = format_vvar_type_error(bytes(key.data));
                        set_error(err, 1, &out);
                    }
                    return ret;
                }
                if watched {
                    value::reovim_tv_copy(ptr::addr_of!((*item).value), &mut old);
                }
                crate::value::typval_retired::entry_tv_clear(ptr::addr_of_mut!((*item).value));
            }
            value::reovim_tv_copy(&tv, ptr::addr_of_mut!((*item).value));
            if watched {
                crate::value::expression::entry_tv_dict_watcher_notify(
                    d, key.data, &mut tv, &mut old,
                );
                crate::value::typval_retired::entry_tv_clear(&mut old);
            }
            crate::value::typval_retired::entry_tv_clear(&mut tv);
        }
        ret
    }
}
#[derive(Clone, Copy)]
struct ApiMetadataCache {
    object: Object,
    _memory: *mut c_void,
}

impl ApiMetadataCache {
    const fn empty() -> Self {
        Self {
            object: nil(),
            _memory: ptr::null_mut(),
        }
    }

    fn is_initialized(&self) -> bool {
        self.object.kind != 0
    }
}

thread_local! {
    static API_METADATA_CACHE: Cell<ApiMetadataCache> = const { Cell::new(ApiMetadataCache::empty()) };
}

pub(crate) fn metadata_cached() -> Object {
    let cached = API_METADATA_CACHE.with(Cell::get);
    if cached.is_initialized() {
        return cached.object;
    }
    // SAFETY: `PACKED_API_METADATA` is a valid static msgpack blob; `unpacker` initializes `arena`.
    unsafe {
        let mut arena = Arena {
            block: ptr::null_mut(),
            position: 0,
            size: 0,
        };
        let mut err = Error {
            kind: -1,
            message: ptr::null_mut(),
        };
        let object = unpacker::reovim_unpack(
            helpers_hf::packed(),
            PACKED_API_METADATA.len(),
            &mut arena,
            &mut err,
        );
        if err.kind != -1 || object.kind != 6 {
            std::process::abort();
        }
        let memory = allocation::reovim_arena_finish(&mut arena).cast();
        API_METADATA_CACHE.with(|cell| {
            cell.set(ApiMetadataCache {
                object,
                _memory: memory,
            });
        });
        object
    }
}

pub fn metadata() -> Object {
    metadata_cached()
}
/// RAII staging buffer for `parse_message` chunks; frees heap-owned chunk text on drop unless
/// transferred into a C-owned `Message`.
struct OwnedMessageChunks(Vec<Chunk>);

impl Drop for OwnedMessageChunks {
    fn drop(&mut self) {
        for chunk in self.0.drain(..) {
            // SAFETY: Every chunk text buffer was allocated via `copy_string(_, null_mut())`.
            unsafe { allocation::reovim_xfree(chunk.text.data.cast()) };
        }
    }
}

const fn empty_message() -> Message {
    Message {
        size: 0,
        capacity: 0,
        items: ptr::null_mut(),
    }
}

pub(crate) fn parse_message(chunks: Array, is_err: bool, err: &mut Error) -> Message {
    // SAFETY: `chunks.items` has `chunks.size` initialized `Object`s.
    unsafe {
        let items = if chunks.size == 0 || chunks.items.is_null() {
            &[]
        } else {
            core::slice::from_raw_parts(chunks.items, chunks.size)
        };
        let mut out = OwnedMessageChunks(Vec::with_capacity(items.len()));
        for &item in items {
            if ApiObjectKind::from_raw(item.kind) != Some(ApiObjectKind::Array) {
                expect_cstr_kind(err, c"chunk", ApiObjectKind::Array, item.kind);
                return empty_message();
            }
            let a = item.data.array;
            let parts = if a.size == 0 || a.items.is_null() {
                &[]
            } else {
                core::slice::from_raw_parts(a.items, a.size)
            };
            if parts.is_empty()
                || parts.len() > 2
                || ApiObjectKind::from_raw(parts[0].kind) != Some(ApiObjectKind::String)
            {
                set_error(err, 1, b"Invalid chunk: expected Array with 1 or 2 Strings");
                return empty_message();
            }
            let text = copy_string(parts[0].data.string, ptr::null_mut());
            let highlight = if let Some(&hl_obj) = parts.get(1) {
                hl_id(hl_obj, b"text highlight", err)
            } else if is_err {
                HLF_E
            } else {
                0
            };
            out.0.push(Chunk { text, highlight });
        }
        let staged = mem::take(&mut out.0);
        if staged.is_empty() {
            return empty_message();
        }
        let items =
            allocation::reovim_xmalloc(staged.len() * mem::size_of::<Chunk>()).cast::<Chunk>();
        ptr::copy_nonoverlapping(staged.as_ptr(), items, staged.len());
        Message {
            size: staged.len(),
            capacity: staged.len(),
            items,
        }
    }
}
pub(crate) fn mark(
    buf: Option<BufferRef>,
    name: String,
    line: i64,
    col: i64,
    err: &mut Error,
) -> bool {
    if name.data.is_null() || name.size == 0 {
        return false;
    }
    // SAFETY: `buf` or `curbuf` is a live `buf_T`, and `name.data` has at least 1 byte.
    unsafe {
        let Some(live_buf) = (match buf {
            Some(b) => LiveBuffer::from_raw(b.as_ptr()),
            None => crate::value::window::host::curbuf_live(),
        }) else {
            return false;
        };
        let buf_lines = live_buf.line_count() as i64;
        let (deleting, line, col) =
            match validate_mark_coords(line, col, helpers_hf::max_column(), buf_lines) {
                Ok(coords) => coords,
                Err(field) => {
                    set_out_of_range(err, field);
                    return false;
                }
            };
        let mut position = crate::value::mbyte::Position {
            line,
            col,
            extra: 0,
        };
        let mark_char = *name.data;
        let ok = crate::value::marks::reovim_setmark_pos(
            mark_char as i32,
            &mut position,
            live_buf.number(),
            ptr::null_mut(),
        ) != 0;
        if !ok {
            let out = format_mark_error(deleting, mark_char);
            set_error(err, 0, &out);
        }
        ok
    }
}
fn default_statusline_hl_name(has_win: bool, is_current: bool, bar: bool) -> &'static CStr {
    if !has_win {
        c"TabLineFill"
    } else if bar {
        if is_current { c"WinBar" } else { c"WinBarNC" }
    } else if is_current {
        c"StatusLine"
    } else {
        c"StatusLineNC"
    }
}

fn next_script_context(
    mut current: ScriptContext,
    current_is_lua: bool,
    id: u64,
    internal_vim: u64,
    internal_lua: u64,
) -> ScriptContext {
    if id != internal_vim {
        current.line = 0;
        if id == internal_lua {
            if !current_is_lua {
                current.id = SID_LUA;
            }
        } else {
            current.id = SID_API_CLIENT;
            current.channel = id;
        }
    }
    current
}

pub(crate) fn stl(win: Option<WindowRef>, bar: bool, id: i32) -> *const u8 {
    if win.is_some() && !bar && id > 0 {
        // SAFETY: Highlight group table is live on the main thread.
        return unsafe { crate::highlight_group::boundary::reovim_group_syn_id2name(id) };
    }
    let is_current = win.is_some()
        && crate::value::window::host::curwin_live().is_some_and(|cw| Some(cw.raw()) == win);
    default_statusline_hl_name(win.is_some(), is_current, bar)
        .as_ptr()
        .cast()
}
pub(crate) fn sctx(id: u64) -> ScriptContext {
    // SAFETY: Global `current_sctx` is live on the main thread.
    unsafe {
        let old = *helpers_hf::script();
        let current_is_lua = id == helpers_hf::internal_lua() && script_is_lua(old.id);
        *helpers_hf::script() = next_script_context(
            old,
            current_is_lua,
            id,
            helpers_hf::internal_vim(),
            helpers_hf::internal_lua(),
        );
        old
    }
}
unsafe fn set_formatted_error(err: &mut Error, kind: i32, fmt: *const u8, args: VaList<'_>) {
    // SAFETY: Caller supplies a valid C printf format string and matching variadic arguments.
    unsafe {
        assert_ne!(kind, -1);
        let n = vsnprintf(ptr::null_mut(), 0, fmt, args.clone());
        assert!(n >= 0);
        let size = (n as usize + 1).min(1024 * 1024);
        err.message = allocation::reovim_xmalloc(size).cast();
        vsnprintf(err.message, size, fmt, args);
        err.kind = kind;
    }
}
/// # Safety
/// Pointer is NULL or a readable NUL-terminated borrowed string.
pub use crate::script::api_object::borrowed as reovim_api_cstr_as_string;
/// # Safety
/// Host and arguments follow the original Native API's layout and ownership contract.
pub use arena_dict as reovim_api_arena_dict;
/// # Safety
/// Follow the original Native bounded string contract.
pub use borrowed_n as reovim_api_cstrn_as_string;
/// # Safety
/// Host and arguments follow the original Native API's layout and ownership contract.
pub use copy_string as reovim_api_copy_string;
/// # Safety
/// Host/current handle/error pointers follow the original Native API.
pub use entry_find_buffer_by_handle as reovim_api_find_buffer_by_handle;
/// # Safety
/// Host/current handle/error pointers follow the original Native API.
pub use entry_find_window_by_handle as reovim_api_find_window_by_handle;
/// # Safety
/// Host/current handle/error pointers follow the original Native API.
pub unsafe fn reovim_api_find_tab_by_handle(id: i32, e: *mut Error) -> *mut c_void {
    // SAFETY: Caller supplies a valid writable `Error` pointer.
    handle(id, HandleKind::Tabpage, unsafe { &mut *e })
}
/// # Safety
/// String owns a canonical Native heap allocation or NULL.
pub unsafe extern "C" fn reovim_api_api_free_string(s: String) {
    // SAFETY: Caller transfers ownership of a canonical heap-allocated string or NULL.
    unsafe {
        allocation::reovim_xfree(s.data.cast());
    }
}

/// # Safety
/// Arguments obey the original Native API layout and ownership.
pub use lines as reovim_api_string_to_array_native;

/// # Safety
/// Arguments obey the original Native API layout and ownership.
pub use free_object as reovim_api_api_free_object_native;

/// # Safety
/// Arguments obey the original Native API layout and ownership.
pub use free_dict as reovim_api_api_free_dict_native;

/// # Safety
/// Arguments obey the original Native API layout and ownership.
pub use clear_error as reovim_api_api_clear_error_native;

/// # Safety
/// Arguments obey the original Native API layout and ownership.
pub use metadata as reovim_api_api_metadata_native;

/// # Safety
/// Arguments obey the original Native API layout and ownership.
pub use copy_array as reovim_api_copy_array_native;

/// # Safety
/// Arguments obey the original Native API layout and ownership.
pub use copy_dict as reovim_api_copy_dict_native;

/// # Safety
/// Arguments obey the original Native API layout and ownership.
pub use copy_object as reovim_api_copy_object_native;

// `api/private/helpers.c` is not compiled under REOVIM_RUST_CORE: its Host table, metadata
// state and C entry points live here.
const IOSIZE: usize = 1024 + 1;
static PACKED_API_METADATA: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/api_metadata.bin"));
use crate::ffi::libc_ext::vsnprintf;

/// # Safety
/// Retains Neovim's `dict_set_var` C entry point contract.
#[allow(clippy::too_many_arguments)]
pub unsafe extern "C" fn entry_dict_set_var(
    d: *mut VimDict,
    key: String,
    o: Object,
    del: bool,
    retval: bool,
    arena: *mut Arena,
    err: *mut Error,
) -> Object {
    // SAFETY: Caller supplies valid `VimDict`, `ApiString`, `ApiObject`, optional `Arena`, and writable `Error`.
    unsafe { dict_set(d, key, o, del, retval, arena, &mut *err) }
}
pub use cstr as entry_cstr_to_string;
/// # Safety
/// Retains Neovim's `cbuf_to_string` C entry point contract.
pub unsafe extern "C" fn entry_cbuf_to_string(p: *const u8, n: usize) -> String {
    let slice = if n == 0 || p.is_null() {
        &[]
    } else {
        // SAFETY: Caller guarantees `p` is valid for reading `n` bytes.
        unsafe { core::slice::from_raw_parts(p, n) }
    };
    cbuf_slice(slice)
}
pub use arena_array as entry_arena_array;
pub use arena_dict as entry_arena_dict;
pub use arena_string as entry_arena_string;
pub use lines as entry_string_to_array;
/// # Safety
/// Retains Neovim's `arena_take_arraybuilder` C entry point contract.
pub unsafe extern "C" fn entry_arena_take_arraybuilder(
    arena: *mut Arena,
    b: *mut Builder,
) -> Array {
    // SAFETY: Caller supplies null or valid writable `Arena` and valid writable `Builder`.
    unsafe { take_builder(arena.as_mut(), &mut *b) }
}
pub use clear_error as entry_api_clear_error;
pub use free_array as entry_api_free_array;
pub use free_dict as entry_api_free_dict;
pub use free_object as entry_api_free_object;
/// Retains Neovim's `api_metadata` C entry point.
pub extern "C" fn entry_api_metadata() -> Object {
    metadata_cached()
}
pub use copy_array as entry_copy_array;
pub use copy_dict as entry_copy_dict;
pub use copy_object as entry_copy_object;
pub use copy_string as entry_copy_string;
/// # Safety
/// Retains Neovim's `api_dict_to_keydict` C entry point contract.
pub unsafe extern "C" fn entry_api_dict_to_keydict(
    v: *mut c_void,
    hash: Hash,
    d: Dict,
    err: *mut Error,
) -> bool {
    // SAFETY: Caller supplies valid keydict buffer, hash callback, `Dict`, and writable `Error`.
    unsafe { dict_to_key(v, hash, d, &mut *err) }
}
pub use key_to_dict as entry_api_keydict_to_dict;
pub use luarefs_dict as entry_api_luarefs_free_dict;
pub use luarefs_key as entry_api_luarefs_free_keydict;
pub use luarefs_object as entry_api_luarefs_free_object;
/// # Safety
/// Retains Neovim's `find_buffer_by_handle` C entry point contract; exported under the C name for
/// plugin `ffi.cdef` callers.
#[unsafe(export_name = "find_buffer_by_handle")]
pub unsafe extern "C" fn entry_find_buffer_by_handle(id: i32, e: *mut Error) -> *mut c_void {
    // SAFETY: Caller supplies a valid writable `Error` pointer.
    handle(id, HandleKind::Buffer, unsafe { &mut *e })
}
/// # Safety
/// Retains Neovim's `find_window_by_handle` C entry point contract; exported under the C name for
/// plugin `ffi.cdef` callers (nvim-ufo, statuscol.nvim, snacks.nvim, nvim-bqf).
#[unsafe(export_name = "find_window_by_handle")]
pub unsafe extern "C" fn entry_find_window_by_handle(id: i32, e: *mut Error) -> *mut c_void {
    // SAFETY: Caller supplies a valid writable `Error` pointer.
    handle(id, HandleKind::Window, unsafe { &mut *e })
}
/// # Safety
/// Retains Neovim's `cstr_as_string` C entry point contract.
pub use crate::script::api_object::borrowed as entry_cstr_as_string;
/// Retains Neovim's `api_metadata_raw` entry point: the packed bytes are static.
pub fn entry_api_metadata_raw() -> String {
    String {
        data: PACKED_API_METADATA.as_ptr().cast_mut(),
        size: PACKED_API_METADATA.len(),
    }
}
/// # Safety
/// Retains Neovim's variadic `api_set_error` C entry point contract.
pub unsafe extern "C-unwind" fn entry_api_set_error(
    err: *mut Error,
    kind: i32,
    format: *const u8,
    args: ...
) {
    // SAFETY: Caller supplies writable `Error`, valid printf format string, and matching variadic args.
    unsafe { set_formatted_error(&mut *err, kind, format, args) }
}

pub use clear_error as api_clear_error;
pub use free_dict as api_free_dict;
pub use free_object as api_free_object;
pub use reovim_api_api_free_string as api_free_string;

pub(crate) mod direct {
    pub(crate) use super::copy_string;
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn split_line_spans_handles_lf_crlf_and_trailing_newline() {
        let mut lf = Vec::new();
        split_line_spans(b"a\nbb\n", false, |s| lf.push(s));
        assert_eq!(lf, vec![(0, 1), (2, 2), (5, 0)]);

        let mut crlf = Vec::new();
        split_line_spans(b"a\r\nbb\rc", true, |s| crlf.push(s));
        assert_eq!(crlf, vec![(0, 1), (3, 2), (6, 1)]);

        let mut empty = Vec::new();
        split_line_spans(b"", false, |s| empty.push(s));
        assert!(empty.is_empty());
    }

    #[test]
    fn normalize_line_index_clamps_and_flags_oob() {
        assert_eq!(normalize_line_index(10, 0, false), (1, false));
        assert_eq!(normalize_line_index(10, -1, true), (11, false));
        assert_eq!(normalize_line_index(10, -1, false), (10, false));
        assert_eq!(normalize_line_index(10, 15, false), (10, true));
        assert_eq!(normalize_line_index(10, -20, false), (1, true));
    }

    #[test]
    fn normalize_col_range_resolves_negative_and_rejects_inverted() {
        assert_eq!(normalize_col_range(10, 0, -1), Some((0, 10)));
        assert_eq!(normalize_col_range(10, -3, -1), Some((8, 2)));
        assert_eq!(normalize_col_range(10, 5, 2), None);
        assert_eq!(normalize_col_range(10, -50, 50), Some((0, 10)));
    }

    #[test]
    fn format_labels_and_statusline_hl_names() {
        assert_eq!(format_item_label(b"lines"), b"'lines' item");
        assert_eq!(
            format_newline_error(b"lines"),
            b"'lines' item contains newlines"
        );
        assert_eq!(
            default_statusline_hl_name(false, false, false),
            c"TabLineFill"
        );
        assert_eq!(default_statusline_hl_name(true, true, true), c"WinBar");
        assert_eq!(default_statusline_hl_name(true, false, true), c"WinBarNC");
        assert_eq!(default_statusline_hl_name(true, true, false), c"StatusLine");
        assert_eq!(
            default_statusline_hl_name(true, false, false),
            c"StatusLineNC"
        );
    }

    #[test]
    fn next_script_context_updates_channel_and_sid() {
        let base = ScriptContext {
            id: 5,
            sequence: 1,
            line: 42,
            channel: 0,
        };
        let vim = next_script_context(base, false, 100, 100, 200);
        assert_eq!(vim.id, 5);
        assert_eq!(vim.line, 42);

        let lua = next_script_context(base, false, 200, 100, 200);
        assert_eq!(lua.id, SID_LUA);
        assert_eq!(lua.line, 0);

        let already_lua = next_script_context(base, true, 200, 100, 200);
        assert_eq!(already_lua.id, 5);
        assert_eq!(already_lua.line, 0);

        let api = next_script_context(base, false, 7, 100, 200);
        assert_eq!(api.id, SID_API_CLIENT);
        assert_eq!(api.channel, 7);
        assert_eq!(api.line, 0);
    }

    #[test]
    fn truncate_at_nul_handles_empty_embedded_and_full_slices() {
        assert_eq!(super::truncate_at_nul(b""), b"");
        assert_eq!(super::truncate_at_nul(b"\0abc"), b"");
        assert_eq!(super::truncate_at_nul(b"a"), b"a");
        assert_eq!(super::truncate_at_nul(b"abc\0def"), b"abc");
        assert_eq!(super::truncate_at_nul(b"abcdef"), b"abcdef");
    }

    #[test]
    fn api_error_formatters_cover_quoting_numbers_and_exceptions() {
        assert_eq!(
            super::format_invalid_error(b"buffer id", None, 42, false),
            b"Invalid buffer id: 42"
        );
        assert_eq!(
            super::format_invalid_error(b"mode", Some(b"xyz"), 0, true),
            b"Invalid 'mode': 'xyz'"
        );
        assert_eq!(
            super::format_invalid_error(b"mode", Some(b""), 0, true),
            b"Invalid 'mode'"
        );
        assert_eq!(
            super::format_expected_error(b"opts", b"Dict", Some(b"Integer")),
            b"Invalid 'opts': expected Dict, got Integer"
        );
        assert_eq!(
            super::format_expected_error(b"'lines' item", b"String", None),
            b"Invalid 'lines' item: expected String"
        );
        assert_eq!(super::format_required_error(b"buf"), b"Required: 'buf'");
        assert_eq!(
            super::format_conflict_error(b"a", b"b"),
            b"Conflict: 'a' not allowed with 'b'"
        );
        assert_eq!(
            super::format_exception_error(b"foo.vim", 12, b"boom"),
            b"foo.vim, line 12: boom"
        );
        assert_eq!(
            super::format_exception_error(b"foo.vim", 0, b"boom"),
            b"foo.vim: boom"
        );
        assert_eq!(super::format_exception_error(b"", 5, b"boom"), b"boom");
    }

    #[test]
    fn api_metadata_cache_starts_uninitialized() {
        let cache = super::ApiMetadataCache::empty();
        assert!(!cache.is_initialized());
        assert_eq!(cache.object.kind, 0);
    }

    #[test]
    fn try_state_default_is_zeroed() {
        let state = super::TryState::default();
        assert!(state.exception.is_null());
        assert!(state.private_messages.is_null());
        assert!(state.messages.is_null());
        assert_eq!(state.interrupted, 0);
        assert!(!state.throwing);
        assert_eq!(state.rethrow, 0);
        assert_eq!(state.emsg, 0);
    }

    #[test]
    fn api_object_kind_roundtrip_and_type_names() {
        let cases = [
            (0, ApiObjectKind::Nil, c"nil"),
            (1, ApiObjectKind::Boolean, c"Boolean"),
            (2, ApiObjectKind::Integer, c"Integer"),
            (3, ApiObjectKind::Float, c"Float"),
            (4, ApiObjectKind::String, c"String"),
            (5, ApiObjectKind::Array, c"Array"),
            (6, ApiObjectKind::Dict, c"Dict"),
            (7, ApiObjectKind::LuaRef, c"Function"),
            (8, ApiObjectKind::Buffer, c"Buffer"),
            (9, ApiObjectKind::Window, c"Window"),
            (10, ApiObjectKind::Tabpage, c"Tabpage"),
            (
                crate::script::api_object::SCRIPT_REF,
                ApiObjectKind::ScriptRef,
                c"Function",
            ),
        ];
        for (raw, expected, name) in cases {
            let kind = ApiObjectKind::from_raw(raw).expect("valid ApiObjectKind");
            assert_eq!(kind, expected);
            assert_eq!(kind.type_name(), name);
        }
        assert_eq!(ApiObjectKind::from_raw(-1), None);
        assert_eq!(ApiObjectKind::from_raw(99), None);
    }

    #[test]
    fn handle_kind_labels() {
        assert_eq!(HandleKind::Buffer.error_label(), c"buffer id");
        assert_eq!(HandleKind::Window.error_label(), c"window id");
        assert_eq!(HandleKind::Tabpage.error_label(), c"tabpage id");
    }

    #[test]
    fn string_array_item_validators() {
        assert!(check_string_item_kind(4, b"lines").is_ok());
        assert_eq!(
            check_string_item_kind(2, b"lines"),
            Err(b"Invalid 'lines' item: expected String, got Integer".to_vec())
        );
        assert!(check_string_item_bytes(b"hello", b"lines", true).is_ok());
        assert!(check_string_item_bytes(b"a\nb", b"lines", false).is_ok());
        assert_eq!(
            check_string_item_bytes(b"a\nb", b"lines", true),
            Err(b"'lines' item contains newlines".to_vec())
        );
    }

    #[test]
    fn dict_and_key_error_validators() {
        assert_eq!(format_key_error(b"foo", false), b"Invalid key: 'foo'");
        assert_eq!(
            format_key_error(b"cb", true),
            b"Invalid key: 'cb' is only allowed from Lua"
        );
        assert_eq!(format_key_not_found(b"bar"), b"Key not found: bar");
        assert_eq!(
            format_vvar_type_error(b"errmsg"),
            b"Setting v:errmsg to value with wrong type"
        );
        assert!(check_dict_item_writable(0, false, b"x").is_ok());
        assert!(check_dict_item_writable(4, false, b"x").is_ok());
        assert_eq!(
            check_dict_item_writable(1, false, b"x"),
            Err(b"Key is read-only: x".to_vec())
        );
        assert_eq!(
            check_dict_item_writable(8, false, b"x"),
            Err(b"Key is locked: x".to_vec())
        );
        assert_eq!(
            check_dict_item_writable(4, true, b"x"),
            Err(b"Key is fixed: x".to_vec())
        );
        assert!(check_new_dict_key_writable(false, 3).is_ok());
        assert_eq!(
            check_new_dict_key_writable(true, 3),
            Err((0, b"Dict is locked".as_slice()))
        );
        assert_eq!(
            check_new_dict_key_writable(false, 0),
            Err((1, b"Key name is empty".as_slice()))
        );
        assert_eq!(
            check_new_dict_key_writable(false, (i32::MAX as usize) + 1),
            Err((1, b"Key name is too long".as_slice()))
        );
    }

    #[test]
    fn mark_coord_validation_and_error_formatting() {
        assert_eq!(validate_mark_coords(0, 999, 100, 10), Ok((true, 0, 0)));
        assert_eq!(validate_mark_coords(5, 12, 100, 10), Ok((false, 5, 12)));
        assert_eq!(validate_mark_coords(5, 101, 100, 10), Err(c"column"));
        assert_eq!(validate_mark_coords(11, 0, 100, 10), Err(c"line"));
        assert_eq!(validate_mark_coords(-1, 0, 100, 10), Err(c"line"));
        assert_eq!(
            format_mark_error(true, b'a'),
            b"Failed to delete named mark: a"
        );
        assert_eq!(
            format_mark_error(false, b'Z'),
            b"Failed to set named mark: Z"
        );
    }

    #[test]
    fn line_spans_handles_inline_and_heap_spill() {
        let empty = LineSpans::collect(b"", false);
        assert!(empty.as_slice().is_empty());

        let small = LineSpans::collect(b"a\r\nb\nc", true);
        assert_eq!(small.as_slice(), &[(0, 1), (3, 1), (5, 1)]);

        let input = b"0\n1\n2\n3\n4\n5\n6\n7\n8\n9\n10\n11\n12\n13\n14\n15\n16";
        let spilled = LineSpans::collect(input, false);
        assert_eq!(spilled.as_slice().len(), 17);
        assert_eq!(spilled.as_slice()[0], (0, 1));
        assert_eq!(spilled.as_slice()[16], (39, 2));
    }

    #[test]
    fn decode_bool_value_and_empty_message_are_pure() {
        assert_eq!(
            decode_bool_value(Some(ApiValue::Boolean(true)), false),
            Some(true)
        );
        assert_eq!(
            decode_bool_value(Some(ApiValue::Integer(0)), true),
            Some(false)
        );
        assert_eq!(
            decode_bool_value(Some(ApiValue::Integer(7)), false),
            Some(true)
        );
        assert_eq!(decode_bool_value(Some(ApiValue::Nil), true), Some(true));
        assert_eq!(decode_bool_value(Some(ApiValue::Float(1.0)), false), None);

        let msg = empty_message();
        assert_eq!(msg.size, 0);
        assert_eq!(msg.capacity, 0);
        assert!(msg.items.is_null());
    }

    #[test]
    fn resolve_key_field_pure_validates_and_coerces_types() {
        let raw_int = Object {
            kind: 2,
            data: ApiData { integer: 42 },
        };
        assert!(matches!(
            resolve_key_field_pure(
                ApiObjectKind::Float,
                raw_int,
                Some(ApiValue::Integer(42)),
            ),
            Ok(KeyFieldValue::Float(f)) if (f - 42.0).abs() < f64::EPSILON
        ));
        assert!(matches!(
            resolve_key_field_pure(ApiObjectKind::Buffer, raw_int, Some(ApiValue::Integer(7)),),
            Ok(KeyFieldValue::Handle(7))
        ));
        let raw_win = Object {
            kind: 9,
            data: ApiData { integer: 1001 },
        };
        assert!(matches!(
            resolve_key_field_pure(
                ApiObjectKind::Window,
                raw_win,
                Some(ApiValue::Handle(ApiObjectKind::Window, 1001)),
            ),
            Ok(KeyFieldValue::Handle(1001))
        ));
        assert_eq!(
            resolve_key_field_pure(
                ApiObjectKind::Window,
                raw_int,
                Some(ApiValue::Handle(ApiObjectKind::Buffer, 1)),
            )
            .err(),
            Some(KeyFieldError::ExpectedKind(ApiObjectKind::Window))
        );
        let raw_empty_arr = Object {
            kind: 5,
            data: ApiData {
                array: empty_array(),
            },
        };
        assert!(matches!(
            resolve_key_field_pure(
                ApiObjectKind::Dict,
                raw_empty_arr,
                Some(ApiValue::Array(empty_array())),
            ),
            Ok(KeyFieldValue::Dict(d)) if d.size == 0 && d.items.is_null()
        ));
        assert_eq!(
            resolve_key_field_pure(ApiObjectKind::LuaRef, raw_int, Some(ApiValue::Integer(1)))
                .err(),
            Some(KeyFieldError::LuaOnly)
        );
    }

    #[test]
    fn replace_nul_with_newline_rewrites_embedded_nuls_only() {
        let mut empty = [];
        replace_nul_with_newline(&mut empty);
        assert!(empty.is_empty());

        let mut buf = *b"ab\0cd\0";
        replace_nul_with_newline(&mut buf);
        assert_eq!(&buf, b"ab\ncd\n");

        let mut clean = *b"hello";
        replace_nul_with_newline(&mut clean);
        assert_eq!(&clean, b"hello");
    }

    #[test]
    fn nil_is_const_zeroed_kind_zero() {
        const NIL_OBJ: Object = nil();
        assert_eq!(NIL_OBJ.kind, 0);
    }
}
