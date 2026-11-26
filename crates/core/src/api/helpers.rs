#![allow(unused_variables)]
//! API ownership, keysets, error state and borrowed editor handles.
pub(crate) const BUFFER_LINES: usize = 8;
pub(crate) const BUFFER_HANDLE: usize = 0;
use crate::lua::converter::executor::retired::reovim_lua_runtime_host;
use crate::runtime::retired::c_script_is_lua as script_is_lua;
use crate::{
    allocation::{self, AllocationHost, Arena},
    decoration::{
        ApiArray as Array, ApiData, ApiDict as Dict, ApiError as Error, ApiObject as Object,
        ApiPair as Pair, ApiString as String,
    },
    event::unpacker,
    garray::GArray,
    maps::{self, Map},
    value::{
        self, Dict as VimDict, DictItem, Payload, Value, ValueHost,
        decode::DecodeHost,
        expression::evaluator::{
            self, EvaluatorHost, parser::ScriptContext, userfunc::UserFunctionHost,
        },
    },
};
use core::{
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

#[repr(C)]
pub struct Host(pub u8);
#[allow(unused)]
pub(crate) mod helpers_hf {
    use super::*;
    #[inline(always)]
    pub(crate) fn allocation() -> *const AllocationHost {
        &raw const crate::foundations::memory_retired::reovim_allocation_host
    }
    #[inline(always)]
    pub(crate) fn values() -> *const ValueHost {
        &raw const crate::value::typval_retired::reovim_value_host
    }
    #[inline(always)]
    pub(crate) fn evaluator() -> *const EvaluatorHost {
        &raw const crate::value::expression::evaluator::vars::retired::reovim_evaluator_host
    }
    #[inline(always)]
    pub(crate) fn decode() -> *const DecodeHost {
        &raw const crate::value::decode::json::retired::reovim_decode_host
    }
    #[inline(always)]
    pub(crate) fn user() -> *const UserFunctionHost {
        &raw const crate::value::expression::evaluator::userfunc::retired::reovim_user_function_host
    }
    #[inline(always)]
    pub(crate) fn unpacker() -> *const unpacker::Host {
        &raw const crate::event::unpacker_retired::reovim_unpacker_host
    }
    #[inline(always)]
    pub(crate) fn storage() -> *const crate::storage::memline::Host {
        (&raw const crate::storage::memline::native::REOVIM_MEMLINE_HOST)
            .cast::<crate::storage::memline::Host>()
    }
    #[inline(always)]
    pub(crate) fn lua() -> *const crate::lua::converter::executor::RuntimeHost {
        &raw const reovim_lua_runtime_host
    }
    #[inline(always)]
    pub(crate) fn groups() -> *const crate::highlight_group::GroupHost {
        &raw const crate::highlight_group::retired::reovim_highlight_group_host
    }
    #[inline(always)]
    pub(crate) fn exceptions() -> *const crate::ex_eval::lifecycle::LifecycleHost {
        &raw const crate::ex_eval::retired::reovim_ex_lifecycle_host
    }
    #[inline(always)]
    pub(crate) fn marks() -> *const crate::value::marks::MarkHost {
        &raw const crate::value::marks::retired::reovim_mark_host
    }
    #[inline(always)]
    pub(crate) fn current_buffer() -> *mut *mut c_void {
        (&raw mut crate::startup::globals_retired::curbuf).cast::<*mut c_void>()
    }
    #[inline(always)]
    pub(crate) fn current_window() -> *mut *mut c_void {
        (&raw mut crate::startup::globals_retired::curwin).cast::<*mut c_void>()
    }
    #[inline(always)]
    pub(crate) fn current_tab() -> *mut *mut c_void {
        (&raw mut crate::startup::globals_retired::curtab).cast::<*mut c_void>()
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
        (&raw mut crate::startup::globals_retired::buffer_handles).cast::<Map>()
    }
    #[inline(always)]
    pub(crate) fn window_handles() -> *mut Map {
        (&raw mut crate::startup::globals_retired::window_handles).cast::<Map>()
    }
    #[inline(always)]
    pub(crate) fn tabpage_handles() -> *mut Map {
        (&raw mut crate::startup::globals_retired::tabpage_handles).cast::<Map>()
    }
    #[inline(always)]
    pub(crate) fn exception() -> *mut *mut c_void {
        (&raw mut crate::startup::globals_retired::current_exception).cast::<*mut c_void>()
    }
    #[inline(always)]
    pub(crate) fn messages() -> *mut *mut *mut c_void {
        (&raw mut crate::startup::globals_retired::msg_list).cast::<*mut *mut c_void>()
    }
    #[inline(always)]
    pub(crate) fn interrupted() -> *mut bool {
        (&raw mut crate::startup::globals_retired::got_int).cast::<bool>()
    }
    #[inline(always)]
    pub(crate) fn throwing() -> *mut bool {
        (&raw mut crate::startup::globals_retired::did_throw).cast::<bool>()
    }
    #[inline(always)]
    pub(crate) fn rethrow() -> *mut bool {
        (&raw mut crate::startup::globals_retired::need_rethrow).cast::<bool>()
    }
    #[inline(always)]
    pub(crate) fn emsg() -> *mut i32 {
        (&raw mut crate::startup::globals_retired::did_emsg).cast::<i32>()
    }
    #[inline(always)]
    pub(crate) fn force_abort() -> *mut bool {
        (&raw mut crate::startup::globals_retired::force_abort).cast::<bool>()
    }
    #[inline(always)]
    pub(crate) fn try_level() -> *mut i32 {
        (&raw mut crate::startup::globals_retired::trylevel).cast::<i32>()
    }
    #[inline(always)]
    pub(crate) fn script() -> *mut ScriptContext {
        (&raw mut crate::startup::globals_retired::current_sctx).cast::<ScriptContext>()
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
    pub(crate) fn metadata() -> *mut Object {
        &raw mut API_METADATA
    }
    #[inline(always)]
    pub(crate) fn metadata_memory() -> *mut *mut c_void {
        &raw mut API_METADATA_MEMORY
    }
    #[inline(always)]
    pub(crate) fn scratch() -> *mut u8 {
        (&raw mut crate::startup::globals_retired::IObuff).cast::<u8>()
    }
}

pub(crate) fn nil() -> Object {
    Object {
        kind: 0,
        data: ApiData { integer: 0 },
    }
}
pub(crate) fn empty_string() -> String {
    String {
        data: ptr::null_mut(),
        size: 0,
    }
}
pub(crate) fn empty_array() -> Array {
    Array {
        size: 0,
        capacity: 0,
        items: ptr::null_mut(),
    }
}
pub(crate) fn empty_dict() -> Dict {
    Dict {
        size: 0,
        capacity: 0,
        items: ptr::null_mut(),
    }
}
pub(crate) unsafe fn bytes<'a>(p: *const u8) -> &'a [u8] {
    unsafe { CStr::from_ptr(p.cast()).to_bytes() }
}
use crate::ffi::libc_ext::memchr;
unsafe fn bounded<'a>(p: *const u8, n: usize) -> &'a [u8] {
    unsafe {
        if n == 0 {
            return &[];
        }
        let all = core::slice::from_raw_parts(p, n);
        if *p == 0 {
            return &[];
        }
        if n == 1 {
            return all;
        }
        let end = memchr(p.add(1).cast(), 0, n - 1).cast::<u8>();
        let size = if end.is_null() {
            n
        } else {
            end.offset_from(p) as usize
        };
        &all[..size]
    }
}
pub(crate) unsafe fn set_error(h: &Host, err: *mut Error, kind: i32, message: &[u8]) {
    unsafe {
        assert_ne!(kind, -1);
        if err.is_null() {
            std::process::abort();
        }
        let n = message.len().min(1024 * 1024 - 1);
        (*err).message =
            allocation::reovim_xmemdupz(message.as_ptr().cast(), n, helpers_hf::allocation())
                .cast();
        (*err).kind = kind;
    }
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
pub(crate) unsafe fn invalid(
    h: &Host,
    err: *mut Error,
    name: *const u8,
    text: *const u8,
    n: i64,
    quote: bool,
) {
    unsafe {
        let name = bytes(name);
        let number = if text.is_null() {
            Some(n.to_string())
        } else {
            None
        };
        let value = if let Some(ref number) = number {
            number.as_bytes()
        } else {
            bytes(text)
        };
        let suffix = if text.is_null() || !value.is_empty() {
            2 + value.len() + if quote && !text.is_null() { 2 } else { 0 }
        } else {
            0
        };
        let mut out = Vec::with_capacity(8 + quoted_len(name) + suffix);
        out.extend_from_slice(b"Invalid ");
        append_quoted(&mut out, name);
        if suffix != 0 {
            out.extend_from_slice(b": ");
            if quote && !text.is_null() {
                out.push(b'\'');
            }
            out.extend_from_slice(value);
            if quote && !text.is_null() {
                out.push(b'\'');
            }
        }
        set_error(h, err, 1, &out);
    }
}
pub(crate) unsafe fn expected(
    h: &Host,
    err: *mut Error,
    name: *const u8,
    want: *const u8,
    actual: *const u8,
) {
    unsafe {
        let name = bytes(name);
        let want = bytes(want);
        let got = if actual.is_null() {
            &[][..]
        } else {
            bytes(actual)
        };
        let mut out = Vec::with_capacity(
            8 + quoted_len(name)
                + 11
                + want.len()
                + if actual.is_null() { 0 } else { 6 + got.len() },
        );
        out.extend_from_slice(b"Invalid ");
        append_quoted(&mut out, name);
        out.extend_from_slice(b": expected ");
        out.extend_from_slice(want);
        if !actual.is_null() {
            out.extend_from_slice(b", got ");
            out.extend_from_slice(got);
        }
        set_error(h, err, 1, &out);
    }
}
unsafe fn required(h: &Host, err: *mut Error, name: *const u8) {
    unsafe {
        let name = bytes(name);
        let mut out = Vec::with_capacity(10 + quoted_len(name));
        out.extend_from_slice(b"Required: ");
        append_quoted(&mut out, name);
        set_error(h, err, 1, &out);
    }
}
unsafe fn conflict(h: &Host, err: *mut Error, name: *const u8, other: *const u8) {
    unsafe {
        let name = bytes(name);
        let other = bytes(other);
        let mut out = Vec::with_capacity(11 + name.len() + 19 + quoted_len(other));
        out.extend_from_slice(b"Conflict: '");
        out.extend_from_slice(name);
        out.extend_from_slice(b"' not allowed with ");
        append_quoted(&mut out, other);
        set_error(h, err, 1, &out);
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
unsafe fn check_strings(
    h: &Host,
    arr: Array,
    name: *const u8,
    no_newline: bool,
    err: *mut Error,
) -> bool {
    unsafe {
        for i in 0..arr.size {
            let item = *arr.items.add(i);
            if item.kind != 4 {
                let name_bytes = bytes(name);
                let mut label = Vec::with_capacity(name_bytes.len() + 7);
                label.push(b'\'');
                label.extend_from_slice(name_bytes);
                label.extend_from_slice(b"' item");
                const { assert!(IOSIZE > 0) };
                let n = label.len().min(IOSIZE - 1);
                ptr::copy_nonoverlapping(label.as_ptr(), helpers_hf::scratch(), n);
                *helpers_hf::scratch().add(n) = 0;
                expected(
                    h,
                    err,
                    helpers_hf::scratch(),
                    typename(4),
                    typename(item.kind),
                );
                return false;
            }
            let s = item.data.string;
            if no_newline
                && s.size > 0
                && if s.size < 16 {
                    core::slice::from_raw_parts(s.data, s.size).contains(&b'\n')
                } else {
                    !memchr(s.data.cast(), i32::from(b'\n'), s.size).is_null()
                }
            {
                let name_bytes = bytes(name);
                let mut out =
                    Vec::with_capacity(1 + name_bytes.len() + b"' item contains newlines".len());
                out.push(b'\'');
                out.extend_from_slice(name_bytes);
                out.extend_from_slice(b"' item contains newlines");
                set_error(h, err, 1, &out);
                return false;
            }
        }
        true
    }
}
pub(crate) unsafe fn arena_array(h: &Host, arena: *mut Arena, n: usize) -> Array {
    unsafe {
        Array {
            size: 0,
            capacity: n,
            items: allocation::reovim_arena_alloc(
                arena,
                n * mem::size_of::<Object>(),
                true,
                helpers_hf::allocation(),
            )
            .cast(),
        }
    }
}
pub(crate) unsafe fn arena_dict(h: &Host, arena: *mut Arena, n: usize) -> Dict {
    unsafe {
        Dict {
            size: 0,
            capacity: n,
            items: allocation::reovim_arena_alloc(
                arena,
                n * mem::size_of::<Pair>(),
                true,
                helpers_hf::allocation(),
            )
            .cast(),
        }
    }
}
pub(crate) unsafe fn arena_string(h: &Host, arena: *mut Arena, s: String) -> String {
    unsafe {
        if s.size == 0 {
            String {
                data: if arena.is_null() {
                    allocation::reovim_xstrdup(c"".as_ptr().cast(), helpers_hf::allocation())
                } else {
                    c"".as_ptr().cast_mut().cast()
                },
                size: 0,
            }
        } else {
            String {
                data: allocation::reovim_arena_memdupz(
                    arena,
                    s.data.cast(),
                    s.size,
                    helpers_hf::allocation(),
                )
                .cast(),
                size: s.size,
            }
        }
    }
}
pub(crate) unsafe fn copy_string(h: &Host, s: String, arena: *mut Arena) -> String {
    unsafe {
        if s.data.is_null() {
            empty_string()
        } else {
            String {
                data: allocation::reovim_arena_memdupz(
                    arena,
                    s.data.cast(),
                    s.size,
                    helpers_hf::allocation(),
                )
                .cast(),
                size: s.size,
            }
        }
    }
}
unsafe fn cbuf(h: &Host, p: *const u8, n: usize) -> String {
    unsafe {
        String {
            data: allocation::reovim_xmemdupz(p.cast(), n, helpers_hf::allocation()).cast(),
            size: n,
        }
    }
}
unsafe fn cchar(h: &Host, c: u8) -> String {
    unsafe {
        let p = [c, 0];
        let mut s = cbuf(h, p.as_ptr(), 1);
        s.size = usize::from(c != 0);
        s
    }
}
unsafe fn cstr(h: &Host, p: *const u8) -> String {
    unsafe {
        if p.is_null() {
            empty_string()
        } else {
            cbuf(h, p, bytes(p).len())
        }
    }
}
pub(crate) unsafe fn borrowed(p: *const u8) -> String {
    unsafe {
        if p.is_null() {
            empty_string()
        } else {
            String {
                data: p.cast_mut(),
                size: bytes(p).len(),
            }
        }
    }
}
unsafe fn string_cstr(h: &Host, s: String) -> *mut u8 {
    unsafe { allocation::reovim_xstrndup(s.data, s.size, helpers_hf::allocation()) }
}
unsafe fn cstrn(h: &Host, p: *const u8, n: usize) -> String {
    unsafe { cbuf(h, p, bounded(p, n).len()) }
}
unsafe fn borrowed_n(p: *mut u8, n: usize) -> String {
    unsafe {
        String {
            data: p,
            size: bounded(p, n).len(),
        }
    }
}
unsafe fn ga_take(g: *mut GArray) -> String {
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
unsafe fn take_builder(h: &Host, arena: *mut Arena, b: *mut Builder) -> Array {
    unsafe {
        let mut result = arena_array(h, arena, (*b).array.size);
        result.size = (*b).array.size;
        if result.size > 0 {
            ptr::copy_nonoverlapping((*b).array.items, result.items, result.size);
        }
        if (*b).array.items != ptr::addr_of_mut!((*b).initial).cast() {
            allocation::reovim_xfree((*b).array.items.cast(), helpers_hf::allocation());
        }
        result
    }
}
unsafe fn lines(h: &Host, s: String, crlf: bool, arena: *mut Arena) -> Array {
    unsafe {
        let mut inline = [(0usize, 0usize); 16];
        let mut overflow = Vec::new();
        let mut count = 0;
        let mut push_span = |span| {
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
        };
        let mut i = 0;
        while i < s.size {
            let start = i;
            if crlf {
                while i < s.size && !matches!(*s.data.add(i), b'\n' | b'\r') {
                    i += 1;
                }
            } else {
                let end = crate::text::reovim_text_memscan(s.data.add(i), b'\n' as _, s.size - i);
                i = end.offset_from(s.data) as usize;
            }
            push_span((start, i - start));
            if i < s.size {
                if crlf && *s.data.add(i) == b'\r' && i + 1 < s.size && *s.data.add(i + 1) == b'\n'
                {
                    i += 1;
                }
                i += 1;
                if i == s.size {
                    push_span((i, 0));
                }
            }
        }
        let spans = if count <= inline.len() {
            &inline[..count]
        } else {
            overflow.as_slice()
        };
        let mut out = arena_array(h, arena, spans.len());
        for &(start, n) in spans {
            let text = if start == s.size {
                empty_string()
            } else {
                arena_string(
                    h,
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
unsafe fn normalize(_h: &Host, buf: *mut c_void, mut index: i64, end: bool, oob: *mut bool) -> i64 {
    unsafe {
        let count = buf.byte_add(B_ML_LINE_COUNT).cast::<i32>().read() as i64;
        assert!(count > 0);
        let max = count + i64::from(end) - 1;
        if index < 0 {
            index = max + index + 1;
        }
        if index > max {
            *oob = true;
            index = max;
        } else if index < 0 {
            *oob = true;
            index = 0;
        }
        index + 1
    }
}
unsafe fn text(
    h: &Host,
    buf: *mut c_void,
    lnum: i64,
    mut start: i64,
    mut end: i64,
    err: *mut Error,
) -> String {
    unsafe {
        if lnum >= helpers_hf::max_line() {
            set_error(h, err, 1, b"Invalid 'line index': out of range");
            return empty_string();
        }
        let p = crate::storage::memline::reovim_ml_get_buf(buf, lnum as i32, helpers_hf::storage());
        let n =
            crate::storage::memline::reovim_ml_get_length(buf, lnum as i32, helpers_hf::storage())
                as i64;
        if start < 0 {
            start = n + start + 1;
        }
        if end < 0 {
            end = n + end + 1;
        }
        start = start.clamp(0, n);
        end = end.clamp(0, n);
        if start > end {
            set_error(
                h,
                err,
                1,
                b"start_col must be less than or equal to end_col",
            );
            return empty_string();
        }
        String {
            data: p.add(start as usize),
            size: (end - start) as usize,
        }
    }
}
pub(crate) unsafe fn free_object(h: &Host, o: Object) {
    unsafe {
        match o.kind {
            4 => allocation::reovim_xfree(o.data.string.data.cast(), helpers_hf::allocation()),
            5 => free_array(h, o.data.array),
            6 => free_dict(h, o.data.dict),
            7 => crate::lua::converter::executor::reovim_lua_free_ref(
                o.data.lua_ref,
                helpers_hf::lua(),
            ),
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
unsafe fn free_array(h: &Host, a: Array) {
    unsafe {
        for i in 0..a.size {
            free_object(h, *a.items.add(i));
        }
        allocation::reovim_xfree(a.items.cast(), helpers_hf::allocation());
    }
}
unsafe fn free_dict(h: &Host, d: Dict) {
    unsafe {
        for i in 0..d.size {
            let p = *d.items.add(i);
            allocation::reovim_xfree(p.key.data.cast(), helpers_hf::allocation());
            free_object(h, p.value);
        }
        allocation::reovim_xfree(d.items.cast(), helpers_hf::allocation());
    }
}
unsafe fn clear_error(h: &Host, e: *mut Error) {
    unsafe {
        if (*e).kind != -1 {
            allocation::reovim_xfree((*e).message.cast(), helpers_hf::allocation());
            (*e).message = ptr::null_mut();
            (*e).kind = -1;
        }
    }
}
pub(crate) unsafe fn copy_object(h: &Host, o: Object, arena: *mut Arena) -> Object {
    unsafe {
        match o.kind {
            4 => Object {
                kind: 4,
                data: ApiData {
                    string: copy_string(h, o.data.string, arena),
                },
            },
            5 => Object {
                kind: 5,
                data: ApiData {
                    array: copy_array(h, o.data.array, arena),
                },
            },
            6 => Object {
                kind: 6,
                data: ApiData {
                    dict: copy_dict(h, o.data.dict, arena),
                },
            },
            7 => Object {
                kind: 7,
                data: ApiData {
                    lua_ref: crate::lua::converter::executor::reovim_lua_copy_ref(
                        o.data.lua_ref,
                        helpers_hf::lua(),
                    ),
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
unsafe fn copy_array(h: &Host, a: Array, arena: *mut Arena) -> Array {
    unsafe {
        let mut result = arena_array(h, arena, a.size);
        for i in 0..a.size {
            result
                .items
                .add(i)
                .write(copy_object(h, *a.items.add(i), arena));
            result.size += 1;
        }
        result
    }
}
unsafe fn copy_dict(h: &Host, d: Dict, arena: *mut Arena) -> Dict {
    unsafe {
        let mut result = arena_dict(h, arena, d.size);
        for i in 0..d.size {
            let p = *d.items.add(i);
            let key = copy_string(h, p.key, arena);
            result.items.add(i).write(Pair {
                key: borrowed(key.data),
                value: copy_object(h, p.value, arena),
            });
            result.size += 1;
        }
        result
    }
}
unsafe fn luarefs_object(h: &Host, o: Object) {
    unsafe {
        match o.kind {
            7 => crate::lua::converter::executor::reovim_lua_free_ref(
                o.data.lua_ref,
                helpers_hf::lua(),
            ),
            crate::script::api_object::SCRIPT_REF => {
                if let Some((engine, id)) = crate::script::api_object::script_ref_parts(&o) {
                    crate::script::free_ref(engine, id);
                }
            }
            5 => luarefs_array(h, o.data.array),
            6 => luarefs_dict(h, o.data.dict),
            _ => {}
        }
    }
}
unsafe fn luarefs_array(h: &Host, a: Array) {
    unsafe {
        for i in 0..a.size {
            luarefs_object(h, *a.items.add(i));
        }
    }
}
unsafe fn luarefs_dict(h: &Host, d: Dict) {
    unsafe {
        for i in 0..d.size {
            luarefs_object(h, (*d.items.add(i)).value);
        }
    }
}
unsafe fn bool_object(
    h: &Host,
    o: Object,
    what: *const u8,
    nil_value: bool,
    err: *mut Error,
) -> bool {
    unsafe {
        match o.kind {
            1 => o.data.boolean,
            2 => o.data.integer != 0,
            0 => nil_value,
            _ => {
                expected(h, err, what, c"boolean".as_ptr().cast(), ptr::null());
                false
            }
        }
    }
}
unsafe fn hl_id(h: &Host, o: Object, what: *const u8, err: *mut Error) -> i32 {
    unsafe {
        match o.kind {
            4 => {
                let s = o.data.string;
                if s.size == 0 {
                    0
                } else {
                    crate::highlight_group::reovim_syn_check_group(
                        s.data,
                        s.size,
                        helpers_hf::groups(),
                    )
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
                invalid(h, err, c"hl_group".as_ptr().cast(), what, 0, true);
                0
            }
        }
    }
}
unsafe fn key_error(h: &Host, err: *mut Error, key: String, lua_only: bool) {
    unsafe {
        let mut out = b"Invalid key: '".to_vec();
        out.extend_from_slice(bounded(key.data, key.size));
        out.extend_from_slice(if lua_only {
            b"' is only allowed from Lua"
        } else {
            b"'"
        });
        set_error(h, err, 1, &out);
    }
}
unsafe fn dict_to_key(h: &Host, ret: *mut c_void, hash: Hash, d: Dict, err: *mut Error) -> bool {
    unsafe {
        for i in 0..d.size {
            let pair = d.items.add(i);
            let key = (*pair).key;
            let field = hash(key.data, key.size);
            if field.is_null() {
                key_error(h, err, key, false);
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
                            hl_id(h, v, key.data, err)
                        };
                        if (*err).kind != -1 {
                            return false;
                        }
                        mem.cast::<i64>().write(id as i64);
                    } else {
                        if v.kind != 2 {
                            expected(h, err, f.name, typename(2), typename(v.kind));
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
                            expected(h, err, f.name, typename(3), typename(v.kind));
                            return false;
                        }
                        mem.cast::<f64>().write(v.data.floating);
                    }
                }
                1 => {
                    let b = bool_object(h, v, f.name, false, err);
                    mem.cast::<bool>().write(b);
                    if (*err).kind != -1 {
                        return false;
                    }
                }
                4 => {
                    if v.kind != 4 {
                        expected(h, err, f.name, typename(4), typename(v.kind));
                        return false;
                    }
                    mem.cast::<String>().write(v.data.string);
                }
                5 => {
                    if v.kind != 5 {
                        expected(h, err, f.name, typename(5), typename(v.kind));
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
                        expected(h, err, f.name, typename(6), typename(v.kind));
                        return false;
                    }
                }
                8..=10 => {
                    if v.kind != 2 && v.kind != f.kind {
                        expected(h, err, f.name, typename(f.kind), typename(v.kind));
                        return false;
                    }
                    mem.cast::<i32>().write(v.data.integer as i32);
                }
                7 => {
                    key_error(h, err, key, true);
                    return false;
                }
                _ => std::process::abort(),
            }
        }
        true
    }
}
unsafe fn key_to_dict(
    h: &Host,
    v: *mut c_void,
    table: *const Key,
    max: usize,
    arena: *mut Arena,
) -> Dict {
    unsafe {
        let mut out = arena_dict(h, arena, max);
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
unsafe fn luarefs_key(h: &Host, v: *mut c_void, table: *const Key) {
    unsafe {
        let mut i = 0;
        while !(*table.add(i)).name.is_null() {
            let f = &*table.add(i);
            i += 1;
            let p = v.byte_add(f.offset);
            match f.kind {
                0 => luarefs_object(h, p.cast::<Object>().read()),
                7 => crate::lua::converter::executor::reovim_lua_free_ref(
                    p.cast::<i32>().read(),
                    helpers_hf::lua(),
                ),
                6 => luarefs_dict(h, p.cast::<Dict>().read()),
                _ => {}
            }
        }
    }
}
unsafe fn try_enter(h: &Host, s: *mut TryState) {
    unsafe {
        ptr::write(
            s,
            TryState {
                exception: *helpers_hf::exception(),
                private_messages: ptr::null_mut(),
                messages: *helpers_hf::messages(),
                interrupted: i32::from(*helpers_hf::interrupted()),
                throwing: *helpers_hf::throwing(),
                rethrow: i32::from(*helpers_hf::rethrow()),
                emsg: *helpers_hf::emsg(),
            },
        );
        *helpers_hf::messages() = ptr::addr_of_mut!((*s).private_messages);
        *helpers_hf::exception() = ptr::null_mut();
        *helpers_hf::interrupted() = false;
        *helpers_hf::throwing() = false;
        *helpers_hf::rethrow() = false;
        *helpers_hf::emsg() = 0;
        *helpers_hf::try_level() += 1;
    }
}
unsafe fn try_leave(h: &Host, s: *const TryState, err: *mut Error) {
    unsafe {
        assert!(*helpers_hf::try_level() > 0);
        *helpers_hf::try_level() -= 1;
        *helpers_hf::emsg() = 0;
        *helpers_hf::force_abort() = false;
        if *helpers_hf::interrupted() {
            if *helpers_hf::throwing() {
                crate::ex_eval::lifecycle::reovim_discard_current_exception(
                    helpers_hf::exceptions(),
                );
            }
            set_error(h, err, 0, b"Keyboard interrupt");
            *helpers_hf::interrupted() = false;
        } else if !(*helpers_hf::messages()).is_null() && !(*(*helpers_hf::messages())).is_null() {
            let mut release = false;
            let p = crate::ex_eval::lifecycle::reovim_get_exception_string(
                *(*helpers_hf::messages()),
                1,
                ptr::null(),
                &mut release,
                helpers_hf::exceptions(),
            );
            set_error(h, err, 0, bytes(p));
            crate::ex_eval::reovim_free_global_msglist((*helpers_hf::exceptions()).primitive());
            if release {
                allocation::reovim_xfree(p.cast(), helpers_hf::allocation());
            }
        } else if *helpers_hf::throwing() || *helpers_hf::rethrow() {
            let exception = *helpers_hf::exception();
            let name = exception
                .byte_add(EXCEPT_THROW_NAME)
                .cast::<*const u8>()
                .read();
            let line = exception.byte_add(EXCEPT_THROW_LNUM).cast::<i32>().read();
            let value = exception.byte_add(EXCEPT_VALUE).cast::<*const u8>().read();
            let mut out = Vec::new();
            if *name != 0 {
                out.extend_from_slice(bytes(name));
                if line != 0 {
                    out.extend_from_slice(b", line ");
                    out.extend_from_slice(line.to_string().as_bytes());
                }
                out.extend_from_slice(b": ");
            }
            out.extend_from_slice(bytes(value));
            set_error(h, err, 0, &out);
            crate::ex_eval::lifecycle::reovim_discard_current_exception(helpers_hf::exceptions());
        }
        *helpers_hf::messages() = (*s).messages;
        *helpers_hf::exception() = (*s).exception;
        *helpers_hf::interrupted() = (*s).interrupted != 0;
        *helpers_hf::throwing() = (*s).throwing;
        *helpers_hf::rethrow() = (*s).rethrow != 0;
        *helpers_hf::emsg() = (*s).emsg;
    }
}
impl Host {
    pub(crate) unsafe fn find_buffer(&self, handle: i32) -> *mut c_void {
        unsafe { maps::pmap_get_int(helpers_hf::buffer_handles(), handle) }
    }
    pub(crate) unsafe fn find_window(&self, handle: i32) -> *mut c_void {
        unsafe { maps::pmap_get_int(helpers_hf::window_handles(), handle) }
    }
}

unsafe fn handle(h: &Host, id: i32, kind: i32, err: *mut Error) -> *mut c_void {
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
            invalid(h, err, name.as_ptr().cast(), ptr::null(), id as i64, false);
        }
        p
    }
}
unsafe fn dict_get(
    h: &Host,
    d: *mut VimDict,
    key: String,
    arena: *mut Arena,
    err: *mut Error,
) -> Object {
    unsafe {
        let item = value::reovim_tv_dict_find(helpers_hf::values(), d, key.data, key.size as isize);
        if item.is_null() {
            let mut out = b"Key not found: ".to_vec();
            out.extend_from_slice(bytes(key.data));
            set_error(h, err, 1, &out);
            return nil();
        }
        super::converter::vim_to_object(h, ptr::addr_of_mut!((*item).value), arena, true)
    }
}
unsafe fn writable(
    h: &Host,
    d: *mut VimDict,
    key: String,
    del: bool,
    err: *mut Error,
) -> *mut DictItem {
    unsafe {
        let item = value::reovim_tv_dict_find(helpers_hf::values(), d, key.data, key.size as isize);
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
                set_error(h, err, 0, &out);
            }
        } else if (*d).lock != 0 {
            set_error(h, err, 0, b"Dict is locked");
        } else if key.size == 0 {
            set_error(h, err, 1, b"Key name is empty");
        } else if key.size > i32::MAX as usize {
            set_error(h, err, 1, b"Key name is too long");
        }
        item
    }
}
#[allow(clippy::too_many_arguments)] // Original dictionary mutation ABI.
unsafe fn dict_set(
    h: &Host,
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
        let mut item = writable(h, d, key, del, err);
        if (*err).kind != -1 {
            return ret;
        }
        let watched = (*d).watchers.next != ptr::addr_of_mut!((*d).watchers);
        if del {
            if item.is_null() {
                let mut out = b"Key not found: ".to_vec();
                out.extend_from_slice(bytes(key.data));
                set_error(h, err, 1, &out);
            } else {
                if watched {
                    crate::value::typval_retired::entry_tv_dict_watcher_notify(
                        d,
                        key.data,
                        ptr::null_mut(),
                        ptr::addr_of_mut!((*item).value),
                    );
                }
                if retval {
                    ret = super::converter::vim_to_object(
                        h,
                        ptr::addr_of_mut!((*item).value),
                        arena,
                        false,
                    );
                }
                value::reovim_tv_dict_item_remove(helpers_hf::values(), d, item);
            }
        } else {
            let mut o = o;
            let mut tv = Value {
                kind: 0,
                lock: 0,
                data: Payload { number: 0 },
            };
            super::converter::object_to_vim(h, &mut o, &mut tv, false, err);
            let mut old = Value {
                kind: 0,
                lock: 0,
                data: Payload { number: 0 },
            };
            if item.is_null() {
                item =
                    value::reovim_tv_dict_item_alloc_len(helpers_hf::values(), key.data, key.size);
                value::reovim_tv_dict_add(helpers_hf::values(), d, item);
            } else {
                if retval {
                    ret = super::converter::vim_to_object(
                        h,
                        ptr::addr_of_mut!((*item).value),
                        arena,
                        false,
                    );
                }
                let mut type_error = false;
                if d == (*helpers_hf::evaluator()).vim_dict()
                    && !evaluator::reovim_before_set_vvar(
                        helpers_hf::evaluator(),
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
                        set_error(h, err, 1, &out);
                    }
                    return ret;
                }
                if watched {
                    value::reovim_tv_copy(
                        helpers_hf::values(),
                        ptr::addr_of!((*item).value),
                        &mut old,
                    );
                }
                crate::value::typval_retired::entry_tv_clear(ptr::addr_of_mut!((*item).value));
            }
            value::reovim_tv_copy(helpers_hf::values(), &tv, ptr::addr_of_mut!((*item).value));
            if watched {
                crate::value::typval_retired::entry_tv_dict_watcher_notify(
                    d, key.data, &mut tv, &mut old,
                );
                crate::value::typval_retired::entry_tv_clear(&mut old);
            }
            crate::value::typval_retired::entry_tv_clear(&mut tv);
        }
        ret
    }
}
unsafe fn metadata(h: &Host) -> Object {
    unsafe {
        if (*helpers_hf::metadata()).kind == 0 {
            let mut arena = Arena {
                block: ptr::null_mut(),
                position: 0,
                size: 0,
            };
            let mut err = Error {
                kind: -1,
                message: ptr::null_mut(),
            };
            *helpers_hf::metadata() = unpacker::reovim_unpack(
                helpers_hf::packed(),
                PACKED_API_METADATA.len(),
                &mut arena,
                &mut err,
                helpers_hf::unpacker(),
            );
            if err.kind != -1 || (*helpers_hf::metadata()).kind != 6 {
                std::process::abort();
            }
            *helpers_hf::metadata_memory() =
                allocation::reovim_arena_finish(&mut arena, helpers_hf::allocation()).cast();
        }
        *helpers_hf::metadata()
    }
}
unsafe fn free_message(h: &Host, m: &mut Message) {
    unsafe {
        for i in 0..m.size {
            allocation::reovim_xfree((*m.items.add(i)).text.data.cast(), helpers_hf::allocation());
        }
        allocation::reovim_xfree(m.items.cast(), helpers_hf::allocation());
        m.size = 0;
        m.capacity = 0;
        m.items = ptr::null_mut();
    }
}
unsafe fn parse_message(h: &Host, chunks: Array, is_err: bool, err: *mut Error) -> Message {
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
                    h,
                    err,
                    c"chunk".as_ptr().cast(),
                    typename(5),
                    typename(item.kind),
                );
                free_message(h, &mut out);
                return out;
            }
            let a = item.data.array;
            if a.size == 0 || a.size > 2 || (*a.items).kind != 4 {
                set_error(
                    h,
                    err,
                    1,
                    b"Invalid chunk: expected Array with 1 or 2 Strings",
                );
                free_message(h, &mut out);
                return out;
            }
            let text = copy_string(h, (*a.items).data.string, ptr::null_mut());
            let highlight = if a.size == 2 {
                hl_id(h, *a.items.add(1), c"text highlight".as_ptr().cast(), err)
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
                    helpers_hf::allocation(),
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
    h: &Host,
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
                    h,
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
                    h,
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
            helpers_hf::marks(),
        ) != 0;
        if !ok {
            let mut out = if deleting {
                b"Failed to delete named mark: ".to_vec()
            } else {
                b"Failed to set named mark: ".to_vec()
            };
            out.push(*name.data);
            set_error(h, err, 0, &out);
        }
        ok
    }
}
unsafe fn stl(h: &Host, win: *mut c_void, bar: bool, id: i32) -> *const u8 {
    unsafe {
        if win.is_null() {
            c"TabLineFill".as_ptr().cast()
        } else if bar {
            if win == *helpers_hf::current_window() {
                c"WinBar".as_ptr().cast()
            } else {
                c"WinBarNC".as_ptr().cast()
            }
        } else if id > 0 {
            crate::highlight_group::boundary::reovim_group_syn_id2name(id)
        } else if win == *helpers_hf::current_window() {
            c"StatusLine".as_ptr().cast()
        } else {
            c"StatusLineNC".as_ptr().cast()
        }
    }
}
unsafe fn sctx(h: &Host, id: u64) -> ScriptContext {
    unsafe {
        let old = *helpers_hf::script();
        if id != helpers_hf::internal_vim() {
            (*helpers_hf::script()).line = 0;
            if id == helpers_hf::internal_lua() {
                if !script_is_lua((*helpers_hf::script()).id) {
                    (*helpers_hf::script()).id = SID_LUA;
                }
            } else {
                (*helpers_hf::script()).id = SID_API_CLIENT;
                (*helpers_hf::script()).channel = id;
            }
        }
        old
    }
}
unsafe fn set_formatted_error(
    h: &Host,
    err: *mut Error,
    kind: i32,
    fmt: *const u8,
    args: VaList<'_>,
) {
    unsafe {
        assert_ne!(kind, -1);
        let n = vsnprintf(ptr::null_mut(), 0, fmt, args.clone());
        assert!(n >= 0);
        let size = (n as usize + 1).min(1024 * 1024);
        (*err).message = allocation::reovim_xmalloc(size, helpers_hf::allocation()).cast();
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
        pub unsafe extern "C" fn $name(h: *const Host, $($arg: $ty),*) -> $ret {
            unsafe { $kernel(&*h, $($arg),*) }
        }
    };
    (entry $c_name:literal, $entry:ident, $helper:ident, $kernel:ident, ($($arg:ident: $ty:ty),*) -> $ret:ty) => {
        /// # Safety
        /// Host and arguments follow the original Native API's layout and ownership contract.
        #[allow(clippy::too_many_arguments)]
        pub(crate) unsafe fn $helper(h: *const Host, $($arg: $ty),*) -> $ret {
            unsafe { $kernel(&*h, $($arg),*) }
        }
        /// # Safety
        /// Retains Neovim's C validation entry point contract.
        #[allow(clippy::too_many_arguments)]
        pub unsafe extern "C" fn $entry($($arg: $ty),*) -> $ret {
            unsafe { $kernel(&reovim_api_helpers_host, $($arg),*) }
        }
    };
}
macro_rules! export_c {
    ($name:ident, $kernel:ident, ($($arg:ident: $ty:ty),*) -> $ret:ty) => {
        /// # Safety
        /// Host and arguments follow the original Native API's layout and ownership contract.
        #[allow(clippy::too_many_arguments)]
        #[unsafe(no_mangle)]
        pub unsafe extern "C" fn $name(h: *const Host, $($arg: $ty),*) -> $ret {
            unsafe { $kernel(&*h, $($arg),*) }
        }
    };
    (entry $c_name:literal, $entry:ident, $helper:ident, $kernel:ident, ($($arg:ident: $ty:ty),*) -> $ret:ty) => {
        /// # Safety
        /// Host and arguments follow the original Native API's layout and ownership contract.
        #[allow(clippy::too_many_arguments)]
        pub(crate) unsafe fn $helper(h: *const Host, $($arg: $ty),*) -> $ret {
            unsafe { $kernel(&*h, $($arg),*) }
        }
        /// # Safety
        /// Retains Neovim's C validation entry point contract.
        #[allow(clippy::too_many_arguments)]
        #[unsafe(export_name = $c_name)]
        pub unsafe extern "C" fn $entry($($arg: $ty),*) -> $ret {
            unsafe { $kernel(&reovim_api_helpers_host, $($arg),*) }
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
/// Follow the original Native bounded string contract.
pub unsafe extern "C" fn reovim_api_cstrn_as_string(p: *mut u8, n: usize) -> String {
    unsafe { borrowed_n(p, n) }
}
/// # Safety
/// Pointer is NULL or a readable NUL-terminated borrowed string.
pub unsafe extern "C" fn reovim_api_cstr_as_string(p: *const u8) -> String {
    unsafe { borrowed(p) }
}
/// # Safety
/// Kind is a valid Native ObjectType.
pub unsafe extern "C" fn reovim_api_api_typename(kind: i32) -> *const u8 {
    typename(kind)
}
macro_rules! handles {
    ($name:ident,$kind:expr) => {
        /// # Safety
        /// Host/current handle/error pointers follow the original Native API.
        pub unsafe extern "C" fn $name(h: *const Host, id: i32, e: *mut Error) -> *mut c_void {
            unsafe { handle(&*h, id, $kind, e) }
        }
    };
}
handles!(reovim_api_find_buffer_by_handle, 0);
handles!(reovim_api_find_window_by_handle, 1);
handles!(reovim_api_find_tab_by_handle, 2);
/// # Safety
/// String owns a canonical Native heap allocation or NULL.
pub unsafe extern "C" fn reovim_api_api_free_string(h: *const Host, s: String) {
    unsafe {
        allocation::reovim_xfree(s.data.cast(), helpers_hf::allocation());
    }
}

/// # Safety
/// Arguments obey the original Native API layout and ownership.
pub unsafe extern "C" fn reovim_api_string_to_array_native(
    s: String,
    crlf: bool,
    arena: *mut Arena,
) -> Array {
    unsafe { lines(&reovim_api_helpers_host, s, crlf, arena) }
}

/// # Safety
/// Arguments obey the original Native API layout and ownership.
pub unsafe extern "C" fn reovim_api_api_free_object_native(o: Object) {
    unsafe { free_object(&reovim_api_helpers_host, o) }
}

/// # Safety
/// Arguments obey the original Native API layout and ownership.
pub unsafe extern "C" fn reovim_api_api_free_dict_native(d: Dict) {
    unsafe { free_dict(&reovim_api_helpers_host, d) }
}

/// # Safety
/// Arguments obey the original Native API layout and ownership.
pub unsafe extern "C" fn reovim_api_api_clear_error_native(err: *mut Error) {
    unsafe { clear_error(&reovim_api_helpers_host, err) }
}

/// # Safety
/// Arguments obey the original Native API layout and ownership.
pub unsafe extern "C" fn reovim_api_api_metadata_native() -> Object {
    unsafe { metadata(&reovim_api_helpers_host) }
}

/// # Safety
/// Arguments obey the original Native API layout and ownership.
pub unsafe extern "C" fn reovim_api_copy_array_native(a: Array, arena: *mut Arena) -> Array {
    unsafe { copy_array(&reovim_api_helpers_host, a, arena) }
}

/// # Safety
/// Arguments obey the original Native API layout and ownership.
pub unsafe extern "C" fn reovim_api_copy_dict_native(d: Dict, arena: *mut Arena) -> Dict {
    unsafe { copy_dict(&reovim_api_helpers_host, d, arena) }
}

/// # Safety
/// Arguments obey the original Native API layout and ownership.
pub unsafe extern "C" fn reovim_api_copy_object_native(o: Object, arena: *mut Arena) -> Object {
    unsafe { copy_object(&reovim_api_helpers_host, o, arena) }
}

// `api/private/helpers.c` is not compiled under REOVIM_RUST_CORE: its Host table, metadata
// state and C entry points live here.
const IOSIZE: usize = 1024 + 1;
static PACKED_API_METADATA: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/api_metadata.bin"));
static mut API_METADATA: Object = Object {
    kind: 0,
    data: ApiData { integer: 0 },
};
static mut API_METADATA_MEMORY: *mut c_void = ptr::null_mut();
use crate::ffi::libc_ext::vsnprintf;
#[allow(non_upper_case_globals)]
pub static reovim_api_helpers_host: Host = Host(0);
macro_rules! entry{($symbol:literal,$name:ident,$kernel:ident,($($arg:ident:$ty:ty),*)->$ret:ty)=>{
 /// # Safety
 /// Retains Neovim's `api/private/helpers.c` C entry point contract.
 #[allow(clippy::too_many_arguments)]
 pub unsafe extern "C" fn $name($($arg:$ty),*)->$ret{unsafe{$kernel(&reovim_api_helpers_host,$($arg),*)}}
}}
macro_rules! entry_export{($symbol:literal,$name:ident,$kernel:ident,($($arg:ident:$ty:ty),*)->$ret:ty)=>{
 /// # Safety
 /// Retains Neovim's `api/private/helpers.c` C entry point contract.
 #[allow(clippy::too_many_arguments)]
 #[unsafe(export_name=$symbol)]pub unsafe extern "C" fn $name($($arg:$ty),*)->$ret{unsafe{$kernel(&reovim_api_helpers_host,$($arg),*)}}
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
    unsafe { handle(&reovim_api_helpers_host, id, 0, e) }
}
/// # Safety
/// Retains Neovim's `find_window_by_handle` C entry point contract; exported under the C name for
/// plugin `ffi.cdef` callers (nvim-ufo, statuscol.nvim, snacks.nvim, nvim-bqf).
#[unsafe(export_name = "find_window_by_handle")]
pub unsafe extern "C" fn entry_find_window_by_handle(id: i32, e: *mut Error) -> *mut c_void {
    unsafe { handle(&reovim_api_helpers_host, id, 1, e) }
}
/// # Safety
/// Retains Neovim's `find_tab_by_handle` C entry point contract.
pub unsafe extern "C" fn entry_find_tab_by_handle(id: i32, e: *mut Error) -> *mut c_void {
    unsafe { handle(&reovim_api_helpers_host, id, 2, e) }
}
/// # Safety
/// Retains Neovim's `cstrn_as_string` C entry point contract.
pub unsafe extern "C" fn entry_cstrn_as_string(p: *mut u8, n: usize) -> String {
    unsafe { borrowed_n(p, n) }
}
/// # Safety
/// Retains Neovim's `cstr_as_string` C entry point contract.
#[unsafe(export_name = "cstr_as_string")]
pub unsafe extern "C" fn entry_cstr_as_string(p: *const u8) -> String {
    unsafe { borrowed(p) }
}
/// # Safety
/// Retains Neovim's `ga_take_string` C entry point contract.
pub unsafe extern "C" fn entry_ga_take_string(g: *mut GArray) -> String {
    unsafe { ga_take(g) }
}
/// # Safety
/// Retains Neovim's `api_free_string` C entry point contract.
pub unsafe extern "C" fn entry_api_free_string(s: String) {
    unsafe { allocation::reovim_xfree(s.data.cast(), helpers_hf::allocation()) }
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
#[unsafe(export_name = "api_set_error")]
pub unsafe extern "C" fn entry_api_set_error(
    err: *mut Error,
    kind: i32,
    format: *const u8,
    args: ...
) {
    unsafe { set_formatted_error(&reovim_api_helpers_host, err, kind, format, args) }
}

pub(crate) unsafe fn api_clear_error(err: *mut Error) {
    unsafe { reovim_api_api_clear_error(crate::host_tables::api_helpers(), err) }
}

pub(crate) unsafe fn api_free_dict(d: Dict) {
    unsafe { free_dict(&reovim_api_helpers_host, d) }
}

pub(crate) unsafe fn api_free_object(o: Object) {
    unsafe { reovim_api_api_free_object(crate::host_tables::api_helpers(), o) }
}

pub(crate) unsafe fn api_free_string(s: String) {
    unsafe { reovim_api_api_free_string(crate::host_tables::api_helpers(), s) }
}

#[allow(clippy::too_many_arguments)]
pub(crate) unsafe fn dict_set_var(
    d: *mut VimDict,
    key: String,
    value: Object,
    del: bool,
    retval: bool,
    arena: *mut Arena,
    err: *mut Error,
) -> Object {
    unsafe {
        reovim_api_dict_set_var(
            crate::host_tables::api_helpers(),
            d,
            key,
            value,
            del,
            retval,
            arena,
            err,
        )
    }
}

pub(crate) mod direct {
    use super::{Arena, String, reovim_api_copy_string};

    pub(crate) unsafe fn copy_string(s: String, arena: *mut Arena) -> String {
        unsafe { reovim_api_copy_string(crate::host_tables::api_helpers(), s, arena) }
    }
}
