//! Vimscript values and containers borrow the host's layouts and allocation services.
use crate::garray::{self, ArrayHost, GArray};
use crate::hashtab::{HashItem, HashTable};
use core::ffi::c_void;
use core::mem::{offset_of, size_of};
use core::ptr;

const UNKNOWN: i32 = 0;
const NUMBER: i32 = 1;
const STRING: i32 = 2;
const FUNC: i32 = 3;
const LIST: i32 = 4;
const DICT: i32 = 5;
const FLOAT: i32 = 6;
const BOOL: i32 = 7;
const SPECIAL: i32 = 8;
const PARTIAL: i32 = 9;
const BLOB: i32 = 10;

#[repr(C)]
#[derive(Clone, Copy)]
pub union Payload {
    pub number: i64,
    pub float: f64,
    pub small: i32,
    pub string: *mut u8,
    pub list: *mut List,
    pub dict: *mut Dict,
    pub blob: *mut Blob,
    pub pointer: *mut c_void,
}
#[repr(C)]
#[derive(Clone, Copy)]
pub struct Value {
    pub kind: i32,
    pub lock: i32,
    pub data: Payload,
}
#[repr(C)]
pub struct ListItem {
    pub next: *mut ListItem,
    pub prev: *mut ListItem,
    pub value: Value,
}
#[repr(C)]
pub struct Watch {
    pub item: *mut ListItem,
    pub next: *mut Watch,
}
#[repr(C)]
pub struct List {
    pub first: *mut ListItem,
    pub last: *mut ListItem,
    pub watch: *mut Watch,
    pub idx_item: *mut ListItem,
    pub copy_list: *mut List,
    pub used_next: *mut List,
    pub used_prev: *mut List,
    pub refs: i32,
    pub len: i32,
    pub idx: i32,
    pub copy_id: i32,
    pub lock: i32,
    pub lua_ref: i32,
}
#[repr(C)]
pub struct StaticList10 {
    pub list: List,
    pub items: [ListItem; 10],
}
#[repr(C)]
pub struct Queue {
    pub next: *mut Queue,
    pub prev: *mut Queue,
}
#[repr(C)]
pub struct Dict {
    pub lock: i32,
    pub scope: i32,
    pub refs: i32,
    pub copy_id: i32,
    pub table: HashTable,
    pub copy_dict: *mut Dict,
    pub used_next: *mut Dict,
    pub used_prev: *mut Dict,
    pub watchers: Queue,
    pub lua_ref: i32,
}
#[repr(C)]
pub struct DictItem {
    pub value: Value,
    pub flags: u8,
    pub key: [u8; 0],
}
#[repr(C)]
pub struct Blob {
    pub array: GArray,
    pub refs: i32,
    pub lock: i32,
}

/// Head of list of all dictionaries (retires `eval/gc.c`).
#[unsafe(export_name = "gc_first_dict")]
pub static mut GC_FIRST_DICT: *mut Dict = ptr::null_mut();

/// Head of list of all lists (retires `eval/gc.c`).
#[unsafe(export_name = "gc_first_list")]
pub static mut GC_FIRST_LIST: *mut List = ptr::null_mut();
/// Host services operate on C allocations; kernels retain no Rust references across callbacks.
#[repr(C)]
pub struct ValueHost {
    pub array: *const ArrayHost,
    pub malloc: unsafe extern "C" fn(usize) -> *mut c_void,
    pub calloc: unsafe extern "C" fn(usize, usize) -> *mut c_void,
    pub free: unsafe extern "C" fn(*mut c_void),
    pub clear: unsafe extern "C" fn(*mut Value),
    pub func_ref: unsafe extern "C" fn(*const u8),
    pub func_unref: unsafe extern "C" fn(*const u8),
    pub partial_unref: unsafe extern "C" fn(*mut c_void),
    pub clear_lua: unsafe extern "C" fn(*mut i32),
    pub message: unsafe extern "C" fn(*const u8),
    pub number_error: unsafe extern "C" fn(*const u8, i64),
    pub string_error: unsafe extern "C" fn(*const u8, *const u8),
    pub string: unsafe extern "C" fn(*const Value, *mut u8, bool) -> *const u8,
    pub format_float: unsafe extern "C" fn(*mut u8, f64),
    pub num_errors: *const *const u8,
    pub str_errors: *const *const u8,
    pub bool_names: *const *const u8,
    pub special_names: *const *const u8,
    pub intern_error: *const u8,
    pub list_index_error: *const u8,
    pub blob_index_error: *const u8,
    pub compare_string: unsafe extern "C" fn(bool, *const u8, *const u8) -> i32,
    pub lock: unsafe extern "C" fn(i32, *const u8, usize) -> bool,
    pub mod_op: unsafe extern "C" fn(*mut Value, *const Value, *const u8) -> i32,
    pub breakcheck: unsafe extern "C" fn(),
    pub hash_add: unsafe extern "C" fn(*mut HashTable, *const u8) -> i32,
    pub hash_remove: unsafe extern "C" fn(*mut HashTable, *mut HashItem),
    pub hash_unlock: unsafe extern "C" fn(*mut HashTable),
    pub hash_clear: unsafe extern "C" fn(*mut HashTable),
    pub notify: unsafe extern "C" fn(*mut Dict, *const u8, *mut Value, *mut Value),
    pub readonly: unsafe extern "C" fn(u8, *const u8, usize) -> bool,
    pub translate_text: unsafe extern "C" fn(*const u8) -> *const u8,
    pub convert: unsafe extern "C" fn(*const c_void, *const u8, *mut usize) -> *mut u8,
    pub check_arg: unsafe extern "C" fn(*mut Value, i32, i32) -> i32,
    pub invalid_blob: unsafe extern "C" fn(i32),
    pub empty: *const u8,
    pub gc_list: *mut *mut List,
    pub gc_dict: *mut *mut Dict,
    pub in_free: *const bool,
    pub got_int: *const bool,
    pub removed: *const u8,
    pub equal_count: *mut i32,
    pub equal_limit: *mut i32,
    pub watcher_offset: usize,
    pub no_free_count: i32,
    pub lua_noref: i32,
    pub cstring: usize,
    pub translate: usize,
}
impl ValueHost {
    #[inline]
    pub(crate) unsafe fn deep_copy(
        &self,
        conv: *const c_void,
        from: *mut Value,
        to: *mut Value,
        deep: bool,
        copy_id: i32,
    ) -> i32 {
        unsafe {
            crate::value::expression::evaluator::parser::reovim_var_item_copy(
                crate::host_tables::evaluator(),
                conv,
                from.cast_const(),
                to,
                deep,
                copy_id,
            )
        }
    }
    #[inline]
    pub(crate) unsafe fn func_equal(&self, tv1: *mut Value, tv2: *mut Value, ic: bool) -> bool {
        unsafe {
            crate::value::expression::evaluator::reovim_func_equal(
                crate::host_tables::evaluator(),
                tv1,
                tv2,
                ic,
            )
        }
    }
    #[inline]
    pub(crate) unsafe fn free_watcher(&self, w: *mut c_void) {
        unsafe {
            crate::value::expression::reovim_tv_dict_watcher_free(
                &raw const crate::input::edit::reovim_expression_host,
                w.cast(),
            )
        }
    }
    #[inline]
    pub(crate) unsafe fn get_callback(&self, tv: *mut Value, result: *mut c_void) -> bool {
        unsafe {
            crate::value::expression::evaluator::reovim_callback_from_typval(
                crate::host_tables::evaluator(),
                result.cast(),
                tv.cast_const(),
            )
        }
    }
    #[inline]
    pub(crate) unsafe fn wrong_func(
        &self,
        dict: *mut Dict,
        tv: *mut Value,
        name: *const u8,
    ) -> i32 {
        unsafe {
            crate::value::control::reovim_value_dict_wrong_name(
                crate::host_tables::value_control(),
                dict,
                tv,
                name,
            )
        }
    }
    #[inline]
    pub(crate) unsafe fn valid_name(&self, key: *const u8) -> bool {
        unsafe {
            crate::value::expression::evaluator::reovim_valid_varname(
                crate::host_tables::evaluator(),
                key,
            )
        }
    }
    #[inline]
    pub(crate) unsafe fn set_selfdict(&self, tv: *mut Value, dict: *mut Dict) {
        unsafe {
            crate::value::expression::evaluator::parser::reovim_set_selfdict(
                crate::host_tables::evaluator(),
                tv,
                dict,
            )
        }
    }
}

// Separate Rust kernels let adjacent operations inline without crossing an ABI boundary.
macro_rules! kernel {
    ($name:ident, $export:ident, ($host:ident: *const ValueHost $(, $arg:ident: $ty:ty)*) -> $ret:ty, $body:block) => {
        // Preserve the existing C operation's argument contract.
        #[allow(clippy::too_many_arguments)]
        unsafe fn $name($host: &ValueHost, $($arg: $ty),*) -> $ret $body
        /// # Safety
        /// host is non-NULL and immutable during the call. Other arguments follow the pinned C contract.
        pub unsafe extern "C" fn $export($host: *const ValueHost, $($arg: $ty),*) -> $ret {
            // SAFETY: C's static const service table is separate from all mutable container storage.
            unsafe { $name(&*$host, $($arg),*) }
        }
    };
}
macro_rules! kernel_abi {
    ($name:ident, $export:ident, ($host:ident: *const ValueHost $(, $arg:ident: $ty:ty)*) -> $ret:ty, $body:block) => {
        // Preserve the existing C operation's argument contract.
        #[allow(clippy::too_many_arguments)]
        unsafe fn $name($host: &ValueHost, $($arg: $ty),*) -> $ret $body
        /// # Safety
        /// host is non-NULL and immutable during the call. Other arguments follow the pinned C contract.
        #[unsafe(no_mangle)]
        pub unsafe extern "C" fn $export($host: *const ValueHost, $($arg: $ty),*) -> $ret {
            // SAFETY: C's static const service table is separate from all mutable container storage.
            unsafe { $name(&*$host, $($arg),*) }
        }
    };
}

#[inline(always)]
unsafe fn first(l: *const List) -> *mut ListItem {
    // SAFETY: nullable live host list.
    unsafe {
        if l.is_null() {
            ptr::null_mut()
        } else {
            (*l).first
        }
    }
}
#[inline(always)]
unsafe fn list_len(l: *const List) -> i32 {
    // SAFETY: nullable live host list.
    unsafe { if l.is_null() { 0 } else { (*l).len } }
}
#[inline]
unsafe fn item_alloc(host: &ValueHost) -> *mut ListItem {
    // SAFETY: C allocator aborts on failure; callers initialize the returned item.
    unsafe { (host.malloc)(size_of::<ListItem>()).cast() }
}
#[inline]
unsafe fn duplicate(host: &ValueHost, s: *const u8, n: usize) -> *mut u8 {
    // SAFETY: readable source of n bytes, disjoint new allocation with a terminator.
    unsafe {
        let p = (host.malloc)(n + 1).cast::<u8>();
        ptr::copy_nonoverlapping(s, p, n);
        *p.add(n) = 0;
        p
    }
}

