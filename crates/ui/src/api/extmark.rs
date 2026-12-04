//! Public extmark APIs compose canonical Rust marktree, decoration and API owners.
#![allow(clippy::too_many_arguments)]
use super::helpers;
use crate::{
    allocation::{self, Arena},
    decoration::{
        self, ApiArray as Array, ApiData, ApiDict as Dict, ApiError as Error, ApiObject as Object,
        ApiString as String, InlineData, InlineDecoration, NativeVec, Provider, VirtChunk,
    },
    decoration_lifecycle, extmark as marks,
    maps::{self, Map, Set},
    marktree::{self, Pair},
    value::window::WindowHost,
};
use core::{
    ffi::{CStr, c_void},
    mem, ptr,
};
#[repr(C)]
#[derive(Clone, Copy)]
pub struct GetOne {
    pub present: u64,
    pub details: bool,
    pub hl_name: bool,
}
#[repr(C)]
#[derive(Clone, Copy)]
pub struct GetMany {
    pub present: u64,
    pub limit: i64,
    pub details: bool,
    pub hl_name: bool,
    pub overlap: bool,
    pub filter: String,
}
#[repr(C)]
#[derive(Clone, Copy)]
pub struct NamespaceOptions {
    pub present: u64,
    pub wins: Array,
}
#[repr(C)]
#[derive(Clone, Copy)]
pub struct SetOptions {
    pub present: u64,
    pub id: i64,
    pub end_line: i64,
    pub end_row: i64,
    pub end_col: i64,
    pub hl_group: Object,
    pub virt_text: Array,
    pub virt_text_pos: String,
    pub virt_text_win_col: i64,
    pub virt_text_hide: bool,
    pub virt_text_repeat_linebreak: bool,
    pub hl_eol: bool,
    pub hl_mode: String,
    pub invalidate: bool,
    pub ephemeral: bool,
    pub priority: i64,
    pub right_gravity: bool,
    pub end_right_gravity: bool,
    pub virt_lines: Array,
    pub virt_lines_above: bool,
    pub virt_lines_leftcol: bool,
    pub virt_lines_overflow: String,
    pub strict: bool,
    pub sign_text: String,
    pub sign_hl_group: i64,
    pub number_hl_group: i64,
    pub line_hl_group: i64,
    pub cursorline_hl_group: i64,
    pub conceal: String,
    pub conceal_lines: String,
    pub spell: bool,
    pub ui_watched: bool,
    pub undo_restore: bool,
    pub url: String,
    pub scoped: bool,
    pub _subpriority: i64,
}
#[repr(C)]
pub struct ProviderOptions {
    pub present: u64,
    pub refs: [i32; 9],
}
pub(super) use crate::decoration_retired::reovim_decoration_host;
use crate::startup::globals_retired::{namespace_ids, namespace_localscope};
use crate::value::expression::text::retired::reovim_text_host;
use crate::value::window::eval_retired::REOVIM_WINDOW_HOST as reovim_window_host;
const ONE_HL_NAME: usize = 1;
const MANY_LIMIT: usize = 0;
const MANY_HL_NAME: usize = 2;
const MANY_FILTER: usize = 4;
const NS_WINS: usize = 0;
const SET_ID: usize = 0;
const SET_END_LINE: usize = 1;
const SET_END_ROW: usize = 2;
const SET_END_COL: usize = 3;
const SET_HL_GROUP: usize = 4;
const SET_VIRT_TEXT: usize = 5;
const SET_VIRT_TEXT_POS: usize = 6;
const SET_VIRT_TEXT_WIN_COL: usize = 7;
const SET_HL_MODE: usize = 11;
const SET_PRIORITY: usize = 14;
const SET_RIGHT_GRAVITY: usize = 15;
const SET_END_RIGHT_GRAVITY: usize = 16;
const SET_VIRT_LINES: usize = 17;
const SET_VIRT_LINES_OVERFLOW: usize = 20;
const SET_STRICT: usize = 21;
const SET_SIGN_TEXT: usize = 22;
const SET_CONCEAL: usize = 27;
const SET_CONCEAL_LINES: usize = 28;
const SET_SPELL: usize = 29;
const SET_UNDO_RESTORE: usize = 31;
const SET_URL: usize = 32;
const SET__SUBPRIORITY: usize = 34;
unsafe fn field<T>(p: *mut c_void, n: usize) -> *mut T {
    unsafe { p.byte_add(n).cast() }
}
fn integer(v: i64) -> Object {
    Object {
        kind: 2,
        data: ApiData { integer: v },
    }
}
fn boolean(v: bool) -> Object {
    Object {
        kind: 1,
        data: ApiData { boolean: v },
    }
}
fn array(a: Array) -> Object {
    Object {
        kind: 5,
        data: ApiData { array: a },
    }
}
unsafe fn add(a: &mut Array, o: Object) {
    unsafe {
        assert!(a.size < a.capacity);
        a.items.add(a.size).write(o);
        a.size += 1;
    }
}
unsafe fn put(d: &mut Dict, name: &CStr, o: Object) {
    unsafe {
        assert!(d.size < d.capacity);
        d.items.add(d.size).write(crate::decoration::ApiPair {
            key: String {
                data: name.as_ptr().cast_mut().cast(),
                size: name.to_bytes().len(),
            },
            value: o,
        });
        d.size += 1;
    }
}
unsafe fn valid(ns: u32) -> bool {
    unsafe {
        ns >= 1
            && ns
                < *(&raw const crate::startup::globals_retired::next_namespace_id).cast::<i32>()
                    as u32
    }
}
unsafe fn validate_namespace(ns: i64, err: *mut Error) -> bool {
    unsafe {
        if valid(ns as u32) {
            true
        } else {
            helpers::invalid(
                &crate::api::helpers::reovim_api_helpers_host,
                err,
                c"ns_id".as_ptr().cast(),
                ptr::null(),
                ns,
                false,
            );
            false
        }
    }
}
unsafe fn has(set: *mut Set, key: u32) -> bool {
    unsafe {
        maps::reovim_set_has(
            set,
            ptr::addr_of!(key).cast(),
            4,
            0,
            crate::garray::array_host(),
        )
    }
}
unsafe fn insert(set: *mut Set, key: u32) {
    unsafe {
        maps::reovim_set_put(
            set,
            ptr::addr_of!(key).cast(),
            4,
            0,
            ptr::null_mut(),
            crate::garray::array_host(),
        );
    }
}
unsafe fn delete(set: *mut Set, mut key: u32) {
    unsafe {
        maps::reovim_mh_delete(
            set,
            ptr::addr_of_mut!(key).cast(),
            4,
            0,
            crate::garray::array_host(),
        );
    }
}
unsafe fn push<T>(v: &mut NativeVec<T>, item: T) {
    unsafe {
        if v.size == v.capacity {
            v.capacity = if v.capacity == 0 { 2 } else { v.capacity * 2 };
            v.items = allocation::reovim_xrealloc(
                v.items.cast(),
                v.capacity * mem::size_of::<T>(),
                crate::api::helpers::helpers_hf::allocation(),
            )
            .cast();
        }
        v.items.add(v.size).write(item);
        v.size += 1;
    }
}
unsafe fn free_all() {
    unsafe {
        let n = (*(&raw mut namespace_ids).cast::<crate::maps::Map>())
            .set
            .hash
            .keys as usize;
        for i in 0..n {
            let name = *(*(&raw mut namespace_ids).cast::<crate::maps::Map>())
                .set
                .keys
                .cast::<String>()
                .add(i);
            allocation::reovim_xfree(
                name.data.cast(),
                crate::api::helpers::helpers_hf::allocation(),
            );
        }
        maps::reovim_map_destroy(
            (&raw mut namespace_ids).cast::<crate::maps::Map>(),
            crate::garray::array_host(),
        );
        maps::reovim_set_destroy(
            (&raw mut namespace_localscope).cast::<crate::maps::Set>(),
            crate::garray::array_host(),
        );
    }
}
unsafe fn create_namespace(name: String) -> i64 {
    unsafe {
        let found = maps::reovim_map_ref(
            (&raw mut namespace_ids).cast::<crate::maps::Map>(),
            ptr::addr_of!(name).cast(),
            mem::size_of::<String>(),
            3,
            4,
            ptr::null_mut(),
            crate::garray::array_host(),
        );
        if !found.is_null() && *found.cast::<i32>() > 0 {
            return *found.cast::<i32>() as i64;
        }
        let id = *(&raw const crate::startup::globals_retired::next_namespace_id).cast::<i32>();
        *(&raw mut crate::startup::globals_retired::next_namespace_id).cast::<i32>() =
            id.wrapping_add(1);
        if name.size > 0 {
            let key = helpers::copy_string(
                &crate::api::helpers::reovim_api_helpers_host,
                name,
                ptr::null_mut(),
            );
            maps::reovim_map_put_ref(
                (&raw mut namespace_ids).cast::<crate::maps::Map>(),
                ptr::addr_of!(key).cast(),
                mem::size_of::<String>(),
                3,
                4,
                ptr::addr_of!(id).cast(),
                ptr::null_mut(),
                ptr::null_mut(),
                crate::garray::array_host(),
            );
        }
        id as i64
    }
}
unsafe fn namespaces(arena: *mut Arena) -> Dict {
    unsafe {
        let count = (*(&raw mut namespace_ids).cast::<crate::maps::Map>())
            .set
            .hash
            .keys as usize;
        let mut out =
            helpers::arena_dict(&crate::api::helpers::reovim_api_helpers_host, arena, count);
        for i in 0..count {
            let name = *(*(&raw mut namespace_ids).cast::<crate::maps::Map>())
                .set
                .keys
                .cast::<String>()
                .add(i);
            let id = *(*(&raw mut namespace_ids).cast::<crate::maps::Map>())
                .values
                .cast::<i32>()
                .add(i);
            let name = CStr::from_ptr(name.data.cast());
            put(&mut out, name, integer(id as i64));
        }
        out
    }
}
unsafe fn describe(ns: i32, unknown: *const u8) -> *const u8 {
    unsafe {
        for i in 0..(*(&raw mut namespace_ids).cast::<crate::maps::Map>())
            .set
            .hash
            .keys as usize
        {
            let name = *(*(&raw mut namespace_ids).cast::<crate::maps::Map>())
                .set
                .keys
                .cast::<String>()
                .add(i);
            let id = *(*(&raw mut namespace_ids).cast::<crate::maps::Map>())
                .values
                .cast::<i32>()
                .add(i);
            if id == ns && name.size > 0 {
                return name.data;
            }
        }
        unknown
    }
}
unsafe fn virtual_to_array(vt: NativeVec<VirtChunk>, hl_name: bool, arena: *mut Arena) -> Array {
    unsafe {
        let mut out = helpers::arena_array(
            &crate::api::helpers::reovim_api_helpers_host,
            arena,
            vt.size,
        );
        let mut i = 0;
        while i < vt.size {
            let mut j = i;
            while j < vt.size && (*vt.items.add(j)).text.is_null() {
                j += 1;
            }
            let mut groups = helpers::arena_array(
                &crate::api::helpers::reovim_api_helpers_host,
                arena,
                if i < j { j - i + 1 } else { 0 },
            );
            while i < j {
                let id = (*vt.items.add(i)).highlight;
                if id >= 0 {
                    add(
                        &mut groups,
                        decoration_lifecycle::reovim_hl_group_name(id, hl_name),
                    );
                }
                i += 1;
            }
            let chunk = *vt.items.add(i);
            let mut value =
                helpers::arena_array(&crate::api::helpers::reovim_api_helpers_host, arena, 2);
            add(
                &mut value,
                Object {
                    kind: 4,
                    data: ApiData {
                        string: helpers::borrowed(chunk.text),
                    },
                },
            );
            if groups.size > 0 {
                if chunk.highlight >= 0 {
                    add(
                        &mut groups,
                        decoration_lifecycle::reovim_hl_group_name(chunk.highlight, hl_name),
                    );
                }
                add(&mut value, array(groups));
            } else if chunk.highlight >= 0 {
                add(
                    &mut value,
                    decoration_lifecycle::reovim_hl_group_name(chunk.highlight, hl_name),
                );
            }
            add(&mut out, array(value));
            i += 1;
        }
        out
    }
}
unsafe fn mark_to_array(
    mark: Pair,
    id: bool,
    details: bool,
    hl_name: bool,
    arena: *mut Arena,
) -> Array {
    unsafe {
        let start = mark.start;
        let mut out = helpers::arena_array(&crate::api::helpers::reovim_api_helpers_host, arena, 4);
        if id {
            add(&mut out, integer(start.id as i64));
        }
        add(&mut out, integer(start.pos.row as i64));
        add(&mut out, integer(start.pos.col as i64));
        if details {
            let mut dict = helpers::arena_dict(
                &crate::api::helpers::reovim_api_helpers_host,
                arena,
                36usize,
            );
            put(&mut dict, c"ns_id", integer(start.namespace as i64));
            put(
                &mut dict,
                c"right_gravity",
                boolean(start.flags & marktree::RIGHT != 0),
            );
            if start.flags & marktree::PAIRED != 0 {
                put(&mut dict, c"end_row", integer(mark.end.row as i64));
                put(&mut dict, c"end_col", integer(mark.end.col as i64));
                put(&mut dict, c"end_right_gravity", boolean(mark.end_right));
            }
            if start.flags & (1 << 4) != 0 {
                put(&mut dict, c"undo_restore", boolean(false));
            }
            if start.flags & (1 << 5) != 0 {
                put(&mut dict, c"invalidate", boolean(true));
            }
            if start.flags & marktree::INVALID != 0 {
                put(&mut dict, c"invalid", boolean(true));
            }
            let decor = InlineDecoration {
                ext: start.flags & (1 << 7) != 0,
                data: mem::transmute::<marktree::DecorData, InlineData>(start.decor),
            };
            decoration::reovim_decor_to_dict_legacy(
                &mut dict,
                decor,
                hl_name,
                arena.cast(),
                (&raw const reovim_decoration_host).cast::<crate::decoration::DecorationHost>(),
            );
            add(
                &mut out,
                Object {
                    kind: 6,
                    data: ApiData { dict },
                },
            );
        }
        out
    }
}
unsafe fn get_one(
    buf: i32,
    ns: i64,
    id: i64,
    opts: *const GetOne,
    arena: *mut Arena,
    err: *mut Error,
) -> Array {
    unsafe {
        let b = helpers::reovim_api_find_buffer_by_handle(
            &raw const crate::api::helpers::reovim_api_helpers_host,
            buf,
            err,
        );
        if b.is_null() || !validate_namespace(ns, err) {
            return helpers::empty_array();
        }
        let opts = &*opts;
        let hl_name = opts.present & [1u64 << 1, 1 << 2][ONE_HL_NAME] == 0 || opts.hl_name;
        let mark = marks::extmark_from_id(b, ns as u32, id as u32);
        if mark.start.pos.row < 0 {
            return helpers::empty_array();
        }
        mark_to_array(mark, false, opts.details, hl_name, arena)
    }
}
unsafe fn get_index(
    b: *mut c_void,
    ns: i64,
    obj: Object,
    row: *mut i32,
    col: *mut i32,
    err: *mut Error,
) -> bool {
    unsafe {
        let a = &crate::api::helpers::reovim_api_helpers_host;
        match obj.kind {
            2 => {
                let id = obj.data.integer;
                if id == 0 {
                    *row = 0;
                    *col = 0;
                    return true;
                }
                if id == -1 {
                    *row = crate::api::helpers::helpers_hf::max_line() as i32;
                    *col = crate::api::helpers::helpers_hf::max_column() as i32;
                    return true;
                }
                if id < 0 {
                    helpers::invalid(a, err, c"mark id".as_ptr().cast(), ptr::null(), id, false);
                    return false;
                }
                let m = marks::extmark_from_id(b, ns as u32, id as u32);
                if m.start.pos.row < 0 {
                    helpers::invalid(
                        a,
                        err,
                        c"mark id (not found)".as_ptr().cast(),
                        ptr::null(),
                        id,
                        false,
                    );
                    return false;
                }
                *row = m.start.pos.row;
                *col = m.start.pos.col;
                true
            }
            5 => {
                let p = obj.data.array;
                if p.size != 2 || (*p.items).kind != 2 || (*p.items.add(1)).kind != 2 {
                    helpers::expected(
                        a,
                        err,
                        c"mark position".as_ptr().cast(),
                        c"2 Integer items".as_ptr().cast(),
                        ptr::null(),
                    );
                    return false;
                }
                let r = (*p.items).data.integer;
                let c = (*p.items.add(1)).data.integer;
                *row = if r >= 0 {
                    r as i32
                } else {
                    crate::api::helpers::helpers_hf::max_line() as i32
                };
                *col = if c >= 0 {
                    c as i32
                } else {
                    crate::api::helpers::helpers_hf::max_column() as i32
                };
                true
            }
            _ => {
                helpers::expected(
                    a,
                    err,
                    c"mark position".as_ptr().cast(),
                    c"mark id Integer or 2-item Array".as_ptr().cast(),
                    ptr::null(),
                );
                false
            }
        }
    }
}
unsafe fn get_many(
    buf: i32,
    ns: i64,
    start: Object,
    end: Object,
    opts: *const GetMany,
    arena: *mut Arena,
    err: *mut Error,
) -> Array {
    unsafe {
        let empty = helpers::empty_array();
        let b = helpers::reovim_api_find_buffer_by_handle(
            &raw const crate::api::helpers::reovim_api_helpers_host,
            buf,
            err,
        );
        if b.is_null() || (ns != -1 && !validate_namespace(ns, err)) {
            return empty;
        }
        let opts = &*opts;
        let hl_name = opts.present & [1u64 << 2, 1 << 3, 1 << 4, 1 << 5, 1 << 1][MANY_HL_NAME] == 0
            || opts.hl_name;
        let mut filter = 1;
        if opts.present & [1u64 << 2, 1 << 3, 1 << 4, 1 << 5, 1 << 1][MANY_FILTER] != 0 {
            filter = match helpers::bytes(opts.filter.data) {
                b"sign" => 2,
                b"virt_text" => 8,
                b"virt_lines" => 16,
                b"highlight" => 32,
                _ => {
                    helpers::expected(
                        &crate::api::helpers::reovim_api_helpers_host,
                        err,
                        c"type".as_ptr().cast(),
                        c"sign, virt_text, virt_lines or highlight".as_ptr().cast(),
                        opts.filter.data,
                    );
                    return empty;
                }
            };
        }
        let mut limit =
            if opts.present & [1u64 << 2, 1 << 3, 1 << 4, 1 << 5, 1 << 1][MANY_LIMIT] != 0 {
                opts.limit
            } else {
                -1
            };
        if limit == 0 {
            return empty;
        }
        if limit < 0 {
            limit = i64::MAX;
        }
        let (mut lr, mut lc, mut ur, mut uc) = (0, 0, 0, 0);
        if !get_index(b, ns, start, &mut lr, &mut lc, err)
            || !get_index(b, ns, end, &mut ur, &mut uc, err)
        {
            return empty;
        }
        let rv_limit = limit as usize;
        let reverse = lr > ur || (lr == ur && lc > uc);
        let backwards = reverse && !opts.overlap && limit < i64::MAX;
        if reverse {
            if !backwards {
                limit = i64::MAX;
            }
            mem::swap(&mut lr, &mut ur);
            mem::swap(&mut lc, &mut uc);
        }
        let marks = marks::extmark_get(
            b,
            ns as u32,
            lr,
            lc,
            ur,
            uc,
            limit,
            filter,
            opts.overlap,
            backwards,
        );
        let mut out = helpers::arena_array(
            &crate::api::helpers::reovim_api_helpers_host,
            arena,
            marks.size.min(rv_limit),
        );
        if reverse && !backwards {
            let mut i = (marks.size as i32).wrapping_sub(1);
            while i >= 0 && out.size < rv_limit {
                add(
                    &mut out,
                    array(mark_to_array(
                        *marks.items.add(i as usize),
                        true,
                        opts.details,
                        hl_name,
                        arena,
                    )),
                );
                i -= 1;
            }
        } else {
            for i in 0..marks.size {
                add(
                    &mut out,
                    array(mark_to_array(
                        *marks.items.add(i),
                        true,
                        opts.details,
                        hl_name,
                        arena,
                    )),
                );
            }
        }
        allocation::reovim_xfree(
            marks.items.cast(),
            crate::api::helpers::helpers_hf::allocation(),
        );
        out
    }
}
unsafe fn del(buf: i32, ns: i64, id: i64, err: *mut Error) -> bool {
    unsafe {
        let b = helpers::reovim_api_find_buffer_by_handle(
            &raw const crate::api::helpers::reovim_api_helpers_host,
            buf,
            err,
        );
        if b.is_null() || !validate_namespace(ns, err) {
            return false;
        }
        marks::extmark_del_id(b, ns as u32, id as u32)
    }
}
unsafe fn clear(buf: i32, ns: i64, start: i64, mut end: i64, err: *mut Error) {
    unsafe {
        let b = helpers::reovim_api_find_buffer_by_handle(
            &raw const crate::api::helpers::reovim_api_helpers_host,
            buf,
            err,
        );
        if b.is_null() {
            return;
        }
        let a = &crate::api::helpers::reovim_api_helpers_host;
        if start < 0 || start >= crate::api::helpers::helpers_hf::max_line() {
            helpers::invalid(
                a,
                err,
                c"line number".as_ptr().cast(),
                c"out of range".as_ptr().cast(),
                0,
                false,
            );
            return;
        }
        if end < 0 || end > crate::api::helpers::helpers_hf::max_line() {
            end = crate::api::helpers::helpers_hf::max_line();
        }
        marks::extmark_clear(
            b,
            if ns < 0 { 0 } else { ns as u32 },
            start as i32,
            0,
            end as i32 - 1,
            crate::api::helpers::helpers_hf::max_column() as i32,
        );
    }
}
unsafe fn provider(ns: i64, opts: *mut ProviderOptions, _err: *mut Error) {
    unsafe {
        let ph = (*(&raw const reovim_decoration_host).cast::<crate::decoration::DecorationHost>())
            .provider_host();
        let p = decoration::reovim_get_decor_provider(ns as i32, true, ph);
        assert!(!p.is_null());
        decoration::reovim_decor_provider_clear(p, ph);
        crate::screen::reovim_redraw_all_later(
            40,
            &raw const crate::screen::retired::reovim_screen_host,
        );
        let offsets = [
            mem::offset_of!(Provider, start),
            mem::offset_of!(Provider, buffer),
            mem::offset_of!(Provider, window),
            mem::offset_of!(Provider, line),
            mem::offset_of!(Provider, range),
            mem::offset_of!(Provider, end),
            mem::offset_of!(Provider, highlight),
            mem::offset_of!(Provider, spell),
            mem::offset_of!(Provider, conceal),
        ];
        for (i, offset) in offsets.iter().enumerate() {
            let v = ptr::addr_of_mut!((*opts).refs[i]);
            if *v != 0 && *v != -2 {
                p.cast::<u8>().add(*offset).cast::<i32>().write(*v);
                *v = -2;
            }
        }
        (*p).state = 1;
        (*p).hl_valid += 1;
        (*p).hl_cached = false;
    }
}
unsafe fn parse_text(chunks: Array, err: *mut Error, width: *mut i32) -> NativeVec<VirtChunk> {
    unsafe {
        let mut out: NativeVec<VirtChunk> = mem::zeroed();
        let mut w = 0i32;
        let result = (|| {
            // Every valid input chunk emits at least one output chunk. Reserve the
            // same geometric capacity at the first successful push, not on errors.
            let mut push_chunk = |item: VirtChunk| {
                if out.size == out.capacity {
                    out.capacity = if out.capacity == 0 {
                        chunks.size.next_power_of_two().max(2)
                    } else {
                        out.capacity * 2
                    };
                    out.items = allocation::reovim_xrealloc(
                        out.items.cast(),
                        out.capacity * mem::size_of::<VirtChunk>(),
                        crate::api::helpers::helpers_hf::allocation(),
                    )
                    .cast();
                }
                out.items.add(out.size).write(item);
                out.size += 1;
            };
            for i in 0..chunks.size {
                let obj = *chunks.items.add(i);
                if obj.kind != 5 {
                    helpers::expected(
                        &crate::api::helpers::reovim_api_helpers_host,
                        err,
                        c"chunk".as_ptr().cast(),
                        helpers::typename(5),
                        helpers::typename(obj.kind),
                    );
                    return false;
                }
                let chunk = obj.data.array;
                if chunk.size == 0 || chunk.size > 2 || (*chunk.items).kind != 4 {
                    helpers::set_error(
                        &crate::api::helpers::reovim_api_helpers_host,
                        err,
                        1,
                        b"Invalid chunk: expected Array with 1 or 2 Strings",
                    );
                    return false;
                }
                let s = (*chunk.items).data.string;
                let mut id = -1;
                if chunk.size == 2 {
                    let obj = *chunk.items.add(1);
                    if obj.kind == 5 {
                        let a = obj.data.array;
                        for j in 0..a.size {
                            id = helpers::reovim_api_object_to_hl_id(
                                &raw const crate::api::helpers::reovim_api_helpers_host,
                                *a.items.add(j),
                                c"virt_text highlight".as_ptr().cast(),
                                err,
                            );
                            if (*err).kind != -1 {
                                return false;
                            }
                            if j < a.size - 1 {
                                push_chunk(VirtChunk {
                                    text: ptr::null_mut(),
                                    highlight: id,
                                });
                            }
                        }
                    } else {
                        id = helpers::reovim_api_object_to_hl_id(
                            &raw const crate::api::helpers::reovim_api_helpers_host,
                            obj,
                            c"virt_text highlight".as_ptr().cast(),
                            err,
                        );
                        if (*err).kind != -1 {
                            return false;
                        }
                    }
                }
                let text = crate::value::expression::text::reovim_transstr(
                    (&raw const reovim_text_host)
                        .cast::<crate::value::expression::text::TextHost>(),
                    if s.size > 0 {
                        s.data
                    } else {
                        c"".as_ptr().cast()
                    },
                    false,
                );
                w = w.wrapping_add(text_width(text) as i32);
                push_chunk(VirtChunk {
                    text,
                    highlight: id,
                });
            }
            true
        })();
        if !result {
            decoration::reovim_clear_virttext(
                &mut out,
                (&raw const reovim_decoration_host).cast::<crate::decoration::DecorationHost>(),
            );
        } else if !width.is_null() {
            *width = w;
        }
        out
    }
}
unsafe fn debug(buf: i32, keys: bool, dot: bool, err: *mut Error) -> String {
    unsafe {
        let b = helpers::reovim_api_find_buffer_by_handle(
            &raw const crate::api::helpers::reovim_api_helpers_host,
            buf,
            err,
        );
        if b.is_null() {
            return helpers::empty_string();
        }
        let tree = field::<marktree::Tree>(
            b,
            (*(&raw const reovim_decoration_host).cast::<crate::decoration::DecorationHost>())
                .buf_marktree(),
        );
        marktree::inspection::mt_inspect(
            tree,
            keys,
            dot,
            &*(&raw const crate::marktree::retired::REOVIM_MARKTREE_HOST)
                .cast::<marktree::TreeHost>(),
        )
    }
}
unsafe fn each_window(mut visit: impl FnMut(*mut c_void)) {
    unsafe {
        let wh = &*(&raw const reovim_window_host).cast::<WindowHost>();
        let mut tab = *wh.first_tab();
        while !tab.is_null() {
            let mut win = if tab == *wh.current_tab() {
                *wh.first_win()
            } else {
                *field::<*mut c_void>(tab, crate::value::window::TAB_FIRST)
            };
            while !win.is_null() {
                visit(win);
                win = *field::<*mut c_void>(win, crate::value::window::WIN_NEXT);
            }
            tab = *field::<*mut c_void>(tab, crate::value::window::TAB_NEXT);
        }
    }
}
unsafe fn buffer_has_namespace(win: *mut c_void, ns: u32) -> bool {
    unsafe {
        let buf = *field::<*mut c_void>(win, crate::value::window::WIN_BUFFER);
        let map = field::<Map>(buf, crate::extmark::NAMESPACE);
        !maps::reovim_map_ref(
            map,
            ptr::addr_of!(ns).cast(),
            4,
            0,
            4,
            ptr::null_mut(),
            crate::garray::array_host(),
        )
        .is_null()
    }
}
unsafe fn changed_window(win: *mut c_void) {
    unsafe {
        crate::cursor::viewport::reovim_changed_window_setting(
            win,
            (&raw const crate::cursor::viewport::retired::reovim_viewport_host),
        );
    }
}
unsafe fn ns_set(ns: i64, opts: *const NamespaceOptions, err: *mut Error) {
    unsafe {
        if !validate_namespace(ns, err) {
            return;
        }
        let ns = ns as u32;
        let opts = &*opts;
        let mut scoped = true;
        if opts.present & [1u64 << 1][NS_WINS] != 0 {
            scoped = opts.wins.size > 0;
            let mut windows: Set = mem::zeroed();
            for i in 0..opts.wins.size {
                let id = (*opts.wins.items.add(i)).data.integer as i32;
                let win = helpers::reovim_api_find_window_by_handle(
                    &raw const crate::api::helpers::reovim_api_helpers_host,
                    id,
                    err,
                );
                if win.is_null() {
                    maps::reovim_set_destroy(&mut windows, crate::garray::array_host());
                    return;
                }
                maps::reovim_set_put(
                    &mut windows,
                    ptr::addr_of!(win).cast(),
                    mem::size_of::<*mut c_void>(),
                    1,
                    ptr::null_mut(),
                    crate::garray::array_host(),
                );
            }
            each_window(|win| {
                let wanted = maps::reovim_set_has(
                    &mut windows,
                    ptr::addr_of!(win).cast(),
                    mem::size_of::<*mut c_void>(),
                    1,
                    crate::garray::array_host(),
                );
                let set = field::<Set>(win, 48usize);
                let present = has(set, ns);
                if wanted && !present {
                    insert(set, ns);
                    if buffer_has_namespace(win, ns) {
                        changed_window(win);
                    }
                }
                if has(set, ns) && !wanted {
                    delete(set, ns);
                    if buffer_has_namespace(win, ns) {
                        changed_window(win);
                    }
                }
            });
            maps::reovim_set_destroy(&mut windows, crate::garray::array_host());
        }
        let present = has(
            (&raw mut namespace_localscope).cast::<crate::maps::Set>(),
            ns,
        );
        if scoped && !present {
            insert(
                (&raw mut namespace_localscope).cast::<crate::maps::Set>(),
                ns,
            );
            each_window(|win| {
                if buffer_has_namespace(win, ns) {
                    changed_window(win);
                }
            });
        } else if !scoped && present {
            delete(
                (&raw mut namespace_localscope).cast::<crate::maps::Set>(),
                ns,
            );
            each_window(|win| {
                if buffer_has_namespace(win, ns) {
                    changed_window(win);
                }
            });
        }
    }
}
unsafe fn ns_get(ns: i64, arena: *mut Arena, err: *mut Error) -> NamespaceOptions {
    unsafe {
        let mut opts = NamespaceOptions {
            present: [1u64 << 1][NS_WINS],
            wins: helpers::empty_array(),
        };
        if !validate_namespace(ns, err)
            || !has(
                (&raw mut namespace_localscope).cast::<crate::maps::Set>(),
                ns as u32,
            )
        {
            return opts;
        }
        let mut count = 0;
        each_window(|win| {
            if has(field::<Set>(win, 48usize), ns as u32) {
                count += 1;
            }
        });
        let mut wins =
            helpers::arena_array(&crate::api::helpers::reovim_api_helpers_host, arena, count);
        each_window(|win| {
            if has(field::<Set>(win, 48usize), ns as u32) {
                add(
                    &mut wins,
                    integer(*field::<i32>(win, crate::value::window::WIN_HANDLE) as i64),
                );
            }
        });
        opts.wins = wins;
        opts
    }
}
macro_rules! export {($name:ident,$kernel:ident,($($arg:ident:$ty:ty),*)->$ret:ty)=>{
/// # Safety
/// Host and arguments obey the original public extmark API ABI and ownership.
pub(crate) unsafe fn $name($($arg:$ty),*)->$ret {unsafe {$kernel($($arg),*)}}
}}
export!(reovim_api_extmark_free_all,free_all,()->());
export!(reovim_api_create_namespace,create_namespace,(name:String)->i64);
export!(reovim_api_virt_text_to_array,virtual_to_array,(vt:NativeVec<VirtChunk>,hl_name:bool,arena:*mut Arena)->Array);
export!(reovim_api_ns_initialized,valid,(ns:u32)->bool);
export!(reovim_api_clear_namespace,clear,(buf:i32,ns:i64,start:i64,end:i64,err:*mut Error)->());
export!(reovim_api_parse_virt_text,parse_text,(chunks:Array,err:*mut Error,width:*mut i32)->NativeVec<VirtChunk>);
unsafe fn range(err: *mut Error, name: &CStr) -> bool {
    unsafe {
        helpers::invalid(
            &crate::api::helpers::reovim_api_helpers_host,
            err,
            name.as_ptr().cast(),
            c"out of range".as_ptr().cast(),
            0,
            false,
        );
        false
    }
}
fn inline_highlight() -> decoration::InlineHighlight {
    decoration::InlineHighlight {
        flags: 0,
        priority: 0x1000,
        highlight: 0,
        conceal_char: 0,
    }
}
fn sign_highlight() -> decoration::SignHighlight {
    decoration::SignHighlight {
        flags: 0,
        priority: 0x1000,
        highlight: 0,
        text: [0; 2],
        sign_name: ptr::null_mut(),
        sign_add_id: 0,
        number_highlight: 0,
        line_highlight: 0,
        cursorline_highlight: 0,
        next: u32::MAX,
        url: ptr::null(),
    }
}
unsafe fn set_mark(
    buf: i32,
    ns: i64,
    mut line: i64,
    mut col: i64,
    opts: *mut SetOptions,
    err: *mut Error,
) -> i64 {
    unsafe {
        let a = &crate::api::helpers::reovim_api_helpers_host;
        let mut hl = inline_highlight();
        let mut sign = sign_highlight();
        let mut vt: decoration::VirtText = mem::zeroed();
        vt.priority = 0x1000;
        let mut vl = vt;
        vl.flags = 1;
        let mut url = ptr::null_mut();
        let mut has_hl = false;
        let mut multiple = false;
        let result = (|| -> Result<u32, ()> {
            let b = helpers::reovim_api_find_buffer_by_handle(
                &raw const crate::api::helpers::reovim_api_helpers_host,
                buf,
                err,
            );
            if b.is_null() || !validate_namespace(ns, err) {
                return Err(());
            }
            let o = &mut *opts;
            let has = |n: usize| o.present & SET_BITS[n] != 0;
            let mut id = 0;
            if has(SET_ID) {
                if o.id <= 0 {
                    helpers::expected(
                        a,
                        err,
                        c"id".as_ptr().cast(),
                        c"positive Integer".as_ptr().cast(),
                        ptr::null(),
                    );
                    return Err(());
                }
                id = o.id as u32;
            }
            let mut line2 = -1;
            let mut alias = false;
            if has(SET_END_LINE) {
                if has(SET_END_ROW) {
                    helpers::set_error(a, err, 1, b"cannot use both 'end_row' and 'end_line'");
                    return Err(());
                }
                o.end_row = o.end_line;
                alias = true;
            }
            let strict = !has(SET_STRICT) || o.strict;
            let count = *field::<i32>(b, crate::api::helpers::BUFFER_LINES) as i64;
            if has(SET_END_ROW) || alias {
                let val = o.end_row;
                if val < 0 || (val > count && strict) {
                    range(err, c"end_row");
                    return Err(());
                }
                line2 = val as i32;
            }
            let mut col2 = -1;
            if has(SET_END_COL) {
                let v = o.end_col;
                if v < -1 || v > crate::api::helpers::helpers_hf::max_column() {
                    range(err, c"end_col");
                    return Err(());
                }
                col2 = if v == -1 {
                    crate::api::helpers::helpers_hf::max_column() as i32
                } else {
                    v as i32
                };
            }
            if has(SET_HL_GROUP) {
                if o.hl_group.kind == 5 {
                    let arr = o.hl_group.data.array;
                    if arr.size > 0 {
                        hl.highlight = helpers::reovim_api_object_to_hl_id(
                            &raw const crate::api::helpers::reovim_api_helpers_host,
                            *arr.items,
                            c"hl_group item".as_ptr().cast(),
                            err,
                        );
                        if (*err).kind != -1 {
                            return Err(());
                        }
                    }
                    for i in 1..arr.size {
                        let id = helpers::reovim_api_object_to_hl_id(
                            &raw const crate::api::helpers::reovim_api_helpers_host,
                            *arr.items.add(i),
                            c"hl_group item".as_ptr().cast(),
                            err,
                        );
                        if (*err).kind != -1 {
                            return Err(());
                        }
                        if id != 0 {
                            multiple = true;
                        }
                    }
                } else {
                    hl.highlight = helpers::reovim_api_object_to_hl_id(
                        &raw const crate::api::helpers::reovim_api_helpers_host,
                        o.hl_group,
                        c"hl_group".as_ptr().cast(),
                        err,
                    );
                    if (*err).kind != -1 {
                        return Err(());
                    }
                }
                has_hl = hl.highlight > 0;
            }
            sign.highlight = o.sign_hl_group as i32;
            sign.cursorline_highlight = o.cursorline_hl_group as i32;
            sign.number_highlight = o.number_hl_group as i32;
            sign.line_highlight = o.line_hl_group as i32;
            if sign.highlight != 0
                || sign.cursorline_highlight != 0
                || sign.number_highlight != 0
                || sign.line_highlight != 0
            {
                sign.flags |= 1;
            }
            if has(SET_CONCEAL) {
                hl.flags |= 64;
                has_hl = true;
                if o.conceal.size > 0 {
                    let mut ch = 0;
                    hl.conceal_char = crate::grid::controller::api_schar(
                        o.conceal.data,
                        &mut ch,
                        (*(&raw const reovim_decoration_host)
                            .cast::<crate::decoration::DecorationHost>())
                        .grids(),
                    );
                    if hl.conceal_char == 0
                        || !crate::unicode::reovim_isprint(
                            ch,
                            (*(&raw const reovim_text_host)
                                .cast::<crate::value::expression::text::TextHost>())
                            .chartab(),
                        )
                    {
                        helpers::set_error(a, err, 1, b"conceal char has to be printable");
                        return Err(());
                    }
                }
            }
            if has(SET_CONCEAL_LINES) {
                hl.flags |= 128;
                has_hl = true;
                if o.conceal_lines.size > 0 && *o.conceal_lines.data != 0 {
                    helpers::set_error(a, err, 1, b"conceal_lines has to be an empty string");
                    return Err(());
                }
            }
            if has(SET_VIRT_TEXT) {
                vt.data.text = parse_text(o.virt_text, err, &mut vt.width);
                if (*err).kind != -1 {
                    return Err(());
                }
            }
            if has(SET_VIRT_TEXT_POS) {
                vt.position = match helpers::bytes(o.virt_text_pos.data) {
                    b"eol" => 0,
                    b"eol_right_align" => 1,
                    b"inline" => 2,
                    b"overlay" => 3,
                    b"right_align" => 4,
                    _ => {
                        helpers::invalid(
                            a,
                            err,
                            c"virt_text_pos".as_ptr().cast(),
                            o.virt_text_pos.data,
                            0,
                            true,
                        );
                        return Err(());
                    }
                };
            }
            if has(SET_VIRT_TEXT_WIN_COL) {
                vt.col = o.virt_text_win_col as i32;
                vt.position = 5;
            }
            if o.hl_eol {
                hl.flags |= 2;
            }
            if o.virt_text_hide {
                vt.flags |= 2;
            }
            if o.virt_text_repeat_linebreak {
                vt.flags |= 8;
            }
            if has(SET_HL_MODE) {
                vt.hl_mode = match helpers::bytes(o.hl_mode.data) {
                    b"replace" => 1,
                    b"combine" => 2,
                    b"blend" => {
                        if vt.position == 2 {
                            helpers::set_error(
                                a,
                                err,
                                1,
                                b"cannot use 'blend' hl_mode with inline virtual text",
                            );
                            return Err(());
                        }
                        3
                    }
                    _ => {
                        helpers::invalid(
                            a,
                            err,
                            c"hl_mode".as_ptr().cast(),
                            o.hl_mode.data,
                            0,
                            true,
                        );
                        return Err(());
                    }
                };
            }
            let mut flags = if o.virt_lines_leftcol { 1 } else { 0 };
            if has(SET_VIRT_LINES_OVERFLOW) {
                match helpers::bytes(o.virt_lines_overflow.data) {
                    b"scroll" => flags |= 2,
                    b"trunc" => {}
                    _ => {
                        helpers::invalid(
                            a,
                            err,
                            c"virt_lines_overflow".as_ptr().cast(),
                            o.virt_lines_overflow.data,
                            0,
                            true,
                        );
                        return Err(());
                    }
                }
            }
            if has(SET_VIRT_LINES) {
                let lines = o.virt_lines;
                for i in 0..lines.size {
                    let obj = *lines.items.add(i);
                    if obj.kind != 5 {
                        helpers::expected(
                            a,
                            err,
                            c"virt_text_line".as_ptr().cast(),
                            helpers::typename(5),
                            helpers::typename(obj.kind),
                        );
                        return Err(());
                    }
                    let mut width = 0;
                    let text = parse_text(obj.data.array, err, &mut width);
                    push(
                        &mut vl.data.lines,
                        decoration::VirtLine { line: text, flags },
                    );
                    if (*err).kind != -1 {
                        return Err(());
                    }
                }
            }
            if o.virt_lines_above {
                vl.flags |= 4;
            }
            if has(SET_PRIORITY) {
                if o.priority < 0 || o.priority > u16::MAX as i64 {
                    range(err, c"priority");
                    return Err(());
                }
                hl.priority = o.priority as u16;
                sign.priority = hl.priority;
                vt.priority = hl.priority;
                vl.priority = hl.priority;
            }
            if has(SET_SIGN_TEXT) {
                sign.text[0] = 0;
                if crate::signs::abi::reovim_sign_init_sign_text(
                    ptr::null_mut(),
                    sign.text.as_mut_ptr(),
                    o.sign_text.data,
                    &raw const crate::signs::retired::reovim_sign_host,
                ) == 0
                {
                    helpers::invalid(
                        a,
                        err,
                        c"sign_text".as_ptr().cast(),
                        c"".as_ptr().cast(),
                        0,
                        true,
                    );
                    return Err(());
                }
                sign.flags |= 1;
            }
            let right = !has(SET_RIGHT_GRAVITY) || o.right_gravity;
            if line2 == -1 && col2 == -1 && has(SET_END_RIGHT_GRAVITY) {
                helpers::set_error(
                    a,
                    err,
                    1,
                    b"cannot set end_right_gravity without end_row or end_col",
                );
                return Err(());
            }
            let mut len = 0;
            if has(SET_SPELL) {
                hl.flags |= if o.spell { 16 } else { 32 };
                has_hl = true;
            }
            if has(SET_URL) {
                url = helpers::reovim_api_string_to_cstr(
                    &raw const crate::api::helpers::reovim_api_helpers_host,
                    o.url,
                );
                has_hl = true;
            }
            if o.ui_watched {
                hl.flags |= 4;
                if vt.position == 3 {
                    hl.flags |= 8;
                }
                has_hl = true;
            }
            if line < 0 {
                range(err, c"line");
                return Err(());
            }
            if line > count {
                if strict {
                    range(err, c"line");
                    return Err(());
                }
                line = count;
            } else if line < count {
                len = if o.ephemeral {
                    crate::api::helpers::helpers_hf::max_column() as i32
                } else {
                    crate::storage::memline::reovim_ml_get_length(
                        b,
                        line as i32 + 1,
                        crate::api::helpers::helpers_hf::storage(),
                    )
                };
            }
            if col == -1 {
                col = len as i64;
            } else if col > len as i64 {
                if strict {
                    range(err, c"col");
                    return Err(());
                }
                col = len as i64;
            } else if col < -1 {
                range(err, c"col");
                return Err(());
            }
            if col2 >= 0 {
                if line2 >= 0 && (line2 as i64) < count {
                    len = if o.ephemeral {
                        crate::api::helpers::helpers_hf::max_column() as i32
                    } else {
                        crate::storage::memline::reovim_ml_get_length(
                            b,
                            line2 + 1,
                            crate::api::helpers::helpers_hf::storage(),
                        )
                    };
                } else if line2 as i64 == count {
                    len = 0;
                } else {
                    line2 = line as i32;
                }
                if col2 > len {
                    if strict {
                        range(err, c"end_col");
                        return Err(());
                    }
                    col2 = len;
                }
            } else if line2 >= 0 {
                col2 = 0;
            }
            let _dh =
                &*(&raw const reovim_decoration_host).cast::<crate::decoration::DecorationHost>();
            let state = (&raw mut crate::startup::globals_retired::decor_state)
                .cast::<decoration::DecorState>();
            let win = (*state).window;
            if o.ephemeral
                && !win.is_null()
                && *field::<*mut c_void>(win, crate::value::window::WIN_BUFFER) == b
            {
                let r = line as i32;
                let c = col as i32;
                if line2 == -1 {
                    line2 = r;
                    col2 = c;
                }
                let mut sub = 0;
                if has(SET__SUBPRIORITY) {
                    if o._subpriority < 0 || o._subpriority > u16::MAX as i64 {
                        range(err, c"_subpriority");
                        return Err(());
                    }
                    sub = o._subpriority as u16;
                }
                if vt.data.text.size > 0 {
                    let p = decoration_lifecycle::reovim_decor_put_vt(vt, ptr::null_mut());
                    decoration::reovim_decor_range_add_virt(
                        state,
                        r,
                        c,
                        line2,
                        col2,
                        p,
                        true,
                        (&raw const reovim_decoration_host)
                            .cast::<crate::decoration::DecorationHost>(),
                    );
                }
                if vl.data.lines.size > 0 {
                    let p = decoration_lifecycle::reovim_decor_put_vt(vl, ptr::null_mut());
                    decoration::reovim_decor_range_add_virt(
                        state,
                        r,
                        c,
                        line2,
                        col2,
                        p,
                        true,
                        (&raw const reovim_decoration_host)
                            .cast::<crate::decoration::DecorationHost>(),
                    );
                }
                if has_hl {
                    let mut sh = decoration::reovim_decor_sh_from_inline(
                        hl,
                        (&raw const reovim_decoration_host)
                            .cast::<crate::decoration::DecorationHost>(),
                    );
                    sh.url = url;
                    decoration::reovim_decor_range_add_sh(
                        state,
                        r,
                        c,
                        line2,
                        col2,
                        &mut sh,
                        true,
                        ns as u32,
                        id,
                        sub,
                        (&raw const reovim_decoration_host)
                            .cast::<crate::decoration::DecorationHost>(),
                    );
                }
            } else {
                if o.ephemeral {
                    helpers::set_error(
                        a,
                        err,
                        0,
                        b"cannot set emphemeral mark outside of a decoration provider",
                    );
                    return Err(());
                }
                let mut decor_flags = 0u16;
                let mut allocated = ptr::null_mut();
                if vt.data.text.size > 0 {
                    allocated = decoration_lifecycle::reovim_decor_put_vt(vt, allocated);
                    if vt.position == 2 {
                        decor_flags |= 1 << 12;
                    }
                }
                if vl.data.lines.size > 0 {
                    allocated = decoration_lifecycle::reovim_decor_put_vt(vl, allocated);
                    decor_flags |= 1 << 11;
                }
                let mut indexed = u32::MAX;
                if sign.flags & 1 != 0 {
                    sign.next = indexed;
                    indexed = decoration::reovim_decor_put_sh(
                        sign,
                        (&raw const reovim_decoration_host)
                            .cast::<crate::decoration::DecorationHost>(),
                    );
                    if sign.text[0] != 0 {
                        decor_flags |= 1 << 9;
                    }
                    if sign.number_highlight != 0
                        || sign.line_highlight != 0
                        || sign.cursorline_highlight != 0
                    {
                        decor_flags |= 1 << 10;
                    }
                }
                if multiple {
                    let arr = o.hl_group.data.array;
                    for i in (1..arr.size).rev() {
                        let id = helpers::reovim_api_object_to_hl_id(
                            &raw const crate::api::helpers::reovim_api_helpers_host,
                            *arr.items.add(i),
                            c"hl_group item".as_ptr().cast(),
                            err,
                        );
                        if id > 0 {
                            let mut sh = sign_highlight();
                            sh.highlight = id;
                            sh.flags = if o.hl_eol { 2 } else { 0 };
                            sh.next = indexed;
                            indexed = decoration::reovim_decor_put_sh(
                                sh,
                                (&raw const reovim_decoration_host)
                                    .cast::<crate::decoration::DecorationHost>(),
                            );
                            decor_flags |= 1 << 8;
                        }
                    }
                }
                if hl.flags & 128 != 0 {
                    decor_flags |= 1 << 13;
                }
                let mut decor = InlineDecoration {
                    ext: false,
                    data: InlineData {
                        highlight: inline_highlight(),
                    },
                };
                if !allocated.is_null()
                    || indexed != u32::MAX
                    || !url.is_null()
                    || crate::grid::controller::abi::reovim_grid_schar_high(
                        hl.conceal_char,
                        &raw const crate::grid::retired::reovim_grid_host,
                    )
                {
                    if has_hl {
                        let mut sh = decoration::reovim_decor_sh_from_inline(
                            hl,
                            (&raw const reovim_decoration_host)
                                .cast::<crate::decoration::DecorationHost>(),
                        );
                        sh.url = url;
                        sh.next = indexed;
                        indexed = decoration::reovim_decor_put_sh(
                            sh,
                            (&raw const reovim_decoration_host)
                                .cast::<crate::decoration::DecorationHost>(),
                        );
                    }
                    decor.ext = true;
                    decor.data.ext = decoration::ExtDecoration {
                        sign_index: indexed,
                        virtual_text: allocated,
                    };
                } else {
                    decor.data.highlight = hl;
                }
                if has_hl {
                    decor_flags |= 1 << 8;
                }
                marks::extmark_set(
                    b,
                    ns as u32,
                    &mut id,
                    line as i32,
                    col as i32,
                    line2,
                    col2,
                    decor,
                    decor_flags,
                    right,
                    o.end_right_gravity,
                    !(!has(SET_UNDO_RESTORE) || o.undo_restore),
                    o.invalidate,
                    err.cast(),
                );
                if (*err).kind != -1 {
                    decoration::reovim_decor_free(
                        decor,
                        (&raw const reovim_decoration_host)
                            .cast::<crate::decoration::DecorationHost>(),
                    );
                    return Ok(0);
                }
            }
            Ok(id)
        })();
        match result {
            Ok(id) => id as i64,
            Err(()) => {
                decoration::reovim_clear_virttext(
                    &mut vt.data.text,
                    (&raw const reovim_decoration_host).cast::<crate::decoration::DecorationHost>(),
                );
                decoration::reovim_clear_virtlines(
                    &mut vl.data.lines,
                    (&raw const reovim_decoration_host).cast::<crate::decoration::DecorationHost>(),
                );
                if !url.is_null() {
                    allocation::reovim_xfree(
                        url.cast(),
                        crate::api::helpers::helpers_hf::allocation(),
                    );
                }
                0
            }
        }
    }
}

