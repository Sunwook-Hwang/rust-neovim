#![allow(unused_variables)]
//! API ownership, keysets, error state and borrowed editor handles.
pub const BUFFER_LINES: usize = 8;
pub(crate) const BUFFER_HANDLE: usize = 0;
use crate::runtime::retired::c_script_is_lua as script_is_lua;
use crate::{
    allocation::{self, Arena},
    decoration::{
        ApiArray as Array, ApiData, ApiDict as Dict, ApiError as Error, ApiObject as Object,
        ApiPair as Pair, ApiString as String,
    },
    event::unpacker,
    garray::GArray,
    maps::{self, Map},
    value::{
        self, Dict as VimDict, DictItem, Payload, Value,
        expression::evaluator::{self, parser::ScriptContext},
    },
};
use core::{
    cell::Cell,
    ffi::{CStr, VaList, c_void},
    mem, ptr,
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
// `buf_T` / `except_T` field offsets and API constants.
const B_ML_LINE_COUNT: usize = 8;
const B_HANDLE: usize = 0;
/// `HLF_E` (highlight_defs.h).
const HLF_E: i32 = 6;
const EXCEPT_THROW_NAME: usize = 24;
const EXCEPT_THROW_LNUM: usize = 32;
const EXCEPT_VALUE: usize = 8;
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
    pub(crate) fn interrupted() -> *mut bool {
        crate::startup::globals_retired::got_int
            .get()
            .cast::<bool>()
    }
    #[inline(always)]
    pub(crate) fn throwing() -> *mut bool {
        crate::startup::globals_retired::did_throw
            .get()
            .cast::<bool>()
    }
    #[inline(always)]
    pub(crate) fn emsg() -> *mut i32 {
        crate::startup::globals_retired::did_emsg
            .get()
            .cast::<i32>()
    }
    #[inline(always)]
    pub(crate) fn force_abort() -> *mut bool {
        crate::startup::globals_retired::force_abort
            .get()
            .cast::<bool>()
    }
    #[inline(always)]
    pub(crate) fn try_level() -> *mut i32 {
        crate::startup::globals_retired::trylevel
            .get()
            .cast::<i32>()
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

pub(crate) fn nil() -> Object {
    Object {
        kind: 0,
        data: ApiData { integer: 0 },
    }
}
pub(crate) use crate::script::api_object::{borrowed, empty_dict, empty_string};
pub(crate) fn empty_array() -> Array {
    Array {
        size: 0,
        capacity: 0,
        items: ptr::null_mut(),
    }
}
pub(crate) unsafe fn bytes<'a>(p: *const u8) -> &'a [u8] {
    unsafe { CStr::from_ptr(p.cast()).to_bytes() }
}
/// Pure Safe Rust slice truncation at the first NUL byte.
pub(crate) fn truncate_at_nul(bytes: &[u8]) -> &[u8] {
    match bytes.iter().position(|&b| b == 0) {
        Some(idx) => &bytes[..idx],
        None => bytes,
    }
}

unsafe fn bounded<'a>(p: *const u8, n: usize) -> &'a [u8] {
    if n == 0 {
        return &[];
    }
    // SAFETY: Caller guarantees `p` is valid for reading `n` bytes.
    let all = unsafe { core::slice::from_raw_parts(p, n) };
    truncate_at_nul(all)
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
    // SAFETY: `err` is caller-owned.
    unsafe { api_clear_error(err) };
    msg
}

pub(crate) unsafe fn set_error(err: *mut Error, kind: i32, message: &[u8]) {
    unsafe {
        assert_ne!(kind, -1);
        if err.is_null() {
            std::process::abort();
        }
        let n = message.len().min(1024 * 1024 - 1);
        (*err).message = allocation::reovim_xmemdupz(message.as_ptr().cast(), n).cast();
        (*err).kind = kind;
    }
}
pub(crate) unsafe fn set_exception(err: *mut Error, message: &[u8]) {
    // SAFETY: Caller supplies a valid non-null `Error` pointer.
    unsafe { set_error(err, 0, message) }
}
pub(crate) unsafe fn set_validation(err: *mut Error, message: &[u8]) {
    // SAFETY: Caller supplies a valid non-null `Error` pointer.
    unsafe { set_error(err, 1, message) }
}
pub(crate) unsafe fn set_out_of_range(err: *mut Error, name: &CStr) {
    // SAFETY: Caller supplies a valid non-null `Error` pointer; `name` is NUL-terminated.
    unsafe {
        reovim_api_api_err_invalid(
            err,
            name.as_ptr().cast(),
            c"out of range".as_ptr().cast(),
            0,
            false,
        )
    }
}
pub(crate) unsafe fn invalid_str(err: *mut Error, key: &CStr, text: *const u8, n: i64) {
    // SAFETY: Caller supplies a valid `Error` pointer and optional NUL-terminated `text`.
    unsafe { invalid(err, key.as_ptr().cast(), text, n, true) }
}
pub(crate) unsafe fn expect_cstr(err: *mut Error, key: &CStr, want: &CStr, actual: *const u8) {
    // SAFETY: Caller supplies a valid `Error` pointer and NUL-terminated `actual` type name.
    unsafe { expected(err, key.as_ptr().cast(), want.as_ptr().cast(), actual) }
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
    err: *mut Error,
    name: *const u8,
    text: *const u8,
    n: i64,
    quote: bool,
) {
    // SAFETY: Caller passes valid `err`, NUL-terminated `name`, and optional NUL-terminated `text`.
    unsafe {
        let out = format_invalid_error(
            bytes(name),
            (!text.is_null()).then(|| bytes(text)),
            n,
            quote,
        );
        set_error(err, 1, &out);
    }
}
pub(crate) unsafe fn expected(
    err: *mut Error,
    name: *const u8,
    want: *const u8,
    actual: *const u8,
) {
    // SAFETY: Caller passes valid `err`, NUL-terminated `name`/`want`, and optional NUL-terminated `actual`.
    unsafe {
        let out = format_expected_error(
            bytes(name),
            bytes(want),
            (!actual.is_null()).then(|| bytes(actual)),
        );
        set_error(err, 1, &out);
    }
}
unsafe fn required(err: *mut Error, name: *const u8) {
    // SAFETY: Caller passes valid `err` and NUL-terminated `name`.
    unsafe {
        let out = format_required_error(bytes(name));
        set_error(err, 1, &out);
    }
}
unsafe fn conflict(err: *mut Error, name: *const u8, other: *const u8) {
    // SAFETY: Caller passes valid `err` and NUL-terminated `name`/`other`.
    unsafe {
        let out = format_conflict_error(bytes(name), bytes(other));
        set_error(err, 1, &out);
    }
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

unsafe fn check_strings(arr: Array, name: *const u8, no_newline: bool, err: *mut Error) -> bool {
    // SAFETY: `arr.items` has `arr.size` initialized `Object`s, `name` is NUL-terminated, and `err` is writable.
    unsafe {
        let name_bytes = bytes(name);
        let items = if arr.size == 0 {
            &[]
        } else {
            core::slice::from_raw_parts(arr.items, arr.size)
        };
        for item in items {
            if let Err(out) = check_string_item_kind(item.kind, name_bytes) {
                set_error(err, 1, &out);
                return false;
            }
            let s = item.data.string;
            let s_bytes = if s.size == 0 {
                &[]
            } else {
                core::slice::from_raw_parts(s.data, s.size)
            };
            if let Err(out) = check_string_item_bytes(s_bytes, name_bytes, no_newline) {
                set_error(err, 1, &out);
                return false;
            }
        }
        true
    }
}
pub unsafe fn arena_array(arena: *mut Arena, n: usize) -> Array {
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
/// Allocates an arena-backed `Array` and initializes it from `items`.
///
/// # Safety
/// `arena` must be null or a valid writable `Arena`.
pub(crate) unsafe fn arena_array_from_slice(arena: *mut Arena, items: &[Object]) -> Array {
    // SAFETY: `reovim_arena_alloc` allocates writable capacity for `items.len()` `Object`s;
    // `items` is a valid non-overlapping slice.
    unsafe {
        let dst =
            allocation::reovim_arena_alloc(arena, mem::size_of_val(items), true).cast::<Object>();
        if !items.is_empty() && !dst.is_null() {
            ptr::copy_nonoverlapping(items.as_ptr(), dst, items.len());
        }
        Array {
            size: items.len(),
            capacity: items.len(),
            items: dst,
        }
    }
}
pub unsafe fn arena_dict(arena: *mut Arena, n: usize) -> Dict {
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
pub(crate) unsafe fn arena_string(arena: *mut Arena, s: String) -> String {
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
pub(crate) unsafe fn copy_string(s: String, arena: *mut Arena) -> String {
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
unsafe fn cbuf(p: *const u8, n: usize) -> String {
    unsafe {
        String {
            data: allocation::reovim_xmemdupz(p.cast(), n).cast(),
            size: n,
        }
    }
}
unsafe fn cchar(c: u8) -> String {
    unsafe {
        let p = [c, 0];
        let mut s = cbuf(p.as_ptr(), 1);
        s.size = usize::from(c != 0);
        s
    }
}
unsafe fn cstr(p: *const u8) -> String {
    unsafe {
        if p.is_null() {
            empty_string()
        } else {
            cbuf(p, bytes(p).len())
        }
    }
}
unsafe fn string_cstr(s: String) -> *mut u8 {
    unsafe { allocation::reovim_xstrndup(s.data, s.size) }
}
unsafe fn cstrn(p: *const u8, n: usize) -> String {
    unsafe { cbuf(p, bounded(p, n).len()) }
}
pub unsafe fn borrowed_n(p: *mut u8, n: usize) -> String {
    unsafe {
        String {
            data: p,
            size: bounded(p, n).len(),
        }
    }
}
pub unsafe fn ga_take(g: *mut GArray) -> String {
    unsafe {
        let s = String {
            data: (*g).data,
            size: (*g).len as usize,
        };
        (*g).data = ptr::null_mut();
        (*g).len = 0;
        (*g).maxlen = 0;
        s
    }
}
unsafe fn take_builder(arena: *mut Arena, b: *mut Builder) -> Array {
    unsafe {
        let mut result = arena_array(arena, (*b).array.size);
        result.size = (*b).array.size;
        if result.size > 0 {
            ptr::copy_nonoverlapping((*b).array.items, result.items, result.size);
        }
        if (*b).array.items != ptr::addr_of_mut!((*b).initial).cast() {
            allocation::reovim_xfree((*b).array.items.cast());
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

pub unsafe fn lines(s: String, crlf: bool, arena: *mut Arena) -> Array {
    // SAFETY: `s.data` is valid for `s.size` bytes when `s.size > 0`, and `arena` is valid or null.
    unsafe {
        let mut inline = [(0usize, 0usize); 16];
        let mut overflow = Vec::new();
        let mut count = 0;
        let input = if s.size == 0 {
            &[]
        } else {
            core::slice::from_raw_parts(s.data, s.size)
        };
        split_line_spans(input, crlf, |span| {
            if count < inline.len() {
                inline[count] = span;
            } else {
                if overflow.is_empty() {
                    overflow.reserve(inline.len() * 2);
                    overflow.extend_from_slice(&inline);
                }
                overflow.push(span);
            }
            count += 1;
        });
        let spans = if count <= inline.len() {
            &inline[..count]
        } else {
            overflow.as_slice()
        };
        let mut out = arena_array(arena, spans.len());
        if !spans.is_empty() {
            let dst = core::slice::from_raw_parts_mut(out.items, spans.len());
            for (slot, &(start, n)) in dst.iter_mut().zip(spans.iter()) {
                let text = if start == s.size {
                    empty_string()
                } else {
                    arena_string(
                        arena,
                        String {
                            data: s.data.add(start),
                            size: n,
                        },
                    )
                };
                crate::text::reovim_text_memsub(text.data, 0, b'\n' as _, n);
                *slot = Object {
                    kind: 4,
                    data: ApiData { string: text },
                };
            }
            out.size = spans.len();
        }
        out
    }
}
unsafe fn normalize(buf: *mut c_void, index: i64, end: bool, oob: *mut bool) -> i64 {
    // SAFETY: `buf` is a valid `buf_T` pointer and `oob` is writable.
    unsafe {
        let count = buf.byte_add(B_ML_LINE_COUNT).cast::<i32>().read() as i64;
        let (lnum, is_oob) = normalize_line_index(count, index, end);
        if is_oob {
            *oob = true;
        }
        lnum
    }
}
unsafe fn text(buf: *mut c_void, lnum: i64, start: i64, end: i64, err: *mut Error) -> String {
    // SAFETY: `buf` is a valid `buf_T` pointer, `err` is writable, and memline returns valid line data.
    unsafe {
        if lnum >= helpers_hf::max_line() {
            set_error(err, 1, b"Invalid 'line index': out of range");
            return empty_string();
        }
        let p = crate::storage::memline::reovim_ml_get_buf(buf, lnum as i32);
        let n = crate::storage::memline::reovim_ml_get_length(buf, lnum as i32) as i64;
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
pub unsafe fn free_object(o: Object) {
    // SAFETY: Caller transfers ownership of `o` and its nested heap allocations.
    unsafe {
        match ApiObjectKind::from_raw(o.kind) {
            Some(ApiObjectKind::String) => allocation::reovim_xfree(o.data.string.data.cast()),
            Some(ApiObjectKind::Array) => free_array(o.data.array),
            Some(ApiObjectKind::Dict) => free_dict(o.data.dict),
            Some(ApiObjectKind::LuaRef) => crate::upcalls::reovim_lua_free_ref(o.data.lua_ref),
            Some(ApiObjectKind::ScriptRef) => {
                if let Some((engine, id)) = crate::script::api_object::script_ref_parts(&o) {
                    crate::script::free_ref(engine, id);
                }
            }
            Some(
                ApiObjectKind::Nil
                | ApiObjectKind::Boolean
                | ApiObjectKind::Integer
                | ApiObjectKind::Float
                | ApiObjectKind::Buffer
                | ApiObjectKind::Window
                | ApiObjectKind::Tabpage,
            ) => {}
            None => std::process::abort(),
        }
    }
}
unsafe fn free_array(a: Array) {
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
pub unsafe fn free_dict(d: Dict) {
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
pub unsafe fn clear_error(e: *mut Error) {
    // SAFETY: Caller supplies a valid writable `Error` pointer.
    unsafe {
        if (*e).kind != -1 {
            allocation::reovim_xfree((*e).message.cast());
            (*e).message = ptr::null_mut();
            (*e).kind = -1;
        }
    }
}
pub unsafe fn copy_object(o: Object, arena: *mut Arena) -> Object {
    // SAFETY: `o` is a live `ApiObject` and `arena` is valid or null (heap allocation).
    unsafe {
        match ApiObjectKind::from_raw(o.kind) {
            Some(ApiObjectKind::String) => Object {
                kind: 4,
                data: ApiData {
                    string: copy_string(o.data.string, arena),
                },
            },
            Some(ApiObjectKind::Array) => Object {
                kind: 5,
                data: ApiData {
                    array: copy_array(o.data.array, arena),
                },
            },
            Some(ApiObjectKind::Dict) => Object {
                kind: 6,
                data: ApiData {
                    dict: copy_dict(o.data.dict, arena),
                },
            },
            Some(ApiObjectKind::LuaRef) => Object {
                kind: 7,
                data: ApiData {
                    lua_ref: crate::upcalls::reovim_lua_copy_ref(o.data.lua_ref),
                },
            },
            Some(ApiObjectKind::ScriptRef) => {
                match crate::script::api_object::script_ref_parts(&o) {
                    Some((engine, id)) => crate::script::api_object::script_ref_object(
                        engine,
                        crate::script::copy_ref(engine, id),
                    ),
                    None => o,
                }
            }
            Some(
                ApiObjectKind::Nil
                | ApiObjectKind::Boolean
                | ApiObjectKind::Integer
                | ApiObjectKind::Float
                | ApiObjectKind::Buffer
                | ApiObjectKind::Window
                | ApiObjectKind::Tabpage,
            ) => o,
            None => std::process::abort(),
        }
    }
}
pub unsafe fn copy_array(a: Array, arena: *mut Arena) -> Array {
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
pub unsafe fn copy_dict(d: Dict, arena: *mut Arena) -> Dict {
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
unsafe fn luarefs_object(o: Object) {
    // SAFETY: `o` is a live `ApiObject` whose Lua/script refs are caller-owned.
    unsafe {
        match ApiObjectKind::from_raw(o.kind) {
            Some(ApiObjectKind::LuaRef) => crate::upcalls::reovim_lua_free_ref(o.data.lua_ref),
            Some(ApiObjectKind::ScriptRef) => {
                if let Some((engine, id)) = crate::script::api_object::script_ref_parts(&o) {
                    crate::script::free_ref(engine, id);
                }
            }
            Some(ApiObjectKind::Array) => luarefs_array(o.data.array),
            Some(ApiObjectKind::Dict) => luarefs_dict(o.data.dict),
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
unsafe fn luarefs_dict(d: Dict) {
    // SAFETY: `d.items` has `d.size` initialized `Pair`s.
    unsafe {
        if d.size > 0 {
            for &pair in core::slice::from_raw_parts(d.items, d.size) {
                luarefs_object(pair.value);
            }
        }
    }
}
unsafe fn bool_object(o: Object, what: *const u8, nil_value: bool, err: *mut Error) -> bool {
    // SAFETY: `o` has a valid `ApiObjectKind` union tag, `what` is NUL-terminated, and `err` is writable.
    unsafe {
        match ApiObjectKind::from_raw(o.kind) {
            Some(ApiObjectKind::Boolean) => o.data.boolean,
            Some(ApiObjectKind::Integer) => o.data.integer != 0,
            Some(ApiObjectKind::Nil) => nil_value,
            _ => {
                expected(err, what, c"boolean".as_ptr().cast(), ptr::null());
                false
            }
        }
    }
}
unsafe fn hl_id(o: Object, what: *const u8, err: *mut Error) -> i32 {
    // SAFETY: `o` has a valid `ApiObjectKind` union tag, `what` is NUL-terminated, and `err` is writable.
    unsafe {
        match ApiObjectKind::from_raw(o.kind) {
            Some(ApiObjectKind::String) => {
                let s = o.data.string;
                if s.size == 0 {
                    0
                } else {
                    crate::highlight_group::reovim_syn_check_group(s.data, s.size)
                }
            }
            Some(ApiObjectKind::Integer) => {
                let id = o.data.integer as i32;
                if id >= 1
                    && id <= crate::highlight_group::boundary::reovim_group_highlight_num_groups()
                {
                    id
                } else {
                    0
                }
            }
            _ => {
                invalid(err, c"hl_group".as_ptr().cast(), what, 0, true);
                0
            }
        }
    }
}
unsafe fn key_error(err: *mut Error, key: String, lua_only: bool) {
    // SAFETY: `err` is writable and `key.data` is valid for `key.size` bytes.
    unsafe {
        let out = format_key_error(bounded(key.data, key.size), lua_only);
        set_error(err, 1, &out);
    }
}
unsafe fn dict_to_key(ret: *mut c_void, hash: Hash, d: Dict, err: *mut Error) -> bool {
    // SAFETY: `ret` points to a keydict struct matching `hash`'s `Key` descriptors, `d` has `d.size` initialized pairs, and `err` is writable.
    unsafe {
        let pairs = if d.size == 0 {
            &[]
        } else {
            core::slice::from_raw_parts(d.items, d.size)
        };
        for pair in pairs {
            let key = pair.key;
            let field = hash(key.data, key.size);
            if field.is_null() {
                key_error(err, key, false);
                return false;
            }
            let f = &*field;
            if f.optional >= 0 {
                *ret.cast::<u64>() |= 1u64 << f.optional;
            }
            let mem = ret.byte_add(f.offset);
            let v = pair.value;
            let v_kind = ApiObjectKind::from_raw(v.kind);
            match ApiObjectKind::from_raw(f.kind) {
                Some(ApiObjectKind::Nil) => mem.cast::<Object>().write(v),
                Some(ApiObjectKind::Integer) => {
                    if f.highlight {
                        let id = if v_kind == Some(ApiObjectKind::Nil) {
                            0
                        } else {
                            hl_id(v, key.data, err)
                        };
                        if (*err).kind != -1 {
                            return false;
                        }
                        mem.cast::<i64>().write(id as i64);
                    } else {
                        if v_kind != Some(ApiObjectKind::Integer) {
                            expected(err, f.name, typename(2), typename(v.kind));
                            return false;
                        }
                        mem.cast::<i64>().write(v.data.integer);
                    }
                }
                Some(ApiObjectKind::Float) => {
                    if v_kind == Some(ApiObjectKind::Integer) {
                        mem.cast::<f64>().write(v.data.integer as f64);
                    } else {
                        if v_kind != Some(ApiObjectKind::Float) {
                            expected(err, f.name, typename(3), typename(v.kind));
                            return false;
                        }
                        mem.cast::<f64>().write(v.data.floating);
                    }
                }
                Some(ApiObjectKind::Boolean) => {
                    let b = bool_object(v, f.name, false, err);
                    mem.cast::<bool>().write(b);
                    if (*err).kind != -1 {
                        return false;
                    }
                }
                Some(ApiObjectKind::String) => {
                    if v_kind != Some(ApiObjectKind::String) {
                        expected(err, f.name, typename(4), typename(v.kind));
                        return false;
                    }
                    mem.cast::<String>().write(v.data.string);
                }
                Some(ApiObjectKind::Array) => {
                    if v_kind != Some(ApiObjectKind::Array) {
                        expected(err, f.name, typename(5), typename(v.kind));
                        return false;
                    }
                    mem.cast::<Array>().write(v.data.array);
                }
                Some(ApiObjectKind::Dict) => {
                    if v_kind == Some(ApiObjectKind::Array) && v.data.array.size == 0 {
                        mem.cast::<Dict>().write(empty_dict());
                    } else if v_kind == Some(ApiObjectKind::Dict) {
                        mem.cast::<Dict>().write(v.data.dict);
                    } else {
                        expected(err, f.name, typename(6), typename(v.kind));
                        return false;
                    }
                }
                Some(ApiObjectKind::Buffer | ApiObjectKind::Window | ApiObjectKind::Tabpage) => {
                    if v_kind != Some(ApiObjectKind::Integer) && v.kind != f.kind {
                        expected(err, f.name, typename(f.kind), typename(v.kind));
                        return false;
                    }
                    mem.cast::<i32>().write(v.data.integer as i32);
                }
                Some(ApiObjectKind::LuaRef) => {
                    key_error(err, key, true);
                    return false;
                }
                _ => std::process::abort(),
            }
        }
        true
    }
}
unsafe fn key_to_dict(v: *mut c_void, table: *const Key, max: usize, arena: *mut Arena) -> Dict {
    // SAFETY: `v` points to a keydict struct matching the null-terminated `table`; `arena_dict` zero-initializes `max` slots.
    unsafe {
        let mut out = arena_dict(arena, max);
        let dst = if max == 0 {
            &mut []
        } else {
            core::slice::from_raw_parts_mut(out.items, max)
        };
        let mut i = 0;
        while !(*table.add(i)).name.is_null() {
            let f = &*table.add(i);
            i += 1;
            if f.optional >= 0 && *v.cast::<u64>() & (1u64 << f.optional) == 0 {
                continue;
            }
            let p = v.byte_add(f.offset);
            let o = match ApiObjectKind::from_raw(f.kind) {
                Some(ApiObjectKind::Nil) => p.cast::<Object>().read(),
                Some(ApiObjectKind::Boolean) => Object {
                    kind: 1,
                    data: ApiData {
                        boolean: p.cast::<bool>().read(),
                    },
                },
                Some(ApiObjectKind::Integer) => Object {
                    kind: 2,
                    data: ApiData {
                        integer: p.cast::<i64>().read(),
                    },
                },
                Some(ApiObjectKind::Float) => Object {
                    kind: 3,
                    data: ApiData {
                        floating: p.cast::<f64>().read(),
                    },
                },
                Some(ApiObjectKind::String) => Object {
                    kind: 4,
                    data: ApiData {
                        string: p.cast::<String>().read(),
                    },
                },
                Some(ApiObjectKind::Array) => Object {
                    kind: 5,
                    data: ApiData {
                        array: p.cast::<Array>().read(),
                    },
                },
                Some(ApiObjectKind::Dict) => Object {
                    kind: 6,
                    data: ApiData {
                        dict: p.cast::<Dict>().read(),
                    },
                },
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
unsafe fn luarefs_key(v: *mut c_void, table: *const Key) {
    // SAFETY: `v` points to a keydict struct matching the null-terminated `table`.
    unsafe {
        let mut i = 0;
        while !(*table.add(i)).name.is_null() {
            let f = &*table.add(i);
            i += 1;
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
unsafe fn try_enter(s: *mut TryState) {
    unsafe {
        ptr::write(
            s,
            TryState {
                exception: *helpers_hf::exception(),
                private_messages: ptr::null_mut(),
                messages: *helpers_hf::messages(),
                interrupted: i32::from(*helpers_hf::interrupted()),
                throwing: *helpers_hf::throwing(),
                rethrow: i32::from(reovim_base::editor_globals::need_rethrow()),
                emsg: *helpers_hf::emsg(),
            },
        );
        *helpers_hf::messages() = ptr::addr_of_mut!((*s).private_messages);
        *helpers_hf::exception() = ptr::null_mut();
        *helpers_hf::interrupted() = false;
        *helpers_hf::throwing() = false;
        reovim_base::editor_globals::set_need_rethrow(false);
        *helpers_hf::emsg() = 0;
        *helpers_hf::try_level() += 1;
    }
}
unsafe fn try_leave(s: *const TryState, err: *mut Error) {
    unsafe {
        assert!(*helpers_hf::try_level() > 0);
        *helpers_hf::try_level() -= 1;
        *helpers_hf::emsg() = 0;
        *helpers_hf::force_abort() = false;
        if *helpers_hf::interrupted() {
            if *helpers_hf::throwing() {
                crate::ex_eval::lifecycle::reovim_discard_current_exception();
            }
            set_error(err, 0, b"Keyboard interrupt");
            *helpers_hf::interrupted() = false;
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
        } else if *helpers_hf::throwing() || reovim_base::editor_globals::need_rethrow() {
            let exception = *helpers_hf::exception();
            let name = exception
                .byte_add(EXCEPT_THROW_NAME)
                .cast::<*const u8>()
                .read();
            let line = exception.byte_add(EXCEPT_THROW_LNUM).cast::<i32>().read();
            let value = exception.byte_add(EXCEPT_VALUE).cast::<*const u8>().read();
            let out = format_exception_error(bytes(name), line, bytes(value));
            set_error(err, 0, &out);
            crate::ex_eval::lifecycle::reovim_discard_current_exception();
        }
        *helpers_hf::messages() = (*s).messages;
        *helpers_hf::exception() = (*s).exception;
        *helpers_hf::interrupted() = (*s).interrupted != 0;
        *helpers_hf::throwing() = (*s).throwing;
        reovim_base::editor_globals::set_need_rethrow((*s).rethrow != 0);
        *helpers_hf::emsg() = (*s).emsg;
    }
}
pub unsafe fn find_buffer(handle: i32) -> *mut c_void {
    unsafe { maps::pmap_get_int(helpers_hf::buffer_handles(), handle) }
}

unsafe fn handle(id: i32, kind: HandleKind, err: *mut Error) -> *mut c_void {
    // SAFETY: Global handle maps/current pointers are live on the main thread and `err` is writable.
    unsafe {
        let (current, handles) = match kind {
            HandleKind::Buffer => (helpers_hf::current_buffer(), helpers_hf::buffer_handles()),
            HandleKind::Window => (helpers_hf::current_window(), helpers_hf::window_handles()),
            HandleKind::Tabpage => (helpers_hf::current_tab(), helpers_hf::tabpage_handles()),
        };
        if id == 0 {
            return *current;
        }
        let p = maps::pmap_get_int(handles, id);
        if p.is_null() {
            invalid(
                err,
                kind.error_label().as_ptr().cast(),
                ptr::null(),
                id as i64,
                false,
            );
        }
        p
    }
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
            ptr::addr_of_mut!((*item).value),
            arena,
            true,
        ))
    }
}

unsafe fn dict_get(d: *mut VimDict, key: String, arena: *mut Arena, err: *mut Error) -> Object {
    // SAFETY: `d` is a live `VimDict`, `key.data` is NUL-terminated, `arena` is caller-owned, and `err` is writable.
    unsafe {
        let item = value::reovim_tv_dict_find(d, key.data, key.size as isize);
        if item.is_null() {
            let out = format_key_not_found(bytes(key.data));
            set_error(err, 1, &out);
            return nil();
        }
        super::converter::vim_to_object(ptr::addr_of_mut!((*item).value), arena, true)
    }
}
unsafe fn writable(d: *mut VimDict, key: String, del: bool, err: *mut Error) -> *mut DictItem {
    // SAFETY: `d` is a live `VimDict`, `key.data` is NUL-terminated, and `err` is writable.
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
unsafe fn dict_set(
    d: *mut VimDict,
    key: String,
    o: Object,
    del: bool,
    retval: bool,
    arena: *mut Arena,
    err: *mut Error,
) -> Object {
    // SAFETY: `d` is a live `VimDict`, `key` is a valid `ApiString`, `arena` is caller-owned, and `err` is writable.
    unsafe {
        let mut ret = nil();
        let mut item = writable(d, key, del, err);
        if (*err).kind != -1 {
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
                    ret = super::converter::vim_to_object(
                        ptr::addr_of_mut!((*item).value),
                        arena,
                        false,
                    );
                }
                value::reovim_tv_dict_item_remove(d, item);
            }
        } else {
            let mut o = o;
            let mut tv = Value {
                kind: 0,
                lock: 0,
                data: Payload { number: 0 },
            };
            super::converter::object_to_vim(&mut o, &mut tv, false, err);
            let mut old = Value {
                kind: 0,
                lock: 0,
                data: Payload { number: 0 },
            };
            if item.is_null() {
                item = value::reovim_tv_dict_item_alloc_len(key.data, key.size);
                value::reovim_tv_dict_add(d, item);
            } else {
                if retval {
                    ret = super::converter::vim_to_object(
                        ptr::addr_of_mut!((*item).value),
                        arena,
                        false,
                    );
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
            object: Object {
                kind: 0,
                data: ApiData { integer: 0 },
            },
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

pub unsafe fn metadata() -> Object {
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

unsafe fn parse_message(chunks: Array, is_err: bool, err: *mut Error) -> Message {
    // SAFETY: `chunks.items` has `chunks.size` initialized `Object`s and `err` is writable.
    unsafe {
        let items = if chunks.size == 0 {
            &[]
        } else {
            core::slice::from_raw_parts(chunks.items, chunks.size)
        };
        let mut out = OwnedMessageChunks(Vec::with_capacity(items.len()));
        for &item in items {
            if ApiObjectKind::from_raw(item.kind) != Some(ApiObjectKind::Array) {
                expected(
                    err,
                    c"chunk".as_ptr().cast(),
                    typename(5),
                    typename(item.kind),
                );
                return Message {
                    size: 0,
                    capacity: 0,
                    items: ptr::null_mut(),
                };
            }
            let a = item.data.array;
            let parts = if a.size == 0 {
                &[]
            } else {
                core::slice::from_raw_parts(a.items, a.size)
            };
            if parts.is_empty()
                || parts.len() > 2
                || ApiObjectKind::from_raw(parts[0].kind) != Some(ApiObjectKind::String)
            {
                set_error(err, 1, b"Invalid chunk: expected Array with 1 or 2 Strings");
                return Message {
                    size: 0,
                    capacity: 0,
                    items: ptr::null_mut(),
                };
            }
            let text = copy_string(parts[0].data.string, ptr::null_mut());
            let highlight = if let Some(&hl_obj) = parts.get(1) {
                hl_id(hl_obj, c"text highlight".as_ptr().cast(), err)
            } else if is_err {
                HLF_E
            } else {
                0
            };
            out.0.push(Chunk { text, highlight });
        }
        let staged = mem::take(&mut out.0);
        if staged.is_empty() {
            return Message {
                size: 0,
                capacity: 0,
                items: ptr::null_mut(),
            };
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
unsafe fn mark(mut buf: *mut c_void, name: String, line: i64, col: i64, err: *mut Error) -> bool {
    // SAFETY: `buf` is null or a live `buf_T`, `name.data` has at least 1 byte, and `err` is writable.
    unsafe {
        if buf.is_null() {
            buf = *helpers_hf::current_buffer();
        }
        let buf_lines = buf.byte_add(B_ML_LINE_COUNT).cast::<i32>().read() as i64;
        let (deleting, line, col) =
            match validate_mark_coords(line, col, helpers_hf::max_column(), buf_lines) {
                Ok(coords) => coords,
                Err(field) => {
                    invalid(
                        err,
                        field.as_ptr().cast(),
                        c"out of range".as_ptr().cast(),
                        0,
                        false,
                    );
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
            buf.byte_add(B_HANDLE).cast::<i32>().read(),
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

unsafe fn stl(win: *mut c_void, bar: bool, id: i32) -> *const u8 {
    // SAFETY: Current window global and highlight group table are live.
    unsafe {
        if !win.is_null() && !bar && id > 0 {
            crate::highlight_group::boundary::reovim_group_syn_id2name(id)
        } else {
            default_statusline_hl_name(!win.is_null(), win == *helpers_hf::current_window(), bar)
                .as_ptr()
                .cast()
        }
    }
}
unsafe fn sctx(id: u64) -> ScriptContext {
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
unsafe fn set_formatted_error(err: *mut Error, kind: i32, fmt: *const u8, args: VaList<'_>) {
    unsafe {
        assert_ne!(kind, -1);
        let n = vsnprintf(ptr::null_mut(), 0, fmt, args.clone());
        assert!(n >= 0);
        let size = (n as usize + 1).min(1024 * 1024);
        (*err).message = allocation::reovim_xmalloc(size).cast();
        vsnprintf((*err).message, size, fmt, args);
        (*err).kind = kind;
    }
}
macro_rules! export {
    ($name:ident, $kernel:ident, ($($arg:ident: $ty:ty),*) -> $ret:ty) => {
        /// # Safety
        /// Host and arguments follow the original Native API's layout and ownership contract.
        #[allow(clippy::too_many_arguments)]
        #[unsafe(no_mangle)]
        pub unsafe extern "C" fn $name($($arg: $ty),*) -> $ret {
            unsafe { $kernel($($arg),*) }
        }
    };
    (entry $c_name:literal, $entry:ident, $helper:ident, $kernel:ident, ($($arg:ident: $ty:ty),*) -> $ret:ty) => {
        /// # Safety
        /// Host and arguments follow the original Native API's layout and ownership contract.
        #[allow(clippy::too_many_arguments)]
        pub(crate) unsafe fn $helper($($arg: $ty),*) -> $ret {
            unsafe { $kernel($($arg),*) }
        }
        /// # Safety
        /// Retains Neovim's C validation entry point contract.
        #[allow(clippy::too_many_arguments)]
        pub unsafe extern "C" fn $entry($($arg: $ty),*) -> $ret {
            unsafe { $kernel($($arg),*) }
        }
    };
}
macro_rules! export_c {
    ($name:ident, $kernel:ident, ($($arg:ident: $ty:ty),*) -> $ret:ty) => {
        /// # Safety
        /// Host and arguments follow the original Native API's layout and ownership contract.
        #[allow(clippy::too_many_arguments)]
        pub unsafe extern "C" fn $name($($arg: $ty),*) -> $ret {
            unsafe { $kernel($($arg),*) }
        }
    };
    (entry $c_name:literal, $entry:ident, $helper:ident, $kernel:ident, ($($arg:ident: $ty:ty),*) -> $ret:ty) => {
        /// # Safety
        /// Host and arguments follow the original Native API's layout and ownership contract.
        #[allow(clippy::too_many_arguments)]
        pub(crate) unsafe fn $helper($($arg: $ty),*) -> $ret {
            unsafe { $kernel($($arg),*) }
        }
        /// # Safety
        /// Retains Neovim's C validation entry point contract.
        #[allow(clippy::too_many_arguments)]
        #[unsafe(export_name = $c_name)]
        pub unsafe extern "C" fn $entry($($arg: $ty),*) -> $ret {
            unsafe { $kernel($($arg),*) }
        }
    };
}
export!(reovim_api_try_enter,try_enter,(s:*mut TryState)->());
export!(reovim_api_try_leave,try_leave,(s:*const TryState,err:*mut Error)->());
export!(reovim_api_dict_get_value,dict_get,(d:*mut VimDict,key:String,arena:*mut Arena,err:*mut Error)->Object);
export!(reovim_api_dict_check_writable,writable,(d:*mut VimDict,key:String,del:bool,err:*mut Error)->*mut DictItem);
export!(reovim_api_dict_set_var,dict_set,(d:*mut VimDict,key:String,o:Object,del:bool,retval:bool,arena:*mut Arena,err:*mut Error)->Object);
export!(reovim_api_cstr_to_string,cstr,(p:*const u8)->String);
export!(reovim_api_string_to_cstr,string_cstr,(s:String)->*mut u8);
export!(reovim_api_string_to_array,lines,(s:String,crlf:bool,arena:*mut Arena)->Array);
export!(reovim_api_normalize_index,normalize,(buf:*mut c_void,index:i64,end:bool,oob:*mut bool)->i64);
export!(reovim_api_buf_get_text,text,(buf:*mut c_void,lnum:i64,start:i64,end:i64,err:*mut Error)->String);
export!(reovim_api_arena_array,arena_array,(arena:*mut Arena,n:usize)->Array);
export_c!(reovim_api_arena_dict,arena_dict,(arena:*mut Arena,n:usize)->Dict);
export!(reovim_api_arena_string,arena_string,(arena:*mut Arena,s:String)->String);
export!(reovim_api_arena_take_arraybuilder,take_builder,(arena:*mut Arena,b:*mut Builder)->Array);
export!(reovim_api_api_free_object,free_object,(o:Object)->());
export!(reovim_api_api_free_array,free_array,(a:Array)->());
export!(reovim_api_api_clear_error,clear_error,(err:*mut Error)->());
export!(reovim_api_api_metadata,metadata,()->Object);
export!(reovim_api_copy_string,copy_string,(s:String,arena:*mut Arena)->String);
export!(reovim_api_copy_array,copy_array,(a:Array,arena:*mut Arena)->Array);
export!(reovim_api_copy_dict,copy_dict,(d:Dict,arena:*mut Arena)->Dict);
export!(reovim_api_copy_object,copy_object,(o:Object,arena:*mut Arena)->Object);
export!(reovim_api_api_object_to_bool,bool_object,(o:Object,what:*const u8,nil_value:bool,err:*mut Error)->bool);
export!(reovim_api_object_to_hl_id,hl_id,(o:Object,what:*const u8,err:*mut Error)->i32);
export!(reovim_api_parse_hl_msg,parse_message,(a:Array,is_err:bool,err:*mut Error)->Message);
export!(reovim_api_api_dict_to_keydict,dict_to_key,(v:*mut c_void,hash:Hash,d:Dict,err:*mut Error)->bool);
export!(reovim_api_set_mark,mark,(buf:*mut c_void,name:String,line:i64,col:i64,err:*mut Error)->bool);
export!(reovim_api_get_default_stl_hl,stl,(win:*mut c_void,bar:bool,id:i32)->*const u8);
export!(reovim_api_api_set_sctx,sctx,(id:u64)->ScriptContext);
export!(entry "api_err_invalid", entry_api_err_invalid, reovim_api_api_err_invalid, invalid, (err: *mut Error, name: *const u8, text: *const u8, n: i64, quote: bool) -> ());
export!(entry "api_err_exp", entry_api_err_exp, reovim_api_api_err_exp, expected, (err: *mut Error, name: *const u8, want: *const u8, actual: *const u8) -> ());
export!(entry "api_err_required", entry_api_err_required, reovim_api_api_err_required, required, (err: *mut Error, name: *const u8) -> ());
export!(entry "api_err_conflict", entry_api_err_conflict, reovim_api_api_err_conflict, conflict, (err: *mut Error, name: *const u8, other: *const u8) -> ());
export!(entry "check_string_array", entry_check_string_array, reovim_api_check_string_array, check_strings, (a: Array, name: *const u8, no_newline: bool, err: *mut Error) -> bool);
/// # Safety
/// Pointer is NULL or a readable NUL-terminated borrowed string.
pub use crate::script::api_object::borrowed as reovim_api_cstr_as_string;
/// # Safety
/// Follow the original Native bounded string contract.
pub use borrowed_n as reovim_api_cstrn_as_string;
/// # Safety
/// Kind is a valid Native ObjectType.
pub unsafe extern "C" fn reovim_api_api_typename(kind: i32) -> *const u8 {
    typename(kind)
}
macro_rules! handles {
    ($name:ident,$kind:expr) => {
        /// # Safety
        /// Host/current handle/error pointers follow the original Native API.
        pub unsafe fn $name(id: i32, e: *mut Error) -> *mut c_void {
            // SAFETY: Caller supplies a valid writable `Error` pointer.
            unsafe { handle(id, $kind, e) }
        }
    };
}
handles!(reovim_api_find_buffer_by_handle, HandleKind::Buffer);
handles!(reovim_api_find_window_by_handle, HandleKind::Window);
handles!(reovim_api_find_tab_by_handle, HandleKind::Tabpage);
/// # Safety
/// String owns a canonical Native heap allocation or NULL.
pub unsafe extern "C" fn reovim_api_api_free_string(s: String) {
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
macro_rules! entry{($symbol:literal,$name:ident,$kernel:ident,($($arg:ident:$ty:ty),*)->$ret:ty)=>{
 /// # Safety
 /// Retains Neovim's `api/private/helpers.c` C entry point contract.
 #[allow(clippy::too_many_arguments)]
 pub unsafe extern "C" fn $name($($arg:$ty),*)->$ret{unsafe{$kernel($($arg),*)}}
}}
macro_rules! entry_export{($symbol:literal,$name:ident,$kernel:ident,($($arg:ident:$ty:ty),*)->$ret:ty)=>{
 /// # Safety
 /// Retains Neovim's `api/private/helpers.c` C entry point contract.
 #[allow(clippy::too_many_arguments)]
 #[unsafe(export_name=$symbol)]pub unsafe extern "C" fn $name($($arg:$ty),*)->$ret{unsafe{$kernel($($arg),*)}}
}}
entry!("try_enter",entry_try_enter,try_enter,(s:*mut TryState)->());
entry!("try_leave",entry_try_leave,try_leave,(s:*const TryState,err:*mut Error)->());
entry!("dict_get_value",entry_dict_get_value,dict_get,(d:*mut VimDict,key:String,arena:*mut Arena,err:*mut Error)->Object);
entry!("dict_check_writable",entry_dict_check_writable,writable,(d:*mut VimDict,key:String,del:bool,err:*mut Error)->*mut DictItem);
entry_export!("dict_set_var",entry_dict_set_var,dict_set,(d:*mut VimDict,key:String,o:Object,del:bool,retval:bool,arena:*mut Arena,err:*mut Error)->Object);
entry!("cchar_to_string",entry_cchar_to_string,cchar,(c:u8)->String);
entry_export!("cstr_to_string",entry_cstr_to_string,cstr,(p:*const u8)->String);
entry!("string_to_cstr",entry_string_to_cstr,string_cstr,(s:String)->*mut u8);
entry_export!("cbuf_to_string",entry_cbuf_to_string,cbuf,(p:*const u8,n:usize)->String);
entry!("cstrn_to_string",entry_cstrn_to_string,cstrn,(p:*const u8,n:usize)->String);
entry_export!("string_to_array",entry_string_to_array,lines,(s:String,crlf:bool,arena:*mut Arena)->Array);
entry!("normalize_index",entry_normalize_index,normalize,(buf:*mut c_void,index:i64,end:bool,oob:*mut bool)->i64);
entry!("buf_get_text",entry_buf_get_text,text,(buf:*mut c_void,lnum:i64,start:i64,end:i64,err:*mut Error)->String);
entry_export!("arena_array",entry_arena_array,arena_array,(arena:*mut Arena,n:usize)->Array);
entry_export!("arena_dict",entry_arena_dict,arena_dict,(arena:*mut Arena,n:usize)->Dict);
entry_export!("arena_string",entry_arena_string,arena_string,(arena:*mut Arena,s:String)->String);
entry_export!("arena_take_arraybuilder",entry_arena_take_arraybuilder,take_builder,(arena:*mut Arena,b:*mut Builder)->Array);
entry_export!("api_free_object",entry_api_free_object,free_object,(o:Object)->());
entry_export!("api_free_array",entry_api_free_array,free_array,(a:Array)->());
entry_export!("api_free_dict",entry_api_free_dict,free_dict,(d:Dict)->());
entry_export!("api_clear_error",entry_api_clear_error,clear_error,(err:*mut Error)->());
entry_export!("api_metadata",entry_api_metadata,metadata,()->Object);
entry_export!("copy_string",entry_copy_string,copy_string,(s:String,arena:*mut Arena)->String);
entry_export!("copy_array",entry_copy_array,copy_array,(a:Array,arena:*mut Arena)->Array);
entry_export!("copy_dict",entry_copy_dict,copy_dict,(d:Dict,arena:*mut Arena)->Dict);
entry_export!("copy_object",entry_copy_object,copy_object,(o:Object,arena:*mut Arena)->Object);
entry!("api_object_to_bool",entry_api_object_to_bool,bool_object,(o:Object,what:*const u8,nil_value:bool,err:*mut Error)->bool);
entry!("object_to_hl_id",entry_object_to_hl_id,hl_id,(o:Object,what:*const u8,err:*mut Error)->i32);
entry!("parse_hl_msg",entry_parse_hl_msg,parse_message,(a:Array,is_err:bool,err:*mut Error)->Message);
entry_export!("api_dict_to_keydict",entry_api_dict_to_keydict,dict_to_key,(v:*mut c_void,hash:Hash,d:Dict,err:*mut Error)->bool);
entry!("api_keydict_to_dict",entry_api_keydict_to_dict,key_to_dict,(v:*mut c_void,table:*const Key,max:usize,arena:*mut Arena)->Dict);
entry!("api_luarefs_free_object",entry_api_luarefs_free_object,luarefs_object,(o:Object)->());
entry!("api_luarefs_free_keydict",entry_api_luarefs_free_keydict,luarefs_key,(v:*mut c_void,table:*const Key)->());
entry!("api_luarefs_free_array",entry_api_luarefs_free_array,luarefs_array,(a:Array)->());
entry!("api_luarefs_free_dict",entry_api_luarefs_free_dict,luarefs_dict,(d:Dict)->());
entry!("set_mark",entry_set_mark,mark,(buf:*mut c_void,name:String,line:i64,col:i64,err:*mut Error)->bool);
entry!("get_default_stl_hl",entry_get_default_stl_hl,stl,(win:*mut c_void,bar:bool,id:i32)->*const u8);
entry!("api_set_sctx",entry_api_set_sctx,sctx,(id:u64)->ScriptContext);
/// # Safety
/// Retains Neovim's `find_buffer_by_handle` C entry point contract; exported under the C name for
/// plugin `ffi.cdef` callers.
#[unsafe(export_name = "find_buffer_by_handle")]
pub unsafe extern "C" fn entry_find_buffer_by_handle(id: i32, e: *mut Error) -> *mut c_void {
    // SAFETY: Caller supplies a valid writable `Error` pointer.
    unsafe { handle(id, HandleKind::Buffer, e) }
}
/// # Safety
/// Retains Neovim's `find_window_by_handle` C entry point contract; exported under the C name for
/// plugin `ffi.cdef` callers (nvim-ufo, statuscol.nvim, snacks.nvim, nvim-bqf).
#[unsafe(export_name = "find_window_by_handle")]
pub unsafe extern "C" fn entry_find_window_by_handle(id: i32, e: *mut Error) -> *mut c_void {
    // SAFETY: Caller supplies a valid writable `Error` pointer.
    unsafe { handle(id, HandleKind::Window, e) }
}
/// # Safety
/// Retains Neovim's `find_tab_by_handle` C entry point contract.
pub unsafe extern "C" fn entry_find_tab_by_handle(id: i32, e: *mut Error) -> *mut c_void {
    // SAFETY: Caller supplies a valid writable `Error` pointer.
    unsafe { handle(id, HandleKind::Tabpage, e) }
}
/// # Safety
/// Retains Neovim's `cstr_as_string` C entry point contract.
pub use crate::script::api_object::borrowed as entry_cstr_as_string;
/// # Safety
/// Retains Neovim's `cstrn_as_string` C entry point contract.
pub use borrowed_n as entry_cstrn_as_string;
/// # Safety
/// Retains Neovim's `ga_take_string` C entry point contract.
pub use ga_take as entry_ga_take_string;
/// # Safety
/// Retains Neovim's `api_free_string` C entry point contract.
pub unsafe extern "C" fn entry_api_free_string(s: String) {
    unsafe { allocation::reovim_xfree(s.data.cast()) }
}
/// # Safety
/// Retains Neovim's `api_typename` C entry point contract.
pub unsafe extern "C" fn entry_api_typename(kind: i32) -> *const u8 {
    typename(kind)
}
/// # Safety
/// Retains Neovim's `api_metadata_raw` C entry point contract: the bytes are static.
pub unsafe extern "C" fn entry_api_metadata_raw() -> String {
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
    unsafe { set_formatted_error(err, kind, format, args) }
}

pub use free_dict as api_free_dict;
pub use reovim_api_api_clear_error as api_clear_error;
pub use reovim_api_api_free_object as api_free_object;
pub use reovim_api_api_free_string as api_free_string;

pub(crate) use reovim_api_dict_set_var as dict_set_var;

pub(crate) mod direct {
    pub(crate) use super::reovim_api_copy_string as copy_string;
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
}