#[inline(always)]
unsafe fn clear_scalar(tv: *mut Value) -> bool {
    // SAFETY: only the initialized active member is written, matching the pinned encoder macros.
    unsafe {
        if tv.is_null() {
            return true;
        }
        match (*tv).kind {
            UNKNOWN => return true,
            NUMBER => (*tv).data.number = 0,
            FLOAT => (*tv).data.float = 0.0,
            BOOL | SPECIAL => (*tv).data.small = 0,
            STRING | LIST | DICT | BLOB if (*tv).data.pointer.is_null() => {}
            _ => return false,
        }
        (*tv).lock = 0;
        true
    }
}
/// # Safety
/// tv is NULL or a live exclusively accessible C typval_T.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_value_clear_scalar(tv: *mut Value) -> bool {
    // SAFETY: false requests the unchanged C traversal for containers and function references.
    unsafe { clear_scalar(tv) }
}
#[inline(always)]
pub(crate) unsafe fn clear_value(host: &ValueHost, tv: *mut Value) {
    // SAFETY: primitive values clear without C reentry; all owning values use the original host traversal.
    unsafe {
        if !clear_scalar(tv) {
            (host.clear)(tv);
        }
    }
}
#[inline(always)]
unsafe fn clone_new(host: &ValueHost, from: *const Value, to: &mut core::mem::MaybeUninit<Value>) {
    // SAFETY: destination is a new unlinked node, disjoint from source and all callbacks.
    unsafe {
        if matches!((*from).kind, NUMBER | FLOAT | BOOL | SPECIAL) {
            let dest = to.as_mut_ptr();
            ptr::copy_nonoverlapping(from, dest, 1);
            (*dest).lock = 0;
        } else {
            value_copy(host, from, to.as_mut_ptr());
        }
    }
}
kernel_abi!(watch_add, reovim_tv_list_watch_add, (host: *const ValueHost, l: *mut List, w: *mut Watch) -> (), {
    let _ = host;
    // SAFETY: the caller supplies a detached watcher and live list.
    unsafe { (*w).next = (*l).watch; (*l).watch = w; }
});
kernel_abi!(watch_remove, reovim_tv_list_watch_remove, (host: *const ValueHost, l: *mut List, target: *mut Watch) -> (), {
    let _ = host;
    // SAFETY: raw links preserve the original loop's removal and not-found behavior.
    unsafe {
        let mut link = ptr::addr_of_mut!((*l).watch);
        while !(*link).is_null() {
            let w = *link;
            if w == target { *link = (*w).next; break; }
            link = ptr::addr_of_mut!((*w).next);
        }
    }
});
kernel_abi!(watch_fix, reovim_tv_list_watch_fix, (host: *const ValueHost, l: *mut List, item: *const ListItem) -> (), {
    let _ = host;
    // SAFETY: watchers refer to live list items; only matching cursors advance.
    unsafe {
        let mut w = (*l).watch;
        while !w.is_null() {
            if (*w).item.cast_const() == item { (*w).item = (*item).next; }
            w = (*w).next;
        }
    }
});
kernel!(list_alloc, reovim_tv_list_alloc, (host: *const ValueHost, len: isize) -> *mut List, {
    let _ = len;
    // SAFETY: allocation initializes every field; GC list links are host-owned.
    unsafe {
        let l = (host.calloc)(1, size_of::<List>()).cast::<List>();
        let head = *host.gc_list;
        if !head.is_null() { (*head).used_prev = l; }
        (*l).used_prev = ptr::null_mut();
        (*l).used_next = head;
        *host.gc_list = l;
        (*l).lua_ref = host.lua_noref;
        l
    }
});
kernel!(list_static, reovim_tv_list_init_static, (host: *const ValueHost, l: *mut List) -> (), {
    // SAFETY: static list storage is exclusively initialized without freeing it.
    unsafe { ptr::write_bytes(l, 0, 1); (*l).refs = host.no_free_count; }
});
kernel!(list_static10, reovim_tv_list_init_static10, (host: *const ValueHost, s: *mut StaticList10) -> (), {
    // SAFETY: all links point inside the fixed ten-item host object.
    unsafe {
        ptr::write_bytes(s, 0, 1);
        let l = ptr::addr_of_mut!((*s).list);
        let items = ptr::addr_of_mut!((*s).items).cast::<ListItem>();
        (*l).first = items; (*l).last = items.add(9); (*l).len = 10;
        (*l).refs = host.no_free_count; (*l).lock = 2;
        for i in 0..10 {
            (*items.add(i)).prev = if i == 0 { ptr::null_mut() } else { items.add(i - 1) };
            (*items.add(i)).next = if i == 9 { ptr::null_mut() } else { items.add(i + 1) };
        }
    }
});
kernel!(list_free_contents, reovim_tv_list_free_contents, (host: *const ValueHost, l: *mut List) -> (), {
    // SAFETY: detach each node before callbacks; callbacks may recursively inspect l.
    unsafe {
        while !(*l).first.is_null() {
            let item = (*l).first;
            (*l).first = (*item).next;
            clear_value(host, ptr::addr_of_mut!((*item).value));
            (host.free)(item.cast());
        }
        (*l).len = 0; (*l).idx_item = ptr::null_mut(); (*l).last = ptr::null_mut();
        assert!((*l).watch.is_null());
    }
});
kernel!(list_free_list, reovim_tv_list_free_list, (host: *const ValueHost, l: *mut List) -> (), {
    // SAFETY: unlink the list before releasing its Lua reference and allocation.
    unsafe {
        if (*l).used_prev.is_null() { *host.gc_list = (*l).used_next; }
        else { (*(*l).used_prev).used_next = (*l).used_next; }
        if !(*l).used_next.is_null() { (*(*l).used_next).used_prev = (*l).used_prev; }
        (host.clear_lua)(ptr::addr_of_mut!((*l).lua_ref));
        (host.free)(l.cast());
    }
});
kernel!(list_free, reovim_tv_list_free, (host: *const ValueHost, l: *mut List) -> (), {
    // SAFETY: GC's free-unreferenced-items guard prevents premature recursive freeing.
    unsafe {
        if *host.in_free { return; }
        list_free_contents(host, l); list_free_list(host, l);
    }
});
kernel_abi!(list_unref, reovim_tv_list_unref, (host: *const ValueHost, l: *mut List) -> (), {
    // SAFETY: nullable list, C-equivalent refcount transition before freeing.
    unsafe {
        if !l.is_null() {
            (*l).refs -= 1;
            if (*l).refs <= 0 { list_free(host, l); }
        }
    }
});
#[inline]
unsafe fn unlink_list_range(l: *mut List, start: *mut ListItem, end: *mut ListItem) {
    unsafe {
        let prev = (*start).prev;
        let next = (*end).next;
        if next.is_null() {
            (*l).last = prev;
        } else {
            (*next).prev = prev;
        }
        if prev.is_null() {
            (*l).first = next;
        } else {
            (*prev).next = next;
        }
        (*l).idx_item = ptr::null_mut();
    }
}
kernel_abi!(list_drop, reovim_tv_list_drop_items, (host: *const ValueHost, l: *mut List, start: *mut ListItem, end: *mut ListItem) -> (), {
    // SAFETY: inclusive contiguous range belongs to l; watcher updates precede unlinking.
    unsafe {
        let mut item = start;
        while item != (*end).next {
            (*l).len -= 1;
            watch_fix(host, l, item);
            item = (*item).next;
        }
        unlink_list_range(l, start, end);
    }
});
kernel!(list_item_remove, reovim_tv_list_item_remove, (host: *const ValueHost, l: *mut List, item: *mut ListItem) -> *mut ListItem, {
    // SAFETY: save next before freeing; removed value is cleared exactly once.
    unsafe {
        let next = (*item).next;
        list_drop(host, l, item, item);
        clear_value(host, ptr::addr_of_mut!((*item).value));
        (host.free)(item.cast());
        next
    }
});
kernel!(list_remove_items, reovim_tv_list_remove_items, (host: *const ValueHost, l: *mut List, start: *mut ListItem, end: *mut ListItem) -> (), {
    // SAFETY: unlink once then clear and free each owned node exactly once.
    unsafe {
        list_drop(host, l, start, end);
        let mut item = start;
        loop {
            clear_value(host, ptr::addr_of_mut!((*item).value));
            let next = (*item).next;
            (host.free)(item.cast());
            if item == end { break; }
            item = next;
        }
    }
});
kernel_abi!(list_move, reovim_tv_list_move_items, (host: *const ValueHost, l: *mut List, start: *mut ListItem, end: *mut ListItem, target: *mut List, count: i32) -> (), {
    // SAFETY: range ownership transfers after watcher notification, preserving node identities.
    unsafe {
        if (*l).watch.is_null() {
            (*l).len -= count;
            unlink_list_range(l, start, end);
        } else {
            list_drop(host, l, start, end);
        }
        (*start).prev = (*target).last; (*end).next = ptr::null_mut();
        if (*target).last.is_null() { (*target).first = start; }
        else { (*(*target).last).next = start; }
        (*target).last = end; (*target).len += count;
    }
});
kernel_abi!(list_append, reovim_tv_list_append, (host: *const ValueHost, l: *mut List, item: *mut ListItem) -> (), {
    let _ = host;
    // SAFETY: detached node becomes the new tail; the cached index remains valid.
    unsafe {
        if (*l).last.is_null() { (*l).first = item; (*item).prev = ptr::null_mut(); }
        else { (*(*l).last).next = item; (*item).prev = (*l).last; }
        (*l).last = item; (*l).len += 1; (*item).next = ptr::null_mut();
    }
});
kernel_abi!(list_insert, reovim_tv_list_insert, (host: *const ValueHost, l: *mut List, ni: *mut ListItem, item: *mut ListItem) -> (), {
    // SAFETY: inserts a detached node before item, or appends for NULL.
    unsafe {
        if item.is_null() { list_append(host, l, ni); }
        else {
            (*ni).prev = (*item).prev; (*ni).next = item;
            if (*item).prev.is_null() { (*l).first = ni; (*l).idx += 1; }
            else { (*(*item).prev).next = ni; (*l).idx_item = ptr::null_mut(); }
            (*item).prev = ni; (*l).len += 1;
        }
    }
});
kernel_abi!(list_find, reovim_tv_list_find, (host: *const ValueHost, l: *mut List, n: i32) -> *mut ListItem, {
    let _ = host;
    let mut n = n;
    // SAFETY: valid linked-list metadata; no access through NULL or an out-of-range index.
    unsafe {
        if l.is_null() { return ptr::null_mut(); }
        if n < 0 { n += (*l).len; }
        if n < 0 || n >= (*l).len { return ptr::null_mut(); }
        let (mut item, mut idx) = if !(*l).idx_item.is_null() {
            if n < (*l).idx / 2 { ((*l).first, 0) }
            else if n > ((*l).idx + (*l).len) / 2 { ((*l).last, (*l).len - 1) }
            else { ((*l).idx_item, (*l).idx) }
        } else if n < (*l).len / 2 { ((*l).first, 0) }
        else { ((*l).last, (*l).len - 1) };
        while n > idx { item = (*item).next; idx += 1; }
        while n < idx { item = (*item).prev; idx -= 1; }
        (*l).idx = idx; (*l).idx_item = item;
        item
    }
});
kernel_abi!(list_find_index, reovim_tv_list_find_index, (host: *const ValueHost, l: *mut List, idx: *mut i32) -> *mut ListItem, {
    // SAFETY: idx is writable; too-negative lower bounds normalize to the first item.
    unsafe {
        let item = list_find(host, l, *idx);
        if !item.is_null() { return item; }
        if *idx < 0 { *idx = 0; return list_find(host, l, 0); }
        item
    }
});
kernel_abi!(list_idx, reovim_tv_list_idx_of_item, (host: *const ValueHost, l: *const List, target: *const ListItem) -> i32, {
    let _ = host;
    // SAFETY: identity search visits live nodes without mutating the list cache.
    unsafe {
        let mut item = first(l); let mut idx = 0;
        while !item.is_null() {
            if item.cast_const() == target { return idx; }
            idx += 1; item = (*item).next;
        }
        -1
    }
});
kernel_abi!(list_reverse, reovim_tv_list_reverse, (host: *const ValueHost, l: *mut List) -> (), {
    let _ = host;
    // SAFETY: only list links and the cached index change; watcher node identities survive.
    unsafe {
        if list_len(l) <= 1 { return; }
        ptr::swap(ptr::addr_of_mut!((*l).first), ptr::addr_of_mut!((*l).last));
        let mut item = (*l).first;
        while !item.is_null() {
            ptr::swap(ptr::addr_of_mut!((*item).next), ptr::addr_of_mut!((*item).prev));
            item = (*item).next;
        }
        (*l).idx = (*l).len - (*l).idx - 1;
    }
});