unsafe fn text_width(p: *const u8) -> usize {
    unsafe {
        // Empty translated text has no cell or option-dependent width.
        if *p == 0 {
            return 0;
        }
        let g = &crate::grid::retired::reovim_grid_host;
        let o = &*g.options();
        let widths = crate::value::mbyte::retired::reovim_width_options();
        crate::unicode::reovim_string_cells(
            p,
            0,
            false,
            &widths,
            o.unicode_property(),
            crate::grapheme::utf8proc_grapheme_break_stateful,
            *g.arabic() != 0 && *g.bidi() == 0,
        )
    }
}
/// # Safety
/// Name is borrowed and namespaces are exclusively owned by the editor.
pub unsafe extern "C" fn reovim_api_create_namespace_native(name: String) -> i64 {
    unsafe { create_namespace(name) }
}
/// # Safety
/// Called within the editor's namespace lifecycle.
pub unsafe extern "C" fn reovim_api_create_anonymous_namespace_native() -> i32 {
    unsafe { create_namespace(helpers::empty_string()) as i32 }
}
/// # Safety
/// Namespace metadata and fallback string are borrowed.
pub unsafe extern "C" fn reovim_api_describe_ns_native(ns: i32, unknown: *const u8) -> *const u8 {
    unsafe { describe(ns, unknown) }
}
/// # Safety
/// Virtual text and arena obey Native decoration ownership.
pub unsafe extern "C" fn reovim_api_virt_text_to_array_native(
    vt: NativeVec<VirtChunk>,
    hl_name: bool,
    arena: *mut Arena,
) -> Array {
    unsafe { virtual_to_array(vt, hl_name, arena) }
}

