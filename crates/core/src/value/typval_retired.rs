//! Retired `eval/typval.c` (REOVIM_RUST_CORE): its C entry points, exported
//! globals, `reovim_value_host`, `reovim_value_control_host`, and static callbacks
//! now live here.
#![allow(non_upper_case_globals, non_snake_case)]
use super::control::{SortCallback, SortInfo};
use super::*;
use crate::value::abi_types::EvalFuncData as Data;
use reovim_base::SyncCell;

use crate::ffi::libc_ext::qsort;

use crate::foundations::hashtab_retired::HASH_REMOVED as hash_removed;
use crate::foundations::hashtab_retired::entry_hash_add as hash_add;
use crate::upcalls::api_free_luaref;
use crate::value::abi_types::encode_bool_var_names;
use crate::value::abi_types::encode_special_var_names;

#[repr(transparent)]
pub struct SyncPtr(*const u8);
unsafe impl Sync for SyncPtr {}

pub const LUA_NOREF: i32 = -2;
const NUMBUFLEN: usize = 65;

pub static tv_in_free_unref_items: SyncCell<bool> = SyncCell::new(false);

pub static reovim_dictionary_number_buffer: SyncCell<[u8; NUMBUFLEN]> =
    SyncCell::new([0; NUMBUFLEN]);

static reovim_value_equal_count: SyncCell<i32> = SyncCell::new(0);
static tv_equal_recurse_limit: SyncCell<i32> = SyncCell::new(0);
static reovim_value_lock_depth: SyncCell<i32> = SyncCell::new(0);
static sortinfo: SyncCell<*mut SortInfo> = SyncCell::new(ptr::null_mut());
static reovim_value_unchecked_buffer: SyncCell<[u8; NUMBUFLEN]> = SyncCell::new([0; NUMBUFLEN]);
static reovim_value_checked_buffer: SyncCell<[u8; NUMBUFLEN]> = SyncCell::new([0; NUMBUFLEN]);

static NUM_ERRORS: [SyncPtr; 11] = [
    SyncPtr(c"E685: using an invalid value as a Number".as_ptr().cast()),
    SyncPtr(ptr::null()),
    SyncPtr(ptr::null()),
    SyncPtr(c"E703: Using a Funcref as a Number".as_ptr().cast()),
    SyncPtr(c"E745: Using a List as a Number".as_ptr().cast()),
    SyncPtr(c"E728: Using a Dictionary as a Number".as_ptr().cast()),
    SyncPtr(c"E805: Using a Float as a Number".as_ptr().cast()),
    SyncPtr(ptr::null()),
    SyncPtr(ptr::null()),
    SyncPtr(c"E703: Using a Funcref as a Number".as_ptr().cast()),
    SyncPtr(c"E974: Using a Blob as a Number".as_ptr().cast()),
];

static STR_ERRORS: [SyncPtr; 11] = [
    SyncPtr(c"E908: Using an invalid value as a String".as_ptr().cast()),
    SyncPtr(ptr::null()),
    SyncPtr(ptr::null()),
    SyncPtr(c"E729: Using a Funcref as a String".as_ptr().cast()),
    SyncPtr(c"E730: Using a List as a String".as_ptr().cast()),
    SyncPtr(c"E731: Using a Dictionary as a String".as_ptr().cast()),
    SyncPtr(ptr::null()),
    SyncPtr(ptr::null()),
    SyncPtr(ptr::null()),
    SyncPtr(c"E729: Using a Funcref as a String".as_ptr().cast()),
    SyncPtr(c"E976: Using a Blob as a String".as_ptr().cast()),
];

#[repr(C)]
struct ReovimSortCall {
    context: *const c_void,
    compare: SortCallback,
}

static reovim_sort_call: SyncCell<*mut ReovimSortCall> = SyncCell::new(ptr::null_mut());

unsafe extern "C" fn reovim_sort_compare_bridge(a: *const c_void, b: *const c_void) -> i32 {
    // SAFETY: `reovim_sort_call` is set to a live stack frame by `reovim_sort_array` for the duration of `qsort`.
    unsafe {
        let call = &**reovim_sort_call.get();
        (call.compare)(call.context, a, b)
    }
}

unsafe extern "C" fn reovim_sort_array(
    array: *mut c_void,
    count: usize,
    width: usize,
    context: *const c_void,
    compare: SortCallback,
) {
    // SAFETY: Caller guarantees `array` holds `count` elements of `width` bytes; `reovim_sort_call` is restored on exit.
    unsafe {
        let mut call = ReovimSortCall { context, compare };
        let saved = *reovim_sort_call.get();
        *reovim_sort_call.get() = &raw mut call;
        qsort(array, count, width, reovim_sort_compare_bridge);
        *reovim_sort_call.get() = saved;
    }
}

pub unsafe extern "C" fn reovim_value_func_ref(s: *const u8) {
    // SAFETY: Caller guarantees `s` is a valid NUL-terminated function name string.
    unsafe { crate::upcalls_l4_eval::reovim_upcall_l4e_e_func_ref(s.cast_mut()) }
}

pub unsafe extern "C" fn reovim_value_func_unref(s: *const u8) {
    // SAFETY: Caller guarantees `s` is a valid NUL-terminated function name string.
    unsafe { crate::upcalls_l4_eval::reovim_upcall_l4e_e_func_unref(s.cast_mut()) }
}

