//! API ownership, keysets, error state and borrowed editor handles.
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
#[repr(C)]
pub struct Host {
    pub allocation: *const AllocationHost,
    pub values: *const ValueHost,
    pub evaluator: *const EvaluatorHost,
    pub decode: *const DecodeHost,
    pub user: *const UserFunctionHost,
    pub unpacker: *const unpacker::Host,
    pub storage: *const crate::storage::memline::Host,
    pub lua: *const crate::lua::converter::executor::RuntimeHost,
    pub groups: *const crate::highlight_group::boundary::BoundaryHost,
    pub exceptions: *const crate::ex_eval::lifecycle::LifecycleHost,
    pub marks: *const crate::value::marks::MarkHost,
    pub current_buffer: *mut *mut c_void,
    pub current_window: *mut *mut c_void,
    pub current_tab: *mut *mut c_void,
    pub buffer_lines: usize,
    pub buffer_handle: usize,
    pub max_line: i64,
    pub max_column: i64,
    pub buffer_handles: *mut Map,
    pub window_handles: *mut Map,
    pub tabpage_handles: *mut Map,
    pub error_highlight: i32,
    pub exception: *mut *mut c_void,
    pub messages: *mut *mut *mut c_void,
    pub interrupted: *mut bool,
    pub throwing: *mut bool,
    pub rethrow: *mut bool,
    pub emsg: *mut i32,
    pub force_abort: *mut bool,
    pub try_level: *mut i32,
    pub exception_name: usize,
    pub exception_line: usize,
    pub exception_value: usize,
    pub script: *mut ScriptContext,
    pub internal_vim: u64,
    pub internal_lua: u64,
    pub sid_lua: i32,
    pub sid_api: i32,
    pub script_is_lua: unsafe extern "C" fn(i32) -> bool,
    pub packed: *const u8,
    pub packed_size: usize,
    pub metadata: *mut Object,
    pub metadata_memory: *mut *mut c_void,
    pub format: unsafe extern "C" fn(*mut u8, usize, *const u8, *mut c_void) -> i32,
    pub scratch: *mut u8,
    pub scratch_size: usize,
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
unsafe extern "C" {
    fn memchr(data: *const c_void, byte: i32, length: usize) -> *mut c_void;
}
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
            allocation::reovim_xmemdupz(message.as_ptr().cast(), n, h.allocation).cast();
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
        7 => c"Function",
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
                assert!(h.scratch_size > 0);
                let n = label.len().min(h.scratch_size - 1);
                ptr::copy_nonoverlapping(label.as_ptr(), h.scratch, n);
                *h.scratch.add(n) = 0;
                expected(h, err, h.scratch, typename(4), typename(item.kind));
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
                h.allocation,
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
                h.allocation,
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
                    allocation::reovim_xstrdup(c"".as_ptr().cast(), h.allocation)
                } else {
                    c"".as_ptr().cast_mut().cast()
                },
                size: 0,
            }
        } else {
            String {
                data: allocation::reovim_arena_memdupz(arena, s.data.cast(), s.size, h.allocation)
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
                data: allocation::reovim_arena_memdupz(arena, s.data.cast(), s.size, h.allocation)
                    .cast(),
                size: s.size,
            }
        }
    }
}
unsafe fn cbuf(h: &Host, p: *const u8, n: usize) -> String {
    unsafe {
        String {
            data: allocation::reovim_xmemdupz(p.cast(), n, h.allocation).cast(),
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
    unsafe { allocation::reovim_xstrndup(s.data, s.size, h.allocation) }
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
            allocation::reovim_xfree((*b).array.items.cast(), h.allocation);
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
unsafe fn normalize(h: &Host, buf: *mut c_void, mut index: i64, end: bool, oob: *mut bool) -> i64 {
    unsafe {
        let count = buf.byte_add(h.buffer_lines).cast::<i32>().read() as i64;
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
        if lnum >= h.max_line {
            set_error(h, err, 1, b"Invalid 'line index': out of range");
            return empty_string();
        }
        let p = crate::storage::memline::reovim_ml_get_buf(buf, lnum as i32, h.storage);
        let n = crate::storage::memline::reovim_ml_get_length(buf, lnum as i32, h.storage) as i64;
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
            4 => allocation::reovim_xfree(o.data.string.data.cast(), h.allocation),
            5 => free_array(h, o.data.array),
            6 => free_dict(h, o.data.dict),
            7 => crate::lua::converter::executor::reovim_lua_free_ref(o.data.lua_ref, h.lua),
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
        allocation::reovim_xfree(a.items.cast(), h.allocation);
    }
}
unsafe fn free_dict(h: &Host, d: Dict) {
    unsafe {
        for i in 0..d.size {
            let p = *d.items.add(i);
            allocation::reovim_xfree(p.key.data.cast(), h.allocation);
            free_object(h, p.value);
        }
        allocation::reovim_xfree(d.items.cast(), h.allocation);
    }
}
unsafe fn clear_error(h: &Host, e: *mut Error) {
    unsafe {
        if (*e).kind != -1 {
            allocation::reovim_xfree((*e).message.cast(), h.allocation);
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
                        h.lua,
                    ),
                },
            },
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
            7 => crate::lua::converter::executor::reovim_lua_free_ref(o.data.lua_ref, h.lua),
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
                        (*h.groups).groups,
                    )
                }
            }
            2 => {
                let id = o.data.integer as i32;
                if id >= 1
                    && id
                        <= crate::highlight_group::boundary::reovim_group_highlight_num_groups(
                            h.groups,
                        )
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
                    h.lua,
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
                exception: *h.exception,
                private_messages: ptr::null_mut(),
                messages: *h.messages,
                interrupted: i32::from(*h.interrupted),
                throwing: *h.throwing,
                rethrow: i32::from(*h.rethrow),
                emsg: *h.emsg,
            },
        );
        *h.messages = ptr::addr_of_mut!((*s).private_messages);
        *h.exception = ptr::null_mut();
        *h.interrupted = false;
        *h.throwing = false;
        *h.rethrow = false;
        *h.emsg = 0;
        *h.try_level += 1;
    }
}
unsafe fn try_leave(h: &Host, s: *const TryState, err: *mut Error) {
    unsafe {
        assert!(*h.try_level > 0);
        *h.try_level -= 1;
        *h.emsg = 0;
        *h.force_abort = false;
        if *h.interrupted {
            if *h.throwing {
                crate::ex_eval::lifecycle::reovim_discard_current_exception(h.exceptions);
            }
            set_error(h, err, 0, b"Keyboard interrupt");
            *h.interrupted = false;
        } else if !(*h.messages).is_null() && !(*(*h.messages)).is_null() {
            let mut release = false;
            let p = crate::ex_eval::lifecycle::reovim_get_exception_string(
                *(*h.messages),
                1,
                ptr::null(),
                &mut release,
                h.exceptions,
            );
            set_error(h, err, 0, bytes(p));
            crate::ex_eval::reovim_free_global_msglist((*h.exceptions).primitive);
            if release {
                allocation::reovim_xfree(p.cast(), h.allocation);
            }
        } else if *h.throwing || *h.rethrow {
            let exception = *h.exception;
            let name = exception
                .byte_add(h.exception_name)
                .cast::<*const u8>()
                .read();
            let line = exception.byte_add(h.exception_line).cast::<i32>().read();
            let value = exception
                .byte_add(h.exception_value)
                .cast::<*const u8>()
                .read();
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
            crate::ex_eval::lifecycle::reovim_discard_current_exception(h.exceptions);
        }
        *h.messages = (*s).messages;
        *h.exception = (*s).exception;
        *h.interrupted = (*s).interrupted != 0;
        *h.throwing = (*s).throwing;
        *h.rethrow = (*s).rethrow != 0;
        *h.emsg = (*s).emsg;
    }
}
impl Host {
    pub(crate) unsafe fn find_buffer(&self, handle: i32) -> *mut c_void {
        unsafe { maps::pmap_get_int(self.buffer_handles, handle) }
    }
    pub(crate) unsafe fn find_window(&self, handle: i32) -> *mut c_void {
        unsafe { maps::pmap_get_int(self.window_handles, handle) }
    }
}