// Retired `api/extmark.c`: the host table and the C entry points now live here.
// SAFETY: the table is immutable; its pointers name process-lifetime Native objects.
/// `reovim_api_extmark_host` from the retired `api/extmark.c`; every scalar is the
/// value of the original C initializer (checked by `tests/api_retired_buffer_verify.py`).
macro_rules! entry {($c:literal,$name:ident,$kernel:ident,($($arg:ident:$ty:ty),*)->$ret:ty)=>{
/// # Safety
/// Retains the C entry point of the retired `api/extmark.c`.
pub unsafe extern "C" fn $name($($arg:$ty),*)->$ret {unsafe {$kernel($($arg),*)}}
}}
macro_rules! entry_export {($c:literal,$name:ident,$kernel:ident,($($arg:ident:$ty:ty),*)->$ret:ty)=>{
/// # Safety
/// Retains the C entry point of the retired `api/extmark.c`.
#[unsafe(export_name = $c)]pub unsafe extern "C" fn $name($($arg:$ty),*)->$ret {unsafe {$kernel($($arg),*)}}
}}
entry!("api_extmark_free_all_mem",entry_api_extmark_free_all_mem,free_all,()->());
entry_export!("nvim_create_namespace",entry_nvim_create_namespace,create_namespace,(name:String)->i64);
entry!("nvim_get_namespaces",entry_nvim_get_namespaces,namespaces,(arena:*mut Arena)->Dict);
entry!("describe_ns",entry_describe_ns,describe,(ns:i32,unknown:*const u8)->*const u8);
entry!("ns_initialized",entry_ns_initialized,valid,(ns:u32)->bool);
entry!("virt_text_to_array",entry_virt_text_to_array,virtual_to_array,(vt:NativeVec<VirtChunk>,hl_name:bool,arena:*mut Arena)->Array);
entry!("nvim_buf_get_extmark_by_id",entry_nvim_buf_get_extmark_by_id,get_one,(buf:i32,ns:i64,id:i64,opts:*const GetOne,arena:*mut Arena,err:*mut Error)->Array);
entry!("nvim_buf_get_extmarks",entry_nvim_buf_get_extmarks,get_many,(buf:i32,ns:i64,start:Object,end:Object,opts:*const GetMany,arena:*mut Arena,err:*mut Error)->Array);
entry!("nvim_buf_set_extmark",entry_nvim_buf_set_extmark,set_mark,(buf:i32,ns:i64,line:i64,col:i64,opts:*mut SetOptions,err:*mut Error)->i64);
entry!("nvim_buf_del_extmark",entry_nvim_buf_del_extmark,del,(buf:i32,ns:i64,id:i64,err:*mut Error)->bool);
entry!("nvim_buf_clear_namespace",entry_nvim_buf_clear_namespace,clear,(buf:i32,ns:i64,start:i64,end:i64,err:*mut Error)->());
entry!("nvim_set_decoration_provider",entry_nvim_set_decoration_provider,provider,(ns:i64,opts:*mut ProviderOptions,err:*mut Error)->());
entry!("parse_virt_text",entry_parse_virt_text,parse_text,(chunks:Array,err:*mut Error,width:*mut i32)->NativeVec<VirtChunk>);
entry!("nvim__buf_debug_extmarks",entry_nvim_buf_debug_extmarks,debug,(buf:i32,keys:bool,dot:bool,err:*mut Error)->String);
entry!("nvim__ns_set",entry_nvim_ns_set,ns_set,(ns:i64,opts:*const NamespaceOptions,err:*mut Error)->());
entry!("nvim__ns_get",entry_nvim_ns_get,ns_get,(ns:i64,arena:*mut Arena,err:*mut Error)->NamespaceOptions);

