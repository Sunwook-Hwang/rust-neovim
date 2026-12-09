//! Connected value builtins and expression traversal using borrowed C storage.
use super::*;
pub use crate::value::expr_types::{DictWatcher, Partial};
pub mod evaluator;
pub(crate) mod safe_tv;
pub mod text;
use crate::grapheme::reovim_cluster_len;
use crate::value::ValueMut;
use core::ffi::CStr;
use reovim_features::safe_facade::{DictRef as FacadeDictRef, TypvalRef};
use reovim_state::typed_refs::LiveBuffer;
use safe_tv::{
    ListIter, SavedKeyValScope, blob_bytes, blob_bytes_mut, blob_insert_byte_at, blob_remove_val,
    clear_val, copy_temporary, dict_lock_val, emit_invalid_arg_val, eval_expr, for_each_dict,
    got_int_flag, is_null_container, list_append_val, list_index_err_fmt, list_insert_at,
    list_lock_val, values_equal, with_blob_mut,
};
// Cache addresses only: callbacks may replace values, but the C variable slots
// remain at fixed addresses. Nested kernels share a frame; reentrant exports
// receive a fresh frame and never retain a Rust reference to mutable values.
pub(crate) struct ExpressionFrame {
    pub(crate) variables: [std::cell::Cell<*mut Value>; 2],
}
impl ExpressionFrame {
    #[inline]
    pub(crate) fn new() -> Self {
        Self {
            variables: [
                std::cell::Cell::new(ptr::null_mut()),
                std::cell::Cell::new(ptr::null_mut()),
            ],
        }
    }
    #[inline(always)]
    fn did_emsg(&self) -> *mut i32 {
        crate::startup::globals_retired::did_emsg.get().cast()
    }
    #[inline]
    pub(crate) fn with_did_emsg<R>(&self, f: impl FnOnce(&mut i32) -> R) -> R {
        // SAFETY: `did_emsg` points to the initialized global error flag on the main thread.
        f(unsafe { &mut *self.did_emsg() })
    }
    #[inline]
    fn variable(&self, which: usize) -> *mut Value {
        let slot = &self.variables[which];
        let mut value = slot.get();
        if value.is_null() {
            value = crate::value::expression::evaluator::retired::hosts::reovim_expression_get_var(
                which as i32,
            );
            slot.set(value);
        }
        value
    }
    #[inline]
    fn with_var<R>(&self, which: usize, f: impl FnOnce(&mut Value) -> R) -> R {
        // SAFETY: `self.variable(which)` is a valid live `Value` slot on the main thread.
        f(unsafe { &mut *self.variable(which) })
    }
    #[inline]
    fn read_var(&self, which: usize) -> Value {
        self.with_var(which, |slot| *slot)
    }
    #[inline]
    fn set_var_number(&self, which: usize, number: i64) {
        self.with_var(which, |slot| slot.set_number(number));
    }
    #[inline]
    fn set_var_copy(&self, which: usize, src: &Value) {
        self.with_var(which, |slot| copy_temporary(src, slot));
    }
    #[inline]
    fn set_var_string_bytes(&self, which: usize, bytes: &[u8]) {
        self.with_var(which, |slot| {
            clear_val(slot);
            safe_tv::set_string_bytes(slot, bytes);
        });
    }
    #[inline]
    fn clear_var(&self, which: usize) {
        self.with_var(which, clear_val);
    }
}
/// Safe `const` unknown `Value` (replaces `MaybeUninit::<Value>::uninit()`).
#[inline]
pub(crate) const fn empty_value() -> Value {
    Value::from_scalar(crate::value::ScalarSnapshot::Unknown, 0)
}

/// Safe `const` zeroed `GArray` (`itemsize = 0`, `growsize = 0`, `data = null`) for
/// lazily-initialized growarrays that check `itemsize == 0` before calling `ga_init`.
#[inline]
pub(crate) const fn empty_zeroed_garray() -> GArray {
    GArray {
        len: 0,
        maxlen: 0,
        itemsize: 0,
        growsize: 0,
        data: ptr::null_mut(),
    }
}

/// Safe `const` byte `GArray` (replaces `MaybeUninit::<GArray>::uninit()` + `reovim_ga_init`).
#[inline]
pub(crate) const fn empty_byte_garray(growsize: i32) -> GArray {
    GArray {
        len: 0,
        maxlen: 0,
        itemsize: 1,
        growsize,
        data: ptr::null_mut(),
    }
}

/// Safe `const` typed `GArray` for `T` (replaces `MaybeUninit::<GArray>::uninit()` + `reovim_ga_init`).
#[inline]
const fn empty_typed_garray<T>(growsize: i32) -> GArray {
    GArray {
        len: 0,
        maxlen: 0,
        itemsize: size_of::<T>() as i32,
        growsize,
        data: ptr::null_mut(),
    }
}

/// Typed `Callback` discriminator matching Neovim's `CallbackType`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(i32)]
pub enum CallbackKind {
    None = 0,
    Func = 1,
    Partial = 2,
    Lua = 3,
    Script4 = 4,
    Script5 = 5,
}

impl CallbackKind {
    #[inline]
    pub const fn from_raw(raw: i32) -> Option<Self> {
        match raw {
            0 => Some(Self::None),
            1 => Some(Self::Func),
            2 => Some(Self::Partial),
            3 => Some(Self::Lua),
            4 => Some(Self::Script4),
            5 => Some(Self::Script5),
            _ => None,
        }
    }
}

/// Pure Safe Rust dictionary watcher pattern matcher (`tv_dict_watcher_matches`).
/// Patterns ending in `*` match any key with the leading prefix (respecting embedded NUL).
#[inline]
pub fn dict_watcher_pattern_matches(pattern: &[u8], key: &[u8]) -> bool {
    if let Some(prefix) = pattern.strip_suffix(b"*") {
        if let Some(nul) = prefix.iter().position(|&b| b == 0) {
            key == &prefix[..nul]
        } else {
            key.starts_with(prefix)
        }
    } else {
        key == pattern
    }
}

/// Pure Safe Rust start-index normalizer for `Blob` searches (`index()` / `indexof()`).
#[inline]
pub fn resolve_blob_start_index(len: i32, start: i64) -> i64 {
    if start < 0 {
        i64::from(len).wrapping_add(start).max(0)
    } else {
        start
    }
}

/// Pure Safe Rust start-index normalizer for `List` searches (`index()` / `indexof()`).
#[inline]
pub fn resolve_list_start_index(len: i32, mut idx: i32) -> Option<i32> {
    if idx < 0 {
        idx = idx.wrapping_add(len);
    }
    if idx < 0 || idx >= len {
        None
    } else {
        Some(idx)
    }
}

/// Pure Safe Rust exponential-doubling byte repeater for `repeat(str, n)`.
#[inline]
pub fn fill_repeated_bytes(src: &[u8], count: usize, dst: &mut [u8]) {
    let slen = src.len();
    let total = dst.len();
    debug_assert_eq!(slen.checked_mul(count), Some(total));
    if total == 0 {
        return;
    }
    if slen < 128 && count > 3 {
        dst[..slen].copy_from_slice(src);
        let mut filled = slen;
        while filled < total {
            let chunk = filled.min(total - filled);
            let (already, rest) = dst.split_at_mut(filled);
            rest[..chunk].copy_from_slice(&already[..chunk]);
            filled += chunk;
        }
    } else {
        for chunk in dst.chunks_exact_mut(slen) {
            chunk.copy_from_slice(src);
        }
    }
}

/// Pure Safe Rust byte-length calculation for `repeat(blob, count)`.
#[inline]
pub fn repeat_blob_byte_len(src_len: usize, count: i64) -> Option<i32> {
    if src_len == 0 || count <= 0 {
        return None;
    }
    let slen = src_len as i32;
    let len = i64::from(slen).wrapping_mul(count) as i32;
    (len > 0).then_some(len)
}

/// Pure Safe Rust start-index normalizer for `indexof(list, expr[, {startidx}])`.
#[inline]
pub fn resolve_indexof_list_start(len: i32, start: i64) -> Option<i32> {
    if start == 0 {
        Some(0)
    } else {
        resolve_list_start_index(len, start as i32)
    }
}

/// Extracts a numeric byte value from a `filter()`/`map()`/`mapnew()` callback result on a `Blob`.
#[inline]
pub fn filter_map_blob_byte(v: &Value) -> Option<i64> {
    match v.scalar_snapshot() {
        Some(crate::value::ScalarSnapshot::Number(n)) => Some(n),
        Some(crate::value::ScalarSnapshot::Bool(b)) => Some(i64::from(b)),
        _ => None,
    }
}

/// Pure Safe Rust validator for `extend()`/`extendnew()` dictionary action strings.
#[inline]
pub fn is_valid_dict_extend_action(action: &[u8]) -> bool {
    matches!(action, b"keep" | b"force" | b"error")
}

/// Pure Safe Rust `filter()`/`map()`/`mapnew()`/`foreach()` name & lock-message lookup.
#[inline]
fn filter_map_labels(mode: i32) -> (&'static core::ffi::CStr, &'static core::ffi::CStr) {
    match mode {
        1 => (c"map()", c"map() argument"),
        2 => (c"mapnew()", c"mapnew() argument"),
        0 => (c"filter()", c"filter() argument"),
        _ => (c"foreach()", c"foreach() argument"),
    }
}

macro_rules! expression {
    ($name:ident, $export:ident, ($host:ident $(, $arg:ident: $ty:ty)*) -> $ret:ty, $body:block) => {
        #[allow(clippy::too_many_arguments, unused_variables)]
        unsafe fn $name($host: &ExpressionFrame, $($arg: $ty),*) -> $ret $body
        /// # Safety
        /// All arguments satisfy the existing C contract.
        pub unsafe extern "C" fn $export($($arg: $ty),*) -> $ret {
            let frame = ExpressionFrame::new();
            // SAFETY: host services are separate from mutable argument/container storage.
            unsafe { $name(&frame, $($arg),*) }
        }
    };
    (entry $c_name:literal, $entry:ident, $name:ident, ($host:ident $(, $arg:ident: $ty:ty)*) -> $ret:ty, $body:block) => {
        #[allow(clippy::too_many_arguments, unused_variables)]
        unsafe fn $name($host: &ExpressionFrame, $($arg: $ty),*) -> $ret $body
        /// # Safety
        /// Retains Neovim's C expression entry point contract.
        #[unsafe(export_name = $c_name)]
        pub unsafe extern "C" fn $entry($($arg: $ty),*) -> $ret {
            let frame = ExpressionFrame::new();
            // SAFETY: static host services are separate from mutable argument/container storage.
            unsafe { $name(&frame, $($arg),*) }
        }
    };
}
pub mod executor;
#[inline]
fn is_valid_typed_arg(kind: i32, number_val: i64, mask: u32, bool_number: bool) -> bool {
    (mask & (1 << kind)) != 0 && (!bool_number || kind != NUMBER || matches!(number_val, 0 | 1))
}
fn argument<const MASK: u32, const BOOL_NUMBER: bool>(tv: &Value, idx: i32, message: &CStr) -> i32 {
    let number_val = match tv.scalar_snapshot() {
        Some(crate::value::ScalarSnapshot::Number(n)) => n,
        _ => 0,
    };
    if is_valid_typed_arg(tv.kind, number_val, MASK, BOOL_NUMBER) {
        1
    } else {
        safe_tv::emit_arg_error(message, idx + 1);
        0
    }
}
#[inline]
fn check_arg_slot<const MASK: u32, const BOOL_NUMBER: bool>(
    args: &[Value],
    idx: usize,
    message: &CStr,
) -> bool {
    let unknown = empty_value();
    let tv = args.get(idx).unwrap_or(&unknown);
    argument::<MASK, BOOL_NUMBER>(tv, idx as i32, message) != 0
}
#[inline]
fn check_arg_list_or_blob(args: &[Value], idx: usize) -> bool {
    check_arg_slot::<{ (1 << LIST) | (1 << BLOB) }, false>(
        args,
        idx,
        c"E1226: List or Blob required for argument %d",
    )
}
#[inline]
fn check_arg_string_or_func(args: &[Value], idx: usize) -> bool {
    check_arg_slot::<{ (1 << STRING) | (1 << FUNC) | (1 << PARTIAL) }, false>(
        args,
        idx,
        c"E1256: String or function required for argument %d",
    )
}
#[inline]
fn check_arg_string_or_list_or_blob(args: &[Value], idx: usize) -> bool {
    check_arg_slot::<{ (1 << STRING) | (1 << LIST) | (1 << BLOB) }, false>(
        args,
        idx,
        c"E1252: String, List or Blob required for argument %d",
    )
}
#[inline]
fn check_nonempty_string_val(tv: &Value, idx: i32) -> i32 {
    if argument::<{ 1 << STRING }, false>(tv, idx, c"E1174: String required for argument %d") == 0 {
        return 0;
    }
    if safe_tv::get_string(tv).is_empty() {
        safe_tv::emit_arg_error(c"E1175: Non-empty string required for argument %d", idx + 1);
        0
    } else {
        1
    }
}
#[inline]
fn check_nonnull_dict_val(tv: &Value, idx: i32) -> i32 {
    if argument::<{ 1 << DICT }, false>(tv, idx, c"E1206: Dictionary required for argument %d") == 0
    {
        return 0;
    }
    if tv.scalar_snapshot() == Some(crate::value::ScalarSnapshot::NullContainer(DICT)) {
        safe_tv::emit_arg_error(
            c"E1297: Non-NULL Dictionary required for argument %d",
            idx + 1,
        );
        0
    } else {
        1
    }
}
/// # Safety
/// `args` must point to a live argument array containing at least `idx + 1` initialized `Value`s.
pub unsafe extern "C" fn reovim_tv_check_for_blob_arg(args: *const Value, idx: i32) -> i32 {
    // SAFETY: `args.add(idx)` points to a live argument in the builtin call frame.
    let tv = unsafe { &*args.add(idx as usize) };
    argument::<{ 1 << BLOB }, false>(tv, idx, c"E1238: Blob required for argument %d")
}
/// # Safety
/// `args` must point to a live argument array containing at least `idx + 1` initialized `Value`s.
pub unsafe extern "C" fn reovim_tv_check_for_bool_arg(args: *const Value, idx: i32) -> i32 {
    // SAFETY: `args.add(idx)` points to a live argument in the builtin call frame.
    let tv = unsafe { &*args.add(idx as usize) };
    argument::<{ (1 << BOOL) | (1 << NUMBER) }, true>(
        tv,
        idx,
        c"E1212: Bool required for argument %d",
    )
}
/// # Safety
/// `args` must point to a live argument array containing at least `idx + 1` initialized `Value`s.
pub unsafe extern "C" fn reovim_tv_check_for_dict_arg(args: *const Value, idx: i32) -> i32 {
    // SAFETY: `args.add(idx)` points to a live argument in the builtin call frame.
    let tv = unsafe { &*args.add(idx as usize) };
    argument::<{ 1 << DICT }, false>(tv, idx, c"E1206: Dictionary required for argument %d")
}
/// # Safety
/// `args` must point to a live argument array containing at least `idx + 1` initialized `Value`s.
pub unsafe extern "C" fn reovim_tv_check_for_float_or_nr_arg(args: *const Value, idx: i32) -> i32 {
    // SAFETY: `args.add(idx)` points to a live argument in the builtin call frame.
    let tv = unsafe { &*args.add(idx as usize) };
    argument::<{ (1 << FLOAT) | (1 << NUMBER) }, false>(
        tv,
        idx,
        c"E1219: Float or Number required for argument %d",
    )
}
/// # Safety
/// `args` must point to a live argument array containing at least `idx + 1` initialized `Value`s.
pub unsafe extern "C" fn reovim_tv_check_for_list_arg(args: *const Value, idx: i32) -> i32 {
    // SAFETY: `args.add(idx)` points to a live argument in the builtin call frame.
    let tv = unsafe { &*args.add(idx as usize) };
    argument::<{ 1 << LIST }, false>(tv, idx, c"E1211: List required for argument %d")
}
/// # Safety
/// `args` must point to a live argument array containing at least `idx + 1` initialized `Value`s.
pub unsafe extern "C" fn reovim_tv_check_for_list_or_blob_arg(args: *const Value, idx: i32) -> i32 {
    // SAFETY: `args.add(idx)` points to a live argument in the builtin call frame.
    let tv = unsafe { &*args.add(idx as usize) };
    argument::<{ (1 << LIST) | (1 << BLOB) }, false>(
        tv,
        idx,
        c"E1226: List or Blob required for argument %d",
    )
}
/// # Safety
/// `args` must point to a live argument array containing at least `idx + 1` initialized `Value`s.
pub unsafe extern "C" fn reovim_tv_check_for_number_arg(args: *const Value, idx: i32) -> i32 {
    // SAFETY: `args.add(idx)` points to a live argument in the builtin call frame.
    let tv = unsafe { &*args.add(idx as usize) };
    argument::<{ 1 << NUMBER }, false>(tv, idx, c"E1210: Number required for argument %d")
}
/// # Safety
/// `args` must point to a live argument array containing at least `idx + 1` initialized `Value`s.
pub unsafe extern "C" fn reovim_tv_check_for_string_arg(args: *const Value, idx: i32) -> i32 {
    // SAFETY: `args.add(idx)` points to a live argument in the builtin call frame.
    let tv = unsafe { &*args.add(idx as usize) };
    argument::<{ 1 << STRING }, false>(tv, idx, c"E1174: String required for argument %d")
}
/// # Safety
/// `args` must point to a live argument array containing at least `idx + 1` initialized `Value`s.
pub unsafe extern "C" fn reovim_tv_check_for_string_or_func_arg(
    args: *const Value,
    idx: i32,
) -> i32 {
    // SAFETY: `args.add(idx)` points to a live argument in the builtin call frame.
    let tv = unsafe { &*args.add(idx as usize) };
    argument::<{ (1 << STRING) | (1 << FUNC) | (1 << PARTIAL) }, false>(
        tv,
        idx,
        c"E1256: String or function required for argument %d",
    )
}
/// # Safety
/// `args` must point to a live argument array containing at least `idx + 1` initialized `Value`s.
pub unsafe extern "C" fn reovim_tv_check_for_string_or_list_arg(
    args: *const Value,
    idx: i32,
) -> i32 {
    // SAFETY: `args.add(idx)` points to a live argument in the builtin call frame.
    let tv = unsafe { &*args.add(idx as usize) };
    argument::<{ (1 << STRING) | (1 << LIST) }, false>(
        tv,
        idx,
        c"E1222: String or List required for argument %d",
    )
}
/// # Safety
/// `args` must point to a live argument array containing at least `idx + 1` initialized `Value`s.
pub unsafe extern "C" fn reovim_tv_check_for_string_or_list_or_blob_arg(
    args: *const Value,
    idx: i32,
) -> i32 {
    // SAFETY: `args.add(idx)` points to a live argument in the builtin call frame.
    let tv = unsafe { &*args.add(idx as usize) };
    argument::<{ (1 << STRING) | (1 << LIST) | (1 << BLOB) }, false>(
        tv,
        idx,
        c"E1252: String, List or Blob required for argument %d",
    )
}
/// # Safety
/// `args` must point to a live argument array containing at least `idx + 1` initialized `Value`s.
pub unsafe extern "C" fn reovim_tv_check_for_string_or_number_arg(
    args: *const Value,
    idx: i32,
) -> i32 {
    // SAFETY: `args.add(idx)` points to a live argument in the builtin call frame.
    let tv = unsafe { &*args.add(idx as usize) };
    argument::<{ (1 << STRING) | (1 << NUMBER) }, false>(
        tv,
        idx,
        c"E1220: String or Number required for argument %d",
    )
}
/// # Safety
/// `args` must point to a live argument array containing at least `idx + 1` initialized `Value`s.
pub unsafe extern "C" fn reovim_tv_check_for_opt_bool_arg(args: *const Value, idx: i32) -> i32 {
    // SAFETY: `args.add(idx)` points to a live argument in the builtin call frame.
    let tv = unsafe { &*args.add(idx as usize) };
    if tv.kind == UNKNOWN {
        1
    } else {
        argument::<{ (1 << BOOL) | (1 << NUMBER) }, true>(
            tv,
            idx,
            c"E1212: Bool required for argument %d",
        )
    }
}
/// # Safety
/// `args` must point to a live argument array containing at least `idx + 1` initialized `Value`s.
pub unsafe extern "C" fn reovim_tv_check_for_nonempty_string_arg(
    args: *const Value,
    idx: i32,
) -> i32 {
    // SAFETY: `args.add(idx)` points to a live argument in the builtin call frame.
    let tv = unsafe { &*args.add(idx as usize) };
    check_nonempty_string_val(tv, idx)
}
/// # Safety
/// `args` must point to a live argument array containing at least `idx + 1` initialized `Value`s.
pub unsafe extern "C" fn reovim_tv_check_for_nonnull_dict_arg(args: *const Value, idx: i32) -> i32 {
    // SAFETY: `args.add(idx)` points to a live argument in the builtin call frame.
    let tv = unsafe { &*args.add(idx as usize) };
    check_nonnull_dict_val(tv, idx)
}
#[inline]
fn tv_check_str_or_nr_error(kind: i32) -> Result<(), Option<&'static core::ffi::CStr>> {
    match kind {
        NUMBER | STRING => Ok(()),
        FLOAT => Err(Some(c"E805: Expected a Number or a String, Float found")),
        FUNC | PARTIAL => Err(Some(c"E703: Expected a Number or a String, Funcref found")),
        LIST => Err(Some(c"E745: Expected a Number or a String, List found")),
        DICT => Err(Some(
            c"E728: Expected a Number or a String, Dictionary found",
        )),
        BLOB => Err(Some(c"E974: Expected a Number or a String, Blob found")),
        BOOL => Err(Some(c"E5299: Expected a Number or a String, Boolean found")),
        SPECIAL => Err(Some(c"E5300: Expected a Number or a String")),
        UNKNOWN => Err(None),
        _ => unreachable!(),
    }
}
#[inline]
pub(crate) fn check_str_or_nr_val(tv: &Value) -> bool {
    match tv_check_str_or_nr_error(tv.kind) {
        Ok(()) => true,
        Err(Some(message)) => {
            safe_tv::emit_error(message);
            false
        }
        Err(None) => {
            safe_tv::emit_internal_error(c"tv_check_str_or_nr(UNKNOWN)");
            false
        }
    }
}
/// # Safety
/// `tv` must point to a live initialized `Value`.
pub unsafe extern "C" fn reovim_tv_check_num(tv: *const Value) -> bool {
    // SAFETY: caller passes a valid live `Value` pointer.
    safe_tv::check_num(unsafe { &*tv })
}
/// # Safety
/// `tv` must point to a live initialized `Value`.
pub unsafe extern "C" fn reovim_tv_check_str(tv: *const Value) -> bool {
    // SAFETY: caller passes a valid live `Value` pointer.
    safe_tv::check_str(unsafe { &*tv })
}
/// # Safety
/// `tv` must point to a live initialized `Value`.
pub unsafe extern "C" fn reovim_tv_check_str_or_nr(tv: *const Value) -> bool {
    // SAFETY: caller passes a valid live `Value` pointer.
    check_str_or_nr_val(unsafe { &*tv })
}
#[inline]
fn classify_lock_error(lock: i32, has_name: bool) -> Option<&'static core::ffi::CStr> {
    if lock == 0 {
        return None;
    }
    assert!(matches!(lock, 1 | 2));
    Some(match (lock == 1, has_name) {
        (true, false) => c"E741: Value is locked",
        (false, false) => c"E742: Cannot change value",
        (true, true) => c"E741: Value is locked: %.*s",
        (false, true) => c"E742: Cannot change value of %.*s",
    })
}
#[inline]
fn lock_error_msg(lock: i32, has_name: bool) -> Option<&'static core::ffi::CStr> {
    if lock == 0 {
        return None;
    }
    assert!(matches!(lock, 1 | 2));
    Some(match (lock == 1, has_name) {
        (true, false) => c"E741: Value is locked",
        (false, false) => c"E742: Cannot change value",
        (true, true) => c"E741: Value is locked: %s",
        (false, true) => c"E742: Cannot change value of %s",
    })
}
#[inline]
fn check_lock_msg(lock: i32, msg: Option<&CStr>) -> bool {
    let Some(fmt) = lock_error_msg(lock, msg.is_some()) else {
        return false;
    };
    match msg {
        Some(m) => safe_tv::emit_string_error(fmt, m),
        None => safe_tv::emit_error(fmt),
    }
    true
}
expression!(value_check_lock, reovim_value_check_lock, (_e, lock: i32, name: *const u8, name_len: usize) -> bool, {
    let Some(fmt) = classify_lock_error(lock, !name.is_null()) else {
        return false;
    };
    if name.is_null() {
        safe_tv::emit_error(fmt);
    } else {
        // SAFETY: `name` is valid for `name_len` bytes (or NUL-terminated for `TV_TRANSLATE`/`TV_CSTRING`).
        unsafe {
            let mut name = name;
            let mut len = name_len;
            if len == crate::value::TV_TRANSLATE {
                name = crate::value::typval_retired::reovim_value_translate(name);
                len = garray::string_len(name);
            } else if len == crate::value::TV_CSTRING {
                len = garray::string_len(name);
            }
            crate::value::expression::evaluator::retired::hosts::reovim_expression_prefix_error(
                fmt.as_ptr().cast(),
                len as i32,
                name,
            );
        }
    }
    true
});
#[inline]
fn container_lock(tv: &Value) -> i32 {
    match tv.kind {
        BLOB => with_blob_mut(tv, |b| b.lock).unwrap_or(0),
        LIST => safe_tv::list_ref(tv).map_or(0, |l| l.lock),
        DICT => safe_tv::dict_ref(tv).map_or(0, |d| d.lock),
        _ => 0,
    }
}
expression!(tv_check_lock, reovim_tv_check_lock, (e, tv: *const Value, name: *const u8, len: usize) -> bool, {
    // SAFETY: `tv` is a live `Value` pointer; `name`/`len` satisfy `value_check_lock`.
    unsafe {
        let tv_ref = &*tv;
        let lock = container_lock(tv_ref);
        value_check_lock(e, tv_ref.lock, name, len)
            || (lock != 0 && value_check_lock(e, lock, name, len))
    }
});
expression!(tv_get_lnum_raw, reovim_tv_get_lnum, (_e, tv: *const Value) -> i32, {
    // SAFETY: caller passes a valid live `Value` pointer on the main thread.
    tv_get_lnum(unsafe { &*tv })
});
/// `tv_get_lnum()`: the line number `tv` names, resolving `"."`, `"$"` and marks like `line()`.
pub fn tv_get_lnum(tv: &Value) -> i32 {
    let e = ExpressionFrame::new();
    let before = e.with_did_emsg(|d| *d);
    let mut line = safe_tv::get_number(tv) as i32;
    if line <= 0 && before == e.with_did_emsg(|d| *d) && tv.kind != NUMBER {
        // SAFETY: `tv` is a live `Value` reference on the editor main thread.
        let resolved = unsafe {
            crate::value::expression::evaluator::retired::hosts::reovim_expression_line_position(tv)
        };
        if resolved != i64::MIN {
            line = resolved as i32;
        }
    }
    line
}
expression!(tv_get_lnum_buf_raw, reovim_tv_get_lnum_buf, (_e, tv: *const Value, buf: *const c_void) -> i32, {
    // SAFETY: caller passes a live `Value` and a null or live `buf_T*` on the main thread.
    unsafe { tv_get_lnum_buf(&*tv, LiveBuffer::from_raw(buf.cast_mut())) }
});
/// `tv_get_lnum_buf()`: like [`tv_get_lnum`] but `"$"` names the last line of `buf`.
pub fn tv_get_lnum_buf(tv: &Value, buf: Option<LiveBuffer<'_>>) -> i32 {
    match buf {
        Some(buf) if TypvalRef::from_ref(tv).is_dollar_string() => buf.line_count(),
        _ => safe_tv::get_number(tv) as i32,
    }
}
/// Pure Safe Rust character classification for Vim dict keys (`[A-Za-z0-9_]`).
#[inline]
pub fn is_dict_char(c: i32) -> bool {
    (b'a' as i32..=b'z' as i32).contains(&c)
        || (b'A' as i32..=b'Z' as i32).contains(&c)
        || (b'0' as i32..=b'9' as i32).contains(&c)
        || c == b'_' as i32
}

