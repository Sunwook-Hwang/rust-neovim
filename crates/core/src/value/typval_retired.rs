//! Retired `eval/typval.c` (REOVIM_RUST_CORE): its C entry points, exported
//! globals, `reovim_value_host`, `reovim_value_control_host`, and static callbacks
//! now live here.
#![allow(non_upper_case_globals, non_snake_case)]
use super::control::{ControlHost, SortCallback, SortInfo};
use super::*;

#[allow(clashing_extern_declarations)]
unsafe extern "C" {
    static reovim_array_host: ArrayHost;
    static reovim_expression_host: expression::ExpressionHost;
    static encode_bool_var_names: [*const u8; 2];
    static encode_special_var_names: [*const u8; 1];
    static hash_removed: u8;

    fn api_free_luaref(ref_id: i32);
    fn eexe_mod_op(tv1: *mut Value, tv2: *const Value, op: *const u8) -> i32;
    fn hash_add(ht: *mut HashTable, key: *mut u8) -> i32;
    fn hash_remove(ht: *mut HashTable, hi: *mut HashItem);
    fn hash_unlock(ht: *mut HashTable);
    fn hash_clear(ht: *mut HashTable);
    fn qsort(
        base: *mut c_void,
        nel: usize,
        width: usize,
        compar: unsafe extern "C" fn(*const c_void, *const c_void) -> i32,
    );
}

#[repr(transparent)]
pub struct SyncPtr(*const u8);
unsafe impl Sync for SyncPtr {}

const LUA_NOREF: i32 = -2;
const NUMBUFLEN: usize = 65;

#[unsafe(no_mangle)]
pub static mut tv_in_free_unref_items: bool = false;

#[unsafe(no_mangle)]
pub static tv_empty_string: SyncPtr = SyncPtr(c"".as_ptr().cast());

#[unsafe(no_mangle)]
pub static mut reovim_dictionary_number_buffer: [u8; NUMBUFLEN] = [0; NUMBUFLEN];

static mut reovim_value_equal_count: i32 = 0;
static mut tv_equal_recurse_limit: i32 = 0;
static mut reovim_value_lock_depth: i32 = 0;
static mut sortinfo: *mut SortInfo = ptr::null_mut();
static mut reovim_value_unchecked_buffer: [u8; NUMBUFLEN] = [0; NUMBUFLEN];
static mut reovim_value_checked_buffer: [u8; NUMBUFLEN] = [0; NUMBUFLEN];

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

static mut reovim_sort_call: *mut ReovimSortCall = ptr::null_mut();