const SET_BITS: [u64; 35] = [
    super::keydict_masks::set_extmark::BIT_ID,
    super::keydict_masks::set_extmark::BIT_END_LINE,
    super::keydict_masks::set_extmark::BIT_END_ROW,
    super::keydict_masks::set_extmark::BIT_END_COL,
    super::keydict_masks::set_extmark::BIT_HL_GROUP,
    super::keydict_masks::set_extmark::BIT_VIRT_TEXT,
    super::keydict_masks::set_extmark::BIT_VIRT_TEXT_POS,
    super::keydict_masks::set_extmark::BIT_VIRT_TEXT_WIN_COL,
    super::keydict_masks::set_extmark::BIT_VIRT_TEXT_HIDE,
    super::keydict_masks::set_extmark::BIT_VIRT_TEXT_REPEAT_LINEBREAK,
    super::keydict_masks::set_extmark::BIT_HL_EOL,
    super::keydict_masks::set_extmark::BIT_HL_MODE,
    super::keydict_masks::set_extmark::BIT_INVALIDATE,
    super::keydict_masks::set_extmark::BIT_EPHEMERAL,
    super::keydict_masks::set_extmark::BIT_PRIORITY,
    super::keydict_masks::set_extmark::BIT_RIGHT_GRAVITY,
    super::keydict_masks::set_extmark::BIT_END_RIGHT_GRAVITY,
    super::keydict_masks::set_extmark::BIT_VIRT_LINES,
    super::keydict_masks::set_extmark::BIT_VIRT_LINES_ABOVE,
    super::keydict_masks::set_extmark::BIT_VIRT_LINES_LEFTCOL,
    super::keydict_masks::set_extmark::BIT_VIRT_LINES_OVERFLOW,
    super::keydict_masks::set_extmark::BIT_STRICT,
    super::keydict_masks::set_extmark::BIT_SIGN_TEXT,
    super::keydict_masks::set_extmark::BIT_SIGN_HL_GROUP,
    super::keydict_masks::set_extmark::BIT_NUMBER_HL_GROUP,
    super::keydict_masks::set_extmark::BIT_LINE_HL_GROUP,
    super::keydict_masks::set_extmark::BIT_CURSORLINE_HL_GROUP,
    super::keydict_masks::set_extmark::BIT_CONCEAL,
    super::keydict_masks::set_extmark::BIT_CONCEAL_LINES,
    super::keydict_masks::set_extmark::BIT_SPELL,
    super::keydict_masks::set_extmark::BIT_UI_WATCHED,
    super::keydict_masks::set_extmark::BIT_UNDO_RESTORE,
    super::keydict_masks::set_extmark::BIT_URL,
    super::keydict_masks::set_extmark::BIT_SCOPED,
    super::keydict_masks::set_extmark::BIT__SUBPRIORITY,
];