kernel!(value_copy, reovim_tv_copy, (host: *const ValueHost, from: *const Value, to: *mut Value) -> (), {
    // SAFETY: raw union copying preserves padding/uninitialized inactive bytes and permits self-copy.
    unsafe {
        (*to).kind = (*from).kind; (*to).lock = 0;
        ptr::copy(ptr::addr_of!((*from).data), ptr::addr_of_mut!((*to).data), 1);
        match (*from).kind {
            NUMBER | FLOAT | BOOL | SPECIAL => {}
            STRING | FUNC => {
                let s = (*from).data.string;
                if !s.is_null() {
                    (*to).data.string = duplicate(host, s, garray::string_len(s));
                    if (*from).kind == FUNC { (host.func_ref)((*to).data.string); }
                }
            }
            PARTIAL => {
                let p = (*to).data.pointer.cast::<i32>();
                if !p.is_null() { *p += 1; }
            }
            BLOB => { let b = (*to).data.blob; if !b.is_null() { (*b).refs += 1; } }
            LIST => { let l = (*to).data.list; if !l.is_null() { (*l).refs += 1; } }
            DICT => { let d = (*to).data.dict; if !d.is_null() { (*d).refs += 1; } }
            UNKNOWN => { (host.string_error)(host.intern_error, c"tv_copy(UNKNOWN)".as_ptr().cast()); }
            _ => {}
        }
    }
});
kernel!(list_insert_tv, reovim_tv_list_insert_tv, (host: *const ValueHost, l: *mut List, value: *const Value, before: *mut ListItem) -> (), {
    // SAFETY: copied value gains ownership before its node is linked.
    unsafe { let ni = item_alloc(host); clone_new(host, value, &mut *ptr::addr_of_mut!((*ni).value).cast::<core::mem::MaybeUninit<Value>>()); list_insert(host, l, ni, before); }
});
kernel!(list_append_tv, reovim_tv_list_append_tv, (host: *const ValueHost, l: *mut List, value: *const Value) -> (), {
    // SAFETY: copied value gains ownership before its node is linked.
    unsafe { let ni = item_alloc(host); clone_new(host, value, &mut *ptr::addr_of_mut!((*ni).value).cast::<core::mem::MaybeUninit<Value>>()); list_append(host, l, ni); }
});
kernel!(list_append_owned, reovim_tv_list_append_owned_tv, (host: *const ValueHost, l: *mut List, value: Value) -> *mut Value, {
    // SAFETY: ownership moves into a newly allocated node; no second reference is created.
    unsafe { let ni = item_alloc(host); ptr::addr_of_mut!((*ni).value).write(value); list_append(host, l, ni); ptr::addr_of_mut!((*ni).value) }
});
kernel!(list_append_list, reovim_tv_list_append_list, (host: *const ValueHost, l: *mut List, inner: *mut List) -> (), {
    // SAFETY: nullable nested list, reference increment follows insertion as in C.
    unsafe {
        list_append_owned(host, l, Value { kind: LIST, lock: 0, data: Payload { list: inner } });
        if !inner.is_null() { (*inner).refs += 1; }
    }
});
kernel!(list_append_dict, reovim_tv_list_append_dict, (host: *const ValueHost, l: *mut List, dict: *mut Dict) -> (), {
    // SAFETY: nullable nested dictionary, exactly one additional reference.
    unsafe {
        list_append_owned(host, l, Value { kind: DICT, lock: 0, data: Payload { dict } });
        if !dict.is_null() { (*dict).refs += 1; }
    }
});
kernel!(list_append_string, reovim_tv_list_append_string, (host: *const ValueHost, l: *mut List, s: *const u8, len: isize) -> (), {
    // SAFETY: explicit lengths may include NUL; -1 uses terminated length; NULL remains NULL.
    unsafe {
        let string = if s.is_null() { ptr::null_mut() }
        else { duplicate(host, s, if len >= 0 { len as usize } else { garray::string_len(s) }) };
        list_append_owned(host, l, Value { kind: STRING, lock: 0, data: Payload { string } });
    }
});
kernel!(list_append_allocated, reovim_tv_list_append_allocated_string, (host: *const ValueHost, l: *mut List, string: *mut u8) -> (), {
    // SAFETY: nullable string ownership transfers without allocation/copying.
    unsafe { list_append_owned(host, l, Value { kind: STRING, lock: 0, data: Payload { string } }); }
});
kernel!(list_append_number, reovim_tv_list_append_number, (host: *const ValueHost, l: *mut List, number: i64) -> (), {
    // SAFETY: numeric union and type are initialized before node insertion.
    unsafe { list_append_owned(host, l, Value { kind: NUMBER, lock: 0, data: Payload { number } }); }
});
kernel!(list_alloc_ret, reovim_tv_list_alloc_ret, (host: *const ValueHost, tv: *mut Value, len: isize) -> *mut List, {
    // SAFETY: newly allocated list acquires its return-value reference.
    unsafe {
        let l = list_alloc(host, len); (*l).refs += 1;
        (*tv).kind = LIST; (*tv).lock = 0; (*tv).data.list = l; l
    }
});
kernel!(value_number, reovim_tv_get_number_chk, (host: *const ValueHost, tv: *const Value, error: *mut bool) -> i64, {
    // SAFETY: only the active union member is read; successful reads leave error untouched.
    unsafe {
        match (*tv).kind {
            FUNC | PARTIAL | LIST | DICT | BLOB | FLOAT => { (host.message)(*host.num_errors.add((*tv).kind as usize)); }
            NUMBER => return (*tv).data.number,
            STRING => {
                let mut n = 0;
                if !(*tv).data.string.is_null() {
                    crate::text::reovim_text_str2nr((*tv).data.string, ptr::null_mut(), ptr::null_mut(), 15, &mut n, ptr::null_mut(), 0, false, ptr::null_mut());
                }
                return n;
            }
            BOOL => return i64::from((*tv).data.small == 1),
            SPECIAL => return 0,
            UNKNOWN => { (host.string_error)(host.intern_error, c"tv_get_number(UNKNOWN)".as_ptr().cast()); }
            _ => {}
        }
        if error.is_null() { -1 } else { *error = true; 0 }
    }
});
kernel!(value_float, reovim_tv_get_float, (host: *const ValueHost, tv: *const Value) -> f64, {
    // SAFETY: tag selects one initialized union member; diagnostic strings follow pinned C.
    unsafe {
        let error = match (*tv).kind {
            NUMBER => return (*tv).data.number as f64,
            FLOAT => return (*tv).data.float,
            PARTIAL | FUNC => c"E891: Using a Funcref as a Float",
            STRING => c"E892: Using a String as a Float",
            LIST => c"E893: Using a List as a Float",
            DICT => c"E894: Using a Dictionary as a Float",
            BOOL => c"E362: Using a boolean value as a Float",
            SPECIAL => c"E907: Using a special value as a Float",
            BLOB => c"E975: Using a Blob as a Float",
            UNKNOWN => {
                (host.string_error)(host.intern_error, c"tv_get_float(UNKNOWN)".as_ptr().cast());
                return 0.0;
            }
            _ => return 0.0,
        };
        (host.message)(error.as_ptr().cast()); 0.0
    }
});
#[inline]
unsafe fn write_number(buf: *mut u8, number: i64) {
    // SAFETY: the C NUMBUFLEN output holds every i64 decimal representation plus NUL.
    unsafe {
        let mut digits = [0u8; 20];
        let mut n = number.unsigned_abs();
        let mut i = 20;
        loop {
            i -= 1;
            digits[i] = b'0' + (n % 10) as u8;
            n /= 10;
            if n == 0 {
                break;
            }
        }
        let mut out = buf;
        if number < 0 {
            *out = b'-';
            out = out.add(1);
        }
        ptr::copy_nonoverlapping(digits.as_ptr().add(i), out, 20 - i);
        *out.add(20 - i) = 0;
    }
}
kernel!(value_string, reovim_tv_get_string_buf_chk, (host: *const ValueHost, tv: *const Value, buf: *mut u8) -> *const u8, {
    // SAFETY: output has NUMBUFLEN bytes; tables and tagged values are borrowed from C.
    unsafe {
        match (*tv).kind {
            NUMBER => { write_number(buf, (*tv).data.number); buf }
            FLOAT => { (host.format_float)(buf, (*tv).data.float); buf }
            STRING => { if (*tv).data.string.is_null() { host.empty } else { (*tv).data.string } }
            BOOL | SPECIAL => {
                let table = if (*tv).kind == BOOL { host.bool_names } else { host.special_names };
                let s = *table.add((*tv).data.small as usize);
                ptr::copy_nonoverlapping(s, buf, garray::string_len(s) + 1); buf
            }
            PARTIAL | FUNC | LIST | DICT | BLOB | UNKNOWN => {
                (host.message)(*host.str_errors.add((*tv).kind as usize)); ptr::null()
            }
            _ => ptr::null(),
        }
    }
});
kernel!(list_find_nr, reovim_tv_list_find_nr, (host: *const ValueHost, l: *mut List, n: i32, error: *mut bool) -> i64, {
    // SAFETY: lookup checks range before reading the item's active value.
    unsafe {
        let item = list_find(host, l, n);
        if item.is_null() { if !error.is_null() { *error = true; } return -1; }
        value_number(host, ptr::addr_of!((*item).value), error)
    }
});
kernel!(list_find_str, reovim_tv_list_find_str, (host: *const ValueHost, l: *mut List, n: i32) -> *const u8, {
    // SAFETY: static host string buffer semantics are retained for non-string values.
    unsafe {
        let item = list_find(host, l, n);
        if item.is_null() {
            (host.number_error)(host.list_index_error, i64::from(n));
            return ptr::null();
        }
        (host.string)(ptr::addr_of!((*item).value), ptr::null_mut(), false)
    }
});