unsafe extern "C" fn reovim_sort_compare_bridge(a: *const c_void, b: *const c_void) -> i32 {
    unsafe {
        let call = &*reovim_sort_call;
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
    unsafe {
        let mut call = ReovimSortCall { context, compare };
        let saved = reovim_sort_call;
        reovim_sort_call = &raw mut call;
        qsort(array, count, width, reovim_sort_compare_bridge);
        reovim_sort_call = saved;
    }
}

unsafe extern "C" fn reovim_value_func_ref(s: *const u8) {
    unsafe { expression::evaluator::userfunc::retired::entry_func_ref(s.cast_mut()) }
}

unsafe extern "C" fn reovim_value_func_unref(s: *const u8) {
    unsafe { expression::evaluator::userfunc::retired::entry_func_unref(s.cast_mut()) }
}

unsafe extern "C" fn reovim_value_xmalloc(size: usize) -> *mut c_void {
    unsafe { crate::allocation::xmalloc(size) }
}

unsafe extern "C" fn reovim_value_xcalloc(count: usize, size: usize) -> *mut c_void {
    unsafe { crate::allocation::xcalloc(count, size) }
}

unsafe extern "C" fn reovim_value_xfree(ptr: *mut c_void) {
    unsafe { crate::allocation::xfree(ptr) }
}

unsafe extern "C" fn reovim_value_partial_unref(p: *mut c_void) {
    unsafe {
        expression::evaluator::reovim_partial_unref(
            &raw const expression::evaluator::vars::retired::reovim_evaluator_host,
            p.cast(),
        )
    }
}

unsafe extern "C" fn reovim_value_clear_lua(ref_ptr: *mut i32) {
    unsafe {
        if *ref_ptr != LUA_NOREF {
            api_free_luaref(*ref_ptr);
            *ref_ptr = LUA_NOREF;
        }
    }
}

unsafe extern "C" fn reovim_value_message(s: *const u8) {
    unsafe {
        crate::message::emsg(s);
    }
}

unsafe extern "C" fn reovim_value_number_error(fmt: *const u8, n: i64) {
    unsafe {
        crate::message::semsg_fmt(fmt, &[crate::message::FormatArg::Signed(n)]);
    }
}

unsafe extern "C" fn reovim_value_string_error(fmt: *const u8, s: *const u8) {
    unsafe {
        crate::message::semsg_fmt(fmt, &[crate::message::FormatArg::Str(s)]);
    }
}

unsafe extern "C" fn reovim_value_string(tv: *const Value, buf: *mut u8, check: bool) -> *const u8 {
    unsafe {
        if buf.is_null() {
            if check {
                entry_tv_get_string_chk(tv)
            } else {
                entry_tv_get_string(tv)
            }
        } else if check {
            entry_tv_get_string_buf_chk(tv, buf)
        } else {
            entry_tv_get_string_buf(tv, buf)
        }
    }
}

unsafe extern "C" fn reovim_value_format_float(buf: *mut u8, n: f64) {
    unsafe {
        crate::message::format_to_buf(
            buf,
            NUMBUFLEN,
            c"%g".as_ptr().cast(),
            &[crate::message::FormatArg::Float(n)],
        );
    }
}

unsafe extern "C" fn reovim_value_compare_string(ic: bool, a: *const u8, b: *const u8) -> i32 {
    unsafe { crate::value::mbyte::retired::mb_strcmp_ic(ic, a, b) }
}

unsafe extern "C" fn reovim_value_lock(lock: i32, name: *const u8, len: usize) -> bool {
    unsafe { entry_value_check_lock(lock, name, len) }
}

unsafe extern "C" fn reovim_value_readonly(flags: u8, name: *const u8, len: usize) -> bool {
    unsafe { expression::evaluator::vars::retired::entry_var_check_ro(i32::from(flags), name, len) }
}

unsafe extern "C" fn reovim_value_translate(s: *const u8) -> *const u8 {
    s
}

unsafe extern "C" fn reovim_value_convert(
    conv: *const c_void,
    s: *const u8,
    len: *mut usize,
) -> *mut u8 {
    unsafe { crate::value::mbyte::retired::string_convert(conv.cast(), s.cast_mut(), len) }
}

unsafe extern "C" fn reovim_value_check_arg(args: *mut Value, idx: i32, kind: i32) -> i32 {
    unsafe {
        if kind == DICT {
            entry_tv_check_for_dict_arg(args, idx)
        } else if kind == BLOB {
            entry_tv_check_for_blob_arg(args, idx)
        } else {
            entry_tv_check_for_list_arg(args, idx)
        }
    }
}

unsafe extern "C" fn reovim_value_invalid_blob(n: i32) {
    unsafe {
        crate::message::semsg_fmt(
            c"E1239: Invalid value for blob: 0x%llX".as_ptr().cast(),
            &[crate::message::FormatArg::Signed(i64::from(n))],
        );
    }
}

unsafe extern "C" fn reovim_value_hash_add(table: *mut HashTable, key: *const u8) -> i32 {
    unsafe { hash_add(table, key.cast_mut()) }
}

unsafe impl Sync for ValueHost {}
unsafe impl Sync for ControlHost {}

#[unsafe(no_mangle)]
pub static reovim_value_host: ValueHost = ValueHost {
    array: &raw const reovim_array_host,
    malloc: reovim_value_xmalloc,
    calloc: reovim_value_xcalloc,
    free: reovim_value_xfree,
    clear: entry_tv_clear,
    func_ref: reovim_value_func_ref,
    func_unref: reovim_value_func_unref,
    partial_unref: reovim_value_partial_unref,
    clear_lua: reovim_value_clear_lua,
    message: reovim_value_message,
    number_error: reovim_value_number_error,
    string_error: reovim_value_string_error,
    string: reovim_value_string,
    format_float: reovim_value_format_float,
    num_errors: (&raw const NUM_ERRORS).cast(),
    str_errors: (&raw const STR_ERRORS).cast(),
    intern_error: c"E685: Internal error: %s".as_ptr().cast(),
    list_index_error: c"E684: List index out of range: %lld".as_ptr().cast(),
    lock: reovim_value_lock,
    mod_op: eexe_mod_op,
    breakcheck: crate::input::os::retired::fast_breakcheck,
    hash_add: reovim_value_hash_add,
    hash_remove,
    hash_unlock,
    hash_clear,
    notify: entry_tv_dict_watcher_notify,
    readonly: reovim_value_readonly,
    translate_text: reovim_value_translate,
    check_arg: reovim_value_check_arg,
    empty: c"".as_ptr().cast(),
    gc_list: &raw mut GC_FIRST_LIST,
    gc_dict: &raw mut GC_FIRST_DICT,
    in_free: &raw const tv_in_free_unref_items,
    got_int: (&raw const crate::startup::globals_retired::got_int).cast(),
    removed: &raw const hash_removed,
    lua_noref: LUA_NOREF,
    cstring: (-2isize) as usize,
    translate: (-1isize) as usize,
};

impl ValueHost {
    #[inline(always)]
    pub(crate) fn blob_index_error(&self) -> *const u8 {
        c"E979: Blob index out of range: %lld".as_ptr().cast()
    }
    #[inline(always)]
    pub(crate) fn bool_names(&self) -> *const *const u8 {
        (&raw const encode_bool_var_names).cast()
    }
    #[inline(always)]
    pub(crate) fn compare_string(&self) -> unsafe extern "C" fn(bool, *const u8, *const u8) -> i32 {
        reovim_value_compare_string
    }
    #[inline(always)]
    pub(crate) fn convert(
        &self,
    ) -> unsafe extern "C" fn(*const c_void, *const u8, *mut usize) -> *mut u8 {
        reovim_value_convert
    }
    #[inline(always)]
    pub(crate) fn equal_count(&self) -> *mut i32 {
        &raw mut reovim_value_equal_count
    }
    #[inline(always)]
    pub(crate) fn equal_limit(&self) -> *mut i32 {
        &raw mut tv_equal_recurse_limit
    }
    #[inline(always)]
    pub(crate) fn invalid_blob(&self) -> unsafe extern "C" fn(i32) {
        reovim_value_invalid_blob
    }
    #[inline(always)]
    pub(crate) fn no_free_count(&self) -> i32 {
        1073741823
    }
    #[inline(always)]
    pub(crate) fn special_names(&self) -> *const *const u8 {
        (&raw const encode_special_var_names).cast()
    }
    #[inline(always)]
    pub(crate) fn watcher_offset(&self) -> usize {
        32
    }
}

#[unsafe(no_mangle)]
pub static reovim_value_control_host: ControlHost = ControlHost(0);

impl ControlHost {
    #[inline(always)]
    pub(crate) fn values(&self) -> *const ValueHost {
        &raw const reovim_value_host
    }
    #[inline(always)]
    pub(crate) fn depth(&self) -> *mut i32 {
        &raw mut reovim_value_lock_depth
    }
    #[inline(always)]
    pub(crate) fn max_depth(&self) -> i32 {
        100
    }
    #[inline(always)]
    pub(crate) fn nested_error(&self) -> *const u8 {
        c"E743: Variable nested too deep for (un)lock"
            .as_ptr()
            .cast()
    }
    #[inline(always)]
    pub(crate) fn invalid_argument(&self) -> *const u8 {
        c"E474: Invalid argument".as_ptr().cast()
    }
    #[inline(always)]
    pub(crate) fn evaluator(&self) -> *const expression::evaluator::EvaluatorHost {
        &raw const expression::evaluator::vars::retired::reovim_evaluator_host
    }
    #[inline(always)]
    pub(crate) fn user(&self) -> *const expression::evaluator::userfunc::UserFunctionHost {
        &raw const expression::evaluator::userfunc::retired::reovim_user_function_host
    }
    #[inline(always)]
    pub(crate) fn sort_info(&self) -> *mut *mut SortInfo {
        &raw mut sortinfo
    }
    #[inline(always)]
    pub(crate) fn compare_fail(&self) -> i32 {
        999
    }
    #[inline(always)]
    pub(crate) fn sort_array(
        &self,
    ) -> unsafe extern "C" fn(*mut c_void, usize, usize, *const c_void, SortCallback) {
        reovim_sort_array
    }
    #[inline(always)]
    pub(crate) fn list_error(&self) -> *const u8 {
        c"E686: Argument of %s must be a List".as_ptr().cast()
    }
    #[inline(always)]
    pub(crate) fn empty_string(&self) -> *const u8 {
        c"".as_ptr().cast()
    }
    #[inline(always)]
    pub(crate) fn unchecked_buffer(&self) -> *mut u8 {
        (&raw mut reovim_value_unchecked_buffer).cast()
    }
    #[inline(always)]
    pub(crate) fn checked_buffer(&self) -> *mut u8 {
        (&raw mut reovim_value_checked_buffer).cast()
    }
}

macro_rules! val_entry {
    ($c:literal, $name:ident, $target:ident, ($($arg:ident: $ty:ty),*) -> $ret:ty) => {
        /// # Safety
        /// Retains the C entry point of the retired `eval/typval.c`; same contract as the C function.
        #[allow(clippy::too_many_arguments)]
        #[unsafe(export_name = $c)]
        pub unsafe extern "C" fn $name($($arg: $ty),*) -> $ret {
            unsafe { super::$target(&raw const reovim_value_host $(, $arg)*) }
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
            unsafe { $target(&raw const reovim_value_control_host $(, $arg)*) }
        }
    };
}

macro_rules! expr_entry {
    ($c:literal, $name:ident, $target:ident, ($($arg:ident: $ty:ty),*) -> $ret:ty) => {
        /// # Safety
        /// Retains the C entry point of the retired `eval/typval.c`; same contract as the C function.
        #[allow(clippy::too_many_arguments)]
        #[unsafe(export_name = $c)]
        pub unsafe extern "C" fn $name($($arg: $ty),*) -> $ret {
            unsafe { super::expression::$target(&raw const reovim_expression_host $(, $arg)*) }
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
expr_entry!("tv_list_join", entry_tv_list_join, reovim_tv_list_join, (gap: *mut GArray, l: *mut List, sep: *const u8) -> i32);
/// # Safety
/// Retains the C entry point of the retired `eval/typval.c`; same contract as the C function.
#[unsafe(export_name = "f_join")]
pub unsafe extern "C" fn entry_f_join(
    argvars: *mut Value,
    rettv: *mut Value,
    _fptr: *const c_void,
) {
    unsafe { super::expression::reovim_f_join(&raw const reovim_expression_host, argvars, rettv) }
}
/// # Safety
/// Retains the C entry point of the retired `eval/typval.c`; same contract as the C function.
#[unsafe(export_name = "f_list2str")]
pub unsafe extern "C" fn entry_f_list2str(
    argvars: *mut Value,
    rettv: *mut Value,
    _fptr: *const c_void,
) {
    unsafe {
        super::expression::reovim_f_list2str(&raw const reovim_expression_host, argvars, rettv)
    }
}
expr_entry!("tv_list_remove", entry_tv_list_remove, reovim_tv_list_remove, (args: *mut Value, ret: *mut Value, message: *const u8) -> ());
/// # Safety
/// Retains the C entry point of the retired `eval/typval.c`; same contract as the C function.
#[unsafe(export_name = "f_sort")]
pub unsafe extern "C" fn entry_f_sort(
    argvars: *mut Value,
    rettv: *mut Value,
    _fptr: *const c_void,
) {
    unsafe {
        super::control::reovim_value_sort(&raw const reovim_value_control_host, argvars, rettv)
    }
}
/// # Safety
/// Retains the C entry point of the retired `eval/typval.c`; same contract as the C function.
#[unsafe(export_name = "f_uniq")]
pub unsafe extern "C" fn entry_f_uniq(
    argvars: *mut Value,
    rettv: *mut Value,
    _fptr: *const c_void,
) {
    unsafe {
        super::control::reovim_value_uniq(&raw const reovim_value_control_host, argvars, rettv)
    }
}
val_entry!("tv_list_equal", entry_tv_list_equal, reovim_tv_list_equal, (l1: *mut List, l2: *mut List, ic: bool) -> bool);
val_entry!("tv_list_reverse", entry_tv_list_reverse, reovim_tv_list_reverse, (l: *mut List) -> ());
val_entry!("tv_list_find", entry_tv_list_find, reovim_tv_list_find, (l: *mut List, n: i32) -> *mut ListItem);
val_entry!("tv_list_find_nr", entry_tv_list_find_nr, reovim_tv_list_find_nr, (l: *mut List, n: i32, error: *mut bool) -> i64);
val_entry!("tv_list_find_str", entry_tv_list_find_str, reovim_tv_list_find_str, (l: *mut List, n: i32) -> *const u8);
val_entry!("tv_list_idx_of_item", entry_tv_list_idx_of_item, reovim_tv_list_idx_of_item, (l: *const List, target: *const ListItem) -> i32);
expr_entry!("tv_dict_watcher_add", entry_tv_dict_watcher_add, reovim_tv_dict_watcher_add, (d: *mut Dict, pattern: *const u8, len: usize, cb: *const Callback) -> ());
expr_entry!("tv_callback_equal", entry_tv_callback_equal, reovim_tv_callback_equal, (one: *const Callback, two: *const Callback) -> bool);
expr_entry!("callback_free", entry_callback_free, reovim_callback_free, (cb: *mut Callback) -> ());
expr_entry!("callback_put", entry_callback_put, reovim_callback_put, (cb: *mut Callback, tv: *mut Value) -> ());
expr_entry!("callback_copy", entry_callback_copy, reovim_callback_copy, (dest: *mut Callback, src: *mut Callback) -> ());
expr_entry!("callback_to_string", entry_callback_to_string, reovim_callback_to_string, (cb: *mut Callback, arena: *mut c_void) -> *mut u8);
expr_entry!("tv_dict_watcher_remove", entry_tv_dict_watcher_remove, reovim_tv_dict_watcher_remove, (d: *mut Dict, pattern: *const u8, len: usize, cb: *const Callback) -> bool);
expr_entry!("tv_dict_watcher_notify", entry_tv_dict_watcher_notify, reovim_tv_dict_watcher_notify, (d: *mut Dict, key: *const u8, new_value: *mut Value, old_value: *mut Value) -> ());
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
#[unsafe(export_name = "tv_dict_get_string")]
pub unsafe extern "C" fn entry_tv_dict_get_string(
    d: *const Dict,
    key: *const u8,
    save: bool,
) -> *mut u8 {
    unsafe {
        super::reovim_tv_dict_get_string(
            &raw const reovim_value_host,
            d,
            key,
            save,
            (&raw mut reovim_dictionary_number_buffer).cast(),
        )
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
#[unsafe(export_name = "tv_dict_add_func")]
pub unsafe extern "C" fn entry_tv_dict_add_func(
    d: *mut Dict,
    key: *const u8,
    key_len: usize,
    fp: *const c_void,
) -> i32 {
    unsafe {
        let name = fp.cast::<u8>().add(240);
        let name_len = *fp.cast::<u8>().add(232).cast::<usize>();
        super::reovim_tv_dict_add_func(
            &raw const reovim_value_host,
            d,
            key,
            key_len,
            name,
            name_len,
        )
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
#[unsafe(export_name = "f_blob2list")]
pub unsafe extern "C" fn entry_f_blob2list(
    argvars: *mut Value,
    rettv: *mut Value,
    _fptr: *const c_void,
) {
    unsafe { super::reovim_f_blob2list(&raw const reovim_value_host, argvars, rettv) }
}
/// # Safety
/// Retains the C entry point of the retired `eval/typval.c`; same contract as the C function.
#[unsafe(export_name = "f_list2blob")]
pub unsafe extern "C" fn entry_f_list2blob(
    argvars: *mut Value,
    rettv: *mut Value,
    _fptr: *const c_void,
) {
    unsafe { super::reovim_f_list2blob(&raw const reovim_value_host, argvars, rettv) }
}
val_entry!("tv_list_alloc_ret", entry_tv_list_alloc_ret, reovim_tv_list_alloc_ret, (tv: *mut Value, len: isize) -> *mut List);
val_entry!("tv_dict_alloc_lock", entry_tv_dict_alloc_lock, reovim_tv_dict_alloc_lock, (lock: i32) -> *mut Dict);
val_entry!("tv_dict_alloc_ret", entry_tv_dict_alloc_ret, reovim_tv_dict_alloc_ret, (tv: *mut Value) -> ());
/// # Safety
/// Retains the C entry point of the retired `eval/typval.c`; same contract as the C function.
#[unsafe(export_name = "f_items")]
pub unsafe extern "C" fn entry_f_items(
    argvars: *mut Value,
    rettv: *mut Value,
    _fptr: *const c_void,
) {
    unsafe { super::expression::reovim_f_items(&raw const reovim_expression_host, argvars, rettv) }
}
/// # Safety
/// Retains the C entry point of the retired `eval/typval.c`; same contract as the C function.
#[unsafe(export_name = "f_keys")]
pub unsafe extern "C" fn entry_f_keys(
    argvars: *mut Value,
    rettv: *mut Value,
    _fptr: *const c_void,
) {
    unsafe {
        super::control::reovim_value_keys(&raw const reovim_value_control_host, argvars, rettv)
    }
}
/// # Safety
/// Retains the C entry point of the retired `eval/typval.c`; same contract as the C function.
#[unsafe(export_name = "f_values")]
pub unsafe extern "C" fn entry_f_values(
    argvars: *mut Value,
    rettv: *mut Value,
    _fptr: *const c_void,
) {
    unsafe {
        super::control::reovim_value_values(&raw const reovim_value_control_host, argvars, rettv)
    }
}
/// # Safety
/// Retains the C entry point of the retired `eval/typval.c`; same contract as the C function.
#[unsafe(export_name = "f_has_key")]
pub unsafe extern "C" fn entry_f_has_key(
    argvars: *mut Value,
    rettv: *mut Value,
    _fptr: *const c_void,
) {
    unsafe {
        super::expression::reovim_f_has_key(&raw const reovim_expression_host, argvars, rettv)
    }
}
expr_entry!("tv_dict_remove", entry_tv_dict_remove, reovim_tv_dict_remove, (args: *mut Value, ret: *mut Value, message: *const u8) -> ());
val_entry!("tv_blob_alloc_ret", entry_tv_blob_alloc_ret, reovim_tv_blob_alloc_ret, (tv: *mut Value) -> *mut Blob);
val_entry!("tv_blob_copy", entry_tv_blob_copy, reovim_tv_blob_copy, (from: *const Blob, tv: *mut Value) -> ());
/// # Safety
/// Retains the C entry point of the retired `eval/typval.c`; same contract as the C function.
#[unsafe(export_name = "tv_clear")]
pub unsafe extern "C" fn entry_tv_clear(value: *mut Value) {
    unsafe {
        super::control::clear::reovim_value_clear_full(&raw const reovim_value_control_host, value);
    }
}
val_entry!("tv_free", entry_tv_free, reovim_tv_free, (tv: *mut Value) -> ());
val_entry!("tv_copy", entry_tv_copy, reovim_tv_copy, (from: *const Value, to: *mut Value) -> ());
ctrl_entry!("tv_item_lock", entry_tv_item_lock, super::control::reovim_value_item_lock, (value: *mut Value, deep: i32, lock: bool, check_refs: bool) -> ());
val_entry!("tv_islocked", entry_tv_islocked, reovim_tv_islocked, (tv: *const Value) -> bool);
expr_entry!("tv_check_lock", entry_tv_check_lock, reovim_tv_check_lock, (tv: *const Value, name: *const u8, len: usize) -> bool);
expr_entry!("value_check_lock", entry_value_check_lock, reovim_value_check_lock, (lock: i32, name: *const u8, name_len: usize) -> bool);
val_entry!("tv_equal", entry_tv_equal, reovim_tv_equal, (tv1: *mut Value, tv2: *mut Value, ic: bool) -> bool);
expr_entry!("tv_check_str_or_nr", entry_tv_check_str_or_nr, reovim_tv_check_str_or_nr, (tv: *const Value) -> bool);
expr_entry!("tv_check_num", entry_tv_check_num, reovim_tv_check_num, (tv: *const Value) -> bool);
expr_entry!("tv_check_str", entry_tv_check_str, reovim_tv_check_str, (tv: *const Value) -> bool);
ctrl_entry!("tv_get_number", entry_tv_get_number, super::control::reovim_value_number, (value:*const Value) -> i64);
val_entry!("tv_get_number_chk", entry_tv_get_number_chk, reovim_tv_get_number_chk, (tv: *const Value, error: *mut bool) -> i64);
ctrl_entry!("tv_get_bool", entry_tv_get_bool, super::control::reovim_value_bool, (value:*const Value) -> i64);
ctrl_entry!("tv_get_bool_chk", entry_tv_get_bool_chk, super::control::reovim_value_bool_checked, (value:*const Value, error:*mut bool) -> i64);
expr_entry!("tv_get_lnum", entry_tv_get_lnum, reovim_tv_get_lnum, (tv: *const Value) -> i32);
expr_entry!("tv_get_lnum_buf", entry_tv_get_lnum_buf, reovim_tv_get_lnum_buf, (tv: *const Value, buf: *const c_void) -> i32);
val_entry!("tv_get_float", entry_tv_get_float, reovim_tv_get_float, (tv: *const Value) -> f64);
expr_entry!("tv_check_for_string_arg", entry_tv_check_for_string_arg, reovim_tv_check_for_string_arg, (args: *const Value, idx: i32) -> i32);
expr_entry!("tv_check_for_nonempty_string_arg", entry_tv_check_for_nonempty_string_arg, reovim_tv_check_for_nonempty_string_arg, (args: *const Value, idx: i32) -> i32);
ctrl_entry!("tv_check_for_opt_string_arg", entry_tv_check_for_opt_string_arg, super::control::reovim_value_check_optional_string, (args:*const Value, index:i32) -> i32);
expr_entry!("tv_check_for_number_arg", entry_tv_check_for_number_arg, reovim_tv_check_for_number_arg, (args: *const Value, idx: i32) -> i32);
ctrl_entry!("tv_check_for_opt_number_arg", entry_tv_check_for_opt_number_arg, super::control::reovim_value_check_optional_number, (args:*const Value, index:i32) -> i32);
expr_entry!("tv_check_for_float_or_nr_arg", entry_tv_check_for_float_or_nr_arg, reovim_tv_check_for_float_or_nr_arg, (args: *const Value, idx: i32) -> i32);
expr_entry!("tv_check_for_bool_arg", entry_tv_check_for_bool_arg, reovim_tv_check_for_bool_arg, (args: *const Value, idx: i32) -> i32);
expr_entry!("tv_check_for_opt_bool_arg", entry_tv_check_for_opt_bool_arg, reovim_tv_check_for_opt_bool_arg, (args: *const Value, idx: i32) -> i32);
expr_entry!("tv_check_for_blob_arg", entry_tv_check_for_blob_arg, reovim_tv_check_for_blob_arg, (args: *const Value, idx: i32) -> i32);
expr_entry!("tv_check_for_list_arg", entry_tv_check_for_list_arg, reovim_tv_check_for_list_arg, (args: *const Value, idx: i32) -> i32);
expr_entry!("tv_check_for_dict_arg", entry_tv_check_for_dict_arg, reovim_tv_check_for_dict_arg, (args: *const Value, idx: i32) -> i32);
expr_entry!("tv_check_for_nonnull_dict_arg", entry_tv_check_for_nonnull_dict_arg, reovim_tv_check_for_nonnull_dict_arg, (args: *const Value, idx: i32) -> i32);
ctrl_entry!("tv_check_for_opt_dict_arg", entry_tv_check_for_opt_dict_arg, super::control::reovim_value_check_optional_dict, (args:*const Value, index:i32) -> i32);
expr_entry!("tv_check_for_string_or_number_arg", entry_tv_check_for_string_or_number_arg, reovim_tv_check_for_string_or_number_arg, (args: *const Value, idx: i32) -> i32);
ctrl_entry!("tv_check_for_buffer_arg", entry_tv_check_for_buffer_arg, super::control::reovim_value_check_buffer, (args:*const Value, index:i32) -> i32);
ctrl_entry!("tv_check_for_lnum_arg", entry_tv_check_for_lnum_arg, super::control::reovim_value_check_lnum, (args:*const Value, index:i32) -> i32);
expr_entry!("tv_check_for_string_or_list_arg", entry_tv_check_for_string_or_list_arg, reovim_tv_check_for_string_or_list_arg, (args: *const Value, idx: i32) -> i32);
expr_entry!("tv_check_for_string_or_list_or_blob_arg", entry_tv_check_for_string_or_list_or_blob_arg, reovim_tv_check_for_string_or_list_or_blob_arg, (args: *const Value, idx: i32) -> i32);
ctrl_entry!("tv_check_for_opt_string_or_list_arg", entry_tv_check_for_opt_string_or_list_arg, super::control::reovim_value_check_optional_string_list, (args:*const Value, index:i32) -> i32);
expr_entry!("tv_check_for_string_or_func_arg", entry_tv_check_for_string_or_func_arg, reovim_tv_check_for_string_or_func_arg, (args: *const Value, idx: i32) -> i32);
expr_entry!("tv_check_for_list_or_blob_arg", entry_tv_check_for_list_or_blob_arg, reovim_tv_check_for_list_or_blob_arg, (args: *const Value, idx: i32) -> i32);
val_entry!("tv_get_string_buf_chk", entry_tv_get_string_buf_chk, reovim_tv_get_string_buf_chk, (tv: *const Value, buf: *mut u8) -> *const u8);
ctrl_entry!("tv_get_string_chk", entry_tv_get_string_chk, super::control::reovim_value_string_checked, (value:*const Value) -> *const u8);
ctrl_entry!("tv_get_string", entry_tv_get_string, super::control::reovim_value_get_string, (value:*const Value) -> *const u8);
ctrl_entry!("tv_get_string_buf", entry_tv_get_string_buf, super::control::reovim_value_string_buffer, (value:*const Value, buffer:*mut u8) -> *const u8);
val_entry!("tv2bool", entry_tv2bool, reovim_tv2bool, (tv: *const Value) -> bool);