/// Bulk-sets diagnostic location extmarks (`invalidate = true`, default gravity) for `buf`/`ns`.
///
/// Mirrors `vim.diagnostic.set()`'s clamping and multiline `end_col == 0` adjustment logic while
/// querying line lengths directly from memline instead of materializing all lines in Lua.
/// Returns `false` (leaving no API error leaked) if any coordinate or buffer state requires the
/// Lua fallback path.
///
/// # Safety
/// Must be called on the main editor thread with live Neovim state.
pub unsafe fn set_diag_location_extmarks(
    buf: i32,
    ns: i64,
    items: &[(i32, i32, Option<i32>, Option<i32>)],
    out_ids: &mut Vec<u32>,
) -> bool {
    // SAFETY: Caller runs on the main editor thread with live host/buffer state.
    unsafe {
        let mut err = Error {
            kind: -1,
            message: ptr::null_mut(),
        };
        let b = helpers::reovim_api_find_buffer_by_handle(
            &raw const crate::api::helpers::reovim_api_helpers_host,
            buf,
            &mut err,
        );
        if b.is_null() || !validate_namespace(ns, &mut err) {
            if err.kind != -1 {
                helpers::api_clear_error(&mut err);
            }
            return false;
        }
        let count = *field::<i32>(b, crate::api::helpers::BUFFER_LINES);
        if count <= 0 {
            return false;
        }
        let last_row = count - 1;
        let storage = crate::api::helpers::helpers_hf::storage();
        // Pass 1: resolve and validate all coordinates before mutating the marktree or ID counter.
        let mut resolved = Vec::with_capacity(items.len());
        for &(lnum, col_in, end_lnum_in, end_col_in) in items {
            let row = lnum.clamp(0, last_row);
            let row_len = crate::storage::memline::reovim_ml_get_length(b, row + 1, storage);
            let col = col_in.min(row_len - 1).max(0);

            let mut end_row = end_lnum_in.unwrap_or(row).clamp(0, last_row);
            let end_row_len = if end_row == row {
                row_len
            } else {
                crate::storage::memline::reovim_ml_get_length(b, end_row + 1, storage)
            };
            let mut end_col = end_col_in.unwrap_or(col).min(end_row_len).max(0);

            if end_row == row {
                if end_col == col {
                    end_col = (end_col + 1).min(end_row_len);
                }
            } else if end_col == 0 {
                end_row -= 1;
                if end_row < 0 {
                    return false;
                }
                end_col = crate::storage::memline::reovim_ml_get_length(b, end_row + 1, storage);
            }

            if end_row < row || (end_row == row && end_col < col) {
                return false;
            }
            resolved.push((row, col, end_row, end_col));
        }

        // Pass 2: insert all validated extmarks.
        let decor = InlineDecoration {
            ext: false,
            data: InlineData {
                highlight: inline_highlight(),
            },
        };
        out_ids.clear();
        out_ids.reserve(resolved.len());
        for (row, col, end_row, end_col) in resolved {
            let mut id = 0u32;
            marks::extmark_set(
                b,
                ns as u32,
                &mut id,
                row,
                col,
                end_row,
                end_col,
                decor,
                0,
                true,
                false,
                false,
                true,
                (&raw mut err).cast(),
            );
            if err.kind != -1 {
                helpers::api_clear_error(&mut err);
                return false;
            }
            out_ids.push(id);
        }
        true
    }
}