#[inline]
unsafe fn list_copy_mode<const DEEP: bool>(
    host: &ValueHost,
    conv: *const c_void,
    orig: *mut List,
    copy_id: i32,
) -> *mut List {
    // SAFETY: GC/copy identity is published before recursive callbacks; failed node ownership is cleaned up.
    unsafe {
        if orig.is_null() {
            return ptr::null_mut();
        }
        let copy = list_alloc(host, (*orig).len as isize);
        (*copy).refs += 1;
        if copy_id != 0 {
            (*orig).copy_id = copy_id;
            (*orig).copy_list = copy;
        }
        let mut item = (*orig).first;
        while !item.is_null() {
            if *host.got_int {
                break;
            }
            let ni = item_alloc(host);
            if DEEP {
                if host.deep_copy(
                    conv,
                    ptr::addr_of_mut!((*item).value),
                    ptr::addr_of_mut!((*ni).value),
                    DEEP,
                    copy_id,
                ) == 0
                {
                    (host.free)(ni.cast());
                    list_unref(host, copy);
                    return ptr::null_mut();
                }
            } else {
                clone_new(
                    host,
                    ptr::addr_of!((*item).value),
                    &mut *ptr::addr_of_mut!((*ni).value).cast::<core::mem::MaybeUninit<Value>>(),
                );
            }
            list_append(host, copy, ni);
            item = (*item).next;
        }
        copy
    }
}
kernel!(list_copy, reovim_tv_list_copy, (host: *const ValueHost, conv: *const c_void, orig: *mut List, deep: bool, copy_id: i32) -> *mut List, {
    // SAFETY: select the copy mode once; allocation, recursion and cleanup retain the Native order.
    unsafe {
        if deep { list_copy_mode::<true>(host, conv, orig, copy_id) }
        else { list_copy_mode::<false>(host, conv, orig, copy_id) }
    }
});
kernel!(list_extend, reovim_tv_list_extend, (host: *const ValueHost, dest: *mut List, source: *const List, before: *mut ListItem) -> (), {
    // SAFETY: original source count and predecessor's next link bound self-extension.
    unsafe {
        let mut todo = list_len(source);
        let prev = if before.is_null() { ptr::null_mut() } else { (*before).prev };
        let saved_next = if prev.is_null() { ptr::null_mut() } else { (*prev).next };
        let mut item = first(source);
        while !item.is_null() && todo != 0 {
            todo -= 1;
            list_insert_tv(host, dest, ptr::addr_of!((*item).value), before);
            item = if item == prev { saved_next } else { (*item).next };
        }
    }
});
kernel!(list_concat, reovim_tv_list_concat, (host: *const ValueHost, l1: *mut List, l2: *mut List, tv: *mut Value) -> i32, {
    // SAFETY: copies acquire references; destination payload is not overwritten on non-empty-copy failure.
    unsafe {
        (*tv).kind = LIST; (*tv).lock = 0;
        let l = if l1.is_null() && l2.is_null() { ptr::null_mut() }
        else if l1.is_null() { list_copy(host, ptr::null(), l2, false, 0) }
        else {
            let l = list_copy(host, ptr::null(), l1, false, 0);
            if !l.is_null() && !l2.is_null() { list_extend(host, l, l2, ptr::null_mut()); }
            l
        };
        if l.is_null() && !(l1.is_null() && l2.is_null()) { return 0; }
        (*tv).data.list = l; 1
    }
});
kernel!(list_slice, reovim_tv_list_slice, (host: *const ValueHost, orig: *mut List, mut_n1: i64, n2: i64) -> *mut List, {
    // SAFETY: caller normalizes the range; empty ranges never dereference the lookup result.
    unsafe {
        let mut n1 = mut_n1;
        let l = list_alloc(host, (n2 - n1 + 1) as isize);
        let mut item = list_find(host, orig, n1 as i32);
        while n1 <= n2 {
            list_append_tv(host, l, ptr::addr_of!((*item).value));
            item = (*item).next; n1 += 1;
        }
        l
    }
});
kernel!(list_slice_index, reovim_tv_list_slice_or_index, (host: *const ValueHost, list: *mut List, range: bool, n1_arg: i64, n2_arg: i64, exclusive: bool, tv: *mut Value, verbose: bool) -> i32, {
    let _ = list;
    // SAFETY: copy or slice before clearing the old container, allowing its final reference to disappear.
    unsafe {
        let len = i64::from(list_len((*tv).data.list)); let mut n1 = n1_arg; let mut n2 = n2_arg;
        if n1 < 0 { n1 = len.wrapping_add(n1); }
        if n1 < 0 || n1 >= len {
            if !range {
                if verbose { (host.number_error)(host.list_index_error, n1_arg); }
                return 0;
            }
            n1 = len;
        }
        if range {
            if n2 < 0 { n2 = len.wrapping_add(n2); }
            else if n2 >= len { n2 = len - i64::from(!exclusive); }
            if exclusive { n2 = n2.wrapping_sub(1); }
            if n2 < 0 || n2.wrapping_add(1) < n1 { n2 = -1; }
            let l = list_slice(host, (*tv).data.list, n1, n2);
            clear_value(host, tv); (*tv).kind = LIST; (*tv).data.list = l; (*l).refs += 1;
        } else {
            let item = list_find(host, (*tv).data.list, n1 as i32);
            let mut value = core::mem::MaybeUninit::<Value>::uninit();
            value_copy(host, ptr::addr_of!((*item).value), value.as_mut_ptr());
            clear_value(host, tv); ptr::copy_nonoverlapping(value.as_ptr(), tv, 1);
        }
        1
    }
});
kernel!(list_range_one, reovim_tv_list_check_range_index_one, (host: *const ValueHost, l: *mut List, n1: *mut i32, quiet: bool) -> *mut ListItem, {
    // SAFETY: normalizes writable lower index and emits no diagnostic for quiet calls.
    unsafe {
        let item = list_find_index(host, l, n1);
        if item.is_null() && !quiet { (host.number_error)(host.list_index_error, i64::from(*n1)); }
        item
    }
});
kernel!(list_range_two, reovim_tv_list_check_range_index_two, (host: *const ValueHost, l: *mut List, n1: *mut i32, li1: *const ListItem, n2: *mut i32, quiet: bool) -> i32, {
    // SAFETY: only valid indexed nodes are searched for identity; failed upper bounds preserve lower index.
    unsafe {
        if *n2 < 0 {
            let ni = list_find(host, l, *n2);
            if ni.is_null() {
                if !quiet { (host.number_error)(host.list_index_error, i64::from(*n2)); }
                return 0;
            }
            *n2 = list_idx(host, l, ni);
        }
        if *n1 < 0 { *n1 = list_idx(host, l, li1); }
        if *n2 < *n1 {
            if !quiet { (host.number_error)(host.list_index_error, i64::from(*n2)); }
            return 0;
        }
        1
    }
});
kernel!(list_assign, reovim_tv_list_assign_range, (host: *const ValueHost, dest: *mut List, src: *mut List, idx1_arg: i32, idx2: i32, empty_idx2: bool, op: *const u8, varname: *const u8) -> i32, {
    // SAFETY: preflight all touched locks before mutations; reread links after callbacks/append.
    unsafe {
        let mut idx1 = idx1_arg;
        let first_li = list_find_index(host, dest, &mut idx1);
        let mut idx = idx1; let mut dest_li = first_li; let mut src_li = first(src);
        while !src_li.is_null() && !dest_li.is_null() {
            if (host.lock)((*dest_li).value.lock, varname, host.cstring) { return 0; }
            src_li = (*src_li).next;
            if src_li.is_null() || (!empty_idx2 && idx2 == idx) { break; }
            dest_li = (*dest_li).next; idx += 1;
        }
        idx = idx1; dest_li = first_li; src_li = first(src);
        while !src_li.is_null() {
            assert!(!dest_li.is_null());
            if !op.is_null() && *op != b'=' {
                (host.mod_op)(ptr::addr_of_mut!((*dest_li).value), ptr::addr_of_mut!((*src_li).value), op);
            } else {
                clear_value(host, ptr::addr_of_mut!((*dest_li).value));
                value_copy(host, ptr::addr_of!((*src_li).value), ptr::addr_of_mut!((*dest_li).value));
            }
            src_li = (*src_li).next;
            if src_li.is_null() || (!empty_idx2 && idx2 == idx) { break; }
            if (*dest_li).next.is_null() { list_append_number(host, dest, 0); dest_li = (*dest).last; }
            else { dest_li = (*dest_li).next; }
            idx += 1;
        }
        if !src_li.is_null() {
            (host.message)(c"E710: List value has more items than target".as_ptr().cast()); return 0;
        }
        if if empty_idx2 { !dest_li.is_null() && !(*dest_li).next.is_null() } else { idx != idx2 } {
            (host.message)(c"E711: List value has not enough items".as_ptr().cast()); return 0;
        }
        1
    }
});
kernel!(list_flatten, reovim_tv_list_flatten, (host: *const ValueHost, l: *mut List, first_item: *mut ListItem, maxitems: i64, maxdepth: i64) -> (), {
    // SAFETY: cache next before removal; recursive flatten completes before freeing the original value.
    unsafe {
        if maxdepth == 0 { return; }
        let mut item = if first_item.is_null() { (*l).first } else { first_item }; let mut done = 0i32;
        while !item.is_null() && i64::from(done) < maxitems {
            let next = (*item).next;
            (host.breakcheck)(); if *host.got_int { return; }
            if (*item).value.kind == LIST {
                let inner = (*item).value.data.list;
                list_drop(host, l, item, item); list_extend(host, l, inner, next);
                if maxdepth > 0 {
                    let start = if (*item).prev.is_null() { (*l).first } else { (*(*item).prev).next };
                    // C reads inner->lv_len here (non-NULL is its positive-depth input contract).
                    list_flatten(host, l, start, i64::from((*inner).len), maxdepth - 1);
                }
                clear_value(host, ptr::addr_of_mut!((*item).value)); (host.free)(item.cast());
            }
            done += 1; item = next;
        }
    }
});