/// Pure Safe Rust character classification for Vim variable/function names (`[A-Za-z0-9_:#]`).
#[inline]
pub fn is_name_char(c: i32) -> bool {
    is_dict_char(c) || c == b':' as i32 || c == b'#' as i32
}

/// Pure Safe Rust character classification for Vim identifier start (`[A-Za-z_]`).
#[inline]
pub fn is_name_start_char(c: i32) -> bool {
    (b'a' as i32..=b'z' as i32).contains(&c)
        || (b'A' as i32..=b'Z' as i32).contains(&c)
        || c == b'_' as i32
}

/// Pure Safe Rust Vimscript integer division (`num_divide`) matching Neovim overflow/zero semantics.
#[inline]
pub fn vim_num_divide(a: i64, b: i64) -> i64 {
    if b == 0 {
        if a == 0 {
            i64::MIN
        } else if a < 0 {
            -i64::MAX
        } else {
            i64::MAX
        }
    } else if a == i64::MIN && b == -1 {
        i64::MAX
    } else {
        a / b
    }
}

/// Pure Safe Rust Vimscript integer modulus (`num_modulus`) matching Neovim zero/overflow semantics.
#[inline]
pub fn vim_num_modulus(a: i64, b: i64) -> i64 {
    if b == 0 { 0 } else { a.wrapping_rem(b) }
}

/// Pure character classification exported with the original C ABI.
pub extern "C" fn reovim_eval_isdictc(c: i32) -> bool {
    is_dict_char(c)
}

/// Pure character classification exported with the original C ABI.
pub extern "C" fn reovim_eval_isnamec(c: i32) -> bool {
    is_name_char(c)
}

/// Pure character classification exported with the original C ABI.
pub extern "C" fn reovim_eval_isnamec1(c: i32) -> bool {
    is_name_start_char(c)
}

/// # Safety
/// Pure integer arithmetic exported with the original C ABI.
pub unsafe extern "C" fn reovim_num_divide(a: i64, b: i64) -> i64 {
    vim_num_divide(a, b)
}

/// # Safety
/// Pure integer arithmetic exported with the original C ABI.
pub unsafe extern "C" fn reovim_num_modulus(a: i64, b: i64) -> i64 {
    vim_num_modulus(a, b)
}
#[inline]
pub(crate) unsafe fn cluster(_e: &ExpressionFrame, p: *const u8) -> usize {
    // SAFETY: Caller supplies a NUL-terminated string pointer `p`; global option flags are initialized on the main thread.
    unsafe {
        if *p < 0x80 && (*p == 0 || (*p.add(1) < 0x80 && !(*p == b'\r' && *p.add(1) == b'\n'))) {
            return 1;
        }
        reovim_cluster_len(
            p,
            0,
            false,
            crate::value::expression::evaluator::retired::hosts::utf8proc_grapheme_break_stateful,
            crate::value::mbyte::arabic_shaping(),
        ) as usize
    }
}
#[inline]
fn cluster_len_cstr(bytes_with_nul: &[u8]) -> usize {
    let Some(&first) = bytes_with_nul.first() else {
        return 0;
    };
    if first == 0 {
        return 1;
    }
    if first < 0x80 {
        let second = bytes_with_nul.get(1).copied().unwrap_or(0);
        if second < 0x80 && !(first == b'\r' && second == b'\n') {
            return 1;
        }
    }
    reovim_base::grapheme::cluster_len_slice::<false>(
        bytes_with_nul,
        crate::value::mbyte::arabic_shaping(),
        |a, b, state| reovim_base::utf8proc::grapheme_break_stateful(a, b, Some(state)),
    )
    .min(bytes_with_nul.len().saturating_sub(1))
    .max(1)
}
#[inline]
fn utf_head_offset(s: &CStr, byte: usize) -> usize {
    debug_assert!(byte < s.to_bytes().len());
    crate::value::mbyte::utf_head_off_slice(s.to_bytes_with_nul(), byte)
}
fn char_idx2byte_cstr(s: &CStr, idx: i64) -> isize {
    let with_nul = s.to_bytes_with_nul();
    let len = with_nul.len() - 1;
    let mut n = idx;
    let mut byte = if n < 0 { len } else { 0 };
    if n >= 0 {
        while n > 0 && byte < len {
            byte += cluster_len_cstr(&with_nul[byte..]);
            n -= 1;
        }
    } else {
        while n < 0 && byte > 0 {
            byte -= 1;
            byte -= utf_head_offset(s, byte);
            n += 1;
        }
        if n < 0 {
            return -1;
        }
    }
    byte as isize
}
fn char_from_string_cstr(s: &CStr, idx: i64) -> *mut u8 {
    let with_nul = s.to_bytes_with_nul();
    let len = with_nul.len() - 1;
    let mut n = idx;
    if idx < 0 {
        let mut chars = 0i32;
        let mut byte = 0;
        while byte < len {
            byte += cluster_len_cstr(&with_nul[byte..]);
            chars = chars.wrapping_add(1);
        }
        n = i64::from(chars).wrapping_add(idx);
        if n < 0 {
            return ptr::null_mut();
        }
    }
    let mut byte = 0;
    while n > 0 && byte < len {
        byte += cluster_len_cstr(&with_nul[byte..]);
        n -= 1;
    }
    if byte >= len {
        ptr::null_mut()
    } else {
        let clen = cluster_len_cstr(&with_nul[byte..]);
        duplicate_bytes(&with_nul[byte..byte + clen])
    }
}
fn string_slice_cstr(s: &CStr, first: i64, last: i64, exclusive: bool) -> *mut u8 {
    let with_nul = s.to_bytes_with_nul();
    let len = with_nul.len() - 1;
    let start = char_idx2byte_cstr(s, first).max(0) as usize;
    let open_end = (last == -1 && !exclusive) || last == i64::MAX;
    let mut end = if open_end {
        len as isize
    } else {
        char_idx2byte_cstr(s, last)
    };
    if !open_end && !exclusive && end >= 0 && (end as usize) < len {
        end += cluster_len_cstr(&with_nul[end as usize..]) as isize;
    }
    if start >= len || end <= start as isize {
        ptr::null_mut()
    } else {
        duplicate_bytes(&with_nul[start..end as usize])
    }
}
expression!(char_from_string, reovim_char_from_string, (_e, s: *const u8, idx: i64) -> *mut u8, {
    if s.is_null() {
        return ptr::null_mut();
    }
    // SAFETY: caller passes a valid NUL-terminated C string when non-null.
    let cstr = unsafe { CStr::from_ptr(s.cast()) };
    char_from_string_cstr(cstr, idx)
});
expression!(string_slice, reovim_string_slice, (_e, s: *const u8, first: i64, last: i64, exclusive: bool) -> *mut u8, {
    if s.is_null() {
        return ptr::null_mut();
    }
    // SAFETY: caller passes a valid NUL-terminated C string when non-null.
    let cstr = unsafe { CStr::from_ptr(s.cast()) };
    string_slice_cstr(cstr, first, last, exclusive)
});
/// Pure Safe Rust scanner for environment variable name bytes using Vim's `g_chartab` (`0x20` = ID char).
#[inline]
pub fn scan_env_len_bytes(source: &[u8], chartab: &[u8; 256]) -> usize {
    source
        .iter()
        .take_while(|&&b| (chartab[usize::from(b)] & 0x20) != 0)
        .count()
}
expression!(get_env_len, reovim_get_env_len, (e, arg: *mut *const u8) -> i32, {
    // SAFETY: `g_chartab` is a 256-byte table and `*arg` is a valid NUL-terminated C string.
    unsafe {
        let table = core::slice::from_raw_parts(
            crate::value::expression::evaluator::retired::hosts::reovim_chartab(),
            256,
        );
        let chartab: &[u8; 256] = table.try_into().expect("256-byte chartab");
        let start = *arg;
        let bytes = CStr::from_ptr(start.cast()).to_bytes();
        let len = scan_env_len_bytes(bytes, chartab);
        if len != 0 {
            *arg = start.add(len);
        }
        len as i32
    }
});
/// Pure Safe Rust Vimscript identifier scanner matching `get_id_len`: returns `(id_len, next_offset)`
/// where `next_offset` skips trailing spaces/tabs when `id_len != 0`.
#[inline]
pub fn scan_id_len_bytes(source: &[u8]) -> (usize, usize) {
    let mut len = 0usize;
    while let Some(&b) = source.get(len) {
        if !is_name_char(i32::from(b as i8)) {
            break;
        }
        if b == b':' && (len > 1 || (len == 1 && !b"abglstvw".contains(&source[0]))) {
            break;
        }
        len += 1;
    }
    if len == 0 {
        return (0, 0);
    }
    let mut next = len;
    while matches!(source.get(next), Some(b' ' | b'\t')) {
        next += 1;
    }
    (len, next)
}

/// Pure Safe Rust Vimscript name-end scanner matching `to_name_end`: returns byte offset of the
/// first non-name byte, optionally permitting a single-char namespace prefix (`[bgstvw]:`).
#[inline]
pub fn scan_name_end_bytes(source: &[u8], namespaces: bool) -> usize {
    let Some(&first) = source.first() else {
        return 0;
    };
    if !is_name_start_char(i32::from(first as i8)) {
        return 0;
    }
    let mut idx = 1usize;
    while let Some(&b) = source.get(idx) {
        if !is_name_char(i32::from(b as i8)) {
            break;
        }
        if b == b':' && (idx != 1 || !namespaces || !b"bgstvw".contains(&first)) {
            break;
        }
        idx += 1;
    }
    idx
}