/// Position encoding used by LSP diagnostic and semantic token protocols.
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum OffsetEncoding {
    Utf8,
    Utf16,
    Utf32,
}

fn str_utfindex(line: &[u8], enc: OffsetEncoding) -> usize {
    match enc {
        OffsetEncoding::Utf8 => line.len(),
        OffsetEncoding::Utf16 | OffsetEncoding::Utf32 => {
            let mut i = 0usize;
            let mut units = 0usize;
            let len = line.len();
            while i < len {
                let b = line[i];
                if b < 0x80 {
                    i += 1;
                    units += 1;
                } else {
                    let ch_len = if b < 0xE0 {
                        2
                    } else if b < 0xF0 {
                        3
                    } else if b < 0xF8 {
                        4
                    } else {
                        1
                    };
                    i = (i + ch_len).min(len);
                    units += if matches!(enc, OffsetEncoding::Utf16) && ch_len == 4 {
                        2
                    } else {
                        1
                    };
                }
            }
            units
        }
    }
}

fn str_byteindex(line: &[u8], enc: OffsetEncoding, target: i32) -> usize {
    if target <= 0 {
        return 0;
    }
    let target = target as usize;
    match enc {
        OffsetEncoding::Utf8 => target.min(line.len()),
        OffsetEncoding::Utf16 | OffsetEncoding::Utf32 => {
            let mut byte_idx = 0usize;
            let mut units = 0usize;
            let len = line.len();
            while byte_idx < len && units < target {
                let b = line[byte_idx];
                if b < 0x80 {
                    byte_idx += 1;
                    units += 1;
                } else {
                    let ch_len = if b < 0xE0 {
                        2
                    } else if b < 0xF0 {
                        3
                    } else if b < 0xF8 {
                        4
                    } else {
                        1
                    };
                    byte_idx = (byte_idx + ch_len).min(len);
                    units += if matches!(enc, OffsetEncoding::Utf16) && ch_len == 4 {
                        2
                    } else {
                        1
                    };
                }
            }
            byte_idx
        }
    }
}

/// Returns the line count of `buf` if it exists and is loaded, or `None` otherwise.
///
/// # Safety
/// Must be called on the main editor thread with live Neovim state.
pub unsafe fn buf_loaded_line_count(buf: i32) -> Option<i32> {
    // SAFETY: Caller runs on the main editor thread with live host/buffer state.
    unsafe {
        let mut err = Error {
            kind: -1,
            message: ptr::null_mut(),
        };
        let b = helpers::reovim_api_find_buffer_by_handle(
            &raw const crate::api::helpers::reovim_api_helpers_host,
            buf,
            &mut err,
        );
        if err.kind != -1 {
            helpers::api_clear_error(&mut err);
            return None;
        }
        if b.is_null() {
            return None;
        }
        let memfile = *field::<*mut c_void>(b, crate::value::window::BUFFER_MEMFILE);
        if memfile.is_null() {
            return None;
        }
        Some(*field::<i32>(b, crate::api::helpers::BUFFER_LINES))
    }
}

/// Converts LSP `(start_line, start_char, end_line, end_char)` ranges into byte columns
/// `(start_col, end_col)` directly from memline for a loaded buffer.
///
/// Returns `false` if the buffer does not exist or is not loaded.
///
/// # Safety
/// Must be called on the main editor thread with live Neovim state.
pub unsafe fn resolve_lsp_ranges(
    buf: i32,
    encoding: OffsetEncoding,
    ranges: &[(i32, i32, i32, i32)],
    out_cols: &mut Vec<(i32, i32)>,
) -> bool {
    // SAFETY: Caller runs on the main editor thread with live host/buffer state.
    unsafe {
        let mut err = Error {
            kind: -1,
            message: ptr::null_mut(),
        };
        let b = helpers::reovim_api_find_buffer_by_handle(
            &raw const crate::api::helpers::reovim_api_helpers_host,
            buf,
            &mut err,
        );
        if err.kind != -1 {
            helpers::api_clear_error(&mut err);
            return false;
        }
        if b.is_null() {
            return false;
        }
        let memfile = *field::<*mut c_void>(b, crate::value::window::BUFFER_MEMFILE);
        if memfile.is_null() {
            return false;
        }
        let count = *field::<i32>(b, crate::api::helpers::BUFFER_LINES);
        let storage = crate::api::helpers::helpers_hf::storage();
        out_cols.clear();
        out_cols.reserve(ranges.len());

        let get_line_bytes = |lnum: i32| -> &[u8] {
            if lnum < 0 || lnum >= count {
                &[]
            } else {
                let len = crate::storage::memline::reovim_ml_get_length(b, lnum + 1, storage);
                if len <= 0 {
                    &[]
                } else {
                    let ptr = crate::storage::memline::reovim_ml_get_buf(b, lnum + 1, storage);
                    if ptr.is_null() {
                        &[]
                    } else {
                        core::slice::from_raw_parts(ptr, len as usize)
                    }
                }
            }
        };

        for &(start_line, start_char, end_line, end_char) in ranges {
            let start_bytes = get_line_bytes(start_line);
            let start_col = str_byteindex(start_bytes, encoding, start_char) as i32;
            let end_col = if end_line == start_line {
                str_byteindex(start_bytes, encoding, end_char) as i32
            } else {
                let end_bytes = get_line_bytes(end_line);
                str_byteindex(end_bytes, encoding, end_char) as i32
            };
            out_cols.push((start_col, end_col));
        }
        true
    }
}