unsafe fn handle(h: &Host, id: i32, kind: i32, err: *mut Error) -> *mut c_void {
    unsafe {
        let (current, handles, name) = match kind {
            0 => (h.current_buffer, h.buffer_handles, c"buffer id"),
            1 => (h.current_window, h.window_handles, c"window id"),
            _ => (h.current_tab, h.tabpage_handles, c"tabpage id"),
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
        let item = value::reovim_tv_dict_find(h.values, d, key.data, key.size as isize);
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
        let item = value::reovim_tv_dict_find(h.values, d, key.data, key.size as isize);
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
                    ((*h.values).notify)(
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
                value::reovim_tv_dict_item_remove(h.values, d, item);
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
                item = value::reovim_tv_dict_item_alloc_len(h.values, key.data, key.size);
                value::reovim_tv_dict_add(h.values, d, item);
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
                if d == (*h.evaluator).vim_dict
                    && !evaluator::reovim_before_set_vvar(
                        h.evaluator,
                        key.data,
                        item,
                        &mut tv,
                        true,
                        watched,
                        &mut type_error,
                    )
                {
                    ((*h.values).clear)(&mut tv);
                    if type_error {
                        let mut out = b"Setting v:".to_vec();
                        out.extend_from_slice(bytes(key.data));
                        out.extend_from_slice(b" to value with wrong type");
                        set_error(h, err, 1, &out);
                    }
                    return ret;
                }
                if watched {
                    value::reovim_tv_copy(h.values, ptr::addr_of!((*item).value), &mut old);
                }
                ((*h.values).clear)(ptr::addr_of_mut!((*item).value));
            }
            value::reovim_tv_copy(h.values, &tv, ptr::addr_of_mut!((*item).value));
            if watched {
                ((*h.values).notify)(d, key.data, &mut tv, &mut old);
                ((*h.values).clear)(&mut old);
            }
            ((*h.values).clear)(&mut tv);
        }
        ret
    }
}
unsafe fn metadata(h: &Host) -> Object {
    unsafe {
        if (*h.metadata).kind == 0 {
            let mut arena = Arena {
                block: ptr::null_mut(),
                position: 0,
                size: 0,
            };
            let mut err = Error {
                kind: -1,
                message: ptr::null_mut(),
            };
            *h.metadata =
                unpacker::reovim_unpack(h.packed, h.packed_size, &mut arena, &mut err, h.unpacker);
            if err.kind != -1 || (*h.metadata).kind != 6 {
                std::process::abort();
            }
            *h.metadata_memory = allocation::reovim_arena_finish(&mut arena, h.allocation).cast();
        }
        *h.metadata
    }
}
unsafe fn free_message(h: &Host, m: &mut Message) {
    unsafe {
        for i in 0..m.size {
            allocation::reovim_xfree((*m.items.add(i)).text.data.cast(), h.allocation);
        }
        allocation::reovim_xfree(m.items.cast(), h.allocation);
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
                h.error_highlight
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
                    h.allocation,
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
            buf = *h.current_buffer;
        }
        let deleting = line == 0;
        if deleting {
            col = 0;
        } else {
            if col > h.max_column {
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
            let lines = buf.byte_add(h.buffer_lines).cast::<i32>().read() as i64;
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
            buf.byte_add(h.buffer_handle).cast::<i32>().read(),
            ptr::null_mut(),
            h.marks,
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
            if win == *h.current_window {
                c"WinBar".as_ptr().cast()
            } else {
                c"WinBarNC".as_ptr().cast()
            }
        } else if id > 0 {
            crate::highlight_group::boundary::reovim_group_syn_id2name(id, h.groups)
        } else if win == *h.current_window {
            c"StatusLine".as_ptr().cast()
        } else {
            c"StatusLineNC".as_ptr().cast()
        }
    }
}
unsafe fn sctx(h: &Host, id: u64) -> ScriptContext {
    unsafe {
        let old = *h.script;
        if id != h.internal_vim {
            (*h.script).line = 0;
            if id == h.internal_lua {
                if !(h.script_is_lua)((*h.script).id) {
                    (*h.script).id = h.sid_lua;
                }
            } else {
                (*h.script).id = h.sid_api;
                (*h.script).channel = id;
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
        (*err).message = allocation::reovim_xmalloc(size, h.allocation).cast();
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
export!(reovim_api_arena_dict,arena_dict,(arena:*mut Arena,n:usize)->Dict);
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
#[unsafe(no_mangle)]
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
        #[unsafe(no_mangle)]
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
        allocation::reovim_xfree(s.data.cast(), (*h).allocation);
    }
}

/// # Safety
/// Arguments obey the original Native API layout and ownership.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_api_string_to_array_native(
    s: String,
    crlf: bool,
    arena: *mut Arena,
) -> Array {
    unsafe { lines(&reovim_api_helpers_host, s, crlf, arena) }
}

/// # Safety
/// Arguments obey the original Native API layout and ownership.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_api_api_free_object_native(o: Object) {
    unsafe { free_object(&reovim_api_helpers_host, o) }
}