#[inline]
pub(crate) unsafe fn dict_key(di: *const DictItem) -> *const u8 {
    // SAFETY: the variable-sized key lives at the pinned C flexible-array offset.
    unsafe { ptr::addr_of!((*di).key).cast() }
}
#[inline]
unsafe fn dict_slot_item(slot: *const HashItem) -> *mut DictItem {
    // SAFETY: live slot keys are embedded in separately allocated dictionary items.
    unsafe { (*slot).key.sub(offset_of!(DictItem, key)).cast_mut().cast() }
}
#[inline]
unsafe fn dict_len(d: *const Dict) -> usize {
    // SAFETY: nullable live dictionary.
    unsafe { if d.is_null() { 0 } else { (*d).table.used } }
}
#[inline]
pub(crate) unsafe fn each_dict(
    host: &ValueHost,
    d: *const Dict,
    mut f: impl FnMut(*mut HashItem, *mut DictItem) -> bool,
) {
    // SAFETY: mirrors HASHTAB_ITER's initial live count and raw slot progression.
    unsafe {
        if d.is_null() {
            return;
        }
        let mut todo = (*d).table.used;
        let mut slot = (*d).table.array;
        while todo > 0 {
            if !(*slot).key.is_null() && (*slot).key != host.removed {
                todo -= 1;
                if !f(slot, dict_slot_item(slot)) {
                    break;
                }
            }
            slot = slot.add(1);
        }
    }
}
kernel!(dict_item_alloc, reovim_tv_dict_item_alloc_len, (host: *const ValueHost, key: *const u8, len: usize) -> *mut DictItem, {
    // SAFETY: allocate at least sizeof(C dictitem_T), including short flexible-array keys.
    unsafe {
        let size = size_of::<DictItem>().max(offset_of!(DictItem, key) + len + 1);
        let di = (host.malloc)(size).cast::<DictItem>();
        let dst = ptr::addr_of_mut!((*di).key).cast::<u8>();
        ptr::copy_nonoverlapping(key, dst, len); *dst.add(len) = 0;
        (*di).flags = 16; (*di).value.lock = 0; (*di).value.kind = UNKNOWN;
        di
    }
});
kernel!(dict_item_free, reovim_tv_dict_item_free, (host: *const ValueHost, di: *mut DictItem) -> (), {
    // SAFETY: value always clears; only DI_FLAGS_ALLOC storage is released.
    unsafe { clear_value(host, ptr::addr_of_mut!((*di).value)); if (*di).flags & 16 != 0 { (host.free)(di.cast()); } }
});
kernel!(dict_item_copy, reovim_tv_dict_item_copy, (host: *const ValueHost, di: *const DictItem) -> *mut DictItem, {
    // SAFETY: original key is terminated; copied value acquires references independently.
    unsafe {
        let key = dict_key(di); let copy = dict_item_alloc(host, key, garray::string_len(key));
        clone_new(host, ptr::addr_of!((*di).value), &mut *ptr::addr_of_mut!((*copy).value).cast::<core::mem::MaybeUninit<Value>>()); copy
    }
});
kernel!(dict_alloc, reovim_tv_dict_alloc, (host: *const ValueHost) -> *mut Dict, {
    // SAFETY: zeroed C-owned allocation, published to GC before caller can create cycles.
    unsafe {
        let d = (host.calloc)(1, size_of::<Dict>()).cast::<Dict>();
        let head = *host.gc_dict;
        if !head.is_null() { (*head).used_prev = d; }
        (*d).used_next = head; (*d).used_prev = ptr::null_mut(); *host.gc_dict = d;
        crate::hashtab::reovim_hash_init(ptr::addr_of_mut!((*d).table));
        let q = ptr::addr_of_mut!((*d).watchers); (*q).next = q; (*q).prev = q;
        (*d).lua_ref = host.lua_noref; d
    }
});
kernel!(dict_free_dict, reovim_tv_dict_free_dict, (host: *const ValueHost, d: *mut Dict) -> (), {
    // SAFETY: unlink GC links before invoking Lua cleanup and releasing allocation.
    unsafe {
        if (*d).used_prev.is_null() { *host.gc_dict = (*d).used_next; }
        else { (*(*d).used_prev).used_next = (*d).used_next; }
        if !(*d).used_next.is_null() { (*(*d).used_next).used_prev = (*d).used_prev; }
        (host.clear_lua)(ptr::addr_of_mut!((*d).lua_ref)); (host.free)(d.cast());
    }
});
kernel!(dict_free_contents, reovim_tv_dict_free_contents, (host: *const ValueHost, d: *mut Dict) -> (), {
    // SAFETY: hash lock prevents resizing; unlink items/watchers before recursive cleanup.
    unsafe {
        let table = ptr::addr_of_mut!((*d).table);
        crate::hashtab::reovim_hash_lock(table); assert!((*table).locked > 0);
        each_dict(host, d, |slot, di| {
            (host.hash_remove)(table, slot); dict_item_free(host, di); true
        });
        let q = ptr::addr_of_mut!((*d).watchers);
        loop {
            let w = (*q).next; if w == q { break; }
            let next = (*w).next; let prev = (*w).prev;
            (*next).prev = prev; (*prev).next = next;
            host.free_watcher(w.cast::<u8>().sub(host.watcher_offset).cast());
        }
        (host.hash_clear)(table); (*table).locked -= 1;
        crate::hashtab::reovim_hash_init(table);
    }
});
kernel!(dict_free, reovim_tv_dict_free, (host: *const ValueHost, d: *mut Dict) -> (), {
    // SAFETY: preserves GC's free-unreferenced-items guard.
    unsafe { if *host.in_free { return; } dict_free_contents(host, d); dict_free_dict(host, d); }
});
kernel_abi!(dict_unref, reovim_tv_dict_unref, (host: *const ValueHost, d: *mut Dict) -> (), {
    // SAFETY: nullable dictionary; decrement occurs before the free guard is evaluated.
    unsafe { if !d.is_null() { (*d).refs -= 1; if (*d).refs <= 0 { dict_free(host, d); } } }
});
kernel!(dict_find, reovim_tv_dict_find, (host: *const ValueHost, d: *const Dict, key: *const u8, len: isize) -> *mut DictItem, {
    // SAFETY: hash lookup shares the existing Rust kernel; no C bridge per nested lookup.
    unsafe {
        if d.is_null() { return ptr::null_mut(); }
        let slot = if len < 0 {
            crate::hashtab::reovim_hash_find((*d).table.array, (*d).table.mask, key, host.removed)
        } else {
            crate::hashtab::reovim_hash_find_len((*d).table.array, (*d).table.mask, key, len as usize, host.removed)
        };
        if (*slot).key.is_null() || (*slot).key == host.removed { ptr::null_mut() }
        else { dict_slot_item(slot) }
    }
});
kernel!(dict_item_remove, reovim_tv_dict_item_remove, (host: *const ValueHost, d: *mut Dict, item: *mut DictItem) -> (), {
    // SAFETY: slot removal does not free item; value/storage cleanup occurs exactly once afterward.
    unsafe {
        let key = dict_key(item); let table = ptr::addr_of_mut!((*d).table);
        let hi = crate::hashtab::reovim_hash_find((*table).array, (*table).mask, key, host.removed);
        if (*hi).key.is_null() || (*hi).key == host.removed {
            (host.string_error)(host.intern_error, c"tv_dict_item_remove()".as_ptr().cast());
        } else { (host.hash_remove)(table, hi); }
        dict_item_free(host, item);
    }
});
kernel!(dict_get_tv, reovim_tv_dict_get_tv, (host: *const ValueHost, d: *mut Dict, key: *const u8, tv: *mut Value) -> i32, {
    // SAFETY: no destination writes on a missing key; found value gains copied ownership.
    unsafe {
        let di = dict_find(host, d, key, -1); if di.is_null() { return 0; }
        value_copy(host, ptr::addr_of!((*di).value), tv); 1
    }
});
pub(crate) unsafe fn dict_find_known(
    host: *const ValueHost,
    d: *const Dict,
    key: *const u8,
    len: usize,
    hash: usize,
) -> *mut DictItem {
    unsafe {
        if d.is_null() {
            return ptr::null_mut();
        }
        let host = &*host;
        let slot = crate::hashtab::reovim_hash_lookup(
            (*d).table.array,
            (*d).table.mask,
            key,
            len,
            hash,
            host.removed,
        );
        if (*slot).key.is_null() || (*slot).key == host.removed {
            ptr::null_mut()
        } else {
            dict_slot_item(slot)
        }
    }
}
// Fixed tag-stack keys reuse canonical conversion and ownership services.
pub(crate) unsafe fn dict_number_known(
    host: *const ValueHost,
    d: *const Dict,
    key: *const u8,
    len: usize,
    hash: usize,
) -> i64 {
    unsafe {
        let host = &*host;
        let di = dict_find_known(host, d, key, len, hash);
        if di.is_null() {
            return 0;
        }
        let mut error = false;
        value_number(host, ptr::addr_of!((*di).value), &mut error)
    }
}
pub(crate) unsafe fn dict_owned_string_known(
    host: *const ValueHost,
    d: *const Dict,
    key: *const u8,
    len: usize,
    hash: usize,
    buf: *mut u8,
) -> *mut u8 {
    unsafe {
        let host = &*host;
        let di = dict_find_known(host, d, key, len, hash);
        if di.is_null() {
            return ptr::null_mut();
        }
        let s = value_string(host, ptr::addr_of!((*di).value), buf);
        let s = if s.is_null() { host.empty } else { s };
        duplicate(host, s, garray::string_len(s))
    }
}
kernel!(dict_get_number, reovim_tv_dict_get_number_def, (host: *const ValueHost, d: *const Dict, key: *const u8, default: i32) -> i64, {
    // SAFETY: tv_get_number uses an initialized error output, affecting type-error return value.
    unsafe {
        let di = dict_find(host, d, key, -1); if di.is_null() { return i64::from(default); }
        let mut error = false; value_number(host, ptr::addr_of!((*di).value), &mut error)
    }
});
kernel!(dict_get_bool, reovim_tv_dict_get_bool, (host: *const ValueHost, d: *const Dict, key: *const u8, default: i32) -> i64, {
    // SAFETY: tv_get_bool differs from tv_get_number on invalid types (NULL error output).
    unsafe {
        let di = dict_find(host, d, key, -1); if di.is_null() { return i64::from(default); }
        value_number(host, ptr::addr_of!((*di).value), ptr::null_mut())
    }
});
kernel!(dict_get_string_buf, reovim_tv_dict_get_string_buf, (host: *const ValueHost, d: *const Dict, key: *const u8, buf: *mut u8) -> *const u8, {
    // SAFETY: typed conversion runs in Rust; uncheckable types become borrowed empty strings.
    unsafe {
        let di = dict_find(host, d, key, -1); if di.is_null() { return ptr::null(); }
        let s = value_string(host, ptr::addr_of!((*di).value), buf);
        if s.is_null() { host.empty } else { s }
    }
});
kernel!(dict_get_string_checked, reovim_tv_dict_get_string_buf_chk, (host: *const ValueHost, d: *const Dict, key: *const u8, len: isize, buf: *mut u8, default: *const u8) -> *const u8, {
    // SAFETY: checked conversion preserves NULL on type error and supplied default on missing key.
    unsafe {
        let di = dict_find(host, d, key, len); if di.is_null() { return default; }
        value_string(host, ptr::addr_of!((*di).value), buf)
    }
});
kernel!(dict_get_string, reovim_tv_dict_get_string, (host: *const ValueHost, d: *const Dict, key: *const u8, save: bool, buf: *mut u8) -> *mut u8, {
    // SAFETY: wrapper supplies C's persistent number buffer; optional duplication is C-owned.
    unsafe {
        let s = dict_get_string_buf(host, d, key, buf);
        if save && !s.is_null() { duplicate(host, s, garray::string_len(s)) } else { s.cast_mut() }
    }
});
kernel!(dict_add, reovim_tv_dict_add, (host: *const ValueHost, d: *mut Dict, item: *mut DictItem) -> i32, {
    // SAFETY: scope/function-name validation remains a host service before hash mutation.
    unsafe {
        if host.wrong_func(d, ptr::addr_of_mut!((*item).value), dict_key(item)) != 0 { return 0; }
        (host.hash_add)(ptr::addr_of_mut!((*d).table), dict_key(item))
    }
});
#[inline]
unsafe fn dict_add_owned(
    host: &ValueHost,
    d: *mut Dict,
    key: *const u8,
    len: usize,
    value: Value,
) -> i32 {
    // SAFETY: ownership of value transfers even when duplicate insertion fails.
    unsafe {
        let item = dict_item_alloc(host, key, len);
        (*item).value.kind = value.kind;
        ptr::copy_nonoverlapping(
            ptr::addr_of!(value.data),
            ptr::addr_of_mut!((*item).value.data),
            1,
        );
        match value.kind {
            LIST => {
                let l = value.data.list;
                if !l.is_null() {
                    (*l).refs += 1;
                }
            }
            DICT => {
                (*value.data.dict).refs += 1;
            }
            _ => {}
        }
        if dict_add(host, d, item) == 0 {
            dict_item_free(host, item);
            return 0;
        }
        1
    }
}
kernel!(dict_add_list, reovim_tv_dict_add_list, (host: *const ValueHost, d: *mut Dict, key: *const u8, len: usize, list: *mut List) -> i32, {
    // SAFETY: nullable list gains one reference after allocation, balanced on failed insertion.
    unsafe { dict_add_owned(host, d, key, len, Value { kind: LIST, lock: 0, data: Payload { list } }) }
});
kernel!(dict_add_dict, reovim_tv_dict_add_dict, (host: *const ValueHost, d: *mut Dict, key: *const u8, len: usize, dict: *mut Dict) -> i32, {
    // SAFETY: dictionary argument is non-NULL; failure cleanup balances the added reference.
    unsafe { dict_add_owned(host, d, key, len, Value { kind: DICT, lock: 0, data: Payload { dict } }) }
});
kernel!(dict_add_tv, reovim_tv_dict_add_tv, (host: *const ValueHost, d: *mut Dict, key: *const u8, len: usize, tv: *const Value) -> i32, {
    // SAFETY: copied value ownership belongs to item, including on duplicate-key failure.
    unsafe {
        let item = dict_item_alloc(host, key, len); clone_new(host, tv, &mut *ptr::addr_of_mut!((*item).value).cast::<core::mem::MaybeUninit<Value>>());
        if dict_add(host, d, item) == 0 { dict_item_free(host, item); return 0; } 1
    }
});
kernel!(dict_add_nr, reovim_tv_dict_add_nr, (host: *const ValueHost, d: *mut Dict, key: *const u8, len: usize, number: i64) -> i32, {
    // SAFETY: tagged numeric value has no additional allocation/refcount.
    unsafe { dict_add_owned(host, d, key, len, Value { kind: NUMBER, lock: 0, data: Payload { number } }) }
});
kernel!(dict_add_float, reovim_tv_dict_add_float, (host: *const ValueHost, d: *mut Dict, key: *const u8, len: usize, float: f64) -> i32, {
    // SAFETY: tagged float value has no additional allocation/refcount.
    unsafe { dict_add_owned(host, d, key, len, Value { kind: FLOAT, lock: 0, data: Payload { float } }) }
});
kernel!(dict_add_bool, reovim_tv_dict_add_bool, (host: *const ValueHost, d: *mut Dict, key: *const u8, len: usize, small: i32) -> i32, {
    // SAFETY: bool enum initializes only its active four-byte payload, as C does.
    unsafe { dict_add_owned(host, d, key, len, Value { kind: BOOL, lock: 0, data: Payload { small } }) }
});
kernel!(dict_add_string, reovim_tv_dict_add_allocated_str, (host: *const ValueHost, d: *mut Dict, key: *const u8, len: usize, string: *mut u8) -> i32, {
    // SAFETY: string ownership always transfers, including when duplicate insertion fails.
    unsafe { dict_add_owned(host, d, key, len, Value { kind: STRING, lock: 0, data: Payload { string } }) }
});
kernel!(dict_add_str_len, reovim_tv_dict_add_str_len, (host: *const ValueHost, d: *mut Dict, key: *const u8, key_len: usize, s: *const u8, len: i32) -> i32, {
    // SAFETY: xstrndup clamps to the first NUL; NULL value remains NULL.
    unsafe {
        let string = if s.is_null() { ptr::null_mut() } else {
            let n = if len < 0 { garray::string_len(s) } else {
                let mut n = 0; while n < len as usize && *s.add(n) != 0 { n += 1; } n
            };
            duplicate(host, s, n)
        };
        dict_add_string(host, d, key, key_len, string)
    }
});
kernel!(dict_add_func, reovim_tv_dict_add_func, (host: *const ValueHost, d: *mut Dict, key: *const u8, key_len: usize, name: *const u8, name_len: usize) -> i32, {
    // SAFETY: host marshals ufunc's name span; function reference is added only after successful insertion.
    unsafe {
        let string = duplicate(host, name, name_len);
        let item = dict_item_alloc(host, key, key_len); (*item).value.kind = FUNC; (*item).value.data.string = string;
        if dict_add(host, d, item) == 0 { dict_item_free(host, item); return 0; }
        (host.func_ref)(string); 1
    }
});
kernel!(dict_clear, reovim_tv_dict_clear, (host: *const ValueHost, d: *mut Dict) -> (), {
    // SAFETY: lock blocks rehash; preserve C's clear-before-hash-remove ordering.
    unsafe {
        let table = ptr::addr_of_mut!((*d).table); crate::hashtab::reovim_hash_lock(table); assert!((*table).locked > 0);
        each_dict(host, d, |slot, di| { dict_item_free(host, di); (host.hash_remove)(table, slot); true });
        (host.hash_unlock)(table);
    }
});
kernel!(dict_readonly, reovim_tv_dict_set_keys_readonly, (host: *const ValueHost, d: *mut Dict) -> (), {
    // SAFETY: changing item flags cannot resize the table.
    unsafe { each_dict(host, d, |_, di| { (*di).flags |= 5; true }); }
});
kernel!(dict_alloc_lock, reovim_tv_dict_alloc_lock, (host: *const ValueHost, lock: i32) -> *mut Dict, {
    // SAFETY: fresh dictionary's lock is set before it escapes.
    unsafe { let d = dict_alloc(host); (*d).lock = lock; d }
});
kernel!(dict_alloc_ret, reovim_tv_dict_alloc_ret, (host: *const ValueHost, tv: *mut Value) -> (), {
    // SAFETY: preserve existing tv lock; only the dictionary return setter is used by C.
    unsafe { let d = dict_alloc_lock(host, 0); (*tv).kind = DICT; (*tv).data.dict = d; (*d).refs += 1; }
});