unsafe fn resolve_hl_group_name(name: &str, err: &mut Error) -> Option<i32> {
    // SAFETY: Caller passes a live main-thread Error and valid UTF-8 highlight group name.
    unsafe {
        let obj = Object {
            kind: 4,
            data: ApiData {
                string: String {
                    data: name.as_ptr().cast_mut(),
                    size: name.len(),
                },
            },
        };
        let id = helpers::reovim_api_object_to_hl_id(
            &raw const crate::api::helpers::reovim_api_helpers_host,
            obj,
            c"hl_group".as_ptr().cast(),
            err,
        );
        if err.kind != -1 {
            helpers::api_clear_error(err);
            return None;
        }
        Some(id)
    }
}

/// Decodes LSP delta-encoded semantic tokens and applies all highlight extmarks directly
/// in Rust in one pass (mirroring `vim.lsp.semantic_tokens` when no `LspTokenUpdate`
/// autocmd is active and `nvim_buf_set_extmark` is unpatched).
///
/// Returns `false` if any argument or buffer state requires the Lua fallback path.
///
/// # Safety
/// Must be called on the main editor thread with live Neovim state.
pub unsafe fn apply_semantic_tokens_batch(
    buf: i32,
    ns: i64,
    data: &[i32],
    token_types: &[&str],
    token_modifiers: &[&str],
    encoding: OffsetEncoding,
    ft: &str,
    base_priority: u16,
    eol_offset: i32,
    topline: i32,
    botline: i32,
    is_line_marked: Option<&dyn Fn(i32) -> bool>,
) -> bool {
    // SAFETY: Caller runs on the main editor thread with live host/buffer state.
    unsafe {
        let mut err = Error {
            kind: -1,
            message: ptr::null_mut(),
        };
        let b = helpers::reovim_api_find_buffer_by_handle(
            &raw const crate::api::helpers::reovim_api_helpers_host,
            buf,
            &mut err,
        );
        if b.is_null() || !validate_namespace(ns, &mut err) {
            if err.kind != -1 {
                helpers::api_clear_error(&mut err);
            }
            return false;
        }
        let memfile = *field::<*mut c_void>(b, crate::value::window::BUFFER_MEMFILE);
        if memfile.is_null() {
            return false;
        }
        let count = *field::<i32>(b, crate::api::helpers::BUFFER_LINES);
        if count <= 0 {
            return false;
        }
        let storage = crate::api::helpers::helpers_hf::storage();
        let num_types = token_types.len();
        let num_mods = token_modifiers.len();

        // Lazy hl_id caches (-1 = unresolved).
        let mut type_hl_ids = vec![-1i32; num_types];
        let mut mod_hl_ids = vec![-1i32; num_mods];
        let mut typemod_hl_ids = vec![-1i32; num_types.saturating_mul(num_mods)];
        let mut name_buf = std::string::String::with_capacity(64);

        let mut line: i32 = 0;
        let mut has_line = false;
        let mut start_char: i32 = 0;
        let mut i = 0usize;

        while i + 4 < data.len() {
            let delta_line = data[i];
            let delta_start = data[i + 1];
            let length = data[i + 2];
            let type_idx_raw = data[i + 3];
            let mod_mask = data[i + 4] as u32;
            i += 5;

            line = if has_line {
                line.saturating_add(delta_line)
            } else {
                has_line = true;
                delta_line
            };
            start_char = if delta_line == 0 {
                start_char.saturating_add(delta_start)
            } else {
                delta_start
            };

            if line > botline {
                break;
            }
            if type_idx_raw < 0 || (type_idx_raw as usize) >= num_types {
                continue;
            }
            let type_idx = type_idx_raw as usize;

            let get_line_bytes = |lnum: i32| -> &[u8] {
                if lnum < 0 || lnum >= count {
                    &[]
                } else {
                    let len = crate::storage::memline::reovim_ml_get_length(b, lnum + 1, storage);
                    if len <= 0 {
                        &[]
                    } else {
                        let ptr = crate::storage::memline::reovim_ml_get_buf(b, lnum + 1, storage);
                        if ptr.is_null() {
                            &[]
                        } else {
                            core::slice::from_raw_parts(ptr, len as usize)
                        }
                    }
                }
            };

            let mut end_char = start_char.saturating_add(length);
            let mut end_line = line;
            let buf_line = get_line_bytes(line);
            let start_col = str_byteindex(buf_line, encoding, start_char) as i32;

            let mut new_end_char =
                end_char - (str_utfindex(buf_line, encoding) as i32) - eol_offset;
            let mut end_buf_line = buf_line;
            while new_end_char > 0 && end_line < count - 1 {
                end_char = new_end_char;
                end_line += 1;
                end_buf_line = get_line_bytes(end_line);
                new_end_char -= (str_utfindex(end_buf_line, encoding) as i32) + eol_offset;
            }
            if end_line < topline {
                continue;
            }
            if end_line > line
                && let Some(is_marked) = is_line_marked
                && (line..=end_line).any(is_marked)
            {
                continue;
            }
            let end_col = str_byteindex(end_buf_line, encoding, end_char) as i32;

            // Clamp coordinates matching `nvim_buf_set_extmark(..., { strict = false })`.
            if line < 0 || start_col < 0 || end_line < 0 || end_col < 0 {
                return false;
            }
            let row = line.min(count);
            let row_len = if row < count {
                crate::storage::memline::reovim_ml_get_length(b, row + 1, storage)
            } else {
                0
            };
            let col = start_col.min(row_len);
            let mut erow = end_line.min(count);
            let erow_len = if erow < count {
                if erow == row {
                    row_len
                } else {
                    crate::storage::memline::reovim_ml_get_length(b, erow + 1, storage)
                }
            } else {
                0
            };
            let mut ecol = end_col.min(erow_len);
            if erow < row || (erow == row && ecol < col) {
                erow = row;
                ecol = col;
            }

            let place_hl = |hl_id: i32, priority: u16, err: &mut Error| -> bool {
                let mut hl = inline_highlight();
                hl.highlight = hl_id;
                hl.priority = priority;
                let decor = InlineDecoration {
                    ext: false,
                    data: InlineData { highlight: hl },
                };
                let decor_flags = if hl_id > 0 { 1u16 << 8 } else { 0u16 };
                let mut id = 0u32;
                marks::extmark_set(
                    b,
                    ns as u32,
                    &mut id,
                    row,
                    col,
                    erow,
                    ecol,
                    decor,
                    decor_flags,
                    true,
                    false,
                    false,
                    false,
                    (err as *mut Error).cast(),
                );
                if err.kind != -1 {
                    helpers::api_clear_error(err);
                    return false;
                }
                true
            };

            let mut type_hl = type_hl_ids[type_idx];
            if type_hl < 0 {
                name_buf.clear();
                name_buf.push_str("@lsp.type.");
                name_buf.push_str(token_types[type_idx]);
                name_buf.push('.');
                name_buf.push_str(ft);
                let Some(resolved) = resolve_hl_group_name(&name_buf, &mut err) else {
                    return false;
                };
                type_hl = resolved;
                type_hl_ids[type_idx] = resolved;
            }
            if !place_hl(type_hl, base_priority, &mut err) {
                return false;
            }

            let mut mask = mod_mask;
            while mask != 0 {
                let bit_idx = mask.trailing_zeros() as usize;
                mask &= mask - 1;
                if bit_idx >= num_mods {
                    return false;
                }
                let mut mod_hl = mod_hl_ids[bit_idx];
                if mod_hl < 0 {
                    name_buf.clear();
                    name_buf.push_str("@lsp.mod.");
                    name_buf.push_str(token_modifiers[bit_idx]);
                    name_buf.push('.');
                    name_buf.push_str(ft);
                    let Some(resolved) = resolve_hl_group_name(&name_buf, &mut err) else {
                        return false;
                    };
                    mod_hl = resolved;
                    mod_hl_ids[bit_idx] = resolved;
                }
                if !place_hl(mod_hl, base_priority.saturating_add(1), &mut err) {
                    return false;
                }

                let tm_idx = type_idx * num_mods + bit_idx;
                let mut tm_hl = typemod_hl_ids[tm_idx];
                if tm_hl < 0 {
                    name_buf.clear();
                    name_buf.push_str("@lsp.typemod.");
                    name_buf.push_str(token_types[type_idx]);
                    name_buf.push('.');
                    name_buf.push_str(token_modifiers[bit_idx]);
                    name_buf.push('.');
                    name_buf.push_str(ft);
                    let Some(resolved) = resolve_hl_group_name(&name_buf, &mut err) else {
                        return false;
                    };
                    tm_hl = resolved;
                    typemod_hl_ids[tm_idx] = resolved;
                }
                if !place_hl(tm_hl, base_priority.saturating_add(2), &mut err) {
                    return false;
                }
            }
        }
        true
    }
}

/// Validates that `decor_state` has an active decoration provider window matching `buf`
/// and that `ns` is initialized, returning `(buf_ptr, line_count)` for ephemeral highlight insertion.
///
/// # Safety
/// Must be called on the main editor thread with live Neovim state.
pub unsafe fn ephemeral_decor_context(buf: i32, ns: i64) -> Option<(*mut c_void, i32)> {
    // SAFETY: Caller runs on the main editor thread with live host/buffer/decor state.
    unsafe {
        let mut err = Error {
            kind: -1,
            message: ptr::null_mut(),
        };
        let b = helpers::reovim_api_find_buffer_by_handle(
            &raw const crate::api::helpers::reovim_api_helpers_host,
            buf,
            &mut err,
        );
        if b.is_null() || !validate_namespace(ns, &mut err) {
            if err.kind != -1 {
                helpers::api_clear_error(&mut err);
            }
            return None;
        }
        let state = (&raw mut crate::startup::globals_retired::decor_state)
            .cast::<decoration::DecorState>();
        let win = (*state).window;
        if win.is_null() || *field::<*mut c_void>(win, crate::value::window::WIN_BUFFER) != b {
            return None;
        }
        let count = *field::<i32>(b, crate::api::helpers::BUFFER_LINES);
        Some((b, count))
    }
}