/// # Safety
/// Arguments obey the original Native API layout and ownership.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_api_api_free_dict_native(d: Dict) {
    unsafe { free_dict(&reovim_api_helpers_host, d) }
}

/// # Safety
/// Arguments obey the original Native API layout and ownership.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_api_api_clear_error_native(err: *mut Error) {
    unsafe { clear_error(&reovim_api_helpers_host, err) }
}

/// # Safety
/// Arguments obey the original Native API layout and ownership.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_api_api_metadata_native() -> Object {
    unsafe { metadata(&reovim_api_helpers_host) }
}

/// # Safety
/// Arguments obey the original Native API layout and ownership.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_api_copy_array_native(a: Array, arena: *mut Arena) -> Array {
    unsafe { copy_array(&reovim_api_helpers_host, a, arena) }
}

/// # Safety
/// Arguments obey the original Native API layout and ownership.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_api_copy_dict_native(d: Dict, arena: *mut Arena) -> Dict {
    unsafe { copy_dict(&reovim_api_helpers_host, d, arena) }
}

/// # Safety
/// Arguments obey the original Native API layout and ownership.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_api_copy_object_native(o: Object, arena: *mut Arena) -> Object {
    unsafe { copy_object(&reovim_api_helpers_host, o, arena) }
}

crate::foundations::layout!(
    reovim_api_helpers_layout,
    TryState {
        exception,
        private_messages,
        messages,
        interrupted,
        throwing,
        rethrow,
        emsg
    },
    Key {
        name,
        offset,
        kind,
        optional,
        highlight
    },
    Chunk { text, highlight },
    Message {
        size,
        capacity,
        items
    },
    Builder { array, initial },
    Host {
        allocation,
        values,
        evaluator,
        decode,
        user,
        unpacker,
        storage,
        lua,
        groups,
        exceptions,
        marks,
        current_buffer,
        current_window,
        current_tab,
        buffer_lines,
        buffer_handle,
        max_line,
        max_column,
        buffer_handles,
        window_handles,
        tabpage_handles,
        error_highlight,
        exception,
        messages,
        interrupted,
        throwing,
        rethrow,
        emsg,
        force_abort,
        try_level,
        exception_name,
        exception_line,
        exception_value,
        script,
        internal_vim,
        internal_lua,
        sid_lua,
        sid_api,
        script_is_lua,
        packed,
        packed_size,
        metadata,
        metadata_memory,
        format,
        scratch,
        scratch_size
    }
);