#[inline(always)]
unsafe fn blob_len(b: *const Blob) -> i32 {
    // SAFETY: nullable live blob, matching the host accessor.
    unsafe { if b.is_null() { 0 } else { (*b).array.len } }
}
#[inline]
unsafe fn blob_set_ret(tv: *mut Value, b: *mut Blob) {
    // SAFETY: borrowed output; the host setter deliberately retains the existing lock.
    unsafe {
        (*tv).kind = BLOB;
        (*tv).data.blob = b;
        if !b.is_null() {
            (*b).refs += 1;
        }
    }
}
kernel!(blob_alloc, reovim_tv_blob_alloc, (host: *const ValueHost) -> *mut Blob, {
    // SAFETY: zeroed host allocation, byte-sized growarray initialized before return.
    unsafe {
        let b = (host.calloc)(1, size_of::<Blob>()).cast::<Blob>();
        garray::reovim_ga_init(host.array, ptr::addr_of_mut!((*b).array), 1, 100); b
    }
});
kernel!(blob_free, reovim_tv_blob_free, (host: *const ValueHost, b: *mut Blob) -> (), {
    // SAFETY: owned byte buffer is released before the blob object.
    unsafe { garray::clear(host.array, ptr::addr_of_mut!((*b).array)); (host.free)(b.cast()); }
});
kernel_abi!(blob_unref, reovim_tv_blob_unref, (host: *const ValueHost, b: *mut Blob) -> (), {
    // SAFETY: nullable blob; unlike list/dict this does not use the GC free guard.
    unsafe { if !b.is_null() { (*b).refs -= 1; if (*b).refs <= 0 { blob_free(host, b); } } }
});
kernel_abi!(blob_equal, reovim_tv_blob_equal, (host: *const ValueHost, b1: *const Blob, b2: *const Blob) -> bool, {
    let _ = host;
    // SAFETY: empty/null equality is checked before either data pointer is dereferenced.
    unsafe {
        let len1 = blob_len(b1); let len2 = blob_len(b2);
        if (len1 == 0 && len2 == 0) || b1 == b2 { return true; }
        if len1 != len2 { return false; }
        if len1 >= 32 {
            let a = (*b1).array.data;
            let b = (*b2).array.data;
            // Preserve the cheap first-byte mismatch; immutable slices expose
            // bulk comparison without allocating or retaining host pointers.
            if *a != *b { return false; }
            return core::slice::from_raw_parts(a, len1 as usize)
                == core::slice::from_raw_parts(b, len1 as usize);
        }
        for i in 0..len1 as usize { if *(*b1).array.data.add(i) != *(*b2).array.data.add(i) { return false; } }
        true
    }
});
kernel!(blob_alloc_ret, reovim_tv_blob_alloc_ret, (host: *const ValueHost, tv: *mut Value) -> *mut Blob, {
    // SAFETY: fresh allocation acquires its return-value reference.
    unsafe { let b = blob_alloc(host); blob_set_ret(tv, b); b }
});
kernel!(blob_copy, reovim_tv_blob_copy, (host: *const ValueHost, from: *const Blob, tv: *mut Value) -> (), {
    // SAFETY: destination is a fresh return value, with exact C buffer capacity metadata.
    unsafe {
        (*tv).kind = BLOB; (*tv).lock = 0;
        if from.is_null() { (*tv).data.blob = ptr::null_mut(); }
        else {
            let b = blob_alloc_ret(host, tv); let len = (*from).array.len;
            if len > 0 {
                (*b).array.data = (host.malloc)(len as usize).cast();
                ptr::copy_nonoverlapping((*from).array.data, (*b).array.data, len as usize);
            }
            (*b).array.len = len; (*b).array.maxlen = len;
        }
    }
});
kernel!(blob_slice, reovim_tv_blob_slice, (host: *const ValueHost, blob: *const Blob, len: i32, n1_arg: i64, n2_arg: i64, exclusive: bool, tv: *mut Value) -> i32, {
    let _ = blob;
    // SAFETY: pinned C reads the source from rettv, including when blob differs; copies precede clear.
    unsafe {
        let len = i64::from(len); let mut n1 = n1_arg; let mut n2 = n2_arg;
        if n1 < 0 { n1 = len.wrapping_add(n1); if n1 < 0 { n1 = 0; } }
        if n2 < 0 { n2 = len.wrapping_add(n2); }
        else if n2 >= len { n2 = len - i64::from(!exclusive); }
        if exclusive { n2 = n2.wrapping_sub(1); }
        if n1 >= len || n2 < 0 || n1 > n2 {
            clear_value(host, tv); (*tv).kind = BLOB; (*tv).data.blob = ptr::null_mut();
        } else {
            let new_blob = blob_alloc(host); let count = (n2 - n1 + 1) as i32;
            garray::grow(host.array, ptr::addr_of_mut!((*new_blob).array), count);
            (*new_blob).array.len = count;
            let source = (*(*tv).data.blob).array.data;
            ptr::copy_nonoverlapping(source.add(n1 as usize), (*new_blob).array.data, count as usize);
            clear_value(host, tv); blob_set_ret(tv, new_blob);
        }
        1
    }
});
kernel!(blob_index, reovim_tv_blob_index, (host: *const ValueHost, blob: *const Blob, len: i32, idx_arg: i64, tv: *mut Value) -> i32, {
    let _ = blob;
    // SAFETY: normalized index is checked before reading the old blob and clearing its reference.
    unsafe {
        let mut idx = idx_arg; if idx < 0 { idx = i64::from(len).wrapping_add(idx); }
        if idx < i64::from(len) && idx >= 0 {
            let value = *(*(*tv).data.blob).array.data.add(idx as usize);
            clear_value(host, tv); (*tv).kind = NUMBER; (*tv).data.number = i64::from(value); 1
        } else { (host.number_error)(host.blob_index_error, idx); 0 }
    }
});
kernel!(blob_slice_index, reovim_tv_blob_slice_or_index, (host: *const ValueHost, blob: *const Blob, range: bool, n1: i64, n2: i64, exclusive: bool, tv: *mut Value) -> i32, {
    // SAFETY: length comes from rettv as in C; the explicit blob argument is passed through unchanged.
    unsafe { let len = blob_len((*tv).data.blob); if range { blob_slice(host, blob, len, n1, n2, exclusive, tv) } else { blob_index(host, blob, len, n1, tv) } }
});
kernel!(blob_check_index, reovim_tv_blob_check_index, (host: *const ValueHost, len: i32, n1: i64, quiet: bool) -> i32, {
    // SAFETY: diagnostics borrow the original translated host error string.
    unsafe { if n1 < 0 || n1 > i64::from(len) { if !quiet { (host.number_error)(host.blob_index_error, n1); } 0 } else { 1 } }
});
kernel!(blob_check_range, reovim_tv_blob_check_range, (host: *const ValueHost, len: i32, n1: i64, n2: i64, quiet: bool) -> i32, {
    // SAFETY: preserves upper-range validation and intentionally does not validate n1 separately.
    unsafe { if n2 < 0 || n2 >= i64::from(len) || n2 < n1 { if !quiet { (host.number_error)(host.blob_index_error, n2); } 0 } else { 1 } }
});
kernel!(blob_set_range, reovim_tv_blob_set_range, (host: *const ValueHost, dest: *mut Blob, n1: i64, n2: i64, src: *const Value) -> i32, {
    // SAFETY: valid destination range; self-assignment covers the entire Blob and leaves every byte unchanged.
    unsafe {
        let source = (*src).data.blob;
        if n2.wrapping_sub(n1).wrapping_add(1) != i64::from(blob_len(source)) {
            (host.message)(c"E972: Blob value does not have the right number of bytes".as_ptr().cast()); return 0;
        }
        let count = blob_len(source) as usize;
        if count == 1 {
            *(*dest).array.data.add(n1 as usize) = *(*source).array.data;
        } else if count != 0 && !ptr::eq(dest, source) {
            ptr::copy_nonoverlapping((*source).array.data, (*dest).array.data.add(n1 as usize), count);
        }
        1
    }
});
kernel!(blob_set_append, reovim_tv_blob_set_append, (host: *const ValueHost, b: *mut Blob, idx: i32, byte: u8) -> (), {
    // SAFETY: caller supplies nonnegative index; exactly-at-end reserves one new byte.
    unsafe {
        let gap = ptr::addr_of_mut!((*b).array);
        if idx <= (*gap).len {
            if idx == (*gap).len { garray::grow(host.array, gap, 1); (*gap).len += 1; }
            *(*gap).data.offset(idx as isize) = byte;
        }
    }
});
kernel!(blob_remove, reovim_tv_blob_remove, (host: *const ValueHost, args: *mut Value, tv: *mut Value, arg_error: *const u8) -> (), {
    // SAFETY: argument validation precedes byte access; copied removed range owns an independent buffer.
    unsafe {
        let b = (*args).data.blob;
        if !b.is_null() && (host.lock)((*b).lock, arg_error, host.translate) { return; }
        let mut error = false; let mut idx = value_number(host, args.add(1), &mut error);
        if error { return; }
        let len = blob_len(b); if idx < 0 { idx = i64::from(len).wrapping_add(idx); }
        if idx < 0 || idx >= i64::from(len) { (host.number_error)(host.blob_index_error, idx); return; }
        let p = (*b).array.data;
        if (*args.add(2)).kind == UNKNOWN {
            (*tv).data.number = i64::from(*p.add(idx as usize));
            ptr::copy(p.add(idx as usize + 1), p.add(idx as usize), (i64::from(len) - idx - 1) as usize);
            (*b).array.len -= 1;
        } else {
            let mut end = value_number(host, args.add(2), &mut error); if error { return; }
            if end < 0 { end = i64::from(len).wrapping_add(end); }
            if end >= i64::from(len) || idx > end { (host.number_error)(host.blob_index_error, end); return; }
            let copy = blob_alloc(host); let count = (end - idx + 1) as i32;
            (*copy).array.len = count;
            garray::grow(host.array, ptr::addr_of_mut!((*copy).array), count);
            ptr::copy_nonoverlapping(p.add(idx as usize), (*copy).array.data, count as usize);
            blob_set_ret(tv, copy);
            if i64::from(len) - end - 1 > 0 { ptr::copy(p.add(end as usize + 1), p.add(idx as usize), (i64::from(len) - end - 1) as usize); }
            (*b).array.len -= count;
        }
    }
});
kernel!(blob_to_list, reovim_f_blob2list, (host: *const ValueHost, args: *mut Value, tv: *mut Value) -> (), {
    // SAFETY: allocates the return list before validation, matching C's error-result behavior.
    unsafe {
        let l = list_alloc_ret(host, tv, -3);
        if (host.check_arg)(args, 0, BLOB) == 0 { return; }
        let b = (*args).data.blob;
        for i in 0..blob_len(b) as usize { list_append_number(host, l, i64::from(*(*b).array.data.add(i))); }
    }
});
kernel!(list_to_blob, reovim_f_list2blob, (host: *const ValueHost, args: *mut Value, tv: *mut Value) -> (), {
    // SAFETY: each input value is checked before appending; failures clear the allocated byte buffer.
    unsafe {
        let b = blob_alloc_ret(host, tv);
        if (host.check_arg)(args, 0, LIST) == 0 { return; }
        let l = (*args).data.list; if l.is_null() { return; }
        let mut item = (*l).first;
        while !item.is_null() {
            let mut error = false; let n = value_number(host, ptr::addr_of!((*item).value), &mut error);
            if error || !(0..=255).contains(&n) {
                if !error { (host.invalid_blob)(n as i32); }
                garray::clear(host.array, ptr::addr_of_mut!((*b).array)); return;
            }
            garray::reovim_ga_append(host.array, ptr::addr_of_mut!((*b).array), n as u8);
            item = (*item).next;
        }
    }
});