/// Inserts a single ephemeral tree-sitter highlight/spell range directly into `decor_state`.
///
/// # Safety
/// Must be called on the main editor thread while `ephemeral_decor_context` holds for the
/// current decoration provider callback.
pub unsafe fn add_ephemeral_ts_highlight(
    ns: u32,
    start_row: i32,
    start_col: i32,
    end_row: i32,
    end_col: i32,
    hl_id: i32,
    priority: u16,
    spell: i8,
    subpriority: u16,
) {
    // SAFETY: Caller holds an active decoration provider context on the main editor thread;
    // `decor_state` and `reovim_decoration_host` are live process globals.
    unsafe {
        let mut hl = inline_highlight();
        hl.highlight = hl_id;
        hl.priority = priority;
        if spell > 0 {
            hl.flags |= 16;
        } else if spell < 0 {
            hl.flags |= 32;
        }
        if hl.highlight <= 0 && spell == 0 {
            return;
        }
        let dh = (&raw const reovim_decoration_host).cast::<crate::decoration::DecorationHost>();
        let state = (&raw mut crate::startup::globals_retired::decor_state)
            .cast::<decoration::DecorState>();
        let mut sh = decoration::reovim_decor_sh_from_inline(hl, dh);
        decoration::reovim_decor_range_add_sh(
            state,
            start_row,
            start_col,
            end_row,
            end_col,
            &mut sh,
            true,
            ns,
            0,
            subpriority,
            dh,
        );
    }
}

/// Compact diagnostic descriptor passed from `DIAG_STORE` to `apply_diag_show_batch`.
#[derive(Clone, Copy)]
pub struct DiagShowItem {
    pub lnum: i32,
    pub col: i32,
    pub end_lnum: i32,
    pub end_col: i32,
    pub severity: i32,
    /// Bit 0 = deprecated, Bit 1 = unnecessary.
    pub tags: u8,
}

/// Underline handler configuration for `apply_diag_show_batch`.
pub struct DiagUnderlineSpec {
    pub ns: i64,
    pub sev_mask: u8,
    pub hl_ids: [i32; 5],
    pub deprecated_hl_id: i32,
    pub unnecessary_hl_id: i32,
    pub priorities: [u16; 5],
}

/// Signs handler configuration for `apply_diag_show_batch`.
pub struct DiagSignSpec {
    pub ns: i64,
    pub sev_mask: u8,
    pub priorities: [u16; 5],
    /// NUL-terminated UTF-8 sign text per severity (index 1..=4).
    pub texts: [Vec<u8>; 5],
    pub sign_hl_ids: [i32; 5],
    pub num_hl_ids: [i32; 5],
    pub line_hl_ids: [i32; 5],
}

/// Resolve a highlight group name to its Neovim highlight ID on the main editor thread.
///
/// # Safety
/// Must be called on the main editor thread with live Neovim state.
pub unsafe fn resolve_hl_group_by_name(name: &str) -> Option<i32> {
    unsafe {
        let mut err = Error {
            kind: -1,
            message: ptr::null_mut(),
        };
        resolve_hl_group_name(name, &mut err)
    }
}

/// Clear extmarks in namespace `ns` for inclusive 0-based line range `[start_row, end_row]`
/// (pass `end_row < 0` to clear through the end of the buffer).
///
/// # Safety
/// Must be called on the main editor thread with live Neovim state.
pub unsafe fn clear_diag_ns_range(buf: i32, ns: i64, start_row: i32, end_row: i32) -> bool {
    unsafe {
        let mut err = Error {
            kind: -1,
            message: ptr::null_mut(),
        };
        let b = helpers::reovim_api_find_buffer_by_handle(
            &raw const crate::api::helpers::reovim_api_helpers_host,
            buf,
            &mut err,
        );
        if b.is_null() || !validate_namespace(ns, &mut err) {
            if err.kind != -1 {
                helpers::api_clear_error(&mut err);
            }
            return false;
        }
        let max_l = crate::api::helpers::helpers_hf::max_line() as i32;
        let max_c = crate::api::helpers::helpers_hf::max_column() as i32;
        let lo = start_row.max(0);
        let hi = if end_row < 0 || end_row >= max_l {
            max_l - 1
        } else {
            end_row
        };
        if hi < lo {
            return true;
        }
        marks::extmark_clear(b, ns as u32, lo, 0, hi, max_c);
        true
    }
}

/// Batch-apply diagnostic `underline` and/or `signs` extmarks directly into `marktree`.
///
/// Returns `false` if the buffer/namespace is invalid or if any underline entry requires
/// `vim.hl.range` fallback (multi-line, empty line, or non-ASCII boundary), leaving the
/// caller free to fall back to Lua with 100% parity.
///
/// # Safety
/// Must be called on the main editor thread with live Neovim state.
pub unsafe fn apply_diag_show_batch(
    buf: i32,
    items: &[DiagShowItem],
    ul: Option<&DiagUnderlineSpec>,
    signs: Option<&DiagSignSpec>,
) -> bool {
    unsafe {
        if items.is_empty() || (ul.is_none() && signs.is_none()) {
            return true;
        }
        let mut err = Error {
            kind: -1,
            message: ptr::null_mut(),
        };
        let b = helpers::reovim_api_find_buffer_by_handle(
            &raw const crate::api::helpers::reovim_api_helpers_host,
            buf,
            &mut err,
        );
        if b.is_null() {
            if err.kind != -1 {
                helpers::api_clear_error(&mut err);
            }
            return false;
        }
        if let Some(u) = ul
            && !validate_namespace(u.ns, &mut err)
        {
            if err.kind != -1 {
                helpers::api_clear_error(&mut err);
            }
            return false;
        }
        if let Some(s) = signs
            && !validate_namespace(s.ns, &mut err)
        {
            if err.kind != -1 {
                helpers::api_clear_error(&mut err);
            }
            return false;
        }
        let count = *field::<i32>(b, crate::api::helpers::BUFFER_LINES);
        if count <= 0 {
            return false;
        }
        let last_row = count - 1;
        let storage = crate::api::helpers::helpers_hf::storage();
        let dh = (&raw const reovim_decoration_host).cast::<crate::decoration::DecorationHost>();

        // Pre-initialize per-severity DecorSignHighlight templates once for the batch.
        let mut sign_templates: [Option<crate::decoration::SignHighlight>; 5] =
            [None, None, None, None, None];
        if let Some(sc) = signs {
            for sev in 1..=4usize {
                if sc.sev_mask & (1u8 << sev) == 0 {
                    continue;
                }
                let mut sh = sign_highlight();
                sh.priority = sc.priorities[sev];
                sh.highlight = sc.sign_hl_ids[sev];
                sh.number_highlight = sc.num_hl_ids[sev];
                sh.line_highlight = sc.line_hl_ids[sev];
                sh.text[0] = 0;
                let txt = &sc.texts[sev];
                if txt.len() > 1 && txt[0] != 0 {
                    if crate::signs::abi::reovim_sign_init_sign_text(
                        ptr::null_mut(),
                        sh.text.as_mut_ptr(),
                        txt.as_ptr().cast_mut(),
                        &raw const crate::signs::retired::reovim_sign_host,
                    ) == 0
                    {
                        return false;
                    }
                    sh.flags |= 1;
                }
                if sh.text[0] != 0 || sh.number_highlight != 0 || sh.line_highlight != 0 {
                    sh.flags |= 1;
                    sign_templates[sev] = Some(sh);
                }
            }
        }

        // Pre-validate underline entries so a fallback never leaves partial extmarks.
        if let Some(uc) = ul {
            for item in items {
                let sev = item.severity;
                if !(1..=4).contains(&sev) || (uc.sev_mask & (1u8 << sev)) == 0 {
                    continue;
                }
                let lnum = item.lnum.clamp(0, last_row);
                let end_lnum = item.end_lnum.clamp(0, last_row);
                if lnum != end_lnum {
                    return false;
                }
                let line_ptr =
                    crate::storage::memline::reovim_ml_get_impl(b, lnum + 1, false, storage);
                let line_len = crate::storage::memline::reovim_ml_get_length(b, lnum + 1, storage);
                if line_ptr.is_null() || line_len <= 0 {
                    return false;
                }
                let col_clamped = item.col.max(0);
                let start_col = col_clamped.min(line_len - 1);
                let end_col = item.end_col.max(0);
                if start_col < 0 || end_col <= start_col || end_col > line_len {
                    return false;
                }
                if *line_ptr.add(start_col as usize) >= 128
                    || (end_col < line_len && *line_ptr.add(end_col as usize) >= 128)
                {
                    return false;
                }
            }
        }

        // Apply all extmarks in one pass.
        for item in items {
            let sev = item.severity;
            if !(1..=4).contains(&sev) {
                continue;
            }
            let sev_idx = sev as usize;
            let bit = 1u8 << sev_idx;
            let lnum = item.lnum.clamp(0, last_row);

            if let Some(uc) = ul
                && (uc.sev_mask & bit) != 0
            {
                let line_len = crate::storage::memline::reovim_ml_get_length(b, lnum + 1, storage);
                let start_col = item.col.max(0).min(line_len - 1);
                let end_col = item.end_col.max(0);
                let prio = uc.priorities[sev_idx];
                let place_ul = |hl_id: i32, err: &mut Error| -> bool {
                    if hl_id <= 0 {
                        return true;
                    }
                    let mut hl = inline_highlight();
                    hl.highlight = hl_id;
                    hl.priority = prio;
                    let decor = InlineDecoration {
                        ext: false,
                        data: InlineData { highlight: hl },
                    };
                    let mut id = 0u32;
                    marks::extmark_set(
                        b,
                        uc.ns as u32,
                        &mut id,
                        lnum,
                        start_col,
                        lnum,
                        end_col,
                        decor,
                        1u16 << 8,
                        true,
                        false,
                        false,
                        false,
                        (err as *mut Error).cast(),
                    );
                    if err.kind != -1 {
                        helpers::api_clear_error(err);
                        return false;
                    }
                    true
                };
                if !place_ul(uc.hl_ids[sev_idx], &mut err) {
                    return false;
                }
                if (item.tags & 2) != 0 && !place_ul(uc.unnecessary_hl_id, &mut err) {
                    return false;
                }
                if (item.tags & 1) != 0 && !place_ul(uc.deprecated_hl_id, &mut err) {
                    return false;
                }
            }

            if let Some(sc) = signs
                && (sc.sev_mask & bit) != 0
                && let Some(mut sh) = sign_templates[sev_idx]
            {
                sh.next = u32::MAX;
                let indexed = decoration::reovim_decor_put_sh(sh, dh);
                let mut decor_flags = 0u16;
                if sh.text[0] != 0 {
                    decor_flags |= 1 << 9;
                }
                if sh.number_highlight != 0 || sh.line_highlight != 0 {
                    decor_flags |= 1 << 10;
                }
                let decor = InlineDecoration {
                    ext: true,
                    data: InlineData {
                        ext: decoration::ExtDecoration {
                            sign_index: indexed,
                            virtual_text: ptr::null_mut(),
                        },
                    },
                };
                let mut id = 0u32;
                marks::extmark_set(
                    b,
                    sc.ns as u32,
                    &mut id,
                    lnum,
                    0,
                    -1,
                    -1,
                    decor,
                    decor_flags,
                    true,
                    false,
                    false,
                    false,
                    (&raw mut err).cast(),
                );
                if err.kind != -1 {
                    helpers::api_clear_error(&mut err);
                    return false;
                }
            }
        }
        true
    }
}