expression!(get_id_len, reovim_get_id_len, (e, arg: *mut *const u8) -> i32, {
    // SAFETY: `*arg` is a valid NUL-terminated C string per caller contract.
    unsafe {
        let start = *arg;
        let bytes = core::ffi::CStr::from_ptr(start.cast()).to_bytes();
        let (len, next) = scan_id_len_bytes(bytes);
        if len != 0 {
            *arg = start.add(next);
        }
        len as i32
    }
});
/// Pure Safe Rust scanner for a Vim literal dict key (`[A-Za-z0-9_-]+`) followed by ASCII whitespace.
/// Returns `Some((key_len, next_offset))` or `None` if `source` does not start with a key byte.
#[inline]
pub fn scan_literal_key_bytes(source: &[u8]) -> Option<(usize, usize)> {
    let key_len = source
        .iter()
        .take_while(|&&b| is_dict_char(i32::from(b as i8)) || b == b'-')
        .count();
    if key_len == 0 {
        return None;
    }
    let ws_len = source[key_len..]
        .iter()
        .take_while(|&&b| matches!(b, b' ' | b'\t'))
        .count();
    Some((key_len, key_len + ws_len))
}
expression!(get_literal_key, reovim_get_literal_key, (e, arg: *mut *mut u8, tv: *mut Value) -> i32, {
    // SAFETY: `*arg` is NUL-terminated and `*tv` is writable; key bytes are copied before cursor advances.
    unsafe {
        let start = *arg;
        let bytes = core::ffi::CStr::from_ptr(start.cast()).to_bytes();
        let Some((key_len, next_off)) = scan_literal_key_bytes(bytes) else {
            return 0;
        };
        safe_tv::set_string_bytes(&mut *tv, &bytes[..key_len]);
        *arg = start.add(next_off);
        1
    }
});
expression!(to_name_end, reovim_to_name_end, (e, arg: *const u8, namespaces: bool) -> *const u8, {
    // SAFETY: `arg` is a valid NUL-terminated C string per caller contract.
    unsafe {
        let bytes = core::ffi::CStr::from_ptr(arg.cast()).to_bytes();
        arg.add(scan_name_end_bytes(bytes, namespaces))
    }
});
/// Blob `a + b`: replaces `a` with a freshly allocated concatenation of both blobs.
pub(crate) fn eval_addblob(a: &mut Value, b: &Value) {
    let dest = Blob::alloc_new();
    let s1 = blob_bytes(a);
    let s2 = blob_bytes(b);
    if let Some(total) = s1.len().checked_add(s2.len())
        && let Ok(n) = i32::try_from(total)
    {
        // SAFETY: `dest.array` is the byte `garray_T` of the blob allocated above.
        unsafe { garray::grow(ptr::addr_of_mut!(dest.array), n) };
        dest.array.len = n;
        let dst = blob_bytes_mut(dest);
        dst[..s1.len()].copy_from_slice(s1);
        dst[s1.len()..].copy_from_slice(s2);
    }
    clear_val(a);
    a.set_blob(Some(dest));
}
/// List `a + b`: replaces `a` with a new list holding the items of both (`b` is cleared on failure).
pub(crate) fn eval_addlist(a: &mut Value, b: &mut Value) -> i32 {
    let mut temp = empty_value();
    // SAFETY: both operands are `LIST` values whose `data.list` is null or a live `list_T`.
    let concatenated = unsafe { list_concat(a.data.list, b.data.list, &mut temp) } != 0;
    clear_val(a);
    if !concatenated {
        clear_val(b);
        return 0;
    }
    *a = temp;
    1
}
expression!(grow_string_tv, reovim_grow_string_tv, (e, a: *mut Value, s: *const u8) -> i32, {
    // SAFETY: retain the original realloc/memmove input contract and allocation ownership.
    unsafe {
        if (*a).kind != STRING || (*a).data.string.is_null() {
            return 0;
        }
        let n1 = garray::string_len((*a).data.string);
        let n2 = garray::string_len(s);
        let dest = crate::value::expression::evaluator::retired::hosts::xrealloc(
            (*a).data.string.cast(),
            n1.wrapping_add(n2).wrapping_add(1),
        )
        .cast::<u8>();
        ptr::copy(s, dest.add(n1), n2 + 1);
        (*a).data.string = dest;
        1
    }
});
/// String `a .. b`: appends `b` to `a` in place when `a` owns a string, else rebuilds `a`.
pub(crate) fn eval_concat_str(e: &ExpressionFrame, a: &mut Value, b: &mut Value) -> i32 {
    // A non-string `a` is converted (and may report its error) before `b`, as in C.
    let mut one = [0u8; 65];
    let prefix = (a.kind != STRING).then(|| {
        safe_tv::get_string_buf(a, &mut one)
            .unwrap_or(c"")
            .to_bytes()
            .to_vec()
    });
    let mut two = [0u8; 65];
    let Some(s2) = safe_tv::get_string_buf(b, &mut two) else {
        clear_val(a);
        clear_val(b);
        return 0;
    };
    // SAFETY: `a` is a live `Value`; `s2` is a NUL-terminated string owned by `b` or `two`.
    if prefix.is_none() && unsafe { grow_string_tv(e, a, s2.as_ptr().cast()) } == 1 {
        return 1;
    }
    let mut combined = prefix.unwrap_or_default();
    combined.extend_from_slice(s2.to_bytes());
    clear_val(a);
    safe_tv::set_string_bytes(a, &combined);
    1
}
#[inline]
fn trim_trailing_newline_len(bytes: &[u8], keep: bool) -> usize {
    if !keep && bytes.last() == Some(&b'\n') {
        bytes.len() - 1
    } else {
        bytes.len()
    }
}
expression!(string_to_list, reovim_string_to_list, (e, s: *const u8, len: usize, keep: bool) -> *mut List, {
    let list = List::alloc_new(-1).map_or(ptr::null_mut(), |l| l as *mut List);
    // SAFETY: caller supplies a readable slice of `len` bytes.
    unsafe {
        let trimmed = if len == 0 {
            0
        } else {
            trim_trailing_newline_len(core::slice::from_raw_parts(s, len), keep)
        };
        crate::value::expression::evaluator::retired::hosts::encode_list_write(list.cast(), s, trimmed);
        list
    }
});
use crate::ffi::libc_ext::strtod;
/// Pure Safe Rust prefix parser for Vim special float literals (`inf`, `-inf`, `nan`, case-insensitive).
#[inline]
pub fn parse_special_float_prefix(bytes: &[u8]) -> Option<(f64, usize)> {
    if bytes.len() >= 3 && bytes[..3].eq_ignore_ascii_case(b"inf") {
        Some((f64::INFINITY, 3))
    } else if bytes.len() >= 4 && bytes[..4].eq_ignore_ascii_case(b"-inf") {
        Some((f64::NEG_INFINITY, 4))
    } else if bytes.len() >= 3 && bytes[..3].eq_ignore_ascii_case(b"nan") {
        Some((f64::NAN, 3))
    } else {
        None
    }
}
expression!(string2float, reovim_string2float, (e, s: *const u8, output: *mut f64) -> usize, {
    // SAFETY: preserve special literal prefixes and strtod's exact consumed endpoint.
    unsafe {
        let bytes = core::ffi::CStr::from_ptr(s.cast()).to_bytes();
        if let Some((val, consumed)) = parse_special_float_prefix(bytes) {
            *output = val;
            return consumed;
        }
        let mut end = ptr::null_mut();
        *output = strtod(s, &mut end);
        end.offset_from(s) as usize
    }
});
expression!(float_op_wrapper, reovim_float_op_wrapper, (_e, args: *mut Value, ret: *mut Value, op: unsafe extern "C" fn(f64) -> f64) -> (), {
    // SAFETY: `args` and `ret` are valid `Value` pointers and `op` is a valid C math function pointer.
    let (arg0, ret_ref) = unsafe { (&*args, &mut *ret) };
    let val = match safe_tv::get_float_checked(arg0) {
        // SAFETY: `op` is a pure C `f64 -> f64` math function pointer from the builtin table.
        Some(f) => unsafe { op(f) },
        None => 0.0,
    };
    safe_tv::set_float(ret_ref, val);
});
#[inline]
fn vim_abs_i64(n: i64, error: bool) -> i64 {
    if error {
        -1
    } else if n > 0 {
        n
    } else {
        n.wrapping_neg()
    }
}
pub fn reovim_f_abs(args: &mut [Value], ret: &mut Value) {
    if let Some(f) = safe_tv::as_float(&args[0]) {
        safe_tv::set_float(ret, f.abs());
    } else {
        let (n, error) = safe_tv::get_number_checked(&args[0]);
        safe_tv::set_number(ret, vim_abs_i64(n, error));
    }
}
pub fn reovim_f_and(args: &mut [Value], ret: &mut Value) {
    let a = safe_tv::get_number(&args[0]);
    let b = safe_tv::get_number(&args[1]);
    safe_tv::set_number(ret, a & b);
}
pub fn reovim_f_or(args: &mut [Value], ret: &mut Value) {
    let a = safe_tv::get_number(&args[0]);
    let b = safe_tv::get_number(&args[1]);
    safe_tv::set_number(ret, a | b);
}
pub fn reovim_f_xor(args: &mut [Value], ret: &mut Value) {
    let a = safe_tv::get_number(&args[0]);
    let b = safe_tv::get_number(&args[1]);
    safe_tv::set_number(ret, a ^ b);
}
pub fn reovim_f_invert(args: &mut [Value], ret: &mut Value) {
    safe_tv::set_number(ret, !safe_tv::get_number(&args[0]));
}
pub fn reovim_f_atan2(args: &mut [Value], ret: &mut Value) {
    let val = match (
        safe_tv::get_float_checked(&args[0]),
        safe_tv::get_float_checked(&args[1]),
    ) {
        (Some(a), Some(b)) => a.atan2(b),
        _ => 0.0,
    };
    safe_tv::set_float(ret, val);
}
pub fn reovim_f_fmod(args: &mut [Value], ret: &mut Value) {
    let val = match (
        safe_tv::get_float_checked(&args[0]),
        safe_tv::get_float_checked(&args[1]),
    ) {
        (Some(a), Some(b)) => a % b,
        _ => 0.0,
    };
    safe_tv::set_float(ret, val);
}
pub fn reovim_f_pow(args: &mut [Value], ret: &mut Value) {
    let val = match (
        safe_tv::get_float_checked(&args[0]),
        safe_tv::get_float_checked(&args[1]),
    ) {
        (Some(a), Some(b)) => a.powf(b),
        _ => 0.0,
    };
    safe_tv::set_float(ret, val);
}
/// Pure Safe Rust saturating `float2nr` conversion matching Neovim's boundary rules.
#[inline]
pub fn vim_float2nr(f: f64) -> i64 {
    if f <= -(i64::MAX as f64) + f64::EPSILON {
        -i64::MAX
    } else if f >= i64::MAX as f64 - f64::EPSILON {
        i64::MAX
    } else {
        f as i64
    }
}
pub fn reovim_f_float2nr(args: &mut [Value], ret: &mut Value) {
    let Some(f) = safe_tv::get_float_checked(&args[0]) else {
        return;
    };
    safe_tv::set_number(ret, vim_float2nr(f));
}
pub fn reovim_f_isinf(args: &mut [Value], ret: &mut Value) {
    if let Some(f) = safe_tv::as_float(&args[0])
        && f.is_infinite()
    {
        safe_tv::set_number(ret, if f > 0.0 { 1 } else { -1 });
    }
}
pub fn reovim_f_isnan(args: &mut [Value], ret: &mut Value) {
    let is_nan = safe_tv::as_float(&args[0]).is_some_and(f64::is_nan);
    safe_tv::set_number(ret, i64::from(is_nan));
}
pub fn reovim_f_empty(args: &mut [Value], ret: &mut Value) {
    safe_tv::set_number(ret, i64::from(safe_tv::is_empty(&args[0])));
}
pub fn reovim_f_len(args: &mut [Value], ret: &mut Value) {
    match safe_tv::value_len(&args[0]) {
        Some(n) => safe_tv::set_number(ret, n),
        None => safe_tv::emit_error(c"E701: Invalid type for len()"),
    }
}
/// Pure Safe Rust mapping from internal `VarType` tag to Vimscript `type()` return code.
#[inline]
pub fn vim_type_code(kind: i32) -> Option<i64> {
    match kind {
        NUMBER => Some(0),
        STRING => Some(1),
        FUNC | PARTIAL => Some(2),
        LIST => Some(3),
        DICT => Some(4),
        FLOAT => Some(5),
        BOOL => Some(6),
        SPECIAL => Some(7),
        BLOB => Some(10),
        _ => None,
    }
}
pub fn reovim_f_type(args: &mut [Value], ret: &mut Value) {
    let code = match vim_type_code(args[0].kind) {
        Some(code) => code,
        None => {
            safe_tv::emit_internal_error(c"f_type(UNKNOWN)");
            -1
        }
    };
    safe_tv::set_number(ret, code);
}
pub fn reovim_f_nr2char(args: &mut [Value], ret: &mut Value) {
    if let Some(arg1) = args.get(1)
        && arg1.kind != UNKNOWN
        && !safe_tv::check_num(arg1)
    {
        return;
    }
    let (n, error) = safe_tv::get_number_checked(&args[0]);
    if error {
        return;
    }
    if n < 0 {
        safe_tv::emit_error(c"E5070: Character number must not be less than zero");
        return;
    }
    if n > i64::from(i32::MAX) {
        safe_tv::emit_arg_error(
            c"E5071: Character number must not be greater than INT_MAX (%i)",
            i32::MAX,
        );
        return;
    }
    let mut buf = [0u8; 7];
    let encoded = safe_tv::encode_utf_char(n as i32, &mut buf);
    safe_tv::set_string_bytes(ret, encoded);
}
pub fn reovim_f_deepcopy(args: &mut [Value], ret: &mut Value) {
    if !safe_tv::check_opt_bool_arg(args, 1) {
        return;
    }
    let noref = args
        .get(1)
        .filter(|v| v.kind != UNKNOWN)
        .map_or(0, safe_tv::get_number);
    safe_tv::deep_copy_into(&mut args[0], ret, true, noref == 0);
}
/// Domain error for Vimscript `range(expr[, max[, stride]])` argument validation.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RangeError {
    ZeroStride,
    StartPastEnd,
}

/// Validated `range()` iteration plan with precomputed allocation capacity.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RangePlan {
    pub start: i64,
    pub end: i64,
    pub stride: i64,
    pub capacity: isize,
}

/// Pure Safe Rust validator and planner for Vimscript `range()`.
#[inline]
pub fn plan_vim_range(start: i64, end: i64, stride: i64) -> Result<RangePlan, RangeError> {
    if stride == 0 {
        return Err(RangeError::ZeroStride);
    }
    let past_end = if stride > 0 {
        end.wrapping_add(1) < start
    } else {
        end.wrapping_sub(1) > start
    };
    if past_end {
        return Err(RangeError::StartPastEnd);
    }
    Ok(RangePlan {
        start,
        end,
        stride,
        capacity: end.wrapping_sub(start).wrapping_div(stride) as isize,
    })
}

pub fn reovim_f_range(args: &mut [Value], ret: &mut Value) {
    let (mut start, mut error) = safe_tv::get_number_checked(&args[0]);
    let end;
    let mut stride = 1;
    if args.get(1).is_none_or(|v| v.kind == UNKNOWN) {
        end = start.wrapping_sub(1);
        start = 0;
    } else {
        let (e_val, e_err) = safe_tv::get_number_checked(&args[1]);
        end = e_val;
        error |= e_err;
        if let Some(arg2) = args.get(2)
            && arg2.kind != UNKNOWN
        {
            let (s_val, s_err) = safe_tv::get_number_checked(arg2);
            stride = s_val;
            error |= s_err;
        }
    }
    if error {
        return;
    }
    let plan = match plan_vim_range(start, end, stride) {
        Ok(plan) => plan,
        Err(RangeError::ZeroStride) => {
            safe_tv::emit_error(c"E726: Stride is zero");
            return;
        }
        Err(RangeError::StartPastEnd) => {
            safe_tv::emit_error(c"E727: Start past end");
            return;
        }
    };
    let mut list = safe_tv::ListOut::alloc_ret(ret, plan.capacity);
    let mut i = plan.start;
    while if plan.stride > 0 {
        i <= plan.end
    } else {
        i >= plan.end
    } {
        list.push_number(i);
        i = i.wrapping_add(plan.stride);
    }
}
#[inline]
pub(crate) fn reovim_non_zero_arg(arg: &Value) -> bool {
    safe_tv::is_non_zero(arg)
}
/// Pure Safe Rust `splitmix32` PRNG step matching Vim's `srand()` seeding step.
#[inline]
pub fn splitmix32_step(state: &mut u32) -> u32 {
    *state = state.wrapping_add(0x9e37_79b9);
    let mut z = *state;
    z = (z ^ (z >> 16)).wrapping_mul(0x85eb_ca6b);
    z = (z ^ (z >> 13)).wrapping_mul(0xc2b2_ae35);
    z ^ (z >> 16)
}
/// Pure Safe Rust `xoshiro128**` PRNG step matching Vim's `rand()`.
#[inline]
pub fn xoshiro128starstar_step(s: &mut [u32; 4]) -> u32 {
    let result = s[1].wrapping_mul(5).rotate_left(7).wrapping_mul(9);
    let t = s[1] << 9;
    s[2] ^= s[0];
    s[3] ^= s[1];
    s[1] ^= s[2];
    s[0] ^= s[3];
    s[2] ^= t;
    s[3] = s[3].rotate_left(11);
    result
}
pub fn reovim_f_srand(args: &mut [Value], ret: &mut Value) {
    let mut list = safe_tv::ListOut::alloc_ret(ret, 4);
    let mut seed = if args.first().is_none_or(|v| v.kind == UNKNOWN) {
        safe_tv::random_seed_u32()
    } else {
        let (n, error) = safe_tv::get_number_checked(&args[0]);
        if error {
            return;
        }
        n as u32
    };
    for _ in 0..4 {
        let n = splitmix32_step(&mut seed);
        list.push_number(i64::from(n));
    }
}
pub(crate) fn flatten_common(
    _e: &ExpressionFrame,
    args: &mut [Value],
    ret: &mut Value,
    make_copy: bool,
) {
    if args[0].kind != LIST {
        safe_tv::emit_string_error(c"E686: Argument of %s must be a List", c"flatten()");
        return;
    }
    let (depth, error) = match args.get(1) {
        Some(arg1) => {
            let (n, err) = safe_tv::get_number_checked(arg1);
            (n as i32, err)
        }
        None => (999999, false),
    };
    if error {
        return;
    }
    if depth < 0 {
        safe_tv::emit_error(c"E900: maxdepth must be non-negative number");
        return;
    }
    if is_null_container(&args[0], LIST) {
        copy_temporary(&args[0], ret);
        return;
    }
    if !make_copy {
        if check_lock_msg(list_lock_val(&args[0]), Some(c"flatten() argument")) {
            return;
        }
        copy_temporary(&args[0], ret);
    }
    let Some(src_list) = TypvalRef::from_ref(&args[0]).as_list_ptr() else {
        copy_temporary(&args[0], ret);
        return;
    };
    // SAFETY: `!is_null_container(&args[0], LIST)` and non-locked when in-place; `list_copy` / `list_flatten` preserve ownership.
    unsafe {
        let l = if make_copy {
            let copied = list_copy(
                ptr::null(),
                src_list,
                false,
                crate::value::expression::evaluator::retired::get_copyID(),
            );
            ret.kind = LIST;
            ret.data.list = copied;
            if copied.is_null() {
                return;
            }
            copied
        } else {
            src_list
        };
        list_flatten(l, ptr::null_mut(), i64::from((*l).len), i64::from(depth));
    }
}
fn count_list(list_val: &Value, needle: &Value, index: i64, ic: bool) -> i64 {
    let Some(iter) = ListIter::from_index(list_val, index as i32) else {
        safe_tv::emit_number_error(list_index_err_fmt(), index);
        return 0;
    };
    iter.filter(|item| values_equal(item, needle, ic)).count() as i64
}
fn count_dict(dict_val: &Value, needle: &Value, ic: bool) -> i64 {
    let mut n = 0;
    for_each_dict(dict_val, |_, item_val| {
        if values_equal(item_val, needle, ic) {
            n += 1;
        }
        true
    });
    n
}
/// Pure Safe Rust non-overlapping byte-slice substring counter.
pub fn count_nonoverlapping_bytes(haystack: &[u8], needle: &[u8]) -> i64 {
    if needle.is_empty() || needle.len() > haystack.len() {
        return 0;
    }
    if needle.len() == 1 {
        let target = needle[0];
        return haystack.iter().filter(|&&b| b == target).count() as i64;
    }
    let mut count = 0i64;
    let mut rest = haystack;
    while let Some(pos) = rest.windows(needle.len()).position(|w| w == needle) {
        count += 1;
        rest = &rest[pos + needle.len()..];
    }
    count
}

#[inline]
fn read_adv_slice(bytes: &mut &[u8]) -> i32 {
    let Some(&first) = bytes.first() else {
        return 0;
    };
    if first < 128 {
        *bytes = &bytes[1..];
        return i32::from(first);
    }
    let k = reovim_base::utf8::lead_length(first);
    if k == 1 || k > bytes.len() {
        return -1;
    }
    let Some((len, c)) = reovim_base::utf8::decode_bounded_slice(&bytes[..k]) else {
        return -1;
    };
    if len == k && (c != i32::from(first) || (c == 0xc3 && bytes[1] == 0x83)) {
        *bytes = &bytes[k..];
        c
    } else {
        -1
    }
}

/// Pure Safe Rust case-insensitive UTF-8 slice equality matching Neovim's `mb_strnicmp(a, b, len) == 0`.
pub fn utf_casefold_prefix_eq(mut a: &[u8], mut b: &[u8]) -> bool {
    let (ca, cb) = loop {
        let ca = read_adv_slice(&mut a);
        let cb = read_adv_slice(&mut b);
        if ca <= 0 || cb <= 0 {
            break (ca, cb);
        }
        if ca != cb
            && reovim_base::utf8proc::fold_single(ca) != reovim_base::utf8proc::fold_single(cb)
        {
            return false;
        }
    };
    if ca == 0 || cb == 0 {
        return ca == cb;
    }
    let mut buf_a = [0u8; 6];
    let mut buf_b = [0u8; 6];
    let rem_a = if ca != -1 && cb == -1 {
        let len = reovim_base::unicode::char2bytes_slice(
            reovim_base::utf8proc::fold_single(ca),
            &mut buf_a,
        );
        &buf_a[..len]
    } else {
        a
    };
    let rem_b = if cb != -1 && ca == -1 {
        let len = reovim_base::unicode::char2bytes_slice(
            reovim_base::utf8proc::fold_single(cb),
            &mut buf_b,
        );
        &buf_b[..len]
    } else {
        b
    };
    #[inline]
    fn trim_at_nul(s: &[u8]) -> &[u8] {
        let end = s.iter().position(|&x| x == 0).unwrap_or(s.len());
        &s[..end]
    }
    trim_at_nul(rem_a) == trim_at_nul(rem_b)
}