pub unsafe extern "C" fn reovim_value_partial_unref(p: *mut c_void) {
    // SAFETY: Caller guarantees `p` is a valid `Partial` pointer or null.
    unsafe { crate::upcalls_l4_eval::reovim_upcall_l4e_e_partial_unref(p.cast()) }
}

pub unsafe extern "C" fn reovim_value_clear_lua(ref_ptr: *mut i32) {
    // SAFETY: Caller guarantees `ref_ptr` is a valid aligned pointer to a Lua ref slot.
    unsafe {
        if *ref_ptr != LUA_NOREF {
            api_free_luaref(*ref_ptr);
            *ref_ptr = LUA_NOREF;
        }
    }
}

pub unsafe extern "C" fn reovim_value_message(s: *const u8) {
    // SAFETY: Caller guarantees `s` is a valid NUL-terminated error message string.
    unsafe {
        crate::message::emsg(s);
    }
}

pub unsafe extern "C" fn reovim_value_number_error(fmt: *const u8, n: i64) {
    // SAFETY: Caller guarantees `fmt` is a valid NUL-terminated printf format string expecting one signed integer.
    unsafe {
        crate::message::semsg_fmt(fmt, &[crate::message::FormatArg::Signed(n)]);
    }
}

pub unsafe extern "C" fn reovim_value_string_error(fmt: *const u8, s: *const u8) {
    // SAFETY: Caller guarantees `fmt` and `s` are valid NUL-terminated strings.
    unsafe {
        crate::message::semsg_fmt(fmt, &[crate::message::FormatArg::Str(s)]);
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum StringGetterMode {
    Unchecked,
    Checked,
    BufUnchecked,
    BufChecked,
}

#[inline]
fn select_string_getter_mode(has_buf: bool, check: bool) -> StringGetterMode {
    match (has_buf, check) {
        (false, false) => StringGetterMode::Unchecked,
        (false, true) => StringGetterMode::Checked,
        (true, false) => StringGetterMode::BufUnchecked,
        (true, true) => StringGetterMode::BufChecked,
    }
}

pub unsafe extern "C" fn reovim_value_string(
    tv: *const Value,
    buf: *mut u8,
    check: bool,
) -> *const u8 {
    // SAFETY: Caller guarantees `tv` is valid and `buf`, if non-null, has at least `NUMBUFLEN` writable bytes.
    unsafe {
        match select_string_getter_mode(!buf.is_null(), check) {
            StringGetterMode::Unchecked => entry_tv_get_string(tv),
            StringGetterMode::Checked => entry_tv_get_string_chk(tv),
            StringGetterMode::BufUnchecked => entry_tv_get_string_buf(tv, buf),
            StringGetterMode::BufChecked => entry_tv_get_string_buf_chk(tv, buf),
        }
    }
}

pub unsafe extern "C" fn reovim_value_format_float(buf: *mut u8, n: f64) {
    // SAFETY: Caller guarantees `buf` has at least `NUMBUFLEN` writable bytes.
    unsafe {
        crate::message::format_to_buf(
            buf,
            NUMBUFLEN,
            c"%g".as_ptr().cast(),
            &[crate::message::FormatArg::Float(n)],
        );
    }
}

use crate::value::mbyte::retired::mb_strcmp_ic as reovim_value_compare_string;

pub use crate::upcalls_l4_eval::reovim_upcall_l4e_e_value_check_lock as reovim_value_lock;

pub unsafe extern "C" fn reovim_value_readonly(flags: u8, name: *const u8, len: usize) -> bool {
    // SAFETY: Caller guarantees `name` is valid for `len` bytes or null when `len == 0`.
    unsafe { crate::upcalls_l4_eval::reovim_upcall_l4e_v_check_ro(i32::from(flags), name, len) }
}

pub unsafe extern "C" fn reovim_value_translate(s: *const u8) -> *const u8 {
    s
}

unsafe extern "C" fn reovim_value_convert(
    conv: *const c_void,
    s: *const u8,
    len: *mut usize,
) -> *mut u8 {
    // SAFETY: Caller guarantees `conv`, `s`, and `len` uphold `string_convert`'s contract.
    unsafe { crate::value::mbyte::retired::string_convert(conv.cast(), s.cast_mut(), len) }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum ValueArgCheckKind {
    Dict,
    Blob,
    List,
}

#[inline]
fn select_arg_check_kind(kind: i32) -> ValueArgCheckKind {
    if kind == DICT {
        ValueArgCheckKind::Dict
    } else if kind == BLOB {
        ValueArgCheckKind::Blob
    } else {
        ValueArgCheckKind::List
    }
}

pub(crate) unsafe extern "C" fn reovim_value_check_arg(
    args: *mut Value,
    idx: i32,
    kind: i32,
) -> i32 {
    // SAFETY: Caller guarantees `args` points to a valid Vimscript argument array at `idx`.
    unsafe {
        match select_arg_check_kind(kind) {
            ValueArgCheckKind::Dict => {
                crate::upcalls_l4_eval::reovim_upcall_l4e_e_tv_check_dict(args, idx)
            }
            ValueArgCheckKind::Blob => {
                crate::upcalls_l4_eval::reovim_upcall_l4e_e_tv_check_blob(args, idx)
            }
            ValueArgCheckKind::List => {
                crate::upcalls_l4_eval::reovim_upcall_l4e_e_tv_check_list(args, idx)
            }
        }
    }
}

unsafe extern "C" fn reovim_value_invalid_blob(n: i32) {
    // SAFETY: Static NUL-terminated format string with one signed integer argument.
    unsafe {
        crate::message::semsg_fmt(
            c"E1239: Invalid value for blob: 0x%llX".as_ptr().cast(),
            &[crate::message::FormatArg::Signed(i64::from(n))],
        );
    }
}

pub unsafe extern "C" fn reovim_value_hash_add(table: *mut HashTable, key: *const u8) -> i32 {
    // SAFETY: Caller guarantees `table` is a valid `HashTable` and `key` is a valid hash key entry.
    unsafe { hash_add(table, key.cast_mut()) }
}

pub mod host_fns {
    use super::*;
    #[inline(always)]
    pub fn num_errors() -> *const *const u8 {
        (&raw const NUM_ERRORS).cast()
    }
    #[inline(always)]
    pub fn str_errors() -> *const *const u8 {
        (&raw const STR_ERRORS).cast()
    }
    #[inline(always)]
    pub fn intern_error() -> *const u8 {
        c"E685: Internal error: %s".as_ptr().cast()
    }
    #[inline(always)]
    pub fn list_index_error() -> *const u8 {
        c"E684: List index out of range: %lld".as_ptr().cast()
    }
    #[inline(always)]
    pub fn empty() -> *const u8 {
        c"".as_ptr().cast()
    }
    #[inline(always)]
    pub fn gc_list() -> *mut *mut List {
        GC_FIRST_LIST.get()
    }
    #[inline(always)]
    pub fn gc_dict() -> *mut *mut Dict {
        GC_FIRST_DICT.get()
    }
    #[inline(always)]
    pub fn in_free() -> *const bool {
        tv_in_free_unref_items.get().cast_const()
    }
    #[inline(always)]
    pub fn got_int() -> *const bool {
        crate::startup::globals_retired::got_int
            .get()
            .cast_const()
            .cast()
    }
    #[inline(always)]
    pub fn removed() -> *const u8 {
        &raw const hash_removed
    }
    #[inline(always)]
    pub(crate) fn blob_index_error() -> *const u8 {
        c"E979: Blob index out of range: %lld".as_ptr().cast()
    }
    #[inline(always)]
    pub(crate) fn bool_names() -> *const *const u8 {
        (&raw const encode_bool_var_names).cast()
    }
    #[inline(always)]
    pub(crate) fn compare_string() -> unsafe extern "C" fn(bool, *const u8, *const u8) -> i32 {
        reovim_value_compare_string
    }
    #[inline(always)]
    pub(crate) fn convert() -> unsafe extern "C" fn(*const c_void, *const u8, *mut usize) -> *mut u8
    {
        reovim_value_convert
    }
    #[inline(always)]
    pub(crate) fn equal_count() -> *mut i32 {
        reovim_value_equal_count.get()
    }
    #[inline(always)]
    pub(crate) fn equal_limit() -> *mut i32 {
        tv_equal_recurse_limit.get()
    }
    #[inline(always)]
    pub(crate) fn invalid_blob() -> unsafe extern "C" fn(i32) {
        reovim_value_invalid_blob
    }
    #[inline(always)]
    pub(crate) fn no_free_count() -> i32 {
        1073741823
    }
    #[inline(always)]
    pub(crate) fn special_names() -> *const *const u8 {
        (&raw const encode_special_var_names).cast()
    }
    #[inline(always)]
    pub(crate) fn watcher_offset() -> usize {
        32
    }
}

pub(crate) mod ctrl_hf {
    use super::*;
    #[inline(always)]
    pub(crate) fn depth() -> *mut i32 {
        reovim_value_lock_depth.get()
    }
    #[inline(always)]
    pub(crate) fn max_depth() -> i32 {
        100
    }
    #[inline(always)]
    pub(crate) fn nested_error() -> *const u8 {
        c"E743: Variable nested too deep for (un)lock"
            .as_ptr()
            .cast()
    }
    #[inline(always)]
    pub(crate) fn invalid_argument() -> *const u8 {
        c"E474: Invalid argument".as_ptr().cast()
    }
    #[inline(always)]
    pub(crate) fn sort_info() -> *mut *mut SortInfo {
        sortinfo.get()
    }
    #[inline(always)]
    pub(crate) fn compare_fail() -> i32 {
        999
    }
    #[inline(always)]
    pub(crate) fn sort_array()
    -> unsafe extern "C" fn(*mut c_void, usize, usize, *const c_void, SortCallback) {
        reovim_sort_array
    }
    #[inline(always)]
    pub(crate) fn list_error() -> *const u8 {
        c"E686: Argument of %s must be a List".as_ptr().cast()
    }
    #[inline(always)]
    pub(crate) fn empty_string() -> *const u8 {
        c"".as_ptr().cast()
    }
    #[inline(always)]
    pub(crate) fn unchecked_buffer() -> *mut u8 {
        reovim_value_unchecked_buffer.get().cast()
    }
    #[inline(always)]
    pub(crate) fn checked_buffer() -> *mut u8 {
        reovim_value_checked_buffer.get().cast()
    }
}

macro_rules! val_entry {
    ($c:literal, $name:ident, $target:ident, ($($arg:ident: $ty:ty),*) -> $ret:ty) => {
        /// # Safety
        /// Retains the C entry point of the retired `eval/typval.c`; same contract as the C function.
        #[allow(clippy::too_many_arguments)]
        #[unsafe(export_name = $c)]
        pub unsafe extern "C" fn $name($($arg: $ty),*) -> $ret {
            // SAFETY: Caller upholds the C entry-point contract of `$c`.
            unsafe { super::$target($($arg),*) }
        }
    };
}

macro_rules! ctrl_entry {
    ($c:literal, $name:ident, $target:path, ($($arg:ident: $ty:ty),*) -> $ret:ty) => {
        /// # Safety
        /// Retains the C entry point of the retired `eval/typval.c`; same contract as the C function.
        #[allow(clippy::too_many_arguments)]
        #[unsafe(export_name = $c)]
        pub unsafe extern "C" fn $name($($arg: $ty),*) -> $ret {
            // SAFETY: Caller upholds the C entry-point contract of `$c`.
            unsafe { $target($($arg),*) }
        }
    };
}

val_entry!("tv_list_item_remove", entry_tv_list_item_remove, reovim_tv_list_item_remove, (l: *mut List, item: *mut ListItem) -> *mut ListItem);
val_entry!("tv_list_watch_add", entry_tv_list_watch_add, reovim_tv_list_watch_add, (l: *mut List, w: *mut Watch) -> ());
val_entry!("tv_list_watch_remove", entry_tv_list_watch_remove, reovim_tv_list_watch_remove, (l: *mut List, target: *mut Watch) -> ());
val_entry!("tv_list_alloc", entry_tv_list_alloc, reovim_tv_list_alloc, (len: isize) -> *mut List);
val_entry!("tv_list_init_static10", entry_tv_list_init_static10, reovim_tv_list_init_static10, (s: *mut StaticList10) -> ());
val_entry!("tv_list_init_static", entry_tv_list_init_static, reovim_tv_list_init_static, (l: *mut List) -> ());
val_entry!("tv_list_free_contents", entry_tv_list_free_contents, reovim_tv_list_free_contents, (l: *mut List) -> ());
val_entry!("tv_list_free_list", entry_tv_list_free_list, reovim_tv_list_free_list, (l: *mut List) -> ());
val_entry!("tv_list_free", entry_tv_list_free, reovim_tv_list_free, (l: *mut List) -> ());
val_entry!("tv_list_unref", entry_tv_list_unref, reovim_tv_list_unref, (l: *mut List) -> ());
val_entry!("tv_list_drop_items", entry_tv_list_drop_items, reovim_tv_list_drop_items, (l: *mut List, start: *mut ListItem, end: *mut ListItem) -> ());
val_entry!("tv_list_remove_items", entry_tv_list_remove_items, reovim_tv_list_remove_items, (l: *mut List, start: *mut ListItem, end: *mut ListItem) -> ());
val_entry!("tv_list_move_items", entry_tv_list_move_items, reovim_tv_list_move_items, (l: *mut List, start: *mut ListItem, end: *mut ListItem, target: *mut List, count: i32) -> ());
val_entry!("tv_list_insert", entry_tv_list_insert, reovim_tv_list_insert, (l: *mut List, ni: *mut ListItem, item: *mut ListItem) -> ());
val_entry!("tv_list_insert_tv", entry_tv_list_insert_tv, reovim_tv_list_insert_tv, (l: *mut List, value: *const Value, before: *mut ListItem) -> ());
val_entry!("tv_list_append", entry_tv_list_append, reovim_tv_list_append, (l: *mut List, item: *mut ListItem) -> ());
val_entry!("tv_list_append_tv", entry_tv_list_append_tv, reovim_tv_list_append_tv, (l: *mut List, value: *const Value) -> ());
val_entry!("tv_list_append_owned_tv", entry_tv_list_append_owned_tv, reovim_tv_list_append_owned_tv, (l: *mut List, value: Value) -> *mut Value);
val_entry!("tv_list_append_list", entry_tv_list_append_list, reovim_tv_list_append_list, (l: *mut List, inner: *mut List) -> ());
val_entry!("tv_list_append_dict", entry_tv_list_append_dict, reovim_tv_list_append_dict, (l: *mut List, dict: *mut Dict) -> ());
val_entry!("tv_list_append_string", entry_tv_list_append_string, reovim_tv_list_append_string, (l: *mut List, s: *const u8, len: isize) -> ());
val_entry!("tv_list_append_allocated_string", entry_tv_list_append_allocated_string, reovim_tv_list_append_allocated_string, (l: *mut List, string: *mut u8) -> ());
val_entry!("tv_list_append_number", entry_tv_list_append_number, reovim_tv_list_append_number, (l: *mut List, number: i64) -> ());
val_entry!("tv_list_copy", entry_tv_list_copy, reovim_tv_list_copy, (conv: *const c_void, orig: *mut List, deep: bool, copy_id: i32) -> *mut List);
val_entry!("tv_list_check_range_index_one", entry_tv_list_check_range_index_one, reovim_tv_list_check_range_index_one, (l: *mut List, n1: *mut i32, quiet: bool) -> *mut ListItem);
val_entry!("tv_list_check_range_index_two", entry_tv_list_check_range_index_two, reovim_tv_list_check_range_index_two, (l: *mut List, n1: *mut i32, li1: *const ListItem, n2: *mut i32, quiet: bool) -> i32);
val_entry!("tv_list_assign_range", entry_tv_list_assign_range, reovim_tv_list_assign_range, (dest: *mut List, src: *mut List, idx1_arg: i32, idx2: i32, empty_idx2: bool, op: *const u8, varname: *const u8) -> i32);
val_entry!("tv_list_flatten", entry_tv_list_flatten, reovim_tv_list_flatten, (l: *mut List, first_item: *mut ListItem, maxitems: i64, maxdepth: i64) -> ());
val_entry!("tv_list_extend", entry_tv_list_extend, reovim_tv_list_extend, (dest: *mut List, source: *const List, before: *mut ListItem) -> ());
val_entry!("tv_list_concat", entry_tv_list_concat, reovim_tv_list_concat, (l1: *mut List, l2: *mut List, tv: *mut Value) -> i32);
val_entry!("tv_list_slice_or_index", entry_tv_list_slice_or_index, reovim_tv_list_slice_or_index, (list: *mut List, range: bool, n1_arg: i64, n2_arg: i64, exclusive: bool, tv: *mut Value, verbose: bool) -> i32);
/// # Safety
/// Retains the C entry point of the retired `eval/typval.c`; same contract as the C function.
pub unsafe extern "C" fn f_sort(argvars: *mut Value, rettv: *mut Value, _fptr: Data) {
    // SAFETY: Caller upholds the `EvalFunc` ABI for `argvars` and `rettv`.
    unsafe { super::control::reovim_value_sort(argvars, rettv) }
}
/// # Safety
/// Retains the C entry point of the retired `eval/typval.c`; same contract as the C function.
pub unsafe extern "C" fn f_uniq(argvars: *mut Value, rettv: *mut Value, _fptr: Data) {
    // SAFETY: Caller upholds the `EvalFunc` ABI for `argvars` and `rettv`.
    unsafe { super::control::reovim_value_uniq(argvars, rettv) }
}
val_entry!("tv_list_equal", entry_tv_list_equal, reovim_tv_list_equal, (l1: *mut List, l2: *mut List, ic: bool) -> bool);
val_entry!("tv_list_reverse", entry_tv_list_reverse, reovim_tv_list_reverse, (l: *mut List) -> ());
val_entry!("tv_list_find", entry_tv_list_find, reovim_tv_list_find, (l: *mut List, n: i32) -> *mut ListItem);
val_entry!("tv_list_find_nr", entry_tv_list_find_nr, reovim_tv_list_find_nr, (l: *mut List, n: i32, error: *mut bool) -> i64);
val_entry!("tv_list_find_str", entry_tv_list_find_str, reovim_tv_list_find_str, (l: *mut List, n: i32) -> *const u8);
val_entry!("tv_list_idx_of_item", entry_tv_list_idx_of_item, reovim_tv_list_idx_of_item, (l: *const List, target: *const ListItem) -> i32);
val_entry!("tv_dict_item_alloc_len", entry_tv_dict_item_alloc_len, reovim_tv_dict_item_alloc_len, (key: *const u8, len: usize) -> *mut DictItem);
ctrl_entry!("tv_dict_item_alloc", entry_tv_dict_item_alloc, super::control::reovim_value_dict_item_alloc, (key:*const u8) -> *mut DictItem);
val_entry!("tv_dict_item_free", entry_tv_dict_item_free, reovim_tv_dict_item_free, (di: *mut DictItem) -> ());
val_entry!("tv_dict_item_copy", entry_tv_dict_item_copy, reovim_tv_dict_item_copy, (di: *const DictItem) -> *mut DictItem);
val_entry!("tv_dict_item_remove", entry_tv_dict_item_remove, reovim_tv_dict_item_remove, (d: *mut Dict, item: *mut DictItem) -> ());
val_entry!("tv_dict_alloc", entry_tv_dict_alloc, reovim_tv_dict_alloc, () -> *mut Dict);
val_entry!("tv_dict_free_contents", entry_tv_dict_free_contents, reovim_tv_dict_free_contents, (d: *mut Dict) -> ());
val_entry!("tv_dict_free_dict", entry_tv_dict_free_dict, reovim_tv_dict_free_dict, (d: *mut Dict) -> ());
val_entry!("tv_dict_free", entry_tv_dict_free, reovim_tv_dict_free, (d: *mut Dict) -> ());
val_entry!("tv_dict_unref", entry_tv_dict_unref, reovim_tv_dict_unref, (d: *mut Dict) -> ());
val_entry!("tv_dict_find", entry_tv_dict_find, reovim_tv_dict_find, (d: *const Dict, key: *const u8, len: isize) -> *mut DictItem);
ctrl_entry!("tv_dict_has_key", entry_tv_dict_has_key, super::control::reovim_value_dict_has_key, (dict:*const Dict, key:*const u8) -> bool);
val_entry!("tv_dict_get_tv", entry_tv_dict_get_tv, reovim_tv_dict_get_tv, (d: *mut Dict, key: *const u8, tv: *mut Value) -> i32);
ctrl_entry!("tv_dict_get_number", entry_tv_dict_get_number, super::control::reovim_value_dict_number, (dict:*const Dict, key:*const u8) -> i64);
val_entry!("tv_dict_get_number_def", entry_tv_dict_get_number_def, reovim_tv_dict_get_number_def, (d: *const Dict, key: *const u8, default: i32) -> i64);
val_entry!("tv_dict_get_bool", entry_tv_dict_get_bool, reovim_tv_dict_get_bool, (d: *const Dict, key: *const u8, default: i32) -> i64);
val_entry!("tv_dict_to_env", entry_tv_dict_to_env, reovim_tv_dict_to_env, (d: *mut Dict) -> *mut *mut u8);
/// # Safety
/// Retains the C entry point of the retired `eval/typval.c`; same contract as the C function.
pub unsafe extern "C" fn entry_tv_dict_get_string(
    d: *const Dict,
    key: *const u8,
    save: bool,
) -> *mut u8 {
    // SAFETY: Caller guarantees `d` and `key` are valid; `reovim_dictionary_number_buffer` has `NUMBUFLEN` bytes.
    unsafe {
        super::reovim_tv_dict_get_string(d, key, save, reovim_dictionary_number_buffer.get().cast())
    }
}
val_entry!("tv_dict_get_string_buf", entry_tv_dict_get_string_buf, reovim_tv_dict_get_string_buf, (d: *const Dict, key: *const u8, buf: *mut u8) -> *const u8);
val_entry!("tv_dict_get_string_buf_chk", entry_tv_dict_get_string_buf_chk, reovim_tv_dict_get_string_buf_chk, (d: *const Dict, key: *const u8, len: isize, buf: *mut u8, default: *const u8) -> *const u8);
val_entry!("tv_dict_get_callback", entry_tv_dict_get_callback, reovim_tv_dict_get_callback, (d: *mut Dict, key: *const u8, len: isize, result: *mut Callback) -> bool);
ctrl_entry!("tv_dict_wrong_func_name", entry_tv_dict_wrong_func_name, super::control::reovim_value_dict_wrong_name, (dict:*mut Dict, value:*mut Value, name:*const u8) -> i32);
val_entry!("tv_dict_add", entry_tv_dict_add, reovim_tv_dict_add, (d: *mut Dict, item: *mut DictItem) -> i32);
val_entry!("tv_dict_add_list", entry_tv_dict_add_list, reovim_tv_dict_add_list, (d: *mut Dict, key: *const u8, len: usize, list: *mut List) -> i32);
val_entry!("tv_dict_add_tv", entry_tv_dict_add_tv, reovim_tv_dict_add_tv, (d: *mut Dict, key: *const u8, len: usize, tv: *const Value) -> i32);
val_entry!("tv_dict_add_dict", entry_tv_dict_add_dict, reovim_tv_dict_add_dict, (d: *mut Dict, key: *const u8, len: usize, dict: *mut Dict) -> i32);
val_entry!("tv_dict_add_nr", entry_tv_dict_add_nr, reovim_tv_dict_add_nr, (d: *mut Dict, key: *const u8, len: usize, number: i64) -> i32);
val_entry!("tv_dict_add_float", entry_tv_dict_add_float, reovim_tv_dict_add_float, (d: *mut Dict, key: *const u8, len: usize, float: f64) -> i32);
val_entry!("tv_dict_add_bool", entry_tv_dict_add_bool, reovim_tv_dict_add_bool, (d: *mut Dict, key: *const u8, len: usize, small: i32) -> i32);
ctrl_entry!("tv_dict_add_str", entry_tv_dict_add_str, super::control::reovim_value_dict_add_str, (dict:*mut Dict, key:*const u8, length:usize, text:*const u8) -> i32);
val_entry!("tv_dict_add_str_len", entry_tv_dict_add_str_len, reovim_tv_dict_add_str_len, (d: *mut Dict, key: *const u8, key_len: usize, s: *const u8, len: i32) -> i32);
val_entry!("tv_dict_add_allocated_str", entry_tv_dict_add_allocated_str, reovim_tv_dict_add_allocated_str, (d: *mut Dict, key: *const u8, len: usize, string: *mut u8) -> i32);
/// # Safety
/// Retains the C entry point of the retired `eval/typval.c`; same contract as the C function.
pub unsafe extern "C" fn entry_tv_dict_add_func(
    d: *mut Dict,
    key: *const u8,
    key_len: usize,
    fp: *const c_void,
) -> i32 {
    // SAFETY: Caller guarantees `d`, `key`, and `fp` (`ufunc_T`) are valid with `uf_name_len` at +232 and `uf_name` at +240.
    unsafe {
        let name = fp.cast::<u8>().add(240);
        let name_len = *fp.cast::<u8>().add(232).cast::<usize>();
        super::reovim_tv_dict_add_func(d, key, key_len, name, name_len)
    }
}
val_entry!("tv_dict_clear", entry_tv_dict_clear, reovim_tv_dict_clear, (d: *mut Dict) -> ());
val_entry!("tv_dict_extend", entry_tv_dict_extend, reovim_tv_dict_extend, (d1: *mut Dict, d2: *mut Dict, action: *const u8) -> ());
val_entry!("tv_dict_equal", entry_tv_dict_equal, reovim_tv_dict_equal, (d1: *mut Dict, d2: *mut Dict, ic: bool) -> bool);
val_entry!("tv_dict_copy", entry_tv_dict_copy, reovim_tv_dict_copy, (conv: *const c_void, orig: *mut Dict, deep: bool, copy_id: i32) -> *mut Dict);
val_entry!("tv_dict_set_keys_readonly", entry_tv_dict_set_keys_readonly, reovim_tv_dict_set_keys_readonly, (d: *mut Dict) -> ());
val_entry!("tv_blob_alloc", entry_tv_blob_alloc, reovim_tv_blob_alloc, () -> *mut Blob);
val_entry!("tv_blob_free", entry_tv_blob_free, reovim_tv_blob_free, (b: *mut Blob) -> ());
val_entry!("tv_blob_unref", entry_tv_blob_unref, reovim_tv_blob_unref, (b: *mut Blob) -> ());
val_entry!("tv_blob_equal", entry_tv_blob_equal, reovim_tv_blob_equal, (b1: *const Blob, b2: *const Blob) -> bool);
val_entry!("tv_blob_slice_or_index", entry_tv_blob_slice_or_index, reovim_tv_blob_slice_or_index, (blob: *const Blob, range: bool, n1: i64, n2: i64, exclusive: bool, tv: *mut Value) -> i32);
val_entry!("tv_blob_check_index", entry_tv_blob_check_index, reovim_tv_blob_check_index, (len: i32, n1: i64, quiet: bool) -> i32);
val_entry!("tv_blob_check_range", entry_tv_blob_check_range, reovim_tv_blob_check_range, (len: i32, n1: i64, n2: i64, quiet: bool) -> i32);
val_entry!("tv_blob_set_range", entry_tv_blob_set_range, reovim_tv_blob_set_range, (dest: *mut Blob, n1: i64, n2: i64, src: *const Value) -> i32);
val_entry!("tv_blob_set_append", entry_tv_blob_set_append, reovim_tv_blob_set_append, (b: *mut Blob, idx: i32, byte: u8) -> ());
val_entry!("tv_blob_remove", entry_tv_blob_remove, reovim_tv_blob_remove, (args: *mut Value, tv: *mut Value, arg_error: *const u8) -> ());
/// # Safety
/// Retains the C entry point of the retired `eval/typval.c`; same contract as the C function.
pub unsafe extern "C" fn f_blob2list(argvars: *mut Value, rettv: *mut Value, _fptr: Data) {
    // SAFETY: Caller upholds the `EvalFunc` ABI for `argvars` and `rettv`.
    unsafe { super::reovim_f_blob2list(argvars, rettv) }
}
/// # Safety
/// Retains the C entry point of the retired `eval/typval.c`; same contract as the C function.
pub unsafe extern "C" fn f_list2blob(argvars: *mut Value, rettv: *mut Value, _fptr: Data) {
    // SAFETY: Caller upholds the `EvalFunc` ABI for `argvars` and `rettv`.
    unsafe { super::reovim_f_list2blob(argvars, rettv) }
}
val_entry!("tv_list_alloc_ret", entry_tv_list_alloc_ret, reovim_tv_list_alloc_ret, (tv: *mut Value, len: isize) -> *mut List);
val_entry!("tv_dict_alloc_lock", entry_tv_dict_alloc_lock, reovim_tv_dict_alloc_lock, (lock: i32) -> *mut Dict);
val_entry!("tv_dict_alloc_ret", entry_tv_dict_alloc_ret, reovim_tv_dict_alloc_ret, (tv: *mut Value) -> ());
/// # Safety
/// Retains the C entry point of the retired `eval/typval.c`; same contract as the C function.
pub unsafe extern "C" fn f_keys(argvars: *mut Value, rettv: *mut Value, _fptr: Data) {
    // SAFETY: Caller upholds the `EvalFunc` ABI for `argvars` and `rettv`.
    unsafe { super::control::reovim_value_keys(argvars, rettv) }
}
/// # Safety
/// Retains the C entry point of the retired `eval/typval.c`; same contract as the C function.
pub unsafe extern "C" fn f_values(argvars: *mut Value, rettv: *mut Value, _fptr: Data) {
    // SAFETY: Caller upholds the `EvalFunc` ABI for `argvars` and `rettv`.
    unsafe { super::control::reovim_value_values(argvars, rettv) }
}
val_entry!("tv_blob_alloc_ret", entry_tv_blob_alloc_ret, reovim_tv_blob_alloc_ret, (tv: *mut Value) -> *mut Blob);
val_entry!("tv_blob_copy", entry_tv_blob_copy, reovim_tv_blob_copy, (from: *const Blob, tv: *mut Value) -> ());
/// # Safety
/// Retains the C entry point of the retired `eval/typval.c`; same contract as the C function.
pub unsafe extern "C" fn entry_tv_clear(value: *mut Value) {
    // SAFETY: Caller guarantees `value` is a valid `Value` pointer or null.
    unsafe {
        super::control::clear::reovim_value_clear_full(value);
    }
}
val_entry!("tv_free", entry_tv_free, reovim_tv_free, (tv: *mut Value) -> ());
val_entry!("tv_copy", entry_tv_copy, reovim_tv_copy, (from: *const Value, to: *mut Value) -> ());
ctrl_entry!("tv_item_lock", entry_tv_item_lock, super::control::reovim_value_item_lock, (value: *mut Value, deep: i32, lock: bool, check_refs: bool) -> ());
val_entry!("tv_islocked", entry_tv_islocked, reovim_tv_islocked, (tv: *const Value) -> bool);
val_entry!("tv_equal", entry_tv_equal, reovim_tv_equal, (tv1: *mut Value, tv2: *mut Value, ic: bool) -> bool);
ctrl_entry!("tv_get_number", entry_tv_get_number, super::control::reovim_value_number, (value:*const Value) -> i64);
val_entry!("tv_get_number_chk", entry_tv_get_number_chk, reovim_tv_get_number_chk, (tv: *const Value, error: *mut bool) -> i64);
ctrl_entry!("tv_get_bool", entry_tv_get_bool, super::control::reovim_value_bool, (value:*const Value) -> i64);
ctrl_entry!("tv_get_bool_chk", entry_tv_get_bool_chk, super::control::reovim_value_bool_checked, (value:*const Value, error:*mut bool) -> i64);
val_entry!("tv_get_float", entry_tv_get_float, reovim_tv_get_float, (tv: *const Value) -> f64);
ctrl_entry!("tv_check_for_opt_string_arg", entry_tv_check_for_opt_string_arg, super::control::reovim_value_check_optional_string, (args:*const Value, index:i32) -> i32);
ctrl_entry!("tv_check_for_opt_number_arg", entry_tv_check_for_opt_number_arg, super::control::reovim_value_check_optional_number, (args:*const Value, index:i32) -> i32);
ctrl_entry!("tv_check_for_opt_dict_arg", entry_tv_check_for_opt_dict_arg, super::control::reovim_value_check_optional_dict, (args:*const Value, index:i32) -> i32);
ctrl_entry!("tv_check_for_buffer_arg", entry_tv_check_for_buffer_arg, super::control::reovim_value_check_buffer, (args:*const Value, index:i32) -> i32);
ctrl_entry!("tv_check_for_lnum_arg", entry_tv_check_for_lnum_arg, super::control::reovim_value_check_lnum, (args:*const Value, index:i32) -> i32);
ctrl_entry!("tv_check_for_opt_string_or_list_arg", entry_tv_check_for_opt_string_or_list_arg, super::control::reovim_value_check_optional_string_list, (args:*const Value, index:i32) -> i32);
val_entry!("tv_get_string_buf_chk", entry_tv_get_string_buf_chk, reovim_tv_get_string_buf_chk, (tv: *const Value, buf: *mut u8) -> *const u8);
ctrl_entry!("tv_get_string_chk", entry_tv_get_string_chk, super::control::reovim_value_string_checked, (value:*const Value) -> *const u8);
ctrl_entry!("tv_get_string", entry_tv_get_string, super::control::reovim_value_get_string, (value:*const Value) -> *const u8);
ctrl_entry!("tv_get_string_buf", entry_tv_get_string_buf, super::control::reovim_value_string_buffer, (value:*const Value, buffer:*mut u8) -> *const u8);
val_entry!("tv2bool", entry_tv2bool, reovim_tv2bool, (tv: *const Value) -> bool);

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn select_string_getter_mode_covers_all_combinations() {
        assert_eq!(
            select_string_getter_mode(false, false),
            StringGetterMode::Unchecked
        );
        assert_eq!(
            select_string_getter_mode(false, true),
            StringGetterMode::Checked
        );
        assert_eq!(
            select_string_getter_mode(true, false),
            StringGetterMode::BufUnchecked
        );
        assert_eq!(
            select_string_getter_mode(true, true),
            StringGetterMode::BufChecked
        );
    }

    #[test]
    fn select_arg_check_kind_routes_dict_blob_and_list_default() {
        assert_eq!(select_arg_check_kind(DICT), ValueArgCheckKind::Dict);
        assert_eq!(select_arg_check_kind(BLOB), ValueArgCheckKind::Blob);
        assert_eq!(select_arg_check_kind(LIST), ValueArgCheckKind::List);
        assert_eq!(select_arg_check_kind(-1), ValueArgCheckKind::List);
    }

    #[test]
    fn error_tables_preserve_null_and_message_slot_layout() {
        assert_eq!(NUM_ERRORS.len(), 11);
        assert_eq!(STR_ERRORS.len(), 11);
        assert!(!NUM_ERRORS[0].0.is_null());
        assert!(NUM_ERRORS[1].0.is_null());
        assert!(NUM_ERRORS[2].0.is_null());
        assert!(!NUM_ERRORS[10].0.is_null());
        assert!(!STR_ERRORS[0].0.is_null());
        assert!(STR_ERRORS[6].0.is_null());
        assert!(!STR_ERRORS[10].0.is_null());
    }
}