#[repr(C)]
#[derive(Clone, Copy)]
pub union CallbackPayload {
    pub pointer: *mut c_void,
    pub lua_ref: i32,
}
#[repr(C)]
#[derive(Clone, Copy)]
pub struct Callback {
    pub data: CallbackPayload,
    pub kind: i32,
}
kernel!(dict_get_callback, reovim_tv_dict_get_callback, (host: *const ValueHost, d: *mut Dict, key: *const u8, len: isize, result: *mut Callback) -> bool, {
    // SAFETY: temporary copied value is cleared after callback conversion, including failure.
    unsafe {
        (*result).kind = 0;
        let di = dict_find(host, d, key, len); if di.is_null() { return true; }
        if !matches!((*di).value.kind, FUNC | PARTIAL | STRING) {
            (host.message)(c"E6000: Argument is not a function or function name".as_ptr().cast()); return false;
        }
        let mut value = core::mem::MaybeUninit::<Value>::uninit();
        value_copy(host, ptr::addr_of!((*di).value), value.as_mut_ptr());
        host.set_selfdict(value.as_mut_ptr(), d);
        let ok = host.get_callback(value.as_mut_ptr(), result.cast());
        clear_value(host, value.as_mut_ptr()); ok
    }
});
kernel!(dict_to_env, reovim_tv_dict_to_env, (host: *const ValueHost, d: *mut Dict) -> *mut *mut u8, {
    // SAFETY: each key=value gets an independent terminated C allocation; final slot is NULL.
    unsafe {
        let count = dict_len(d);
        let env = (host.malloc)((count + 1) * size_of::<*mut u8>()).cast::<*mut u8>();
        let mut i = 0;
        each_dict(host, d, |_, di| {
            let s = (host.string)(ptr::addr_of!((*di).value), ptr::null_mut(), false);
            assert!(!s.is_null());
            let key = dict_key(di); let klen = garray::string_len(key); let vlen = garray::string_len(s);
            let out = (host.malloc)(klen + vlen + 2).cast::<u8>();
            ptr::copy_nonoverlapping(key, out, klen); *out.add(klen) = b'=';
            ptr::copy_nonoverlapping(s, out.add(klen + 1), vlen); *out.add(klen + vlen + 1) = 0;
            *env.add(i) = out; i += 1; true
        });
        *env.add(count) = ptr::null_mut(); env
    }
});
kernel!(dict_extend, reovim_tv_dict_extend, (host: *const ValueHost, d1: *mut Dict, d2: *mut Dict, action: *const u8) -> (), {
    // SAFETY: move locks source resizing; watcher callbacks receive owned old-value snapshots.
    unsafe {
        let watched = (*d1).watchers.next != ptr::addr_of_mut!((*d1).watchers);
        let errmsg = (host.translate_text)(c"extend() argument".as_ptr().cast());
        let errmsg_len = garray::string_len(errmsg);
        if *action == b'm' { crate::hashtab::reovim_hash_lock(ptr::addr_of_mut!((*d2).table)); }
        each_dict(host, d2, |slot, di2| {
            let key = dict_key(di2); let di1 = dict_find(host, d1, key, -1);
            if (*d1).scope != 0 && !host.valid_name(key) { return false; }
            if di1.is_null() {
                if *action == b'm' {
                    if dict_add(host, d1, di2) == 1 {
                        (host.hash_remove)(ptr::addr_of_mut!((*d2).table), slot);
                        (host.notify)(d1, key, ptr::addr_of_mut!((*di2).value), ptr::null_mut());
                    }
                } else {
                    let new_di = dict_item_copy(host, di2);
                    if dict_add(host, d1, new_di) == 0 { dict_item_free(host, new_di); }
                    else if watched { (host.notify)(d1, dict_key(new_di), ptr::addr_of_mut!((*new_di).value), ptr::null_mut()); }
                }
            } else if *action == b'e' {
                (host.string_error)(c"E737: Key already exists: %s".as_ptr().cast(), key); return false;
            } else if *action == b'f' && di2 != di1 {
                if (host.lock)((*di1).value.lock, errmsg, errmsg_len)
                    || (host.readonly)((*di1).flags, errmsg, errmsg_len) { return false; }
                if host.wrong_func(d1, ptr::addr_of_mut!((*di2).value), key) != 0 { return false; }
                let mut old = core::mem::MaybeUninit::<Value>::uninit();
                if watched { value_copy(host, ptr::addr_of!((*di1).value), old.as_mut_ptr()); }
                clear_value(host, ptr::addr_of_mut!((*di1).value));
                value_copy(host, ptr::addr_of!((*di2).value), ptr::addr_of_mut!((*di1).value));
                if watched {
                    (host.notify)(d1, dict_key(di1), ptr::addr_of_mut!((*di1).value), old.as_mut_ptr());
                    clear_value(host, old.as_mut_ptr());
                }
            }
            true
        });
        if *action == b'm' { (host.hash_unlock)(ptr::addr_of_mut!((*d2).table)); }
    }
});
#[inline]
unsafe fn dict_copy_mode<const DEEP: bool>(
    host: &ValueHost,
    conv: *const c_void,
    orig: *mut Dict,
    copy_id: i32,
) -> *mut Dict {
    // SAFETY: copy identity is published before deep recursion; partial-copy and interrupt semantics match C.
    unsafe {
        if orig.is_null() {
            return ptr::null_mut();
        }
        let copy = dict_alloc(host);
        if copy_id != 0 {
            (*orig).copy_id = copy_id;
            (*orig).copy_dict = copy;
        }
        each_dict(host, orig, |_, di| {
            if *host.got_int {
                return false;
            }
            let key = dict_key(di);
            let mut len = garray::string_len(key);
            let new_di = if conv.is_null() || *conv.cast::<i32>() == 0 {
                dict_item_alloc(host, key, len)
            } else {
                let converted = (host.convert)(conv, key, &mut len);
                if converted.is_null() {
                    dict_item_alloc(host, key, len)
                } else {
                    let item = dict_item_alloc(host, converted, len);
                    (host.free)(converted.cast());
                    item
                }
            };
            if DEEP {
                if host.deep_copy(
                    conv,
                    ptr::addr_of_mut!((*di).value),
                    ptr::addr_of_mut!((*new_di).value),
                    DEEP,
                    copy_id,
                ) == 0
                {
                    (host.free)(new_di.cast());
                    return false;
                }
            } else {
                clone_new(
                    host,
                    ptr::addr_of!((*di).value),
                    &mut *ptr::addr_of_mut!((*new_di).value)
                        .cast::<core::mem::MaybeUninit<Value>>(),
                );
            }
            if dict_add(host, copy, new_di) == 0 {
                dict_item_free(host, new_di);
                return false;
            }
            true
        });
        (*copy).refs += 1;
        if *host.got_int {
            dict_unref(host, copy);
            ptr::null_mut()
        } else {
            copy
        }
    }
}
kernel!(dict_copy, reovim_tv_dict_copy, (host: *const ValueHost, conv: *const c_void, orig: *mut Dict, deep: bool, copy_id: i32) -> *mut Dict, {
    // SAFETY: select the copy mode once; allocation, recursion and cleanup retain the Native order.
    unsafe {
        if deep { dict_copy_mode::<true>(host, conv, orig, copy_id) }
        else { dict_copy_mode::<false>(host, conv, orig, copy_id) }
    }
});
kernel!(list_equal, reovim_tv_list_equal, (host: *const ValueHost, l1: *mut List, l2: *mut List, ic: bool) -> bool, {
    // SAFETY: equal lengths and non-empty checks precede node traversal; recursive values use the shared limit.
    unsafe {
        if l1 == l2 { return true; }
        if list_len(l1) != list_len(l2) { return false; }
        if list_len(l1) == 0 { return true; }
        if l1.is_null() || l2.is_null() { return false; }
        let mut a = first(l1); let mut b = first(l2);
        while !a.is_null() && !b.is_null() {
            if !value_equal(host, ptr::addr_of_mut!((*a).value), ptr::addr_of_mut!((*b).value), ic) { return false; }
            a = (*a).next; b = (*b).next;
        }
        assert!(a.is_null() && b.is_null()); true
    }
});
kernel!(dict_equal, reovim_tv_dict_equal, (host: *const ValueHost, d1: *mut Dict, d2: *mut Dict, ic: bool) -> bool, {
    // SAFETY: empty/null equivalence is decided before iteration; comparisons do not resize dictionaries.
    unsafe {
        if d1 == d2 { return true; }
        if dict_len(d1) != dict_len(d2) { return false; }
        if dict_len(d1) == 0 { return true; }
        if d1.is_null() || d2.is_null() { return false; }
        let mut equal = true;
        each_dict(host, d1, |_, di1| {
            let di2 = dict_find(host, d2, dict_key(di1), -1);
            if di2.is_null() || !value_equal(host, ptr::addr_of_mut!((*di1).value), ptr::addr_of_mut!((*di2).value), ic) {
                equal = false; return false;
            }
            true
        }); equal
    }
});
kernel!(value_equal, reovim_tv_equal, (host: *const ValueHost, tv1: *mut Value, tv2: *mut Value, ic: bool) -> bool, {
    // SAFETY: host-owned recursion counters retain the original limit across C/R reentry and cyclic values.
    unsafe {
        let kind1 = (*tv1).kind; let kind2 = (*tv2).kind;
        if !(matches!(kind1, FUNC | PARTIAL) && matches!(kind2, FUNC | PARTIAL)) && kind1 != kind2 { return false; }
        if *host.equal_count == 0 { *host.equal_limit = 1000; }
        if *host.equal_count >= *host.equal_limit { *host.equal_limit -= 1; return true; }
        match kind1 {
            LIST | DICT => {
                *host.equal_count += 1;
                let result = if kind1 == LIST { list_equal(host, (*tv1).data.list, (*tv2).data.list, ic) }
                else { dict_equal(host, (*tv1).data.dict, (*tv2).data.dict, ic) };
                *host.equal_count -= 1; result
            }
            PARTIAL | FUNC => {
                if (kind1 == PARTIAL && (*tv1).data.pointer.is_null()) || (kind2 == PARTIAL && (*tv2).data.pointer.is_null()) { return false; }
                *host.equal_count += 1;
                let result = host.func_equal(tv1, tv2, ic);
                *host.equal_count -= 1; result
            }
            BLOB => blob_equal(host, (*tv1).data.blob, (*tv2).data.blob),
            NUMBER => (*tv1).data.number == (*tv2).data.number,
            FLOAT => (*tv1).data.float == (*tv2).data.float,
            STRING => {
                let s1 = if (*tv1).data.string.is_null() { host.empty } else { (*tv1).data.string };
                let s2 = if (*tv2).data.string.is_null() { host.empty } else { (*tv2).data.string };
                (host.compare_string)(ic, s1, s2) == 0
            }
            BOOL | SPECIAL => (*tv1).data.small == (*tv2).data.small,
            UNKNOWN => false,
            _ => false,
        }
    }
});
kernel!(value_free, reovim_tv_free, (host: *const ValueHost, tv: *mut Value) -> (), {
    // SAFETY: container references are released before the separately allocated value itself.
    unsafe {
        if tv.is_null() { return; }
        match (*tv).kind {
            PARTIAL => { (host.partial_unref)((*tv).data.pointer); }
            FUNC => { (host.func_unref)((*tv).data.string); (host.free)((*tv).data.string.cast()); }
            STRING => { (host.free)((*tv).data.string.cast()); }
            BLOB => blob_unref(host, (*tv).data.blob),
            LIST => list_unref(host, (*tv).data.list),
            DICT => dict_unref(host, (*tv).data.dict),
            BOOL | SPECIAL | NUMBER | FLOAT | UNKNOWN => {}
            _ => {}
        }
        (host.free)(tv.cast());
    }
});
kernel!(value_locked, reovim_tv_islocked, (host: *const ValueHost, tv: *const Value) -> bool, {
    let _ = host;
    // SAFETY: only list/dict containers participate in this predicate, preserving C's blob exception.
    unsafe {
        (*tv).lock == 1 || match (*tv).kind {
            LIST => { let l = (*tv).data.list; !l.is_null() && (*l).lock == 1 }
            DICT => { let d = (*tv).data.dict; !d.is_null() && (*d).lock == 1 }
            _ => false,
        }
    }
});
kernel!(value_bool, reovim_tv2bool, (host: *const ValueHost, tv: *const Value) -> bool, {
    let _ = host;
    // SAFETY: active union member follows the tag; NULL and empty containers remain false.
    unsafe {
        match (*tv).kind {
            NUMBER => (*tv).data.number != 0,
            FLOAT => (*tv).data.float != 0.0,
            PARTIAL => !(*tv).data.pointer.is_null(),
            FUNC | STRING => !(*tv).data.string.is_null() && *(*tv).data.string != 0,
            LIST => !(*tv).data.list.is_null() && (*(*tv).data.list).len > 0,
            DICT => !(*tv).data.dict.is_null() && (*(*tv).data.dict).table.used > 0,
            BOOL => (*tv).data.small == 1,
            SPECIAL => (*tv).data.small != 0,
            BLOB => !(*tv).data.blob.is_null() && (*(*tv).data.blob).array.len > 0,
            UNKNOWN => false,
            _ => false,
        }
    }
});