fn count_string(haystack: &CStr, needle: &CStr, ic: bool) -> i64 {
    let nbytes = needle.to_bytes();
    if haystack.is_empty() || nbytes.is_empty() {
        return 0;
    }
    if !ic {
        return count_nonoverlapping_bytes(haystack.to_bytes(), nbytes);
    }
    let mut rest = haystack.to_bytes_with_nul();
    let mut count = 0i64;
    while rest.first().copied().unwrap_or(0) != 0 {
        let matched =
            rest.len() > nbytes.len() && utf_casefold_prefix_eq(&rest[..nbytes.len()], nbytes);
        if matched {
            count += 1;
            rest = &rest[nbytes.len()..];
        } else {
            rest = &rest[cluster_len_cstr(rest)..];
        }
    }
    count
}
fn reovim_f_count(args: &mut [Value], ret: &mut Value) {
    let mut n = 0;
    let (ic, error) = match args.get(2) {
        Some(arg2) if arg2.kind != UNKNOWN => {
            let (v, err) = safe_tv::get_number_checked(arg2);
            (v as i32, err)
        }
        _ => (0, false),
    };
    if !error {
        match args[0].kind {
            STRING => {
                let mut buf = [0u8; 65];
                if let Some(needle) = safe_tv::get_string_buf(&args[1], &mut buf) {
                    n = count_string(safe_tv::get_string(&args[0]), needle, ic != 0);
                }
            }
            LIST => {
                let (index, idx_err) = match (args.get(2), args.get(3)) {
                    (Some(a2), Some(a3)) if a2.kind != UNKNOWN && a3.kind != UNKNOWN => {
                        safe_tv::get_number_checked(a3)
                    }
                    _ => (0, false),
                };
                if !idx_err {
                    n = count_list(&args[0], &args[1], index, ic != 0);
                }
            }
            DICT => {
                if !is_null_container(&args[0], DICT) {
                    if args.get(2).is_some_and(|v| v.kind != UNKNOWN)
                        && args.get(3).is_some_and(|v| v.kind != UNKNOWN)
                    {
                        safe_tv::emit_error(c"E474: Invalid argument");
                    } else {
                        n = count_dict(&args[0], &args[1], ic != 0);
                    }
                }
            }
            _ => safe_tv::emit_string_error(
                c"E706: Argument of %s must be a List, String or Dictionary",
                c"count()",
            ),
        }
    }
    safe_tv::set_number(ret, n);
}
pub(crate) fn max_min(_e: &ExpressionFrame, tv: &Value, ret: &mut Value, maximum: bool) {
    safe_tv::set_number(ret, 0);
    let mut n = if maximum { i64::MIN } else { i64::MAX };
    let mut has_value = false;
    let mut error = false;
    let mut visit = |value: &Value| {
        let (i, err) = safe_tv::get_number_checked(value);
        if err {
            error = true;
            return false;
        }
        has_value = true;
        if if maximum { i > n } else { i < n } {
            n = i;
        }
        true
    };
    match tv.kind {
        LIST => {
            for item in ListIter::from_val(tv) {
                if !visit(item) {
                    break;
                }
            }
        }
        DICT => for_each_dict(tv, |_, value| visit(value)),
        _ => {
            safe_tv::emit_string_error(
                c"E712: Argument of %s must be a List or Dictionary",
                if maximum { c"max()" } else { c"min()" },
            );
            return;
        }
    }
    if !error && has_value {
        safe_tv::set_number(ret, n);
    }
}
#[inline]
fn dict2list_entries<const WHAT: i32>(dict_val: &Value, list: &mut crate::value::ListMut<'_>) {
    for_each_dict(dict_val, |key, value| {
        match WHAT {
            0 => list.append_bytes(key.to_bytes()),
            1 => list_append_val(list, value),
            2 => {
                if let Some(mut inner) = list.append_new_list(2) {
                    inner.append_bytes(key.to_bytes());
                    list_append_val(&mut inner, value);
                }
            }
            _ => unreachable!(),
        }
        true
    });
}
fn tv_dict2list_impl(args: &[Value], ret: &mut Value, what: i32) {
    let mut out = crate::value::ValueMut::from_value(ret);
    if !safe_tv::check_dict_arg(args, 0) {
        let _ = out.alloc_list(0);
        return;
    }
    let len = safe_tv::value_len(&args[0]).unwrap_or(0) as isize;
    let Some(mut list) = out.alloc_list(len) else {
        return;
    };
    if is_null_container(&args[0], DICT) {
        return;
    }
    match what {
        0 => dict2list_entries::<0>(&args[0], &mut list),
        1 => dict2list_entries::<1>(&args[0], &mut list),
        2 => dict2list_entries::<2>(&args[0], &mut list),
        _ => dict2list_entries::<-1>(&args[0], &mut list),
    }
}
expression!(tv_dict2list, reovim_tv_dict2list, (_e, args: *mut Value, ret: *mut Value, what: i32) -> (), {
    // SAFETY: `args` is `UNKNOWN`-terminated and `ret` is writable per C caller contract.
    let (args_slice, ret_ref) = unsafe { (safe_tv::argvars_slice_mut(args), &mut *ret) };
    tv_dict2list_impl(args_slice, ret_ref, what);
});
fn tv_list2items(list_val: &Value, ret: &mut Value) {
    let cap = safe_tv::value_len(list_val).unwrap_or(0) as isize;
    let mut out = crate::value::ValueMut::from_value(ret);
    let Some(mut list) = out.alloc_list(cap) else {
        return;
    };
    for (index, val) in ListIter::from_val(list_val).enumerate() {
        if let Some(mut pair) = list.append_new_list(2) {
            pair.append_number(index as i64);
            list_append_val(&mut pair, val);
        }
    }
}
fn tv_blob2items(blob_val: &Value, ret: &mut Value) {
    let bytes = blob_bytes(blob_val);
    let mut out = crate::value::ValueMut::from_value(ret);
    let Some(mut list) = out.alloc_list(bytes.len() as isize) else {
        return;
    };
    for (i, &byte) in bytes.iter().enumerate() {
        if let Some(mut pair) = list.append_new_list(2) {
            pair.append_number(i as i64);
            pair.append_number(i64::from(byte));
        }
    }
}
fn tv_string2items(str_val: &Value, ret: &mut Value) {
    let mut out = crate::value::ValueMut::from_value(ret);
    let Some(mut list) = out.alloc_list(-1) else {
        return;
    };
    let cstr = safe_tv::get_string(str_val);
    if cstr.is_empty() {
        return;
    }
    let mut rest = cstr.to_bytes_with_nul();
    let mut index = 0i64;
    while rest.first().copied().unwrap_or(0) != 0 {
        let len = cluster_len_cstr(rest);
        if len == 0 {
            break;
        }
        if let Some(mut pair) = list.append_new_list(2) {
            pair.append_number(index);
            pair.append_bytes(&rest[..len]);
        }
        index += 1;
        rest = &rest[len..];
    }
}
pub fn reovim_f_has_key(args: &mut [Value], ret: &mut Value) {
    if !safe_tv::check_dict_arg(args, 0) {
        return;
    }
    let Some(key_val) = args.get(1) else {
        return;
    };
    safe_tv::set_number(ret, i64::from(safe_tv::dict_has_key(&args[0], key_val)));
}
pub fn reovim_f_items(args: &mut [Value], ret: &mut Value) {
    match args.first().map_or(UNKNOWN, |v| v.kind) {
        STRING => tv_string2items(&args[0], ret),
        LIST => tv_list2items(&args[0], ret),
        BLOB => tv_blob2items(&args[0], ret),
        DICT => tv_dict2list_impl(args, ret, 2),
        _ => safe_tv::emit_arg_error(
            c"E1225: List, Dictionary, Blob or String required for argument %d",
            1,
        ),
    }
}
pub fn reovim_f_list2str(args: &mut [Value], ret: &mut Value) {
    ValueMut::from_value(ret).set_empty_string();
    let Some(bytes) = safe_tv::list_codepoints_to_bytes(&args[0]) else {
        safe_tv::emit_error(c"E474: Invalid argument");
        return;
    };
    if !bytes.is_empty() || !safe_tv::is_empty(&args[0]) {
        safe_tv::set_string_bytes(ret, &bytes);
    } else if !is_null_container(&args[0], LIST) {
        // Preserve C behavior: empty non-null list returns allocated empty string, NULL list returns NULL.
        safe_tv::set_string_bytes(ret, &[]);
    }
}
pub fn reovim_f_index(args: &mut [Value], ret: &mut Value) {
    safe_tv::set_number(ret, -1);
    if args[0].kind == BLOB {
        let start_raw = match args.get(2) {
            Some(arg2) if arg2.kind != UNKNOWN => {
                let (n, error) = safe_tv::get_number_checked(arg2);
                if error {
                    return;
                }
                i64::from(n as i32)
            }
            _ => 0,
        };
        let bytes = blob_bytes(&args[0]);
        let start = resolve_blob_start_index(bytes.len() as i32, start_raw) as usize;
        if start >= bytes.len() {
            return;
        }
        for (i, &byte) in bytes.iter().enumerate().skip(start) {
            let tv = Value::from_scalar(crate::value::ScalarSnapshot::Number(i64::from(byte)), 0);
            if values_equal(&tv, &args[1], false) {
                safe_tv::set_number(ret, i as i64);
                return;
            }
        }
        return;
    }
    if args[0].kind != LIST {
        safe_tv::emit_error(c"E897: List or Blob required");
        return;
    }
    if is_null_container(&args[0], LIST) {
        return;
    }
    let mut idx = 0i32;
    let mut ic = false;
    if let Some(arg2) = args.get(2)
        && arg2.kind != UNKNOWN
    {
        let (raw_idx, mut error) = safe_tv::get_number_checked(arg2);
        let len = safe_tv::value_len(&args[0]).unwrap_or(0) as i32;
        let resolved = resolve_list_start_index(len, raw_idx as i32);
        if let Some(arg3) = args.get(3)
            && arg3.kind != UNKNOWN
        {
            let (ic_val, ic_err) = safe_tv::get_number_checked(arg3);
            ic = ic_val != 0;
            error |= ic_err;
        }
        if error {
            return;
        }
        let Some(valid) = resolved else {
            return;
        };
        idx = valid;
    }
    let Some(iter) = ListIter::from_index(&args[0], idx) else {
        return;
    };
    for item_val in iter {
        if values_equal(item_val, &args[1], ic) {
            safe_tv::set_number(ret, i64::from(idx));
            break;
        }
        idx = idx.wrapping_add(1);
    }
}
pub fn reovim_f_repeat(args: &mut [Value], ret: &mut Value) {
    let (n, _error) = safe_tv::get_number_checked(&args[1]);
    match args[0].kind {
        LIST => {
            let item_len = safe_tv::value_len(&args[0]).unwrap_or(0);
            let cap = if n > 0 {
                n.wrapping_mul(item_len) as isize
            } else {
                0
            };
            let mut out = crate::value::ValueMut::from_value(ret);
            let Some(mut list) = out.alloc_list(cap) else {
                return;
            };
            for _ in 0..n.max(0) {
                for item in ListIter::from_val(&args[0]) {
                    list_append_val(&mut list, item);
                }
            }
        }
        BLOB => {
            let src = blob_bytes(&args[0]);
            let dest = ret.alloc_blob();
            let Some(len) = repeat_blob_byte_len(src.len(), n) else {
                return;
            };
            // SAFETY: `args[0].kind == BLOB`; `dest` is freshly allocated and populated within `len`.
            unsafe {
                garray::grow(ptr::addr_of_mut!(dest.array), len);
                dest.array.len = len;
                if src.iter().all(|&b| b == 0) {
                    return;
                }
                let count = n as usize;
                if src.len().checked_mul(count) == Some(len as usize) {
                    fill_repeated_bytes(src, count, blob_bytes_mut(dest));
                } else {
                    let slen = src.len() as i32;
                    for i in 0..n {
                        blob_set_range(
                            dest,
                            i64::from((i as i32).wrapping_mul(slen)),
                            i64::from(
                                (i as i32)
                                    .wrapping_add(1)
                                    .wrapping_mul(slen)
                                    .wrapping_sub(1),
                            ),
                            &args[0],
                        );
                    }
                }
            }
        }
        _ => {
            ValueMut::from_value(ret).set_empty_string();
            if n <= 0 {
                return;
            }
            let mut buf = [0u8; 65];
            let src_bytes =
                safe_tv::get_string_buf(&args[0], &mut buf).map_or(&[][..], CStr::to_bytes);
            if src_bytes.is_empty() {
                return;
            }
            let count = n as usize;
            let Some(len) = src_bytes.len().checked_mul(count) else {
                return;
            };
            let mut out = vec![0u8; len];
            fill_repeated_bytes(src_bytes, count, &mut out);
            safe_tv::set_string_bytes(ret, &out);
        }
    }
}
fn tv_list_remove_impl(args: &[Value], ret: &mut Value, message: &CStr) {
    if check_lock_msg(list_lock_val(&args[0]), Some(message)) {
        return;
    }
    let (idx, error) = safe_tv::get_number_checked(&args[1]);
    if error {
        return;
    }
    let end = match args.get(2) {
        Some(arg2) if arg2.kind != UNKNOWN => {
            let (end_val, end_err) = safe_tv::get_number_checked(arg2);
            if end_err {
                return;
            }
            Some(end_val)
        }
        _ => None,
    };
    let Some(l) = TypvalRef::from_ref(&args[0]).as_list_ptr() else {
        safe_tv::emit_number_error(list_index_err_fmt(), idx);
        return;
    };
    // SAFETY: `args[0]` is a non-null `LIST`; transfers removed node or range ownership to `ret`.
    unsafe {
        let item = list_find(l, idx as i32);
        if item.is_null() {
            safe_tv::emit_number_error(list_index_err_fmt(), idx);
            return;
        }
        let Some(end_idx) = end else {
            list_drop(l, item, item);
            *ret = (*item).value;
            crate::allocation::xfree(item.cast());
            return;
        };
        let last = list_find(l, end_idx as i32);
        if last.is_null() {
            safe_tv::emit_number_error(list_index_err_fmt(), end_idx);
            return;
        }
        let mut count = 0;
        let mut current = item;
        while !current.is_null() {
            count += 1;
            if current == last {
                break;
            }
            current = (*current).next;
        }
        if current.is_null() {
            safe_tv::emit_error(c"E16: Invalid range");
        } else {
            let target = list_alloc_ret(ret, count as isize);
            list_move(l, item, last, target, count);
        }
    }
}
/// # Safety
/// `args` is `UNKNOWN`-terminated, `ret` is writable, and `message` is a valid C string.
pub unsafe extern "C" fn reovim_tv_list_remove(
    args: *mut Value,
    ret: *mut Value,
    message: *const u8,
) {
    // SAFETY: `args` is `UNKNOWN`-terminated, `ret` is writable, and `message` is a valid C string.
    let (args_slice, ret_ref, msg) = unsafe {
        (
            safe_tv::argvars_slice_mut(args),
            &mut *ret,
            CStr::from_ptr(message.cast()),
        )
    };
    tv_list_remove_impl(args_slice, ret_ref, msg);
}
fn extend_list(args: &[Value], message: &CStr, is_new: bool, ret: &mut Value) {
    if !is_new && check_lock_msg(list_lock_val(&args[0]), Some(message)) {
        return;
    }
    let Some(src_one) = TypvalRef::from_ref(&args[0]).as_list_ptr() else {
        return;
    };
    let two = TypvalRef::from_ref(&args[1])
        .as_list_ptr()
        .unwrap_or(ptr::null_mut());
    // SAFETY: `args[0]` and `args[1]` are `LIST`s; new-copy failure/index error cleanup preserves refcounts.
    unsafe {
        let mut one = src_one;
        if is_new {
            one = list_copy(
                ptr::null(),
                one,
                false,
                crate::value::expression::evaluator::retired::get_copyID(),
            );
            if one.is_null() {
                return;
            }
        }
        let mut item = ptr::null_mut();
        let mut error = false;
        if let Some(arg2) = args.get(2)
            && arg2.kind != UNKNOWN
        {
            let (before_raw, err) = safe_tv::get_number_checked(arg2);
            error = err;
            let before = before_raw as i32;
            if !error && before != list_len(one) {
                item = list_find(one, before);
                if item.is_null() {
                    safe_tv::emit_number_error(list_index_err_fmt(), i64::from(before));
                    error = true;
                }
            }
        }
        if error {
            if is_new {
                list_unref(one);
            }
            return;
        }
        list_extend(one, two, item);
        if is_new {
            *ret = Value {
                kind: LIST,
                lock: 0,
                data: Payload { list: one },
            };
        } else {
            copy_temporary(&args[0], ret);
        }
    }
}
#[inline]
fn parse_dict_extend_action<'a>(args: &'a [Value], buf: &'a mut [u8; 65]) -> Option<&'a CStr> {
    match args.get(2) {
        Some(arg2) if arg2.kind != UNKNOWN => {
            let s = safe_tv::get_string_buf(arg2, buf)?;
            if !is_valid_dict_extend_action(s.to_bytes()) {
                safe_tv::emit_string_error(c"E475: Invalid argument: %s", s);
                return None;
            }
            Some(s)
        }
        _ => Some(c"force"),
    }
}
fn extend_dict(args: &[Value], message: &CStr, is_new: bool, ret: &mut Value) {
    if is_null_container(&args[0], DICT) {
        assert!(check_lock_msg(2, Some(message)));
        return;
    }
    if is_null_container(&args[1], DICT) {
        copy_temporary(&args[0], ret);
        return;
    }
    if !is_new && check_lock_msg(dict_lock_val(&args[0]), Some(message)) {
        return;
    }
    let (Some(src_one), Some(two)) = (
        TypvalRef::from_ref(&args[0]).as_dict_ptr(),
        TypvalRef::from_ref(&args[1]).as_dict_ptr(),
    ) else {
        return;
    };
    // SAFETY: `args[0]` and `args[1]` are non-null `DICT`s; `action` stays live across `dict_extend`.
    unsafe {
        let mut one = src_one;
        if is_new {
            one = dict_copy(
                ptr::null(),
                one,
                false,
                crate::value::expression::evaluator::retired::get_copyID(),
            );
            if one.is_null() {
                return;
            }
        }
        let mut buf = [0u8; 65];
        let Some(action_cstr) = parse_dict_extend_action(args, &mut buf) else {
            if is_new {
                dict_unref(one);
            }
            return;
        };
        dict_extend(one, two, action_cstr.as_ptr().cast());
        if is_new {
            *ret = Value {
                kind: DICT,
                lock: 0,
                data: Payload { dict: one },
            };
        } else {
            copy_temporary(&args[0], ret);
        }
    }
}
fn reovim_extend(args: &mut [Value], ret: &mut Value, message: &CStr, is_new: bool) {
    if args[0].kind == LIST && args[1].kind == LIST {
        extend_list(args, message, is_new, ret);
    } else if args[0].kind == DICT && args[1].kind == DICT {
        extend_dict(args, message, is_new, ret);
    } else {
        safe_tv::emit_string_error(
            c"E712: Argument of %s must be a List or Dictionary",
            if is_new { c"extendnew()" } else { c"extend()" },
        );
    }
}
fn reovim_f_add(args: &mut [Value], ret: &mut Value) {
    safe_tv::set_number(ret, 1);
    let message = c"add() argument";
    match args[0].kind {
        LIST => {
            if !check_lock_msg(list_lock_val(&args[0]), Some(message))
                && list_insert_at(&args[0], &args[1], None)
            {
                copy_temporary(&args[0], ret);
            }
        }
        BLOB => {
            let mut appended = false;
            with_blob_mut(&args[0], |b| {
                if !check_lock_msg(b.lock, Some(message)) {
                    let (n, error) = safe_tv::get_number_checked(&args[1]);
                    if !error {
                        blob_insert_byte_at(b, b.array.len.max(0) as usize, n as u8);
                        appended = true;
                    }
                }
            });
            if appended {
                copy_temporary(&args[0], ret);
            }
        }
        _ => safe_tv::emit_error(c"E897: List or Blob required"),
    }
}
fn reovim_f_insert(args: &mut [Value], ret: &mut Value) {
    let message = c"insert() argument";
    if args[0].kind == BLOB {
        let mut inserted = false;
        with_blob_mut(&args[0], |b| {
            if check_lock_msg(b.lock, Some(message)) {
                return;
            }
            let len = b.array.len;
            let before = match args.get(2) {
                Some(arg2) if arg2.kind != UNKNOWN => {
                    let (pos, error) = safe_tv::get_number_checked(arg2);
                    if error {
                        return;
                    }
                    let pos = pos as i32;
                    if pos < 0 || pos > len {
                        emit_invalid_arg_val(arg2);
                        return;
                    }
                    pos
                }
                _ => 0,
            };
            let (n, error) = safe_tv::get_number_checked(&args[1]);
            if error {
                return;
            }
            if !(0..=255).contains(&(n as i32)) {
                emit_invalid_arg_val(&args[1]);
                return;
            }
            blob_insert_byte_at(b, before as usize, n as u8);
            inserted = true;
        });
        if inserted {
            copy_temporary(&args[0], ret);
        }
    } else if args[0].kind != LIST {
        safe_tv::emit_string_error(c"E899: Argument of %s must be a List or Blob", c"insert()");
    } else {
        if check_lock_msg(list_lock_val(&args[0]), Some(message)) {
            return;
        }
        let before = match args.get(2) {
            Some(arg2) if arg2.kind != UNKNOWN => {
                let (b, error) = safe_tv::get_number_checked(arg2);
                if error {
                    return;
                }
                b
            }
            _ => 0,
        };
        if !list_insert_at(&args[0], &args[1], Some(before)) {
            safe_tv::emit_number_error(list_index_err_fmt(), before);
            return;
        }
        copy_temporary(&args[0], ret);
    }
}
fn reovim_f_reverse(args: &mut [Value], ret: &mut Value) {
    if !check_arg_string_or_list_or_blob(args, 0) {
        return;
    }
    match args[0].kind {
        BLOB => {
            with_blob_mut(&args[0], |b| blob_bytes_mut(b).reverse());
            copy_temporary(&args[0], ret);
        }
        STRING => {
            if is_null_container(&args[0], STRING) {
                ValueMut::from_value(ret).set_empty_string();
            } else {
                let src = safe_tv::get_string(&args[0]).to_bytes();
                let mut dst = vec![0u8; src.len() + 1];
                reovim_base::text_unicode::reverse_clusters_into(
                    src,
                    &mut dst,
                    crate::value::mbyte::arabic_shaping(),
                    |a, b, state| reovim_base::utf8proc::grapheme_break_stateful(a, b, Some(state)),
                );
                safe_tv::set_string_bytes(ret, &dst[..src.len()]);
            }
        }
        LIST => {
            if !check_lock_msg(list_lock_val(&args[0]), Some(c"reverse() argument")) {
                if let Some(l) = TypvalRef::from_ref(&args[0]).as_list_ptr() {
                    // SAFETY: `args[0]` is a non-locked non-null `LIST`; reverses in-place.
                    unsafe { list_reverse(l) };
                }
                copy_temporary(&args[0], ret);
            }
        }
        _ => unreachable!(),
    }
}
/// Flat byte buffer and spans of echo-formatted list elements.
struct JoinParts {
    buf: Vec<u8>,
    spans: Vec<(usize, usize)>,
}

