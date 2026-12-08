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
pub(crate) fn typename(kind: i32) -> *const u8 {
    match kind {
        0 => c"nil",
        1 => c"Boolean",
        2 => c"Integer",
        3 => c"Float",
        4 => c"String",
        5 => c"Array",
        6 => c"Dict",
        7 | crate::script::api_object::SCRIPT_REF => c"Function",
        8 => c"Buffer",
        9 => c"Window",
        10 => c"Tabpage",
        _ => std::process::abort(),
    }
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

unsafe fn check_strings(arr: Array, name: *const u8, no_newline: bool, err: *mut Error) -> bool {
    // SAFETY: `arr.items` has `arr.size` initialized `Object`s, `name` is NUL-terminated, and `err` is writable.
    unsafe {
        for i in 0..arr.size {
            let item = *arr.items.add(i);
            if item.kind != 4 {
                let label = format_item_label(bytes(name));
                let out = format_expected_error(
                    &label,
                    bytes(typename(4)),
                    Some(bytes(typename(item.kind))),
                );
                set_error(err, 1, &out);
                return false;
            }
            let s = item.data.string;
            if no_newline
                && s.size > 0
                && core::slice::from_raw_parts(s.data, s.size).contains(&b'\n')
            {
                let out = format_newline_error(bytes(name));
                set_error(err, 1, &out);
                return false;
            }
        }
        true
    }
}
pub unsafe fn arena_array(arena: *mut Arena, n: usize) -> Array {
    unsafe {
        Array {
            size: 0,
            capacity: n,
            items: allocation::reovim_arena_alloc(arena, n * mem::size_of::<Object>(), true).cast(),
        }
    }
}
pub unsafe fn arena_dict(arena: *mut Arena, n: usize) -> Dict {
    unsafe {
        Dict {
            size: 0,
            capacity: n,
            items: allocation::reovim_arena_alloc(arena, n * mem::size_of::<Pair>(), true).cast(),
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
        for &(start, n) in spans {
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
            out.items.add(out.size).write(Object {
                kind: 4,
                data: ApiData { string: text },
            });
            out.size += 1;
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
    unsafe {
        match o.kind {
            4 => allocation::reovim_xfree(o.data.string.data.cast()),
            5 => free_array(o.data.array),
            6 => free_dict(o.data.dict),
            7 => crate::upcalls::reovim_lua_free_ref(o.data.lua_ref),
            crate::script::api_object::SCRIPT_REF => {
                if let Some((engine, id)) = crate::script::api_object::script_ref_parts(&o) {
                    crate::script::free_ref(engine, id);
                }
            }
            0..=3 | 8..=10 => {}
            _ => std::process::abort(),
        }
    }
}
unsafe fn free_array(a: Array) {
    unsafe {
        for i in 0..a.size {
            free_object(*a.items.add(i));
        }
        allocation::reovim_xfree(a.items.cast());
    }
}
pub unsafe fn free_dict(d: Dict) {
    unsafe {
        for i in 0..d.size {
            let p = *d.items.add(i);
            allocation::reovim_xfree(p.key.data.cast());
            free_object(p.value);
        }
        allocation::reovim_xfree(d.items.cast());
    }
}
pub unsafe fn clear_error(e: *mut Error) {
    unsafe {
        if (*e).kind != -1 {
            allocation::reovim_xfree((*e).message.cast());
            (*e).message = ptr::null_mut();
            (*e).kind = -1;
        }
    }
}
pub unsafe fn copy_object(o: Object, arena: *mut Arena) -> Object {
    unsafe {
        match o.kind {
            4 => Object {
                kind: 4,
                data: ApiData {
                    string: copy_string(o.data.string, arena),
                },
            },
            5 => Object {
                kind: 5,
                data: ApiData {
                    array: copy_array(o.data.array, arena),
                },
            },
            6 => Object {
                kind: 6,
                data: ApiData {
                    dict: copy_dict(o.data.dict, arena),
                },
            },
            7 => Object {
                kind: 7,
                data: ApiData {
                    lua_ref: crate::upcalls::reovim_lua_copy_ref(o.data.lua_ref),
                },
            },
            crate::script::api_object::SCRIPT_REF => {
                match crate::script::api_object::script_ref_parts(&o) {
                    Some((engine, id)) => crate::script::api_object::script_ref_object(
                        engine,
                        crate::script::copy_ref(engine, id),
                    ),
                    None => o,
                }
            }
            0..=3 | 8..=10 => o,
            _ => std::process::abort(),
        }
    }
}
pub unsafe fn copy_array(a: Array, arena: *mut Arena) -> Array {
    unsafe {
        let mut result = arena_array(arena, a.size);
        for i in 0..a.size {
            result
                .items
                .add(i)
                .write(copy_object(*a.items.add(i), arena));
            result.size += 1;
        }
        result
    }
}
pub unsafe fn copy_dict(d: Dict, arena: *mut Arena) -> Dict {
    unsafe {
        let mut result = arena_dict(arena, d.size);
        for i in 0..d.size {
            let p = *d.items.add(i);
            let key = copy_string(p.key, arena);
            result.items.add(i).write(Pair {
                key: borrowed(key.data),
                value: copy_object(p.value, arena),
            });
            result.size += 1;
        }
        result
    }
}
unsafe fn luarefs_object(o: Object) {
    unsafe {
        match o.kind {
            7 => crate::upcalls::reovim_lua_free_ref(o.data.lua_ref),
            crate::script::api_object::SCRIPT_REF => {
                if let Some((engine, id)) = crate::script::api_object::script_ref_parts(&o) {
                    crate::script::free_ref(engine, id);
                }
            }
            5 => luarefs_array(o.data.array),
            6 => luarefs_dict(o.data.dict),
            _ => {}
        }
    }
}
unsafe fn luarefs_array(a: Array) {
    unsafe {
        for i in 0..a.size {
            luarefs_object(*a.items.add(i));
        }
    }
}
unsafe fn luarefs_dict(d: Dict) {
    unsafe {
        for i in 0..d.size {
            luarefs_object((*d.items.add(i)).value);
        }
    }
}
unsafe fn bool_object(o: Object, what: *const u8, nil_value: bool, err: *mut Error) -> bool {
    unsafe {
        match o.kind {
            1 => o.data.boolean,
            2 => o.data.integer != 0,
            0 => nil_value,
            _ => {
                expected(err, what, c"boolean".as_ptr().cast(), ptr::null());
                false
            }
        }
    }
}
unsafe fn hl_id(o: Object, what: *const u8, err: *mut Error) -> i32 {
    unsafe {
        match o.kind {
            4 => {
                let s = o.data.string;
                if s.size == 0 {
                    0
                } else {
                    crate::highlight_group::reovim_syn_check_group(s.data, s.size)
                }
            }
            2 => {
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
    unsafe {
        let mut out = b"Invalid key: '".to_vec();
        out.extend_from_slice(bounded(key.data, key.size));
        out.extend_from_slice(if lua_only {
            b"' is only allowed from Lua"
        } else {
            b"'"
        });
        set_error(err, 1, &out);
    }
}
unsafe fn dict_to_key(ret: *mut c_void, hash: Hash, d: Dict, err: *mut Error) -> bool {
    unsafe {
        for i in 0..d.size {
            let pair = d.items.add(i);
            let key = (*pair).key;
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
            let v = (*pair).value;
            match f.kind {
                0 => mem.cast::<Object>().write(v),
                2 => {
                    if f.highlight {
                        let id = if v.kind == 0 {
                            0
                        } else {
                            hl_id(v, key.data, err)
                        };
                        if (*err).kind != -1 {
                            return false;
                        }
                        mem.cast::<i64>().write(id as i64);
                    } else {
                        if v.kind != 2 {
                            expected(err, f.name, typename(2), typename(v.kind));
                            return false;
                        }
                        mem.cast::<i64>().write(v.data.integer);
                    }
                }
                3 => {
                    if v.kind == 2 {
                        mem.cast::<f64>().write(v.data.integer as f64);
                    } else {
                        if v.kind != 3 {
                            expected(err, f.name, typename(3), typename(v.kind));
                            return false;
                        }
                        mem.cast::<f64>().write(v.data.floating);
                    }
                }
                1 => {
                    let b = bool_object(v, f.name, false, err);
                    mem.cast::<bool>().write(b);
                    if (*err).kind != -1 {
                        return false;
                    }
                }
                4 => {
                    if v.kind != 4 {
                        expected(err, f.name, typename(4), typename(v.kind));
                        return false;
                    }
                    mem.cast::<String>().write(v.data.string);
                }
                5 => {
                    if v.kind != 5 {
                        expected(err, f.name, typename(5), typename(v.kind));
                        return false;
                    }
                    mem.cast::<Array>().write(v.data.array);
                }
                6 => {
                    if v.kind == 5 && v.data.array.size == 0 {
                        mem.cast::<Dict>().write(empty_dict());
                    } else if v.kind == 6 {
                        mem.cast::<Dict>().write(v.data.dict);
                    } else {
                        expected(err, f.name, typename(6), typename(v.kind));
                        return false;
                    }
                }
                8..=10 => {
                    if v.kind != 2 && v.kind != f.kind {
                        expected(err, f.name, typename(f.kind), typename(v.kind));
                        return false;
                    }
                    mem.cast::<i32>().write(v.data.integer as i32);
                }
                7 => {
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
    unsafe {
        let mut out = arena_dict(arena, max);
        let mut i = 0;
        while !(*table.add(i)).name.is_null() {
            let f = &*table.add(i);
            i += 1;
            if f.optional >= 0 && *v.cast::<u64>() & (1u64 << f.optional) == 0 {
                continue;
            }
            let p = v.byte_add(f.offset);
            let o = match f.kind {
                0 => p.cast::<Object>().read(),
                1 => Object {
                    kind: 1,
                    data: ApiData {
                        boolean: p.cast::<bool>().read(),
                    },
                },
                2 => Object {
                    kind: 2,
                    data: ApiData {
                        integer: p.cast::<i64>().read(),
                    },
                },
                3 => Object {
                    kind: 3,
                    data: ApiData {
                        floating: p.cast::<f64>().read(),
                    },
                },
                4 => Object {
                    kind: 4,
                    data: ApiData {
                        string: p.cast::<String>().read(),
                    },
                },
                5 => Object {
                    kind: 5,
                    data: ApiData {
                        array: p.cast::<Array>().read(),
                    },
                },
                6 => Object {
                    kind: 6,
                    data: ApiData {
                        dict: p.cast::<Dict>().read(),
                    },
                },
                8..=10 => Object {
                    kind: f.kind,
                    data: ApiData {
                        integer: p.cast::<i32>().read() as i64,
                    },
                },
                7 => nil(),
                _ => std::process::abort(),
            };
            out.items.add(out.size).write(Pair {
                key: borrowed(f.name),
                value: o,
            });
            out.size += 1;
        }
        out
    }
}
unsafe fn luarefs_key(v: *mut c_void, table: *const Key) {
    unsafe {
        let mut i = 0;
        while !(*table.add(i)).name.is_null() {
            let f = &*table.add(i);
            i += 1;
            let p = v.byte_add(f.offset);
            match f.kind {
                0 => luarefs_object(p.cast::<Object>().read()),
                7 => crate::upcalls::reovim_lua_free_ref(p.cast::<i32>().read()),
                6 => luarefs_dict(p.cast::<Dict>().read()),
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

unsafe fn handle(id: i32, kind: i32, err: *mut Error) -> *mut c_void {
    unsafe {
        let (current, handles, name) = match kind {
            0 => (
                helpers_hf::current_buffer(),
                helpers_hf::buffer_handles(),
                c"buffer id",
            ),
            1 => (
                helpers_hf::current_window(),
                helpers_hf::window_handles(),
                c"window id",
            ),
            _ => (
                helpers_hf::current_tab(),
                helpers_hf::tabpage_handles(),
                c"tabpage id",
            ),
        };
        if id == 0 {
            return *current;
        }
        let p = maps::pmap_get_int(handles, id);
        if p.is_null() {
            invalid(err, name.as_ptr().cast(), ptr::null(), id as i64, false);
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
    unsafe {
        let item = value::reovim_tv_dict_find(d, key.data, key.size as isize);
        if item.is_null() {
            let mut out = b"Key not found: ".to_vec();
            out.extend_from_slice(bytes(key.data));
            set_error(err, 1, &out);
            return nil();
        }
        super::converter::vim_to_object(ptr::addr_of_mut!((*item).value), arena, true)
    }
}
unsafe fn writable(d: *mut VimDict, key: String, del: bool, err: *mut Error) -> *mut DictItem {
    unsafe {
        let item = value::reovim_tv_dict_find(d, key.data, key.size as isize);
        let mut prefix = None;
        if !item.is_null() {
            let flags = (*item).flags;
            if flags & 1 != 0 {
                prefix = Some(b"Key is read-only: ".as_slice());
            } else if flags & 8 != 0 {
                prefix = Some(b"Key is locked: ".as_slice());
            } else if del && flags & 4 != 0 {
                prefix = Some(b"Key is fixed: ".as_slice());
            }
            if let Some(prefix) = prefix {
                let mut out = prefix.to_vec();
                out.extend_from_slice(bytes(key.data));
                set_error(err, 0, &out);
            }
        } else if (*d).lock != 0 {
            set_error(err, 0, b"Dict is locked");
        } else if key.size == 0 {
            set_error(err, 1, b"Key name is empty");
        } else if key.size > i32::MAX as usize {
            set_error(err, 1, b"Key name is too long");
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
    unsafe {
        let mut ret = nil();
        let mut item = writable(d, key, del, err);
        if (*err).kind != -1 {
            return ret;
        }
        let watched = (*d).watchers.next != ptr::addr_of_mut!((*d).watchers);
        if del {
            if item.is_null() {
                let mut out = b"Key not found: ".to_vec();
                out.extend_from_slice(bytes(key.data));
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
                        let mut out = b"Setting v:".to_vec();
                        out.extend_from_slice(bytes(key.data));
                        out.extend_from_slice(b" to value with wrong type");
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
unsafe fn free_message(m: &mut Message) {
    unsafe {
        for i in 0..m.size {
            allocation::reovim_xfree((*m.items.add(i)).text.data.cast());
        }
        allocation::reovim_xfree(m.items.cast());
        m.size = 0;
        m.capacity = 0;
        m.items = ptr::null_mut();
    }
}
unsafe fn parse_message(chunks: Array, is_err: bool, err: *mut Error) -> Message {
    unsafe {
        let mut out = Message {
            size: 0,
            capacity: 0,
            items: ptr::null_mut(),
        };
        for i in 0..chunks.size {
            let item = *chunks.items.add(i);
            if item.kind != 5 {
                expected(
                    err,
                    c"chunk".as_ptr().cast(),
                    typename(5),
                    typename(item.kind),
                );
                free_message(&mut out);
                return out;
            }
            let a = item.data.array;
            if a.size == 0 || a.size > 2 || (*a.items).kind != 4 {
                set_error(err, 1, b"Invalid chunk: expected Array with 1 or 2 Strings");
                free_message(&mut out);
                return out;
            }
            let text = copy_string((*a.items).data.string, ptr::null_mut());
            let highlight = if a.size == 2 {
                hl_id(*a.items.add(1), c"text highlight".as_ptr().cast(), err)
            } else if is_err {
                HLF_E
            } else {
                0
            };
            if out.size == out.capacity {
                out.capacity = if out.capacity == 0 {
                    2
                } else {
                    out.capacity * 2
                };
                out.items = allocation::reovim_xrealloc(
                    out.items.cast(),
                    out.capacity * mem::size_of::<Chunk>(),
                )
                .cast();
            }
            out.items.add(out.size).write(Chunk { text, highlight });
            out.size += 1;
        }
        out
    }
}
unsafe fn mark(
    mut buf: *mut c_void,
    name: String,
    line: i64,
    mut col: i64,
    err: *mut Error,
) -> bool {
    unsafe {
        if buf.is_null() {
            buf = *helpers_hf::current_buffer();
        }
        let deleting = line == 0;
        if deleting {
            col = 0;
        } else {
            if col > helpers_hf::max_column() {
                invalid(
                    err,
                    c"column".as_ptr().cast(),
                    c"out of range".as_ptr().cast(),
                    0,
                    false,
                );
                return false;
            }
            let lines = buf.byte_add(B_ML_LINE_COUNT).cast::<i32>().read() as i64;
            if line < 1 || line > lines {
                invalid(
                    err,
                    c"line".as_ptr().cast(),
                    c"out of range".as_ptr().cast(),
                    0,
                    false,
                );
                return false;
            }
        }
        assert!((i32::MIN as i64..=i32::MAX as i64).contains(&line));
        let mut position = crate::value::mbyte::Position {
            line: line as i32,
            col: col as i32,
            extra: 0,
        };
        let ok = crate::value::marks::reovim_setmark_pos(
            *name.data as i32,
            &mut position,
            buf.byte_add(B_HANDLE).cast::<i32>().read(),
            ptr::null_mut(),
        ) != 0;
        if !ok {
            let mut out = if deleting {
                b"Failed to delete named mark: ".to_vec()
            } else {
                b"Failed to set named mark: ".to_vec()
            };
            out.push(*name.data);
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
            unsafe { handle(id, $kind, e) }
        }
    };
}
handles!(reovim_api_find_buffer_by_handle, 0);
handles!(reovim_api_find_window_by_handle, 1);
handles!(reovim_api_find_tab_by_handle, 2);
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
    unsafe { handle(id, 0, e) }
}
/// # Safety
/// Retains Neovim's `find_window_by_handle` C entry point contract; exported under the C name for
/// plugin `ffi.cdef` callers (nvim-ufo, statuscol.nvim, snacks.nvim, nvim-bqf).
#[unsafe(export_name = "find_window_by_handle")]
pub unsafe extern "C" fn entry_find_window_by_handle(id: i32, e: *mut Error) -> *mut c_void {
    unsafe { handle(id, 1, e) }
}
/// # Safety
/// Retains Neovim's `find_tab_by_handle` C entry point contract.
pub unsafe extern "C" fn entry_find_tab_by_handle(id: i32, e: *mut Error) -> *mut c_void {
    unsafe { handle(id, 2, e) }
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
}
