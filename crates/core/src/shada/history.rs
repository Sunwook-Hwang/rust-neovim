//! ShaDa entry ownership and bounded, timestamp-ordered history merging.
use super::*;
use crate::{
    allocation::reovim_xcalloc,
    decoration::ApiDict,
    garray::ArrayHost,
    input::{HistoryEntry, InputHost, reovim_hist_iter},
    maps::{self, Map},
    value::Value,
};
use core::mem;

#[repr(C)]
#[derive(Copy, Clone)]
pub(super) struct Search {
    pub fields: u64,
    pub magic: bool,
    pub smartcase: bool,
    pub has_offset: bool,
    pub at_end: bool,
    pub last: bool,
    pub substitute: bool,
    pub highlight: bool,
    pub backward: bool,
    pub offset: i64,
    pub pattern: ApiString,
}
#[repr(C)]
#[derive(Copy, Clone)]
pub(super) struct Mark {
    pub name: u8,
    pub position: [i32; 3],
    pub filename: *mut u8,
}
#[repr(C)]
#[derive(Copy, Clone)]
pub(super) struct History {
    pub kind: u8,
    pub text: *mut u8,
    pub separator: u8,
}
#[repr(C)]
#[derive(Copy, Clone)]
pub(super) struct Register {
    pub name: u8,
    pub kind: i32,
    pub contents: *mut ApiString,
    pub unnamed: bool,
    pub count: usize,
    pub width: usize,
}
#[repr(C)]
#[derive(Copy, Clone)]
pub(super) struct Variable {
    pub name: *mut u8,
    pub value: Value,
}
#[repr(C)]
#[derive(Copy, Clone)]
pub(super) struct Unknown {
    pub kind: u64,
    pub bytes: *mut u8,
    pub len: usize,
}
#[repr(C)]
#[derive(Copy, Clone)]
pub(super) struct Buffer {
    pub pos: [i32; 3],
    pub filename: *mut u8,
    pub extra: Native,
}
#[repr(C)]
#[derive(Copy, Clone)]
pub(super) struct Buffers {
    pub count: usize,
    pub items: *mut Buffer,
}
#[repr(C)]
#[derive(Copy, Clone)]
pub(super) union Data {
    pub header: ApiDict,
    pub mark: Mark,
    pub search: Search,
    pub history: History,
    pub reg: Register,
    pub variable: Variable,
    pub unknown: Unknown,
    pub substitution: *mut u8,
    pub buffers: Buffers,
}
#[repr(C)]
#[derive(Copy, Clone)]
pub(super) struct Entry {
    pub kind: i32,
    pub owned: bool,
    pub timestamp: u64,
    pub data: Data,
    pub extra: Native,
}
#[repr(C)]
pub(super) struct Node {
    pub(super) entry: Entry,
    pub(super) next: *mut Node,
    prev: *mut Node,
}
#[repr(C)]
pub(super) struct List {
    entries: *mut Node,
    pub(super) first: *mut Node,
    last: *mut Node,
    free: *mut Node,
    unused: *mut Node,
    pub(super) limit: usize,
    length: usize,
    by_text: Map,
}
#[repr(C)]
pub(super) struct Merger {
    pub(super) list: List,
    merging: bool,
    reading: bool,
    iter: *const c_void,
    last: Entry,
    kind: u8,
}
unsafe extern "C" {
    static reovim_array_host: ArrayHost;
    static reovim_input_host: InputHost;
    fn api_free_dict(d: ApiDict);
    fn api_free_string(s: ApiString);
    fn tv_clear(v: *mut Value);
}
unsafe fn free<T>(p: *mut T) {
    unsafe {
        reovim_xfree(p.cast(), &raw const reovim_allocation_host);
    }
}
#[unsafe(no_mangle)]
pub(super) unsafe extern "C" fn reovim_shada_free_shada_entry(p: *mut Entry) {
    unsafe {
        if p.is_null() || !(*p).owned {
            return;
        }
        let e = &mut *p;
        match e.kind {
            -1 => free(e.data.unknown.bytes),
            0 => {}
            1 => api_free_dict(e.data.header),
            2 => api_free_string(e.data.search.pattern),
            3 => free(e.data.substitution),
            4 => free(e.data.history.text),
            5 => {
                let r = e.data.reg;
                for i in 0..r.count {
                    api_free_string(*r.contents.add(i));
                }
                free(r.contents);
            }
            6 => {
                free(e.data.variable.name);
                tv_clear(&raw mut e.data.variable.value);
            }
            7 | 8 | 10 | 11 => free(e.data.mark.filename),
            9 => {
                let v = e.data.buffers;
                for i in 0..v.count {
                    let b = *v.items.add(i);
                    free(b.filename);
                    free(b.extra);
                }
                free(v.items);
            }
            _ => {}
        }
        free(e.extra);
        e.extra = ptr::null_mut();
    }
}
#[unsafe(no_mangle)]
unsafe extern "C" fn reovim_shada_hmll_init(p: *mut List, size: usize) {
    unsafe {
        p.write(mem::zeroed());
        let l = &mut *p;
        l.limit = size;
        l.entries =
            reovim_xcalloc(size, size_of::<Node>(), &raw const reovim_allocation_host).cast();
        l.unused = l.entries;
    }
}
const PTR: usize = size_of::<Native>();
const CSTR: u32 = 2;
#[unsafe(no_mangle)]
unsafe extern "C" fn reovim_shada_hmll_remove(p: *mut List, node: *mut Node) {
    unsafe {
        let l = &mut *p;
        if node.add(1) == l.unused {
            l.unused = node;
        } else {
            debug_assert!(l.free.is_null());
            l.free = node;
        }
        let mut text = (*node).entry.data.history.text;
        let mut old: Native = ptr::null_mut();
        maps::reovim_map_del(
            &raw mut l.by_text,
            (&raw mut text).cast(),
            PTR,
            CSTR,
            PTR,
            (&raw mut old).cast(),
            ptr::null_mut(),
            &raw const reovim_array_host,
        );
        debug_assert!(!old.is_null());
        let (next, prev) = ((*node).next, (*node).prev);
        if next.is_null() {
            l.last = prev;
        } else {
            (*next).prev = prev;
        }
        if prev.is_null() {
            l.first = next;
        } else {
            (*prev).next = next;
        }
        l.length -= 1;
        reovim_shada_free_shada_entry(&raw mut (*node).entry);
    }
}
#[unsafe(no_mangle)]
unsafe extern "C" fn reovim_shada_hmll_insert(
    p: *mut List,
    mut after: *mut Node,
    entry: *const Entry,
) {
    unsafe {
        let data = *entry;
        if (*p).length == (*p).limit {
            if after == (*p).first {
                after = ptr::null_mut();
            }
            reovim_shada_hmll_remove(p, (*p).first);
        }
        let l = &mut *p;
        let node = if l.free.is_null() {
            let at = l.unused;
            l.unused = at.add(1);
            at
        } else {
            mem::replace(&mut l.free, ptr::null_mut())
        };
        (*node).entry = data;
        let key = data.data.history.text;
        let empty: Native = ptr::null_mut();
        let mut new = false;
        let slot = maps::reovim_map_put_ref(
            &raw mut l.by_text,
            (&raw const key).cast(),
            PTR,
            CSTR,
            PTR,
            (&raw const empty).cast(),
            ptr::null_mut(),
            &raw mut new,
            &raw const reovim_array_host,
        )
        .cast::<*mut Node>();
        if new {
            *slot = node;
        }
        l.length += 1;
        (*node).prev = after;
        if after.is_null() {
            (*node).next = l.first;
            l.first = node;
        } else {
            (*node).next = (*after).next;
            (*after).next = node;
        }
        if (*node).next.is_null() {
            l.last = node;
        } else {
            (*(*node).next).prev = node;
        }
    }
}
#[unsafe(no_mangle)]
unsafe extern "C" fn reovim_shada_hmll_dealloc(p: *mut List) {
    unsafe {
        maps::reovim_map_destroy(&raw mut (*p).by_text, &raw const reovim_array_host);
        free((*p).entries);
    }
}
#[unsafe(no_mangle)]
unsafe extern "C" fn reovim_shada_hist_iter(
    it: *const c_void,
    kind: u8,
    take: bool,
    out: *mut Entry,
) -> *const c_void {
    unsafe {
        let mut hist = MaybeUninit::uninit();
        let next = reovim_hist_iter(
            it,
            kind,
            take,
            hist.as_mut_ptr(),
            &raw const reovim_input_host,
        );
        // hist_iter only initializes the string pointer at end of iteration.
        out.write(mem::zeroed());
        let ptr = hist.as_ptr();
        if !(*ptr).string.is_null() {
            let h = hist.assume_init();
            (*out).kind = 4;
            (*out).owned = take;
            (*out).timestamp = h.timestamp;
            (*out).extra = h.additional;
            (*out).data.history = History {
                kind,
                text: h.string,
                separator: if kind == 1 {
                    *h.string.add(h.length + 1)
                } else {
                    0
                },
            };
        }
        next
    }
}
#[unsafe(no_mangle)]
pub(super) unsafe extern "C" fn reovim_shada_hms_insert(
    p: *mut Merger,
    source: *const Entry,
    iterate: bool,
) {
    unsafe {
        let e = *source;
        if iterate {
            while (*p).last.kind != 0 && (*p).last.timestamp < e.timestamp {
                reovim_shada_hms_insert(p, &raw const (*p).last, false);
                if (*p).iter.is_null() {
                    (*p).last.kind = 0;
                    break;
                }
                (*p).iter =
                    reovim_shada_hist_iter((*p).iter, (*p).kind, (*p).reading, &raw mut (*p).last);
            }
        }
        let l = &raw mut (*p).list;
        let key = e.data.history.text;
        let mut stored = ptr::null_mut();
        let slot = maps::reovim_map_ref(
            &raw mut (*l).by_text,
            (&raw const key).cast(),
            PTR,
            CSTR,
            PTR,
            &raw mut stored,
            &raw const reovim_array_host,
        )
        .cast::<*mut Node>();
        if !slot.is_null() {
            let node = *slot;
            if e.timestamp > (*node).entry.timestamp {
                reovim_shada_hmll_remove(l, node);
            } else {
                if !iterate && e.timestamp == (*node).entry.timestamp {
                    reovim_shada_free_shada_entry(&raw mut (*node).entry);
                    (*node).entry = e;
                    *stored.cast::<*mut u8>() = key;
                }
                return;
            }
        }
        let mut after = (*l).last;
        while !after.is_null() && (*after).entry.timestamp > e.timestamp {
            after = (*after).prev;
        }
        reovim_shada_hmll_insert(l, after, &raw const e);
    }
}
#[unsafe(no_mangle)]
pub(super) unsafe extern "C" fn reovim_shada_hms_init(
    p: *mut Merger,
    kind: u8,
    size: usize,
    merge: bool,
    reading: bool,
) {
    unsafe {
        reovim_shada_hmll_init(&raw mut (*p).list, size);
        (*p).merging = merge;
        (*p).reading = reading;
        (*p).iter = reovim_shada_hist_iter(ptr::null(), kind, reading, &raw mut (*p).last);
        (*p).kind = kind;
    }
}
#[unsafe(no_mangle)]
pub(super) unsafe extern "C" fn reovim_shada_hms_insert_whole_neovim_history(p: *mut Merger) {
    unsafe {
        while (*p).last.kind != 0 {
            reovim_shada_hms_insert(p, &raw const (*p).last, false);
            if (*p).iter.is_null() {
                break;
            }
            (*p).iter =
                reovim_shada_hist_iter((*p).iter, (*p).kind, (*p).reading, &raw mut (*p).last);
        }
    }
}
#[unsafe(no_mangle)]
pub(super) unsafe extern "C" fn reovim_shada_hms_to_he_array(
    p: *const Merger,
    out: *mut HistoryEntry,
    idx: *mut i32,
    count: *mut i32,
) {
    unsafe {
        let mut n = 0;
        let mut node = (*p).list.first;
        while !node.is_null() {
            let e = (*node).entry;
            let text = e.data.history.text;
            out.add(n).write(HistoryEntry {
                timestamp: e.timestamp,
                number: n as i32 + 1,
                string: text,
                length: CStr::from_ptr(text.cast()).count_bytes(),
                additional: e.extra,
            });
            n += 1;
            node = (*node).next;
        }
        *count = n as i32;
        *idx = n as i32 - 1;
    }
}
#[unsafe(no_mangle)]
pub(super) unsafe extern "C" fn reovim_shada_hms_dealloc(p: *mut Merger) {
    unsafe { reovim_shada_hmll_dealloc(&raw mut (*p).list) }
}
#[unsafe(no_mangle)]
pub(super) extern "C" fn reovim_shada_hist_type2char(kind: i32) -> i32 {
    i32::from(
        *b":/=@>"
            .get(kind as usize)
            .unwrap_or_else(|| std::process::abort()),
    )
}