/// Typed borrowed view over `Callback`'s union payload.
enum CallbackView<'a> {
    None,
    Func(&'a CStr),
    Partial(*mut Partial),
    Lua(i32),
    Script(crate::script::ScriptEngine, i32),
}

#[inline]
fn callback_view(cb: &Callback) -> CallbackView<'_> {
    // SAFETY: `cb.kind` discriminates the active union member of `cb.data`.
    unsafe {
        match CallbackKind::from_raw(cb.kind) {
            Some(CallbackKind::None) => CallbackView::None,
            Some(CallbackKind::Func) => CallbackView::Func(CStr::from_ptr(cb.data.pointer.cast())),
            Some(CallbackKind::Partial) => CallbackView::Partial(cb.data.pointer.cast()),
            Some(CallbackKind::Lua) => CallbackView::Lua(cb.data.lua_ref),
            Some(CallbackKind::Script4 | CallbackKind::Script5) => CallbackView::Script(
                crate::script::ScriptEngine::from_callback_kind(cb.kind).expect("script kind"),
                cb.data.lua_ref,
            ),
            None => unreachable!(),
        }
    }
}

fn callback_equal(one: &Callback, two: &Callback) -> bool {
    if one.kind != two.kind {
        return false;
    }
    match (callback_view(one), callback_view(two)) {
        (CallbackView::None, CallbackView::None) => true,
        (CallbackView::Func(a), CallbackView::Func(b)) => a == b,
        (CallbackView::Partial(a), CallbackView::Partial(b)) => a == b,
        (CallbackView::Lua(a), CallbackView::Lua(b)) => a == b,
        (CallbackView::Script(_, a), CallbackView::Script(_, b)) => a == b,
        _ => false,
    }
}