// `api/private/helpers.c` is not compiled under REOVIM_RUST_CORE: its Host table, metadata
// state and C entry points live here.
const IOSIZE: usize = 1024 + 1;
static PACKED_API_METADATA: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/api_metadata.bin"));
static mut API_METADATA: Object = Object {
    kind: 0,
    data: ApiData { integer: 0 },
};
static mut API_METADATA_MEMORY: *mut c_void = ptr::null_mut();
unsafe extern "C" {
    static reovim_allocation_host: AllocationHost;
    static reovim_value_host: ValueHost;
    static reovim_evaluator_host: EvaluatorHost;
    static reovim_decode_host: DecodeHost;
    static reovim_user_function_host: UserFunctionHost;
    static reovim_unpacker_host: unpacker::Host;
    static reovim_memline_host: crate::storage::memline::Host;
    static reovim_lua_runtime_host: crate::lua::converter::executor::RuntimeHost;
    static reovim_highlight_group_boundary_host: crate::highlight_group::boundary::BoundaryHost;
    static reovim_ex_lifecycle_host: crate::ex_eval::lifecycle::LifecycleHost;
    static reovim_mark_host: crate::value::marks::MarkHost;
    static mut curbuf: *mut c_void;
    static mut curwin: *mut c_void;
    static mut curtab: *mut c_void;
    static mut buffer_handles: Map;
    static mut window_handles: Map;
    static mut tabpage_handles: Map;
    static mut current_exception: *mut c_void;
    static mut msg_list: *mut *mut c_void;
    static mut got_int: bool;
    static mut did_throw: bool;
    static mut need_rethrow: bool;
    static mut did_emsg: i32;
    static mut force_abort: bool;
    static mut trylevel: i32;
    static mut current_sctx: ScriptContext;
    static mut IObuff: [u8; IOSIZE];
    fn script_is_lua(sid: i32) -> bool;
    fn vsnprintf(out: *mut u8, size: usize, format: *const u8, args: VaList<'_>) -> i32;
}
/// Formats one `va_list` passed by address; kept for the shared C Host layout.
unsafe extern "C" fn format_va_list(
    out: *mut u8,
    size: usize,
    format: *const u8,
    args: *mut c_void,
) -> i32 {
    unsafe { vsnprintf(out, size, format, args.cast::<VaList<'_>>().read()) }
}
unsafe impl Sync for Host {}
#[unsafe(no_mangle)]
#[allow(non_upper_case_globals)]
pub static reovim_api_helpers_host: Host = Host {
    allocation: &raw const reovim_allocation_host,
    values: &raw const reovim_value_host,
    evaluator: &raw const reovim_evaluator_host,
    decode: &raw const reovim_decode_host,
    user: &raw const reovim_user_function_host,
    unpacker: &raw const reovim_unpacker_host,
    storage: &raw const reovim_memline_host,
    lua: &raw const reovim_lua_runtime_host,
    groups: &raw const reovim_highlight_group_boundary_host,
    exceptions: &raw const reovim_ex_lifecycle_host,
    marks: &raw const reovim_mark_host,
    current_buffer: &raw mut curbuf,
    current_window: &raw mut curwin,
    current_tab: &raw mut curtab,
    // offsetof(buf_T, b_ml.ml_line_count), offsetof(buf_T, handle)
    buffer_lines: 8,
    buffer_handle: 0,
    // MAXLNUM, MAXCOL
    max_line: i32::MAX as i64,
    max_column: i32::MAX as i64,
    buffer_handles: &raw mut buffer_handles,
    window_handles: &raw mut window_handles,
    tabpage_handles: &raw mut tabpage_handles,
    // HLF_E
    error_highlight: 6,
    exception: &raw mut current_exception,
    messages: &raw mut msg_list,
    interrupted: &raw mut got_int,
    throwing: &raw mut did_throw,
    rethrow: &raw mut need_rethrow,
    emsg: &raw mut did_emsg,
    force_abort: &raw mut force_abort,
    try_level: &raw mut trylevel,
    // offsetof(except_T, throw_name), offsetof(except_T, throw_lnum), offsetof(except_T, value)
    exception_name: 24,
    exception_line: 32,
    exception_value: 8,
    script: &raw mut current_sctx,
    // VIML_INTERNAL_CALL (INTERNAL_CALL_MASK), LUA_INTERNAL_CALL
    internal_vim: 1 << 63,
    internal_lua: (1 << 63) + 1,
    // SID_LUA, SID_API_CLIENT
    sid_lua: -8,
    sid_api: -9,
    script_is_lua,
    packed: PACKED_API_METADATA.as_ptr(),
    packed_size: PACKED_API_METADATA.len(),
    metadata: &raw mut API_METADATA,
    metadata_memory: &raw mut API_METADATA_MEMORY,
    format: format_va_list,
    scratch: (&raw mut IObuff).cast(),
    scratch_size: IOSIZE,
};
macro_rules! entry{($symbol:literal,$name:ident,$kernel:ident,($($arg:ident:$ty:ty),*)->$ret:ty)=>{
 /// # Safety
 /// Retains Neovim's `api/private/helpers.c` C entry point contract.
 #[allow(clippy::too_many_arguments)]
 #[unsafe(export_name=$symbol)]pub unsafe extern "C" fn $name($($arg:$ty),*)->$ret{unsafe{$kernel(&reovim_api_helpers_host,$($arg),*)}}
}}
entry!("try_enter",entry_try_enter,try_enter,(s:*mut TryState)->());
entry!("try_leave",entry_try_leave,try_leave,(s:*const TryState,err:*mut Error)->());
entry!("dict_get_value",entry_dict_get_value,dict_get,(d:*mut VimDict,key:String,arena:*mut Arena,err:*mut Error)->Object);
entry!("dict_check_writable",entry_dict_check_writable,writable,(d:*mut VimDict,key:String,del:bool,err:*mut Error)->*mut DictItem);
entry!("dict_set_var",entry_dict_set_var,dict_set,(d:*mut VimDict,key:String,o:Object,del:bool,retval:bool,arena:*mut Arena,err:*mut Error)->Object);
entry!("cchar_to_string",entry_cchar_to_string,cchar,(c:u8)->String);
entry!("cstr_to_string",entry_cstr_to_string,cstr,(p:*const u8)->String);
entry!("string_to_cstr",entry_string_to_cstr,string_cstr,(s:String)->*mut u8);
entry!("cbuf_to_string",entry_cbuf_to_string,cbuf,(p:*const u8,n:usize)->String);
entry!("cstrn_to_string",entry_cstrn_to_string,cstrn,(p:*const u8,n:usize)->String);
entry!("string_to_array",entry_string_to_array,lines,(s:String,crlf:bool,arena:*mut Arena)->Array);
entry!("normalize_index",entry_normalize_index,normalize,(buf:*mut c_void,index:i64,end:bool,oob:*mut bool)->i64);
entry!("buf_get_text",entry_buf_get_text,text,(buf:*mut c_void,lnum:i64,start:i64,end:i64,err:*mut Error)->String);
entry!("arena_array",entry_arena_array,arena_array,(arena:*mut Arena,n:usize)->Array);
entry!("arena_dict",entry_arena_dict,arena_dict,(arena:*mut Arena,n:usize)->Dict);
entry!("arena_string",entry_arena_string,arena_string,(arena:*mut Arena,s:String)->String);
entry!("arena_take_arraybuilder",entry_arena_take_arraybuilder,take_builder,(arena:*mut Arena,b:*mut Builder)->Array);
entry!("api_free_object",entry_api_free_object,free_object,(o:Object)->());
entry!("api_free_array",entry_api_free_array,free_array,(a:Array)->());
entry!("api_free_dict",entry_api_free_dict,free_dict,(d:Dict)->());
entry!("api_clear_error",entry_api_clear_error,clear_error,(err:*mut Error)->());
entry!("api_metadata",entry_api_metadata,metadata,()->Object);
entry!("copy_string",entry_copy_string,copy_string,(s:String,arena:*mut Arena)->String);
entry!("copy_array",entry_copy_array,copy_array,(a:Array,arena:*mut Arena)->Array);
entry!("copy_dict",entry_copy_dict,copy_dict,(d:Dict,arena:*mut Arena)->Dict);
entry!("copy_object",entry_copy_object,copy_object,(o:Object,arena:*mut Arena)->Object);
entry!("api_object_to_bool",entry_api_object_to_bool,bool_object,(o:Object,what:*const u8,nil_value:bool,err:*mut Error)->bool);
entry!("object_to_hl_id",entry_object_to_hl_id,hl_id,(o:Object,what:*const u8,err:*mut Error)->i32);
entry!("parse_hl_msg",entry_parse_hl_msg,parse_message,(a:Array,is_err:bool,err:*mut Error)->Message);
entry!("api_dict_to_keydict",entry_api_dict_to_keydict,dict_to_key,(v:*mut c_void,hash:Hash,d:Dict,err:*mut Error)->bool);
entry!("api_keydict_to_dict",entry_api_keydict_to_dict,key_to_dict,(v:*mut c_void,table:*const Key,max:usize,arena:*mut Arena)->Dict);
entry!("api_luarefs_free_object",entry_api_luarefs_free_object,luarefs_object,(o:Object)->());
entry!("api_luarefs_free_keydict",entry_api_luarefs_free_keydict,luarefs_key,(v:*mut c_void,table:*const Key)->());
entry!("api_luarefs_free_array",entry_api_luarefs_free_array,luarefs_array,(a:Array)->());
entry!("api_luarefs_free_dict",entry_api_luarefs_free_dict,luarefs_dict,(d:Dict)->());
entry!("set_mark",entry_set_mark,mark,(buf:*mut c_void,name:String,line:i64,col:i64,err:*mut Error)->bool);
entry!("get_default_stl_hl",entry_get_default_stl_hl,stl,(win:*mut c_void,bar:bool,id:i32)->*const u8);
entry!("api_set_sctx",entry_api_set_sctx,sctx,(id:u64)->ScriptContext);
/// # Safety
/// Retains Neovim's `find_buffer_by_handle` C entry point contract.
#[unsafe(export_name = "find_buffer_by_handle")]
pub unsafe extern "C" fn entry_find_buffer_by_handle(id: i32, e: *mut Error) -> *mut c_void {
    unsafe { handle(&reovim_api_helpers_host, id, 0, e) }
}
/// # Safety
/// Retains Neovim's `find_window_by_handle` C entry point contract.
#[unsafe(export_name = "find_window_by_handle")]
pub unsafe extern "C" fn entry_find_window_by_handle(id: i32, e: *mut Error) -> *mut c_void {
    unsafe { handle(&reovim_api_helpers_host, id, 1, e) }
}
/// # Safety
/// Retains Neovim's `find_tab_by_handle` C entry point contract.
#[unsafe(export_name = "find_tab_by_handle")]
pub unsafe extern "C" fn entry_find_tab_by_handle(id: i32, e: *mut Error) -> *mut c_void {
    unsafe { handle(&reovim_api_helpers_host, id, 2, e) }
}
/// # Safety
/// Retains Neovim's `cstrn_as_string` C entry point contract.
#[unsafe(export_name = "cstrn_as_string")]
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
#[unsafe(export_name = "ga_take_string")]
pub unsafe extern "C" fn entry_ga_take_string(g: *mut GArray) -> String {
    unsafe { ga_take(g) }
}
/// # Safety
/// Retains Neovim's `api_free_string` C entry point contract.
#[unsafe(export_name = "api_free_string")]
pub unsafe extern "C" fn entry_api_free_string(s: String) {
    unsafe { allocation::reovim_xfree(s.data.cast(), reovim_api_helpers_host.allocation) }
}
/// # Safety
/// Retains Neovim's `api_typename` C entry point contract.
#[unsafe(export_name = "api_typename")]
pub unsafe extern "C" fn entry_api_typename(kind: i32) -> *const u8 {
    typename(kind)
}
/// # Safety
/// Retains Neovim's `api_metadata_raw` C entry point contract: the bytes are static.
#[unsafe(export_name = "api_metadata_raw")]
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