/// # Safety
/// When capacity suffices, out is writable for the returned number of usize entries.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_value_layout(out: *mut usize, capacity: usize) -> usize {
    const LAYOUT: &[usize] = &[
        size_of::<GArray>(),
        core::mem::align_of::<GArray>(),
        offset_of!(GArray, len),
        offset_of!(GArray, maxlen),
        offset_of!(GArray, itemsize),
        offset_of!(GArray, growsize),
        offset_of!(GArray, data),
        size_of::<ArrayHost>(),
        core::mem::align_of::<ArrayHost>(),
        offset_of!(ArrayHost, alloc),
        offset_of!(ArrayHost, realloc),
        offset_of!(ArrayHost, free),
        offset_of!(ArrayHost, sort),
        offset_of!(ArrayHost, compare),
        offset_of!(ArrayHost, warn),
        size_of::<Value>(),
        core::mem::align_of::<Value>(),
        offset_of!(Value, kind),
        offset_of!(Value, lock),
        offset_of!(Value, data),
        size_of::<Payload>(),
        core::mem::align_of::<Payload>(),
        offset_of!(Payload, number),
        offset_of!(Payload, float),
        offset_of!(Payload, small),
        offset_of!(Payload, string),
        offset_of!(Payload, list),
        offset_of!(Payload, dict),
        offset_of!(Payload, blob),
        offset_of!(Payload, pointer),
        size_of::<ListItem>(),
        core::mem::align_of::<ListItem>(),
        offset_of!(ListItem, next),
        offset_of!(ListItem, prev),
        offset_of!(ListItem, value),
        size_of::<Watch>(),
        core::mem::align_of::<Watch>(),
        offset_of!(Watch, item),
        offset_of!(Watch, next),
        size_of::<List>(),
        core::mem::align_of::<List>(),
        offset_of!(List, first),
        offset_of!(List, last),
        offset_of!(List, watch),
        offset_of!(List, idx_item),
        offset_of!(List, copy_list),
        offset_of!(List, used_next),
        offset_of!(List, used_prev),
        offset_of!(List, refs),
        offset_of!(List, len),
        offset_of!(List, idx),
        offset_of!(List, copy_id),
        offset_of!(List, lock),
        offset_of!(List, lua_ref),
        size_of::<StaticList10>(),
        core::mem::align_of::<StaticList10>(),
        offset_of!(StaticList10, list),
        offset_of!(StaticList10, items),
        size_of::<Queue>(),
        core::mem::align_of::<Queue>(),
        offset_of!(Queue, next),
        offset_of!(Queue, prev),
        size_of::<Dict>(),
        core::mem::align_of::<Dict>(),
        offset_of!(Dict, lock),
        offset_of!(Dict, scope),
        offset_of!(Dict, refs),
        offset_of!(Dict, copy_id),
        offset_of!(Dict, table),
        offset_of!(Dict, copy_dict),
        offset_of!(Dict, used_next),
        offset_of!(Dict, used_prev),
        offset_of!(Dict, watchers),
        offset_of!(Dict, lua_ref),
        size_of::<DictItem>(),
        core::mem::align_of::<DictItem>(),
        offset_of!(DictItem, value),
        offset_of!(DictItem, flags),
        offset_of!(DictItem, key),
        size_of::<Blob>(),
        core::mem::align_of::<Blob>(),
        offset_of!(Blob, array),
        offset_of!(Blob, refs),
        offset_of!(Blob, lock),
        size_of::<Callback>(),
        core::mem::align_of::<Callback>(),
        offset_of!(Callback, data),
        offset_of!(Callback, kind),
        size_of::<ValueHost>(),
        core::mem::align_of::<ValueHost>(),
        offset_of!(ValueHost, array),
        offset_of!(ValueHost, malloc),
        offset_of!(ValueHost, calloc),
        offset_of!(ValueHost, free),
        offset_of!(ValueHost, clear),
        offset_of!(ValueHost, func_ref),
        offset_of!(ValueHost, func_unref),
        offset_of!(ValueHost, partial_unref),
        offset_of!(ValueHost, clear_lua),
        offset_of!(ValueHost, message),
        offset_of!(ValueHost, number_error),
        offset_of!(ValueHost, string_error),
        offset_of!(ValueHost, string),
        offset_of!(ValueHost, format_float),
        offset_of!(ValueHost, num_errors),
        offset_of!(ValueHost, str_errors),
        offset_of!(ValueHost, bool_names),
        offset_of!(ValueHost, special_names),
        offset_of!(ValueHost, intern_error),
        offset_of!(ValueHost, list_index_error),
        offset_of!(ValueHost, blob_index_error),
        offset_of!(ValueHost, compare_string),
        offset_of!(ValueHost, lock),
        offset_of!(ValueHost, mod_op),
        offset_of!(ValueHost, breakcheck),
        offset_of!(ValueHost, hash_add),
        offset_of!(ValueHost, hash_remove),
        offset_of!(ValueHost, hash_unlock),
        offset_of!(ValueHost, hash_clear),
        offset_of!(ValueHost, notify),
        offset_of!(ValueHost, readonly),
        offset_of!(ValueHost, translate_text),
        offset_of!(ValueHost, convert),
        offset_of!(ValueHost, check_arg),
        offset_of!(ValueHost, invalid_blob),
        offset_of!(ValueHost, empty),
        offset_of!(ValueHost, gc_list),
        offset_of!(ValueHost, gc_dict),
        offset_of!(ValueHost, in_free),
        offset_of!(ValueHost, got_int),
        offset_of!(ValueHost, removed),
        offset_of!(ValueHost, equal_count),
        offset_of!(ValueHost, equal_limit),
        offset_of!(ValueHost, watcher_offset),
        offset_of!(ValueHost, no_free_count),
        offset_of!(ValueHost, lua_noref),
        offset_of!(ValueHost, cstring),
        offset_of!(ValueHost, translate),
        UNKNOWN as usize,
        NUMBER as usize,
        STRING as usize,
        FUNC as usize,
        LIST as usize,
        DICT as usize,
        FLOAT as usize,
        BOOL as usize,
        SPECIAL as usize,
        PARTIAL as usize,
        BLOB as usize,
    ];
    if capacity >= LAYOUT.len() {
        // SAFETY: the caller reserves at least LAYOUT.len() disjoint entries.
        unsafe { ptr::copy_nonoverlapping(LAYOUT.as_ptr(), out, LAYOUT.len()) };
    }
    LAYOUT.len()
}

pub mod expression;

pub mod mbyte;

pub mod buffer;

pub mod marks;

pub mod indent;

pub mod indent_options;

pub mod textformat;

pub mod normal_events;
pub mod normal_mode;

pub mod operators;

pub mod cindent;

pub mod textobject;
pub mod textobject_retired;

pub mod window;

pub mod decode;

pub mod context;

pub mod control;

pub mod fs;

pub mod deprecated;

pub mod builtin;

pub mod testing;

pub mod headers;

pub(crate) mod typval_retired;

pub(crate) unsafe fn tv_copy(from: *const Value, to: *mut Value) {
    unsafe { reovim_tv_copy(crate::host_tables::value(), from, to) }
}

pub(crate) unsafe fn tv_dict_add_nr(d: *mut Dict, key: *const u8, len: usize, number: i64) -> i32 {
    unsafe { reovim_tv_dict_add_nr(crate::host_tables::value(), d, key, len, number) }
}

pub(crate) unsafe fn tv_dict_find(d: *const Dict, key: *const u8, len: isize) -> *mut DictItem {
    unsafe { reovim_tv_dict_find(crate::host_tables::value(), d, key, len) }
}

pub(crate) unsafe fn tv_dict_set_keys_readonly(d: *mut Dict) {
    unsafe { reovim_tv_dict_set_keys_readonly(crate::host_tables::value(), d) }
}

pub(crate) unsafe fn tv_list_alloc(len: isize) -> *mut List {
    unsafe { reovim_tv_list_alloc(crate::host_tables::value(), len) }
}

pub(crate) unsafe fn tv_list_append_allocated_string(l: *mut List, string: *mut u8) {
    unsafe { reovim_tv_list_append_allocated_string(crate::host_tables::value(), l, string) }
}

pub(crate) unsafe fn tv_list_append_list(l: *mut List, inner: *mut List) {
    unsafe { reovim_tv_list_append_list(crate::host_tables::value(), l, inner) }
}

pub(crate) unsafe fn tv_list_append_string(l: *mut List, s: *const u8, len: isize) {
    unsafe { reovim_tv_list_append_string(crate::host_tables::value(), l, s, len) }
}