expression!(tv_callback_equal, reovim_tv_callback_equal, (_e, one: *const Callback, two: *const Callback) -> bool, {
    // SAFETY: caller passes valid `Callback` pointers.
    let (one_ref, two_ref) = unsafe { (&*one, &*two) };
    callback_equal(one_ref, two_ref)
});
expression!(callback_free, reovim_callback_free, (_e, cb: *mut Callback) -> (), {
    // SAFETY: release the active reference once, then clear kind and the pointer union member as in C.
    unsafe {
        match CallbackKind::from_raw((*cb).kind) {
            Some(CallbackKind::Func) => {
                (crate::value::typval_retired::reovim_value_func_unref)((*cb).data.pointer.cast());
                crate::allocation::xfree((*cb).data.pointer);
            }
            Some(CallbackKind::Partial) => {
                (crate::value::typval_retired::reovim_value_partial_unref)((*cb).data.pointer);
            }
            Some(CallbackKind::Lua) => {
                (crate::value::typval_retired::reovim_value_clear_lua)(ptr::addr_of_mut!(
                    (*cb).data.lua_ref
                ));
            }
            Some(CallbackKind::Script5) => {
                crate::script::free_ref(
                    crate::script::ScriptEngine::from_callback_kind((*cb).kind)
                        .expect("script kind"),
                    (*cb).data.lua_ref,
                );
            }
            _ => {}
        }
        (*cb).kind = CallbackKind::None as i32;
        (*cb).data.pointer = ptr::null_mut();
    }
});
expression!(callback_copy, reovim_callback_copy, (_e, dest: *mut Callback, src: *mut Callback) -> (), {
    // SAFETY: read/write only the active union member, retaining partial/function/Lua reference ownership.
    unsafe {
        (*dest).kind = (*src).kind;
        match callback_view(&*src) {
            CallbackView::Partial(p) => {
                (*dest).data.pointer = p.cast();
                (*p).refs += 1;
            }
            CallbackView::Func(s) => {
                (*dest).data.pointer = duplicate_bytes(s.to_bytes()).cast();
                (crate::value::typval_retired::reovim_value_func_ref)(s.as_ptr().cast_mut().cast());
            }
            CallbackView::Lua(r) => {
                (*dest).data.lua_ref =
                    crate::value::expression::evaluator::retired::hosts::api_new_luaref(r);
            }
            CallbackView::Script(engine, r) => {
                (*dest).data.lua_ref = crate::script::copy_ref(engine, r);
            }
            CallbackView::None => (*dest).data.pointer = ptr::null_mut(),
        }
    }
});
expression!(callback_put, reovim_callback_put, (_e, cb: *mut Callback, tv: *mut Value) -> (), {
    // SAFETY: output lock is deliberately preserved; only the selected active payload is written.
    unsafe {
        match callback_view(&*cb) {
            CallbackView::Partial(p) => {
                (*tv).kind = PARTIAL;
                (*tv).data.pointer = p.cast();
                (*p).refs += 1;
            }
            CallbackView::Func(s) => {
                (*tv).kind = FUNC;
                (*tv).data.string = duplicate_bytes(s.to_bytes());
                (crate::value::typval_retired::reovim_value_func_ref)(s.as_ptr().cast_mut().cast());
            }
            _ => {
                (*tv).kind = SPECIAL;
                (*tv).data.small = 0;
            }
        }
    }
});
expression!(callback_to_string, reovim_callback_to_string, (_e, cb: *mut Callback, arena: *mut c_void) -> *mut u8, {
    // SAFETY: formats `cb`'s active payload into `arena` or `xmalloc` buffer with trailing NUL.
    unsafe {
        match callback_view(&*cb) {
            CallbackView::Lua(r) => {
                crate::value::expression::evaluator::retired::hosts::nlua_funcref_str(r, arena)
            }
            CallbackView::Script(engine, r) => {
                let label = engine.label(r);
                let out =
                    crate::allocation::reovim_arena_alloc(arena.cast(), label.len() + 1, false)
                        .cast::<u8>();
                let dst = core::slice::from_raw_parts_mut(out, label.len() + 1);
                dst[..label.len()].copy_from_slice(label.as_bytes());
                dst[label.len()] = 0;
                out
            }
            view => {
                let msg = crate::allocation::xmalloc(101).cast::<u8>();
                *msg.add(100) = 0;
                match view {
                    CallbackView::Func(s) => {
                        crate::value::expression::evaluator::retired::hosts::reovim_expression_callback_format(
                            msg,
                            100,
                            c"<vim function: %s>".as_ptr().cast(),
                            s.as_ptr().cast(),
                        );
                    }
                    CallbackView::Partial(p) => {
                        crate::value::expression::evaluator::retired::hosts::reovim_expression_callback_format(
                            msg,
                            100,
                            c"<vim partial: %s>".as_ptr().cast(),
                            (*p).name,
                        );
                    }
                    _ => *msg = 0,
                }
                msg
            }
        }
    }
});
expression!(tv_dict_watcher_add, reovim_tv_dict_watcher_add, (_e, d: *mut Dict, pattern: *const u8, len: usize, cb: *const Callback) -> (), {
    // SAFETY: callback bytes transfer ownership to an allocated watcher linked at the existing queue tail.
    unsafe {
        if d.is_null() {
            return;
        }
        let w = crate::allocation::xmalloc(size_of::<DictWatcher>()).cast::<DictWatcher>();
        ptr::copy_nonoverlapping(cb, ptr::addr_of_mut!((*w).callback), 1);
        (*w).pattern = duplicate(pattern, len);
        (*w).len = len;
        (*w).busy = false;
        (*w).needs_free = false;
        let head = ptr::addr_of_mut!((*d).watchers);
        let node = ptr::addr_of_mut!((*w).node);
        let tail = (*head).prev;
        (*node).prev = tail;
        (*node).next = head;
        (*tail).next = node;
        (*head).prev = node;
    }
});
expression!(tv_dict_watcher_free, reovim_tv_dict_watcher_free, (e, w: *mut DictWatcher) -> (), {
    // SAFETY: detached owned watcher releases callback, pattern, then its allocation once.
    unsafe {
        callback_free(e, ptr::addr_of_mut!((*w).callback));
        crate::allocation::xfree((*w).pattern.cast());
        crate::allocation::xfree(w.cast());
    }
});
fn tv_dict_watcher_matches(w: &DictWatcher, key: &CStr) -> bool {
    let pattern = if w.len == 0 {
        &[]
    } else {
        // SAFETY: `w.pattern` is valid for `w.len` bytes.
        unsafe { core::slice::from_raw_parts(w.pattern, w.len) }
    };
    dict_watcher_pattern_matches(pattern, key.to_bytes())
}
#[inline]
fn watcher(node: *mut Queue) -> *mut DictWatcher {
    node.cast::<u8>()
        .wrapping_sub(offset_of!(DictWatcher, node))
        .cast()
}
#[inline]
unsafe fn unlink(node: *mut Queue) {
    // SAFETY: queue neighbors remain live until the detached allocation is freed.
    unsafe {
        let next = (*node).next;
        let prev = (*node).prev;
        (*next).prev = prev;
        (*prev).next = next;
    }
}
expression!(tv_dict_watcher_remove, reovim_tv_dict_watcher_remove, (e, d: *mut Dict, pattern: *const u8, len: usize, cb: *const Callback) -> bool, {
    // SAFETY: traversal tracks earlier busy watchers and defers freeing when the queue is busy.
    unsafe {
        if d.is_null() {
            return false;
        }
        let pat = if len == 0 {
            &[]
        } else {
            core::slice::from_raw_parts(pattern, len)
        };
        let head = ptr::addr_of_mut!((*d).watchers);
        let mut node = (*head).next;
        let mut busy = false;
        while node != head {
            let w = watcher(node);
            busy |= (*w).busy;
            let w_pat = if (*w).len == 0 {
                &[]
            } else {
                core::slice::from_raw_parts((*w).pattern, (*w).len)
            };
            if callback_equal(&(*w).callback, &*cb) && w_pat == pat {
                if busy {
                    (*w).needs_free = true;
                } else {
                    unlink(node);
                    tv_dict_watcher_free(e, w);
                }
                return true;
            }
            node = (*node).next;
        }
        false
    }
});
expression!(tv_dict_watcher_notify, reovim_tv_dict_watcher_notify, (e, d: *mut Dict, key: *const u8, new_value: *mut Value, old_value: *mut Value) -> (), {
    // SAFETY: retains dictionary during callbacks; `key` is NUL-terminated; queue iteration saves `next` before callbacks.
    unsafe {
        let key_cstr = CStr::from_ptr(key.cast());
        let Some(mut owned_data) = crate::value::DictMut::alloc_owned() else {
            return;
        };
        let data = owned_data.as_ptr();
        if let Some(mut data_mut) = reovim_features::safe_facade::DictMut::from_mut_ptr(data) {
            if let Some(nv) = new_value.as_ref() {
                data_mut.add_tv("new", nv);
            }
            if let Some(ov) = old_value.as_ref()
                && ov.kind != UNKNOWN
            {
                data_mut.add_tv("old", ov);
            }
        }
        let mut key_val = empty_value();
        ValueMut::from_value(&mut key_val).set_bytes(key_cstr.to_bytes());
        let mut args = [
            Value {
                kind: DICT,
                lock: 0,
                data: Payload { dict: d },
            },
            key_val,
            Value {
                kind: DICT,
                lock: 0,
                data: Payload { dict: data },
            },
        ];
        (*d).refs += 1;
        let head = ptr::addr_of_mut!((*d).watchers);
        let mut node = (*head).next;
        let mut any_free = false;
        while node != head {
            let next = (*node).next;
            let w = watcher(node);
            if !(*w).busy && tv_dict_watcher_matches(&*w, key_cstr) {
                let mut ret = empty_value();
                (*w).busy = true;
                crate::value::expression::evaluator::retired::callback_call(
                    ptr::addr_of_mut!((*w).callback).cast(),
                    3,
                    args.as_mut_ptr().cast(),
                    (&raw mut ret).cast(),
                );
                (*w).busy = false;
                clear_val(&mut ret);
                any_free |= (*w).needs_free;
            }
            node = next;
        }
        if any_free {
            node = (*head).next;
            while node != head {
                let next = (*node).next;
                let w = watcher(node);
                if (*w).needs_free {
                    unlink(node);
                    tv_dict_watcher_free(e, w);
                }
                node = next;
            }
        }
        dict_unref(d);
        clear_val(&mut args[1]);
        clear_val(&mut args[2]);
    }
});
fn tv_dict_remove_impl(args: &[Value], ret: &mut Value, message: &CStr) {
    if args.get(2).is_some_and(|v| v.kind != UNKNOWN) {
        safe_tv::emit_string_error(c"E118: Too many arguments for function: %s", c"remove()");
        return;
    }
    if is_null_container(&args[0], DICT) || check_lock_msg(dict_lock_val(&args[0]), Some(message)) {
        return;
    }
    let mut buf = [0u8; 65];
    let Some(key) = safe_tv::get_string_buf(&args[1], &mut buf) else {
        return;
    };
    let Some(d) = TypvalRef::from_ref(&args[0]).as_dict_ptr() else {
        return;
    };
    // SAFETY: `args[0]` is a non-null `DICT`; transfers removed item value ownership before notification.
    unsafe {
        let item = dict_find(d, key.as_ptr().cast(), -1);
        if item.is_null() {
            safe_tv::emit_string_error(c"E716: Key not present in Dictionary: \"%s\"", key);
            return;
        }
        if crate::value::expression::evaluator::retired::hosts::reovim_expression_fixed_check(
            (*item).flags,
            message.as_ptr().cast(),
            crate::value::TV_TRANSLATE,
        ) || (crate::value::typval_retired::reovim_value_readonly)(
            (*item).flags,
            message.as_ptr().cast(),
            crate::value::TV_TRANSLATE,
        ) {
            return;
        }
        *ret = (*item).value;
        (*item).value = empty_value();
        dict_item_remove(d, item);
        let head = ptr::addr_of_mut!((*d).watchers);
        if (*head).next != head {
            tv_dict_watcher_notify(
                &ExpressionFrame::new(),
                d,
                key.as_ptr().cast(),
                ptr::null_mut(),
                ret,
            );
        }
    }
}
/// # Safety
/// `args` is `UNKNOWN`-terminated, `ret` is writable, and `message` is a valid C string.
pub unsafe extern "C" fn reovim_tv_dict_remove(
    args: *mut Value,
    ret: *mut Value,
    message: *const u8,
) {
    // SAFETY: `args` is `UNKNOWN`-terminated, `ret` is writable, and `message` is a valid C string.
    let (args_slice, ret_ref, msg) = unsafe {
        (
            safe_tv::argvars_slice_mut(args),
            &mut *ret,
            CStr::from_ptr(message.cast()),
        )
    };
    tv_dict_remove_impl(args_slice, ret_ref, msg);
}
fn reovim_f_remove(args: &mut [Value], ret: &mut Value) {
    let message = c"remove() argument";
    match args[0].kind {
        DICT => tv_dict_remove_impl(args, ret, message),
        BLOB => blob_remove_val(args, ret, message),
        LIST => tv_list_remove_impl(args, ret, message),
        _ => safe_tv::emit_string_error(
            c"E896: Argument of %s must be a List, Dictionary or Blob",
            c"remove()",
        ),
    }
}
fn collect_join_parts(list_val: &Value, sep_len: usize) -> Option<(JoinParts, usize)> {
    let cap = safe_tv::value_len(list_val).unwrap_or(0).max(0) as usize;
    let mut parts = JoinParts {
        buf: Vec::new(),
        spans: Vec::with_capacity(cap),
    };
    let mut sum = 0usize;
    for item_val in ListIter::from_val(list_val) {
        if got_int_flag() {
            break;
        }
        let mut len = 0;
        // SAFETY: `item_val` is a live `Value`; `encode_tv2echo` allocates `len` bytes freed immediately after copy.
        let ok = unsafe {
            let string = crate::value::expression::evaluator::retired::hosts::encode_tv2echo(
                ptr::from_ref(item_val).cast_mut(),
                &mut len,
            );
            if string.is_null() {
                false
            } else {
                let start = parts.buf.len();
                if len > 0 {
                    parts
                        .buf
                        .extend_from_slice(core::slice::from_raw_parts(string, len));
                }
                crate::allocation::xfree(string.cast());
                parts.spans.push((start, start + len));
                true
            }
        };
        if !ok {
            return None;
        }
        sum = sum.wrapping_add(len);
        safe_tv::fast_breakcheck();
    }
    if parts.spans.len() >= 2 {
        sum = sum.wrapping_add(sep_len.wrapping_mul(parts.spans.len() - 1));
    }
    Some((parts, sum))
}
expression!(tv_list_join, reovim_tv_list_join, (_e, gap: *mut GArray, l: *mut List, sep: *const u8) -> i32, {
    // SAFETY: `gap` is a live `GArray`, `l` is null or a live `List`, and `sep` is a valid C string.
    unsafe {
        if list_len(l) == 0 {
            return 1;
        }
        let list_val = Value {
            kind: LIST,
            lock: 0,
            data: Payload { list: l },
        };
        let sep_bytes = CStr::from_ptr(sep.cast()).to_bytes();
        let Some((parts, sum)) = collect_join_parts(&list_val, sep_bytes.len()) else {
            return 0;
        };
        garray::grow(gap, (sum as i32).wrapping_add(2));
        for (i, &(start, end)) in parts.spans.iter().enumerate() {
            if got_int_flag() {
                break;
            }
            if i != 0 {
                garray::concat(gap, sep_bytes.as_ptr(), sep_bytes.len());
            }
            let part = &parts.buf[start..end];
            if !part.is_empty() {
                garray::concat(gap, part.as_ptr(), part.len());
            }
            safe_tv::fast_breakcheck();
        }
        1
    }
});
pub fn reovim_f_join(args: &mut [Value], ret: &mut Value) {
    if args[0].kind != LIST {
        safe_tv::emit_error(c"E714: List required");
        return;
    }
    let mut buf = [0u8; 65];
    let sep = match args.get(1) {
        Some(arg1) if arg1.kind != UNKNOWN => safe_tv::get_string_buf(arg1, &mut buf),
        _ => Some(c" "),
    };
    ValueMut::from_value(ret).set_empty_string();
    let Some(sep) = sep else {
        return;
    };
    if safe_tv::value_len(&args[0]).unwrap_or(0) == 0 {
        safe_tv::set_string_bytes(ret, &[]);
        return;
    }
    let sep_bytes = sep.to_bytes();
    let Some((parts, sum)) = collect_join_parts(&args[0], sep_bytes.len()) else {
        safe_tv::set_string_bytes(ret, &[]);
        return;
    };
    let mut out = Vec::with_capacity(sum);
    for (i, &(start, end)) in parts.spans.iter().enumerate() {
        if got_int_flag() {
            break;
        }
        if i != 0 {
            out.extend_from_slice(sep_bytes);
        }
        out.extend_from_slice(&parts.buf[start..end]);
        safe_tv::fast_breakcheck();
    }
    safe_tv::set_string_bytes(ret, &out);
}
#[inline(always)]
fn filter_map_one_mode<const MODE: i32>(
    e: &ExpressionFrame,
    tv: &Value,
    expr: &mut Value,
    newtv: &mut Value,
    remove: &mut bool,
) -> bool {
    e.set_var_copy(1, tv);
    filter_map_eval_body::<MODE>(e, expr, newtv, remove)
}
#[inline(always)]
fn filter_map_one_str<const MODE: i32>(
    e: &ExpressionFrame,
    cluster_bytes: &[u8],
    expr: &mut Value,
    newtv: &mut Value,
    remove: &mut bool,
) -> bool {
    e.set_var_string_bytes(1, cluster_bytes);
    filter_map_eval_body::<MODE>(e, expr, newtv, remove)
}
#[inline(always)]
fn filter_map_eval_body<const MODE: i32>(
    e: &ExpressionFrame,
    expr: &mut Value,
    newtv: &mut Value,
    remove: &mut bool,
) -> bool {
    *newtv = empty_value();
    let result = if MODE == 3 && expr.kind == STRING {
        let cmd = TypvalRef::from_ref(expr)
            .as_str_ptr()
            .unwrap_or(ptr::null());
        // SAFETY: `cmd` is null or a NUL-terminated Vimscript command string from `expr`.
        unsafe {
            crate::value::expression::evaluator::retired::hosts::do_cmdline_cmd(cmd);
        }
        e.with_did_emsg(|d| *d == 0)
    } else {
        let mut argv = [e.read_var(0), e.read_var(1), empty_value()];
        if !eval_expr(expr, false, &mut argv, newtv) {
            false
        } else if MODE == 0 {
            let (number, error) = match newtv.scalar_snapshot() {
                Some(crate::value::ScalarSnapshot::Number(n)) => (n, false),
                Some(crate::value::ScalarSnapshot::Bool(b)) => (i64::from(b == 1), false),
                Some(crate::value::ScalarSnapshot::Special(_)) => (0, false),
                _ => safe_tv::get_number_checked(newtv),
            };
            *remove = number == 0;
            clear_val(newtv);
            !error
        } else {
            if MODE == 3 {
                clear_val(newtv);
            }
            true
        }
    };
    e.clear_var(1);
    result
}
#[inline(always)]
fn filter_map_list_mode<const MODE: i32>(
    e: &ExpressionFrame,
    list_val: &Value,
    message: &CStr,
    expr: &mut Value,
    ret: &mut Value,
) {
    if MODE == 2 {
        *ret = Value::from_scalar(crate::value::ScalarSnapshot::NullContainer(LIST), 0);
    }
    if is_null_container(list_val, LIST)
        || (MODE == 0 && check_lock_msg(list_lock_val(list_val), Some(message)))
    {
        return;
    }
    let dest = if MODE == 2 {
        ValueMut::from_value(ret)
            .alloc_list(-1)
            .map_or(ptr::null_mut(), |mut l| l.as_ptr())
    } else {
        ptr::null_mut()
    };
    let Some(l) = TypvalRef::from_ref(list_val).as_list_ptr() else {
        return;
    };
    // SAFETY: preserves list lock across callbacks; item links are reread after callbacks/removals.
    unsafe {
        let prev = (*l).lock;
        if prev == 0 {
            (*l).lock = 1;
        }
        let mut index = 0i32;
        let mut item = first(l);
        while !item.is_null() {
            if MODE == 1 && check_lock_msg((*item).value.lock, Some(message)) {
                break;
            }
            e.set_var_number(0, i64::from(index));
            let mut newtv = empty_value();
            let mut remove = false;
            if !filter_map_one_mode::<MODE>(e, &(*item).value, expr, &mut newtv, &mut remove)
                || e.with_did_emsg(|d| *d != 0)
            {
                clear_val(&mut newtv);
                break;
            }
            if MODE == 1 {
                clear_val(&mut (*item).value);
                newtv.lock = 0;
                (*item).value = newtv;
            } else if MODE == 2 {
                list_append_owned(dest, newtv);
            }
            item = if MODE == 0 && remove {
                list_item_remove(l, item)
            } else {
                (*item).next
            };
            index = index.wrapping_add(1);
        }
        (*l).lock = prev;
    }
}
#[inline]
fn filter_map_dict_mode<const MODE: i32>(
    e: &ExpressionFrame,
    dict_val: &Value,
    message: &CStr,
    expr: &mut Value,
    ret: &mut Value,
) {
    if MODE == 2 {
        *ret = Value::from_scalar(crate::value::ScalarSnapshot::NullContainer(DICT), 0);
    }
    if is_null_container(dict_val, DICT)
        || (MODE == 0 && check_lock_msg(dict_lock_val(dict_val), Some(message)))
    {
        return;
    }
    let dest = if MODE == 2 {
        ValueMut::from_value(ret)
            .alloc_dict()
            .map_or(ptr::null_mut(), |mut d| d.as_ptr())
    } else {
        ptr::null_mut()
    };
    let Some(d) = TypvalRef::from_ref(dict_val).as_dict_ptr() else {
        return;
    };
    // SAFETY: locked hash slots stay stable across callbacks; value/key temporaries follow original cleanup.
    unsafe {
        let prev = (*d).lock;
        if prev == 0 {
            (*d).lock = 1;
        }
        crate::hashtab::reovim_hash_lock(ptr::addr_of_mut!((*d).table));
        each_dict(d, |_, di| {
            if MODE == 1
                && (check_lock_msg((*di).value.lock, Some(message))
                    || (crate::value::typval_retired::reovim_value_readonly)(
                        (*di).flags,
                        message.as_ptr().cast(),
                        crate::value::TV_TRANSLATE,
                    ))
            {
                return false;
            }
            let key_cstr = CStr::from_ptr(ptr::addr_of!((*di).key).cast());
            e.set_var_string_bytes(0, key_cstr.to_bytes());
            let mut newtv = empty_value();
            let mut remove = false;
            let ok = filter_map_one_mode::<MODE>(e, &(*di).value, expr, &mut newtv, &mut remove);
            e.clear_var(0);
            if !ok || e.with_did_emsg(|d| *d != 0) {
                clear_val(&mut newtv);
                return false;
            }
            if MODE == 1 {
                clear_val(&mut (*di).value);
                newtv.lock = 0;
                (*di).value = newtv;
            } else if MODE == 2 {
                let result = dict_add_tv(
                    dest,
                    key_cstr.as_ptr().cast(),
                    key_cstr.to_bytes().len(),
                    &newtv,
                );
                clear_val(&mut newtv);
                if result == 0 {
                    return false;
                }
            } else if MODE == 0 && remove {
                if crate::value::expression::evaluator::retired::hosts::reovim_expression_fixed_check(
                    (*di).flags,
                    message.as_ptr().cast(),
                    crate::value::TV_TRANSLATE,
                ) || (crate::value::typval_retired::reovim_value_readonly)(
                    (*di).flags,
                    message.as_ptr().cast(),
                    crate::value::TV_TRANSLATE,
                ) {
                    return false;
                }
                dict_item_remove(d, di);
            }
            true
        });
        (crate::foundations::hashtab_retired::entry_hash_unlock)(ptr::addr_of_mut!((*d).table));
        (*d).lock = prev;
    }
}
#[inline]
fn filter_map_blob_mode<const MODE: i32>(
    e: &ExpressionFrame,
    blob_val: &Value,
    expr: &mut Value,
    message: &CStr,
    ret: &mut Value,
) {
    if MODE == 2 {
        *ret = Value::from_scalar(crate::value::ScalarSnapshot::NullContainer(BLOB), 0);
    }
    if is_null_container(blob_val, BLOB) {
        return;
    }
    let Some(prev) = with_blob_mut(blob_val, |b| {
        if MODE == 0 && check_lock_msg(b.lock, Some(message)) {
            return None;
        }
        let prev = b.lock;
        if prev == 0 {
            b.lock = 1;
        }
        Some(prev)
    })
    .flatten() else {
        return;
    };
    let dest_val;
    let dest = if MODE == 2 {
        let mut src_copy = *blob_val;
        safe_tv::deep_copy_into(&mut src_copy, ret, false, false);
        dest_val = *ret;
        &dest_val
    } else {
        blob_val
    };
    let (mut i, mut index) = (0i32, 0i32);
    while i < safe_tv::value_len(blob_val).unwrap_or(0) as i32 {
        let val = i64::from(blob_bytes(blob_val)[i as usize]);
        let tv = Value::from_scalar(crate::value::ScalarSnapshot::Number(val), 0);
        e.set_var_number(0, i64::from(index));
        let mut newtv = empty_value();
        let mut remove = false;
        if !filter_map_one_mode::<MODE>(e, &tv, expr, &mut newtv, &mut remove)
            || e.with_did_emsg(|d| *d != 0)
        {
            clear_val(&mut newtv);
            break;
        }
        if MODE != 3 {
            let Some(n) = filter_map_blob_byte(&newtv) else {
                clear_val(&mut newtv);
                safe_tv::emit_error(c"E978: Invalid operation for Blob");
                break;
            };
            if MODE != 0 {
                if n != val {
                    with_blob_mut(dest, |d| blob_bytes_mut(d)[i as usize] = n as u8);
                }
            } else if remove {
                with_blob_mut(blob_val, |b| {
                    let cur_len = b.array.len as usize;
                    blob_bytes_mut(b).copy_within(i as usize + 1..cur_len, i as usize);
                    b.array.len -= 1;
                });
                i -= 1;
            }
        }
        index = index.wrapping_add(1);
        i += 1;
    }
    with_blob_mut(blob_val, |b| b.lock = prev);
}
#[inline]
fn filter_map_string_mode<const MODE: i32>(
    e: &ExpressionFrame,
    string: &CStr,
    expr: &mut Value,
    ret: &mut Value,
) {
    ValueMut::from_value(ret).set_empty_string();
    let mut out = Vec::new();
    let mut rest = string.to_bytes_with_nul();
    let mut index = 0i32;
    while rest.first().copied().unwrap_or(0) != 0 {
        let len = cluster_len_cstr(rest);
        let cluster_bytes = &rest[..len];
        e.set_var_number(0, i64::from(index));
        let mut newtv = empty_value();
        let mut remove = false;
        if !filter_map_one_str::<MODE>(e, cluster_bytes, expr, &mut newtv, &mut remove)
            || e.with_did_emsg(|d| *d != 0)
        {
            clear_val(&mut newtv);
            break;
        }
        if MODE == 1 || MODE == 2 {
            if newtv.kind != STRING {
                clear_val(&mut newtv);
                safe_tv::emit_error(c"E928: String required");
                break;
            }
            out.extend_from_slice(safe_tv::get_string(&newtv).to_bytes());
        } else if MODE == 3 || !remove {
            out.extend_from_slice(cluster_bytes);
        }
        clear_val(&mut newtv);
        index = index.wrapping_add(1);
        rest = &rest[len..];
    }
    safe_tv::set_string_bytes(ret, &out);
}
fn filter_map_dispatch<const MODE: i32>(
    e: &ExpressionFrame,
    args: &mut [Value],
    ret: &mut Value,
    message: &CStr,
) {
    let mut buf = [0u8; 65];
    let (container, rest) = args.split_at_mut(1);
    let expr = &mut rest[0];
    match container[0].kind {
        DICT => filter_map_dict_mode::<MODE>(e, &container[0], message, expr, ret),
        BLOB => filter_map_blob_mode::<MODE>(e, &container[0], expr, message, ret),
        STRING => {
            let s = safe_tv::get_string_buf(&container[0], &mut buf).unwrap_or(c"");
            filter_map_string_mode::<MODE>(e, s, expr, ret);
        }
        LIST => filter_map_list_mode::<MODE>(e, &container[0], message, expr, ret),
        _ => unreachable!(),
    }
}
fn reovim_filter_map(args: &mut [Value], ret: &mut Value, mode: i32) {
    let (name, message) = filter_map_labels(mode);
    if mode != 2 && args[0].kind != STRING {
        copy_temporary(&args[0], ret);
    }
    if !matches!(args[0].kind, BLOB | LIST | DICT | STRING) {
        safe_tv::emit_string_error(
            c"E1250: Argument of %s must be a List, String, Dictionary or Blob",
            name,
        );
        return;
    }
    if args.get(1).is_none_or(|v| v.kind == UNKNOWN) {
        return;
    }
    let frame = ExpressionFrame::new();
    let _scope = SavedKeyValScope::enter(&frame);
    match mode {
        0 => filter_map_dispatch::<0>(&frame, args, ret, message),
        1 => filter_map_dispatch::<1>(&frame, args, ret, message),
        2 => filter_map_dispatch::<2>(&frame, args, ret, message),
        3 => filter_map_dispatch::<3>(&frame, args, ret, message),
        _ => unreachable!(),
    }
}
fn indexof_eval_expr(e: &ExpressionFrame, expr: &mut Value) -> i64 {
    let mut argv = [e.read_var(0), e.read_var(1), empty_value()];
    let mut result = empty_value();
    if !eval_expr(expr, false, &mut argv, &mut result) {
        return 0;
    }
    let (found, error) = safe_tv::get_number_checked(&result);
    clear_val(&mut result);
    if error { 0 } else { found }
}
fn indexof_blob(e: &ExpressionFrame, blob_val: &Value, start: i64, expr: &mut Value) -> i64 {
    if is_null_container(blob_val, BLOB) {
        return -1;
    }
    let mut idx = resolve_blob_start_index(safe_tv::value_len(blob_val).unwrap_or(0) as i32, start);
    let before = reovim_base::editor_globals::called_emsg();
    while idx < safe_tv::value_len(blob_val).unwrap_or(0) {
        e.set_var_number(0, idx);
        e.set_var_number(1, i64::from(blob_bytes(blob_val)[idx as usize]));
        if indexof_eval_expr(e, expr) != 0 {
            return idx;
        }
        if reovim_base::editor_globals::called_emsg() != before {
            return -1;
        }
        idx += 1;
    }
    -1
}
fn indexof_list(e: &ExpressionFrame, list_val: &Value, start: i64, expr: &mut Value) -> i64 {
    if is_null_container(list_val, LIST) {
        return -1;
    }
    let len = safe_tv::value_len(list_val).unwrap_or(0) as i32;
    let Some(start_idx) = resolve_indexof_list_start(len, start) else {
        return -1;
    };
    let Some(iter) = ListIter::from_index(list_val, start_idx) else {
        return -1;
    };
    let mut idx = i64::from(start_idx);
    let before = reovim_base::editor_globals::called_emsg();
    for item_val in iter {
        e.set_var_number(0, idx);
        e.set_var_copy(1, item_val);
        let found = indexof_eval_expr(e, expr) != 0;
        e.clear_var(1);
        if found {
            return idx;
        }
        if reovim_base::editor_globals::called_emsg() != before {
            return -1;
        }
        idx = idx.wrapping_add(1);
    }
    -1
}
pub fn reovim_f_indexof(args: &mut [Value], ret: &mut Value) {
    safe_tv::set_number(ret, -1);
    if !check_arg_list_or_blob(args, 0)
        || !check_arg_string_or_func(args, 1)
        || (args.get(2).is_some_and(|v| v.kind != UNKNOWN) && !safe_tv::check_dict_arg(args, 2))
    {
        return;
    }
    let empty_expr = match args[1].kind {
        STRING | FUNC => safe_tv::is_empty(&args[1]),
        _ => false,
    };
    if empty_expr {
        return;
    }
    let start = args.get(2).and_then(safe_tv::dict_ref).map_or(0, |d| {
        FacadeDictRef::from_ref(d).get_number_def(c"startidx", 0)
    });
    let frame = ExpressionFrame::new();
    let _scope = SavedKeyValScope::enter(&frame);
    let (container, rest) = args.split_at_mut(1);
    let expr = &mut rest[0];
    let found = if container[0].kind == BLOB {
        indexof_blob(&frame, &container[0], start, expr)
    } else {
        indexof_list(&frame, &container[0], start, expr)
    };
    safe_tv::set_number(ret, found);
}
fn reduce_blob(args: &mut [Value], ret: &mut Value) {
    let before = reovim_base::editor_globals::called_emsg();
    let mut index = 0;
    if args.get(2).is_none_or(|v| v.kind == UNKNOWN) {
        let bytes = blob_bytes(&args[0]);
        if bytes.is_empty() {
            safe_tv::emit_string_error(
                c"E998: Reduce of an empty %s with no initial value",
                c"Blob",
            );
            return;
        }
        let initial =
            Value::from_scalar(crate::value::ScalarSnapshot::Number(i64::from(bytes[0])), 0);
        copy_temporary(&initial, ret);
        index = 1;
    } else {
        if !safe_tv::check_number_arg(args, 2) {
            return;
        }
        copy_temporary(&args[2], ret);
    }
    let (container, rest) = args.split_at_mut(1);
    let expr = &mut rest[0];
    while index < safe_tv::value_len(&container[0]).unwrap_or(0) as usize {
        let byte = blob_bytes(&container[0])[index];
        let mut argv = [
            *ret,
            Value::from_scalar(crate::value::ScalarSnapshot::Number(i64::from(byte)), 0),
            empty_value(),
        ];
        if !eval_expr(expr, true, &mut argv, ret)
            || reovim_base::editor_globals::called_emsg() != before
        {
            return;
        }
        index += 1;
    }
}
fn with_locked_list(list_val: &Value, f: impl FnOnce()) {
    let Some(l) = TypvalRef::from_ref(list_val).as_list_ptr() else {
        return;
    };
    // SAFETY: `as_list_ptr()` returned a live `List`; fixed lock (`2`) prevents mutation across `f`.
    unsafe {
        let prev = (*l).lock;
        (*l).lock = 2;
        f();
        (*l).lock = prev;
    }
}
fn reduce_list(args: &mut [Value], ret: &mut Value) {
    let before = reovim_base::editor_globals::called_emsg();
    let (list_arg, rest) = args.split_at_mut(1);
    let list_val = &list_arg[0];
    let skip = if rest.get(1).is_none_or(|v| v.kind == UNKNOWN) {
        let Some(first_val) = ListIter::from_val(list_val).next() else {
            safe_tv::emit_string_error(
                c"E998: Reduce of an empty %s with no initial value",
                c"List",
            );
            return;
        };
        copy_temporary(first_val, ret);
        1usize
    } else {
        copy_temporary(&rest[1], ret);
        0usize
    };
    if is_null_container(list_val, LIST) {
        return;
    }
    let expr = &mut rest[0];
    with_locked_list(list_val, || {
        for item_val in ListIter::from_val(list_val).skip(skip) {
            let mut argv = [*ret, *item_val, empty_value()];
            ret.kind = UNKNOWN;
            let ok = eval_expr(expr, true, &mut argv, ret);
            clear_val(&mut argv[0]);
            if !ok || reovim_base::editor_globals::called_emsg() != before {
                break;
            }
        }
    });
}
fn reduce_string(args: &mut [Value], ret: &mut Value) {
    let mut buf = [0u8; 65];
    let (arg0_slice, rest_args) = args.split_at_mut(1);
    let s = safe_tv::get_string_buf(&arg0_slice[0], &mut buf).unwrap_or(c"");
    let mut rest = s.to_bytes_with_nul();
    let before = reovim_base::editor_globals::called_emsg();
    if rest_args.get(1).is_none_or(|v| v.kind == UNKNOWN) {
        if rest.first().copied().unwrap_or(0) == 0 {
            safe_tv::emit_string_error(
                c"E998: Reduce of an empty %s with no initial value",
                c"String",
            );
            return;
        }
        let len = cluster_len_cstr(rest);
        safe_tv::set_string_bytes(ret, &rest[..len]);
        rest = &rest[len..];
    } else {
        if !safe_tv::check_string_arg(rest_args, 1) {
            return;
        }
        copy_temporary(&rest_args[1], ret);
    }
    let expr = &mut rest_args[0];
    while rest.first().copied().unwrap_or(0) != 0 {
        let len = cluster_len_cstr(rest);
        let mut elem = empty_value();
        safe_tv::set_string_bytes(&mut elem, &rest[..len]);
        let mut argv = [*ret, elem, empty_value()];
        let ok = eval_expr(expr, true, &mut argv, ret);
        clear_val(&mut argv[0]);
        clear_val(&mut argv[1]);
        if !ok || reovim_base::editor_globals::called_emsg() != before {
            break;
        }
        rest = &rest[len..];
    }
}
pub fn reovim_f_reduce(args: &mut [Value], ret: &mut Value) {
    if !matches!(args[0].kind, STRING | LIST | BLOB) {
        safe_tv::emit_error(c"E1098: String, List or Blob required");
        return;
    }
    let mut buf = [0u8; 65];
    let missing_func = match args[1].kind {
        FUNC | STRING => safe_tv::is_empty(&args[1]),
        PARTIAL => TypvalRef::from_ref(&args[1])
            .as_partial_ptr()
            .is_none_or(|ptr| {
                // SAFETY: `as_partial_ptr()` returned a non-null `Partial` pointer from a `PARTIAL` `Value`.
                unsafe {
                    let p = crate::value::expression::evaluator::retired::hosts::expression_partial_name(ptr);
                    p.is_null() || *p == 0
                }
            }),
        _ => safe_tv::get_string_buf(&args[1], &mut buf).is_none_or(CStr::is_empty),
    };
    if missing_func {
        safe_tv::emit_error(c"E1132: Missing function argument");
        return;
    }
    match args[0].kind {
        LIST => reduce_list(args, ret),
        STRING => reduce_string(args, ret),
        BLOB => reduce_blob(args, ret),
        _ => unreachable!(),
    }
}

pub use crate::value::abi_types::EvalFuncData;

macro_rules! list_builtin_entry {
    ($c_name:literal, $entry:ident, $reovim:ident $(, $extra:expr)*) => {
        /// # Safety
        /// Retains Neovim's `eval/list.c` VimLFunc C entry point contract.
        #[unsafe(export_name = $c_name)]
        pub unsafe extern "C" fn $entry(
            argvars: *mut Value,
            rettv: *mut Value,
            _fptr: EvalFuncData,
        ) {
            // SAFETY: Caller guarantees `argvars` is `UNKNOWN`-terminated and `rettv` is writable.
            let (args, ret) = unsafe { (safe_tv::argvars_slice_mut(argvars), &mut *rettv) };
            $reovim(args, ret $(, $extra)*)
        }
    };
}

list_builtin_entry!("f_filter", entry_f_filter, reovim_filter_map, 0);
list_builtin_entry!("f_map", entry_f_map, reovim_filter_map, 1);
list_builtin_entry!("f_mapnew", entry_f_mapnew, reovim_filter_map, 2);
list_builtin_entry!("f_foreach", entry_f_foreach, reovim_filter_map, 3);
list_builtin_entry!("f_add", entry_f_add, reovim_f_add);
list_builtin_entry!("f_count", entry_f_count, reovim_f_count);
list_builtin_entry!(
    "f_extend",
    entry_f_extend,
    reovim_extend,
    c"extend() argument",
    false
);
list_builtin_entry!(
    "f_extendnew",
    entry_f_extendnew,
    reovim_extend,
    c"extendnew() argument",
    true
);
list_builtin_entry!("f_insert", entry_f_insert, reovim_f_insert);
list_builtin_entry!("f_remove", entry_f_remove, reovim_f_remove);
list_builtin_entry!("f_reverse", entry_f_reverse, reovim_f_reverse);

macro_rules! expr_entry {
    ($c:literal, $name:ident, $target:ident, ($($arg:ident : $ty:ty),* $(,)?) -> $ret:ty) => {
        /// # Safety
        /// Retains the C entry point of the retired `eval/typval.c`; same contract as the C function.
        #[allow(clippy::too_many_arguments)]
        #[unsafe(export_name = $c)]
        pub unsafe extern "C" fn $name($($arg: $ty),*) -> $ret {
            // SAFETY: Caller upholds the C entry-point contract for `$c`.
            unsafe { $target($($arg),*) }
        }
    };
}
expr_entry!("tv_list_join", entry_tv_list_join, reovim_tv_list_join, (gap: *mut GArray, l: *mut List, sep: *const u8) -> i32);
expr_entry!("tv_list_remove", entry_tv_list_remove, reovim_tv_list_remove, (args: *mut Value, ret: *mut Value, message: *const u8) -> ());
expr_entry!("tv_dict_watcher_add", entry_tv_dict_watcher_add, reovim_tv_dict_watcher_add, (d: *mut Dict, pattern: *const u8, len: usize, cb: *const Callback) -> ());
expr_entry!("tv_callback_equal", entry_tv_callback_equal, reovim_tv_callback_equal, (one: *const Callback, two: *const Callback) -> bool);
expr_entry!("callback_free", entry_callback_free, reovim_callback_free, (cb: *mut Callback) -> ());
expr_entry!("callback_put", entry_callback_put, reovim_callback_put, (cb: *mut Callback, tv: *mut Value) -> ());
expr_entry!("callback_copy", entry_callback_copy, reovim_callback_copy, (dest: *mut Callback, src: *mut Callback) -> ());
expr_entry!("callback_to_string", entry_callback_to_string, reovim_callback_to_string, (cb: *mut Callback, arena: *mut c_void) -> *mut u8);
expr_entry!("tv_dict_watcher_remove", entry_tv_dict_watcher_remove, reovim_tv_dict_watcher_remove, (d: *mut Dict, pattern: *const u8, len: usize, cb: *const Callback) -> bool);
expr_entry!("tv_dict_watcher_notify", entry_tv_dict_watcher_notify, reovim_tv_dict_watcher_notify, (d: *mut Dict, key: *const u8, new_value: *mut Value, old_value: *mut Value) -> ());
expr_entry!("tv_dict_remove", entry_tv_dict_remove, reovim_tv_dict_remove, (args: *mut Value, ret: *mut Value, message: *const u8) -> ());
expr_entry!("tv_check_lock", entry_tv_check_lock, reovim_tv_check_lock, (tv: *const Value, name: *const u8, len: usize) -> bool);
expr_entry!("value_check_lock", entry_value_check_lock, reovim_value_check_lock, (lock: i32, name: *const u8, name_len: usize) -> bool);
expr_entry!("tv_check_str_or_nr", entry_tv_check_str_or_nr, reovim_tv_check_str_or_nr, (tv: *const Value) -> bool);
expr_entry!("tv_check_num", entry_tv_check_num, reovim_tv_check_num, (tv: *const Value) -> bool);
expr_entry!("tv_check_str", entry_tv_check_str, reovim_tv_check_str, (tv: *const Value) -> bool);
expr_entry!("tv_get_lnum", entry_tv_get_lnum, reovim_tv_get_lnum, (tv: *const Value) -> i32);
expr_entry!("tv_get_lnum_buf", entry_tv_get_lnum_buf, reovim_tv_get_lnum_buf, (tv: *const Value, buf: *const c_void) -> i32);
expr_entry!("tv_check_for_string_arg", entry_tv_check_for_string_arg, reovim_tv_check_for_string_arg, (args: *const Value, idx: i32) -> i32);
expr_entry!("tv_check_for_nonempty_string_arg", entry_tv_check_for_nonempty_string_arg, reovim_tv_check_for_nonempty_string_arg, (args: *const Value, idx: i32) -> i32);
expr_entry!("tv_check_for_number_arg", entry_tv_check_for_number_arg, reovim_tv_check_for_number_arg, (args: *const Value, idx: i32) -> i32);
expr_entry!("tv_check_for_float_or_nr_arg", entry_tv_check_for_float_or_nr_arg, reovim_tv_check_for_float_or_nr_arg, (args: *const Value, idx: i32) -> i32);
expr_entry!("tv_check_for_bool_arg", entry_tv_check_for_bool_arg, reovim_tv_check_for_bool_arg, (args: *const Value, idx: i32) -> i32);
expr_entry!("tv_check_for_opt_bool_arg", entry_tv_check_for_opt_bool_arg, reovim_tv_check_for_opt_bool_arg, (args: *const Value, idx: i32) -> i32);
expr_entry!("tv_check_for_blob_arg", entry_tv_check_for_blob_arg, reovim_tv_check_for_blob_arg, (args: *const Value, idx: i32) -> i32);
expr_entry!("tv_check_for_list_arg", entry_tv_check_for_list_arg, reovim_tv_check_for_list_arg, (args: *const Value, idx: i32) -> i32);
expr_entry!("tv_check_for_dict_arg", entry_tv_check_for_dict_arg, reovim_tv_check_for_dict_arg, (args: *const Value, idx: i32) -> i32);
expr_entry!("tv_check_for_nonnull_dict_arg", entry_tv_check_for_nonnull_dict_arg, reovim_tv_check_for_nonnull_dict_arg, (args: *const Value, idx: i32) -> i32);
expr_entry!("tv_check_for_string_or_number_arg", entry_tv_check_for_string_or_number_arg, reovim_tv_check_for_string_or_number_arg, (args: *const Value, idx: i32) -> i32);
expr_entry!("tv_check_for_string_or_list_arg", entry_tv_check_for_string_or_list_arg, reovim_tv_check_for_string_or_list_arg, (args: *const Value, idx: i32) -> i32);
expr_entry!("tv_check_for_string_or_list_or_blob_arg", entry_tv_check_for_string_or_list_or_blob_arg, reovim_tv_check_for_string_or_list_or_blob_arg, (args: *const Value, idx: i32) -> i32);
expr_entry!("tv_check_for_string_or_func_arg", entry_tv_check_for_string_or_func_arg, reovim_tv_check_for_string_or_func_arg, (args: *const Value, idx: i32) -> i32);
expr_entry!("tv_check_for_list_or_blob_arg", entry_tv_check_for_list_or_blob_arg, reovim_tv_check_for_list_or_blob_arg, (args: *const Value, idx: i32) -> i32);

#[cfg(test)]
mod safe_helper_tests {
    use super::evaluator::{
        debugger::next_backtrace_level,
        environment::{proftime_from_words, proftime_to_seconds, proftime_to_words},
        features::{
            FeatureQuery, PatchQuery, classify_feature_query_bytes, has_static_feature_bytes,
            parse_c_atoi_bytes, parse_c_atol_bytes, parse_patch_feature_bytes,
            provider_feature_alias,
        },
        is_valid_varname_bytes,
        lifecycle::format_source_name_line_bytes,
        parser::{
            check_luafunc_name_bytes, classify_variable_bytes, eval_fname_script_bytes,
            is_builtin_function_bytes, parse_foldexpr_string_bytes, parse_option_scope_prefix,
            skip_luafunc_name_bytes,
        },
        registers::format_regtype_bytes,
        search_builtins::single_literal_nonalpha_ascii_bytes,
        syntax_builtins::{SynAttrQuery, classify_syn_attr_query},
        userfunc::{check_func_argcount, is_refcounted_func_name_bytes},
    };
    use super::text::{stridx_bytes, strrep_bytes, strridx_bytes, utf8_char_byte_len};
    use super::{
        BLOB, BOOL, DICT, FLOAT, FUNC, LIST, NUMBER, PARTIAL, RangeError, RangePlan, SPECIAL,
        STRING, UNKNOWN, count_nonoverlapping_bytes, is_dict_char, is_name_char,
        is_name_start_char, plan_vim_range, scan_id_len_bytes, scan_name_end_bytes,
        splitmix32_step, vim_float2nr, vim_num_divide, vim_num_modulus, vim_type_code,
        xoshiro128starstar_step,
    };

    #[test]
    fn char_classification_matches_vim_grammar() {
        assert!(is_dict_char(i32::from(b'a')));
        assert!(is_dict_char(i32::from(b'Z')));
        assert!(is_dict_char(i32::from(b'0')));
        assert!(is_dict_char(i32::from(b'_')));
        assert!(!is_dict_char(i32::from(b':')));
        assert!(!is_dict_char(i32::from(b'#')));
        assert!(!is_dict_char(-1));

        assert!(is_name_char(i32::from(b':')));
        assert!(is_name_char(i32::from(b'#')));
        assert!(!is_name_char(i32::from(b'-')));

        assert!(is_name_start_char(i32::from(b'_')));
        assert!(is_name_start_char(i32::from(b'A')));
        assert!(!is_name_start_char(i32::from(b'0')));
        assert!(!is_name_start_char(i32::from(b':')));
    }

    #[test]
    fn vim_num_divide_and_modulus_edge_cases() {
        assert_eq!(vim_num_divide(10, 3), 3);
        assert_eq!(vim_num_divide(-10, 3), -3);
        assert_eq!(vim_num_divide(0, 0), i64::MIN);
        assert_eq!(vim_num_divide(5, 0), i64::MAX);
        assert_eq!(vim_num_divide(-5, 0), -i64::MAX);
        assert_eq!(vim_num_divide(i64::MIN, -1), i64::MAX);

        assert_eq!(vim_num_modulus(10, 3), 1);
        assert_eq!(vim_num_modulus(5, 0), 0);
        assert_eq!(vim_num_modulus(i64::MIN, -1), 0);
    }

    #[test]
    fn scan_id_len_and_name_end_handle_namespaces_and_whitespace() {
        assert_eq!(scan_id_len_bytes(b"g:foo_bar  + 1"), (9, 11));
        assert_eq!(scan_id_len_bytes(b"x:foo"), (1, 1));
        assert_eq!(scan_id_len_bytes(b"foo:bar"), (3, 3));
        assert_eq!(scan_id_len_bytes(b"auto#fn\t("), (7, 8));
        assert_eq!(scan_id_len_bytes(b"+abc"), (0, 0));

        assert_eq!(scan_name_end_bytes(b"g:foo_1+2", true), 7);
        assert_eq!(scan_name_end_bytes(b"g:foo_1+2", false), 1);
        assert_eq!(scan_name_end_bytes(b"a:foo", true), 1);
        assert_eq!(scan_name_end_bytes(b"foo#bar:baz", true), 7);
        assert_eq!(scan_name_end_bytes(b"123abc", true), 0);
        assert_eq!(scan_name_end_bytes(b"", true), 0);
    }

    #[test]
    fn parser_luafunc_builtin_varname_and_script_prefix_helpers() {
        assert_eq!(skip_luafunc_name_bytes(b"vim.fn.foo-bar_1'("), 17);
        assert_eq!(check_luafunc_name_bytes(b"vim.api.nvim_eval()", true), 17);
        assert_eq!(check_luafunc_name_bytes(b"vim.api.nvim_eval", true), 0);
        assert_eq!(check_luafunc_name_bytes(b"vim.api.nvim_eval", false), 17);
        assert_eq!(check_luafunc_name_bytes(b"vim.api.nvim_eval!", false), 0);

        assert!(is_builtin_function_bytes(b"strlen"));
        assert!(!is_builtin_function_bytes(b"Strlen"));
        assert!(!is_builtin_function_bytes(b"g:foo"));
        assert!(!is_builtin_function_bytes(b"foo#bar"));
        assert!(!is_builtin_function_bytes(b""));

        assert!(is_valid_varname_bytes(b"foo_1#bar"));
        assert!(is_valid_varname_bytes(b"_x"));
        assert!(!is_valid_varname_bytes(b"1abc"));
        assert!(!is_valid_varname_bytes(b"foo-bar"));

        assert_eq!(classify_variable_bytes(b"lower"), 1);
        assert_eq!(classify_variable_bytes(b"Mixed"), 2);
        assert_eq!(classify_variable_bytes(b"UPPER_1"), 4);
        assert_eq!(classify_variable_bytes(b""), 1);

        assert_eq!(eval_fname_script_bytes(b"<SID>foo"), 5);
        assert_eq!(eval_fname_script_bytes(b"<snr>12_foo"), 5);
        assert_eq!(eval_fname_script_bytes(b"s:foo"), 2);
        assert_eq!(eval_fname_script_bytes(b"g:foo"), 0);
    }

    #[test]
    fn lifecycle_environment_and_register_formatters() {
        let mut out = [0u8; 16];
        let n = format_source_name_line_bytes(Some(b"init.vim"), 42, &mut out);
        assert_eq!(&out[..n], b"init.vim:42");
        assert_eq!(out[n], 0);

        let n = format_source_name_line_bytes(None, 7, &mut out);
        assert_eq!(&out[..n], b"?");
        assert_eq!(out[n], 0);

        let mut small = [0u8; 6];
        let n = format_source_name_line_bytes(Some(b"init.vim"), 123, &mut small);
        assert_eq!(&small[..n], b"init.");
        assert_eq!(small[n], 0);

        let t = proftime_from_words(0x0102_0304, -5);
        assert_eq!(proftime_to_words(t), (0x0102_0304, -5));
        assert!((proftime_to_seconds(1_500_000_000) - 1.5).abs() < 1e-12);

        let mut rbuf = [0u8; 67];
        assert_eq!(format_regtype_bytes(0, 0, &mut rbuf), Some(1));
        assert_eq!(&rbuf[..1], b"v");
        assert_eq!(format_regtype_bytes(1, 0, &mut rbuf), Some(1));
        assert_eq!(&rbuf[..1], b"V");
        assert_eq!(format_regtype_bytes(2, 9, &mut rbuf), Some(3));
        assert_eq!(&rbuf[..3], b"\x1610");
        assert_eq!(format_regtype_bytes(-1, 0, &mut rbuf), None);
    }

    #[test]
    fn float2nr_type_code_and_prng_steps() {
        assert_eq!(vim_float2nr(3.9), 3);
        assert_eq!(vim_float2nr(-3.9), -3);
        assert_eq!(vim_float2nr(1e30), i64::MAX);
        assert_eq!(vim_float2nr(-1e30), -i64::MAX);

        assert_eq!(vim_type_code(NUMBER), Some(0));
        assert_eq!(vim_type_code(STRING), Some(1));
        assert_eq!(vim_type_code(FUNC), Some(2));
        assert_eq!(vim_type_code(PARTIAL), Some(2));
        assert_eq!(vim_type_code(LIST), Some(3));
        assert_eq!(vim_type_code(DICT), Some(4));
        assert_eq!(vim_type_code(FLOAT), Some(5));
        assert_eq!(vim_type_code(BOOL), Some(6));
        assert_eq!(vim_type_code(SPECIAL), Some(7));
        assert_eq!(vim_type_code(BLOB), Some(10));
        assert_eq!(vim_type_code(UNKNOWN), None);

        let mut seed = 0u32;
        let first = splitmix32_step(&mut seed);
        assert_eq!(seed, 0x9e37_79b9);
        assert_ne!(first, 0);

        let mut state = [1u32, 2, 3, 4];
        let r1 = xoshiro128starstar_step(&mut state);
        let r2 = xoshiro128starstar_step(&mut state);
        assert_ne!(r1, r2);
    }

    #[test]
    fn option_scope_userfunc_arity_and_utf8_len_helpers() {
        assert_eq!(parse_option_scope_prefix(b"g:textwidth"), (2, 1));
        assert_eq!(parse_option_scope_prefix(b"l:number"), (2, 2));
        assert_eq!(parse_option_scope_prefix(b"number"), (0, 0));
        assert_eq!(parse_option_scope_prefix(b"g"), (0, 0));

        assert!(is_refcounted_func_name_bytes(b"42"));
        assert!(is_refcounted_func_name_bytes(b"<lambda>1"));
        assert!(!is_refcounted_func_name_bytes(b"MyFunc"));
        assert!(!is_refcounted_func_name_bytes(b"<SNR>1_foo"));
        assert!(!is_refcounted_func_name_bytes(b""));

        assert_eq!(check_func_argcount(3, 1, false, 1), 2);
        assert_eq!(check_func_argcount(3, 1, false, 2), 0);
        assert_eq!(check_func_argcount(3, 1, false, 3), 0);
        assert_eq!(check_func_argcount(3, 1, false, 4), 1);
        assert_eq!(check_func_argcount(3, 1, true, 10), 0);

        assert_eq!(utf8_char_byte_len(0x41), 1);
        assert_eq!(utf8_char_byte_len(0x00ff), 2);
        assert_eq!(utf8_char_byte_len(0xac00), 3);
        assert_eq!(utf8_char_byte_len(0x1f600), 4);
    }

    #[test]
    fn stridx_strridx_range_syn_attr_and_literal_search_helpers() {
        assert_eq!(stridx_bytes(b"ababa", b"ba", None), 1);
        assert_eq!(stridx_bytes(b"ababa", b"ba", Some(2)), 3);
        assert_eq!(stridx_bytes(b"ababa", b"ba", Some(5)), -1);
        assert_eq!(stridx_bytes(b"ababa", b"", Some(-3)), 0);
        assert_eq!(stridx_bytes(b"", b"", Some(0)), -1);
        assert_eq!(stridx_bytes(b"", b"", None), 0);

        assert_eq!(strridx_bytes(b"ababa", b"ba", None), 3);
        assert_eq!(strridx_bytes(b"ababa", b"ba", Some(2)), 1);
        assert_eq!(strridx_bytes(b"ababa", b"a", None), 4);
        assert_eq!(strridx_bytes(b"ababa", b"a", Some(3)), 2);
        assert_eq!(strridx_bytes(b"ababa", b"", Some(9)), 9);
        assert_eq!(strridx_bytes(b"ababa", b"a", Some(-1)), -1);

        assert_eq!(
            plan_vim_range(0, 4, 2),
            Ok(RangePlan {
                start: 0,
                end: 4,
                stride: 2,
                capacity: 2,
            })
        );
        assert_eq!(plan_vim_range(5, 3, 1), Err(RangeError::StartPastEnd));
        assert_eq!(plan_vim_range(3, 5, -1), Err(RangeError::StartPastEnd));
        assert_eq!(plan_vim_range(0, 5, 0), Err(RangeError::ZeroStride));

        assert_eq!(classify_syn_attr_query(b"fg"), SynAttrQuery::Color);
        assert_eq!(classify_syn_attr_query(b"bg"), SynAttrQuery::Color);
        assert_eq!(classify_syn_attr_query(b"sp"), SynAttrQuery::Color);
        assert_eq!(classify_syn_attr_query(b"name"), SynAttrQuery::Name);
        assert_eq!(classify_syn_attr_query(b"bold"), SynAttrQuery::AttrFlag(1));
        assert_eq!(
            classify_syn_attr_query(b"italic"),
            SynAttrQuery::AttrFlag(6)
        );
        assert_eq!(
            classify_syn_attr_query(b"underline"),
            SynAttrQuery::AttrFlag(10)
        );
        assert_eq!(
            classify_syn_attr_query(b"undercurl"),
            SynAttrQuery::AttrFlag(11)
        );
        assert_eq!(
            classify_syn_attr_query(b"underdouble"),
            SynAttrQuery::AttrFlag(13)
        );
        assert_eq!(classify_syn_attr_query(b""), SynAttrQuery::Unknown);

        assert_eq!(single_literal_nonalpha_ascii_bytes(b"("), Some(b'('));
        assert_eq!(single_literal_nonalpha_ascii_bytes(b"\\["), Some(b'['));
        assert_eq!(single_literal_nonalpha_ascii_bytes(b"["), None);
        assert_eq!(single_literal_nonalpha_ascii_bytes(b"a"), None);
        assert_eq!(single_literal_nonalpha_ascii_bytes(b""), None);
    }

    #[test]
    fn strrep_count_patch_feature_and_backtrace_helpers() {
        assert_eq!(
            strrep_bytes(b"a-b-c", b"-", b"_").as_deref(),
            Some(&b"a_b_c"[..])
        );
        assert_eq!(
            strrep_bytes(b"foo bar foo", b"foo", b"quux").as_deref(),
            Some(&b"quux bar quux"[..])
        );
        assert_eq!(
            strrep_bytes(b"aaaa", b"aa", b"b").as_deref(),
            Some(&b"bb"[..])
        );
        assert_eq!(strrep_bytes(b"hello", b"xyz", b"!"), None);
        assert_eq!(strrep_bytes(b"hello", b"", b"!"), None);

        assert_eq!(count_nonoverlapping_bytes(b"aaaa", b"aa"), 2);
        assert_eq!(count_nonoverlapping_bytes(b"ababa", b"aba"), 1);
        assert_eq!(count_nonoverlapping_bytes(b"banana", b"a"), 3);
        assert_eq!(count_nonoverlapping_bytes(b"abc", b""), 0);

        assert_eq!(parse_c_atoi_bytes(b"  -42abc"), -42);
        assert_eq!(parse_c_atoi_bytes(b"+17"), 17);
        assert_eq!(parse_c_atoi_bytes(b"xyz"), 0);
        assert_eq!(parse_c_atol_bytes(b" \t9000000000x"), 9_000_000_000);

        assert_eq!(
            parse_patch_feature_bytes(b"patch-8.2.1234"),
            Some(PatchQuery::Versioned {
                patch: 1234,
                version: 802,
            })
        );
        assert_eq!(
            parse_patch_feature_bytes(b"PATCH-9.0.0001"),
            Some(PatchQuery::Versioned {
                patch: 1,
                version: 900,
            })
        );
        assert_eq!(
            parse_patch_feature_bytes(b"patch123"),
            Some(PatchQuery::Legacy(123))
        );
        assert_eq!(parse_patch_feature_bytes(b"patch-0.1.2345"), None);
        assert_eq!(parse_patch_feature_bytes(b"nvim-0.10"), None);

        assert_eq!(
            classify_feature_query_bytes(b"PATCH-8.2.1234"),
            FeatureQuery::Patch(Some(PatchQuery::Versioned {
                patch: 1234,
                version: 802,
            }))
        );
        assert_eq!(
            classify_feature_query_bytes(b"patch"),
            FeatureQuery::Patch(None)
        );
        assert_eq!(
            classify_feature_query_bytes(b"NVIM-0.12"),
            FeatureQuery::NvimVersion
        );
        assert_eq!(
            classify_feature_query_bytes(b"VIM_STARTING"),
            FeatureQuery::VimStarting
        );
        assert_eq!(
            classify_feature_query_bytes(b"multi_byte_encoding"),
            FeatureQuery::MultiByteEncoding
        );
        assert_eq!(
            classify_feature_query_bytes(b"nvim"),
            FeatureQuery::LookupTableOrProvider
        );
        assert!(has_static_feature_bytes(b"nvim"));
        assert!(has_static_feature_bytes(b"NVIM"));
        assert!(!has_static_feature_bytes(b"nonexistent_feature_xyz"));
        assert_eq!(
            provider_feature_alias(b"clipboard_working", false),
            Some(c"clipboard")
        );
        assert_eq!(
            provider_feature_alias(b"unnamedplus", true),
            Some(c"clipboard")
        );
        assert_eq!(provider_feature_alias(b"unnamedplus", false), None);
        assert_eq!(provider_feature_alias(b"PYTHONX", true), Some(c"python3"));
        assert_eq!(provider_feature_alias(b"ruby", true), None);

        assert_eq!(parse_foldexpr_string_bytes(b">2"), (Some(b'>'), 2));
        assert_eq!(parse_foldexpr_string_bytes(b"a1"), (Some(b'a'), 1));
        assert_eq!(parse_foldexpr_string_bytes(b"-1"), (None, -1));
        assert_eq!(parse_foldexpr_string_bytes(b"3"), (None, 3));
        assert_eq!(parse_foldexpr_string_bytes(b"="), (Some(b'='), 0));
        assert_eq!(parse_foldexpr_string_bytes(b""), (None, 0));

        assert_eq!(next_backtrace_level(5, b"+2"), 7);
        assert_eq!(next_backtrace_level(5, b"-3"), 2);
        assert_eq!(next_backtrace_level(5, b"1"), 1);
    }

    #[test]
    fn typed_arg_validation_str_or_nr_and_abs_helpers() {
        use super::{
            BOOL, FLOAT, LIST, NUMBER, STRING, UNKNOWN, is_valid_typed_arg,
            tv_check_str_or_nr_error, vim_abs_i64,
        };
        assert!(is_valid_typed_arg(STRING, 0, 1 << STRING, false));
        assert!(!is_valid_typed_arg(LIST, 0, 1 << STRING, false));
        assert!(is_valid_typed_arg(
            NUMBER,
            1,
            (1 << BOOL) | (1 << NUMBER),
            true
        ));
        assert!(!is_valid_typed_arg(
            NUMBER,
            2,
            (1 << BOOL) | (1 << NUMBER),
            true
        ));

        assert_eq!(tv_check_str_or_nr_error(NUMBER), Ok(()));
        assert_eq!(tv_check_str_or_nr_error(STRING), Ok(()));
        assert_eq!(tv_check_str_or_nr_error(UNKNOWN), Err(None));
        assert!(matches!(tv_check_str_or_nr_error(FLOAT), Err(Some(_))));

        assert_eq!(vim_abs_i64(-42, false), 42);
        assert_eq!(vim_abs_i64(42, false), 42);
        assert_eq!(vim_abs_i64(i64::MIN, false), i64::MIN);
        assert_eq!(vim_abs_i64(42, true), -1);
    }

    #[test]
    fn lock_literal_key_newline_and_special_float_parsers() {
        use super::{
            classify_lock_error, parse_special_float_prefix, scan_literal_key_bytes,
            trim_trailing_newline_len,
        };
        assert_eq!(classify_lock_error(0, false), None);
        assert_eq!(
            classify_lock_error(1, false),
            Some(c"E741: Value is locked")
        );
        assert_eq!(
            classify_lock_error(2, true),
            Some(c"E742: Cannot change value of %.*s")
        );
        assert_eq!(super::lock_error_msg(0, false), None);
        assert_eq!(
            super::lock_error_msg(1, false),
            Some(c"E741: Value is locked")
        );
        assert_eq!(
            super::lock_error_msg(2, true),
            Some(c"E742: Cannot change value of %s")
        );

        assert_eq!(scan_literal_key_bytes(b"foo-bar \t: 1"), Some((7, 9)));
        assert_eq!(scan_literal_key_bytes(b"-k"), Some((2, 2)));
        assert_eq!(scan_literal_key_bytes(b" foo"), None);
        assert_eq!(scan_literal_key_bytes(b""), None);

        assert_eq!(trim_trailing_newline_len(b"abc\n", false), 3);
        assert_eq!(trim_trailing_newline_len(b"abc\n", true), 4);
        assert_eq!(trim_trailing_newline_len(b"abc", false), 3);
        assert_eq!(trim_trailing_newline_len(b"", false), 0);

        assert_eq!(
            parse_special_float_prefix(b"INF+1"),
            Some((f64::INFINITY, 3))
        );
        assert_eq!(
            parse_special_float_prefix(b"-InF"),
            Some((f64::NEG_INFINITY, 4))
        );
        let (nan_val, nan_len) = parse_special_float_prefix(b"NaN!").unwrap();
        assert!(nan_val.is_nan());
        assert_eq!(nan_len, 3);
        assert_eq!(parse_special_float_prefix(b"3.14"), None);
    }

    #[test]
    fn watcher_pattern_repeat_index_and_callback_kind_helpers() {
        use super::{
            CallbackKind, dict_watcher_pattern_matches, fill_repeated_bytes,
            is_valid_dict_extend_action, resolve_blob_start_index, resolve_list_start_index,
        };
        assert_eq!(CallbackKind::from_raw(0), Some(CallbackKind::None));
        assert_eq!(CallbackKind::from_raw(1), Some(CallbackKind::Func));
        assert_eq!(CallbackKind::from_raw(3), Some(CallbackKind::Lua));
        assert_eq!(CallbackKind::from_raw(6), None);

        assert!(dict_watcher_pattern_matches(b"*", b"anything"));
        assert!(dict_watcher_pattern_matches(b"foo*", b"foobar"));
        assert!(!dict_watcher_pattern_matches(b"foo*", b"bar"));
        assert!(dict_watcher_pattern_matches(b"exact", b"exact"));
        assert!(!dict_watcher_pattern_matches(b"exact", b"exact2"));
        assert!(dict_watcher_pattern_matches(b"ab\0c*", b"ab"));
        assert!(!dict_watcher_pattern_matches(b"ab\0c*", b"abc"));

        assert_eq!(resolve_blob_start_index(5, 2), 2);
        assert_eq!(resolve_blob_start_index(5, -2), 3);
        assert_eq!(resolve_blob_start_index(5, -99), 0);
        assert_eq!(resolve_list_start_index(5, 0), Some(0));
        assert_eq!(resolve_list_start_index(5, -1), Some(4));
        assert_eq!(resolve_list_start_index(5, -6), None);
        assert_eq!(resolve_list_start_index(5, 5), None);

        let mut buf = [0u8; 15];
        fill_repeated_bytes(b"abc", 5, &mut buf);
        assert_eq!(&buf, b"abcabcabcabcabc");
        let mut small = [0u8; 6];
        fill_repeated_bytes(b"xy", 3, &mut small);
        assert_eq!(&small, b"xyxyxy");

        assert!(is_valid_dict_extend_action(b"keep"));
        assert!(is_valid_dict_extend_action(b"force"));
        assert!(is_valid_dict_extend_action(b"error"));
        assert!(!is_valid_dict_extend_action(b"other"));
    }

    #[test]
    fn empty_zeroed_garray_preserves_zero_itemsize_for_lazy_init() {
        let zeroed = super::empty_zeroed_garray();
        assert_eq!(zeroed.len, 0);
        assert_eq!(zeroed.maxlen, 0);
        assert_eq!(zeroed.itemsize, 0);
        assert_eq!(zeroed.growsize, 0);
        assert!(zeroed.data.is_null());

        let byte_ga = super::empty_byte_garray(80);
        assert_eq!(byte_ga.itemsize, 1);
        assert_eq!(byte_ga.growsize, 80);
        assert!(byte_ga.data.is_null());

        let cb_reader = super::evaluator::empty_callback_reader();
        assert_eq!(cb_reader.buffer.itemsize, 0);
        assert_eq!(cb_reader.buffer.growsize, 0);
    }

    #[test]
    fn env_scanner_and_utf_casefold_prefix_eq_helpers() {
        use super::{
            BLOB, DICT, LIST, NUMBER, container_lock, empty_value, scan_env_len_bytes,
            utf_casefold_prefix_eq,
        };
        let mut chartab = [0u8; 256];
        for b in b'A'..=b'Z' {
            chartab[usize::from(b)] = 0x20;
        }
        for b in b'0'..=b'9' {
            chartab[usize::from(b)] = 0x20;
        }
        chartab[usize::from(b'_')] = 0x20;
        assert_eq!(scan_env_len_bytes(b"HOME_1/bin", &chartab), 6);
        assert_eq!(scan_env_len_bytes(b"/bin", &chartab), 0);
        assert_eq!(scan_env_len_bytes(b"", &chartab), 0);

        assert!(utf_casefold_prefix_eq(b"Hello", b"hELLO"));
        assert!(!utf_casefold_prefix_eq(b"Hello", b"world"));
        // Unicode Latin-1 / casefold (É vs é, Ã vs ã) and Neovim's U+00DF / U+0130 exceptions.
        assert!(utf_casefold_prefix_eq(
            "Éclair".as_bytes(),
            "éclair".as_bytes()
        ));
        assert!(utf_casefold_prefix_eq("Ã".as_bytes(), "ã".as_bytes()));
        assert!(!utf_casefold_prefix_eq("ß".as_bytes(), "ss".as_bytes()));
        assert!(!utf_casefold_prefix_eq("İ".as_bytes(), "i".as_bytes()));
        // Invalid/truncated UTF-8 falls back cleanly to raw byte comparison.
        assert!(utf_casefold_prefix_eq(&[0xff, b'a'], &[0xff, b'a']));
        assert!(!utf_casefold_prefix_eq(&[0xff, b'a'], &[0xff, b'b']));
        assert!(!utf_casefold_prefix_eq(&[0xc3, b'a'], &[0xc3, b'b']));

        assert_eq!(container_lock(&empty_value()), 0);
        assert_eq!(
            container_lock(&super::Value::from_scalar(
                crate::value::ScalarSnapshot::NullContainer(LIST),
                1
            )),
            0
        );
        assert_eq!(
            container_lock(&super::Value::from_scalar(
                crate::value::ScalarSnapshot::NullContainer(DICT),
                1
            )),
            0
        );
        assert_eq!(
            container_lock(&super::Value::from_scalar(
                crate::value::ScalarSnapshot::NullContainer(BLOB),
                1
            )),
            0
        );
        assert_eq!(
            container_lock(&super::Value::from_scalar(
                crate::value::ScalarSnapshot::Number(NUMBER as i64),
                1
            )),
            0
        );
    }

    #[test]
    fn repeat_blob_len_indexof_start_and_filter_map_blob_byte_helpers() {
        use super::{
            STRING, Value, filter_map_blob_byte, repeat_blob_byte_len, resolve_indexof_list_start,
        };
        assert_eq!(repeat_blob_byte_len(0, 5), None);
        assert_eq!(repeat_blob_byte_len(3, 0), None);
        assert_eq!(repeat_blob_byte_len(3, -2), None);
        assert_eq!(repeat_blob_byte_len(3, 4), Some(12));

        assert_eq!(resolve_indexof_list_start(0, 0), Some(0));
        assert_eq!(resolve_indexof_list_start(0, 1), None);
        assert_eq!(resolve_indexof_list_start(5, 0), Some(0));
        assert_eq!(resolve_indexof_list_start(5, 2), Some(2));
        assert_eq!(resolve_indexof_list_start(5, -2), Some(3));
        assert_eq!(resolve_indexof_list_start(5, -6), None);
        assert_eq!(resolve_indexof_list_start(5, 5), None);

        assert_eq!(
            filter_map_blob_byte(&Value::from_scalar(
                crate::value::ScalarSnapshot::Number(255),
                0
            )),
            Some(255)
        );
        assert_eq!(
            filter_map_blob_byte(&Value::from_scalar(
                crate::value::ScalarSnapshot::Bool(1),
                0
            )),
            Some(1)
        );
        assert_eq!(
            filter_map_blob_byte(&Value::from_scalar(
                crate::value::ScalarSnapshot::NullContainer(STRING),
                0
            )),
            None
        );
        assert_eq!(
            filter_map_blob_byte(&Value::from_scalar(
                crate::value::ScalarSnapshot::Unknown,
                0
            )),
            None
        );
    }
}
